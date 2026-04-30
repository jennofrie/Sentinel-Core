//! JSON output formatter.
//!
//! Produces machine-readable JSON output, optionally stripping
//! raw API responses for cleaner output.

use crate::models::ThreatResult;
use anyhow::Result;

/// Render a ThreatResult as pretty-printed JSON to stdout.
pub fn render_json(result: &ThreatResult) -> Result<()> {
    // Create a clean copy without the large raw fields
    let mut clean = result.clone();
    if let Some(ref mut vt) = clean.sources.virustotal {
        vt.raw = None;
    }
    if let Some(ref mut sh) = clean.sources.shodan {
        sh.raw = None;
    }

    let json = serde_json::to_string_pretty(&clean)?;
    println!("{}", json);
    Ok(())
}

/// Render a ThreatResult as raw JSON (including all raw API responses).
pub fn render_json_full(result: &ThreatResult) -> Result<()> {
    let json = serde_json::to_string_pretty(result)?;
    println!("{}", json);
    Ok(())
}
