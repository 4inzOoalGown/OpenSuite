use chrono::{Duration, Utc};
use ed25519_dalek::SigningKey;
use openhub_core::catalog::{encode_public, generate_key};
use openhub_core::digest::sha256_hex;
use openhub_core::*;
use semver::Version;
use std::io::Write;
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

const PLAT: &str = "test-x86_64";

mod support;
use support::*;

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
                        publisher: None,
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
