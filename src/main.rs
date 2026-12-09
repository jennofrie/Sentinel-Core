//! sentinel-core command line.

use std::collections::HashMap;
use std::io::{self, IsTerminal, Read, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{bail, Context, Result};
use clap::{Args, Parser, Subcommand, ValueEnum};
use colored::Colorize;
use futures::StreamExt;

use sentinel_core::cache::Cache;
use sentinel_core::config::{Config, KEYS};
use sentinel_core::feeds::{self, FeedSet, FEEDS};
use sentinel_core::http::Http;
use sentinel_core::output::{self, Format};
use sentinel_core::scanner::{self, Report, Selection};
use sentinel_core::scoring::Verdict;
use sentinel_core::sources::{registry, Ctx, Endpoints};
use sentinel_core::target::{self, Target};

/// Exit codes (a contract for scripts and CI).
const EXIT_OK: u8 = 0;
const EXIT_ERROR: u8 = 1;
const EXIT_SUSPICIOUS: u8 = 2;
const EXIT_MALICIOUS: u8 = 3;
const EXIT_USAGE: u8 = 64;

#[derive(Parser)]
#[command(
    name = "sentinel-core",
    version,
    about = "Threat intelligence for IPs, domains, URLs and file hashes",
    long_about = "Looks up indicators in free and keyed intelligence sources and offline blocklists, \
                  and combines the answers into an explainable verdict.\n\n\
                  Exit codes: 0 ok, 2 suspicious (with --fail-on suspicious), 3 malicious, 1 error, 64 usage."
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Look up one or more indicators (arguments, files, or stdin)
    Scan(ScanArgs),
    /// Print the indicators found in text (refanged and de-duplicated)
    Extract {
        /// File to read ("-" or omitted = stdin)
        file: Option<PathBuf>,
        /// Print JSON with each indicator's type
        #[arg(long)]
        json: bool,
        /// Defang output for safe sharing
        #[arg(long)]
        defang: bool,
    },
    /// Compute MD5, SHA1 and SHA256 of files locally (files are never uploaded)
    Hash {
        #[arg(required = true)]
        files: Vec<PathBuf>,
        /// Look up each file's SHA256
        #[arg(long)]
        scan: bool,
        #[command(flatten)]
        opts: ScanOpts,
    },
    /// Download the offline blocklists (Spamhaus DROP, FireHOL, Tor exits, OpenPhish)
    Update {
        /// Download even if the copies are less than an hour old
        #[arg(long)]
        force: bool,
    },
    /// List sources, what they cover and whether they are configured
    Sources,
    /// Manage API keys and settings
    Config {
        #[command(subcommand)]
        action: ConfigAction,
    },
    /// Inspect or clear the response cache
    Cache {
        #[command(subcommand)]
        action: CacheAction,
    },
}

#[derive(Args)]
struct ScanArgs {
    /// Indicators to scan; "-" reads stdin
    targets: Vec<String>,
    /// Read indicators from a file (one per line, or any text with --extract)
    #[arg(short = 'f', long = "file")]
    files: Vec<PathBuf>,
    /// Pull every indicator out of the input text instead of reading one per line
    #[arg(long)]
    extract: bool,
    #[command(flatten)]
    opts: ScanOpts,
}

#[derive(Args, Clone)]
struct ScanOpts {
    /// Output format
    #[arg(long, value_enum, default_value_t = Format::Table)]
    format: Format,
    /// Shorthand for --format json
    #[arg(long, short = 'j')]
    json: bool,
    /// Keep every per-source field in JSON output
    #[arg(long)]
    raw: bool,
    /// Only these sources (comma-separated IDs; see `sentinel-core sources`)
    #[arg(long, value_delimiter = ',')]
    sources: Vec<String>,
    /// Skip these sources
    #[arg(long, value_delimiter = ',')]
    skip: Vec<String>,
    /// Offline blocklists only: no network lookups
    #[arg(long)]
    offline: bool,
    /// Do not read or write the cache
    #[arg(long)]
    no_cache: bool,
    /// Ignore cached answers (fresh answers are still cached)
    #[arg(long)]
    refresh: bool,
    /// Targets scanned in parallel
    #[arg(long)]
    concurrency: Option<usize>,
    /// Exit non-zero when a verdict reaches this level
    #[arg(long, value_enum, default_value_t = FailOn::Malicious)]
    fail_on: FailOn,
    /// Show how each finding contributed to the score
    #[arg(long)]
    explain: bool,
    /// Defang indicators in the output
    #[arg(long)]
    defang: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
enum FailOn {
    Malicious,
    Suspicious,
    Never,
}

#[derive(Subcommand)]
enum ConfigAction {
    /// Set an API key. Omit the value to type it without echo-free history exposure (read from stdin)
    Set { key: String, value: Option<String> },
    /// Remove an API key from the config file
    Unset { key: String },
    /// Show configuration status
    Show,
    /// Print the config file path
    Path,
}

#[derive(Subcommand)]
enum CacheAction {
    /// Entries and size
    Stats,
    /// Delete all cached answers
    Clear,
}

fn main() -> ExitCode {
    let cli = match Cli::try_parse() {
        Ok(c) => c,
        Err(e) => {
            let code = if e.use_stderr() { EXIT_USAGE } else { EXIT_OK };
            let _ = e.print();
            return ExitCode::from(code);
        }
    };
    let rt = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(e) => {
            eprintln!("error: {e}");
            return ExitCode::from(EXIT_ERROR);
        }
    };
    match rt.block_on(run(cli)) {
        Ok(code) => ExitCode::from(code),
        Err(e) => {
            eprintln!("{} {e:#}", "error:".red().bold());
            ExitCode::from(EXIT_ERROR)
        }
    }
}

async fn run(cli: Cli) -> Result<u8> {
    match cli.command {
        Commands::Scan(args) => {
            let targets = collect_targets(&args)?;
            scan(targets, args.opts).await
        }
        Commands::Extract { file, json, defang } => {
            let text = read_input(file.as_deref())?;
            let found = target::extract(&text);
            let mut out = io::stdout().lock();
            if json {
                let items: Vec<serde_json::Value> = found
                    .iter()
                    .map(|t| serde_json::json!({"type": t.kind(), "value": if defang { t.defanged() } else { t.to_string() }}))
                    .collect();
                serde_json::to_writer_pretty(&mut out, &items)?;
                writeln!(out)?;
            } else {
                for t in &found {
                    writeln!(out, "{}", if defang { t.defanged() } else { t.to_string() })?;
                }
            }
            if found.is_empty() {
                eprintln!("no indicators found");
            }
            Ok(EXIT_OK)
        }
        Commands::Hash {
            files,
            scan: do_scan,
            opts,
        } => {
            let mut targets = Vec::new();
            for path in &files {
                let h = sentinel_core::hashing::hash_file(path)
                    .with_context(|| format!("cannot read {}", path.display()))?;
                if !do_scan {
                    println!(
                        "{}\n  md5     {}\n  sha1    {}\n  sha256  {}",
                        path.display(),
                        h.md5,
                        h.sha1,
                        h.sha256
                    );
                }
                targets.push(target::parse(&h.sha256)?);
            }
            if do_scan {
                return scan(targets, opts).await;
            }
            Ok(EXIT_OK)
        }
        Commands::Update { force } => update(force).await,
        Commands::Sources => {
            sources_list()?;
            Ok(EXIT_OK)
        }
        Commands::Config { action } => {
            config_cmd(action)?;
            Ok(EXIT_OK)
        }
        Commands::Cache { action } => {
            let cache = Cache::new(Some(Config::cache_dir()?), false);
            match action {
                CacheAction::Stats => {
                    let (n, bytes) = cache.stats();
                    println!(
                        "{n} cached answers, {:.1} KiB in {}",
                        bytes as f64 / 1024.0,
                        Config::cache_dir()?.display()
                    );
                }
                CacheAction::Clear => println!("removed {} cached answers", cache.clear()?),
            }
            Ok(EXIT_OK)
        }
    }
}

fn read_input(file: Option<&std::path::Path>) -> Result<String> {
    match file {
        Some(p) if p.as_os_str() != "-" => {
            std::fs::read_to_string(p).with_context(|| format!("cannot read {}", p.display()))
        }
        _ => {
            let mut s = String::new();
            io::stdin().read_to_string(&mut s)?;
            Ok(s)
        }
    }
}

/// Gather targets from arguments, files and stdin; de-duplicate in order.
fn collect_targets(args: &ScanArgs) -> Result<Vec<Target>> {
    let mut texts: Vec<String> = Vec::new();
    let mut lines: Vec<String> = Vec::new();
    for t in &args.targets {
        if t == "-" {
            texts.push(read_input(None)?);
        } else {
            lines.push(t.clone());
        }
    }
    for f in &args.files {
        texts.push(read_input(Some(f))?);
    }
    if args.targets.is_empty() && args.files.is_empty() {
        if io::stdin().is_terminal() {
            bail!("no targets given. Usage: sentinel-core scan <IP|domain|URL|hash>... (or -f FILE, or pipe input)");
        }
        texts.push(read_input(None)?);
    }
    let mut out: Vec<Target> = Vec::new();
    let mut bad = Vec::new();
    for l in &lines {
        match target::parse(l) {
            Ok(t) => out.push(t),
            Err(e) => bad.push(e.to_string()),
        }
    }
    for text in texts {
        if args.extract {
            out.extend(target::extract(&text));
            continue;
        }
        for line in text.lines() {
            let line = line.split('#').next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            match target::parse(line) {
                Ok(t) => out.push(t),
                Err(e) => bad.push(e.to_string()),
            }
        }
    }
    let mut seen = std::collections::HashSet::new();
    out.retain(|t| seen.insert(t.clone()));
    if !bad.is_empty() {
        for b in &bad {
            eprintln!("{} {b}", "skipped:".yellow());
        }
        if out.is_empty() {
            bail!("no valid indicators");
        }
    }
    if out.is_empty() {
        bail!("no indicators found in the input");
    }
    Ok(out)
}

fn build_ctx(config: Config, opts: &ScanOpts) -> Result<Ctx> {
    let rates: HashMap<String, u32> = config
        .rate_limits
        .iter()
        .map(|(k, v)| (k.clone(), *v))
        .collect();
    let http = Http::new(
        Duration::from_secs(config.settings.timeout_secs),
        config.settings.max_retries,
        rates,
    )?;
    let cache = if opts.no_cache || !config.settings.cache {
        Cache::disabled()
    } else {
        Cache::new(Some(Config::cache_dir()?), opts.refresh)
    };
    let endpoints = match std::env::var("SENTINEL_CORE_ENDPOINT_BASE") {
        Ok(base) if !base.is_empty() => Endpoints::all_at(&base),
        _ => Endpoints::default(),
    };
    let feeds = FeedSet::load(&Config::feeds_dir()?).map(Arc::new);
    Ok(Ctx {
        http,
        cache,
        config,
        endpoints,
        feeds,
    })
}

async fn scan(targets: Vec<Target>, opts: ScanOpts) -> Result<u8> {
    let config = Config::load()?;
    let ids: Vec<&str> = registry()
        .iter()
        .map(|s| s.id)
        .chain(std::iter::once(feeds::ID))
        .collect();
    for s in opts.sources.iter().chain(&opts.skip) {
        if !ids.contains(&s.as_str()) {
            bail!("unknown source '{s}'. Sources: {}", ids.join(", "));
        }
    }
    let concurrency = opts
        .concurrency
        .unwrap_or(config.settings.concurrency)
        .clamp(1, 64);
    let ctx = build_ctx(config, &opts)?;
    let sel = Selection {
        only: opts.sources.clone(),
        skip: opts.skip.clone(),
        offline: opts.offline,
    };
    let format = if opts.json { Format::Json } else { opts.format };
    let multi = targets.len() > 1;
    let total = targets.len();
    if format == Format::Table && multi && io::stderr().is_terminal() {
        eprintln!("{} scanning {total} indicators ...", ">>>".cyan().bold());
    }
    if format == Format::Csv {
        println!("{}", output::CSV_HEADER);
    }

    let mut reports: Vec<Report> = Vec::new();
    let mut stream = Box::pin(scanner::scan_many(
        &ctx,
        targets,
        &sel,
        opts.explain,
        concurrency,
    ));
    let mut out = io::stdout().lock();
    while let Some(mut r) = stream.next().await {
        if opts.defang {
            r.defang();
        }
        match format {
            Format::Table => output::table(&r, &mut out)?,
            Format::Ndjson => output::json_line(&r, opts.raw, &mut out)?,
            Format::Csv => output::csv_row(&r, &mut out)?,
            Format::Json | Format::Md => {}
        }
        out.flush()?;
        reports.push(r);
    }
    match format {
        Format::Json => output::json_pretty(&reports, opts.raw, &mut out)?,
        Format::Md => output::markdown(&reports, &mut out)?,
        Format::Table if multi => output::summary_table(&reports, &mut out)?,
        _ => {}
    }

    let worst = reports
        .iter()
        .map(|r| r.verdict)
        .max()
        .unwrap_or(Verdict::Unknown);
    Ok(match (opts.fail_on, worst) {
        (FailOn::Never, _) => EXIT_OK,
        (_, Verdict::Malicious) => EXIT_MALICIOUS,
        (FailOn::Suspicious, Verdict::Suspicious) => EXIT_SUSPICIOUS,
        _ => EXIT_OK,
    })
}

async fn update(force: bool) -> Result<u8> {
    let dir = Config::feeds_dir()?;
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(60))
        .user_agent(concat!("sentinel-core/", env!("CARGO_PKG_VERSION")))
        .build()?;
    let base = std::env::var("SENTINEL_CORE_FEEDS_BASE")
        .ok()
        .filter(|s| !s.is_empty());
    let results = feeds::update(
        &client,
        &dir,
        base.as_deref(),
        force,
        Duration::from_secs(3600),
    )
    .await?;
    let mut failed = 0;
    for r in &results {
        let name = FEEDS
            .iter()
            .find(|f| f.id == r.id)
            .map(|f| f.name)
            .unwrap_or(r.id);
        match &r.outcome {
            Ok(n) if r.skipped_fresh => {
                println!("  {} {name}: {n} entries (fresh, skipped)", "=".dimmed())
            }
            Ok(n) => println!("  {} {name}: {n} entries", "✓".green()),
            Err(e) => {
                failed += 1;
                println!("  {} {name}: {e} (previous copy kept)", "✗".red());
            }
        }
    }
    println!("blocklists in {}", dir.display());
    Ok(if failed == results.len() {
        EXIT_ERROR
    } else {
        EXIT_OK
    })
}

fn sources_list() -> Result<()> {
    let config = Config::load()?;
    println!(
        "{:<14} {:<36} {:<22} {:<10} TERMS",
        "ID", "SOURCE", "COVERS", "KEY"
    );
    for s in registry() {
        let covers: Vec<String> = s
            .kinds
            .iter()
            .map(|k| format!("{k:?}").to_lowercase())
            .collect();
        let covers = if s.via_resolved_ip {
            format!("{} (+resolved)", covers.join(","))
        } else {
            covers.join(",")
        };
        let key = match (s.key, s.key_required) {
            (Some(k), true) => {
                if config.get_key(k).is_some() {
                    "set".green().to_string()
                } else {
                    "required".red().to_string()
                }
            }
            (Some(k), false) => {
                if config.get_key(k).is_some() {
                    "set".green().to_string()
                } else {
                    "optional".dimmed().to_string()
                }
            }
            (None, _) => "none".dimmed().to_string(),
        };
        println!(
            "{:<14} {:<36} {:<22} {:<19} {}",
            s.id,
            s.name,
            covers,
            key,
            s.terms.dimmed()
        );
    }
    let feeds = FeedSet::load(&Config::feeds_dir()?);
    let status = match &feeds {
        Some(f) => format!(
            "downloaded{}",
            f.oldest()
                .map(|t| format!(", oldest {}", t.strftime("%Y-%m-%d %H:%M UTC")))
                .unwrap_or_default()
        )
        .green()
        .to_string(),
        None => "not downloaded (run `sentinel-core update`)"
            .yellow()
            .to_string(),
    };
    println!(
        "{:<14} {:<36} {:<22} {:<10} {}",
        feeds::ID,
        "Offline blocklists",
        "ip,domain,url",
        "none",
        status
    );
    Ok(())
}

fn config_cmd(action: ConfigAction) -> Result<()> {
    match action {
        ConfigAction::Set { key, value } => {
            let mut config = Config::load()?;
            let name = Config::key_name(&key)?;
            let value = match value {
                Some(v) => v,
                None => {
                    if io::stdin().is_terminal() {
                        eprint!("{name} key (input is read from stdin): ");
                        io::stderr().flush()?;
                    }
                    let mut s = String::new();
                    io::stdin().read_line(&mut s)?;
                    s
                }
            };
            config.set_key(name, &value)?;
            let path = config.save()?;
            println!(
                "{} {name} key saved to {} (mode 0600)",
                "OK".green().bold(),
                path.display()
            );
        }
        ConfigAction::Unset { key } => {
            let mut config = Config::load()?;
            if config.unset_key(&key)? {
                config.save()?;
                println!("removed {key}");
            } else {
                println!("{key} was not set in the config file");
            }
        }
        ConfigAction::Show => {
            let config = Config::load()?;
            println!("config file  {}", Config::config_path()?.display());
            println!(
                "cache        {}",
                if config.settings.cache {
                    Config::cache_dir()?.display().to_string()
                } else {
                    "disabled".into()
                }
            );
            println!("blocklists   {}\n", Config::feeds_dir()?.display());
            for (name, src, help) in config.key_status() {
                let status = match src {
                    "env" => "set (environment)".green().to_string(),
                    "file" => "set (config file)".green().to_string(),
                    _ => "not set".dimmed().to_string(),
                };
                let env = KEYS.iter().find(|k| k.0 == name).map(|k| k.1).unwrap_or("");
                println!(
                    "  {name:<13} {status:<28} {}",
                    format!("{env} · {help}").dimmed()
                );
            }
            let s = &config.settings;
            println!(
                "\n  timeout {}s · retries {} · AbuseIPDB window {} days · concurrency {} · scoring: malicious ≥{}, suspicious ≥{}",
                s.timeout_secs, s.max_retries, s.abuseipdb_max_age_days, s.concurrency, config.scoring.malicious, config.scoring.suspicious
            );
        }
        ConfigAction::Path => println!("{}", Config::config_path()?.display()),
    }
    Ok(())
}
