use chrono::{Duration, Utc};
use ed25519_dalek::SigningKey;
use openhub_core::catalog::{encode_public, generate_key};
use openhub_core::digest::sha256_hex;
use openhub_core::*;
use rcgen::{BasicConstraints, CertificateParams, DnType, IsCa, Issuer, KeyPair, SanType};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use semver::Version;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

const PLAT: &str = "test-x86_64";

struct Pki {
    ca_pem: String,
    ca_params: CertificateParams,
    ca_key: KeyPair,
}

struct Leaf {
    chain: Vec<CertificateDer<'static>>,
    key: Vec<u8>,
}

impl Pki {
    fn new(name: &str) -> Pki {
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

    fn leaf(&self, ip: bool, dns: &[&str], expired: bool) -> Leaf {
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
fn server_config(l: &Leaf) -> Arc<rustls::ServerConfig> {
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

trait Io: Read + Write + Send {}
impl<T: Read + Write + Send> Io for T {}

fn wrap(tcp: TcpStream, tls: &Option<Arc<rustls::ServerConfig>>) -> Box<dyn Io> {
    match tls {
        Some(cfg) => Box::new(rustls::StreamOwned::new(
            rustls::ServerConnection::new(cfg.clone()).unwrap(),
            tcp,
        )),
        None => Box::new(tcp),
    }
}

fn read_head(s: &mut dyn Io) -> Option<String> {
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

fn header<'a>(head: &'a str, name: &str) -> Option<&'a str> {
    head.lines().find_map(|l| {
        let (k, v) = l.split_once(':')?;
        k.trim().eq_ignore_ascii_case(name).then(|| v.trim())
    })
}

#[derive(Default)]
struct Site {
    files: Mutex<HashMap<String, Vec<u8>>>,
    cut_next: Mutex<HashMap<String, usize>>,
    redirect: Mutex<HashMap<String, String>>,
    no_ranges: AtomicBool,
    log: Mutex<Vec<(String, Option<String>)>>,
    handshakes_failed: AtomicUsize,
    sent: AtomicUsize,
}

impl Site {
    fn requests(&self, path: &str) -> Vec<Option<String>> {
        self.log
            .lock()
            .unwrap()
            .iter()
            .filter(|(p, _)| p == path)
            .map(|(_, r)| r.clone())
            .collect()
    }
}

fn https_server(leaf: &Leaf, site: Arc<Site>) -> u16 {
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

fn respond(s: &mut dyn Io, head: &str, site: &Site) {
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
    let Some(body) = site.files.lock().unwrap().get(&path).cloned() else {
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

fn proxy(tls: Option<Arc<rustls::ServerConfig>>, deny: bool) -> (u16, Arc<Mutex<Vec<String>>>) {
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

fn pump(c: &mut dyn Io, up: &mut TcpStream) {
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

fn zip_bytes(seed: &str, filler: usize) -> Vec<u8> {
    let mut buf = std::io::Cursor::new(Vec::new());
    {
        let mut w = zip::ZipWriter::new(&mut buf);
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        w.start_file("bin/app.sh", opts).unwrap();
        w.write_all(format!("#!/bin/sh\necho {seed}\n").as_bytes())
            .unwrap();
        w.start_file("data.bin", opts).unwrap();
        let data: Vec<u8> = (0..filler).map(|i| (i * 31 % 251) as u8).collect();
        w.write_all(&data).unwrap();
        w.finish().unwrap();
    }
    buf.into_inner()
}

struct Env {
    dir: tempfile::TempDir,
    key: SigningKey,
    site: Arc<Site>,
    pki: Pki,
    port: u16,
    zip: Vec<u8>,
}

impl Env {
    fn new() -> Env {
        Env::with_leaf(|p| p.leaf(true, &[], false))
    }

    fn with_leaf(make: impl Fn(&Pki) -> Leaf) -> Env {
        let pki = Pki::new("OpenHub disposable test CA");
        let site = Arc::new(Site::default());
        let port = https_server(&make(&pki), site.clone());
        let key = generate_key();
        let zip = zip_bytes("1.0.0", 3 * 1024 * 1024);
        let cat = Catalog {
            schema: 1,
            sequence: 1,
            issued: Utc::now() - Duration::hours(1),
            expires: Utc::now() + Duration::days(30),
            apps: vec![App {
                id: "demo".into(),
                name: "Demo".into(),
                category: "system".into(),
                summary: "test".into(),
                homepage: String::new(),
                license: "Apache-2.0".into(),
                releases: vec![Release {
                    version: Version::new(1, 0, 0),
                    channel: Channel::Stable,
                    published: Utc::now(),
                    notes: String::new(),
                    artifacts: vec![Artifact {
                        platform: PLAT.into(),
                        kind: ArtifactKind::Zip,
                        url: "demo-1.0.0.zip".into(),
                        size: zip.len() as u64,
                        sha256: sha256_hex(&zip),
                        entry: Some("bin/app.sh".into()),
                    }],
                }],
            }],
        };
        let signed = cat.sign(&[&key]).unwrap();
        {
            let mut f = site.files.lock().unwrap();
            f.insert("catalog.json".into(), serde_json::to_vec(&signed).unwrap());
            f.insert("demo-1.0.0.zip".into(), zip.clone());
        }
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("ca.pem"), &pki.ca_pem).unwrap();
        Env {
            dir,
            key,
            site,
            pki,
            port,
            zip,
        }
    }

    fn url(&self) -> String {
        format!("https://127.0.0.1:{}/catalog.json", self.port)
    }

    fn root(&self) -> PathBuf {
        self.dir.path().join("hub")
    }

    fn hub(&self, net: Network) -> Hub {
        let root = self.root();
        if root.exists() {
            let mut h = Hub::open(&root).unwrap();
            h.update_config("test", |c| {
                c.network = net;
                Ok(())
            })
            .unwrap();
            return h;
        }
        Hub::init(
            &root,
            Config {
                platform: PLAT.into(),
                network: net,
                ..Config::new(
                    vec![self.url()],
                    vec![encode_public(&self.key.verifying_key())],
                    1,
                    Channel::Stable,
                )
            },
        )
        .unwrap()
    }

    fn net(&self) -> Network {
        Network {
            proxy: "off".into(),
            ca_file: Some(self.dir.path().join("ca.pem")),
            attempts: 1,
            ..Network::default()
        }
    }

    fn install(&self, hub: &mut Hub) -> Result<Outcome> {
        hub.refresh(Utc::now())?;
        let v = hub.catalog(Utc::now())?;
        let plan = hub.plan(&v.catalog, "demo", None)?;
        hub.execute(&plan, &v, &AtomicBool::new(false), |_, _| {})
    }

    fn partials(&self) -> Vec<(String, u64)> {
        std::fs::read_dir(self.root().join("staging"))
            .map(|d| {
                d.flatten()
                    .map(|e| {
                        (
                            e.file_name().to_string_lossy().into_owned(),
                            e.metadata().unwrap().len(),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default()
    }
}

fn installed(out: Outcome) -> PathBuf {
    match out {
        Outcome::Installed { path, .. } => path,
        o => panic!("{o:?}"),
    }
}

fn network_error(e: Error) -> String {
    match e {
        Error::Network(m) => m,
        other => panic!("expected a network error, got {other:?}"),
    }
}

#[test]
fn installs_over_https_with_a_private_ca() {
    let env = Env::new();
    let mut hub = env.hub(env.net());
    let path = installed(env.install(&mut hub).unwrap());
    assert_eq!(
        std::fs::read(path.join("data.bin")).unwrap().len(),
        3 * 1024 * 1024
    );
    assert_eq!(env.site.requests("demo-1.0.0.zip"), vec![None]);
    assert!(env.partials().is_empty());
}

#[test]
fn a_server_certificate_from_an_unknown_ca_is_rejected() {
    let env = Env::new();
    let mut hub = env.hub(Network {
        ca_file: None,
        ..env.net()
    });
    let msg = network_error(hub.refresh(Utc::now()).unwrap_err());
    eprintln!("message: {msg}");
    assert!(msg.contains("certificate of 127.0.0.1:"), "{msg}");
    assert!(
        msg.contains("UnknownIssuer") || msg.contains("unknown issuer"),
        "{msg}"
    );
    assert!(
        env.site.log.lock().unwrap().is_empty(),
        "no request was sent"
    );
    assert!(!env.root().join("catalog.json").exists());
}

#[test]
fn the_system_store_does_not_trust_the_test_ca_either() {
    let env = Env::new();
    let mut hub = env.hub(Network {
        ca_file: None,
        roots: Roots::System,
        ..env.net()
    });
    let msg = network_error(hub.refresh(Utc::now()).unwrap_err());
    eprintln!("message: {msg}");
    assert!(msg.contains("rejected"), "{msg}");
    assert!(env.site.log.lock().unwrap().is_empty());
}

#[test]
fn another_private_ca_is_not_trusted() {
    let env = Env::new();
    let other = Pki::new("some other CA");
    std::fs::write(env.dir.path().join("other.pem"), other.ca_pem).unwrap();
    let mut hub = env.hub(Network {
        ca_file: Some(env.dir.path().join("other.pem")),
        ..env.net()
    });
    let msg = network_error(hub.refresh(Utc::now()).unwrap_err());
    eprintln!("message: {msg}");
    assert!(msg.contains("rejected"), "{msg}");
}

#[test]
fn a_certificate_for_another_host_is_rejected() {
    let env = Env::with_leaf(|p| p.leaf(false, &["updates.example.org"], false));
    let mut hub = env.hub(env.net());
    let msg = network_error(hub.refresh(Utc::now()).unwrap_err());
    eprintln!("message: {msg}");
    assert!(
        msg.contains("rejected") && msg.contains("not valid for name"),
        "{msg}"
    );
    assert!(env.site.log.lock().unwrap().is_empty());
}

#[test]
fn an_expired_certificate_is_rejected() {
    let env = Env::with_leaf(|p| p.leaf(true, &[], true));
    let mut hub = env.hub(env.net());
    let msg = network_error(hub.refresh(Utc::now()).unwrap_err());
    eprintln!("message: {msg}");
    assert!(msg.contains("rejected") && msg.contains("expired"), "{msg}");
}

#[test]
fn a_redirect_to_plain_http_is_refused() {
    let env = Env::new();
    env.site.redirect.lock().unwrap().insert(
        "catalog.json".into(),
        format!("http://127.0.0.1:{}/catalog.json", env.port),
    );
    let mut hub = env.hub(env.net());
    let e = hub.refresh(Utc::now()).unwrap_err();
    let msg = network_error(e);
    eprintln!("message: {msg}");
    assert!(msg.contains("non-https"), "{msg}");
}

#[test]
fn a_missing_file_names_the_status() {
    let env = Env::new();
    env.site.files.lock().unwrap().remove("demo-1.0.0.zip");
    let mut hub = env.hub(env.net());
    let msg = network_error(env.install(&mut hub).unwrap_err());
    eprintln!("message: {msg}");
    assert!(
        msg.contains("HTTP 404") && msg.contains("demo-1.0.0.zip"),
        "{msg}"
    );
    assert!(hub.state.installed.is_empty());
}

#[test]
fn an_interrupted_download_resumes_with_a_range_request() {
    let env = Env::new();
    env.site
        .cut_next
        .lock()
        .unwrap()
        .insert("demo-1.0.0.zip".into(), 1_000_000);
    let mut hub = env.hub(Network {
        attempts: 2,
        ..env.net()
    });
    installed(env.install(&mut hub).unwrap());
    let reqs = env.site.requests("demo-1.0.0.zip");
    assert_eq!(reqs.len(), 2, "{reqs:?}");
    assert_eq!(reqs[0], None);
    let from: usize = reqs[1]
        .as_deref()
        .and_then(|r| r.strip_prefix("bytes="))
        .and_then(|r| r.strip_suffix('-'))
        .unwrap()
        .parse()
        .unwrap();
    assert!(from > 0 && from <= 1_000_000, "{from}");
    let total = env.site.sent.load(Ordering::SeqCst);
    let catalog = env.site.files.lock().unwrap()["catalog.json"].len();
    assert!(
        total < env.zip.len() + 1_000_000 + catalog,
        "the first part was not downloaded twice: {total}"
    );
    assert!(env.partials().is_empty());
}

#[test]
fn a_partial_download_survives_a_failed_run_and_is_resumed_later() {
    let env = Env::new();
    env.site
        .cut_next
        .lock()
        .unwrap()
        .insert("demo-1.0.0.zip".into(), 2_000_000);
    let mut hub = env.hub(env.net());
    let e = env.install(&mut hub).unwrap_err();
    assert!(matches!(e, Error::Io(_) | Error::Network(_)), "{e:?}");
    let parts = env.partials();
    assert_eq!(parts.len(), 1, "{parts:?}");
    assert!(parts[0].1 > 0 && parts[0].1 <= 2_000_000, "{parts:?}");
    assert!(hub.state.installed.is_empty());

    let mut hub = env.hub(env.net());
    installed(env.install(&mut hub).unwrap());
    let reqs = env.site.requests("demo-1.0.0.zip");
    assert_eq!(
        reqs.last().unwrap().as_deref(),
        Some(format!("bytes={}-", parts[0].1).as_str())
    );
    assert!(env.partials().is_empty());
}

#[test]
fn a_server_without_ranges_restarts_from_zero() {
    let env = Env::new();
    env.site.no_ranges.store(true, Ordering::SeqCst);
    env.site
        .cut_next
        .lock()
        .unwrap()
        .insert("demo-1.0.0.zip".into(), 500_000);
    let mut hub = env.hub(Network {
        attempts: 2,
        ..env.net()
    });
    let path = installed(env.install(&mut hub).unwrap());
    assert!(path.join("bin/app.sh").is_file());
    assert_eq!(env.site.requests("demo-1.0.0.zip").len(), 2);
}

#[test]
fn a_corrupted_partial_is_discarded_and_downloaded_again() {
    let env = Env::new();
    let mut hub = env.hub(Network {
        attempts: 2,
        ..env.net()
    });
    hub.refresh(Utc::now()).unwrap();
    let staging = env.root().join("staging");
    std::fs::create_dir_all(&staging).unwrap();
    let sha = sha256_hex(&env.zip);
    let part = staging.join(format!("demo-1.0.0-{}.part", &sha[..16]));
    std::fs::write(&part, vec![0xAAu8; 700_000]).unwrap();
    installed(env.install(&mut hub).unwrap());
    let reqs = env.site.requests("demo-1.0.0.zip");
    assert_eq!(reqs, vec![Some("bytes=700000-".to_string()), None]);
    assert!(env.partials().is_empty());
}

#[test]
fn installs_through_an_http_connect_proxy() {
    let env = Env::new();
    let (pport, log) = proxy(None, false);
    let mut hub = env.hub(Network {
        proxy: format!("http://127.0.0.1:{pport}"),
        ..env.net()
    });
    installed(env.install(&mut hub).unwrap());
    let seen = log.lock().unwrap().clone();
    assert!(!seen.is_empty());
    assert!(
        seen.iter().all(|t| *t == format!("127.0.0.1:{}", env.port)),
        "{seen:?}"
    );
}

#[test]
fn installs_through_an_https_proxy() {
    let env = Env::new();
    let proxy_leaf = env.pki.leaf(true, &[], false);
    let (pport, log) = proxy(Some(server_config(&proxy_leaf)), false);
    let mut hub = env.hub(Network {
        proxy: format!("https://127.0.0.1:{pport}"),
        ..env.net()
    });
    installed(env.install(&mut hub).unwrap());
    assert!(!log.lock().unwrap().is_empty());
}

#[test]
fn a_proxy_that_asks_for_credentials_is_reported() {
    let env = Env::new();
    let (pport, _log) = proxy(None, true);
    let mut hub = env.hub(Network {
        proxy: format!("http://127.0.0.1:{pport}"),
        ..env.net()
    });
    let msg = network_error(hub.refresh(Utc::now()).unwrap_err());
    eprintln!("message: {msg}");
    assert!(
        msg.contains("asks for a user name and password (HTTP 407)"),
        "{msg}"
    );
    assert!(env.site.log.lock().unwrap().is_empty());
}

#[test]
fn an_unreachable_proxy_is_named_in_the_error() {
    let env = Env::new();
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    drop(l);
    let mut hub = env.hub(Network {
        proxy: format!("http://127.0.0.1:{port}"),
        ..env.net()
    });
    let msg = network_error(hub.refresh(Utc::now()).unwrap_err());
    eprintln!("message: {msg}");
    assert!(
        msg.contains(&format!("proxy http://127.0.0.1:{port}")),
        "{msg}"
    );
}

#[test]
fn settings_refuse_bad_proxies_and_missing_ca_files() {
    let bad = Network {
        proxy: "ftp://proxy".into(),
        ..Network::default()
    };
    assert!(bad.validate().is_err());
    let missing = Network {
        ca_file: Some("/no/such/ca.pem".into()),
        ..Network::default()
    };
    assert!(missing.validate().is_err());
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("x.pem"), "not a certificate").unwrap();
    let empty = Network {
        ca_file: Some(dir.path().join("x.pem")),
        ..Network::default()
    };
    assert!(empty.validate().is_err());
    assert!(Source::parse("http://example.org/catalog.json").is_err());
}
