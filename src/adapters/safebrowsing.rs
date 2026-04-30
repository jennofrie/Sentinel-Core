//! Google Safe Browsing API adapter.
//!
//! Checks URLs and domains against Google's Safe Browsing threat lists.
//! Only applicable to domains/URLs, not raw IP addresses.

use anyhow::{Context, Result};
use reqwest::Client;
use serde_json::json;
use std::time::Duration;

use crate::models::SafeBrowsingData;

const SAFEBROWSING_API_BASE: &str = "https://safebrowsing.googleapis.com/v4/threatMatches:find";

/// Fetch Safe Browsing threat data for a domain or URL.
pub async fn fetch_safebrowsing_data(
    client: &Client,
    query: &str,
    api_key: &str,
    timeout: Duration,
) -> Result<SafeBrowsingData> {
    // Ensure the query has a protocol prefix
    let url_to_check = if query.starts_with("http://") || query.starts_with("https://") {
        query.to_string()
    } else {
        format!("https://{}", query)
    };

    let api_url = format!("{}?key={}", SAFEBROWSING_API_BASE, api_key);

    let body = json!({
        "client": {
            "clientId": "sentinel-core",
            "clientVersion": "2.0.0"
        },
        "threatInfo": {
            "threatTypes": [
                "MALWARE",
                "SOCIAL_ENGINEERING",
                "UNWANTED_SOFTWARE",
                "POTENTIALLY_HARMFUL_APPLICATION"
            ],
            "platformTypes": ["ANY_PLATFORM"],
            "threatEntryTypes": ["URL"],
            "threatEntries": [
                { "url": url_to_check }
            ]
        }
    });

    let resp = client
        .post(&api_url)
        .json(&body)
        .timeout(timeout)
        .send()
        .await
        .context("Google Safe Browsing API: network error")?;

    match resp.status().as_u16() {
        200 => {}
        400 => anyhow::bail!("Google Safe Browsing API: 400 Bad Request - Invalid query format"),
        403 => {
            anyhow::bail!(
                "Google Safe Browsing API: 403 Forbidden - Invalid API key or quota exceeded"
            )
        }
        429 => {
            anyhow::bail!("Google Safe Browsing API: 429 Too Many Requests - Rate limit exceeded")
        }
        code => {
            anyhow::bail!(
                "Google Safe Browsing API: {} {}",
                code,
                resp.status().canonical_reason().unwrap_or("Unknown")
            );
        }
    }

    let raw: serde_json::Value = resp
        .json()
        .await
        .context("Google Safe Browsing API: invalid JSON")?;

    let matches = raw.get("matches").and_then(|m| m.as_array());

    match matches {
        Some(m) if !m.is_empty() => {
            let threat_types: Vec<String> = m
                .iter()
                .filter_map(|entry| entry.get("threatType").and_then(|t| t.as_str()))
                .map(String::from)
                .collect();

            let platform_types: Vec<String> = m
                .iter()
                .filter_map(|entry| entry.get("platformType").and_then(|t| t.as_str()))
                .map(String::from)
                .collect();

            Ok(SafeBrowsingData {
                safe: false,
                checked_url: url_to_check,
                threat_types,
                platform_types,
            })
        }
        _ => Ok(SafeBrowsingData {
            safe: true,
            checked_url: url_to_check,
            threat_types: vec![],
            platform_types: vec![],
        }),
    }
}
