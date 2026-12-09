//! On-disk response cache with a per-source time-to-live.
//!
//! Entries are JSON files under `<cache dir>/v1/<source>/<sha256(query)>.json`
//! (mode 0600). Keys are built from the source and the indicator only, never
//! from API keys. Errors are never cached.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Debug, Serialize, Deserialize)]
struct Entry {
    fetched_at: u64,
    value: serde_json::Value,
}

/// Cache handle. `None` dir disables caching.
#[derive(Debug, Clone)]
pub struct Cache {
    dir: Option<PathBuf>,
    /// Ignore existing entries but still store fresh answers.
    pub refresh: bool,
}

/// How long answers stay fresh, by source.
pub fn ttl(source: &str) -> Duration {
    let hours = match source {
        "rdap" => 24 * 7,
        "greynoise" => 48,
        "abuseipdb" => 12,
        "safebrowsing" => 6,
        "urlhaus" | "threatfox" => 6,
        "hashlookup" | "malwarebazaar" => 72,
        _ => 24,
    };
    Duration::from_secs(hours * 3600)
}

impl Cache {
    pub fn new(dir: Option<PathBuf>, refresh: bool) -> Self {
        Self { dir, refresh }
    }

    pub fn disabled() -> Self {
        Self {
            dir: None,
            refresh: false,
        }
    }

    fn path(&self, source: &str, query: &str) -> Option<PathBuf> {
        let dir = self.dir.as_ref()?;
        let digest = Sha256::digest(query.as_bytes());
        let name: String = digest.iter().map(|b| format!("{b:02x}")).collect();
        Some(dir.join("v1").join(source).join(format!("{name}.json")))
    }

    /// A fresh cached value, if any.
    pub fn get(&self, source: &str, query: &str) -> Option<serde_json::Value> {
        if self.refresh {
            return None;
        }
        let path = self.path(source, query)?;
        let text = std::fs::read_to_string(path).ok()?;
        let entry: Entry = serde_json::from_str(&text).ok()?;
        let age = now().saturating_sub(entry.fetched_at);
        (age <= ttl(source).as_secs()).then_some(entry.value)
    }

    /// Store a value (best effort; failures are ignored).
    pub fn put(&self, source: &str, query: &str, value: &serde_json::Value) {
        let Some(path) = self.path(source, query) else {
            return;
        };
        if let Some(parent) = path.parent() {
            if std::fs::create_dir_all(parent).is_err() {
                return;
            }
        }
        let entry = Entry {
            fetched_at: now(),
            value: value.clone(),
        };
        if let Ok(text) = serde_json::to_vec(&entry) {
            let _ = crate::config::write_private(&path, &text);
        }
    }

    /// Number of entries and total bytes.
    pub fn stats(&self) -> (u64, u64) {
        let Some(dir) = &self.dir else { return (0, 0) };
        walk(dir)
    }

    /// Delete every entry. Returns the number removed.
    pub fn clear(&self) -> std::io::Result<u64> {
        let Some(dir) = &self.dir else { return Ok(0) };
        let (n, _) = walk(dir);
        let v1 = dir.join("v1");
        if v1.exists() {
            std::fs::remove_dir_all(v1)?;
        }
        Ok(n)
    }

    pub fn dir(&self) -> Option<&Path> {
        self.dir.as_deref()
    }
}

fn walk(dir: &Path) -> (u64, u64) {
    let mut n = 0;
    let mut bytes = 0;
    let Ok(rd) = std::fs::read_dir(dir) else {
        return (0, 0);
    };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            let (a, b) = walk(&p);
            n += a;
            bytes += b;
        } else if p.extension().is_some_and(|x| x == "json") {
            n += 1;
            bytes += e.metadata().map(|m| m.len()).unwrap_or(0);
        }
    }
    (n, bytes)
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_refresh_and_clear() {
        let dir = tempfile::tempdir().unwrap();
        let c = Cache::new(Some(dir.path().to_path_buf()), false);
        assert!(c.get("otx", "1.2.3.4").is_none());
        c.put("otx", "1.2.3.4", &serde_json::json!({"pulses": 3}));
        assert_eq!(c.get("otx", "1.2.3.4").unwrap()["pulses"], 3);
        assert!(c.get("otx", "5.6.7.8").is_none());
        assert!(
            c.get("virustotal", "1.2.3.4").is_none(),
            "per-source namespaces"
        );
        let r = Cache::new(Some(dir.path().to_path_buf()), true);
        assert!(r.get("otx", "1.2.3.4").is_none(), "refresh ignores entries");
        assert_eq!(c.stats().0, 1);
        assert_eq!(c.clear().unwrap(), 1);
        assert!(c.get("otx", "1.2.3.4").is_none());
        assert!(Cache::disabled().get("otx", "x").is_none());
    }

    #[test]
    fn expired_entries_are_ignored() {
        let dir = tempfile::tempdir().unwrap();
        let c = Cache::new(Some(dir.path().to_path_buf()), false);
        let path = c.path("abuseipdb", "q").unwrap();
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let old = Entry {
            fetched_at: now() - 13 * 3600,
            value: serde_json::json!(1),
        };
        std::fs::write(&path, serde_json::to_vec(&old).unwrap()).unwrap();
        assert!(c.get("abuseipdb", "q").is_none());
    }
}
