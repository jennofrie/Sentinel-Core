//! Command-line contract: exit codes, formats, config, feeds, extraction.

use assert_cmd::Command;
use predicates::prelude::*;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn cmd(home: &std::path::Path) -> Command {
    let mut c = Command::cargo_bin("sentinel-core").unwrap();
    c.env("SENTINEL_CORE_HOME", home)
        .env("NO_COLOR", "1")
        .env_remove("VIRUSTOTAL_API_KEY")
        .env_remove("ABUSEIPDB_API_KEY")
        .env_remove("GOOGLE_SAFEBROWSING_API_KEY")
        .env_remove("SHODAN_API_KEY")
        .env_remove("GREYNOISE_API_KEY")
        .env_remove("OTX_API_KEY")
        .env_remove("ABUSECH_AUTH_KEY");
    c
}

async fn feed_server() -> MockServer {
    let s = MockServer::start().await;
    let ok = |body: &str| ResponseTemplate::new(200).set_body_string(body.to_string());
    Mock::given(method("GET")).and(path("/drop_v4")).respond_with(ok("{\"cidr\":\"45.0.0.0/24\",\"sblid\":\"SBL999\",\"rir\":\"ripencc\"}\n{\"type\":\"metadata\",\"records\":1}\n")).mount(&s).await;
    Mock::given(method("GET"))
        .and(path("/drop_v6"))
        .respond_with(ok("{\"cidr\":\"2a0f::/32\",\"sblid\":\"SBL1000\"}\n"))
        .mount(&s)
        .await;
    Mock::given(method("GET"))
        .and(path("/firehol_level1"))
        .respond_with(ok("# firehol\n10.0.0.0/8\n"))
        .mount(&s)
        .await;
    Mock::given(method("GET"))
        .and(path("/tor_exits"))
        .respond_with(ok("185.220.101.7\n"))
        .mount(&s)
        .await;
    // A broken feed: the previous copy (none) is kept and others still update.
    Mock::given(method("GET"))
        .and(path("/openphish"))
        .respond_with(ResponseTemplate::new(503))
        .mount(&s)
        .await;
    s
}

#[test]
fn version_help_and_usage_errors() {
    let home = tempfile::tempdir().unwrap();
    cmd(home.path())
        .arg("--version")
        .assert()
        .success()
        .stdout(predicate::str::contains("3.0.0"));
    cmd(home.path())
        .args(["scan", "--format", "xml", "1.1.1.1"])
        .assert()
        .code(64);
    cmd(home.path()).arg("frobnicate").assert().code(64);
}

#[test]
fn extract_refangs_and_defangs() {
    let home = tempfile::tempdir().unwrap();
    cmd(home.path())
        .arg("extract")
        .write_stdin("C2 at hxxp://bad[.]example[.]net/p and 45[.]33[.]32[.]156, see readme.md")
        .assert()
        .success()
        .stdout(predicate::str::contains("http://bad.example.net/p"))
        .stdout(predicate::str::contains("45.33.32.156"))
        .stdout(predicate::str::contains("readme.md").not());
    cmd(home.path())
        .args(["extract", "--defang"])
        .write_stdin("evil.example.org")
        .assert()
        .success()
        .stdout("evil[.]example[.]org\n");
}

#[test]
fn hash_command_computes_locally() {
    let home = tempfile::tempdir().unwrap();
    let f = home.path().join("abc.bin");
    std::fs::write(&f, b"abc").unwrap();
    cmd(home.path())
        .args(["hash", f.to_str().unwrap()])
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
        ));
}

#[tokio::test(flavor = "multi_thread")]
async fn update_then_offline_scans_with_exit_codes() {
    let s = feed_server().await;
    let home = tempfile::tempdir().unwrap();
    let base = s.uri();
    let h = home.path().to_path_buf();
    let out = tokio::task::spawn_blocking(move || {
        cmd(&h)
            .arg("update")
            .env("SENTINEL_CORE_FEEDS_BASE", base)
            .output()
            .unwrap()
    })
    .await
    .unwrap();
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    assert!(out.status.success(), "{text}");
    assert!(
        text.contains("Spamhaus DROP (IPv4): 1 entries") && text.contains("HTTP 503"),
        "{text}"
    );

    let h = home.path().to_path_buf();
    tokio::task::spawn_blocking(move || {
        // DROP listing: malicious, exit 3, valid JSON.
        let out = cmd(&h)
            .args(["scan", "--offline", "--format", "json", "45.0.0.9"])
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(3));
        let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(v["verdict"], "MALICIOUS");
        assert!(v["summary"].as_str().unwrap().contains("SBL999"));

        // Tor exit: suspicious; exit 0 by default, 2 with --fail-on suspicious.
        cmd(&h)
            .args(["scan", "--offline", "185.220.101.7"])
            .assert()
            .code(0)
            .stdout(predicate::str::contains("SUSPICIOUS"));
        cmd(&h)
            .args([
                "scan",
                "--offline",
                "--fail-on",
                "suspicious",
                "185.220.101.7",
            ])
            .assert()
            .code(2);
        cmd(&h)
            .args(["scan", "--offline", "--fail-on", "never", "45.0.0.9"])
            .assert()
            .code(0);

        // Bulk from a file with comments and an invalid line; CSV output.
        let list = h.join("iocs.txt");
        std::fs::write(
            &list,
            "# watchlist\n45.0.0.9\n8.8.4.4  # resolver\nnot an indicator\n45.0.0.9\n",
        )
        .unwrap();
        let out = cmd(&h)
            .args([
                "scan",
                "--offline",
                "--format",
                "csv",
                "-f",
                list.to_str().unwrap(),
            ])
            .output()
            .unwrap();
        let csv = String::from_utf8(out.stdout).unwrap();
        let lines: Vec<&str> = csv.lines().collect();
        assert_eq!(lines.len(), 3, "header + 2 unique targets: {csv}");
        assert!(lines[1].starts_with("45.0.0.9,ip,MALICIOUS,90"), "{csv}");
        assert!(
            lines[2].starts_with("8.8.4.4,ip,BENIGN") || lines[2].starts_with("8.8.4.4,ip,UNKNOWN"),
            "{csv}"
        );
        assert!(
            String::from_utf8_lossy(&out.stderr).contains("skipped"),
            "invalid line reported on stderr"
        );

        // NDJSON from stdin with --extract and --defang.
        let out = cmd(&h)
            .args([
                "scan",
                "--offline",
                "--format",
                "ndjson",
                "--extract",
                "--defang",
                "-",
            ])
            .write_stdin("beacon to 45[.]0[.]0[.]9 and 185.220.101.7")
            .output()
            .unwrap();
        let lines: Vec<serde_json::Value> = String::from_utf8(out.stdout)
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0]["target"], "45[.]0[.]0[.]9");

        // Markdown.
        cmd(&h)
            .args(["scan", "--offline", "--format", "md", "45.0.0.9"])
            .assert()
            .code(3)
            .stdout(predicate::str::contains(
                "| `45.0.0.9` | ip | **MALICIOUS** |",
            ));
    })
    .await
    .unwrap();
}

#[test]
fn offline_without_feeds_is_unknown() {
    let home = tempfile::tempdir().unwrap();
    cmd(home.path())
        .args(["scan", "--offline", "1.2.3.4"])
        .assert()
        .success()
        .stdout(predicate::str::contains("UNKNOWN"))
        .stdout(predicate::str::contains("sentinel-core update"));
}

#[test]
fn config_set_from_stdin_is_private() {
    let home = tempfile::tempdir().unwrap();
    cmd(home.path())
        .args(["config", "set", "otx"])
        .write_stdin("secret-key\n")
        .assert()
        .success();
    let path = home.path().join("config.toml");
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("otx = \"secret-key\""), "{text}");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
    cmd(home.path())
        .args(["config", "show"])
        .assert()
        .success()
        .stdout(predicate::str::contains("set (config file)"))
        .stdout(predicate::str::contains("secret-key").not());
    cmd(home.path())
        .args(["config", "set", "nope", "x"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("unknown key"));
    cmd(home.path())
        .args(["config", "unset", "otx"])
        .assert()
        .success();
    cmd(home.path())
        .arg("sources")
        .assert()
        .success()
        .stdout(predicate::str::contains("hashlookup"));
}

#[test]
fn input_errors() {
    let home = tempfile::tempdir().unwrap();
    cmd(home.path())
        .args(["scan", "--offline"])
        .write_stdin("")
        .assert()
        .code(1)
        .stderr(predicate::str::contains("no indicators"));
    cmd(home.path())
        .args(["scan", "--offline", "not-an-ioc"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("no valid indicators"));
    cmd(home.path())
        .args(["scan", "--sources", "bogus", "1.1.1.1"])
        .assert()
        .code(1)
        .stderr(predicate::str::contains("unknown source"));
}
