//! Scan orchestration: resolve, fan out to sources, cache, and assess.

use std::collections::BTreeMap;
use std::net::IpAddr;

use futures::stream::{self, StreamExt};
use serde::{Deserialize, Serialize};

use crate::feeds;
use crate::http::SourceError;
use crate::scoring::{Assessment, Contribution, Finding, Verdict};
use crate::sources::{registry, Answer, Ctx, Query, Source};
use crate::target::{non_routable_reason, Target, TargetKind};

/// Which sources to use.
#[derive(Debug, Clone, Default)]
pub struct Selection {
    /// Only these source IDs (empty = all enabled).
    pub only: Vec<String>,
    /// Skip these source IDs.
    pub skip: Vec<String>,
    /// Local blocklists only: no network lookups.
    pub offline: bool,
}

impl Selection {
    fn wants(&self, id: &str, disabled: &[String]) -> bool {
        if self.offline && id != feeds::ID {
            return false;
        }
        if !self.only.is_empty() {
            return self.only.iter().any(|s| s == id);
        }
        !self.skip.iter().any(|s| s == id) && !disabled.iter().any(|s| s == id)
    }
}

/// Coverage: how many sources answered out of those queried.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Coverage {
    pub answered: usize,
    pub queried: usize,
}

/// The result for one indicator.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Report {
    pub target: String,
    pub target_type: TargetKind,
    pub verdict: Verdict,
    pub risk_score: u32,
    pub summary: String,
    pub coverage: Coverage,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub resolved_ips: Vec<IpAddr>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub notes: Vec<String>,
    pub findings: Vec<Finding>,
    /// Normalised data per source.
    pub sources: BTreeMap<String, serde_json::Value>,
    /// Sources that failed: "source: message".
    pub errors: Vec<String>,
    /// Sources skipped for lack of an API key.
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub not_configured: Vec<String>,
    /// Per-finding contributions (with --explain).
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub explain: Option<Vec<Contribution>>,
    pub scanned_at: String,
}

impl Report {
    pub fn defang(&mut self) {
        self.target = crate::target::defang(&self.target);
    }
}

/// Resolve a domain to its public addresses (system resolver).
async fn resolve(host: &str) -> Vec<IpAddr> {
    match tokio::time::timeout(
        std::time::Duration::from_secs(5),
        tokio::net::lookup_host((host, 0)),
    )
    .await
    {
        Ok(Ok(addrs)) => {
            let mut ips: Vec<IpAddr> = addrs.map(|a| a.ip()).collect();
            ips.sort_by_key(|ip| (ip.is_ipv6(), *ip));
            ips.dedup();
            ips
        }
        _ => vec![],
    }
}

/// Run one source with caching.
async fn run_source(ctx: &Ctx, src: &Source, q: &Query) -> Result<Answer, SourceError> {
    let key = src.cache_key(q);
    if let Some(v) = ctx.cache.get(src.id, &key) {
        if let Ok(a) = serde_json::from_value::<Answer>(v) {
            return Ok(a);
        }
    }
    if src.key_required && src.key.is_some_and(|k| ctx.config.get_key(k).is_none()) {
        return Err(SourceError::NoKey);
    }
    let a = (src.query)(ctx, q).await?;
    if let Ok(v) = serde_json::to_value(&a) {
        ctx.cache.put(src.id, &key, &v);
    }
    Ok(a)
}

/// Scan one target.
pub async fn scan(ctx: &Ctx, target: &Target, sel: &Selection, explain: bool) -> Report {
    let mut notes = Vec::new();
    let mut resolved = Vec::new();

    if let Some(ip) = target.ip() {
        if let Some(reason) = non_routable_reason(&ip) {
            notes.push(format!(
                "{ip} is {reason}; public intelligence sources have no data for it"
            ));
            return finish(
                ctx,
                target,
                vec![],
                BTreeMap::new(),
                vec![],
                vec![],
                notes,
                resolved,
                Coverage::default(),
                explain,
            );
        }
    }
    if let (Some(host), None) = (target.domain(), target.ip()) {
        if !sel.offline {
            resolved = resolve(&host).await;
            resolved.retain(|ip| non_routable_reason(ip).is_none());
            if resolved.is_empty() {
                notes.push(format!(
                    "{host} did not resolve to a public address; IP-based sources skipped"
                ));
            }
        }
    }
    let q = Query {
        target: target.clone(),
        ip: resolved.first().copied(),
    };

    let disabled = &ctx.config.disabled_sources;
    let sources: Vec<Source> = registry()
        .into_iter()
        .filter(|s| sel.wants(s.id, disabled) && s.applies(&q))
        .collect();

    let mut findings = Vec::new();
    let mut data = BTreeMap::new();
    let mut errors = Vec::new();
    let mut not_configured = Vec::new();
    let mut coverage = Coverage::default();

    let results = futures::future::join_all(sources.iter().map(|s| run_source(ctx, s, &q))).await;
    for (src, res) in sources.iter().zip(results) {
        match res {
            Ok(a) => {
                coverage.queried += 1;
                coverage.answered += 1;
                findings.extend(a.findings);
                data.insert(src.id.to_string(), a.data);
            }
            Err(e) if e.is_not_configured() => not_configured.push(src.id.to_string()),
            Err(e) => {
                coverage.queried += 1;
                errors.push(format!("{}: {e}", src.name));
            }
        }
    }

    // Offline blocklists.
    if sel.wants(feeds::ID, disabled) {
        match &ctx.feeds {
            Some(f) => {
                let a = f.check(target, q.ip);
                coverage.queried += 1;
                coverage.answered += 1;
                findings.extend(a.findings);
                data.insert(feeds::ID.to_string(), a.data);
                if let Some(oldest) = f.oldest() {
                    let days = jiff::Timestamp::now().duration_since(oldest).as_secs() / 86_400;
                    if days >= 7 {
                        notes.push(format!(
                            "blocklists are {days} days old; run `sentinel-core update`"
                        ));
                    }
                }
            }
            None if sel.offline => {
                notes.push("no blocklists downloaded; run `sentinel-core update`".into())
            }
            None => {}
        }
    }

    finish(
        ctx,
        target,
        findings,
        data,
        errors,
        not_configured,
        notes,
        resolved,
        coverage,
        explain,
    )
}

#[allow(clippy::too_many_arguments)]
fn finish(
    ctx: &Ctx,
    target: &Target,
    findings: Vec<Finding>,
    sources: BTreeMap<String, serde_json::Value>,
    errors: Vec<String>,
    not_configured: Vec<String>,
    notes: Vec<String>,
    resolved_ips: Vec<IpAddr>,
    coverage: Coverage,
    explain: bool,
) -> Report {
    let Assessment {
        verdict,
        risk_score,
        contributions,
        summary,
    } = ctx.config.scoring.assess(&findings);
    let summary = if verdict == Verdict::Unknown && !notes.is_empty() {
        notes[0].clone()
    } else {
        summary
    };
    Report {
        target: target.to_string(),
        target_type: target.kind(),
        verdict,
        risk_score,
        summary,
        coverage,
        resolved_ips,
        notes,
        findings,
        sources,
        errors,
        not_configured,
        explain: explain.then_some(contributions),
        scanned_at: jiff::Timestamp::now()
            .round(jiff::Unit::Second)
            .unwrap_or_else(|_| jiff::Timestamp::now())
            .to_string(),
    }
}

/// Scan many targets with bounded concurrency, yielding reports in input order.
pub fn scan_many<'a>(
    ctx: &'a Ctx,
    targets: Vec<Target>,
    sel: &'a Selection,
    explain: bool,
    concurrency: usize,
) -> impl futures::Stream<Item = Report> + 'a {
    stream::iter(targets)
        .map(move |t| async move { scan(ctx, &t, sel, explain).await })
        .buffered(concurrency.max(1))
}
