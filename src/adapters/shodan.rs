//! Shodan API adapter.
//!
//! Queries Shodan InternetDB (free, no key required) first, then falls back
//! to the full Shodan API if a key is configured.

use anyhow::{Context, Result};
use reqwest::Client;
use std::time::Duration;

use crate::models::ShodanData;

const INTERNETDB_BASE: &str = "https://internetdb.shodan.io";
const SHODAN_API_BASE: &str = "https://api.shodan.io";

/// Fetch intelligence for an IP address from Shodan.
///
/// Tries InternetDB (free) first, falls back to the full API if a key is provided.
pub async fn fetch_shodan_data(
    client: &Client,
    ip: &str,
    api_key: Option<&str>,
    timeout: Duration,
) -> Result<ShodanData> {
    // Try InternetDB first (free, no key required)
    match fetch_internetdb(client, ip, timeout).await {
        Ok(data) => return Ok(data),
        Err(_) => {
            // InternetDB failed or returned 404 -- try full API
        }
    }

    // Fall back to full Shodan API
    if let Some(key) = api_key {
        return fetch_full_api(client, ip, key, timeout).await;
    }

    anyhow::bail!("Shodan: IP not found in InternetDB and no API key configured")
}

/// Query the free Shodan InternetDB endpoint.
async fn fetch_internetdb(client: &Client, ip: &str, timeout: Duration) -> Result<ShodanData> {
    let url = format!("{}/{}", INTERNETDB_BASE, ip);

    let resp = client
        .get(&url)
        .header("Accept", "application/json")
        .timeout(timeout)
        .send()
        .await
        .context("Shodan InternetDB: network error")?;

    if resp.status() == reqwest::StatusCode::NOT_FOUND {
        anyhow::bail!("Shodan InternetDB: IP not found");
    }

    if !resp.status().is_success() {
        anyhow::bail!(
            "Shodan InternetDB: {} {}",
            resp.status().as_u16(),
            resp.status().canonical_reason().unwrap_or("Unknown")
        );
    }

    let raw: serde_json::Value = resp.json().await.context("Shodan InternetDB: invalid JSON")?;

    Ok(parse_internetdb_response(&raw))
}

/// Query the full Shodan host API.
async fn fetch_full_api(
    client: &Client,
    ip: &str,
    api_key: &str,
    timeout: Duration,
) -> Result<ShodanData> {
    let url = format!("{}/shodan/host/{}?key={}", SHODAN_API_BASE, ip, api_key);

    let resp = client
        .get(&url)
        .header("Accept", "application/json")
        .timeout(timeout)
        .send()
        .await
        .context("Shodan API: network error")?;

    match resp.status().as_u16() {
        200 => {}
        403 => anyhow::bail!("Shodan API: 403 Forbidden - Invalid API key or insufficient credits"),
        429 => anyhow::bail!("Shodan API: 429 Too Many Requests - Rate limit exceeded"),
        404 => anyhow::bail!("Shodan API: IP not found"),
        code => {
            anyhow::bail!(
                "Shodan API: {} {}",
                code,
                resp.status().canonical_reason().unwrap_or("Unknown")
            );
        }
    }

    let raw: serde_json::Value = resp.json().await.context("Shodan API: invalid JSON")?;

    Ok(parse_full_api_response(&raw))
}

fn parse_internetdb_response(raw: &serde_json::Value) -> ShodanData {
    ShodanData {
        source: "internetdb".to_string(),
        ports: raw
            .get("ports")
            .and_then(|v| serde_json::from_value(v.clone()).ok()),
        hostnames: raw
            .get("hostnames")
            .and_then(|v| serde_json::from_value(v.clone()).ok()),
        cpes: raw
            .get("cpes")
            .and_then(|v| serde_json::from_value(v.clone()).ok()),
        vulns: raw
            .get("vulns")
            .and_then(|v| serde_json::from_value(v.clone()).ok()),
        tags: raw
            .get("tags")
            .and_then(|v| serde_json::from_value(v.clone()).ok()),
        isp: None,
        org: None,
        os: None,
        raw: Some(raw.clone()),
    }
}

fn parse_full_api_response(raw: &serde_json::Value) -> ShodanData {
    ShodanData {
        source: "full_api".to_string(),
        ports: raw
            .get("ports")
            .and_then(|v| serde_json::from_value(v.clone()).ok()),
        hostnames: raw
            .get("hostnames")
            .and_then(|v| serde_json::from_value(v.clone()).ok()),
        cpes: raw
            .get("cpes")
            .and_then(|v| serde_json::from_value(v.clone()).ok()),
        vulns: raw
            .get("vulns")
            .and_then(|v| serde_json::from_value(v.clone()).ok()),
        tags: raw
            .get("tags")
            .and_then(|v| serde_json::from_value(v.clone()).ok()),
        isp: raw.get("isp").and_then(|v| v.as_str()).map(String::from),
        org: raw.get("org").and_then(|v| v.as_str()).map(String::from),
        os: raw.get("os").and_then(|v| v.as_str()).map(String::from),
        raw: Some(raw.clone()),
    }
}
