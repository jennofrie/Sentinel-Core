//! Intelligence sources and the registry that decides which apply to a target.

pub mod abusech;
pub mod abuseipdb;
pub mod greynoise;
pub mod hashlookup;
pub mod otx;
pub mod rdap;
pub mod safebrowsing;
pub mod shodan;
pub mod virustotal;

use std::net::IpAddr;
use std::sync::Arc;

use futures::future::BoxFuture;
use serde::{Deserialize, Serialize};

use crate::cache::Cache;
use crate::config::Config;
use crate::feeds::FeedSet;
use crate::http::{Http, SourceError};
use crate::scoring::Finding;
use crate::target::{Target, TargetKind};

/// Base URLs of every service; tests point them at a mock server.
#[derive(Debug, Clone)]
pub struct Endpoints {
    pub virustotal: String,
    pub abuseipdb: String,
    pub internetdb: String,
    pub shodan: String,
    pub safebrowsing: String,
    pub otx: String,
    pub greynoise: String,
    pub urlhaus: String,
    pub threatfox: String,
    pub malwarebazaar: String,
    pub hashlookup: String,
    pub rdap: String,
}

impl Default for Endpoints {
    fn default() -> Self {
        Self {
            virustotal: "https://www.virustotal.com/api/v3".into(),
            abuseipdb: "https://api.abuseipdb.com/api/v2".into(),
            internetdb: "https://internetdb.shodan.io".into(),
            shodan: "https://api.shodan.io".into(),
            safebrowsing: "https://safebrowsing.googleapis.com/v4".into(),
            otx: "https://otx.alienvault.com/api/v1".into(),
            greynoise: "https://api.greynoise.io/v3".into(),
            urlhaus: "https://urlhaus-api.abuse.ch/v1".into(),
            threatfox: "https://threatfox-api.abuse.ch/api/v1".into(),
            malwarebazaar: "https://mb-api.abuse.ch/api/v1".into(),
            hashlookup: "https://hashlookup.circl.lu".into(),
            rdap: "https://rdap.org".into(),
        }
    }
}

impl Endpoints {
    /// Every endpoint under one base URL (for tests).
    pub fn all_at(base: &str) -> Self {
        let b = base.trim_end_matches('/');
        Self {
            virustotal: format!("{b}/vt"),
            abuseipdb: format!("{b}/abuseipdb"),
            internetdb: format!("{b}/internetdb"),
            shodan: format!("{b}/shodan"),
            safebrowsing: format!("{b}/safebrowsing"),
            otx: format!("{b}/otx"),
            greynoise: format!("{b}/greynoise"),
            urlhaus: format!("{b}/urlhaus"),
            threatfox: format!("{b}/threatfox"),
            malwarebazaar: format!("{b}/malwarebazaar"),
            hashlookup: format!("{b}/hashlookup"),
            rdap: format!("{b}/rdap"),
        }
    }
}

/// Everything a source needs.
pub struct Ctx {
    pub http: Http,
    pub cache: Cache,
    pub config: Config,
    pub endpoints: Endpoints,
    pub feeds: Option<Arc<FeedSet>>,
}

/// What a source is asked about: the target plus the address a domain or URL
/// resolved to (used by IP-only sources).
#[derive(Debug, Clone)]
pub struct Query {
    pub target: Target,
    pub ip: Option<IpAddr>,
}

impl Query {
    /// The IP an IP-based source should look up.
    pub fn lookup_ip(&self) -> Option<IpAddr> {
        self.target.ip().or(self.ip)
    }
}

/// A source's answer: findings plus normalised data for JSON output.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Answer {
    pub findings: Vec<Finding>,
    pub data: serde_json::Value,
}

impl Answer {
    pub fn new(findings: Vec<Finding>, data: serde_json::Value) -> Self {
        Self { findings, data }
    }
}

type QueryFn = for<'a> fn(&'a Ctx, &'a Query) -> BoxFuture<'a, Result<Answer, SourceError>>;

/// A registered source.
pub struct Source {
    pub id: &'static str,
    pub name: &'static str,
    /// Config key required (`None` = works without one; some accept an optional key).
    pub key: Option<&'static str>,
    pub key_required: bool,
    pub kinds: &'static [TargetKind],
    /// Uses the resolved IP of domains and URLs.
    pub via_resolved_ip: bool,
    pub terms: &'static str,
    pub query: QueryFn,
}

impl Source {
    /// Whether this source applies to the query.
    pub fn applies(&self, q: &Query) -> bool {
        let kind = q.target.kind();
        if self.kinds.contains(&kind) {
            return match (self.id, &q.target) {
                // GreyNoise community and InternetDB are IPv4/any-IP only.
                ("greynoise", t) => matches!(t.ip(), Some(IpAddr::V4(_))),
                ("urlhaus", Target::Hash { kind, .. }) => *kind != crate::target::HashKind::Sha1,
                ("threatfox", Target::Hash { kind, .. }) => *kind != crate::target::HashKind::Sha1,
                ("rdap", t) => t.domain().is_some(),
                _ => true,
            };
        }
        if self.via_resolved_ip && matches!(kind, TargetKind::Domain | TargetKind::Url) {
            return match (self.id, q.lookup_ip()) {
                ("greynoise", Some(IpAddr::V4(_))) => true,
                ("greynoise", _) => false,
                (_, ip) => ip.is_some(),
            };
        }
        false
    }

    /// The cache key for a query (never includes API keys).
    pub fn cache_key(&self, q: &Query) -> String {
        if !self.kinds.contains(&q.target.kind()) {
            if let Some(ip) = q.lookup_ip() {
                return format!("ip:{ip}");
            }
        }
        format!("{:?}:{}", q.target.kind(), q.target)
    }
}

/// All network sources, in display order.
pub fn registry() -> Vec<Source> {
    use TargetKind::*;
    vec![
        Source {
            id: "virustotal",
            name: "VirusTotal",
            key: Some("virustotal"),
            key_required: true,
            kinds: &[Ip, Domain, Url, Hash],
            via_resolved_ip: false,
            terms: "public API: 4/min, 500/day, non-commercial",
            query: |c, q| Box::pin(virustotal::query(c, q)),
        },
        Source {
            id: "abuseipdb",
            name: "AbuseIPDB",
            key: Some("abuseipdb"),
            key_required: true,
            kinds: &[Ip],
            via_resolved_ip: true,
            terms: "free plan: 1,000 checks/day",
            query: |c, q| Box::pin(abuseipdb::query(c, q)),
        },
        Source {
            id: "shodan",
            name: "Shodan InternetDB",
            key: Some("shodan"),
            key_required: false,
            kinds: &[Ip],
            via_resolved_ip: true,
            terms: "InternetDB: free, non-commercial; full API with a key",
            query: |c, q| Box::pin(shodan::query(c, q)),
        },
        Source {
            id: "safebrowsing",
            name: "Google Safe Browsing",
            key: Some("safebrowsing"),
            key_required: true,
            kinds: &[Domain, Url],
            via_resolved_ip: false,
            terms: "non-commercial (use Web Risk commercially)",
            query: |c, q| Box::pin(safebrowsing::query(c, q)),
        },
        Source {
            id: "otx",
            name: "AlienVault OTX",
            key: Some("otx"),
            key_required: false,
            kinds: &[Ip, Domain, Url, Hash],
            via_resolved_ip: false,
            terms: "free; key optional",
            query: |c, q| Box::pin(otx::query(c, q)),
        },
        Source {
            id: "greynoise",
            name: "GreyNoise Community",
            key: Some("greynoise"),
            key_required: false,
            kinds: &[Ip],
            via_resolved_ip: true,
            terms: "community API: small daily quota; key optional",
            query: |c, q| Box::pin(greynoise::query(c, q)),
        },
        Source {
            id: "urlhaus",
            name: "URLhaus (abuse.ch)",
            key: Some("abusech"),
            key_required: true,
            kinds: &[Ip, Domain, Url, Hash],
            via_resolved_ip: false,
            terms: "free Auth-Key; fair use",
            query: |c, q| Box::pin(abusech::urlhaus(c, q)),
        },
        Source {
            id: "threatfox",
            name: "ThreatFox (abuse.ch)",
            key: Some("abusech"),
            key_required: true,
            kinds: &[Ip, Domain, Url, Hash],
            via_resolved_ip: false,
            terms: "free Auth-Key; fair use",
            query: |c, q| Box::pin(abusech::threatfox(c, q)),
        },
        Source {
            id: "malwarebazaar",
            name: "MalwareBazaar (abuse.ch)",
            key: Some("abusech"),
            key_required: true,
            kinds: &[Hash],
            via_resolved_ip: false,
            terms: "free Auth-Key; fair use",
            query: |c, q| Box::pin(abusech::malwarebazaar(c, q)),
        },
        Source {
            id: "hashlookup",
            name: "CIRCL hashlookup (known-good files)",
            key: None,
            key_required: false,
            kinds: &[Hash],
            via_resolved_ip: false,
            terms: "free",
            query: |c, q| Box::pin(hashlookup::query(c, q)),
        },
        Source {
            id: "rdap",
            name: "RDAP (domain registration)",
            key: None,
            key_required: false,
            kinds: &[Domain, Url],
            via_resolved_ip: false,
            terms: "free",
            query: |c, q| Box::pin(rdap::query(c, q)),
        },
    ]
}

/// Read a string at a JSON pointer.
pub(crate) fn s(v: &serde_json::Value, ptr: &str) -> Option<String> {
    v.pointer(ptr).and_then(|x| x.as_str()).map(str::to_string)
}

/// Read an unsigned integer at a JSON pointer.
pub(crate) fn u(v: &serde_json::Value, ptr: &str) -> u64 {
    v.pointer(ptr).and_then(|x| x.as_u64()).unwrap_or(0)
}

/// Percent-encode one path segment.
pub(crate) fn enc(s: &str) -> String {
    url::form_urlencoded::byte_serialize(s.as_bytes()).collect()
}

/// The key for a source, or NoKey.
pub(crate) fn require_key(ctx: &Ctx, name: &str) -> Result<String, SourceError> {
    ctx.config.get_key(name).ok_or(SourceError::NoKey)
}
