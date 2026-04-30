//! VirusTotal API adapter.
//!
//! Queries VirusTotal v3 API for IP address and domain intelligence.

use anyhow::{Context, Result};
use reqwest::Client;
use std::time::Duration;

use crate::models::{VirusTotalData, VtAnalysisStats};

const VT_API_BASE: &str = "https://www.virustotal.com/api/v3";

/// Fetch IP address intelligence from VirusTotal.
pub async fn fetch_virustotal_ip(
    client: &Client,
    ip: &str,
    api_key: &str,
    timeout: Duration,
) -> Result<VirusTotalData> {
    let url = format!("{}/ip_addresses/{}", VT_API_BASE, ip);
    fetch_virustotal(client, &url, api_key, timeout).await
}

/// Fetch domain intelligence from VirusTotal.
pub async fn fetch_virustotal_domain(
    client: &Client,
    domain: &str,
    api_key: &str,
    timeout: Duration,
) -> Result<VirusTotalData> {
    let url = format!("{}/domains/{}", VT_API_BASE, domain);
    fetch_virustotal(client, &url, api_key, timeout).await
}

/// Shared fetch logic for VirusTotal endpoints.
async fn fetch_virustotal(
    client: &Client,
    url: &str,
    api_key: &str,
    timeout: Duration,
) -> Result<VirusTotalData> {
    let resp = client
        .get(url)
        .header("x-apikey", api_key)
        .timeout(timeout)
        .send()
        .await
        .context("VirusTotal API: network error")?;

    match resp.status().as_u16() {
        200 => {}
        404 => anyhow::bail!("VirusTotal API: resource not found"),
        403 => anyhow::bail!("VirusTotal API: 403 Forbidden - Invalid API key or rate limit exceeded"),
        429 => anyhow::bail!("VirusTotal API: 429 Too Many Requests - Rate limit exceeded"),
        code => {
            anyhow::bail!(
                "VirusTotal API: {} {}",
                code,
                resp.status().canonical_reason().unwrap_or("Unknown")
            );
        }
    }

    let raw: serde_json::Value = resp.json().await.context("VirusTotal API: invalid JSON")?;

    Ok(parse_response(&raw))
}

fn parse_response(raw: &serde_json::Value) -> VirusTotalData {
    let attributes = raw
        .pointer("/data/attributes")
        .cloned()
        .unwrap_or(serde_json::Value::Null);

    let stats = attributes.pointer("/last_analysis_stats").and_then(|s| {
        Some(VtAnalysisStats {
            harmless: s.get("harmless")?.as_u64()? as u32,
            malicious: s.get("malicious")?.as_u64()? as u32,
            suspicious: s.get("suspicious")?.as_u64()? as u32,
            undetected: s.get("undetected")?.as_u64()? as u32,
        })
    });

    VirusTotalData {
        stats,
        reputation: attributes
            .get("reputation")
            .and_then(|v| v.as_i64()),
        as_owner: attributes
            .get("as_owner")
            .and_then(|v| v.as_str())
            .map(String::from),
        country: attributes
            .get("country")
            .and_then(|v| v.as_str())
            .map(String::from),
        country_code: attributes
            .get("country_code")
            .and_then(|v| v.as_str())
            .map(String::from),
        city: attributes
            .get("city")
            .and_then(|v| v.as_str())
            .map(String::from),
        raw: Some(raw.clone()),
    }
}
