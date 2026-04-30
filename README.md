<p align="center">
  <img src="assets/banner.svg" alt="Sentinel-Core Banner" width="800" />
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Rust-000000?style=for-the-badge&logo=rust&logoColor=white" alt="Rust" />
  <img src="https://img.shields.io/badge/License-MIT-blue?style=for-the-badge" alt="MIT License" />
  <img src="https://img.shields.io/badge/Cross_Platform-macOS%20%7C%20Linux%20%7C%20Windows-green?style=for-the-badge" alt="Cross-Platform" />
  <img src="https://img.shields.io/badge/Async-Tokio-purple?style=for-the-badge" alt="Tokio" />
</p>

> [!NOTE]
> Sentinel-Core requires API keys from one or more intelligence providers for full functionality. Shodan InternetDB queries work without a key, but all other sources need valid API credentials.

---

## Overview

**Sentinel-Core** is a multi-source threat intelligence scanner that aggregates data from leading security APIs into a single, unified threat assessment. Query an IP address or domain and get a composite risk score backed by data from up to four intelligence sources, all from your terminal.

Built in Rust for speed, reliability, and minimal resource usage. All API queries run concurrently with automatic retry logic and exponential backoff.

## Features

- **Multi-source aggregation** -- queries Shodan, VirusTotal, AbuseIPDB, and Google Safe Browsing concurrently
- **Composite risk scoring** -- weighted algorithm produces a 0-100 threat score with SAFE/MALICIOUS verdict
- **Rich terminal output** -- colored, formatted tables with per-source breakdowns
- **JSON export** -- machine-readable output for pipelines and automation
- **Resilient by design** -- partial failures are captured as warnings; available data is always returned
- **Retry with backoff** -- automatic exponential backoff on transient failures
- **Configurable API keys** -- stored in `~/.sentinel-core/config.toml` or via environment variables
- **IP and domain support** -- automatically routes queries to the right API endpoints

## Supported Sources

| Source | IP | Domain | Key Required | Free Tier |
|--------|:--:|:------:|:------------:|:---------:|
| Shodan InternetDB | Yes | -- | No | Unlimited |
| Shodan Full API | Yes | -- | Yes | 100 queries/month |
| VirusTotal | Yes | Yes | Yes | 4 requests/min |
| AbuseIPDB | Yes | Yes* | Yes | 1,000 checks/day |
| Google Safe Browsing | -- | Yes | Yes | 10,000 requests/day |

*Domains are resolved to IPs via DNS before querying AbuseIPDB.

## Quick Start

### Build from source

```bash
git clone https://github.com/JennofrieDaguil/Sentinel-Core.git
cd Sentinel-Core
cargo build --release
```

The binary is at `target/release/sentinel-core`.

### Configure API keys

```bash
# Set keys (stored in ~/.sentinel-core/config.toml)
sentinel-core config set virustotal YOUR_VT_KEY
sentinel-core config set shodan YOUR_SHODAN_KEY
sentinel-core config set abuseipdb YOUR_ABUSEIPDB_KEY
sentinel-core config set safebrowsing YOUR_SAFEBROWSING_KEY

# Verify configuration
sentinel-core config show
```

Alternatively, set environment variables:

```bash
export VIRUSTOTAL_API_KEY="..."
export SHODAN_API_KEY="..."
export ABUSEIPDB_API_KEY="..."
export GOOGLE_SAFEBROWSING_API_KEY="..."
```

Environment variables take precedence over config file values.

## API Key Setup

| Provider | Get Key | Docs |
|----------|---------|------|
| Shodan | [account.shodan.io](https://account.shodan.io/) | [developer.shodan.io](https://developer.shodan.io/api) |
| VirusTotal | [virustotal.com/gui/join-us](https://www.virustotal.com/gui/join-us) | [docs.virustotal.com](https://docs.virustotal.com/reference/overview) |
| AbuseIPDB | [abuseipdb.com/register](https://www.abuseipdb.com/register) | [docs.abuseipdb.com](https://docs.abuseipdb.com/) |
| Google Safe Browsing | [console.cloud.google.com](https://console.cloud.google.com/apis/library/safebrowsing.googleapis.com) | [developers.google.com/safe-browsing](https://developers.google.com/safe-browsing/v4) |

## Usage

### Scan an IP address

```bash
sentinel-core scan 8.8.8.8
```

### Scan a domain

```bash
sentinel-core scan example.com
```

### JSON output

```bash
sentinel-core scan 1.1.1.1 --json
```

### JSON with raw API responses

```bash
sentinel-core scan 1.1.1.1 --json --raw
```

## Output Examples

### Table output

```
╭──────────────────────────────────────────────────────────────────────────────╮
│                      SENTINEL-CORE THREAT ASSESSMENT                       │
├──────────────────────────────────────────────────────────────────────────────┤
│ Target:  8.8.8.8                                                           │
│ Type:    IP Address                                                        │
│ Verdict: SAFE                                                              │
│ Risk:    12 / 100                                                          │
╰──────────────────────────────────────────────────────────────────────────────╯

╭──────────────────┬───────────────────────────────────────────────────────────╮
│ VirusTotal       │                                                         │
├──────────────────┼───────────────────────────────────────────────────────────┤
│ Detection Ratio  │ 0/93  (0 malicious, 0 suspicious)                       │
│ AS Owner         │ Google LLC                                              │
│ Location         │ US                                                      │
╰──────────────────┴───────────────────────────────────────────────────────────╯
```

### JSON output

```json
{
  "target": "8.8.8.8",
  "target_type": "ip",
  "verdict": "SAFE",
  "risk_score": 12,
  "sources": {
    "virustotal": { "stats": { "harmless": 93, "malicious": 0, "suspicious": 0, "undetected": 0 } },
    "shodan": { "source": "internetdb", "ports": [53, 443] },
    "abuseipdb": { "abuse_confidence_score": 0, "is_whitelisted": true }
  },
  "errors": []
}
```

## Architecture

```
sentinel-core/
├── Cargo.toml              # Dependencies and metadata
├── src/
│   ├── main.rs             # CLI entry point (clap)
│   ├── lib.rs              # Library exports
│   ├── config.rs           # API key management (~/.sentinel-core/config.toml)
│   ├── scanner.rs          # Orchestrator: concurrent queries, risk scoring, retry logic
│   ├── adapters/
│   │   ├── mod.rs
│   │   ├── shodan.rs       # Shodan InternetDB + Full API
│   │   ├── virustotal.rs   # VirusTotal v3 (IP + Domain)
│   │   ├── abuseipdb.rs    # AbuseIPDB v2 + DNS resolution
│   │   └── safebrowsing.rs # Google Safe Browsing v4
│   ├── models/
│   │   ├── mod.rs
│   │   └── intel.rs        # ThreatResult, SourceData, per-source types
│   └── output/
│       ├── mod.rs
│       ├── table.rs        # Rich terminal tables (comfy-table + colored)
│       └── json.rs         # JSON export
├── assets/
│   └── banner.svg
└── README.md
```

### Risk Score Algorithm

The composite risk score uses a weighted formula across all available sources:

1. **VirusTotal** -- detection ratio (malicious x2 + suspicious / total) and inverted reputation
2. **Shodan** -- 15 points per known vulnerability
3. **Safe Browsing** -- threat type severity (MALWARE=90, SOCIAL_ENGINEERING=85, UNWANTED_SOFTWARE=60)
4. **AbuseIPDB** -- abuse confidence score, distinct reporter count, usage type boost

Final score = **70% max(individual scores) + 30% average(individual scores)**

Verdict: score >= 50 = `MALICIOUS`, otherwise `SAFE`.

## License

MIT License. See [LICENSE](LICENSE) for details.

## Author

**Jennofrie Daguil**
