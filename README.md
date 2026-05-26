<p align="center">
  <img src="assets/banner.svg" alt="Sentinel-Core Banner" width="800" />
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Rust-000000?style=for-the-badge&logo=rust&logoColor=white" alt="Rust" />
  <img src="https://img.shields.io/badge/Version-2.0.0-crimson?style=for-the-badge" alt="Version" />
  <img src="https://img.shields.io/badge/License-MIT-0078D4?style=for-the-badge" alt="MIT License" />
  <img src="https://img.shields.io/badge/Async-Tokio-6C3483?style=for-the-badge&logo=rust&logoColor=white" alt="Tokio Async" />
  <img src="https://img.shields.io/badge/Platform-macOS%20%7C%20Linux%20%7C%20Windows-2ECC71?style=for-the-badge" alt="Cross-Platform" />
</p>

<p align="center">
  <strong>Multi-source threat intelligence scanner — built in Rust.</strong><br/>
  Aggregate Shodan, VirusTotal, AbuseIPDB, and Google Safe Browsing into a single composite risk score, from your terminal.
</p>

---

> [!NOTE]
> Sentinel-Core requires API keys from one or more intelligence providers for full functionality. Shodan InternetDB queries work without a key; all other sources require valid credentials.

---

## Overview

**Sentinel-Core** is a production-grade threat intelligence CLI that fires concurrent queries against four industry-leading security data sources and synthesises the results into a single, actionable verdict. Submit an IPv4 address or domain and receive a **composite risk score (0–100)** with per-source breakdowns — all in under a second on most queries.

Built in Rust for zero-overhead async I/O, minimal binary size, and reliable cross-platform operation. Partial source failures are captured as warnings so you always get the best assessment from whatever data is available.

---

## Architecture

### System Query Flow

```mermaid
flowchart LR
    User["User Input\n(IP / Domain)"] --> CLI["Sentinel-Core CLI\nclap argument parser"]
    CLI --> Scanner["Scan Orchestrator\nscanner.rs"]

    Scanner -->|"async / concurrent"| VT["VirusTotal v3\nIP & Domain"]
    Scanner -->|"async / concurrent"| Shodan["Shodan\nInternetDB + Full API"]
    Scanner -->|"async / concurrent"| Abuse["AbuseIPDB v2\nIP (+ DNS for domains)"]
    Scanner -->|"async / concurrent"| SB["Google Safe Browsing v4\nDomain only"]

    VT --> RSE["Risk Score Engine\nWeighted algorithm"]
    Shodan --> RSE
    Abuse --> RSE
    SB --> RSE

    RSE --> Verdict["Composite Score\n0–100 · SAFE / MALICIOUS"]
    Verdict --> TableOut["Colored Terminal\nTable Output"]
    Verdict --> JSONOut["JSON Export\n--json / --raw"]
```

### Concurrent Query Sequence

```mermaid
sequenceDiagram
    actor User
    participant CLI as sentinel-core CLI
    participant Orch as Scan Orchestrator
    participant VT as VirusTotal
    participant Shodan as Shodan
    participant Abuse as AbuseIPDB
    participant SB as Safe Browsing
    participant RSE as Risk Score Engine

    User->>CLI: sentinel-core scan <target>
    CLI->>Orch: scan(config, target)

    note over Orch: tokio::join! — all four queries fire simultaneously

    par Concurrent API Calls
        Orch->>VT: fetch_virustotal_{ip,domain}()
        Orch->>Shodan: fetch_shodan_data()
        Orch->>Abuse: fetch_abuseipdb_data()
        Orch->>SB: fetch_safebrowsing_data()
    end

    note over VT,SB: Each adapter retries up to 3×\nwith exponential backoff (1s → 2s → 4s)

    VT-->>Orch: VirusTotalData | Error
    Shodan-->>Orch: ShodanData | Error
    Abuse-->>Orch: AbuseIpdbData | Error
    SB-->>Orch: SafeBrowsingData | Error

    Orch->>RSE: calculate_risk_score(vt, shodan, sb, abuse)
    RSE-->>Orch: risk_score: u32, verdict: ThreatVerdict

    alt --json flag
        Orch-->>CLI: ThreatResult (JSON)
        CLI-->>User: Structured JSON output
    else table mode (default)
        Orch-->>CLI: ThreatResult (struct)
        CLI-->>User: Colored terminal tables
    end
```

### Risk Score Algorithm

The composite score is computed from all responding sources using a weighted formula:

```mermaid
flowchart TD
    S1["VirusTotal\ndetection ratio + reputation"] --> W["Individual\nSource Scores"]
    S2["Shodan\n+15 pts per known CVE"] --> W
    S3["AbuseIPDB\nconfidence score + reporter count"] --> W
    S4["Safe Browsing\nMALWARE=90 · SOCIAL_ENG=85\nUNWANTED_SW=60"] --> W

    W --> Max["max(scores)"]
    W --> Avg["avg(scores)"]

    Max -->|"× 0.70"| Final["Composite Risk Score\n= 70% max + 30% avg"]
    Avg -->|"× 0.30"| Final

    Final --> V{"score ≥ 50?"}
    V -->|"Yes"| MAL["Verdict: MALICIOUS"]
    V -->|"No"| SAFE["Verdict: SAFE"]
```

---

## Features

| Feature | Detail |
|---|---|
| **Multi-source aggregation** | Queries Shodan, VirusTotal, AbuseIPDB, and Google Safe Browsing concurrently via `tokio::join!` |
| **Composite risk scoring** | Weighted algorithm (70% max + 30% avg) produces a 0–100 threat score with SAFE/MALICIOUS verdict |
| **Rich terminal output** | Colored, formatted tables with per-source breakdowns via `comfy-table` + `colored` |
| **JSON export** | Machine-readable output (`--json`) with optional raw API payloads (`--raw`) for pipelines and automation |
| **Resilient by design** | Partial source failures are captured in `errors[]`; available data is always returned |
| **Exponential backoff retry** | Automatic retry on transient failures: 1s → 2s → 4s delays, up to 3 attempts |
| **Flexible key management** | API keys stored in `~/.sentinel-core/config.toml` or overridden via environment variables |
| **IP and domain support** | Automatically routes queries to the correct API endpoints; domains resolved via DNS for AbuseIPDB |
| **Zero dependencies at runtime** | Single statically-linked binary — no system dependencies, no runtime, no containers |

---

## Supported Intelligence Sources

| Source | IP | Domain | Key Required | Free Tier |
|:-------|:--:|:------:|:------------:|:---------:|
| Shodan InternetDB | Yes | — | No | Unlimited |
| Shodan Full API | Yes | — | Yes | 100 queries/month |
| VirusTotal v3 | Yes | Yes | Yes | 4 requests/min |
| AbuseIPDB v2 | Yes | Yes* | Yes | 1,000 checks/day |
| Google Safe Browsing v4 | — | Yes | Yes | 10,000 requests/day |

> *Domains are automatically resolved to IPs via DNS before querying AbuseIPDB.

---

## Quick Start

### Build from Source

```bash
git clone https://github.com/JennofrieDaguil/Sentinel-Core.git
cd Sentinel-Core
cargo build --release
```

The compiled binary is placed at `target/release/sentinel-core`. Add it to your `$PATH` for system-wide access.

### Configure API Keys

```bash
# Store keys in ~/.sentinel-core/config.toml
sentinel-core config set virustotal    YOUR_VT_KEY
sentinel-core config set shodan        YOUR_SHODAN_KEY
sentinel-core config set abuseipdb     YOUR_ABUSEIPDB_KEY
sentinel-core config set safebrowsing  YOUR_SAFEBROWSING_KEY

# Verify all sources are configured
sentinel-core config show
```

Alternatively, export keys as environment variables (these take precedence over the config file):

```bash
export VIRUSTOTAL_API_KEY="..."
export SHODAN_API_KEY="..."
export ABUSEIPDB_API_KEY="..."
export GOOGLE_SAFEBROWSING_API_KEY="..."
```

---

## API Key Registration

| Provider | Registration | API Documentation |
|:---------|:-------------|:------------------|
| Shodan | [account.shodan.io](https://account.shodan.io/) | [developer.shodan.io](https://developer.shodan.io/api) |
| VirusTotal | [virustotal.com/gui/join-us](https://www.virustotal.com/gui/join-us) | [docs.virustotal.com](https://docs.virustotal.com/reference/overview) |
| AbuseIPDB | [abuseipdb.com/register](https://www.abuseipdb.com/register) | [docs.abuseipdb.com](https://docs.abuseipdb.com/) |
| Google Safe Browsing | [console.cloud.google.com](https://console.cloud.google.com/apis/library/safebrowsing.googleapis.com) | [developers.google.com/safe-browsing](https://developers.google.com/safe-browsing/v4) |

---

## Usage

### Scan an IP Address

```bash
sentinel-core scan 8.8.8.8
```

### Scan a Domain

```bash
sentinel-core scan example.com
```

### JSON Output

```bash
sentinel-core scan 1.1.1.1 --json
```

### JSON with Raw API Responses

```bash
sentinel-core scan 1.1.1.1 --json --raw
```

---

## Output Examples

### Terminal Table (Default)

```
╭──────────────────────────────────────────────────────────────────────────────╮
│                      SENTINEL-CORE THREAT ASSESSMENT                        │
├──────────────────────────────────────────────────────────────────────────────┤
│ Target:  8.8.8.8                                                            │
│ Type:    IP Address                                                         │
│ Verdict: SAFE                                                               │
│ Risk:    12 / 100                                                           │
╰──────────────────────────────────────────────────────────────────────────────╯

╭──────────────────┬───────────────────────────────────────────────────────────╮
│ VirusTotal       │                                                          │
├──────────────────┼───────────────────────────────────────────────────────────┤
│ Detection Ratio  │ 0/93  (0 malicious, 0 suspicious)                        │
│ AS Owner         │ Google LLC                                               │
│ Location         │ US                                                       │
╰──────────────────┴───────────────────────────────────────────────────────────╯
```

### JSON Output (`--json`)

```json
{
  "target": "8.8.8.8",
  "target_type": "ip",
  "verdict": "SAFE",
  "risk_score": 12,
  "sources": {
    "virustotal": {
      "stats": { "harmless": 93, "malicious": 0, "suspicious": 0, "undetected": 0 }
    },
    "shodan": {
      "source": "internetdb",
      "ports": [53, 443]
    },
    "abuseipdb": {
      "abuse_confidence_score": 0,
      "is_whitelisted": true
    }
  },
  "errors": []
}
```

---

## Project Structure

```
sentinel-core/
├── Cargo.toml                  # Package manifest and dependencies
├── src/
│   ├── main.rs                 # CLI entry point (clap argument parsing)
│   ├── lib.rs                  # Library crate exports
│   ├── config.rs               # API key management (~/.sentinel-core/config.toml)
│   ├── scanner.rs              # Scan orchestrator: concurrent queries, retry, risk scoring
│   ├── adapters/
│   │   ├── mod.rs
│   │   ├── shodan.rs           # Shodan InternetDB + Full API adapter
│   │   ├── virustotal.rs       # VirusTotal v3 — IP and domain endpoints
│   │   ├── abuseipdb.rs        # AbuseIPDB v2 + DNS resolution for domains
│   │   └── safebrowsing.rs     # Google Safe Browsing v4 adapter
│   ├── models/
│   │   ├── mod.rs
│   │   └── intel.rs            # ThreatResult, SourceData, per-source typed structs
│   └── output/
│       ├── mod.rs
│       ├── table.rs            # Colored terminal tables (comfy-table + colored)
│       └── json.rs             # JSON serialization and export
└── assets/
    └── banner.svg
```

---

## Dependencies

| Crate | Purpose |
|:------|:--------|
| `tokio` | Async runtime with full feature set |
| `reqwest` | HTTP client (rustls-tls, no OpenSSL dependency) |
| `clap` | CLI argument parsing with derive macros |
| `serde` / `serde_json` | Serialization and JSON handling |
| `toml` | Config file parsing |
| `trust-dns-resolver` | Async DNS resolution for domain→IP mapping |
| `comfy-table` | Rich terminal table rendering |
| `colored` | Cross-platform terminal color output |
| `anyhow` / `thiserror` | Ergonomic error handling |
| `dirs` | Platform-appropriate config directory resolution |

---

## License

This project is released under the [MIT License](LICENSE).

---

## About

**Sentinel-Core** is developed and maintained by **JD Digital Systems**.

For enterprise licensing, support agreements, or custom integration enquiries, contact us through the repository.
