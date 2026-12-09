//! GreyNoise Community API: is this IP mass-scanning the internet, or a known
//! business service?

use serde_json::json;

use super::{s, Answer, Ctx, Query};
use crate::http::SourceError;
use crate::scoring::{Finding, Level};

const ID: &str = "greynoise";

pub async fn query(ctx: &Ctx, q: &Query) -> Result<Answer, SourceError> {
    let ip = q
        .lookup_ip()
        .ok_or_else(|| SourceError::Parse("no IP address to check".into()))?;
    let url = format!("{}/community/{ip}", ctx.endpoints.greynoise);
    let key = ctx.config.get_key(ID);
    let (status, body) = ctx
        .http
        .json_any(ID, |c| {
            let r = c.get(&url).header("Accept", "application/json");
            match &key {
                Some(k) => r.header("key", k),
                None => r,
            }
        })
        .await?;
    Ok(interpret(status, &body))
}

/// 404 is a valid answer: "not observed".
pub fn interpret(status: u16, body: &serde_json::Value) -> Answer {
    let noise = body.get("noise").and_then(|v| v.as_bool()).unwrap_or(false);
    let riot = body.get("riot").and_then(|v| v.as_bool()).unwrap_or(false);
    let class = s(body, "/classification").unwrap_or_default();
    let name = s(body, "/name").filter(|n| n != "unknown");
    let finding = if status == 404 || (!noise && !riot) {
        Finding::info(ID, "not observed scanning the internet")
    } else if riot {
        Finding::new(
            ID,
            Level::Benign,
            60,
            format!(
                "known business service{}",
                name.as_ref().map(|n| format!(": {n}")).unwrap_or_default()
            ),
        )
    } else {
        match class.as_str() {
            "malicious" => Finding::new(
                ID,
                Level::Malicious,
                75,
                "observed scanning or attacking the internet (classified malicious)",
            ),
            "benign" => Finding::new(
                ID,
                Level::Benign,
                50,
                format!(
                    "benign scanner{}",
                    name.as_ref().map(|n| format!(": {n}")).unwrap_or_default()
                ),
            ),
            _ => Finding::new(
                ID,
                Level::Suspicious,
                40,
                "observed mass-scanning the internet",
            ),
        }
    };
    let data = json!({
        "noise": noise,
        "riot": riot,
        "classification": if class.is_empty() { None } else { Some(class) },
        "name": name,
        "last_seen": s(body, "/last_seen"),
        "link": s(body, "/link"),
    });
    Answer::new(vec![finding], data)
}
