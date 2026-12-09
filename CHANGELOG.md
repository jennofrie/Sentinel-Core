# Changelog

All notable changes are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses
[Semantic Versioning](https://semver.org/).

## [3.0.0] - 2026-12-10

### Added
- Indicator types: IPv6, URLs, and MD5/SHA1/SHA256 file hashes, with
  refanging of defanged input (`hxxp`, `[.]`, `(dot)`, `[:]`).
- `extract`: pull every indicator out of free text (reports, emails,
  tickets), skipping file-name lookalikes and version strings.
- Bulk scanning from arguments, files (`-f`) and stdin, de-duplicated, with
  bounded concurrency and results in input order.
- Sources that need no key: AlienVault OTX, GreyNoise Community, CIRCL
  hashlookup (known-good files) and RDAP (domain age, registrar, abuse
  contact).
- abuse.ch sources with one free Auth-Key: URLhaus, ThreatFox, MalwareBazaar.
- VirusTotal URL and file lookups; Shodan InternetDB tags (C2, malware,
  scanner, Tor).
- Offline blocklists via `update`: Spamhaus DROP (IPv4/IPv6), FireHOL
  Level 1, Tor exit nodes and OpenPhish, matched locally.
- Four-level verdict (MALICIOUS, SUSPICIOUS, BENIGN, UNKNOWN), findings per
  source, corroboration and benign evidence in the score, configurable
  thresholds and per-source weights, and `--explain`.
- Output formats: NDJSON, CSV (formula-safe), Markdown; `--defang`.
- Exit codes for CI: 3 malicious, 2 suspicious with `--fail-on suspicious`,
  1 error, 64 usage.
- `hash` command (local MD5/SHA1/SHA256, optional lookup), `sources`,
  `config unset`, `config path`, `cache stats|clear`.
- Per-source rate limits matching free tiers, an on-disk TTL cache, and
  non-routable address detection (private, loopback, CGNAT, documentation).
- Tests: unit tests, mock-server end-to-end tests for every source and CLI
  contract tests; CI on Linux, macOS and Windows with clippy, rustfmt,
  cargo-audit and an MSRV check; release binaries for tags.
- MIT LICENSE file (the license was declared but the file was missing).

### Changed
- "No data" is now UNKNOWN instead of SAFE; SAFE is renamed BENIGN.
- JSON output gains `summary`, `coverage`, `findings`, `not_configured` and
  `explain`; `sources` holds normalised per-source data keyed by source ID.
- Retries only network errors, 429 and 5xx, honouring `Retry-After`;
  authentication and client errors fail immediately.
- The config file is written with mode 0600; `config set` reads the key from
  stdin when no value is given, keeping it out of shell history.
- `trust-dns-resolver` (abandoned) replaced by the system resolver;
  `chrono` replaced by `jiff`. Minimum Rust version 1.88.

### Fixed
- A positive VirusTotal reputation (a good sign) was scored as high risk.
- AbuseIPDB requests sent the API key as a query parameter instead of the
  documented `Key` header.
- AbuseIPDB hosting/data-centre usage types were never recognised (case).
- Permanent errors (401, 404) were retried with multi-second sleeps.
- Network error messages could include URLs carrying API keys.
- Cargo.toml pointed at the wrong repository URL.

## [2.0.0] - 2026-04-30
- Rust rewrite: Shodan, VirusTotal, AbuseIPDB and Google Safe Browsing with
  a composite score, table and JSON output.

## [1.0.0] - 2025-11-30
- Web dashboard (superseded by the CLI).
