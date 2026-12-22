use serde::{Deserialize, Serialize};
use std::io::Read;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use ureq::tls::{Certificate, PemItem, RootCerts, TlsConfig, TlsProvider};
use ureq::{Agent, Proxy};

use crate::error::{Error, Result};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Roots {
    #[default]
    Mozilla,
    System,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Network {
    #[serde(default = "system")]
    pub proxy: String,
    #[serde(default)]
    pub roots: Roots,
    #[serde(default)]
    pub ca_file: Option<PathBuf>,
    #[serde(default = "three")]
    pub attempts: u32,
    #[serde(default = "twenty")]
    pub connect_timeout_secs: u64,
    #[serde(default = "sixty")]
    pub read_timeout_secs: u64,
}

fn system() -> String {
    "system".into()
}
fn three() -> u32 {
    3
}
fn twenty() -> u64 {
    20
}
fn sixty() -> u64 {
    60
}

impl Default for Network {
    fn default() -> Self {
        Network {
            proxy: system(),
            roots: Roots::Mozilla,
            ca_file: None,
            attempts: 3,
            connect_timeout_secs: 20,
            read_timeout_secs: 60,
        }
    }
}

pub struct Response {
    pub reader: Box<dyn Read + Send>,
    pub length: Option<u64>,
    pub offset: u64,
}

impl Network {
    pub fn validate(&self) -> Result<()> {
        self.proxy()?;
        if let Some(f) = &self.ca_file {
            load_roots(f)?;
        }
        if self.attempts == 0 || self.attempts > 10 {
            return Err(Error::Invalid("attempts must be between 1 and 10".into()));
        }
        Ok(())
    }

    pub fn proxy(&self) -> Result<Option<Proxy>> {
        match self.proxy.trim() {
            "system" => Ok(Proxy::try_from_env()),
            "off" | "" => Ok(None),
            url => {
                let ok = ["http://", "https://", "socks5://", "socks5h://"]
                    .iter()
                    .any(|p| url.starts_with(p));
                if !ok {
                    return Err(Error::Invalid(format!(
                        "proxy must be system, off or an http://, https:// or socks5:// address, got {url}"
                    )));
                }
                Proxy::new(url)
                    .map(Some)
                    .map_err(|e| Error::Invalid(format!("proxy {url}: {e}")))
            }
        }
    }

    pub fn proxy_label(&self) -> String {
        match self.proxy() {
            Ok(Some(p)) => format!("{}://{}:{}", p.protocol(), p.host(), p.port()).to_lowercase(),
            Ok(None) => "none".into(),
            Err(_) => "invalid".into(),
        }
    }

    pub fn agent(&self) -> Result<Agent> {
        let roots = match (&self.ca_file, &self.roots) {
            (Some(f), _) => load_roots(f)?,
            (None, Roots::System) => RootCerts::PlatformVerifier,
            (None, Roots::Mozilla) => RootCerts::WebPki,
        };
        let tls = TlsConfig::builder()
            .provider(TlsProvider::Rustls)
            .root_certs(roots)
            .unversioned_rustls_crypto_provider(crypto())
            .build();
        Ok(Agent::config_builder()
            .https_only(true)
            .max_redirects(5)
            .http_status_as_error(false)
            .proxy(self.proxy()?)
            .tls_config(tls)
            .timeout_connect(Some(Duration::from_secs(self.connect_timeout_secs)))
            .timeout_per_call(None)
            .timeout_recv_response(Some(Duration::from_secs(self.read_timeout_secs)))
            .timeout_recv_body(None)
            .timeout_per_read(Some(Duration::from_secs(self.read_timeout_secs)))
            .user_agent(concat!("OpenHub/", env!("CARGO_PKG_VERSION")))
            .build()
            .new_agent())
    }

    pub fn get(&self, url: &str, from: u64) -> Result<Response> {
        self.request(url, from, false)?
            .ok_or_else(|| Error::Network(format!("{url}: the server answered HTTP 404")))
    }

    pub fn get_file(&self, url: &str) -> Result<Option<Response>> {
        self.request(url, 0, true)
    }

    fn request(&self, url: &str, from: u64, missing_ok: bool) -> Result<Option<Response>> {
        let agent = self.agent()?;
        let mut req = agent.get(url);
        if from > 0 {
            req = req.header("Range", format!("bytes={from}-"));
        }
        let resp = req.call().map_err(|e| explain(e, url, self))?;
        let status = resp.status().as_u16();
        let header = |n: &str| {
            resp.headers()
                .get(n)
                .and_then(|v| v.to_str().ok())
                .map(str::to_string)
        };
        let offset = match status {
            200 => 0,
            206 => {
                let start = header("content-range")
                    .as_deref()
                    .and_then(content_range_start);
                if start != Some(from) {
                    return Err(Error::Integrity(format!(
                        "{url}: the server resumed at a different position ({})",
                        header("content-range").unwrap_or_default()
                    )));
                }
                from
            }
            416 if from > 0 => {
                return Err(Error::Integrity(format!(
                    "{url}: the server cannot resume at byte {from} (HTTP 416)"
                )))
            }
            404 if missing_ok => return Ok(None),
            407 => {
                return Err(Error::Network(format!(
                    "the proxy {} asks for authentication (HTTP 407)",
                    self.proxy_label()
                )))
            }
            s => {
                return Err(Error::Network(format!(
                    "{url}: the server answered HTTP {s}"
                )))
            }
        };
        let length = header("content-length").and_then(|v| v.parse().ok());
        let reader = resp.into_body().into_reader();
        Ok(Some(Response {
            reader: Box::new(reader),
            length,
            offset,
        }))
    }
}

#[allow(deprecated)]
fn crypto() -> Arc<rustls::crypto::CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

fn content_range_start(v: &str) -> Option<u64> {
    v.strip_prefix("bytes ")?
        .split('-')
        .next()?
        .trim()
        .parse()
        .ok()
}

fn load_roots(path: &PathBuf) -> Result<RootCerts> {
    let pem = std::fs::read(path)
        .map_err(|e| Error::Invalid(format!("certificate file {}: {e}", path.display())))?;
    let certs: Vec<Certificate<'static>> = ureq::tls::parse_pem(&pem)
        .filter_map(|i| match i {
            Ok(PemItem::Certificate(c)) => Some(c),
            _ => None,
        })
        .collect();
    if certs.is_empty() {
        return Err(Error::Invalid(format!(
            "{} holds no PEM certificate",
            path.display()
        )));
    }
    Ok(RootCerts::new_with_certs(&certs))
}

fn host_of(url: &str) -> &str {
    let rest = url.split("://").nth(1).unwrap_or(url);
    rest.split(['/', '?', '#']).next().unwrap_or(rest)
}

pub fn explain(e: ureq::Error, url: &str, net: &Network) -> Error {
    let host = host_of(url);
    let via = match net.proxy() {
        Ok(Some(_)) => format!(" through the proxy {}", net.proxy_label()),
        _ => String::new(),
    };
    let tls = |r: &rustls::Error| match r {
        rustls::Error::InvalidCertificate(_) => {
            format!("the certificate of {host} was rejected ({r}); the connection was not used")
        }
        other => format!("TLS with {host} failed: {other}"),
    };
    if let ureq::Error::Io(io) = &e {
        if let Some(r) = io.get_ref().and_then(|i| i.downcast_ref::<rustls::Error>()) {
            return Error::Network(tls(r));
        }
    }
    Error::Network(match e {
        ureq::Error::Rustls(r) => tls(&r),
        ureq::Error::Tls(m) => format!("TLS with {host} failed: {m}"),
        ureq::Error::HostNotFound => format!("{host} could not be resolved{via}"),
        ureq::Error::ConnectionFailed => format!("could not connect to {host}{via}"),
        ureq::Error::Timeout(t) => format!("{host} did not answer in time ({t}){via}"),
        ureq::Error::RequireHttpsOnly(u) => format!("refused a non-https address: {u}"),
        ureq::Error::TooManyRedirects => format!("{host} redirected too many times"),
        ureq::Error::InvalidProxyUrl => "the proxy address is invalid".into(),
        ureq::Error::Io(io) => format!("connection to {host} failed{via}: {io}"),
        ureq::Error::StatusCode(s) => format!("{host} answered HTTP {s}"),
        ureq::Error::ConnectProxyFailed(m) if m.contains("407") => format!(
            "the proxy {} asks for a user name and password (HTTP 407)",
            net.proxy_label()
        ),
        ureq::Error::ConnectProxyFailed(m) => {
            format!(
                "the proxy {} refused the connection to {host}: {m}",
                net.proxy_label()
            )
        }
        other => format!("{host}: {other}"),
    })
}
