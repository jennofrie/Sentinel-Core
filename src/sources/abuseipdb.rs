//! AbuseIPDB v2 check endpoint.

use serde_json::json;

use super::{require_key, s, u, Answer, Ctx, Query};
use crate::http::SourceError;
use crate::scoring::{Finding, Level};

const ID: &str = "abuseipdb";

pub async fn query(ctx: &Ctx, q: &Query) -> Result<Answer, SourceError> {
    let key = require_key(ctx, ID)?;
    let ip = q
        .lookup_ip()
        .ok_or_else(|| SourceError::Parse("no IP address to check".into()))?;
    let url = format!("{}/check", ctx.endpoints.abuseipdb);
    let days = ctx.config.settings.abuseipdb_max_age_days.to_string();
    let ip_s = ip.to_string();
    let body = ctx
        .http
        .json(ID, |c| {
            c.get(&url)
                .header("Key", &key)
                .header("Accept", "application/json")
                .query(&[
                    ("ipAddress", ip_s.as_str()),
                    ("maxAgeInDays", days.as_str()),
                    ("verbose", ""),
                ])
        })
        .await?
        .ok_or(SourceError::Http(404))?;
    if let Some(errors) = body.get("errors") {
        return Err(SourceError::Parse(errors.to_string()));
    }
    Ok(interpret(&body, ctx.config.settings.abuseipdb_max_age_days))
}

pub fn interpret(body: &serde_json::Value, days: u32) -> Answer {
    let d = body.get("data").cloned().unwrap_or_default();
    let confidence = u(&d, "/abuseConfidenceScore").min(100) as u8;
    let reports = u(&d, "/totalReports");
    let users = u(&d, "/numDistinctUsers");
    let whitelisted = d
        .get("isWhitelisted")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let usage = s(&d, "/usageType");
    let isp = s(&d, "/isp");

    let mut findings = Vec::new();
    if whitelisted {
        findings.push(Finding::new(
            ID,
            Level::Benign,
            60,
            "on the AbuseIPDB allowlist",
        ));
    } else if confidence >= 75 {
        findings.push(Finding::new(ID, Level::Malicious, confidence, format!("abuse confidence {confidence}% ({reports} reports from {users} users, last {days} days)")));
    } else if confidence >= 25 {
        findings.push(Finding::new(
            ID,
            Level::Suspicious,
            confidence.max(40),
            format!("abuse confidence {confidence}% ({reports} reports from {users} users)"),
        ));
    } else if reports > 0 {
        findings.push(Finding::new(
            ID,
            Level::Suspicious,
            confidence.max(10),
            format!("{reports} reports, low confidence ({confidence}%)"),
        ));
    } else {
        findings.push(Finding::new(
            ID,
            Level::Benign,
            0,
            format!("no abuse reports in the last {days} days"),
        ));
    }
    if let Some(usage) = &usage {
        let lower = usage.to_ascii_lowercase();
        if lower.contains("hosting") || lower.contains("data center") {
            findings.push(Finding::info(ID, format!("usage type: {usage}")));
        }
    }
    let data = json!({
        "abuse_confidence_score": confidence,
        "total_reports": reports,
        "num_distinct_users": users,
        "is_whitelisted": whitelisted,
        "usage_type": usage,
        "isp": isp,
        "domain": s(&d, "/domain"),
        "country_code": s(&d, "/countryCode"),
        "is_tor": d.get("isTor"),
        "last_reported_at": s(&d, "/lastReportedAt"),
    });
    Answer::new(findings, data)
}
