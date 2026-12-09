//! AlienVault OTX indicator API (works without a key).

use std::net::IpAddr;

use serde_json::json;

use super::{enc, u, Answer, Ctx, Query};
use crate::http::SourceError;
use crate::scoring::{Finding, Level};
use crate::target::Target;

const ID: &str = "otx";

pub async fn query(ctx: &Ctx, q: &Query) -> Result<Answer, SourceError> {
    let (section, indicator) = match &q.target {
        Target::Ip(IpAddr::V4(ip)) => ("IPv4", ip.to_string()),
        Target::Ip(IpAddr::V6(ip)) => ("IPv6", ip.to_string()),
        Target::Domain(d) => ("domain", d.clone()),
        Target::Url(url) => ("url", url.to_string()),
        Target::Hash { value, .. } => ("file", value.clone()),
    };
    let url = format!(
        "{}/indicators/{section}/{}/general",
        ctx.endpoints.otx,
        enc(&indicator)
    );
    let key = ctx.config.get_key(ID);
    let body = ctx
        .http
        .json(ID, |c| {
            let r = c.get(&url);
            match &key {
                Some(k) => r.header("X-OTX-API-KEY", k),
                None => r,
            }
        })
        .await?;
    let Some(body) = body else {
        return Ok(Answer::new(
            vec![Finding::info(ID, "not in OTX")],
            json!({"pulse_count": 0}),
        ));
    };
    Ok(interpret(&body))
}

pub fn interpret(body: &serde_json::Value) -> Answer {
    let count = u(body, "/pulse_info/count");
    let pulses = body
        .pointer("/pulse_info/pulses")
        .and_then(|p| p.as_array())
        .cloned()
        .unwrap_or_default();
    let mut families = Vec::new();
    let mut attack = Vec::new();
    let mut names = Vec::new();
    for p in pulses.iter().take(50) {
        if let Some(n) = p.get("name").and_then(|v| v.as_str()) {
            if names.len() < 5 {
                names.push(n.to_string());
            }
        }
        for f in p
            .get("malware_families")
            .and_then(|v| v.as_array())
            .into_iter()
            .flatten()
        {
            let name = f
                .get("display_name")
                .and_then(|v| v.as_str())
                .or_else(|| f.as_str());
            if let Some(n) = name {
                if !families.contains(&n.to_string()) {
                    families.push(n.to_string());
                }
            }
        }
        for a in p
            .get("attack_ids")
            .and_then(|v| v.as_array())
            .into_iter()
            .flatten()
        {
            let id = a.get("id").and_then(|v| v.as_str()).or_else(|| a.as_str());
            if let Some(id) = id {
                if !attack.contains(&id.to_string()) {
                    attack.push(id.to_string());
                }
            }
        }
    }
    let validation: Vec<String> = body
        .get("validation")
        .and_then(|v| v.as_array())
        .map(|v| {
            v.iter()
                .filter_map(|x| {
                    x.get("message")
                        .or_else(|| x.get("name"))
                        .and_then(|m| m.as_str())
                        .map(str::to_string)
                })
                .collect()
        })
        .unwrap_or_default();
    let mut validation = validation;
    validation.dedup();

    let mut findings = Vec::new();
    let mut tags: Vec<String> = families.iter().take(8).cloned().collect();
    tags.extend(attack.iter().take(8).cloned());
    let fam = if families.is_empty() {
        String::new()
    } else {
        format!(
            " (malware: {})",
            families
                .iter()
                .take(3)
                .cloned()
                .collect::<Vec<_>>()
                .join(", ")
        )
    };
    if !validation.is_empty() {
        // OTX's own allowlist (popular domains, empty-file hashes, resolvers)
        // outranks crowd-sourced pulses, which often cite benign infrastructure.
        findings.push(Finding::new(
            ID,
            Level::Benign,
            40,
            format!("allowlisted by OTX: {}", validation.join("; ")),
        ));
        if count > 0 {
            findings.push(Finding::info(
                ID,
                format!("referenced in {count} OTX pulses despite the allowlist{fam}"),
            ));
        }
    } else {
        match count {
            0 => findings.push(Finding::info(ID, "no OTX pulses")),
            n => {
                // Pulses are crowd-sourced: on their own they reach Suspicious, not Malicious.
                let score = match n {
                    1..=2 => 35,
                    3..=9 => 50,
                    _ => 65,
                };
                findings.push(
                    Finding::new(
                        ID,
                        Level::Suspicious,
                        score,
                        format!("in {n} OTX threat pulses{fam}"),
                    )
                    .with_tags(tags.clone()),
                );
            }
        }
    }
    let data = json!({
        "pulse_count": count,
        "pulse_names": names,
        "malware_families": families,
        "attack_ids": attack,
        "validation": validation,
        "reputation": body.get("reputation"),
        "asn": body.get("asn"),
        "country_code": body.get("country_code"),
    });
    Answer::new(findings, data)
}
