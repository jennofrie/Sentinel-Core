//! abuse.ch: URLhaus (malware URLs), ThreatFox (IOCs) and MalwareBazaar
//! (malware samples). One free Auth-Key covers all three.

use serde_json::json;

use super::{require_key, s, u, Answer, Ctx, Query};
use crate::http::SourceError;
use crate::scoring::{Finding, Level};
use crate::target::{HashKind, Target};

fn strings(v: &serde_json::Value, key: &str) -> Vec<String> {
    v.get(key)
        .and_then(|x| x.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

pub async fn urlhaus(ctx: &Ctx, q: &Query) -> Result<Answer, SourceError> {
    const ID: &str = "urlhaus";
    let key = require_key(ctx, "abusech")?;
    let base = &ctx.endpoints.urlhaus;
    let (endpoint, field, value) = match &q.target {
        Target::Url(u) => ("url", "url", u.to_string()),
        Target::Domain(d) => ("host", "host", d.clone()),
        Target::Ip(ip) => ("host", "host", ip.to_string()),
        Target::Hash {
            kind: HashKind::Md5,
            value,
        } => ("payload", "md5_hash", value.clone()),
        Target::Hash {
            kind: HashKind::Sha256,
            value,
        } => ("payload", "sha256_hash", value.clone()),
        Target::Hash { .. } => {
            return Err(SourceError::Parse("URLhaus accepts MD5 or SHA256".into()))
        }
    };
    let url = format!("{base}/{endpoint}/");
    let body = ctx
        .http
        .json(ID, |c| {
            c.post(&url)
                .header("Auth-Key", &key)
                .form(&[(field, value.as_str())])
        })
        .await?
        .unwrap_or_default();
    Ok(interpret_urlhaus(endpoint, &body))
}

pub fn interpret_urlhaus(endpoint: &str, body: &serde_json::Value) -> Answer {
    const ID: &str = "urlhaus";
    let status = s(body, "/query_status").unwrap_or_default();
    if status != "ok" {
        return Answer::new(
            vec![Finding::info(ID, "not listed in URLhaus")],
            json!({"query_status": status}),
        );
    }
    let (finding, data) = match endpoint {
        "host" => {
            let urls = body
                .get("urls")
                .and_then(|v| v.as_array())
                .cloned()
                .unwrap_or_default();
            let online = urls
                .iter()
                .filter(|x| x.get("url_status").and_then(|v| v.as_str()) == Some("online"))
                .count();
            let count = u(body, "/url_count").max(urls.len() as u64);
            let mut tags: Vec<String> = urls.iter().flat_map(|x| strings(x, "tags")).collect();
            tags.sort();
            tags.dedup();
            tags.truncate(10);
            let finding = if online > 0 {
                Finding::new(
                    ID,
                    Level::Malicious,
                    90,
                    format!("hosts {count} malware URLs ({online} online)"),
                )
                .with_tags(tags.clone())
            } else {
                Finding::new(
                    ID,
                    Level::Suspicious,
                    60,
                    format!("hosted {count} malware URLs (all offline now)"),
                )
                .with_tags(tags.clone())
            };
            (
                finding,
                json!({"query_status": status, "url_count": count, "online": online, "tags": tags,
                "blacklists": body.get("blacklists"), "firstseen": s(body, "/firstseen")}),
            )
        }
        "url" => {
            let url_status = s(body, "/url_status").unwrap_or_default();
            let threat = s(body, "/threat").unwrap_or_else(|| "malware".into());
            let tags = strings(body, "tags");
            let finding = if url_status == "online" {
                Finding::new(
                    ID,
                    Level::Malicious,
                    92,
                    format!("{threat} URL, currently online"),
                )
                .with_tags(tags.clone())
            } else {
                Finding::new(
                    ID,
                    Level::Malicious,
                    75,
                    format!("{threat} URL ({url_status})"),
                )
                .with_tags(tags.clone())
            };
            (
                finding,
                json!({"query_status": status, "url_status": url_status, "threat": threat, "tags": tags,
                "date_added": s(body, "/date_added")}),
            )
        }
        _ => {
            let sig = s(body, "/signature");
            let ftype = s(body, "/file_type");
            let finding = Finding::new(
                ID,
                Level::Malicious,
                90,
                format!(
                    "payload distributed by malware URLs{}",
                    sig.as_ref().map(|x| format!(" ({x})")).unwrap_or_default()
                ),
            );
            (
                finding,
                json!({"query_status": status, "signature": sig, "file_type": ftype,
                "url_count": body.get("url_count"), "firstseen": s(body, "/firstseen")}),
            )
        }
    };
    Answer::new(vec![finding], data)
}

pub async fn threatfox(ctx: &Ctx, q: &Query) -> Result<Answer, SourceError> {
    const ID: &str = "threatfox";
    let key = require_key(ctx, "abusech")?;
    let body = match &q.target {
        Target::Hash { value, .. } => json!({"query": "search_hash", "hash": value}),
        t => json!({"query": "search_ioc", "search_term": t.to_string(), "exact_match": true}),
    };
    let url = format!("{}/", ctx.endpoints.threatfox);
    let resp = ctx
        .http
        .json(ID, |c| c.post(&url).header("Auth-Key", &key).json(&body))
        .await?
        .unwrap_or_default();
    Ok(interpret_threatfox(&resp))
}

pub fn interpret_threatfox(body: &serde_json::Value) -> Answer {
    const ID: &str = "threatfox";
    let status = s(body, "/query_status").unwrap_or_default();
    let items = body
        .get("data")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    if status != "ok" || items.is_empty() {
        return Answer::new(
            vec![Finding::info(ID, "not listed in ThreatFox")],
            json!({"query_status": status}),
        );
    }
    let best = items
        .iter()
        .max_by_key(|x| u(x, "/confidence_level"))
        .cloned()
        .unwrap_or_default();
    let conf = u(&best, "/confidence_level").min(100);
    let malware = s(&best, "/malware_printable").unwrap_or_else(|| "unknown malware".into());
    let threat = s(&best, "/threat_type").unwrap_or_default();
    let score = (60 + conf * 2 / 5).min(100) as u8;
    let tags = strings(&best, "tags");
    let finding = Finding::new(
        ID,
        Level::Malicious,
        score,
        format!("{malware} IOC ({threat}, confidence {conf}%)"),
    )
    .with_tags(tags.clone());
    let data = json!({
        "query_status": status,
        "matches": items.len(),
        "malware": malware,
        "threat_type": threat,
        "confidence_level": conf,
        "first_seen": s(&best, "/first_seen"),
        "last_seen": s(&best, "/last_seen"),
        "malpedia": s(&best, "/malware_malpedia"),
        "tags": tags,
    });
    Answer::new(vec![finding], data)
}

pub async fn malwarebazaar(ctx: &Ctx, q: &Query) -> Result<Answer, SourceError> {
    const ID: &str = "malwarebazaar";
    let key = require_key(ctx, "abusech")?;
    let Target::Hash { value, .. } = &q.target else {
        return Err(SourceError::Parse(
            "MalwareBazaar looks up file hashes".into(),
        ));
    };
    let url = format!("{}/", ctx.endpoints.malwarebazaar);
    let resp = ctx
        .http
        .json(ID, |c| {
            c.post(&url)
                .header("Auth-Key", &key)
                .form(&[("query", "get_info"), ("hash", value.as_str())])
        })
        .await?
        .unwrap_or_default();
    Ok(interpret_malwarebazaar(&resp))
}

pub fn interpret_malwarebazaar(body: &serde_json::Value) -> Answer {
    const ID: &str = "malwarebazaar";
    let status = s(body, "/query_status").unwrap_or_default();
    let item = body.pointer("/data/0").cloned();
    let Some(item) = item.filter(|_| status == "ok") else {
        return Answer::new(
            vec![Finding::info(ID, "not in MalwareBazaar")],
            json!({"query_status": status}),
        );
    };
    let sig = s(&item, "/signature");
    let tags = strings(&item, "tags");
    let finding = Finding::new(
        ID,
        Level::Malicious,
        95,
        format!(
            "known malware sample{}",
            sig.as_ref().map(|x| format!(": {x}")).unwrap_or_default()
        ),
    )
    .with_tags(tags.clone());
    let data = json!({
        "query_status": status,
        "signature": sig,
        "file_name": s(&item, "/file_name"),
        "file_type": s(&item, "/file_type"),
        "first_seen": s(&item, "/first_seen"),
        "sha256": s(&item, "/sha256_hash"),
        "tags": tags,
    });
    Answer::new(vec![finding], data)
}
