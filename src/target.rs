//! Indicator parsing: IP addresses, domains, URLs and file hashes.
//!
//! Input is refanged first (`hxxp://evil[.]com` → `http://evil.com`), so
//! indicators pasted from reports and tickets work as-is.

use std::fmt;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::OnceLock;

use ipnet::IpNet;
use regex::Regex;
use serde::{Deserialize, Serialize};

/// Kind of a file hash, by length.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HashKind {
    Md5,
    Sha1,
    Sha256,
}

impl HashKind {
    pub fn name(self) -> &'static str {
        match self {
            HashKind::Md5 => "md5",
            HashKind::Sha1 => "sha1",
            HashKind::Sha256 => "sha256",
        }
    }
}

/// A parsed indicator.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Target {
    Ip(IpAddr),
    /// Lower-case domain without a trailing dot.
    Domain(String),
    /// Normalised URL with a host.
    Url(url::Url),
    /// Lower-case hex digest.
    Hash {
        kind: HashKind,
        value: String,
    },
}

/// The kind of a target, as written in reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum TargetKind {
    Ip,
    Domain,
    Url,
    Hash,
}

impl fmt::Display for TargetKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            TargetKind::Ip => "IP address",
            TargetKind::Domain => "Domain",
            TargetKind::Url => "URL",
            TargetKind::Hash => "File hash",
        })
    }
}

impl Target {
    pub fn kind(&self) -> TargetKind {
        match self {
            Target::Ip(_) => TargetKind::Ip,
            Target::Domain(_) => TargetKind::Domain,
            Target::Url(_) => TargetKind::Url,
            Target::Hash { .. } => TargetKind::Hash,
        }
    }

    /// The host of a URL or the domain itself.
    pub fn host(&self) -> Option<String> {
        match self {
            Target::Domain(d) => Some(d.clone()),
            Target::Url(u) => u
                .host_str()
                .map(|h| h.trim_matches(['[', ']']).to_ascii_lowercase()),
            _ => None,
        }
    }

    /// The IP address of an IP target, or of a URL whose host is an IP literal.
    pub fn ip(&self) -> Option<IpAddr> {
        match self {
            Target::Ip(ip) => Some(*ip),
            Target::Url(u) => match u.host() {
                Some(url::Host::Ipv4(v4)) => Some(IpAddr::V4(v4)),
                Some(url::Host::Ipv6(v6)) => Some(IpAddr::V6(v6)),
                _ => None,
            },
            _ => None,
        }
    }

    /// The domain of a domain target or URL with a DNS host.
    pub fn domain(&self) -> Option<String> {
        match self {
            Target::Domain(d) => Some(d.clone()),
            Target::Url(u) => match u.host() {
                Some(url::Host::Domain(d)) => Some(d.to_ascii_lowercase()),
                _ => None,
            },
            _ => None,
        }
    }

    /// Text safe to paste into tickets and chat (`hxxp`, `[.]`).
    pub fn defanged(&self) -> String {
        defang(&self.to_string())
    }
}

impl fmt::Display for Target {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Target::Ip(ip) => write!(f, "{ip}"),
            Target::Domain(d) => f.write_str(d),
            Target::Url(u) => f.write_str(u.as_str()),
            Target::Hash { value, .. } => f.write_str(value),
        }
    }
}

/// Why an input could not be parsed.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ParseError {
    #[error("empty input")]
    Empty,
    #[error("'{0}' is not an IP address, domain, URL or MD5/SHA1/SHA256 hash")]
    Unrecognised(String),
    #[error("URL '{0}' has no host")]
    NoHost(String),
}

/// Parse one indicator (refanging it first).
pub fn parse(input: &str) -> Result<Target, ParseError> {
    let refanged = refang(input.trim());
    // Bracketed IPv6 without a scheme: [2001:db8::1]
    if let Some(inner) = refanged
        .trim()
        .strip_prefix('[')
        .and_then(|r| r.strip_suffix(']'))
    {
        if let Ok(ip) = inner.parse::<IpAddr>() {
            return Ok(Target::Ip(canonical_ip(ip)));
        }
    }
    let s = refanged
        .trim()
        .trim_end_matches(['.', ',', ';', ')', ']', '>', '"', '\'']);
    let s = s.trim_start_matches(['(', '<', '"', '\'']);
    if s.is_empty() {
        return Err(ParseError::Empty);
    }
    if let Some(kind) = hash_kind(s) {
        return Ok(Target::Hash {
            kind,
            value: s.to_ascii_lowercase(),
        });
    }
    if let Ok(ip) = s.parse::<IpAddr>() {
        return Ok(Target::Ip(canonical_ip(ip)));
    }
    if has_scheme(s) {
        let u =
            url::Url::parse(s).map_err(|_| ParseError::Unrecognised(input.trim().to_string()))?;
        if u.host_str().map(str::is_empty).unwrap_or(true) {
            return Err(ParseError::NoHost(input.trim().to_string()));
        }
        return Ok(Target::Url(u));
    }
    // host/path without a scheme is a URL.
    if let Some((host, _)) = s.split_once('/') {
        if is_domain(host) || host.parse::<IpAddr>().is_ok() || host.contains(':') {
            if let Ok(u) = url::Url::parse(&format!("http://{s}")) {
                return Ok(Target::Url(u));
            }
        }
    }
    let lower = s.to_ascii_lowercase();
    let lower = lower.trim_end_matches('.');
    if is_domain(lower) {
        return Ok(Target::Domain(lower.to_string()));
    }
    Err(ParseError::Unrecognised(input.trim().to_string()))
}

fn has_scheme(s: &str) -> bool {
    let lower = s.to_ascii_lowercase();
    [
        "http://", "https://", "ftp://", "ftps://", "ws://", "wss://",
    ]
    .iter()
    .any(|p| lower.starts_with(p))
}

fn canonical_ip(ip: IpAddr) -> IpAddr {
    match ip {
        IpAddr::V6(v6) => v6
            .to_ipv4_mapped()
            .map(IpAddr::V4)
            .unwrap_or(IpAddr::V6(v6)),
        v4 => v4,
    }
}

fn hash_kind(s: &str) -> Option<HashKind> {
    if !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    match s.len() {
        32 => Some(HashKind::Md5),
        40 => Some(HashKind::Sha1),
        64 => Some(HashKind::Sha256),
        _ => None,
    }
}

/// A syntactically valid DNS name with an alphabetic TLD (or IDN `xn--` TLD).
pub fn is_domain(s: &str) -> bool {
    if s.len() > 253 || s.is_empty() {
        return false;
    }
    let labels: Vec<&str> = s.split('.').collect();
    if labels.len() < 2 {
        return false;
    }
    let tld = labels[labels.len() - 1];
    let tld_ok = (tld.len() >= 2 && tld.chars().all(|c| c.is_ascii_alphabetic()))
        || (tld.starts_with("xn--") && tld.len() > 4);
    tld_ok
        && labels.iter().all(|l| {
            !l.is_empty()
                && l.len() <= 63
                && !l.starts_with('-')
                && !l.ends_with('-')
                && l.chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        })
}

/// Undo common defanging: `hxxp`, `[.]`, `(dot)`, `[:]`, `[@]` and friends.
pub fn refang(s: &str) -> String {
    static RULES: OnceLock<Vec<(Regex, &'static str)>> = OnceLock::new();
    let rules = RULES.get_or_init(|| {
        [
            (r"(?i)\bh(xx|\*\*|XX|tt|Xx|xX)p(s?)\b", "http$2"),
            (r"(?i)\bmeow(s?)://", "http$1://"),
            (r"(?i)\bfxp(s?)://", "ftp$1://"),
            (r"\[\s*://\s*\]", "://"),
            (r"\[\s*:\s*\]", ":"),
            (
                r"(?i)\[\s*(\.|dot)\s*\]|\(\s*(\.|dot)\s*\)|\{\s*(\.|dot)\s*\}",
                ".",
            ),
            (r"(?i)\s+\[?dot\]?\s+", "."),
            (r"\\\.", "."),
            (r"(?i)\[\s*(@|at)\s*\]|\(\s*(@|at)\s*\)", "@"),
            (r"(?i)\[\s*/\s*\]", "/"),
        ]
        .into_iter()
        .map(|(p, r)| (Regex::new(p).expect("refang regex"), r))
        .collect()
    });
    let mut out = s.to_string();
    for (re, rep) in rules {
        out = re.replace_all(&out, *rep).into_owned();
    }
    out
}

/// Defang for safe sharing: scheme `hxxp`, dots in the host as `[.]`.
pub fn defang(s: &str) -> String {
    let (scheme, rest) = match s.split_once("://") {
        Some((sc, r)) => (Some(sc), r),
        None => (None, s),
    };
    let (host, tail) = match rest.find(['/', '?', '#']) {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, ""),
    };
    let host = host.replace('.', "[.]");
    match scheme {
        Some(sc) => format!(
            "{}://{host}{tail}",
            sc.replace("http", "hxxp").replace("ftp", "fxp")
        ),
        None => format!("{host}{tail}"),
    }
}

/// Why an address is not looked up in public intelligence sources.
pub fn non_routable_reason(ip: &IpAddr) -> Option<&'static str> {
    static RANGES: OnceLock<Vec<(IpNet, &'static str)>> = OnceLock::new();
    let ranges = RANGES.get_or_init(|| {
        [
            ("0.0.0.0/8", "\"this network\" (RFC 1122)"),
            ("10.0.0.0/8", "private (RFC 1918)"),
            ("100.64.0.0/10", "carrier-grade NAT (RFC 6598)"),
            ("127.0.0.0/8", "loopback"),
            ("169.254.0.0/16", "link-local"),
            ("172.16.0.0/12", "private (RFC 1918)"),
            ("192.0.0.0/24", "IETF protocol assignments"),
            ("192.0.2.0/24", "documentation (TEST-NET-1)"),
            ("192.168.0.0/16", "private (RFC 1918)"),
            ("198.18.0.0/15", "benchmarking (RFC 2544)"),
            ("198.51.100.0/24", "documentation (TEST-NET-2)"),
            ("203.0.113.0/24", "documentation (TEST-NET-3)"),
            ("224.0.0.0/4", "multicast"),
            ("240.0.0.0/4", "reserved"),
            ("::/128", "unspecified"),
            ("::1/128", "loopback"),
            ("64:ff9b:1::/48", "local-use NAT64"),
            ("100::/64", "discard-only"),
            ("2001:db8::/32", "documentation"),
            ("fc00::/7", "unique local (private)"),
            ("fe80::/10", "link-local"),
            ("ff00::/8", "multicast"),
        ]
        .into_iter()
        .map(|(n, r)| (n.parse().expect("range"), r))
        .collect()
    });
    if *ip == IpAddr::V4(Ipv4Addr::BROADCAST) {
        return Some("broadcast");
    }
    if let IpAddr::V6(v6) = ip {
        if *v6 == Ipv6Addr::UNSPECIFIED {
            return Some("unspecified");
        }
    }
    ranges
        .iter()
        .find(|(net, _)| net.contains(ip))
        .map(|(_, r)| *r)
}

/// File extensions that look like TLDs but are almost always file names in
/// prose (`setup.zip`, `main.rs`). Extracted only when the token was defanged.
const FILENAME_TLDS: &[&str] = &[
    "zip", "mov", "py", "sh", "rs", "md", "go", "js", "ts", "exe", "dll", "bin", "txt", "log",
    "json", "yaml", "yml", "toml", "cfg", "ini", "conf", "pdf", "doc", "docx", "xls", "xlsx",
    "png", "jpg", "jpeg", "gif", "svg", "csv", "html", "htm", "php", "rb", "pl", "java", "class",
    "jar", "tar", "gz", "tgz", "bz2", "xz", "7z", "rar", "iso", "img", "dmg", "pkg", "deb", "rpm",
    "msi", "ps1", "bat", "vbs", "lnk", "tmp", "bak", "old", "sys", "so", "dylib", "c", "h", "cpp",
    "hpp", "cs", "swift", "kt", "lua", "sql", "db", "xml", "css", "scss", "map", "lock", "env",
    "pem", "crt", "key", "cer",
];

/// Extract every indicator from free text: refanged, de-duplicated, in order of
/// first appearance.
pub fn extract(text: &str) -> Vec<Target> {
    static TOKEN: OnceLock<Regex> = OnceLock::new();
    let token = TOKEN.get_or_init(|| {
        Regex::new(
            r#"(?ix)
            (?:h(?:xx|tt|\*\*)ps?|meows?|fxps?|ftps?|wss?)(?:\[?://\]?|\[:\]//)[^\s<>"'`|]+  # URLs
            | \[?[0-9a-f:]*:[0-9a-f:]+\]?                                       # IPv6
            | \b[0-9a-f]{64}\b | \b[0-9a-f]{40}\b | \b[0-9a-f]{32}\b             # hashes
            | (?:[a-z0-9_-]+(?:\[\.\]|\(\.\)|\{\.\}|\[dot\]|\(dot\)|\.))+[a-z0-9-]{2,63}(?:/[^\s<>"'`|]*)?  # hosts
            "#,
        )
        .expect("extract regex")
    });
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for m in token.find_iter(text) {
        let raw = m.as_str();
        let was_defanged = refang(raw) != raw;
        let Ok(t) = parse(raw) else { continue };
        // IPv4 is handled by the boundary-checked pass below.
        if let Target::Ip(IpAddr::V4(_)) = t {
            continue;
        }
        // Skip file-name lookalikes unless the author defanged them or wrote a scheme.
        if let Some(host) = t.host() {
            let tld = host.rsplit('.').next().unwrap_or("");
            if !was_defanged && !raw.contains("://") && FILENAME_TLDS.contains(&tld) {
                continue;
            }
        }
        // IPv6 regex is greedy over things like "12:30"; require a parse to IPv6.
        if let Target::Ip(IpAddr::V6(_)) = t {
            if !raw.contains("::") && raw.matches(':').count() < 3 {
                continue;
            }
        }
        if seen.insert(t.clone()) {
            out.push(t);
        }
    }
    // IPv4 addresses: a separate pass with manual boundary checks, so version
    // strings (1.2.3.4-beta, v1.2.3.4) are skipped and adjacent IPs both match.
    static V4: OnceLock<Regex> = OnceLock::new();
    let v4 = V4.get_or_init(|| {
        Regex::new(r"(?:\d{1,3}(?:\[\.\]|\(\.\)|\{\.\}|\.)){3}\d{1,3}").expect("v4 regex")
    });
    for m in v4.find_iter(text) {
        let before = text[..m.start()].chars().next_back();
        let after = text[m.end()..].chars().next();
        let bad_before = before.is_some_and(|c| c.is_alphanumeric() || c == '.' || c == '_');
        let bad_after = after.is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '-')
            || (after == Some('.')
                && text[m.end() + 1..]
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_ascii_digit()));
        if bad_before || bad_after {
            continue;
        }
        if let Ok(t @ Target::Ip(_)) = parse(m.as_str()) {
            if seen.insert(t.clone()) {
                out.push(t);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_each_kind() {
        assert_eq!(
            parse("8.8.8.8").unwrap(),
            Target::Ip("8.8.8.8".parse().unwrap())
        );
        assert_eq!(
            parse("2001:4860:4860::8888").unwrap().kind(),
            TargetKind::Ip
        );
        assert_eq!(parse("[2001:db8::1]").unwrap().kind(), TargetKind::Ip);
        assert_eq!(
            parse("::ffff:1.2.3.4").unwrap(),
            Target::Ip("1.2.3.4".parse().unwrap())
        );
        assert_eq!(
            parse("Example.COM.").unwrap(),
            Target::Domain("example.com".into())
        );
        assert_eq!(
            parse("https://evil.example/a?b=1").unwrap().kind(),
            TargetKind::Url
        );
        assert_eq!(
            parse("evil.example/login.php").unwrap().kind(),
            TargetKind::Url
        );
        let h = parse("44D88612FEA8A8F36DE82E1278ABB02F").unwrap();
        assert_eq!(
            h,
            Target::Hash {
                kind: HashKind::Md5,
                value: "44d88612fea8a8f36de82e1278abb02f".into()
            }
        );
        assert!(matches!(
            parse(&"a".repeat(40)).unwrap(),
            Target::Hash {
                kind: HashKind::Sha1,
                ..
            }
        ));
        assert!(matches!(
            parse(&"0".repeat(64)).unwrap(),
            Target::Hash {
                kind: HashKind::Sha256,
                ..
            }
        ));
    }

    #[test]
    fn refangs_input() {
        assert_eq!(
            parse("hxxps://evil[.]example[.]com/x").unwrap().to_string(),
            "https://evil.example.com/x"
        );
        assert_eq!(
            parse("evil(dot)example(.)org").unwrap(),
            Target::Domain("evil.example.org".into())
        );
        assert_eq!(
            parse("1[.]2[.]3[.]4").unwrap(),
            Target::Ip("1.2.3.4".parse().unwrap())
        );
        assert_eq!(
            parse("hXXp[://]bad{.}site/p").unwrap().to_string(),
            "http://bad.site/p"
        );
        assert_eq!(refang("user[at]mail[.]com"), "user@mail.com");
    }

    #[test]
    fn rejects_garbage() {
        for bad in [
            "",
            "   ",
            "localhost",
            "not a domain",
            "1.2.3",
            "999.1.1.1x",
            "abc",
            "-bad-.com",
            "http://",
        ] {
            assert!(parse(bad).is_err(), "{bad:?} should not parse");
        }
    }

    #[test]
    fn defangs_host_only() {
        assert_eq!(
            defang("https://evil.example.com/a.b"),
            "hxxps://evil[.]example[.]com/a.b"
        );
        assert_eq!(defang("1.2.3.4"), "1[.]2[.]3[.]4");
        assert_eq!(parse("evil.example").unwrap().defanged(), "evil[.]example");
    }

    #[test]
    fn flags_non_routable() {
        for ip in [
            "10.1.2.3",
            "192.168.0.1",
            "127.0.0.1",
            "100.64.1.1",
            "169.254.1.1",
            "::1",
            "fd00::1",
            "fe80::1",
            "2001:db8::5",
            "255.255.255.255",
            "224.0.0.251",
        ] {
            assert!(non_routable_reason(&ip.parse().unwrap()).is_some(), "{ip}");
        }
        for ip in ["8.8.8.8", "1.1.1.1", "2606:4700:4700::1111"] {
            assert!(non_routable_reason(&ip.parse().unwrap()).is_none(), "{ip}");
        }
    }

    #[test]
    fn extracts_from_report_text() {
        let text = "Beacon to hxxp://c2[.]bad-actor[.]net/gate.php from 10.0.0.5 and 45[.]33[.]32[.]156. \
                    Dropper 44d88612fea8a8f36de82e1278abb02f (see setup.zip, main.rs). \
                    Also evil.example.org and 2001:db8:85a3::8a2e:370:7334, version 1.2.3.4-beta, at 12:30.";
        let got: Vec<String> = extract(text).iter().map(|t| t.to_string()).collect();
        assert!(
            got.contains(&"http://c2.bad-actor.net/gate.php".to_string()),
            "{got:?}"
        );
        assert!(got.contains(&"45.33.32.156".to_string()), "{got:?}");
        assert!(got.contains(&"10.0.0.5".to_string()), "{got:?}");
        assert!(
            got.contains(&"44d88612fea8a8f36de82e1278abb02f".to_string()),
            "{got:?}"
        );
        assert!(got.contains(&"evil.example.org".to_string()), "{got:?}");
        assert!(
            got.contains(&"2001:db8:85a3::8a2e:370:7334".to_string()),
            "{got:?}"
        );
        assert!(
            !got.iter().any(|g| g == "setup.zip" || g == "main.rs"),
            "{got:?}"
        );
        assert!(!got.iter().any(|g| g.starts_with("12:30")), "{got:?}");
        assert!(
            !got.contains(&"1.2.3.4".to_string()),
            "version string extracted: {got:?}"
        );
        // de-duplicated
        assert_eq!(
            extract("a.example.com a.example.com A.EXAMPLE.COM").len(),
            1
        );
        let ips: Vec<String> = extract("1.1.1.1 2.2.2.2,3.3.3.3")
            .iter()
            .map(|t| t.to_string())
            .collect();
        assert_eq!(ips, vec!["1.1.1.1", "2.2.2.2", "3.3.3.3"]);
    }
}
