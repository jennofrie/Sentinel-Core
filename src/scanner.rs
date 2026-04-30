//! Scan orchestrator.
//!
//! Coordinates concurrent queries to all intelligence sources,
//! aggregates results, and computes the unified threat score.

use anyhow::Result;
use reqwest::Client;
use std::time::Duration;
use tokio::time::sleep;

use crate::adapters::{abuseipdb, safebrowsing, shodan, virustotal};
use crate::config::Config;
use crate::models::*;

/// Run a full threat intelligence scan against all configured sources.
///
/// Sources are queried concurrently. Partial failures are captured in
/// `ThreatResult::errors` and do not prevent results from other sources
/// from being returned.
pub async fn scan(config: &Config, target: &str) -> Result<ThreatResult> {
    let target = target.trim().to_string();
    let target_type = classify_target(&target);
    let timeout = Duration::from_secs(config.settings.timeout_secs);
    let max_retries = config.settings.max_retries;

    let client = Client::builder()
        .timeout(timeout)
        .user_agent("sentinel-core/2.0.0")
        .build()?;

    let mut errors: Vec<String> = Vec::new();

    // Launch all queries concurrently
    let vt_key = config.get_key("virustotal");
    let shodan_key = config.get_key("shodan");
    let abuse_key = config.get_key("abuseipdb");
    let sb_key = config.get_key("safebrowsing");

    let vt_fut = async {
        match &vt_key {
            Some(key) => {
                let result = match target_type {
                    TargetType::Ip => {
                        retry(max_retries, || {
                            virustotal::fetch_virustotal_ip(&client, &target, key, timeout)
                        })
                        .await
                    }
                    TargetType::Domain => {
                        retry(max_retries, || {
                            virustotal::fetch_virustotal_domain(&client, &target, key, timeout)
                        })
                        .await
                    }
                };
                Some(result)
            }
            None => None,
        }
    };

    let shodan_fut = async {
        match target_type {
            TargetType::Ip => {
                let result = retry(max_retries, || {
                    shodan::fetch_shodan_data(
                        &client,
                        &target,
                        shodan_key.as_deref(),
                        timeout,
                    )
                })
                .await;
                Some(result)
            }
            TargetType::Domain => None, // Shodan only works with IPs
        }
    };

    let sb_fut = async {
        match (&target_type, &sb_key) {
            (TargetType::Domain, Some(key)) => {
                let result = retry(max_retries, || {
                    safebrowsing::fetch_safebrowsing_data(&client, &target, key, timeout)
                })
                .await;
                Some(result)
            }
            _ => None, // Safe Browsing only works with domains
        }
    };

    let abuse_fut = async {
        match &abuse_key {
            Some(key) => {
                let result = retry(max_retries, || {
                    abuseipdb::fetch_abuseipdb_data(
                        &client,
                        &target,
                        key,
                        timeout,
                        config.settings.abuseipdb_max_age_days,
                    )
                })
                .await;
                Some(result)
            }
            None => None,
        }
    };

    // Execute all concurrently
    let (vt_result, shodan_result, sb_result, abuse_result) =
        tokio::join!(vt_fut, shodan_fut, sb_fut, abuse_fut);

    // Process results, collecting errors for failed sources
    let vt_data = match vt_result {
        Some(Ok(data)) => Some(data),
        Some(Err(e)) => {
            errors.push(format!("VirusTotal: {}", e));
            None
        }
        None => {
            if vt_key.is_none() {
                errors.push("VirusTotal: API key not configured".to_string());
            }
            None
        }
    };

    let shodan_data = match shodan_result {
        Some(Ok(data)) => Some(data),
        Some(Err(e)) => {
            errors.push(format!("Shodan: {}", e));
            None
        }
        None => None, // Not applicable for domains
    };

    let sb_data = match sb_result {
        Some(Ok(data)) => Some(data),
        Some(Err(e)) => {
            errors.push(format!("Safe Browsing: {}", e));
            None
        }
        None => {
            if target_type == TargetType::Domain && sb_key.is_none() {
                errors.push("Safe Browsing: API key not configured".to_string());
            }
            None
        }
    };

    let abuse_data = match abuse_result {
        Some(Ok(data)) => Some(data),
        Some(Err(e)) => {
            errors.push(format!("AbuseIPDB: {}", e));
            None
        }
        None => {
            if abuse_key.is_none() {
                errors.push("AbuseIPDB: API key not configured".to_string());
            }
            None
        }
    };

    // Calculate composite risk score
    let risk_score = calculate_risk_score(&vt_data, &shodan_data, &sb_data, &abuse_data);
    let verdict = if risk_score >= 50 {
        ThreatVerdict::Malicious
    } else {
        ThreatVerdict::Safe
    };

    Ok(ThreatResult {
        target,
        target_type,
        verdict,
        risk_score,
        sources: SourceData {
            virustotal: vt_data,
            shodan: shodan_data,
            safebrowsing: sb_data,
            abuseipdb: abuse_data,
        },
        errors,
    })
}

/// Classify a query string as IP or domain.
fn classify_target(target: &str) -> TargetType {
    let parts: Vec<&str> = target.split('.').collect();
    if parts.len() == 4 && parts.iter().all(|p| p.parse::<u8>().is_ok()) {
        TargetType::Ip
    } else {
        TargetType::Domain
    }
}

/// Retry an async operation with exponential backoff.
async fn retry<F, Fut, T>(max_retries: u32, f: F) -> Result<T>
where
    F: Fn() -> Fut,
    Fut: std::future::Future<Output = Result<T>>,
{
    let mut last_err = None;

    for attempt in 0..=max_retries {
        match f().await {
            Ok(val) => return Ok(val),
            Err(e) => {
                last_err = Some(e);
                if attempt < max_retries {
                    // Exponential backoff: 1s, 2s, 4s, ...
                    let delay = Duration::from_secs(1 << attempt);
                    sleep(delay).await;
                }
            }
        }
    }

    Err(last_err.unwrap())
}

/// Calculate a composite risk score (0-100) from all available sources.
///
/// Uses a weighted formula: 70% max score + 30% average, matching the
/// original TypeScript implementation.
fn calculate_risk_score(
    vt: &Option<VirusTotalData>,
    shodan: &Option<ShodanData>,
    sb: &Option<SafeBrowsingData>,
    abuse: &Option<AbuseIpdbData>,
) -> u32 {
    let mut scores: Vec<f64> = Vec::new();

    // --- VirusTotal ---
    if let Some(vt_data) = vt {
        if let Some(ref stats) = vt_data.stats {
            let total = stats.total() as f64;
            if total > 0.0 {
                let mal = stats.malicious as f64;
                let sus = stats.suspicious as f64;
                let vt_score = ((mal * 2.0 + sus) / total * 100.0).round();
                scores.push(vt_score.min(100.0));
            }
        }
        if let Some(reputation) = vt_data.reputation {
            if reputation != 0 {
                let rep_score = (100.0 - reputation as f64).max(0.0).min(100.0);
                scores.push(rep_score);
            }
        }
    }

    // --- Shodan ---
    if let Some(shodan_data) = shodan {
        if let Some(ref vulns) = shodan_data.vulns {
            if !vulns.is_empty() {
                let vuln_score = (vulns.len() as f64 * 15.0).min(100.0);
                scores.push(vuln_score);
            }
        }
    }

    // --- Safe Browsing ---
    if let Some(sb_data) = sb {
        if !sb_data.safe && !sb_data.threat_types.is_empty() {
            let mut sb_score: f64 = 0.0;
            for threat_type in &sb_data.threat_types {
                let type_score = match threat_type.as_str() {
                    "MALWARE" => 90.0,
                    "SOCIAL_ENGINEERING" => 85.0,
                    "UNWANTED_SOFTWARE" => 60.0,
                    "POTENTIALLY_HARMFUL_APPLICATION" => 50.0,
                    _ => 40.0,
                };
                sb_score = sb_score.max(type_score);
            }
            if sb_score > 0.0 {
                scores.push(sb_score);
            }
        }
    }

    // --- AbuseIPDB ---
    if let Some(abuse_data) = abuse {
        if abuse_data.is_whitelisted {
            scores.push(0.0);
        } else if abuse_data.abuse_confidence_score > 0 {
            let confidence = abuse_data.abuse_confidence_score as f64;
            scores.push(confidence);

            if abuse_data.num_distinct_users > 10 {
                scores.push((confidence + 10.0).min(100.0));
            }
        }

        // Hosting providers carry slightly higher risk
        if let Some(ref usage) = abuse_data.usage_type {
            if usage.contains("hosting") || usage.contains("vpn") {
                let confidence = abuse_data.abuse_confidence_score as f64;
                scores.push((confidence + 5.0).min(100.0));
            }
        }
    }

    if scores.is_empty() {
        return 0;
    }

    // Weighted: 70% max + 30% average
    let max_score = scores.iter().cloned().fold(f64::MIN, f64::max);
    let avg_score: f64 = scores.iter().sum::<f64>() / scores.len() as f64;

    (max_score * 0.7 + avg_score * 0.3).round() as u32
}
