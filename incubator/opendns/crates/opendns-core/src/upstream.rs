use crate::config::{parse_socket, Upstream, UpstreamKind};
use crate::now_ms;
use crate::tls::{client_config, Roots};
use hickory_proto::op::{Edns, Message, MessageType, Query};
use rustls::pki_types::ServerName;
use serde::Serialize;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpStream, UdpSocket};
use tokio_rustls::client::TlsStream;
use tokio_rustls::TlsConnector;

const MAX_IDLE_TLS: usize = 4;
const MAX_DOH_BYTES: usize = 65_535;

#[derive(Default)]
pub struct Health {
    pub ok: AtomicU64,
    pub fail: AtomicU64,
    pub consecutive_fail: AtomicU64,
    pub last_rtt_us: AtomicU64,
    pub last_ok_ms: AtomicI64,
    pub last_fail_ms: AtomicI64,
    pub last_error: Mutex<Option<String>>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct HealthView {
    pub id: String,
    pub name: String,
    pub kind: UpstreamKind,
    pub target: String,
    pub ok: u64,
    pub fail: u64,
    pub last_rtt_ms: Option<f64>,
    pub last_ok: Option<i64>,
    pub last_fail: Option<i64>,
    pub last_error: Option<String>,
}

enum Inner {
    Udp(SocketAddr),
    Tcp(SocketAddr),
    Tls {
        addr: SocketAddr,
        name: ServerName<'static>,
        connector: TlsConnector,
        idle: Mutex<Vec<TlsStream<TcpStream>>>,
    },
    Https {
        client: reqwest::Client,
        url: String,
    },
    Broken(String),
}

pub struct Client {
    pub cfg: Upstream,
    inner: Inner,
    pub health: Health,
}

pub fn build_query(q: &Query, dnssec_ok: bool, cd: bool) -> Message {
    let mut m = Message::query();
    m.metadata.recursion_desired = true;
    m.metadata.checking_disabled = cd;
    m.add_query(q.clone());
    let mut e = Edns::new();
    e.set_max_payload(1232);
    e.set_dnssec_ok(dnssec_ok);
    m.set_edns(e);
    m
}

fn matches(req: &Message, resp: &Message) -> bool {
    resp.metadata.id == req.metadata.id
        && resp.metadata.message_type == MessageType::Response
        && resp.queries.len() == req.queries.len()
        && resp
            .queries
            .iter()
            .zip(req.queries.iter())
            .all(|(a, b)| a.query_type() == b.query_type() && a.name() == b.name())
}

async fn read_framed<S: AsyncReadExt + Unpin>(s: &mut S) -> std::io::Result<Vec<u8>> {
    let len = s.read_u16().await? as usize;
    let mut buf = vec![0u8; len];
    s.read_exact(&mut buf).await?;
    Ok(buf)
}

async fn write_framed<S: AsyncWriteExt + Unpin>(s: &mut S, b: &[u8]) -> std::io::Result<()> {
    let mut out = Vec::with_capacity(b.len() + 2);
    out.extend_from_slice(&(b.len() as u16).to_be_bytes());
    out.extend_from_slice(b);
    s.write_all(&out).await?;
    s.flush().await
}

fn parse_reply(req: &Message, bytes: &[u8]) -> Result<Message, String> {
    let m = Message::from_vec(bytes).map_err(|e| format!("malformed answer: {e}"))?;
    if !matches(req, &m) {
        return Err("answer does not match the question".into());
    }
    Ok(m)
}

impl Client {
    pub fn new(cfg: &Upstream, roots: &Roots, timeout: Duration) -> Client {
        let inner = match Self::inner(cfg, roots, timeout) {
            Ok(i) => i,
            Err(e) => Inner::Broken(e),
        };
        Client {
            cfg: cfg.clone(),
            inner,
            health: Health::default(),
        }
    }

    fn inner(cfg: &Upstream, roots: &Roots, timeout: Duration) -> Result<Inner, String> {
        Ok(match cfg.kind {
            UpstreamKind::Udp => {
                Inner::Udp(parse_socket("address", &cfg.address, 53).map_err(|e| e.message)?)
            }
            UpstreamKind::Tcp => {
                Inner::Tcp(parse_socket("address", &cfg.address, 53).map_err(|e| e.message)?)
            }
            UpstreamKind::Tls => {
                let addr = parse_socket("address", &cfg.address, 853).map_err(|e| e.message)?;
                let name = ServerName::try_from(cfg.server_name.trim().to_string())
                    .map_err(|e| e.to_string())?;
                Inner::Tls {
                    addr,
                    name,
                    connector: TlsConnector::from(client_config(roots, &[b"dot"])),
                    idle: Mutex::new(Vec::new()),
                }
            }
            UpstreamKind::Https => {
                let url = cfg.url.trim().to_string();
                let mut b = reqwest::Client::builder()
                    .tls_backend_preconfigured(
                        (*client_config(roots, &[b"h2", b"http/1.1"])).clone(),
                    )
                    .timeout(timeout)
                    .connect_timeout(timeout)
                    .redirect(reqwest::redirect::Policy::none())
                    .no_proxy()
                    .pool_max_idle_per_host(4)
                    .user_agent(concat!("OpenDNS/", env!("CARGO_PKG_VERSION")));
                if let Ok(ip) = cfg.bootstrap.trim().parse::<std::net::IpAddr>() {
                    let u = reqwest::Url::parse(&url).map_err(|e| e.to_string())?;
                    let host = u.host_str().ok_or("no host in URL")?.to_string();
                    let port = u.port_or_known_default().unwrap_or(443);
                    b = b.resolve(&host, SocketAddr::new(ip, port));
                }
                Inner::Https {
                    client: b.build().map_err(|e| e.to_string())?,
                    url,
                }
            }
        })
    }

    pub fn target(&self) -> String {
        match self.cfg.kind {
            UpstreamKind::Https => self.cfg.url.clone(),
            UpstreamKind::Tls => format!("{} ({})", self.cfg.address, self.cfg.server_name),
            _ => self.cfg.address.clone(),
        }
    }

    pub fn view(&self) -> HealthView {
        let h = &self.health;
        let rtt = h.last_rtt_us.load(Ordering::Relaxed);
        let ok = h.last_ok_ms.load(Ordering::Relaxed);
        let fail = h.last_fail_ms.load(Ordering::Relaxed);
        HealthView {
            id: self.cfg.id.clone(),
            name: self.cfg.name.clone(),
            kind: self.cfg.kind,
            target: self.target(),
            ok: h.ok.load(Ordering::Relaxed),
            fail: h.fail.load(Ordering::Relaxed),
            last_rtt_ms: (rtt > 0).then(|| rtt as f64 / 1000.0),
            last_ok: (ok > 0).then_some(ok),
            last_fail: (fail > 0).then_some(fail),
            last_error: h
                .last_error
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone(),
        }
    }

    fn record(&self, r: &Result<Message, String>, started: Instant) {
        let h = &self.health;
        match r {
            Ok(_) => {
                h.ok.fetch_add(1, Ordering::Relaxed);
                h.consecutive_fail.store(0, Ordering::Relaxed);
                h.last_rtt_us
                    .store(started.elapsed().as_micros() as u64, Ordering::Relaxed);
                h.last_ok_ms.store(now_ms(), Ordering::Relaxed);
            }
            Err(e) => {
                h.fail.fetch_add(1, Ordering::Relaxed);
                h.consecutive_fail.fetch_add(1, Ordering::Relaxed);
                h.last_fail_ms.store(now_ms(), Ordering::Relaxed);
                *h.last_error.lock().unwrap_or_else(|x| x.into_inner()) = Some(e.clone());
            }
        }
    }

    pub async fn query(&self, req: &Message, timeout: Duration) -> Result<Message, String> {
        let started = Instant::now();
        let r = match tokio::time::timeout(timeout, self.exchange(req)).await {
            Ok(r) => r,
            Err(_) => Err(format!("no answer within {} ms", timeout.as_millis())),
        };
        self.record(&r, started);
        r
    }

    async fn exchange(&self, req: &Message) -> Result<Message, String> {
        match &self.inner {
            Inner::Broken(e) => Err(e.clone()),
            Inner::Udp(addr) => {
                let m = udp(*addr, req).await?;
                if m.metadata.truncation {
                    tcp(*addr, req).await
                } else {
                    Ok(m)
                }
            }
            Inner::Tcp(addr) => tcp(*addr, req).await,
            Inner::Tls {
                addr,
                name,
                connector,
                idle,
            } => {
                let bytes = req.to_vec().map_err(|e| e.to_string())?;
                let reused = idle.lock().unwrap_or_else(|e| e.into_inner()).pop();
                if let Some(mut s) = reused {
                    if let Ok(m) = tls_exchange(&mut s, &bytes, req).await {
                        put_idle(idle, s);
                        return Ok(m);
                    }
                }
                let tcp = TcpStream::connect(addr)
                    .await
                    .map_err(|e| format!("connect {addr}: {e}"))?;
                let _ = tcp.set_nodelay(true);
                let mut s = connector
                    .connect(name.clone(), tcp)
                    .await
                    .map_err(|e| format!("TLS: {e}"))?;
                let m = tls_exchange(&mut s, &bytes, req).await?;
                put_idle(idle, s);
                Ok(m)
            }
            Inner::Https { client, url } => {
                let mut q = req.clone();
                q.metadata.id = 0;
                let bytes = q.to_vec().map_err(|e| e.to_string())?;
                let resp = client
                    .post(url)
                    .header("content-type", "application/dns-message")
                    .header("accept", "application/dns-message")
                    .body(bytes)
                    .send()
                    .await
                    .map_err(|e| format!("HTTPS: {}", error_chain(&e)))?;
                if !resp.status().is_success() {
                    return Err(format!("HTTP status {}", resp.status().as_u16()));
                }
                let ct = resp
                    .headers()
                    .get("content-type")
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                if !ct.starts_with("application/dns-message") {
                    return Err(format!("unexpected content type {ct:?}"));
                }
                let mut resp = resp;
                let mut body = Vec::new();
                while let Some(chunk) = resp.chunk().await.map_err(|e| format!("HTTPS: {e}"))? {
                    body.extend_from_slice(&chunk);
                    if body.len() > MAX_DOH_BYTES {
                        return Err("answer too large".into());
                    }
                }
                let mut m = parse_reply(&q, &body)?;
                m.metadata.id = req.metadata.id;
                Ok(m)
            }
        }
    }
}

fn error_chain(e: &dyn std::error::Error) -> String {
    let mut s = e.to_string();
    let mut cur = e.source();
    while let Some(c) = cur {
        s.push_str(": ");
        s.push_str(&c.to_string());
        cur = c.source();
    }
    s
}

fn put_idle(idle: &Mutex<Vec<TlsStream<TcpStream>>>, s: TlsStream<TcpStream>) {
    let mut v = idle.lock().unwrap_or_else(|e| e.into_inner());
    if v.len() < MAX_IDLE_TLS {
        v.push(s);
    }
}

async fn tls_exchange(
    s: &mut TlsStream<TcpStream>,
    bytes: &[u8],
    req: &Message,
) -> Result<Message, String> {
    write_framed(s, bytes)
        .await
        .map_err(|e| format!("TLS write: {e}"))?;
    let b = read_framed(s).await.map_err(|e| format!("TLS read: {e}"))?;
    parse_reply(req, &b)
}

async fn udp(addr: SocketAddr, req: &Message) -> Result<Message, String> {
    let bind: SocketAddr = if addr.is_ipv4() {
        ([0, 0, 0, 0], 0).into()
    } else {
        ([0u16; 8], 0).into()
    };
    let sock = UdpSocket::bind(bind).await.map_err(|e| e.to_string())?;
    sock.connect(addr)
        .await
        .map_err(|e| format!("{addr}: {e}"))?;
    let bytes = req.to_vec().map_err(|e| e.to_string())?;
    sock.send(&bytes)
        .await
        .map_err(|e| format!("{addr}: {e}"))?;
    let mut buf = vec![0u8; 4096];
    loop {
        let n = sock
            .recv(&mut buf)
            .await
            .map_err(|e| format!("{addr}: {e}"))?;
        match parse_reply(req, &buf[..n]) {
            Ok(m) => return Ok(m),
            Err(_) => continue,
        }
    }
}

async fn tcp(addr: SocketAddr, req: &Message) -> Result<Message, String> {
    let mut s = TcpStream::connect(addr)
        .await
        .map_err(|e| format!("connect {addr}: {e}"))?;
    let _ = s.set_nodelay(true);
    let bytes = req.to_vec().map_err(|e| e.to_string())?;
    write_framed(&mut s, &bytes)
        .await
        .map_err(|e| e.to_string())?;
    let b = read_framed(&mut s).await.map_err(|e| e.to_string())?;
    parse_reply(req, &b)
}

pub struct Upstreams {
    pub list: Vec<Arc<Client>>,
    pub timeout: Duration,
}

impl Upstreams {
    pub fn new(cfg: &[Upstream], roots: &Roots, timeout: Duration) -> Upstreams {
        Upstreams {
            list: cfg
                .iter()
                .filter(|u| u.enabled)
                .map(|u| Arc::new(Client::new(u, roots, timeout)))
                .collect(),
            timeout,
        }
    }

    pub fn views(&self) -> Vec<HealthView> {
        self.list.iter().map(|c| c.view()).collect()
    }

    pub async fn query(&self, req: &Message) -> Result<(Message, String), String> {
        if self.list.is_empty() {
            return Err("no upstream server is configured".into());
        }
        let now = now_ms();
        let mut order: Vec<&Arc<Client>> = self.list.iter().collect();
        order.sort_by_key(|c| {
            let h = &c.health;
            h.consecutive_fail.load(Ordering::Relaxed) >= 3
                && now - h.last_fail_ms.load(Ordering::Relaxed) < 30_000
        });
        let mut last = String::new();
        for c in order {
            match c.query(req, self.timeout).await {
                Ok(m) => return Ok((m, c.cfg.id.clone())),
                Err(e) => last = format!("{}: {e}", c.cfg.id),
            }
        }
        Err(last)
    }
}
