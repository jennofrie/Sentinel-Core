//! Shared HTTP plumbing: one client, per-source rate limits, retries that only
//! repeat transient failures, and errors that never echo API keys.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use reqwest::{RequestBuilder, Response, StatusCode};
use tokio::sync::Mutex;

/// Why a source could not answer.
#[derive(Debug, Clone, thiserror::Error, PartialEq, Eq)]
pub enum SourceError {
    #[error("API key not configured")]
    NoKey,
    #[error("authentication failed (HTTP {0}): check the API key")]
    Auth(u16),
    #[error("rate limit or quota exceeded")]
    RateLimited,
    #[error("HTTP {0}")]
    Http(u16),
    #[error("network error: {0}")]
    Network(String),
    #[error("unexpected response: {0}")]
    Parse(String),
}

impl SourceError {
    /// Missing configuration rather than a failure.
    pub fn is_not_configured(&self) -> bool {
        matches!(self, SourceError::NoKey)
    }
}

/// Minimum spacing between requests to one source.
#[derive(Clone, Default)]
pub struct Limiter {
    next: Arc<Mutex<HashMap<String, Instant>>>,
}

impl Limiter {
    /// Wait until `source` may send another request, given `per_minute`.
    pub async fn acquire(&self, source: &str, per_minute: u32) {
        if per_minute == 0 {
            return;
        }
        let spacing = Duration::from_secs_f64(60.0 / per_minute as f64);
        let wait = {
            let mut map = self.next.lock().await;
            let now = Instant::now();
            let slot = map.get(source).copied().unwrap_or(now).max(now);
            map.insert(source.to_string(), slot + spacing);
            slot.saturating_duration_since(now)
        };
        if !wait.is_zero() {
            tokio::time::sleep(wait).await;
        }
    }
}

/// Built-in request rates (per minute) matching each service's free tier.
pub fn default_rate(source: &str) -> u32 {
    match source {
        "virustotal" => 4, // public API: 4/min, 500/day
        "greynoise" => 6,  // community: tiny quota, keep it gentle
        "abuseipdb" => 30, // 1,000 checks/day on the free plan
        "otx" => 60,
        "urlhaus" | "threatfox" | "malwarebazaar" => 30,
        "rdap" => 30,
        "hashlookup" => 60,
        "shodan" => 60,
        "safebrowsing" => 60,
        _ => 60,
    }
}

/// Retry policy and the transport.
#[derive(Clone)]
pub struct Http {
    pub client: reqwest::Client,
    pub limiter: Limiter,
    pub max_retries: u32,
    pub rates: HashMap<String, u32>,
    /// Base delay for backoff; tests shorten it.
    pub backoff: Duration,
}

impl Http {
    pub fn new(
        timeout: Duration,
        max_retries: u32,
        rates: HashMap<String, u32>,
    ) -> anyhow::Result<Self> {
        let client = reqwest::Client::builder()
            .timeout(timeout)
            .connect_timeout(Duration::from_secs(10))
            .user_agent(concat!("sentinel-core/", env!("CARGO_PKG_VERSION")))
            .build()?;
        Ok(Self {
            client,
            limiter: Limiter::default(),
            max_retries,
            rates,
            backoff: Duration::from_millis(800),
        })
    }

    fn rate(&self, source: &str) -> u32 {
        self.rates
            .get(source)
            .copied()
            .unwrap_or_else(|| default_rate(source))
    }

    /// Send a request built by `build`, retrying network errors, 429 and 5xx
    /// with exponential backoff (honouring Retry-After up to 60 s). Returns
    /// the response for any status the caller should interpret (2xx and 404).
    pub async fn send(
        &self,
        source: &str,
        build: impl Fn(&reqwest::Client) -> RequestBuilder,
    ) -> Result<Response, SourceError> {
        let mut attempt = 0;
        loop {
            self.limiter.acquire(source, self.rate(source)).await;
            let result = build(&self.client).send().await;
            let retry_after = match result {
                Ok(resp) => {
                    let status = resp.status();
                    if status.is_success() || status == StatusCode::NOT_FOUND {
                        return Ok(resp);
                    }
                    match status.as_u16() {
                        401 | 403 => return Err(SourceError::Auth(status.as_u16())),
                        429 | 500 | 502 | 503 | 504 => {
                            if attempt >= self.max_retries {
                                return Err(if status == StatusCode::TOO_MANY_REQUESTS {
                                    SourceError::RateLimited
                                } else {
                                    SourceError::Http(status.as_u16())
                                });
                            }
                            retry_after(&resp)
                        }
                        code => return Err(SourceError::Http(code)),
                    }
                }
                Err(e) => {
                    if attempt >= self.max_retries {
                        return Err(SourceError::Network(describe(&e)));
                    }
                    None
                }
            };
            let backoff = self.backoff * 2u32.pow(attempt);
            let delay = retry_after.unwrap_or(backoff).min(Duration::from_secs(60));
            tokio::time::sleep(delay).await;
            attempt += 1;
        }
    }

    /// `send` + JSON decode. 404 yields Ok(None).
    pub async fn json(
        &self,
        source: &str,
        build: impl Fn(&reqwest::Client) -> RequestBuilder,
    ) -> Result<Option<serde_json::Value>, SourceError> {
        let resp = self.send(source, build).await?;
        if resp.status() == StatusCode::NOT_FOUND {
            return Ok(None);
        }
        resp.json::<serde_json::Value>()
            .await
            .map(Some)
            .map_err(|e| SourceError::Parse(describe(&e)))
    }

    /// Like `json`, but returns the body of a 404 too (some APIs answer
    /// "not found" with a JSON document).
    pub async fn json_any(
        &self,
        source: &str,
        build: impl Fn(&reqwest::Client) -> RequestBuilder,
    ) -> Result<(u16, serde_json::Value), SourceError> {
        let resp = self.send(source, build).await?;
        let status = resp.status().as_u16();
        let body = resp
            .json::<serde_json::Value>()
            .await
            .unwrap_or(serde_json::Value::Null);
        Ok((status, body))
    }
}

fn retry_after(resp: &Response) -> Option<Duration> {
    let v = resp
        .headers()
        .get(reqwest::header::RETRY_AFTER)?
        .to_str()
        .ok()?;
    v.trim().parse::<u64>().ok().map(Duration::from_secs)
}

/// Describe a reqwest error without its URL (URLs can carry API keys).
fn describe(e: &reqwest::Error) -> String {
    let kind = if e.is_timeout() {
        "timed out"
    } else if e.is_connect() {
        "connection failed"
    } else if e.is_decode() {
        "invalid response body"
    } else if e.is_request() {
        "request failed"
    } else {
        "error"
    };
    let mut msg = kind.to_string();
    let mut src = std::error::Error::source(e);
    if let Some(inner) = src.take() {
        let text = redact(&inner.to_string());
        if !text.is_empty() {
            msg.push_str(": ");
            msg.push_str(&text);
        }
    }
    msg
}

/// Remove `key=...`/`token=...` query values from text.
pub fn redact(s: &str) -> String {
    let re = regex::Regex::new(r"(?i)((?:api_?key|key|token|auth[-_]?key)=)[^&\s]+")
        .expect("redact regex");
    re.replace_all(s, "${1}REDACTED").into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    fn http(retries: u32) -> Http {
        let mut h = Http::new(Duration::from_secs(5), retries, HashMap::new()).unwrap();
        h.backoff = Duration::from_millis(5);
        h.rates.insert("t".into(), 0);
        h
    }

    #[tokio::test]
    async fn retries_transient_then_succeeds() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/x"))
            .respond_with(ResponseTemplate::new(503))
            .up_to_n_times(1)
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/x"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"ok": true})))
            .mount(&server)
            .await;
        let url = format!("{}/x", server.uri());
        let v = http(2).json("t", |c| c.get(&url)).await.unwrap().unwrap();
        assert_eq!(v["ok"], true);
    }

    #[tokio::test]
    async fn never_retries_auth_or_client_errors() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/a"))
            .respond_with(ResponseTemplate::new(401))
            .expect(1)
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/b"))
            .respond_with(ResponseTemplate::new(400))
            .expect(1)
            .mount(&server)
            .await;
        let h = http(3);
        let a = format!("{}/a", server.uri());
        let b = format!("{}/b", server.uri());
        assert_eq!(
            h.json("t", |c| c.get(&a)).await.unwrap_err(),
            SourceError::Auth(401)
        );
        assert_eq!(
            h.json("t", |c| c.get(&b)).await.unwrap_err(),
            SourceError::Http(400)
        );
    }

    #[tokio::test]
    async fn rate_limit_exhaustion_and_404() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/r"))
            .respond_with(ResponseTemplate::new(429).insert_header("Retry-After", "0"))
            .expect(2)
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/n"))
            .respond_with(ResponseTemplate::new(404))
            .mount(&server)
            .await;
        let h = http(1);
        let r = format!("{}/r", server.uri());
        let n = format!("{}/n", server.uri());
        assert_eq!(
            h.json("t", |c| c.get(&r)).await.unwrap_err(),
            SourceError::RateLimited
        );
        assert_eq!(h.json("t", |c| c.get(&n)).await.unwrap(), None);
    }

    #[tokio::test]
    async fn limiter_spaces_requests() {
        let l = Limiter::default();
        let start = Instant::now();
        for _ in 0..3 {
            l.acquire("s", 600).await; // 100 ms spacing
        }
        assert!(
            start.elapsed() >= Duration::from_millis(190),
            "{:?}",
            start.elapsed()
        );
    }

    #[test]
    fn redacts_keys() {
        assert_eq!(
            redact("GET https://x/h?key=SECRET&q=1"),
            "GET https://x/h?key=REDACTED&q=1"
        );
        assert_eq!(
            redact("token=abc api_key=def"),
            "token=REDACTED api_key=REDACTED"
        );
    }
}
