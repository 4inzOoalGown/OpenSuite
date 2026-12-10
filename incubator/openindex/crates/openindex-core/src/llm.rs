use crate::{Error, Result};
use serde::Serialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::net::IpAddr;
use std::sync::Arc;
use std::time::Duration;

pub const MAX_PASSAGES: usize = 8;
pub const MAX_SEND_CHARS: usize = 8000;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Endpoint {
    pub url: String,
    pub host: String,
    pub https: bool,
    pub loopback: bool,
}

fn host_is_loopback(h: &str) -> bool {
    let h = h.trim_start_matches('[').trim_end_matches(']');
    if h.eq_ignore_ascii_case("localhost") {
        return true;
    }
    h.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

impl Endpoint {
    pub fn parse(raw: &str) -> Result<Endpoint> {
        let url = raw.trim().trim_end_matches('/').to_string();
        let bad = |m: &str| Error::new("bad_endpoint", m.to_string()).with("endpoint", url.clone());
        let (https, rest) = if let Some(r) = url.strip_prefix("https://") {
            (true, r)
        } else if let Some(r) = url.strip_prefix("http://") {
            (false, r)
        } else {
            return Err(bad("the endpoint must start with http:// or https://"));
        };
        let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
        if authority.is_empty() || authority.contains('@') {
            return Err(bad("the endpoint has no valid host"));
        }
        if url.contains(['?', '#']) || url.chars().any(|c| c.is_whitespace() || c.is_control()) {
            return Err(bad(
                "the endpoint must not contain a query, fragment or spaces",
            ));
        }
        let host = if let Some(v6) = authority.strip_prefix('[') {
            format!("[{}]", v6.split(']').next().unwrap_or(""))
        } else {
            authority
                .rsplit_once(':')
                .map_or(authority, |(h, _)| h)
                .to_string()
        };
        let loopback = host_is_loopback(&host);
        if !https && !loopback {
            return Err(Error::new(
                "insecure_endpoint",
                "endpoints on other computers must use https://",
            )
            .with("endpoint", url));
        }
        Ok(Endpoint {
            url,
            host,
            https,
            loopback,
        })
    }

    pub fn chat_url(&self) -> String {
        if self.url.ends_with("/chat/completions") {
            self.url.clone()
        } else if self.url.ends_with("/v1") {
            format!("{}/chat/completions", self.url)
        } else {
            format!("{}/v1/chat/completions", self.url)
        }
    }

    pub fn models_url(&self) -> String {
        let base = self.chat_url();
        base.trim_end_matches("/chat/completions").to_string() + "/models"
    }
}

pub trait Transport: Send + Sync {
    fn post(&self, url: &str, body: &Value, timeout: Duration) -> Result<Value>;
    fn get(&self, url: &str, timeout: Duration) -> Result<Value>;
}

pub struct Http;

#[allow(deprecated)]
fn crypto() -> Arc<rustls::crypto::CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

fn agent(timeout: Duration) -> ureq::Agent {
    use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
    let tls = TlsConfig::builder()
        .provider(TlsProvider::Rustls)
        .root_certs(RootCerts::PlatformVerifier)
        .unversioned_rustls_crypto_provider(crypto())
        .build();
    ureq::Agent::config_builder()
        .http_status_as_error(false)
        .max_redirects(0)
        .proxy(None)
        .tls_config(tls)
        .timeout_connect(Some(Duration::from_secs(5)))
        .timeout_global(Some(timeout))
        .user_agent(concat!("OpenIndex/", env!("CARGO_PKG_VERSION")))
        .build()
        .new_agent()
}

fn net_err(url: &str, e: ureq::Error) -> Error {
    Error::new("endpoint_failed", format!("{url}: {e}"))
        .with("endpoint", url)
        .with("detail", e.to_string())
}

fn read(url: &str, mut r: ureq::http::Response<ureq::Body>) -> Result<Value> {
    let status = r.status().as_u16();
    let text = r
        .body_mut()
        .with_config()
        .limit(4 * 1024 * 1024)
        .read_to_string()
        .map_err(|e| net_err(url, e))?;
    if !(200..300).contains(&status) {
        let short: String = text.chars().take(300).collect();
        return Err(
            Error::new("endpoint_status", format!("{url}: HTTP {status}: {short}"))
                .with("status", status)
                .with("detail", short),
        );
    }
    serde_json::from_str(&text).map_err(|e| {
        Error::new(
            "endpoint_reply",
            format!("{url}: the answer is not JSON: {e}"),
        )
        .with("detail", e.to_string())
    })
}

impl Transport for Http {
    fn post(&self, url: &str, body: &Value, timeout: Duration) -> Result<Value> {
        let r = agent(timeout)
            .post(url)
            .header("content-type", "application/json")
            .send(body.to_string().as_bytes())
            .map_err(|e| net_err(url, e))?;
        read(url, r)
    }
    fn get(&self, url: &str, timeout: Duration) -> Result<Value> {
        let r = agent(timeout)
            .get(url)
            .call()
            .map_err(|e| net_err(url, e))?;
        read(url, r)
    }
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Outgoing {
    pub n: usize,
    pub doc: i64,
    pub path: String,
    pub cite: String,
    pub chars: usize,
    pub text: String,
}

pub fn fingerprint(ep: &Endpoint, model: &str, question: &str, passages: &[Outgoing]) -> String {
    let mut h = Sha256::new();
    for part in [ep.url.as_str(), model, question] {
        h.update(part.as_bytes());
        h.update([0]);
    }
    for p in passages {
        h.update(p.path.as_bytes());
        h.update([0]);
        h.update(p.text.as_bytes());
        h.update([0]);
    }
    h.finalize()
        .iter()
        .take(16)
        .map(|b| format!("{b:02x}"))
        .collect()
}

pub fn request(model: &str, question: &str, passages: &[Outgoing]) -> Value {
    let mut ctx = String::new();
    for p in passages {
        ctx.push_str(&format!(
            "[{}] {} ({})\n{}\n\n",
            p.n, p.path, p.cite, p.text
        ));
    }
    json!({
        "model": model,
        "temperature": 0.1,
        "stream": false,
        "messages": [
            { "role": "system", "content": "Answer only from the numbered passages. Cite passages as [n]. If the passages do not contain the answer, say so. Answer in the language of the question." },
            { "role": "user", "content": format!("Passages:\n\n{ctx}Question: {question}") }
        ]
    })
}

pub fn answer_text(v: &Value) -> Result<String> {
    v["choices"][0]["message"]["content"]
        .as_str()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            Error::new(
                "endpoint_reply",
                "the endpoint did not return choices[0].message.content",
            )
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn endpoints_are_classified() {
        let e = Endpoint::parse("http://127.0.0.1:8080/").unwrap();
        assert!(e.loopback && !e.https);
        assert_eq!(e.chat_url(), "http://127.0.0.1:8080/v1/chat/completions");
        assert_eq!(e.models_url(), "http://127.0.0.1:8080/v1/models");
        assert!(
            Endpoint::parse("http://localhost:11434/v1")
                .unwrap()
                .loopback
        );
        assert!(Endpoint::parse("http://[::1]:9/v1").unwrap().loopback);
        let r = Endpoint::parse("https://llm.example.org/v1").unwrap();
        assert!(!r.loopback && r.https);
        assert_eq!(
            Endpoint::parse("http://192.168.1.5:8080").unwrap_err().code,
            "insecure_endpoint"
        );
        assert_eq!(
            Endpoint::parse("http://localhost.evil.org")
                .unwrap_err()
                .code,
            "insecure_endpoint"
        );
        assert_eq!(Endpoint::parse("ftp://x").unwrap_err().code, "bad_endpoint");
        assert_eq!(
            Endpoint::parse("https://user@host/").unwrap_err().code,
            "bad_endpoint"
        );
    }
}
