//! Offline blocklists, downloaded with `sentinel-core update` and matched
//! locally: no quota, no network at scan time.

use std::collections::{BTreeMap, HashSet};
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{bail, Context, Result};
use ipnet::IpNet;
use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::scoring::{Finding, Level};
use crate::sources::Answer;
use crate::target::{non_routable_reason, Target};

pub const ID: &str = "feeds";

/// A downloadable feed.
pub struct FeedDef {
    pub id: &'static str,
    pub name: &'static str,
    pub url: &'static str,
    pub terms: &'static str,
}

pub const FEEDS: &[FeedDef] = &[
    FeedDef { id: "drop_v4", name: "Spamhaus DROP (IPv4)", url: "https://www.spamhaus.org/drop/drop_v4.json", terms: "https://www.spamhaus.org/drop/terms/" },
    FeedDef { id: "drop_v6", name: "Spamhaus DROP (IPv6)", url: "https://www.spamhaus.org/drop/drop_v6.json", terms: "https://www.spamhaus.org/drop/terms/" },
    FeedDef { id: "firehol_level1", name: "FireHOL Level 1", url: "https://raw.githubusercontent.com/firehol/blocklist-ipsets/master/firehol_level1.netset", terms: "aggregates other lists; see each list's terms" },
    FeedDef { id: "tor_exits", name: "Tor exit nodes", url: "https://check.torproject.org/torbulkexitlist", terms: "public" },
    FeedDef { id: "openphish", name: "OpenPhish community feed", url: "https://openphish.com/feed.txt", terms: "community feed, non-commercial" },
];

/// Download times, stored next to the feeds.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Meta {
    pub updated: BTreeMap<String, Timestamp>,
    pub entries: BTreeMap<String, usize>,
}

/// Parsed feeds ready for matching.
#[derive(Debug, Default)]
pub struct FeedSet {
    pub drop: Vec<(IpNet, String)>,
    pub firehol: Vec<IpNet>,
    pub tor: HashSet<IpAddr>,
    pub phish_urls: HashSet<String>,
    pub phish_hosts: HashSet<String>,
    pub meta: Meta,
}

impl FeedSet {
    /// Load whatever feeds exist in `dir`. Returns None if none were downloaded.
    pub fn load(dir: &Path) -> Option<Self> {
        let meta: Meta = std::fs::read_to_string(dir.join("meta.json"))
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        let read = |id: &str| std::fs::read_to_string(dir.join(format!("{id}.txt"))).ok();
        let mut set = FeedSet {
            meta,
            ..Default::default()
        };
        let mut any = false;
        for id in ["drop_v4", "drop_v6"] {
            if let Some(t) = read(id) {
                any = true;
                set.drop.extend(parse_drop(&t));
            }
        }
        if let Some(t) = read("firehol_level1") {
            any = true;
            set.firehol = parse_netset(&t);
        }
        if let Some(t) = read("tor_exits") {
            any = true;
            set.tor = t.lines().filter_map(|l| l.trim().parse().ok()).collect();
        }
        if let Some(t) = read("openphish") {
            any = true;
            for line in t.lines().map(str::trim).filter(|l| !l.is_empty()) {
                set.phish_urls.insert(normalise_url(line));
                if let Ok(u) = url::Url::parse(line) {
                    if let Some(h) = u.host_str() {
                        set.phish_hosts.insert(h.to_ascii_lowercase());
                    }
                }
            }
        }
        any.then_some(set)
    }

    /// The age of the oldest downloaded feed.
    pub fn oldest(&self) -> Option<Timestamp> {
        self.meta.updated.values().min().copied()
    }

    /// Match a target (and the IP a domain resolved to).
    pub fn check(&self, target: &Target, resolved: Option<IpAddr>) -> Answer {
        let mut findings = Vec::new();
        let mut hits = Vec::new();
        if let Some(ip) = target.ip().or(resolved) {
            let via = if target.ip().is_none() {
                format!(" (resolved {ip})")
            } else {
                String::new()
            };
            if let Some((net, sbl)) = self.drop.iter().find(|(n, _)| n.contains(&ip)) {
                findings.push(Finding::new(
                    ID,
                    Level::Malicious,
                    90,
                    format!("in Spamhaus DROP {net} ({sbl}){via}"),
                ));
                hits.push("spamhaus_drop");
            }
            // FireHOL level 1 includes bogons; only report routable addresses.
            if non_routable_reason(&ip).is_none() {
                if let Some(net) = self.firehol.iter().find(|n| n.contains(&ip)) {
                    findings.push(Finding::new(
                        ID,
                        Level::Malicious,
                        75,
                        format!("in FireHOL level 1 ({net}){via}"),
                    ));
                    hits.push("firehol_level1");
                }
            }
            if self.tor.contains(&ip) {
                findings.push(Finding::new(
                    ID,
                    Level::Suspicious,
                    40,
                    format!("Tor exit node{via}"),
                ));
                hits.push("tor_exit");
            }
        }
        if let Target::Url(u) = target {
            if self.phish_urls.contains(&normalise_url(u.as_str())) {
                findings.push(Finding::new(
                    ID,
                    Level::Malicious,
                    90,
                    "URL is on the OpenPhish feed",
                ));
                hits.push("openphish_url");
            }
        }
        if let Some(host) = target.host() {
            if !hits.contains(&"openphish_url") && self.phish_hosts.contains(&host) {
                findings.push(Finding::new(
                    ID,
                    Level::Suspicious,
                    60,
                    "host serves phishing URLs listed on OpenPhish",
                ));
                hits.push("openphish_host");
            }
        }
        if findings.is_empty() {
            findings.push(Finding::info(ID, "not on any downloaded blocklist"));
        }
        let data = serde_json::json!({
            "hits": hits,
            "feeds_updated": self.meta.updated,
        });
        Answer::new(findings, data)
    }
}

fn normalise_url(s: &str) -> String {
    s.trim().trim_end_matches('/').to_ascii_lowercase()
}

/// Spamhaus DROP JSON lines: `{"cidr":"1.2.3.0/24","sblid":"SBL123","rir":"..."}`,
/// with a trailing metadata object.
pub fn parse_drop(text: &str) -> Vec<(IpNet, String)> {
    text.lines()
        .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
        .filter_map(|v| {
            let net: IpNet = v.get("cidr")?.as_str()?.parse().ok()?;
            let sbl = v
                .get("sblid")
                .and_then(|s| s.as_str())
                .unwrap_or("")
                .to_string();
            Some((net, sbl))
        })
        .collect()
}

/// One CIDR or address per line, `#` comments.
pub fn parse_netset(text: &str) -> Vec<IpNet> {
    text.lines()
        .map(|l| l.split('#').next().unwrap_or("").trim())
        .filter(|l| !l.is_empty())
        .filter_map(|l| {
            l.parse::<IpNet>()
                .ok()
                .or_else(|| l.parse::<IpAddr>().ok().map(IpNet::from))
        })
        .collect()
}

/// Validate a downloaded feed and count its entries.
fn validate(id: &str, text: &str) -> Result<usize> {
    let n = match id {
        "drop_v4" | "drop_v6" => parse_drop(text).len(),
        "firehol_level1" => parse_netset(text).len(),
        "tor_exits" => text
            .lines()
            .filter(|l| l.trim().parse::<IpAddr>().is_ok())
            .count(),
        "openphish" => text
            .lines()
            .filter(|l| l.trim().starts_with("http"))
            .count(),
        _ => 0,
    };
    if n == 0 {
        bail!("{id}: downloaded file has no entries (format changed or blocked?)");
    }
    Ok(n)
}

/// Result of updating one feed.
pub struct UpdateResult {
    pub id: &'static str,
    pub outcome: Result<usize, String>,
    pub skipped_fresh: bool,
}

/// Download every feed into `dir`. Feeds younger than `min_age` are skipped
/// unless `force`. A failed download keeps the previous copy.
pub async fn update(
    client: &reqwest::Client,
    dir: &Path,
    base_override: Option<&str>,
    force: bool,
    min_age: Duration,
) -> Result<Vec<UpdateResult>> {
    std::fs::create_dir_all(dir).with_context(|| format!("failed to create {}", dir.display()))?;
    let meta_path = dir.join("meta.json");
    let mut meta: Meta = std::fs::read_to_string(&meta_path)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    let mut results = Vec::new();
    for feed in FEEDS {
        let fresh = meta.updated.get(feed.id).is_some_and(|t| {
            Timestamp::now().duration_since(*t).as_secs() < min_age.as_secs() as i64
        });
        if fresh && !force && dir.join(format!("{}.txt", feed.id)).exists() {
            results.push(UpdateResult {
                id: feed.id,
                outcome: Ok(meta.entries.get(feed.id).copied().unwrap_or(0)),
                skipped_fresh: true,
            });
            continue;
        }
        let url = match base_override {
            Some(b) => format!("{}/{}", b.trim_end_matches('/'), feed.id),
            None => feed.url.to_string(),
        };
        let outcome = async {
            let resp = client
                .get(&url)
                .send()
                .await
                .map_err(|e| format!("download failed: {}", e.without_url()))?;
            if !resp.status().is_success() {
                return Err(format!("HTTP {}", resp.status().as_u16()));
            }
            let text = resp
                .text()
                .await
                .map_err(|e| format!("read failed: {}", e.without_url()))?;
            let n = validate(feed.id, &text).map_err(|e| e.to_string())?;
            let path: PathBuf = dir.join(format!("{}.txt", feed.id));
            let tmp = path.with_extension("tmp");
            std::fs::write(&tmp, &text).map_err(|e| e.to_string())?;
            std::fs::rename(&tmp, &path).map_err(|e| e.to_string())?;
            Ok(n)
        }
        .await;
        if let Ok(n) = outcome {
            meta.updated.insert(feed.id.to_string(), Timestamp::now());
            meta.entries.insert(feed.id.to_string(), n);
        }
        results.push(UpdateResult {
            id: feed.id,
            outcome,
            skipped_fresh: false,
        });
    }
    std::fs::write(&meta_path, serde_json::to_vec_pretty(&meta)?)?;
    Ok(results)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> FeedSet {
        let mut f = FeedSet {
            drop: parse_drop("{\"cidr\":\"203.0.113.0/24\",\"sblid\":\"SBL1\",\"rir\":\"arin\"}\n{\"cidr\":\"2001:db8:bad::/48\",\"sblid\":\"SBL2\"}\n{\"type\":\"metadata\",\"records\":2}\n"),
            firehol: parse_netset("# comment\n10.0.0.0/8\n198.51.100.7\n45.0.0.0/16 # trailing\n"),
            ..Default::default()
        };
        f.tor.insert("185.220.101.1".parse().unwrap());
        f.phish_urls
            .insert(normalise_url("https://login.bad.example/x"));
        f.phish_hosts.insert("login.bad.example".into());
        f
    }

    #[test]
    fn parses_formats() {
        assert_eq!(
            parse_drop("{\"cidr\":\"1.2.3.0/24\",\"sblid\":\"SBL9\"}\nnot json\n").len(),
            1
        );
        assert_eq!(parse_netset("1.1.1.1\n# x\n2.2.0.0/16\nbad\n").len(), 2);
        assert!(validate("tor_exits", "<html>blocked</html>").is_err());
    }

    #[test]
    fn matches_targets() {
        let f = sample();
        let ip = |s: &str| Target::Ip(s.parse().unwrap());
        let a = f.check(&ip("203.0.113.9"), None);
        assert_eq!(a.findings[0].level, Level::Malicious);
        assert!(a.findings[0].reason.contains("SBL1"));
        assert_eq!(
            f.check(&ip("2001:db8:bad::1"), None).findings[0].level,
            Level::Malicious
        );
        assert_eq!(
            f.check(&ip("185.220.101.1"), None).findings[0].level,
            Level::Suspicious
        );
        // FireHOL bogon entries do not flag private addresses.
        assert_eq!(
            f.check(&ip("10.1.1.1"), None).findings[0].level,
            Level::Info
        );
        assert_eq!(f.check(&ip("45.0.3.3"), None).findings[0].score, 75);
        let url = crate::target::parse("https://login.bad.example/x/").unwrap();
        assert_eq!(f.check(&url, None).findings[0].score, 90);
        let host = crate::target::parse("login.bad.example").unwrap();
        assert_eq!(f.check(&host, None).findings[0].level, Level::Suspicious);
        // A domain matched through its resolved address.
        let d = crate::target::parse("example.org").unwrap();
        let r = f.check(&d, Some("203.0.113.5".parse().unwrap()));
        assert!(r.findings[0].reason.contains("resolved 203.0.113.5"));
    }

    #[test]
    fn load_from_dir() {
        let dir = tempfile::tempdir().unwrap();
        assert!(FeedSet::load(dir.path()).is_none());
        std::fs::write(dir.path().join("tor_exits.txt"), "185.220.101.1\n").unwrap();
        let f = FeedSet::load(dir.path()).unwrap();
        assert!(f.tor.contains(&"185.220.101.1".parse().unwrap()));
    }
}
