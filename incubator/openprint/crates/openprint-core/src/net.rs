use crate::{Error, Result};
use percent_encoding::{utf8_percent_encode, AsciiSet, NON_ALPHANUMERIC};
use serde_json::Value;
use std::sync::Arc;
use std::time::Duration;
use ureq::http;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
use ureq::Agent;

const QUERY: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'_')
    .remove(b'.')
    .remove(b'~');
const PATH: &AsciiSet = &QUERY.remove(b'/');

pub fn enc(s: &str) -> String {
    utf8_percent_encode(s, QUERY).to_string()
}

pub fn enc_path(s: &str) -> String {
    utf8_percent_encode(s, PATH).to_string()
}

#[derive(Clone)]
pub enum Auth {
    None,
    ApiKey(String),
    Digest { user: String, password: String },
}

impl std::fmt::Debug for Auth {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Auth::None => f.write_str("Auth::None"),
            Auth::ApiKey(_) => f.write_str("Auth::ApiKey(<redacted>)"),
            Auth::Digest { user, .. } => write!(f, "Auth::Digest({user}, <redacted>)"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BaseUrl {
    pub scheme: String,
    pub host: String,
    pub origin: String,
    pub base: String,
}

impl BaseUrl {
    pub fn parse(url: &str) -> Result<BaseUrl> {
        let u = url.trim().trim_end_matches('/');
        let (scheme, rest) = u.split_once("://").ok_or_else(|| {
            Error::invalid("url", "the address must start with http:// or https://")
        })?;
        let scheme = scheme.to_ascii_lowercase();
        if scheme != "http" && scheme != "https" {
            return Err(Error::invalid(
                "url",
                "the address must start with http:// or https://",
            ));
        }
        let host_port = rest.split('/').next().unwrap_or("");
        if host_port.is_empty()
            || host_port.contains('@')
            || host_port
                .chars()
                .any(|c| c.is_whitespace() || c.is_control())
            || u.contains(['?', '#'])
        {
            return Err(Error::invalid("url", "the address is not valid"));
        }
        let path = &rest[host_port.len()..];
        let origin = format!("{scheme}://{host_port}");
        Ok(BaseUrl {
            host: host_port.to_string(),
            base: format!("{origin}{path}"),
            origin,
            scheme,
        })
    }
    pub fn encrypted(&self) -> bool {
        self.scheme == "https"
    }
    pub fn join(&self, path: &str) -> String {
        if path.starts_with("http://") || path.starts_with("https://") {
            path.to_string()
        } else if path.starts_with('/') {
            format!("{}{}", self.base, path)
        } else {
            format!("{}/{}", self.base, path)
        }
    }
    pub fn resolve_media(&self, path: &str) -> String {
        if path.starts_with("http://") || path.starts_with("https://") {
            path.to_string()
        } else if path.starts_with('/') {
            format!("{}{}", self.origin, path)
        } else {
            format!("{}/{}", self.base, path)
        }
    }
}

pub struct Reply {
    pub status: u16,
    pub content_type: String,
    pub body: Vec<u8>,
    pub www: Option<String>,
}

impl Reply {
    pub fn ok(&self) -> bool {
        (200..300).contains(&self.status)
    }
    pub fn json(&self) -> Result<Value> {
        if self.body.is_empty() {
            return Ok(Value::Null);
        }
        serde_json::from_slice(&self.body)
            .map_err(|e| Error::new("bad_reply", format!("the printer sent no valid JSON: {e}")))
    }
}

pub enum Body {
    Empty,
    Json(Value),
    Bytes(Vec<u8>, String),
}

pub struct Http {
    pub url: BaseUrl,
    auth: Auth,
    agent: Agent,
    upload_agent: Agent,
}

#[allow(deprecated)]
fn crypto() -> Arc<rustls::crypto::CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

fn agent(recv: u64) -> Agent {
    let tls = TlsConfig::builder()
        .provider(TlsProvider::Rustls)
        .root_certs(RootCerts::PlatformVerifier)
        .unversioned_rustls_crypto_provider(crypto())
        .build();
    Agent::config_builder()
        .http_status_as_error(false)
        .max_redirects(0)
        .tls_config(tls)
        .timeout_connect(Some(Duration::from_secs(4)))
        .timeout_recv_response(Some(Duration::from_secs(recv)))
        .timeout_recv_body(Some(Duration::from_secs(recv)))
        .timeout_send_body(Some(Duration::from_secs(recv)))
        .user_agent(concat!("OpenPrint/", env!("CARGO_PKG_VERSION")))
        .build()
        .new_agent()
}

impl Http {
    pub fn new(url: &str, auth: Auth) -> Result<Http> {
        Ok(Http {
            url: BaseUrl::parse(url)?,
            auth,
            agent: agent(10),
            upload_agent: agent(600),
        })
    }

    fn send(
        &self,
        method: &str,
        url: &str,
        body: &Body,
        headers: &[(&str, &str)],
        authz: Option<String>,
        with_key: bool,
    ) -> Result<Reply> {
        let mut b = http::Request::builder().method(method).uri(url);
        for (k, v) in headers {
            b = b.header(*k, *v);
        }
        if with_key {
            if let Auth::ApiKey(k) = &self.auth {
                b = b.header("X-Api-Key", k.as_str());
            }
        }
        if let Some(a) = authz {
            b = b.header("Authorization", a);
        }
        let (bytes, ct) = match body {
            Body::Empty => (Vec::new(), None),
            Body::Json(v) => (
                v.to_string().into_bytes(),
                Some("application/json".to_string()),
            ),
            Body::Bytes(b, ct) => (b.clone(), Some(ct.clone())),
        };
        if let Some(ct) = ct {
            b = b.header("Content-Type", ct);
        }
        let big = bytes.len() > 1024 * 1024;
        let req = b
            .body(bytes)
            .map_err(|e| Error::invalid("url", format!("invalid request: {e}")))?;
        let agent = if big { &self.upload_agent } else { &self.agent };
        let resp = agent.run(req).map_err(|e| explain(e, &self.url.host))?;
        let status = resp.status().as_u16();
        let content_type = resp
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string();
        let www = resp
            .headers()
            .get("www-authenticate")
            .and_then(|v| v.to_str().ok())
            .map(str::to_string);
        let body = resp
            .into_body()
            .with_config()
            .limit(32 * 1024 * 1024)
            .read_to_vec()
            .map_err(|e| explain(e, &self.url.host))?;
        Ok(Reply {
            status,
            content_type,
            body,
            www,
        })
    }

    pub fn request(
        &self,
        method: &str,
        path: &str,
        body: Body,
        headers: &[(&str, &str)],
    ) -> Result<Reply> {
        let url = self.url.join(path);
        self.request_url(method, &url, body, headers, true)
    }

    pub fn request_url(
        &self,
        method: &str,
        url: &str,
        body: Body,
        headers: &[(&str, &str)],
        same_origin: bool,
    ) -> Result<Reply> {
        let r = self.send(method, url, &body, headers, None, same_origin)?;
        if r.status != 401 || !same_origin {
            return check_auth(r);
        }
        if let Auth::Digest { user, password } = &self.auth {
            let Some(w) = r
                .www
                .clone()
                .filter(|w| w.trim_start().starts_with("Digest"))
            else {
                return check_auth(r);
            };
            let mut prompt = digest_auth::parse(&w)
                .map_err(|e| Error::new("auth_failed", format!("digest challenge: {e}")))?;
            let uri = url
                .strip_prefix(&self.url.origin)
                .unwrap_or(url)
                .to_string();
            let uri = if uri.is_empty() { "/".to_string() } else { uri };
            let body_bytes: Option<Vec<u8>> = match &body {
                Body::Bytes(b, _) => Some(b.clone()),
                _ => None,
            };
            let ctx = digest_auth::AuthContext::new_with_method(
                user.as_str(),
                password.as_str(),
                uri.as_str(),
                body_bytes.as_deref(),
                digest_auth::HttpMethod::from(method),
            );
            let answer = prompt
                .respond(&ctx)
                .map_err(|e| Error::new("auth_failed", format!("digest: {e}")))?;
            let r2 = self.send(
                method,
                url,
                &body,
                headers,
                Some(answer.to_header_string()),
                false,
            )?;
            return check_auth(r2);
        }
        check_auth(r)
    }

    pub fn get_json(&self, path: &str) -> Result<Value> {
        let r = self.request("GET", path, Body::Empty, &[])?;
        expect_ok(&r, path)?;
        r.json()
    }

    pub fn post_json(&self, path: &str, body: Value) -> Result<Reply> {
        let r = self.request("POST", path, Body::Json(body), &[])?;
        expect_ok(&r, path)?;
        Ok(r)
    }
}

fn check_auth(r: Reply) -> Result<Reply> {
    if r.status == 401 || r.status == 403 {
        return Err(Error::new(
            "auth_failed",
            format!("the printer refused the credentials (HTTP {})", r.status),
        )
        .with("status", r.status));
    }
    Ok(r)
}

pub fn expect_ok(r: &Reply, what: &str) -> Result<()> {
    if r.ok() {
        return Ok(());
    }
    let detail = String::from_utf8_lossy(&r.body)
        .chars()
        .take(300)
        .collect::<String>();
    let msg = serde_json::from_slice::<Value>(&r.body)
        .ok()
        .and_then(|v| {
            v["error"]["message"]
                .as_str()
                .or(v["error"].as_str())
                .or(v["message"].as_str())
                .map(str::to_string)
        })
        .unwrap_or(detail);
    Err(Error::new(
        "printer_refused",
        format!("{what}: HTTP {} {msg}", r.status),
    )
    .with("status", r.status)
    .with("detail", msg))
}

pub fn explain(e: ureq::Error, host: &str) -> Error {
    let (code, msg) = match &e {
        ureq::Error::Rustls(r) => ("tls", format!("TLS with {host} failed: {r}")),
        ureq::Error::Tls(m) => ("tls", format!("TLS with {host} failed: {m}")),
        ureq::Error::HostNotFound => ("unreachable", format!("{host} could not be resolved")),
        ureq::Error::ConnectionFailed => ("unreachable", format!("could not connect to {host}")),
        ureq::Error::Timeout(t) => ("timeout", format!("{host} did not answer in time ({t})")),
        ureq::Error::Io(io) => {
            let s = io.to_string();
            if s.to_ascii_lowercase().contains("certificate") {
                ("tls", format!("TLS with {host} failed: {s}"))
            } else {
                ("unreachable", format!("{host}: {s}"))
            }
        }
        ureq::Error::TooManyRedirects | ureq::Error::RedirectFailed => (
            "printer_refused",
            format!("{host} answered with a redirect"),
        ),
        other => ("unreachable", format!("{host}: {other}")),
    };
    Error::new(code, msg).with("host", host)
}
