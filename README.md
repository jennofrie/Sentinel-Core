<p align="center">
  <img src="assets/banner.svg" alt="Sentinel-Core Banner" width="800" />
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Rust-000000?style=for-the-badge&logo=rust&logoColor=white" alt="Rust" />
  <img src="https://img.shields.io/badge/Version-3.0.0-crimson?style=for-the-badge" alt="Version" />
  <img src="https://img.shields.io/badge/License-MIT-0078D4?style=for-the-badge" alt="MIT License" />
  <img src="https://img.shields.io/badge/Platform-macOS%20%7C%20Linux%20%7C%20Windows-2ECC71?style=for-the-badge" alt="Cross-Platform" />
  <a href="https://github.com/jennofrie/Sentinel-Core/actions"><img src="https://img.shields.io/github/actions/workflow/status/jennofrie/Sentinel-Core/ci.yml?style=for-the-badge&label=CI" alt="CI" /></a>
</p>

<p align="center">
  <strong>Threat intelligence for IPs, domains, URLs and file hashes, from your terminal.</strong><br/>
  Eleven intelligence sources plus offline blocklists, combined into one explainable verdict.
</p>

---

> [!NOTE]
> Sentinel-Core works **with no API keys at all**: OTX, Shodan InternetDB, GreyNoise Community, CIRCL hashlookup, RDAP and the offline blocklists need none. Add free keys for VirusTotal, AbuseIPDB, Google Safe Browsing and abuse.ch to widen coverage.

## Contents

- [What it does](#what-it-does)
- [What's new in 3.0](#whats-new-in-30)
- [Install](#install)
- [Quick start](#quick-start)
- [Sources](#sources)
- [Verdicts and scoring](#verdicts-and-scoring)
- [Commands](#commands)
- [Output formats and exit codes](#output-formats-and-exit-codes)
- [Configuration](#configuration)
- [Privacy and terms](#privacy-and-terms)
- [Architecture](#architecture)
- [Development](#development)
- [License](#license)

---

## What it does

Give Sentinel-Core an indicator, or a whole incident report, and it:

1. **parses** IPv4/IPv6 addresses, domains, URLs and MD5/SHA1/SHA256 hashes, refanging pasted indicators (`hxxps://evil[.]com`, `1[.]2[.]3[.]4`);
2. **skips** private, loopback and documentation addresses instead of wasting quota on them;
3. **resolves** domains so IP-only sources can still answer;
4. **queries** every applicable source concurrently, within each service's rate limit, with an on-disk cache;
5. **checks** offline blocklists (Spamhaus DROP, FireHOL Level 1, Tor exits, OpenPhish) with no network at scan time;
6. **combines** the answers into a four-level verdict with a 0–100 risk score and an explanation of every point.

```text
  login.phish-example.top  MALICIOUS  (Domain)
  risk score 100/100 · 5 of 5 sources answered
  safebrowsing: listed: SOCIAL_ENGINEERING
╭──────────────┬────────────┬───────┬───────────────────────────────────────────────────╮
│ Source       ┆ Level      ┆ Score ┆ Finding                                           │
╞══════════════╪════════════╪═══════╪═══════════════════════════════════════════════════╡
│ safebrowsing ┆ malicious  ┆ 88    ┆ listed: SOCIAL_ENGINEERING                        │
│ urlhaus      ┆ malicious  ┆ 90    ┆ hosts 4 malware URLs (2 online)                   │
│ rdap         ┆ suspicious ┆ 55    ┆ phish-example.top was registered 3 days ago       │
│ feeds        ┆ suspicious ┆ 60    ┆ host serves phishing URLs listed on OpenPhish     │
│ otx          ┆ info       ┆ -     ┆ no OTX pulses                                     │
╰──────────────┴────────────┴───────┴───────────────────────────────────────────────────╯
```

---

## What's new in 3.0

| | 2.x | 3.0 |
|---|---|---|
| Indicators | IPv4, domain | **IPv4, IPv6, domain, URL, MD5/SHA1/SHA256**; defanged input; IOC extraction from text |
| Sources | 4 (3 need keys) | **11 + offline blocklists**; 6 work without keys |
| Verdict | SAFE / MALICIOUS; no data = SAFE | **MALICIOUS / SUSPICIOUS / BENIGN / UNKNOWN**; no data = UNKNOWN |
| Scoring | VirusTotal reputation +10 counted as risk 90 | Strongest signal + corroboration − benign evidence; per-source weights; `--explain` |
| Input | One target | Many targets, files, stdin, `--extract` from free text, de-duplicated |
| Reliability | Retried 401/404 with sleeps; key could appear in errors | Retries only network/429/5xx, honours Retry-After, per-source rate limits, cache, keys redacted |
| AbuseIPDB | Key sent as a query parameter | Key in the `Key` header as documented |
| Output | Table, JSON | Table, JSON, NDJSON, CSV, Markdown; `--defang` |
| CI use | Exit 0 always | Exit 3 malicious, 2 suspicious (opt-in), `--fail-on` |
| Config | Plain file, default permissions; keys on the command line | File mode 0600; `config set` reads keys from stdin; env vars |
| Tests | None | Unit, mock-server end-to-end for every source, CLI contract tests; CI on Linux, macOS, Windows |

---

## Install

```bash
git clone https://github.com/jennofrie/Sentinel-Core.git
cd Sentinel-Core
cargo install --path .        # Rust 1.88+
```

Tagged releases attach prebuilt binaries for Linux, macOS (Intel and Apple Silicon) and Windows.

---

## Quick start

```bash
sentinel-core update                                   # download offline blocklists (~1 MB)
sentinel-core scan 45.33.32.156                        # works with no keys
sentinel-core scan hxxps://login[.]bad[.]example/x     # defanged input is fine
sentinel-core scan 44d88612fea8a8f36de82e1278abb02f    # file hash
sentinel-core scan -f iocs.txt --format csv > out.csv  # bulk, one indicator per line
sentinel-core scan --extract - < incident-report.txt   # every indicator in a document
sentinel-core hash suspicious.exe --scan               # hash locally, look up the SHA256
sentinel-core scan --explain 185.220.101.1             # show how the score was built

sentinel-core config set virustotal                    # paste the key on stdin (stays out of shell history)
sentinel-core sources                                  # what each source covers and needs
```

---

## Sources

| ID | Source | Covers | Key | Notes |
|---|---|---|---|---|
| `virustotal` | VirusTotal v3 | ip, domain, url, hash | required (free) | 4/min, 500/day, non-commercial |
| `abuseipdb` | AbuseIPDB | ip (and resolved domains) | required (free) | 1,000 checks/day |
| `shodan` | Shodan InternetDB | ip (and resolved domains) | optional | free InternetDB; full host API with a key |
| `safebrowsing` | Google Safe Browsing v4 | domain, url | required (free) | non-commercial |
| `otx` | AlienVault OTX | ip, domain, url, hash | optional | pulses, malware families, ATT&CK IDs; OTX's own allowlist |
| `greynoise` | GreyNoise Community | IPv4 (and resolved domains) | optional | mass scanners vs. known business services (RIOT) |
| `urlhaus` | URLhaus (abuse.ch) | ip, domain, url, MD5/SHA256 | free Auth-Key | malware distribution URLs |
| `threatfox` | ThreatFox (abuse.ch) | ip, domain, url, MD5/SHA256 | free Auth-Key | C2 and malware IOCs with family and confidence |
| `malwarebazaar` | MalwareBazaar (abuse.ch) | hash | free Auth-Key | known malware samples |
| `hashlookup` | CIRCL hashlookup | hash | none | known-good files (NSRL, OS packages): lowers false positives |
| `rdap` | RDAP | domain, url | none | registration age, status, registrar, abuse contact |
| `feeds` | Offline blocklists | ip, domain, url | none | Spamhaus DROP v4/v6, FireHOL Level 1, Tor exits, OpenPhish; `sentinel-core update` |

One abuse.ch key (from [auth.abuse.ch](https://auth.abuse.ch/)) unlocks URLhaus, ThreatFox and MalwareBazaar.

Select or exclude sources per run with `--sources otx,feeds` or `--skip greynoise`, or permanently with `disabled_sources` in the config.

---

## Verdicts and scoring

Each source turns its answer into **findings**: `malicious`, `suspicious`, `benign` (evidence of legitimacy) or `info` (context such as open ports or registration date).

| Verdict | Meaning |
|---|---|
| **MALICIOUS** | risk score ≥ 70 |
| **SUSPICIOUS** | risk score ≥ 40 |
| **BENIGN** | sources answered and the score stayed below 40 |
| **UNKNOWN** | no source had an opinion (no keys, not found anywhere, or a non-routable address) |

The risk score is the strongest weighted bad finding, plus 5 for each additional independent source that is at least suspicious (up to +15), minus half of the strongest benign finding. Crowd-sourced signals are capped: OTX pulses alone reach Suspicious, never Malicious, and an OTX allowlist entry overrides them. A single VirusTotal engine is Suspicious, not Malicious. A CIRCL known-good hit or a GreyNoise RIOT match pulls the score down.

Thresholds and per-source weights live in the config (`[scoring]`), and `--explain` prints each finding's raw score, weight and contribution.

---

## Commands

| Command | Purpose |
|---|---|
| `scan [TARGETS]... [-f FILE]... [-]` | Look up indicators. `-` or piped input reads stdin; `--extract` pulls indicators out of free text |
| `extract [FILE]` | Print the indicators in a text (refanged, de-duplicated); `--json`, `--defang` |
| `hash FILE...` | MD5, SHA1 and SHA256 computed locally; `--scan` looks up the SHA256. Files are never uploaded |
| `update [--force]` | Download the offline blocklists (skips copies younger than an hour; a failed download keeps the previous copy) |
| `sources` | Coverage, key status and terms of every source |
| `config set KEY [VALUE]` / `unset` / `show` / `path` | Manage keys and settings |
| `cache stats` / `clear` | Inspect or empty the response cache |

Scan options: `--format table|json|ndjson|csv|md` (`-j` = json), `--raw`, `--sources`, `--skip`, `--offline`, `--no-cache`, `--refresh`, `--concurrency N`, `--fail-on malicious|suspicious|never`, `--explain`, `--defang`.

---

## Output formats and exit codes

- **table**: per-indicator detail, plus a summary table for bulk scans.
- **json**: an object for one indicator, an array for several. Fields: `target`, `target_type`, `verdict`, `risk_score`, `summary`, `coverage`, `resolved_ips`, `findings[]`, `sources{}`, `errors[]`, `not_configured[]`, `explain[]`.
- **ndjson**: one JSON object per line, streamed as results arrive.
- **csv**: `target,type,verdict,risk_score,answered,queried,summary,malicious_sources,errors` (cells starting with `= + - @` are neutralised against spreadsheet formula injection).
- **md**: a Markdown table plus details, for tickets and pull requests.

Results go to stdout; progress, warnings and skipped inputs go to stderr.

| Exit code | Meaning |
|---|---|
| 0 | No indicator reached the `--fail-on` level |
| 3 | At least one MALICIOUS (default `--fail-on malicious`) |
| 2 | At least one SUSPICIOUS, with `--fail-on suspicious` |
| 1 | Runtime error (unreadable file, no valid indicators, bad config) |
| 64 | Invalid command-line usage |

```yaml
# GitHub Actions: fail the job if any host in a deployment allowlist is flagged
- run: sentinel-core scan --format md --fail-on suspicious -f deploy-hosts.txt
```

---

## Configuration

`~/.sentinel-core/config.toml` (or `$SENTINEL_CORE_HOME/config.toml`), written with mode 0600. See [`examples/config.toml`](examples/config.toml).

```toml
[api_keys]
virustotal = "..."
abuseipdb = "..."
abusech = "..."

[settings]
timeout_secs = 20
max_retries = 2
abuseipdb_max_age_days = 90
concurrency = 4
cache = true

[scoring]
malicious = 70
suspicious = 40
[scoring.weights]
otx = 0.8
greynoise = 1.2

[rate_limits]      # requests per minute; raise for paid plans
virustotal = 4

disabled_sources = []
```

Environment variables override the file: `VIRUSTOTAL_API_KEY`, `ABUSEIPDB_API_KEY`, `GOOGLE_SAFEBROWSING_API_KEY`, `SHODAN_API_KEY`, `GREYNOISE_API_KEY`, `OTX_API_KEY`, `ABUSECH_AUTH_KEY`. Configuration files from 2.x load unchanged.

Answers are cached under your OS cache directory (`sentinel-core cache stats`) with per-source lifetimes: 6 h for Safe Browsing and abuse.ch, 12 h for AbuseIPDB, 24 h for most sources, 7 days for RDAP. Errors are never cached and cache keys never contain API keys.

---

## Privacy and terms

- Indicators you scan are sent to the selected third-party services. Use `--offline` (blocklists only) or `--sources` to control exactly where data goes. Files are hashed locally and never uploaded; URLs are looked up, never submitted for scanning.
- Several free tiers are **non-commercial only** (VirusTotal public API, Google Safe Browsing, Shodan InternetDB, OpenPhish community). `sentinel-core sources` shows each source's terms.
- API keys are never written to the cache or to error messages.

---

## Architecture

```text
src/
  target.rs      indicator parsing, refang/defang, non-routable ranges, IOC extraction
  sources/       one module per service + the registry (coverage, keys, terms)
  feeds.rs       blocklist download, validation and offline matching
  http.rs        shared client, per-source rate limiter, retry policy, key redaction
  cache.rs       on-disk TTL cache (0600 files, per-source lifetimes)
  scoring.rs     findings → verdict, risk score and explanation (pure, unit-tested)
  scanner.rs     resolution, concurrent fan-out, bulk scanning in input order
  output.rs      table, JSON, NDJSON, CSV, Markdown
  hashing.rs     local MD5/SHA1/SHA256
  main.rs        commands, exit codes
```

---

## Development

```bash
cargo test                       # unit + mock-server end-to-end + CLI tests (no network needed for sources)
cargo clippy --all-targets -- -D warnings
cargo audit
```

Every source has a mock-server test with a realistic response, including the edge cases that matter: GreyNoise's 404 "not observed" answer, OTX allowlisting, AbuseIPDB's header authentication, VirusTotal URL identifiers, RDAP subdomain walking, auth failures that must not be retried and must not leak keys, and the cache.

---

## License

[MIT](LICENSE) © JD Digital Systems.

## About

**Sentinel-Core** is developed and maintained by **JD Digital Systems**.
