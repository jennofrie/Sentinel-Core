//! Configuration management for Sentinel-Core.
//!
//! API keys and settings are stored in `~/.sentinel-core/config.toml`.
//! Keys can also be provided via environment variables which take precedence.

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

/// Configuration file structure stored in ~/.sentinel-core/config.toml
#[derive(Debug, Serialize, Deserialize, Default, Clone)]
pub struct Config {
    #[serde(default)]
    pub api_keys: ApiKeys,
    #[serde(default)]
    pub settings: Settings,
}

/// API keys for each intelligence source
#[derive(Debug, Serialize, Deserialize, Default, Clone)]
pub struct ApiKeys {
    pub shodan: Option<String>,
    pub virustotal: Option<String>,
    pub abuseipdb: Option<String>,
    pub safebrowsing: Option<String>,
}

/// General settings
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Settings {
    /// Request timeout in seconds
    pub timeout_secs: u64,
    /// Maximum retries per API call
    pub max_retries: u32,
    /// AbuseIPDB max age in days for reports
    pub abuseipdb_max_age_days: u32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            timeout_secs: 30,
            max_retries: 3,
            abuseipdb_max_age_days: 90,
        }
    }
}

impl Config {
    /// Returns the path to the config directory (~/.sentinel-core/)
    pub fn config_dir() -> Result<PathBuf> {
        let home = dirs::home_dir().context("Could not determine home directory")?;
        Ok(home.join(".sentinel-core"))
    }

    /// Returns the path to the config file (~/.sentinel-core/config.toml)
    pub fn config_path() -> Result<PathBuf> {
        Ok(Self::config_dir()?.join("config.toml"))
    }

    /// Load configuration from file and environment variables.
    /// Environment variables take precedence over file values.
    pub fn load() -> Result<Self> {
        let path = Self::config_path()?;
        let mut config = if path.exists() {
            let content = fs::read_to_string(&path)
                .with_context(|| format!("Failed to read config file: {}", path.display()))?;
            toml::from_str(&content)
                .with_context(|| format!("Failed to parse config file: {}", path.display()))?
        } else {
            Config::default()
        };

        // Environment variables override file config
        if let Ok(val) = std::env::var("SHODAN_API_KEY") {
            config.api_keys.shodan = Some(val);
        }
        if let Ok(val) = std::env::var("VIRUSTOTAL_API_KEY") {
            config.api_keys.virustotal = Some(val);
        }
        if let Ok(val) = std::env::var("ABUSEIPDB_API_KEY") {
            config.api_keys.abuseipdb = Some(val);
        }
        if let Ok(val) = std::env::var("GOOGLE_SAFEBROWSING_API_KEY") {
            config.api_keys.safebrowsing = Some(val);
        }

        Ok(config)
    }

    /// Save configuration to file, creating the directory if needed.
    pub fn save(&self) -> Result<()> {
        let dir = Self::config_dir()?;
        fs::create_dir_all(&dir)
            .with_context(|| format!("Failed to create config directory: {}", dir.display()))?;

        let path = Self::config_path()?;
        let content = toml::to_string_pretty(self)
            .context("Failed to serialize configuration")?;

        fs::write(&path, &content)
            .with_context(|| format!("Failed to write config file: {}", path.display()))?;

        Ok(())
    }

    /// Set a specific API key by name. Valid names: shodan, virustotal, abuseipdb, safebrowsing.
    pub fn set_key(&mut self, name: &str, value: &str) -> Result<()> {
        match name.to_lowercase().as_str() {
            "shodan" => self.api_keys.shodan = Some(value.to_string()),
            "virustotal" => self.api_keys.virustotal = Some(value.to_string()),
            "abuseipdb" => self.api_keys.abuseipdb = Some(value.to_string()),
            "safebrowsing" => self.api_keys.safebrowsing = Some(value.to_string()),
            _ => anyhow::bail!(
                "Unknown key '{}'. Valid keys: shodan, virustotal, abuseipdb, safebrowsing",
                name
            ),
        }
        self.save()?;
        Ok(())
    }

    /// Get the effective API key for a source (env var overrides config file).
    pub fn get_key(&self, name: &str) -> Option<String> {
        let env_var = match name.to_lowercase().as_str() {
            "shodan" => "SHODAN_API_KEY",
            "virustotal" => "VIRUSTOTAL_API_KEY",
            "abuseipdb" => "ABUSEIPDB_API_KEY",
            "safebrowsing" => "GOOGLE_SAFEBROWSING_API_KEY",
            _ => return None,
        };

        // Environment variable takes precedence
        if let Ok(val) = std::env::var(env_var) {
            if !val.is_empty() {
                return Some(val);
            }
        }

        // Fall back to config file
        match name.to_lowercase().as_str() {
            "shodan" => self.api_keys.shodan.clone(),
            "virustotal" => self.api_keys.virustotal.clone(),
            "abuseipdb" => self.api_keys.abuseipdb.clone(),
            "safebrowsing" => self.api_keys.safebrowsing.clone(),
            _ => None,
        }
    }

    /// Returns a list of configured sources and their status.
    pub fn source_status(&self) -> Vec<(&str, bool)> {
        vec![
            ("Shodan", self.get_key("shodan").is_some()),
            ("VirusTotal", self.get_key("virustotal").is_some()),
            ("AbuseIPDB", self.get_key("abuseipdb").is_some()),
            ("Safe Browsing", self.get_key("safebrowsing").is_some()),
        ]
    }
}
