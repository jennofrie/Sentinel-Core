//! VirusTotal v3: IP addresses, domains, URLs and files.

use base64::Engine;
use serde_json::json;

use super::{require_key, s, u, Answer, Ctx, Query};
use crate::http::SourceError;
use crate::scoring::{Finding, Level};
use crate::target::Target;

const ID: &str = "virustotal";

pub async fn query(ctx: &Ctx, q: &Query) -> Result<Answer, SourceError> {
    let key = require_key(ctx, ID)?;
    let base = &ctx.endpoints.virustotal;
    let url = match &q.target {
        Target::Ip(ip) => format!("{base}/ip_addresses/{ip}"),
        Target::Domain(d) => format!("{base}/domains/{d}"),
        // URL identifier: unpadded base64url of the URL.
        Target::Url(url) => format!(
            "{base}/urls/{}",
            base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(url.as_str())
        ),
        Target::Hash { value, .. } => format!("{base}/files/{value}"),
    };
    let body = ctx
        .http
        .json(ID, |c| c.get(&url).header("x-apikey", &key))
        .await?;
    let Some(body) = body else {
        return Ok(Answer::new(
            vec![Finding::info(ID, "not known to VirusTotal")],
            json!({"found": false}),
        ));
    };
    Ok(interpret(&body, matches!(q.target, Target::Hash { .. })))
}

pub fn interpret(body: &serde_json::Value, is_file: bool) -> Answer {
    let a = body
        .pointer("/data/attributes")
        .cloned()
        .unwrap_or_default();
    let mal = u(&a, "/last_analysis_stats/malicious");
    let sus = u(&a, "/last_analysis_stats/suspicious");
    let harmless = u(&a, "/last_analysis_stats/harmless");
    let undetected = u(&a, "/last_analysis_stats/undetected");
    let total = mal + sus + harmless + undetected;
    let reputation = a.get("reputation").and_then(|v| v.as_i64());
    let label = s(&a, "/popular_threat_classification/suggested_threat_label");
    let tags: Vec<String> = a
        .get("tags")
        .and_then(|t| t.as_array())
        .map(|t| {
            t.iter()
                .filter_map(|x| x.as_str().map(str::to_string))
                .take(10)
                .collect()
        })
        .unwrap_or_default();

    let mut findings = Vec::new();
    let ratio = format!("{mal}/{total} engines flag it malicious");
    let label_txt = label
        .as_ref()
        .map(|l| format!(" ({l})"))
        .unwrap_or_default();
    let (level, score) = match (mal, sus) {
        (m, _) if m >= 10 => (Level::Malicious, 95),
        (m, _) if m >= 5 => (Level::Malicious, 85),
        (m, _) if m >= 2 => (Level::Malicious, 72),
        (1, _) => (Level::Suspicious, 45),
        (0, s) if s >= 3 => (Level::Suspicious, 45),
        (0, s) if s >= 1 => (Level::Suspicious, 35),
        _ if total > 0 => (Level::Benign, 0),
        _ => (Level::Info, 0),
    };
    let reason = match level {
        Level::Benign => format!("0/{total} engines flag it"),
        Level::Info => "no analysis results".to_string(),
        _ if mal == 0 => format!("{sus}/{total} engines flag it suspicious"),
        _ => format!("{ratio}{label_txt}"),
    };
    findings.push(Finding::new(ID, level, score, reason).with_tags(tags.clone()));

    // Community reputation: strongly negative is a signal; positive is not proof of safety.
    if let Some(rep) = reputation {
        if rep <= -20 {
            findings.push(Finding::new(
                ID,
                Level::Suspicious,
                50,
                format!("community reputation {rep}"),
            ));
        }
    }
    if is_file && mal == 0 && sus == 0 && total > 0 {
        if let Some(name) = s(&a, "/meaningful_name") {
            findings.push(Finding::info(ID, format!("file name: {name}")));
        }
    }

    let data = json!({
        "found": true,
        "stats": {"malicious": mal, "suspicious": sus, "harmless": harmless, "undetected": undetected},
        "reputation": reputation,
        "threat_label": label,
        "tags": tags,
        "as_owner": s(&a, "/as_owner"),
        "country": s(&a, "/country"),
        "meaningful_name": s(&a, "/meaningful_name"),
        "type_description": s(&a, "/type_description"),
        "last_analysis_date": a.get("last_analysis_date"),
    });
    Answer::new(findings, data)
}
