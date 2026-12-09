#![allow(dead_code)]

use rcgen::{BasicConstraints, CertificateParams, DnType, IsCa, Issuer, KeyPair, SanType};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

pub struct Pki {
    pub ca_pem: String,
    pub ca_params: CertificateParams,
    pub ca_key: KeyPair,
}

pub struct Leaf {
    pub chain: Vec<CertificateDer<'static>>,
    pub key: Vec<u8>,
}

impl Pki {
    pub fn new(name: &str) -> Pki {
        let ca_key = KeyPair::generate().unwrap();
        let mut p = CertificateParams::new(Vec::<String>::new()).unwrap();
        p.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
        p.distinguished_name.push(DnType::CommonName, name);
        let ca = p.self_signed(&ca_key).unwrap();
        Pki {
            ca_pem: ca.pem(),
            ca_params: p,
            ca_key,
        }
    }

    pub fn leaf(&self, ip: bool, dns: &[&str], expired: bool) -> Leaf {
        let key = KeyPair::generate().unwrap();
        let mut p =
            CertificateParams::new(dns.iter().map(|s| s.to_string()).collect::<Vec<_>>()).unwrap();
        if ip {
            p.subject_alt_names
                .push(SanType::IpAddress("127.0.0.1".parse().unwrap()));
        }
        p.distinguished_name.push(DnType::CommonName, "test server");
        if expired {
            p.not_before = rcgen::date_time_ymd(2001, 1, 1);
            p.not_after = rcgen::date_time_ymd(2002, 1, 1);
        }
        let issuer = Issuer::from_params(&self.ca_params, &self.ca_key);
        let cert = p.signed_by(&key, &issuer).unwrap();
        Leaf {
            chain: vec![cert.der().clone()],
            key: key.serialize_der(),
        }
    }
}

#[allow(deprecated)]
pub fn server_config(l: &Leaf) -> Arc<rustls::ServerConfig> {
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    Arc::new(
        rustls::ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(
                l.chain.clone(),
                PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(l.key.clone())),
            )
            .unwrap(),
    )
}

pub trait Io: Read + Write + Send {}
impl<T: Read + Write + Send> Io for T {}

pub fn wrap(tcp: TcpStream, tls: &Option<Arc<rustls::ServerConfig>>) -> Box<dyn Io> {
    match tls {
        Some(cfg) => Box::new(rustls::StreamOwned::new(
            rustls::ServerConnection::new(cfg.clone()).unwrap(),
            tcp,
        )),
        None => Box::new(tcp),
    }
}

pub fn read_head(s: &mut dyn Io) -> Option<String> {
    let mut head = Vec::new();
    let mut b = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        match s.read(&mut b) {
            Ok(1) => head.push(b[0]),
            Ok(_) => return None,
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                continue
            }
            Err(_) => return None,
        }
        if head.len() > 16 * 1024 {
            return None;
        }
    }
    Some(String::from_utf8_lossy(&head).into_owned())
}

pub fn header<'a>(head: &'a str, name: &str) -> Option<&'a str> {
    head.lines().find_map(|l| {
        let (k, v) = l.split_once(':')?;
        k.trim().eq_ignore_ascii_case(name).then(|| v.trim())
    })
}

#[derive(Default)]
pub struct Site {
    pub files: Mutex<HashMap<String, Vec<u8>>>,
    pub cut_next: Mutex<HashMap<String, usize>>,
    pub redirect: Mutex<HashMap<String, String>>,
    pub no_ranges: AtomicBool,
    pub log: Mutex<Vec<(String, Option<String>)>>,
    pub handshakes_failed: AtomicUsize,
    pub sent: AtomicUsize,
    pub dir: Mutex<Option<PathBuf>>,
}

impl Site {
    pub fn requests(&self, path: &str) -> Vec<Option<String>> {
        self.log
            .lock()
            .unwrap()
            .iter()
            .filter(|(p, _)| p == path)
            .map(|(_, r)| r.clone())
            .collect()
    }
}

pub fn https_server(leaf: &Leaf, site: Arc<Site>) -> u16 {
    let cfg = Some(server_config(leaf));
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for tcp in l.incoming().flatten() {
            let cfg = cfg.clone();
            let site = site.clone();
            std::thread::spawn(move || {
                let mut s = wrap(tcp, &cfg);
                let Some(head) = read_head(&mut *s) else {
                    site.handshakes_failed.fetch_add(1, Ordering::SeqCst);
                    return;
                };
                respond(&mut *s, &head, &site);
            });
        }
    });
    port
}

pub fn respond(s: &mut dyn Io, head: &str, site: &Site) {
    let path = head
        .split_whitespace()
        .nth(1)
        .unwrap_or("/")
        .trim_start_matches('/')
        .to_string();
    let range = header(head, "range").map(str::to_string);
    site.log.lock().unwrap().push((path.clone(), range.clone()));
    if let Some(to) = site.redirect.lock().unwrap().get(&path) {
        let _ = write!(
            s,
            "HTTP/1.1 302 Found\r\nLocation: {to}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        );
        let _ = s.flush();
        return;
    }
    let from_dir = || {
        let dir = site.dir.lock().unwrap().clone()?;
        if path.split('/').any(|c| c == ".." || c.is_empty()) {
            return None;
        }
        std::fs::read(dir.join(&path)).ok()
    };
    let Some(body) = site
        .files
        .lock()
        .unwrap()
        .get(&path)
        .cloned()
        .or_else(from_dir)
    else {
        let _ = write!(
            s,
            "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        );
        let _ = s.flush();
        return;
    };
    let from = range
        .as_deref()
        .filter(|_| !site.no_ranges.load(Ordering::SeqCst))
        .and_then(|r| r.strip_prefix("bytes="))
        .and_then(|r| r.strip_suffix('-'))
        .and_then(|n| n.parse::<usize>().ok());
    let (status, part) = match from {
        Some(n) if n < body.len() => ("206 Partial Content", &body[n..]),
        Some(_) => {
            let _ = write!(
                s,
                "HTTP/1.1 416 Range Not Satisfiable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            );
            let _ = s.flush();
            return;
        }
        None => ("200 OK", &body[..]),
    };
    let mut extra = String::new();
    if let Some(n) = from.filter(|n| *n < body.len()) {
        extra = format!(
            "Content-Range: bytes {n}-{}/{}\r\n",
            body.len() - 1,
            body.len()
        );
    }
    let _ = write!(
        s,
        "HTTP/1.1 {status}\r\nContent-Length: {}\r\n{extra}Accept-Ranges: bytes\r\nConnection: close\r\n\r\n",
        part.len()
    );
    let cut = site.cut_next.lock().unwrap().remove(&path);
    let n = cut.unwrap_or(part.len()).min(part.len());
    let _ = s.write_all(&part[..n]);
    let _ = s.flush();
    site.sent.fetch_add(n, Ordering::SeqCst);
}

pub fn proxy(tls: Option<Arc<rustls::ServerConfig>>, deny: bool) -> (u16, Arc<Mutex<Vec<String>>>) {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    let log = Arc::new(Mutex::new(vec![]));
    let log2 = log.clone();
    std::thread::spawn(move || {
        for tcp in l.incoming().flatten() {
            let tls = tls.clone();
            let log = log2.clone();
            std::thread::spawn(move || {
                tcp.set_read_timeout(Some(std::time::Duration::from_millis(5)))
                    .unwrap();
                let mut c = wrap(tcp, &tls);
                let Some(head) = read_head(&mut *c) else {
                    return;
                };
                let target = head.split_whitespace().nth(1).unwrap_or("").to_string();
                log.lock().unwrap().push(target.clone());
                if deny || !head.starts_with("CONNECT ") {
                    let _ = write!(
                        c,
                        "HTTP/1.1 407 Proxy Authentication Required\r\nProxy-Authenticate: Basic realm=\"test\"\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    );
                    let _ = c.flush();
                    return;
                }
                let mut up = TcpStream::connect(&target).unwrap();
                up.set_read_timeout(Some(std::time::Duration::from_millis(5)))
                    .unwrap();
                let _ = write!(c, "HTTP/1.1 200 Connection Established\r\n\r\n");
                let _ = c.flush();
                pump(&mut *c, &mut up);
            });
        }
    });
    (port, log)
}

pub fn pump(c: &mut dyn Io, up: &mut TcpStream) {
    let idle = |e: &std::io::Error| {
        matches!(
            e.kind(),
            std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
        )
    };
    let mut buf = vec![0u8; 32 * 1024];
    let started = std::time::Instant::now();
    while started.elapsed().as_secs() < 60 {
        match c.read(&mut buf) {
            Ok(0) => return,
            Ok(n) => {
                if up.write_all(&buf[..n]).is_err() {
                    return;
                }
            }
            Err(e) if idle(&e) => {}
            Err(_) => return,
        }
        match up.read(&mut buf) {
            Ok(0) => {
                let _ = c.flush();
                return;
            }
            Ok(n) => {
                if c.write_all(&buf[..n]).and_then(|_| c.flush()).is_err() {
                    return;
                }
            }
            Err(e) if idle(&e) => {}
            Err(_) => return,
        }
    }
}
