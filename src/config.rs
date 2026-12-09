//! Configuration: `~/.sentinel-core/config.toml` plus environment variables.
//!
//! The file holds API keys, so it is written with mode 0600 on Unix.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};

use crate::scoring::Scoring;

/// Every key-based source: (config name, environment variable, where to get a key).
pub const KEYS: &[(&str, &str, &str)] = &[
    (
        "virustotal",
        "VIRUSTOTAL_API_KEY",
        "https://www.virustotal.com/gui/my-apikey (free, non-commercial)",
    ),
    (
        "abuseipdb",
        "ABUSEIPDB_API_KEY",
        "https://www.abuseipdb.com/account/api (free tier)",
    ),
    (
        "safebrowsing",
        "GOOGLE_SAFEBROWSING_API_KEY",
        "https://developers.google.com/safe-browsing/v4/get-started",
    ),
    (
        "shodan",
        "SHODAN_API_KEY",
        "https://account.shodan.io (optional; InternetDB needs no key)",
    ),
    (
        "greynoise",
        "GREYNOISE_API_KEY",
        "https://viz.greynoise.io/signup (optional; raises the community quota)",
    ),
    (
        "otx",
        "OTX_API_KEY",
        "https://otx.alienvault.com/api (optional; lookups work without a key)",
    ),
    (
        "abusech",
        "ABUSECH_AUTH_KEY",
        "https://auth.abuse.ch/ (free; one key for URLhaus, ThreatFox, MalwareBazaar)",
    ),
];

#[derive(Debug, Serialize, Deserialize, Default, Clone)]
pub struct Config {
    /// API keys by source name.
    #[serde(default)]
    pub api_keys: BTreeMap<String, String>,
    #[serde(default)]
    pub settings: Settings,
    #[serde(default)]
    pub scoring: Scoring,
    /// Requests per minute by source, overriding the built-in limits
    /// (raise them if you have a paid plan).
    #[serde(default)]
    pub rate_limits: BTreeMap<String, u32>,
    /// Sources to skip unless requested with --sources.
    #[serde(default)]
    pub disabled_sources: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Settings {
    /// Per-request timeout in seconds.
    pub timeout_secs: u64,
    /// Retries for transient failures (network errors, 429, 5xx).
    pub max_retries: u32,
    /// AbuseIPDB report window in days (1-365).
    pub abuseipdb_max_age_days: u32,
    /// Targets scanned in parallel in bulk mode.
    pub concurrency: usize,
    /// Cache answers on disk (TTL per source).
    pub cache: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            timeout_secs: 20,
            max_retries: 2,
            abuseipdb_max_age_days: 90,
            concurrency: 4,
            cache: true,
        }
    }
}

impl Config {
    /// `~/.sentinel-core/`, or `$SENTINEL_CORE_HOME` if set.
    pub fn config_dir() -> Result<PathBuf> {
        if let Ok(dir) = std::env::var("SENTINEL_CORE_HOME") {
            if !dir.is_empty() {
                return Ok(PathBuf::from(dir));
            }
        }
        let home = dirs::home_dir().context("could not determine the home directory")?;
        Ok(home.join(".sentinel-core"))
    }

    pub fn config_path() -> Result<PathBuf> {
        Ok(Self::config_dir()?.join("config.toml"))
    }

    /// Directory for the response cache.
    pub fn cache_dir() -> Result<PathBuf> {
        if let Ok(dir) = std::env::var("SENTINEL_CORE_HOME") {
            if !dir.is_empty() {
                return Ok(PathBuf::from(dir).join("cache"));
            }
        }
        Ok(dirs::cache_dir()
            .map(|d| d.join("sentinel-core"))
            .unwrap_or(Self::config_dir()?.join("cache")))
    }

    /// Directory for downloaded blocklists.
    pub fn feeds_dir() -> Result<PathBuf> {
        Ok(Self::config_dir()?.join("feeds"))
    }

    /// Load the config file (if any). Environment variables override keys.
    pub fn load() -> Result<Self> {
        Self::load_from(&Self::config_path()?)
    }

    pub fn load_from(path: &Path) -> Result<Self> {
        let mut config: Config = if path.exists() {
            let text = fs::read_to_string(path)
                .with_context(|| format!("failed to read {}", path.display()))?;
            toml::from_str(&text).with_context(|| format!("failed to parse {}", path.display()))?
        } else {
            Config::default()
        };
        // Keys from the 2.x layout ([api_keys] shodan = "...") load unchanged.
        config.api_keys.retain(|_, v| !v.trim().is_empty());
        config.validate()?;
        Ok(config)
    }

    fn validate(&self) -> Result<()> {
        if !(1..=365).contains(&self.settings.abuseipdb_max_age_days) {
            bail!("settings.abuseipdb_max_age_days must be 1-365");
        }
        if self.settings.concurrency == 0 || self.settings.concurrency > 64 {
            bail!("settings.concurrency must be 1-64");
        }
        if self.scoring.suspicious >= self.scoring.malicious || self.scoring.malicious > 100 {
            bail!("scoring: suspicious must be below malicious, and malicious at most 100");
        }
        Ok(())
    }

    /// Save to the default path with private permissions.
    pub fn save(&self) -> Result<PathBuf> {
        let path = Self::config_path()?;
        self.save_to(&path)?;
        Ok(path)
    }

    pub fn save_to(&self, path: &Path) -> Result<()> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)
                .with_context(|| format!("failed to create {}", dir.display()))?;
            set_private(dir, 0o700);
        }
        let text = toml::to_string_pretty(self).context("failed to serialise configuration")?;
        let tmp = path.with_extension("toml.tmp");
        write_private(&tmp, text.as_bytes())?;
        fs::rename(&tmp, path).with_context(|| format!("failed to write {}", path.display()))?;
        Ok(())
    }

    /// Validate a key name.
    pub fn key_name(name: &str) -> Result<&'static str> {
        let lower = name.to_ascii_lowercase();
        KEYS.iter()
            .find(|(n, _, _)| *n == lower)
            .map(|(n, _, _)| *n)
            .with_context(|| {
                format!(
                    "unknown key '{name}'. Valid keys: {}",
                    KEYS.iter().map(|k| k.0).collect::<Vec<_>>().join(", ")
                )
            })
    }

    pub fn set_key(&mut self, name: &str, value: &str) -> Result<()> {
        let name = Self::key_name(name)?;
        let value = value.trim();
        if value.is_empty() {
            bail!("the key value is empty");
        }
        self.api_keys.insert(name.to_string(), value.to_string());
        Ok(())
    }

    pub fn unset_key(&mut self, name: &str) -> Result<bool> {
        let name = Self::key_name(name)?;
        Ok(self.api_keys.remove(name).is_some())
    }

    /// The effective key: environment variable first, then the file.
    pub fn get_key(&self, name: &str) -> Option<String> {
        let (n, env, _) = KEYS.iter().find(|(n, _, _)| *n == name)?;
        if let Ok(v) = std::env::var(env) {
            if !v.trim().is_empty() {
                return Some(v.trim().to_string());
            }
        }
        self.api_keys.get(*n).cloned()
    }

    /// Where each key comes from: "env", "file" or "not set".
    pub fn key_status(&self) -> Vec<(&'static str, &'static str, &'static str)> {
        KEYS.iter()
            .map(|(n, env, help)| {
                let src = if std::env::var(env)
                    .map(|v| !v.trim().is_empty())
                    .unwrap_or(false)
                {
                    "env"
                } else if self.api_keys.contains_key(*n) {
                    "file"
                } else {
                    "not set"
                };
                (*n, src, *help)
            })
            .collect()
    }
}

/// Write a file readable only by the owner.
pub fn write_private(path: &Path, data: &[u8]) -> Result<()> {
    #[cfg(unix)]
    {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let mut f = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(path)
            .with_context(|| format!("failed to write {}", path.display()))?;
        f.write_all(data)?;
        set_private(path, 0o600);
        Ok(())
    }
    #[cfg(not(unix))]
    {
        fs::write(path, data).with_context(|| format!("failed to write {}", path.display()))
    }
}

fn set_private(path: &Path, mode: u32) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(mode));
    }
    #[cfg(not(unix))]
    let _ = (path, mode);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_v2_layout_and_saves_private() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        fs::write(&path, "[api_keys]\nshodan = \"abc\"\nvirustotal = \"\"\n\n[settings]\ntimeout_secs = 5\nmax_retries = 1\nabuseipdb_max_age_days = 30\n").unwrap();
        let mut c = Config::load_from(&path).unwrap();
        assert_eq!(c.api_keys.get("shodan").map(String::as_str), Some("abc"));
        assert!(
            !c.api_keys.contains_key("virustotal"),
            "empty keys are dropped"
        );
        assert_eq!(c.settings.timeout_secs, 5);
        assert_eq!(c.settings.concurrency, 4, "new settings get defaults");
        c.set_key("AbuseCH", "k1").unwrap();
        c.save_to(&path).unwrap();
        let back = Config::load_from(&path).unwrap();
        assert_eq!(back.api_keys.get("abusech").map(String::as_str), Some("k1"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(&path).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
    }

    #[test]
    fn rejects_bad_values() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("c.toml");
        for body in [
            "[settings]\nabuseipdb_max_age_days = 0\n",
            "[settings]\nconcurrency = 0\n",
            "[scoring]\nmalicious = 30\nsuspicious = 50\n",
            "not toml = = =",
        ] {
            fs::write(&path, body).unwrap();
            assert!(Config::load_from(&path).is_err(), "{body}");
        }
        let mut c = Config::default();
        assert!(c.set_key("nope", "x").is_err());
        assert!(c.set_key("otx", "  ").is_err());
    }
}
