//! AbuseIPDB API adapter.
//!
//! Checks IP addresses against AbuseIPDB's abuse database.
//! For domains, resolves them to IPs first using DNS.

use anyhow::{Context, Result};
use reqwest::Client;
use std::time::Duration;
use trust_dns_resolver::config::{ResolverConfig, ResolverOpts};
use trust_dns_resolver::TokioAsyncResolver;

use crate::models::AbuseIpdbData;

const ABUSEIPDB_API_BASE: &str = "https://api.abuseipdb.com/api/v2/check";

/// Fetch AbuseIPDB data for an IP or domain.
///
/// If `query` is a domain, it will be resolved to an IP address first.
pub async fn fetch_abuseipdb_data(
    client: &Client,
    query: &str,
    api_key: &str,
    timeout: Duration,
    max_age_days: u32,
) -> Result<AbuseIpdbData> {
    let is_ip = is_ipv4(query);

    if is_ip {
        fetch_for_ip(client, query, api_key, timeout, max_age_days, None).await
    } else {
        fetch_for_domain(client, query, api_key, timeout, max_age_days).await
    }
}

/// Check an IP address directly.
async fn fetch_for_ip(
    client: &Client,
    ip: &str,
    api_key: &str,
    timeout: Duration,
    max_age_days: u32,
    original_domain: Option<&str>,
) -> Result<AbuseIpdbData> {
    let resp = client
        .get(ABUSEIPDB_API_BASE)
        .query(&[
            ("key", api_key),
            ("ipAddress", ip),
            ("maxAgeInDays", &max_age_days.to_string()),
            ("verbose", ""),
        ])
        .header("Accept", "application/json")
        .timeout(timeout)
        .send()
        .await
        .context("AbuseIPDB API: network error")?;

    match resp.status().as_u16() {
        200 => {}
        401 => anyhow::bail!("AbuseIPDB API: 401 Unauthorized - Invalid API key"),
        403 => anyhow::bail!("AbuseIPDB API: 403 Forbidden - API key lacks required permissions"),
        422 => anyhow::bail!("AbuseIPDB API: 422 Unprocessable Entity - Invalid IP address format"),
        429 => anyhow::bail!("AbuseIPDB API: 429 Too Many Requests - Rate limit exceeded"),
        code => {
            anyhow::bail!(
                "AbuseIPDB API: {} {}",
                code,
                resp.status().canonical_reason().unwrap_or("Unknown")
            );
        }
    }

    let raw: serde_json::Value = resp.json().await.context("AbuseIPDB API: invalid JSON")?;

    // Check for API-level errors
    if let Some(errors) = raw.get("errors") {
        anyhow::bail!("AbuseIPDB API: {}", errors);
    }

    let data = raw
        .get("data")
        .cloned()
        .unwrap_or(serde_json::Value::Null);

    Ok(AbuseIpdbData {
        ip_address: data
            .get("ipAddress")
            .and_then(|v| v.as_str())
            .map(String::from),
        is_whitelisted: data
            .get("isWhitelisted")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
        abuse_confidence_score: data
            .get("abuseConfidenceScore")
            .and_then(|v| v.as_u64())
            .unwrap_or(0) as u32,
        country_code: data
            .get("countryCode")
            .and_then(|v| v.as_str())
            .map(String::from),
        isp: data.get("isp").and_then(|v| v.as_str()).map(String::from),
        domain: data
            .get("domain")
            .and_then(|v| v.as_str())
            .map(String::from),
        usage_type: data
            .get("usageType")
            .and_then(|v| v.as_str())
            .map(String::from),
        total_reports: data
            .get("totalReports")
            .and_then(|v| v.as_u64())
            .unwrap_or(0) as u32,
        num_distinct_users: data
            .get("numDistinctUsers")
            .and_then(|v| v.as_u64())
            .unwrap_or(0) as u32,
        resolved_ip: original_domain.map(|_| ip.to_string()),
        original_domain: original_domain.map(String::from),
    })
}

/// Resolve a domain to an IP and then check it.
async fn fetch_for_domain(
    client: &Client,
    domain: &str,
    api_key: &str,
    timeout: Duration,
    max_age_days: u32,
) -> Result<AbuseIpdbData> {
    let clean_domain = domain
        .trim_start_matches("https://")
        .trim_start_matches("http://")
        .split('/')
        .next()
        .unwrap_or(domain);

    let resolved_ip = resolve_domain(clean_domain).await?;

    fetch_for_ip(
        client,
        &resolved_ip,
        api_key,
        timeout,
        max_age_days,
        Some(clean_domain),
    )
    .await
}

/// Resolve a domain name to an IPv4 address.
async fn resolve_domain(domain: &str) -> Result<String> {
    let resolver =
        TokioAsyncResolver::tokio(ResolverConfig::default(), ResolverOpts::default());

    // Try IPv4 first
    if let Ok(lookup) = resolver.ipv4_lookup(domain).await {
        if let Some(addr) = lookup.iter().next() {
            return Ok(addr.to_string());
        }
    }

    // Fall back to IPv6
    if let Ok(lookup) = resolver.ipv6_lookup(domain).await {
        if let Some(addr) = lookup.iter().next() {
            return Ok(addr.to_string());
        }
    }

    anyhow::bail!(
        "AbuseIPDB: Failed to resolve domain '{}' to an IP address",
        domain
    )
}

fn is_ipv4(s: &str) -> bool {
    let parts: Vec<&str> = s.trim().split('.').collect();
    parts.len() == 4 && parts.iter().all(|p| p.parse::<u8>().is_ok())
}
