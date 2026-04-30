//! Sentinel-Core CLI entry point.
//!
//! Usage:
//!   sentinel-core scan <target>        Scan an IP or domain
//!   sentinel-core config set <k> <v>   Set an API key
//!   sentinel-core config show           Show configuration status

use anyhow::Result;
use clap::{Parser, Subcommand};
use colored::*;

use sentinel_core::config::Config;
use sentinel_core::output;
use sentinel_core::scanner;

#[derive(Parser)]
#[command(
    name = "sentinel-core",
    version,
    about = "Multi-source threat intelligence scanner",
    long_about = "Aggregates threat data from Shodan, VirusTotal, AbuseIPDB, and Google Safe Browsing into a unified threat assessment."
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Scan an IP address or domain for threat intelligence
    Scan {
        /// IP address or domain to scan
        target: String,
        /// Output as JSON instead of tables
        #[arg(long, short)]
        json: bool,
        /// Include raw API responses in JSON output
        #[arg(long)]
        raw: bool,
    },
    /// Manage API keys and configuration
    Config {
        #[command(subcommand)]
        action: ConfigAction,
    },
}

#[derive(Subcommand)]
enum ConfigAction {
    /// Set an API key (shodan, virustotal, abuseipdb, safebrowsing)
    Set {
        /// Key name: shodan, virustotal, abuseipdb, safebrowsing
        key: String,
        /// API key value
        value: String,
    },
    /// Show current configuration status
    Show,
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();

    match cli.command {
        Commands::Scan { target, json, raw } => {
            run_scan(&target, json, raw).await?;
        }
        Commands::Config { action } => {
            run_config(action)?;
        }
    }

    Ok(())
}

async fn run_scan(target: &str, json_mode: bool, raw_mode: bool) -> Result<()> {
    let config = Config::load()?;

    // Validate target format
    let target = target.trim();
    let is_valid = is_valid_target(target);
    if !is_valid {
        eprintln!(
            "{} Invalid target '{}'. Provide a valid IPv4 address or domain name.",
            "Error:".red().bold(),
            target
        );
        std::process::exit(1);
    }

    if !json_mode {
        println!(
            "\n{}  Scanning {} ...\n",
            ">>>".cyan().bold(),
            target.bold()
        );
    }

    let result = scanner::scan(&config, target).await?;

    if json_mode {
        if raw_mode {
            output::json::render_json_full(&result)?;
        } else {
            output::json::render_json(&result)?;
        }
    } else {
        output::table::render_table(&result);
    }

    Ok(())
}

fn run_config(action: ConfigAction) -> Result<()> {
    match action {
        ConfigAction::Set { key, value } => {
            let mut config = Config::load()?;
            config.set_key(&key, &value)?;
            println!(
                "{} API key '{}' saved to {}",
                "OK".green().bold(),
                key.bold(),
                Config::config_path()?.display()
            );
        }
        ConfigAction::Show => {
            let config = Config::load()?;
            println!("\n{}  Configuration Status\n", ">>>".cyan().bold());
            println!(
                "  Config file: {}\n",
                Config::config_path()?.display().to_string().dimmed()
            );
            for (name, configured) in config.source_status() {
                let status = if configured {
                    "configured".green().to_string()
                } else {
                    "not set".red().to_string()
                };
                println!("  {:<16} {}", name, status);
            }
            println!();
            println!(
                "  Timeout:     {} seconds",
                config.settings.timeout_secs
            );
            println!("  Max retries: {}", config.settings.max_retries);
            println!(
                "  AbuseIPDB:   last {} days\n",
                config.settings.abuseipdb_max_age_days
            );
        }
    }
    Ok(())
}

/// Validate that the target is a plausible IPv4 address or domain name.
fn is_valid_target(target: &str) -> bool {
    // IPv4 pattern
    let ip_re =
        regex_lite(r"^(\d{1,3})\.(\d{1,3})\.(\d{1,3})\.(\d{1,3})$", target);
    if ip_re {
        return true;
    }

    // Domain pattern (basic)
    let domain_re = regex_lite(
        r"^([a-zA-Z0-9]([a-zA-Z0-9\-]{0,61}[a-zA-Z0-9])?\.)+[a-zA-Z]{2,}$",
        target,
    );
    domain_re
}

/// Simple regex match without pulling in the `regex` crate.
fn regex_lite(pattern: &str, input: &str) -> bool {
    // For IP validation
    if pattern.contains(r"(\d{1,3})") {
        let parts: Vec<&str> = input.split('.').collect();
        if parts.len() == 4 {
            return parts
                .iter()
                .all(|p| p.parse::<u16>().map(|n| n <= 255).unwrap_or(false));
        }
        return false;
    }

    // For domain validation: simplified check
    if pattern.contains("[a-zA-Z]") {
        let trimmed = input.trim();
        if trimmed.is_empty() || trimmed.starts_with('.') || trimmed.ends_with('.') {
            return false;
        }
        let labels: Vec<&str> = trimmed.split('.').collect();
        if labels.len() < 2 {
            return false;
        }
        // TLD must be at least 2 alpha chars
        let tld = labels.last().unwrap();
        if tld.len() < 2 || !tld.chars().all(|c| c.is_ascii_alphabetic()) {
            return false;
        }
        // Each label: alphanumeric with hyphens, not starting/ending with hyphen
        return labels.iter().all(|label| {
            !label.is_empty()
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-')
        });
    }

    false
}
