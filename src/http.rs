//! HTTP client with timeouts, optional offline fixtures and honest error text.

use serde_json::Value;
use std::path::PathBuf;
use std::time::Duration;

/// User agent sent on every request.
pub const USER_AGENT: &str =
    "research-worker/0.1 (free research loop; +https://github.com/hunterlaidlawwork/researcher-loop-rs)";

/// HTTP response with status, body and the headers the adapters care about.
#[derive(Debug, Clone)]
pub struct HttpResponse {
    pub status: u16,
    pub body: String,
    pub payment_required: Option<String>,
}

/// Client wrapper around ureq.
pub struct Client {
    agent: ureq::Agent,
    offline: Option<PathBuf>,
    timeout_secs: u64,
}

impl Client {
    pub fn new(timeout_secs: u64, offline: Option<PathBuf>) -> Self {
        let agent =
            ureq::AgentBuilder::new().timeout(Duration::from_secs(timeout_secs.max(1))).user_agent(USER_AGENT).build();
        Self { agent, offline, timeout_secs }
    }

    pub fn timeout_secs(&self) -> u64 {
        self.timeout_secs
    }

    /// Read a fixture file by name when offline mode is enabled.
    pub fn fixture(&self, name: &str) -> Option<String> {
        let dir = self.offline.as_ref()?;
        let path = dir.join(name);
        std::fs::read_to_string(&path).ok()
    }

    pub fn is_offline(&self) -> bool {
        self.offline.is_some()
    }

    fn offline_err(&self, what: &str) -> Option<String> {
        self.offline
            .as_ref()
            .map(|d| format!("offline mode: network disabled; missing fixture for {what} in {}", d.display()))
    }

    /// GET a URL; returns the body or a readable error with the HTTP status.
    pub fn get_text(&self, url: &str) -> Result<String, String> {
        if let Some(e) = self.offline_err(url) {
            return Err(e);
        }
        let resp = self.agent.get(url).call();
        Self::read(resp, url)
    }

    /// GET a URL with extra headers (e.g. GitHub's Accept header).
    pub fn get_json_with_headers(&self, url: &str, headers: &[(&str, &str)]) -> Result<String, String> {
        if let Some(e) = self.offline_err(url) {
            return Err(e);
        }
        let mut req = self.agent.get(url);
        for (k, v) in headers {
            req = req.set(k, v);
        }
        Self::read(req.call(), url)
    }

    /// POST a JSON body; returns status, body and the x402 challenge header when present.
    pub fn post_json(&self, url: &str, body: &Value, headers: &[(&str, &str)]) -> Result<HttpResponse, String> {
        if let Some(e) = self.offline_err(url) {
            return Err(e);
        }
        let mut req = self.agent.post(url).set("Content-Type", "application/json");
        for (k, v) in headers {
            req = req.set(k, v);
        }
        let resp = req.send_json(body.clone());
        match resp {
            Ok(r) => {
                let status = r.status();
                let payment_required = r.header("PAYMENT-REQUIRED").map(str::to_string);
                match r.into_string() {
                    Ok(body) => Ok(HttpResponse { status, body, payment_required }),
                    Err(e) => Err(format!("reading response from {url}: {e}")),
                }
            }
            Err(ureq::Error::Status(code, r)) => {
                let payment_required = r.header("PAYMENT-REQUIRED").map(str::to_string);
                let body = r.into_string().unwrap_or_default();
                Ok(HttpResponse { status: code, body, payment_required })
            }
            Err(e) => Err(format!("request to {url} failed: {e}")),
        }
    }

    fn read(resp: Result<ureq::Response, ureq::Error>, what: &str) -> Result<String, String> {
        match resp {
            Ok(r) => r.into_string().map_err(|e| format!("reading response from {what}: {e}")),
            Err(ureq::Error::Status(code, r)) => {
                let body = r.into_string().unwrap_or_default();
                Err(format!("HTTP {code} from {what}: {}", snippet(&body, 180)))
            }
            Err(e) => Err(format!("request to {what} failed: {e}")),
        }
    }
}

/// Short one-line snippet of text, bounded by characters.
pub fn snippet(s: &str, max: usize) -> String {
    let flat: String = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= max {
        flat
    } else {
        let cut: String = flat.chars().take(max).collect();
        format!("{cut}…")
    }
}
