//! Shodan InternetDB (free, no key) with a fallback to the full host API.

use serde_json::json;

use super::{s, Answer, Ctx, Query};
use crate::http::SourceError;
use crate::scoring::{Finding, Level};

const ID: &str = "shodan";

pub async fn query(ctx: &Ctx, q: &Query) -> Result<Answer, SourceError> {
    let ip = q
        .lookup_ip()
        .ok_or_else(|| SourceError::Parse("no IP address to check".into()))?;
    let url = format!("{}/{ip}", ctx.endpoints.internetdb);
    if let Some(body) = ctx.http.json(ID, |c| c.get(&url)).await? {
        return Ok(interpret(&body, "internetdb"));
    }
    // Not in InternetDB: try the full API if a key is configured.
    if let Some(key) = ctx.config.get_key(ID) {
        let api = format!("{}/shodan/host/{ip}", ctx.endpoints.shodan);
        if let Some(body) = ctx
            .http
            .json(ID, |c| c.get(&api).query(&[("key", key.as_str())]))
            .await?
        {
            return Ok(interpret(&body, "full_api"));
        }
    }
    Ok(Answer::new(
        vec![Finding::info(ID, "no Shodan data for this address")],
        json!({"found": false}),
    ))
}

fn strings(v: &serde_json::Value, key: &str) -> Vec<String> {
    v.get(key)
        .and_then(|x| x.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|x| {
                    x.as_str()
                        .map(str::to_string)
                        .or_else(|| x.as_u64().map(|n| n.to_string()))
                })
                .collect()
        })
        .unwrap_or_default()
}

pub fn interpret(body: &serde_json::Value, source: &str) -> Answer {
    let ports = strings(body, "ports");
    let tags = strings(body, "tags");
    let vulns: Vec<String> = match body.get("vulns") {
        Some(serde_json::Value::Object(m)) => m.keys().cloned().collect(), // full API: object
        _ => strings(body, "vulns"),
    };
    let mut findings = Vec::new();
    for tag in &tags {
        let f = match tag.as_str() {
            "c2" => Some(Finding::new(
                ID,
                Level::Malicious,
                85,
                "Shodan tags this host as command-and-control",
            )),
            "malware" | "compromised" => Some(Finding::new(
                ID,
                Level::Malicious,
                80,
                format!("Shodan tag: {tag}"),
            )),
            "scanner" => Some(Finding::new(
                ID,
                Level::Suspicious,
                40,
                "Shodan tag: scanner",
            )),
            "tor" => Some(Finding::new(ID, Level::Suspicious, 35, "Shodan tag: tor")),
            _ => None,
        };
        findings.extend(f);
    }
    let mut ctx = Vec::new();
    if !ports.is_empty() {
        ctx.push(format!("open ports {}", ports.join(", ")));
    }
    if !vulns.is_empty() {
        ctx.push(format!("{} known CVEs on exposed services", vulns.len()));
    }
    if !ctx.is_empty() {
        findings.push(Finding::info(ID, ctx.join("; ")).with_tags(tags.clone()));
    }
    let data = json!({
        "found": true,
        "source": source,
        "ports": ports,
        "hostnames": strings(body, "hostnames"),
        "cpes": strings(body, "cpes"),
        "vulns": vulns,
        "tags": tags,
        "org": s(body, "/org"),
        "isp": s(body, "/isp"),
        "os": s(body, "/os"),
    });
    Answer::new(findings, data)
}
