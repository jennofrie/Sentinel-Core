//! Report rendering: table, JSON, NDJSON, CSV and Markdown.

use std::io::{self, Write};

use colored::Colorize;
use comfy_table::modifiers::UTF8_ROUND_CORNERS;
use comfy_table::presets::UTF8_FULL;
use comfy_table::{Attribute, Cell, Color, ContentArrangement, Table};

use crate::scanner::Report;
use crate::scoring::{Level, Verdict};

/// Output formats.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum Format {
    Table,
    Json,
    Ndjson,
    Csv,
    Md,
}

fn verdict_colored(v: Verdict) -> String {
    let s = v.to_string();
    match v {
        Verdict::Malicious => s.red().bold().to_string(),
        Verdict::Suspicious => s.yellow().bold().to_string(),
        Verdict::Benign => s.green().bold().to_string(),
        Verdict::Unknown => s.dimmed().bold().to_string(),
    }
}

fn level_color(l: Level) -> Color {
    match l {
        Level::Malicious => Color::Red,
        Level::Suspicious => Color::Yellow,
        Level::Benign => Color::Green,
        Level::Info => Color::Grey,
    }
}

/// Detailed table for one report.
pub fn table(r: &Report, w: &mut dyn Write) -> io::Result<()> {
    writeln!(w)?;
    writeln!(
        w,
        "  {}  {}  ({})",
        r.target.bold(),
        verdict_colored(r.verdict),
        r.target_type
    )?;
    writeln!(
        w,
        "  risk score {}/100 · {} of {} sources answered",
        r.risk_score, r.coverage.answered, r.coverage.queried
    )?;
    writeln!(w, "  {}", r.summary.dimmed())?;
    if !r.resolved_ips.is_empty() {
        let ips: Vec<String> = r
            .resolved_ips
            .iter()
            .take(4)
            .map(|i| i.to_string())
            .collect();
        writeln!(w, "  resolves to {}", ips.join(", "))?;
    }
    if !r.findings.is_empty() {
        let mut t = Table::new();
        t.load_preset(UTF8_FULL)
            .apply_modifier(UTF8_ROUND_CORNERS)
            .set_content_arrangement(ContentArrangement::Dynamic)
            .set_width(100)
            .set_header(vec!["Source", "Level", "Score", "Finding"]);
        let mut sorted = r.findings.clone();
        sorted.sort_by(|a, b| b.level.cmp(&a.level).then(b.score.cmp(&a.score)));
        for f in &sorted {
            let mut finding = f.reason.clone();
            if !f.tags.is_empty() {
                finding.push_str(&format!("\ntags: {}", f.tags.join(", ")));
            }
            t.add_row(vec![
                Cell::new(&f.source),
                Cell::new(format!("{:?}", f.level).to_lowercase())
                    .fg(level_color(f.level))
                    .add_attribute(Attribute::Bold),
                Cell::new(if f.level == Level::Info {
                    "-".to_string()
                } else {
                    f.score.to_string()
                }),
                Cell::new(finding),
            ]);
        }
        writeln!(w, "{t}")?;
    }
    if let Some(ex) = &r.explain {
        writeln!(w, "  {}", "score breakdown".bold())?;
        for c in ex.iter().filter(|c| c.level != Level::Info) {
            writeln!(
                w,
                "    {:<14} {:<10} raw {:>3} × weight {:.2} = {:>5.1}  {}",
                c.source,
                format!("{:?}", c.level).to_lowercase(),
                c.raw,
                c.weight,
                c.effective,
                c.reason
            )?;
        }
    }
    for n in &r.notes {
        writeln!(w, "  {} {n}", "note:".cyan())?;
    }
    for e in &r.errors {
        writeln!(w, "  {} {e}", "error:".red())?;
    }
    if !r.not_configured.is_empty() {
        writeln!(
            w,
            "  {} {} (add keys with `sentinel-core config set <source>`)",
            "no key:".dimmed(),
            r.not_configured.join(", ")
        )?;
    }
    Ok(())
}

/// One-line-per-target summary after a bulk table scan.
pub fn summary_table(reports: &[Report], w: &mut dyn Write) -> io::Result<()> {
    let mut t = Table::new();
    t.load_preset(UTF8_FULL)
        .apply_modifier(UTF8_ROUND_CORNERS)
        .set_content_arrangement(ContentArrangement::Dynamic)
        .set_width(110)
        .set_header(vec![
            "Target",
            "Type",
            "Verdict",
            "Score",
            "Coverage",
            "Top finding",
        ]);
    for r in reports {
        let color = match r.verdict {
            Verdict::Malicious => Color::Red,
            Verdict::Suspicious => Color::Yellow,
            Verdict::Benign => Color::Green,
            Verdict::Unknown => Color::Grey,
        };
        t.add_row(vec![
            Cell::new(&r.target),
            Cell::new(format!("{:?}", r.target_type).to_lowercase()),
            Cell::new(r.verdict.to_string())
                .fg(color)
                .add_attribute(Attribute::Bold),
            Cell::new(r.risk_score),
            Cell::new(format!("{}/{}", r.coverage.answered, r.coverage.queried)),
            Cell::new(&r.summary),
        ]);
    }
    writeln!(w, "\n{t}")
}

pub fn json_line(r: &Report, raw: bool, w: &mut dyn Write) -> io::Result<()> {
    serde_json::to_writer(&mut *w, &strip(r, raw))?;
    writeln!(w)
}

pub fn json_pretty(reports: &[Report], raw: bool, w: &mut dyn Write) -> io::Result<()> {
    let stripped: Vec<Report> = reports.iter().map(|r| strip(r, raw)).collect();
    if stripped.len() == 1 {
        serde_json::to_writer_pretty(&mut *w, &stripped[0])?;
    } else {
        serde_json::to_writer_pretty(&mut *w, &stripped)?;
    }
    writeln!(w)
}

/// Without --raw, drop bulky per-source data that duplicates the findings.
fn strip(r: &Report, raw: bool) -> Report {
    let mut r = r.clone();
    if !raw {
        for v in r.sources.values_mut() {
            if let Some(obj) = v.as_object_mut() {
                obj.retain(|_, val| !val.is_null());
            }
        }
    }
    r
}

pub const CSV_HEADER: &str =
    "target,type,verdict,risk_score,answered,queried,summary,malicious_sources,errors";

fn csv_field(s: &str) -> String {
    // Neutralise spreadsheet formulas and quote when needed.
    let s = if s.starts_with(['=', '+', '-', '@']) {
        format!("'{s}")
    } else {
        s.to_string()
    };
    if s.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s
    }
}

pub fn csv_row(r: &Report, w: &mut dyn Write) -> io::Result<()> {
    let mut bad: Vec<&str> = r
        .findings
        .iter()
        .filter(|f| matches!(f.level, Level::Malicious | Level::Suspicious))
        .map(|f| f.source.as_str())
        .collect();
    bad.dedup();
    writeln!(
        w,
        "{},{},{},{},{},{},{},{},{}",
        csv_field(&r.target),
        format!("{:?}", r.target_type).to_lowercase(),
        r.verdict,
        r.risk_score,
        r.coverage.answered,
        r.coverage.queried,
        csv_field(&r.summary),
        csv_field(&bad.join(" ")),
        csv_field(&r.errors.join("; ")),
    )
}

fn md_cell(s: &str) -> String {
    s.replace('|', "\\|").replace('\n', " ")
}

pub fn markdown(reports: &[Report], w: &mut dyn Write) -> io::Result<()> {
    writeln!(
        w,
        "| Target | Type | Verdict | Score | Coverage | Top finding |"
    )?;
    writeln!(w, "|---|---|---|---:|---|---|")?;
    for r in reports {
        writeln!(
            w,
            "| `{}` | {} | **{}** | {} | {}/{} | {} |",
            md_cell(&r.target),
            format!("{:?}", r.target_type).to_lowercase(),
            r.verdict,
            r.risk_score,
            r.coverage.answered,
            r.coverage.queried,
            md_cell(&r.summary)
        )?;
    }
    for r in reports
        .iter()
        .filter(|r| r.findings.iter().any(|f| f.level != Level::Info))
    {
        writeln!(w, "\n### `{}`\n", md_cell(&r.target))?;
        for f in r.findings.iter().filter(|f| f.level != Level::Info) {
            writeln!(
                w,
                "- **{}** ({}, {}): {}",
                f.source,
                format!("{:?}", f.level).to_lowercase(),
                f.score,
                md_cell(&f.reason)
            )?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scanner::Coverage;
    use crate::scoring::Finding;
    use crate::target::TargetKind;

    fn report() -> Report {
        Report {
            target: "evil.example".into(),
            target_type: TargetKind::Domain,
            verdict: Verdict::Malicious,
            risk_score: 90,
            summary: "feeds: listed, \"really\"".into(),
            coverage: Coverage {
                answered: 2,
                queried: 3,
            },
            resolved_ips: vec![],
            notes: vec![],
            findings: vec![
                Finding::new("feeds", Level::Malicious, 90, "listed"),
                Finding::info("rdap", "old"),
            ],
            sources: Default::default(),
            errors: vec!["OTX: timed out".into()],
            not_configured: vec![],
            explain: None,
            scanned_at: "2026-12-10T00:00:00Z".into(),
        }
    }

    #[test]
    fn csv_quotes_and_neutralises() {
        let mut out = Vec::new();
        csv_row(&report(), &mut out).unwrap();
        let line = String::from_utf8(out).unwrap();
        assert!(line.starts_with("evil.example,domain,MALICIOUS,90,2,3,\"feeds: listed, \"\"really\"\"\",feeds,OTX: timed out"), "{line}");
        assert_eq!(csv_field("=cmd()"), "'=cmd()");
    }

    #[test]
    fn markdown_and_json_render() {
        let mut out = Vec::new();
        markdown(&[report()], &mut out).unwrap();
        let md = String::from_utf8(out).unwrap();
        assert!(
            md.contains("| `evil.example` | domain | **MALICIOUS** | 90 | 2/3 |"),
            "{md}"
        );
        assert!(md.contains("- **feeds** (malicious, 90): listed"));
        let mut j = Vec::new();
        json_line(&report(), false, &mut j).unwrap();
        let v: serde_json::Value = serde_json::from_slice(&j).unwrap();
        assert_eq!(v["verdict"], "MALICIOUS");
        assert_eq!(v["findings"][0]["level"], "malicious");
    }

    #[test]
    fn table_renders_without_panicking() {
        colored::control::set_override(false);
        let mut out = Vec::new();
        let mut r = report();
        r.explain = Some(
            crate::scoring::Scoring::default()
                .assess(&r.findings)
                .contributions,
        );
        table(&r, &mut out).unwrap();
        let s = String::from_utf8(out).unwrap();
        assert!(
            s.contains("MALICIOUS") && s.contains("score breakdown") && s.contains("error: OTX"),
            "{s}"
        );
    }
}
