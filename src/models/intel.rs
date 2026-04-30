//! Threat intelligence data models.
//!
//! These types represent the unified output from aggregating
//! multiple intelligence sources into a single threat assessment.

use serde::{Deserialize, Serialize};

/// Overall threat verdict for a target
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum ThreatVerdict {
    #[serde(rename = "SAFE")]
    Safe,
    #[serde(rename = "MALICIOUS")]
    Malicious,
}

impl std::fmt::Display for ThreatVerdict {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ThreatVerdict::Safe => write!(f, "SAFE"),
            ThreatVerdict::Malicious => write!(f, "MALICIOUS"),
        }
    }
}

/// Aggregated threat intelligence result from all sources
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThreatResult {
    /// The queried IP address or domain
    pub target: String,
    /// Whether the target is an IP address or domain
    pub target_type: TargetType,
    /// Overall verdict based on risk assessment
    pub verdict: ThreatVerdict,
    /// Overall risk score (0-100)
    pub risk_score: u32,
    /// Data from each intelligence source
    pub sources: SourceData,
    /// Errors encountered during collection (partial results are still returned)
    pub errors: Vec<String>,
}

/// Type of the scan target
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum TargetType {
    #[serde(rename = "ip")]
    Ip,
    #[serde(rename = "domain")]
    Domain,
}

impl std::fmt::Display for TargetType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TargetType::Ip => write!(f, "IP Address"),
            TargetType::Domain => write!(f, "Domain"),
        }
    }
}

/// Raw data from each intelligence source (None if unavailable or errored)
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SourceData {
    pub virustotal: Option<VirusTotalData>,
    pub shodan: Option<ShodanData>,
    pub safebrowsing: Option<SafeBrowsingData>,
    pub abuseipdb: Option<AbuseIpdbData>,
}

// ---------------------------------------------------------------------------
// VirusTotal
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VirusTotalData {
    /// Analysis statistics
    pub stats: Option<VtAnalysisStats>,
    /// Reputation score (-100 to 100, lower = worse)
    pub reputation: Option<i64>,
    /// AS owner
    pub as_owner: Option<String>,
    /// Country (full name or ISO code)
    pub country: Option<String>,
    /// Country ISO code
    pub country_code: Option<String>,
    /// City
    pub city: Option<String>,
    /// Raw JSON for full details
    #[serde(skip_serializing_if = "Option::is_none")]
    pub raw: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VtAnalysisStats {
    pub harmless: u32,
    pub malicious: u32,
    pub suspicious: u32,
    pub undetected: u32,
}

impl VtAnalysisStats {
    pub fn total(&self) -> u32 {
        self.harmless + self.malicious + self.suspicious + self.undetected
    }

    /// Detection ratio string, e.g. "3/70"
    pub fn detection_ratio(&self) -> String {
        format!("{}/{}", self.malicious, self.total())
    }
}

// ---------------------------------------------------------------------------
// Shodan
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShodanData {
    /// Data source ("internetdb" or "full_api")
    pub source: String,
    /// Open ports
    pub ports: Option<Vec<u16>>,
    /// Hostnames
    pub hostnames: Option<Vec<String>>,
    /// CPEs (Common Platform Enumeration)
    pub cpes: Option<Vec<String>>,
    /// Known vulnerabilities (CVE IDs)
    pub vulns: Option<Vec<String>>,
    /// Tags (e.g., "vpn", "cloud")
    pub tags: Option<Vec<String>>,
    /// ISP
    pub isp: Option<String>,
    /// Organization
    pub org: Option<String>,
    /// Operating system
    pub os: Option<String>,
    /// Raw JSON for full details
    #[serde(skip_serializing_if = "Option::is_none")]
    pub raw: Option<serde_json::Value>,
}

// ---------------------------------------------------------------------------
// Google Safe Browsing
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SafeBrowsingData {
    /// Whether the URL/domain is considered safe
    pub safe: bool,
    /// URL that was checked
    pub checked_url: String,
    /// Threat types found (e.g., MALWARE, SOCIAL_ENGINEERING)
    pub threat_types: Vec<String>,
    /// Platform types affected
    pub platform_types: Vec<String>,
}

// ---------------------------------------------------------------------------
// AbuseIPDB
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AbuseIpdbData {
    /// IP address checked
    pub ip_address: Option<String>,
    /// Whether the IP is whitelisted
    pub is_whitelisted: bool,
    /// Abuse confidence score (0-100)
    pub abuse_confidence_score: u32,
    /// Country code
    pub country_code: Option<String>,
    /// ISP
    pub isp: Option<String>,
    /// Domain
    pub domain: Option<String>,
    /// Usage type (e.g., "hosting", "isp")
    pub usage_type: Option<String>,
    /// Total number of reports
    pub total_reports: u32,
    /// Number of distinct reporters
    pub num_distinct_users: u32,
    /// If queried by domain, the resolved IP
    pub resolved_ip: Option<String>,
    /// If queried by domain, the original domain
    pub original_domain: Option<String>,
}
