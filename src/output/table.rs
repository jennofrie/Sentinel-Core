//! Rich terminal table output.
//!
//! Renders scan results as colored tables with threat indicators.

use colored::Colorize;
use comfy_table::modifiers::UTF8_ROUND_CORNERS;
use comfy_table::presets::UTF8_FULL;
use comfy_table::*;

use crate::models::*;

/// Render a full threat assessment to the terminal with colored tables.
pub fn render_table(result: &ThreatResult) {
    println!();
    print_header(result);
    println!();

    if let Some(ref vt) = result.sources.virustotal {
        print_virustotal(vt);
        println!();
    }

    if let Some(ref shodan) = result.sources.shodan {
        print_shodan(shodan);
        println!();
    }

    if let Some(ref sb) = result.sources.safebrowsing {
        print_safebrowsing(sb);
        println!();
    }

    if let Some(ref abuse) = result.sources.abuseipdb {
        print_abuseipdb(abuse);
        println!();
    }

    if !result.errors.is_empty() {
        print_errors(&result.errors);
        println!();
    }
}

fn print_header(result: &ThreatResult) {
    let verdict_display = match result.verdict {
        ThreatVerdict::Safe => "SAFE".green().bold(),
        ThreatVerdict::Malicious => "MALICIOUS".red().bold(),
    };

    let risk_display = format_risk_score(result.risk_score);

    let mut table = Table::new();
    table
        .load_preset(UTF8_FULL)
        .apply_modifier(UTF8_ROUND_CORNERS)
        .set_content_arrangement(ContentArrangement::Dynamic)
        .set_width(80)
        .set_header(vec![
            Cell::new("SENTINEL-CORE THREAT ASSESSMENT")
                .add_attribute(Attribute::Bold)
                .set_alignment(CellAlignment::Center)
                .fg(comfy_table::Color::Cyan),
        ]);

    table.add_row(vec![
        Cell::new(format!(
            "Target:  {}\nType:    {}\nVerdict: {}\nRisk:    {} / 100",
            result.target.bold(),
            result.target_type,
            verdict_display,
            risk_display,
        )),
    ]);

    println!("{table}");
}

fn print_virustotal(vt: &VirusTotalData) {
    let mut table = Table::new();
    table
        .load_preset(UTF8_FULL)
        .apply_modifier(UTF8_ROUND_CORNERS)
        .set_content_arrangement(ContentArrangement::Dynamic)
        .set_width(80)
        .set_header(vec![
            Cell::new("VirusTotal")
                .add_attribute(Attribute::Bold)
                .fg(comfy_table::Color::Blue),
            Cell::new(""),
        ]);

    if let Some(ref stats) = vt.stats {
        table.add_row(vec![
            Cell::new("Detection Ratio"),
            Cell::new(format!(
                "{}  ({} malicious, {} suspicious)",
                stats.detection_ratio(),
                stats.malicious,
                stats.suspicious
            )),
        ]);
        table.add_row(vec![
            Cell::new("Engines Total"),
            Cell::new(stats.total().to_string()),
        ]);
    }

    if let Some(reputation) = vt.reputation {
        table.add_row(vec![
            Cell::new("Reputation"),
            Cell::new(reputation.to_string()),
        ]);
    }

    if let Some(ref owner) = vt.as_owner {
        table.add_row(vec![Cell::new("AS Owner"), Cell::new(owner)]);
    }

    if let Some(ref country) = vt.country {
        let location = match (&vt.country_code, &vt.city) {
            (Some(code), Some(city)) => format!("{} ({}, {})", country, city, code),
            (Some(code), None) => format!("{} ({})", country, code),
            (None, Some(city)) => format!("{}, {}", city, country),
            (None, None) => country.clone(),
        };
        table.add_row(vec![Cell::new("Location"), Cell::new(location)]);
    }

    println!("{table}");
}

fn print_shodan(shodan: &ShodanData) {
    let mut table = Table::new();
    table
        .load_preset(UTF8_FULL)
        .apply_modifier(UTF8_ROUND_CORNERS)
        .set_content_arrangement(ContentArrangement::Dynamic)
        .set_width(80)
        .set_header(vec![
            Cell::new(format!("Shodan ({})", shodan.source))
                .add_attribute(Attribute::Bold)
                .fg(comfy_table::Color::Yellow),
            Cell::new(""),
        ]);

    if let Some(ref ports) = shodan.ports {
        if !ports.is_empty() {
            let port_list: Vec<String> = ports.iter().map(|p| p.to_string()).collect();
            table.add_row(vec![
                Cell::new("Open Ports"),
                Cell::new(format!("{} ({})", port_list.join(", "), ports.len())),
            ]);
        }
    }

    if let Some(ref hostnames) = shodan.hostnames {
        if !hostnames.is_empty() {
            table.add_row(vec![
                Cell::new("Hostnames"),
                Cell::new(hostnames.join(", ")),
            ]);
        }
    }

    if let Some(ref vulns) = shodan.vulns {
        if !vulns.is_empty() {
            table.add_row(vec![
                Cell::new("Vulnerabilities"),
                Cell::new(format!(
                    "{} found: {}",
                    vulns.len(),
                    vulns.join(", ")
                )),
            ]);
        }
    }

    if let Some(ref cpes) = shodan.cpes {
        if !cpes.is_empty() {
            table.add_row(vec![Cell::new("CPEs"), Cell::new(cpes.join(", "))]);
        }
    }

    if let Some(ref tags) = shodan.tags {
        if !tags.is_empty() {
            table.add_row(vec![Cell::new("Tags"), Cell::new(tags.join(", "))]);
        }
    }

    if let Some(ref isp) = shodan.isp {
        table.add_row(vec![Cell::new("ISP"), Cell::new(isp)]);
    }

    if let Some(ref org) = shodan.org {
        table.add_row(vec![Cell::new("Organization"), Cell::new(org)]);
    }

    if let Some(ref os) = shodan.os {
        table.add_row(vec![Cell::new("OS"), Cell::new(os)]);
    }

    println!("{table}");
}

fn print_safebrowsing(sb: &SafeBrowsingData) {
    let mut table = Table::new();
    table
        .load_preset(UTF8_FULL)
        .apply_modifier(UTF8_ROUND_CORNERS)
        .set_content_arrangement(ContentArrangement::Dynamic)
        .set_width(80)
        .set_header(vec![
            Cell::new("Google Safe Browsing")
                .add_attribute(Attribute::Bold)
                .fg(comfy_table::Color::Green),
            Cell::new(""),
        ]);

    table.add_row(vec![
        Cell::new("Status"),
        Cell::new(if sb.safe {
            "No threats found".to_string()
        } else {
            format!("THREATS DETECTED ({})", sb.threat_types.join(", "))
        }),
    ]);

    table.add_row(vec![
        Cell::new("Checked URL"),
        Cell::new(&sb.checked_url),
    ]);

    if !sb.threat_types.is_empty() {
        table.add_row(vec![
            Cell::new("Threat Types"),
            Cell::new(sb.threat_types.join(", ")),
        ]);
    }

    println!("{table}");
}

fn print_abuseipdb(abuse: &AbuseIpdbData) {
    let mut table = Table::new();
    table
        .load_preset(UTF8_FULL)
        .apply_modifier(UTF8_ROUND_CORNERS)
        .set_content_arrangement(ContentArrangement::Dynamic)
        .set_width(80)
        .set_header(vec![
            Cell::new("AbuseIPDB")
                .add_attribute(Attribute::Bold)
                .fg(comfy_table::Color::Red),
            Cell::new(""),
        ]);

    if let Some(ref ip) = abuse.ip_address {
        table.add_row(vec![Cell::new("IP Address"), Cell::new(ip)]);
    }

    table.add_row(vec![
        Cell::new("Abuse Confidence"),
        Cell::new(format!("{}%", abuse.abuse_confidence_score)),
    ]);

    table.add_row(vec![
        Cell::new("Whitelisted"),
        Cell::new(if abuse.is_whitelisted { "Yes" } else { "No" }),
    ]);

    table.add_row(vec![
        Cell::new("Reports"),
        Cell::new(format!(
            "{} total from {} distinct users",
            abuse.total_reports, abuse.num_distinct_users
        )),
    ]);

    if let Some(ref isp) = abuse.isp {
        table.add_row(vec![Cell::new("ISP"), Cell::new(isp)]);
    }

    if let Some(ref domain) = abuse.domain {
        table.add_row(vec![Cell::new("Domain"), Cell::new(domain)]);
    }

    if let Some(ref usage) = abuse.usage_type {
        table.add_row(vec![Cell::new("Usage Type"), Cell::new(usage)]);
    }

    if let Some(ref country) = abuse.country_code {
        table.add_row(vec![Cell::new("Country"), Cell::new(country)]);
    }

    if let Some(ref resolved) = abuse.resolved_ip {
        table.add_row(vec![Cell::new("Resolved IP"), Cell::new(resolved)]);
    }

    if let Some(ref orig) = abuse.original_domain {
        table.add_row(vec![Cell::new("Original Domain"), Cell::new(orig)]);
    }

    println!("{table}");
}

fn print_errors(errors: &[String]) {
    let mut table = Table::new();
    table
        .load_preset(UTF8_FULL)
        .apply_modifier(UTF8_ROUND_CORNERS)
        .set_content_arrangement(ContentArrangement::Dynamic)
        .set_width(80)
        .set_header(vec![Cell::new("Warnings / Errors")
            .add_attribute(Attribute::Bold)
            .fg(comfy_table::Color::DarkYellow)]);

    for error in errors {
        table.add_row(vec![Cell::new(error)]);
    }

    println!("{table}");
}

fn format_risk_score(score: u32) -> String {
    match score {
        0..=25 => format!("{}", score.to_string().green()),
        26..=50 => format!("{}", score.to_string().yellow()),
        51..=75 => format!("{}", score.to_string().truecolor(255, 165, 0)), // orange
        _ => format!("{}", score.to_string().red().bold()),
    }
}
