use anyhow::{Context, Result};
use rcgen::{BasicConstraints, CertificateParams, DnType, IsCa, Issuer, KeyPair, SanType};
use rustls::pki_types::{PrivateKeyDer, PrivatePkcs8KeyDer};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[allow(deprecated)]
fn tls(state: &Path) -> Result<Arc<rustls::ServerConfig>> {
    std::fs::create_dir_all(state)?;
    let key_file = state.join("ca-key.pem");
    let ca_key = match std::fs::read_to_string(&key_file) {
        Ok(pem) => KeyPair::from_pem(&pem)?,
        Err(_) => {
            let k = KeyPair::generate()?;
            std::fs::write(&key_file, k.serialize_pem())?;
            k
        }
    };
    let mut ca = CertificateParams::new(Vec::<String>::new())?;
    ca.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    ca.distinguished_name
        .push(DnType::CommonName, "OpenHub throw-away test CA");
    let ca_out = state.join("ca.pem");
    if !ca_out.exists() {
        let ca_cert = ca.self_signed(&ca_key)?;
        std::fs::write(&ca_out, ca_cert.pem())
            .with_context(|| format!("writing {}", ca_out.display()))?;
    }
    let key = KeyPair::generate()?;
    let mut leaf = CertificateParams::new(vec!["localhost".to_string()])?;
    leaf.subject_alt_names
        .push(SanType::IpAddress("127.0.0.1".parse()?));
    leaf.distinguished_name
        .push(DnType::CommonName, "OpenHub test server");
    let issuer = Issuer::from_params(&ca, &ca_key);
    let cert = leaf.signed_by(&key, &issuer)?;
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    Ok(Arc::new(
        rustls::ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()?
            .with_no_client_auth()
            .with_single_cert(
                vec![cert.der().clone()],
                PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key.serialize_der())),
            )?,
    ))
}

fn head(s: &mut impl Read) -> Option<String> {
    let mut h = Vec::new();
    let mut b = [0u8; 1];
    while !h.ends_with(b"\r\n\r\n") {
        if s.read(&mut b).ok()? != 1 || h.len() > 16 * 1024 {
            return None;
        }
        h.push(b[0]);
    }
    Some(String::from_utf8_lossy(&h).into_owned())
}

fn serve_one(tcp: TcpStream, cfg: Arc<rustls::ServerConfig>, dir: &Path) {
    let Ok(conn) = rustls::ServerConnection::new(cfg) else {
        return;
    };
    let mut s = rustls::StreamOwned::new(conn, tcp);
    let Some(h) = head(&mut s) else {
        return;
    };
    let mut parts = h.split_whitespace();
    let method = parts.next().unwrap_or("");
    let path = parts
        .next()
        .unwrap_or("/")
        .split(['?', '#'])
        .next()
        .unwrap_or("")
        .trim_start_matches('/')
        .to_string();
    let safe = !path.is_empty()
        && path
            .split('/')
            .all(|c| !c.is_empty() && c != ".." && c != "." && !c.contains('\\'));
    let body = (method == "GET" && safe)
        .then(|| std::fs::read(dir.join(&path)).ok())
        .flatten();
    let _ = match body {
        Some(b) => write!(
            s,
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nContent-Type: application/octet-stream\r\nConnection: close\r\n\r\n",
            b.len()
        )
        .and_then(|_| s.write_all(&b)),
        None => write!(
            s,
            "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        ),
    };
    let _ = s.flush();
    s.conn.send_close_notify();
    let _ = s.flush();
}

pub fn serve(dir: PathBuf, state: PathBuf, port: u16) -> Result<()> {
    let cfg = tls(&state)?;
    let l = TcpListener::bind(("127.0.0.1", port)).context("binding 127.0.0.1")?;
    let port = l.local_addr()?.port();
    println!("https://127.0.0.1:{port}");
    std::io::stdout().flush()?;
    for tcp in l.incoming().flatten() {
        let cfg = cfg.clone();
        let dir = dir.clone();
        std::thread::spawn(move || serve_one(tcp, cfg, &dir));
    }
    Ok(())
}
