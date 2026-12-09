//! RDAP domain registration data: age, status and abuse contact.

use jiff::Timestamp;
use serde_json::json;

use super::{s, Answer, Ctx, Query};
use crate::http::SourceError;
use crate::scoring::{Finding, Level};

const ID: &str = "rdap";

pub async fn query(ctx: &Ctx, q: &Query) -> Result<Answer, SourceError> {
    let domain = q
        .target
        .domain()
        .ok_or_else(|| SourceError::Parse("RDAP needs a domain".into()))?;
    // Registries know registered domains, not subdomains: walk up until found.
    let labels: Vec<&str> = domain.split('.').collect();
    for start in 0..labels.len().saturating_sub(1) {
        let candidate = labels[start..].join(".");
        let url = format!("{}/domain/{candidate}", ctx.endpoints.rdap);
        if let Some(body) = ctx
            .http
            .json(ID, |c| {
                c.get(&url).header("Accept", "application/rdap+json")
            })
            .await?
        {
            return Ok(interpret(&body, &candidate, Timestamp::now()));
        }
    }
    Ok(Answer::new(
        vec![Finding::info(
            ID,
            "no RDAP record (some ccTLDs do not publish RDAP)",
        )],
        json!({"found": false}),
    ))
}

fn event(body: &serde_json::Value, action: &str) -> Option<Timestamp> {
    body.get("events")?.as_array()?.iter().find_map(|e| {
        (e.get("eventAction")?.as_str()? == action)
            .then(|| e.get("eventDate")?.as_str()?.parse::<Timestamp>().ok())
            .flatten()
    })
}

fn entity_with_role<'a>(body: &'a serde_json::Value, role: &str) -> Option<&'a serde_json::Value> {
    fn walk<'a>(v: &'a serde_json::Value, role: &str) -> Option<&'a serde_json::Value> {
        for e in v.get("entities")?.as_array()? {
            let roles = e.get("roles").and_then(|r| r.as_array());
            if roles.is_some_and(|r| r.iter().any(|x| x.as_str() == Some(role))) {
                return Some(e);
            }
            if let Some(found) = walk(e, role) {
                return Some(found);
            }
        }
        None
    }
    walk(body, role)
}

fn vcard(entity: &serde_json::Value, field: &str) -> Option<String> {
    entity
        .pointer("/vcardArray/1")?
        .as_array()?
        .iter()
        .find_map(|item| {
            let a = item.as_array()?;
            (a.first()?.as_str()? == field)
                .then(|| a.get(3)?.as_str().map(str::to_string))
                .flatten()
        })
}

pub fn interpret(body: &serde_json::Value, domain: &str, now: Timestamp) -> Answer {
    let registered = event(body, "registration");
    let expires = event(body, "expiration");
    let status: Vec<String> = body
        .get("status")
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    let registrar = entity_with_role(body, "registrar").and_then(|e| vcard(e, "fn"));
    let abuse = entity_with_role(body, "abuse").and_then(|e| vcard(e, "email"));
    let age_days = registered.map(|r| now.duration_since(r).as_secs() / 86_400);

    let mut findings = Vec::new();
    match age_days {
        Some(d) if d < 7 => findings.push(Finding::new(
            ID,
            Level::Suspicious,
            55,
            format!("{domain} was registered {d} days ago"),
        )),
        Some(d) if d < 30 => findings.push(Finding::new(
            ID,
            Level::Suspicious,
            45,
            format!("{domain} was registered {d} days ago"),
        )),
        Some(d) => findings.push(Finding::info(
            ID,
            format!(
                "{domain} registered {} ({} years ago)",
                registered.unwrap().strftime("%Y-%m-%d"),
                d / 365
            ),
        )),
        None => findings.push(Finding::info(ID, "registration date not published")),
    }
    if status.iter().any(|s| s.contains("hold")) {
        findings.push(Finding::new(
            ID,
            Level::Suspicious,
            40,
            format!("registry status: {}", status.join(", ")),
        ));
    }
    let data = json!({
        "domain": domain,
        "registered": registered.map(|d| d.to_string()),
        "expires": expires.map(|d| d.to_string()),
        "age_days": age_days,
        "status": status,
        "registrar": registrar,
        "abuse_email": abuse,
        "nameservers": body.get("nameservers").and_then(|n| n.as_array()).map(|a| a.iter().filter_map(|x| s(x, "/ldhName")).collect::<Vec<_>>()),
    });
    Answer::new(findings, data)
}
