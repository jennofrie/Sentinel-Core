//! Google Safe Browsing v4 Lookup API.

use serde_json::json;

use super::{require_key, Answer, Ctx, Query};
use crate::http::SourceError;
use crate::scoring::{Finding, Level};
use crate::target::Target;

const ID: &str = "safebrowsing";

pub async fn query(ctx: &Ctx, q: &Query) -> Result<Answer, SourceError> {
    let key = require_key(ctx, ID)?;
    let check = match &q.target {
        Target::Url(u) => u.to_string(),
        Target::Domain(d) => format!("http://{d}/"),
        _ => {
            return Err(SourceError::Parse(
                "Safe Browsing checks URLs and domains".into(),
            ))
        }
    };
    let url = format!("{}/threatMatches:find", ctx.endpoints.safebrowsing);
    let body = json!({
        "client": {"clientId": "sentinel-core", "clientVersion": env!("CARGO_PKG_VERSION")},
        "threatInfo": {
            "threatTypes": ["MALWARE", "SOCIAL_ENGINEERING", "UNWANTED_SOFTWARE", "POTENTIALLY_HARMFUL_APPLICATION"],
            "platformTypes": ["ANY_PLATFORM"],
            "threatEntryTypes": ["URL"],
            "threatEntries": [{"url": check}]
        }
    });
    let resp = ctx
        .http
        .json(ID, |c| {
            c.post(&url).query(&[("key", key.as_str())]).json(&body)
        })
        .await?
        .unwrap_or_default();
    Ok(interpret(&resp, &check))
}

pub fn interpret(resp: &serde_json::Value, checked: &str) -> Answer {
    let mut types: Vec<String> = resp
        .get("matches")
        .and_then(|m| m.as_array())
        .map(|m| {
            m.iter()
                .filter_map(|e| {
                    e.get("threatType")
                        .and_then(|t| t.as_str())
                        .map(str::to_string)
                })
                .collect()
        })
        .unwrap_or_default();
    types.sort();
    types.dedup();
    let finding = if types.is_empty() {
        Finding::new(ID, Level::Benign, 0, "not on Safe Browsing lists")
    } else {
        let score = types
            .iter()
            .map(|t| match t.as_str() {
                "MALWARE" => 90,
                "SOCIAL_ENGINEERING" => 88,
                "UNWANTED_SOFTWARE" => 65,
                _ => 55,
            })
            .max()
            .unwrap_or(55);
        let level = if score >= 70 {
            Level::Malicious
        } else {
            Level::Suspicious
        };
        Finding::new(ID, level, score, format!("listed: {}", types.join(", ")))
    };
    Answer::new(
        vec![finding],
        json!({"checked_url": checked, "safe": types.is_empty(), "threat_types": types}),
    )
}
