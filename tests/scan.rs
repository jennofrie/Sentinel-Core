//! End-to-end scans against a mock server standing in for every service.

use std::collections::HashMap;
use std::time::Duration;

use serde_json::json;
use wiremock::matchers::{body_string_contains, header, method, path, path_regex, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

use sentinel_core::cache::Cache;
use sentinel_core::config::Config;
use sentinel_core::http::Http;
use sentinel_core::scanner::{scan, Selection};
use sentinel_core::scoring::{Level, Verdict};
use sentinel_core::sources::{Ctx, Endpoints};
use sentinel_core::target::parse;

fn ctx(server: &MockServer, keys: &[(&str, &str)]) -> Ctx {
    let mut config = Config::default();
    for (k, v) in keys {
        config.api_keys.insert(k.to_string(), v.to_string());
    }
    // No rate limiting in tests.
    let rates: HashMap<String, u32> = [
        "virustotal",
        "abuseipdb",
        "shodan",
        "safebrowsing",
        "otx",
        "greynoise",
        "urlhaus",
        "threatfox",
        "malwarebazaar",
        "hashlookup",
        "rdap",
    ]
    .iter()
    .map(|s| (s.to_string(), 0))
    .collect();
    let mut http = Http::new(Duration::from_secs(5), 1, rates).unwrap();
    http.backoff = Duration::from_millis(5);
    Ctx {
        http,
        cache: Cache::disabled(),
        config,
        endpoints: Endpoints::all_at(&server.uri()),
        feeds: None,
    }
}

fn json_resp(v: serde_json::Value) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(v)
}

const ALL_KEYS: &[(&str, &str)] = &[
    ("virustotal", "vtkey"),
    ("abuseipdb", "abkey"),
    ("abusech", "ackey"),
    ("safebrowsing", "sbkey"),
];

#[tokio::test]
async fn malicious_ip_from_several_sources() {
    let s = MockServer::start().await;
    Mock::given(method("GET")).and(path("/vt/ip_addresses/45.33.32.156")).and(header("x-apikey", "vtkey"))
        .respond_with(json_resp(json!({"data": {"attributes": {"last_analysis_stats": {"malicious": 6, "suspicious": 1, "harmless": 60, "undetected": 20}, "reputation": -35, "as_owner": "Linode"}}})))
        .mount(&s).await;
    // AbuseIPDB: the key goes in the Key header, never the query string.
    Mock::given(method("GET")).and(path("/abuseipdb/check")).and(header("Key", "abkey")).and(query_param("ipAddress", "45.33.32.156"))
        .respond_with(json_resp(json!({"data": {"abuseConfidenceScore": 88, "totalReports": 140, "numDistinctUsers": 45, "isWhitelisted": false, "usageType": "Data Center/Web Hosting/Transit", "isp": "Akamai"}})))
        .mount(&s).await;
    Mock::given(method("GET")).and(path("/internetdb/45.33.32.156"))
        .respond_with(json_resp(json!({"ip": "45.33.32.156", "ports": [22, 80], "cpes": [], "hostnames": ["scanme.nmap.org"], "tags": ["scanner"], "vulns": ["CVE-2023-1"]})))
        .mount(&s).await;
    Mock::given(method("GET")).and(path("/otx/indicators/IPv4/45.33.32.156/general"))
        .respond_with(json_resp(json!({"pulse_info": {"count": 4, "pulses": [{"name": "SSH brute force", "malware_families": [{"display_name": "Mirai"}], "attack_ids": [{"id": "T1110"}]}]}, "validation": []})))
        .mount(&s).await;
    Mock::given(method("GET")).and(path("/greynoise/community/45.33.32.156"))
        .respond_with(json_resp(json!({"ip": "45.33.32.156", "noise": true, "riot": false, "classification": "malicious", "name": "unknown"})))
        .mount(&s).await;
    Mock::given(method("POST"))
        .and(path("/urlhaus/host/"))
        .and(header("Auth-Key", "ackey"))
        .respond_with(json_resp(json!({"query_status": "no_results"})))
        .mount(&s)
        .await;
    Mock::given(method("POST")).and(path("/threatfox/")).and(header("Auth-Key", "ackey")).and(body_string_contains("search_ioc"))
        .respond_with(json_resp(json!({"query_status": "ok", "data": [{"ioc": "45.33.32.156:443", "threat_type": "botnet_cc", "malware_printable": "Cobalt Strike", "confidence_level": 100, "tags": ["cs"]}]})))
        .mount(&s).await;

    let c = ctx(&s, ALL_KEYS);
    let r = scan(
        &c,
        &parse("45.33.32.156").unwrap(),
        &Selection::default(),
        true,
    )
    .await;
    assert_eq!(r.verdict, Verdict::Malicious, "{r:#?}");
    assert_eq!(r.risk_score, 100);
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    assert_eq!(r.coverage.answered, 7);
    assert!(r.summary.contains("Cobalt Strike"), "{}", r.summary);
    let levels: Vec<(&str, Level)> = r
        .findings
        .iter()
        .map(|f| (f.source.as_str(), f.level))
        .collect();
    assert!(levels.contains(&("abuseipdb", Level::Malicious)));
    assert!(levels.contains(&("virustotal", Level::Malicious)));
    assert!(levels.contains(&("greynoise", Level::Malicious)));
    assert!(levels.contains(&("shodan", Level::Suspicious)));
    assert!(levels.contains(&("otx", Level::Suspicious)));
    assert_eq!(r.sources["abuseipdb"]["abuse_confidence_score"], 88);
    assert!(r.explain.as_ref().unwrap().len() >= 7);
    // AbuseIPDB "Data Center/Web Hosting" usage is recognised (case-insensitive).
    assert!(r.findings.iter().any(|f| f.reason.contains("usage type")));
}

#[tokio::test]
async fn positive_virustotal_reputation_is_not_risk() {
    // 2.x scored reputation +10 as risk 90. It must be benign now.
    let s = MockServer::start().await;
    Mock::given(method("GET")).and(path("/vt/ip_addresses/8.8.8.8"))
        .respond_with(json_resp(json!({"data": {"attributes": {"last_analysis_stats": {"malicious": 0, "suspicious": 0, "harmless": 70, "undetected": 20}, "reputation": 10}}})))
        .mount(&s).await;
    let c = ctx(&s, &[("virustotal", "k")]);
    let sel = Selection {
        only: vec!["virustotal".into()],
        ..Default::default()
    };
    let r = scan(&c, &parse("8.8.8.8").unwrap(), &sel, false).await;
    assert_eq!((r.verdict, r.risk_score), (Verdict::Benign, 0), "{r:#?}");
}

#[tokio::test]
async fn no_keys_and_no_data_is_unknown_not_safe() {
    let s = MockServer::start().await; // every path 404s
    let c = ctx(&s, &[]);
    let sel = Selection {
        only: vec!["virustotal".into(), "abuseipdb".into(), "shodan".into()],
        ..Default::default()
    };
    let r = scan(&c, &parse("1.1.1.1").unwrap(), &sel, false).await;
    assert_eq!(r.verdict, Verdict::Unknown, "{r:#?}");
    assert_eq!(r.not_configured, vec!["virustotal", "abuseipdb"]);
    assert!(r.errors.is_empty());
}

#[tokio::test]
async fn private_addresses_are_not_looked_up() {
    let s = MockServer::start().await;
    Mock::given(path_regex(".*"))
        .respond_with(ResponseTemplate::new(500))
        .expect(0)
        .mount(&s)
        .await;
    let c = ctx(&s, ALL_KEYS);
    let r = scan(
        &c,
        &parse("192.168.1.10").unwrap(),
        &Selection::default(),
        false,
    )
    .await;
    assert_eq!(r.verdict, Verdict::Unknown);
    assert!(r.summary.contains("private"), "{}", r.summary);
}

#[tokio::test]
async fn hash_known_good_and_known_bad() {
    let s = MockServer::start().await;
    let good = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
    let bad = "275a021bbfb6489e54d471899f7db9d1663fc695ec2fe2a2c4538aabf651fd0f";
    Mock::given(method("GET"))
        .and(path(format!("/hashlookup/lookup/sha256/{good}")))
        .respond_with(json_resp(
            json!({"FileName": "empty", "ProductCode": {"ProductName": "Debian"}}),
        ))
        .mount(&s)
        .await;
    Mock::given(method("GET"))
        .and(path(format!("/hashlookup/lookup/sha256/{bad}")))
        .respond_with(
            ResponseTemplate::new(404).set_body_json(json!({"message": "Non existing SHA-256"})),
        )
        .mount(&s)
        .await;
    Mock::given(method("POST")).and(path("/malwarebazaar/")).and(body_string_contains(bad))
        .respond_with(json_resp(json!({"query_status": "ok", "data": [{"signature": "AgentTesla", "file_type": "exe", "tags": ["stealer"]}]})))
        .mount(&s).await;
    Mock::given(method("POST"))
        .and(path("/malwarebazaar/"))
        .and(body_string_contains(good))
        .respond_with(json_resp(json!({"query_status": "hash_not_found"})))
        .mount(&s)
        .await;
    let c = ctx(&s, &[("abusech", "k")]);
    let sel = Selection {
        only: vec!["hashlookup".into(), "malwarebazaar".into()],
        ..Default::default()
    };
    let g = scan(&c, &parse(good).unwrap(), &sel, false).await;
    assert_eq!(g.verdict, Verdict::Benign, "{g:#?}");
    let b = scan(&c, &parse(bad).unwrap(), &sel, false).await;
    assert_eq!(b.verdict, Verdict::Malicious, "{b:#?}");
    assert!(b.summary.contains("AgentTesla"));
}

#[tokio::test]
async fn url_with_safebrowsing_urlhaus_and_rdap() {
    let s = MockServer::start().await;
    Mock::given(method("POST")).and(path("/safebrowsing/threatMatches:find")).and(query_param("key", "sbkey"))
        .respond_with(json_resp(json!({"matches": [{"threatType": "SOCIAL_ENGINEERING", "platformType": "ANY_PLATFORM"}]})))
        .mount(&s).await;
    Mock::given(method("POST")).and(path("/urlhaus/url/"))
        .respond_with(json_resp(json!({"query_status": "ok", "url_status": "online", "threat": "malware_download", "tags": ["emotet"]})))
        .mount(&s).await;
    // Subdomain unknown to the registry, parent domain known.
    Mock::given(method("GET"))
        .and(path("/rdap/domain/login.phish-example.top"))
        .respond_with(ResponseTemplate::new(404))
        .mount(&s)
        .await;
    let registered = (jiff::Timestamp::now() - jiff::SignedDuration::from_hours(72)).to_string();
    Mock::given(method("GET")).and(path("/rdap/domain/phish-example.top"))
        .respond_with(json_resp(json!({"ldhName": "phish-example.top", "status": ["active"], "events": [{"eventAction": "registration", "eventDate": registered}],
            "entities": [{"roles": ["registrar"], "vcardArray": ["vcard", [["fn", {}, "text", "Example Registrar"]]],
                          "entities": [{"roles": ["abuse"], "vcardArray": ["vcard", [["email", {}, "text", "abuse@registrar.example"]]]}]}]})))
        .mount(&s).await;
    let c = ctx(&s, ALL_KEYS);
    let sel = Selection {
        only: vec!["safebrowsing".into(), "urlhaus".into(), "rdap".into()],
        ..Default::default()
    };
    let r = scan(
        &c,
        &parse("hxxps://login[.]phish-example[.]top/verify").unwrap(),
        &sel,
        false,
    )
    .await;
    assert_eq!(r.verdict, Verdict::Malicious, "{r:#?}");
    assert_eq!(r.sources["rdap"]["registrar"], "Example Registrar");
    assert_eq!(r.sources["rdap"]["abuse_email"], "abuse@registrar.example");
    assert!(r.findings.iter().any(|f| f.source == "rdap"
        && f.level == Level::Suspicious
        && f.reason.contains("3 days")));
}

#[tokio::test]
async fn greynoise_404_is_an_answer_and_riot_is_benign() {
    let s = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/greynoise/community/9.9.9.9"))
        .respond_with(ResponseTemplate::new(404).set_body_json(
            json!({"ip": "9.9.9.9", "noise": false, "riot": false, "message": "IP not observed"}),
        ))
        .mount(&s)
        .await;
    Mock::given(method("GET")).and(path("/greynoise/community/1.1.1.1"))
        .respond_with(json_resp(json!({"ip": "1.1.1.1", "noise": false, "riot": true, "classification": "benign", "name": "Cloudflare"})))
        .mount(&s).await;
    let c = ctx(&s, &[]);
    let sel = Selection {
        only: vec!["greynoise".into()],
        ..Default::default()
    };
    let a = scan(&c, &parse("9.9.9.9").unwrap(), &sel, false).await;
    assert!(
        a.errors.is_empty() && a.verdict == Verdict::Unknown,
        "{a:#?}"
    );
    let b = scan(&c, &parse("1.1.1.1").unwrap(), &sel, false).await;
    assert_eq!(b.verdict, Verdict::Benign);
    assert!(b.summary.contains("Cloudflare"));
}

#[tokio::test]
async fn auth_failures_are_reported_not_retried() {
    let s = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path_regex("^/vt/.*"))
        .respond_with(ResponseTemplate::new(401))
        .expect(1)
        .mount(&s)
        .await;
    let c = ctx(&s, &[("virustotal", "bad")]);
    let sel = Selection {
        only: vec!["virustotal".into()],
        ..Default::default()
    };
    let r = scan(&c, &parse("example.com").unwrap(), &sel, false).await;
    assert_eq!(r.errors.len(), 1);
    assert!(
        r.errors[0].contains("authentication failed"),
        "{:?}",
        r.errors
    );
    assert!(!r.errors[0].contains("bad"), "key must not leak");
}

#[tokio::test]
async fn cache_serves_repeat_lookups() {
    let s = MockServer::start().await;
    Mock::given(method("GET")).and(path("/otx/indicators/domain/example.com/general"))
        .respond_with(json_resp(json!({"pulse_info": {"count": 0, "pulses": []}, "validation": [{"source": "majestic", "message": "Whitelisted domain"}]})))
        .expect(1)
        .mount(&s).await;
    let dir = tempfile::tempdir().unwrap();
    let mut c = ctx(&s, &[]);
    c.cache = Cache::new(Some(dir.path().to_path_buf()), false);
    let sel = Selection {
        only: vec!["otx".into()],
        ..Default::default()
    };
    let t = parse("example.com").unwrap();
    let a = scan(&c, &t, &sel, false).await;
    let b = scan(&c, &t, &sel, false).await;
    assert_eq!(a.verdict, Verdict::Benign);
    assert_eq!(a.findings, b.findings);
}

#[tokio::test]
async fn virustotal_url_and_file_identifiers() {
    let s = MockServer::start().await;
    // base64url("http://evil.example/") without padding
    Mock::given(method("GET")).and(path("/vt/urls/aHR0cDovL2V2aWwuZXhhbXBsZS8"))
        .respond_with(json_resp(json!({"data": {"attributes": {"last_analysis_stats": {"malicious": 1, "suspicious": 0, "harmless": 50, "undetected": 30}}}})))
        .mount(&s).await;
    Mock::given(method("GET"))
        .and(path("/vt/files/44d88612fea8a8f36de82e1278abb02f"))
        .respond_with(ResponseTemplate::new(404))
        .mount(&s)
        .await;
    let c = ctx(&s, &[("virustotal", "k")]);
    let sel = Selection {
        only: vec!["virustotal".into()],
        ..Default::default()
    };
    let u = scan(&c, &parse("http://evil.example/").unwrap(), &sel, false).await;
    assert_eq!(u.verdict, Verdict::Suspicious, "{u:#?}"); // a single engine is not proof
    let h = scan(
        &c,
        &parse("44D88612FEA8A8F36DE82E1278ABB02F").unwrap(),
        &sel,
        false,
    )
    .await;
    assert_eq!(h.verdict, Verdict::Unknown);
    assert!(h.findings[0].reason.contains("not known"));
}
