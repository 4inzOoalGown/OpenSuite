mod common;

use common::T;
use serde_json::json;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::Arc;

#[allow(deprecated)]
fn provider() -> Arc<rustls::crypto::CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

#[test]
fn self_signed_https_printer_is_refused() {
    let ck =
        rcgen::generate_simple_self_signed(vec!["127.0.0.1".to_string(), "localhost".to_string()])
            .unwrap();
    let cert = rustls::pki_types::CertificateDer::from(ck.cert.der().to_vec());
    let key = rustls::pki_types::PrivateKeyDer::try_from(ck.signing_key.serialize_der()).unwrap();
    let cfg = Arc::new(
        rustls::ServerConfig::builder_with_provider(provider())
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(vec![cert], key)
            .unwrap(),
    );
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    let served = std::thread::spawn(move || {
        let mut answered = 0;
        for _ in 0..2 {
            let Ok((mut tcp, _)) = l.accept() else { break };
            let mut conn = rustls::ServerConnection::new(cfg.clone()).unwrap();
            let mut tls = rustls::Stream::new(&mut conn, &mut tcp);
            let mut buf = [0u8; 1024];
            if tls.read(&mut buf).is_ok() {
                let _ = tls.write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 2\r\n\r\n{}");
                answered += 1;
            }
        }
        answered
    });
    let t = T::new();
    let e = t.err(
        "test_printer",
        json!({ "printer": { "name": "TLS", "kind": "octoprint", "url": format!("https://127.0.0.1:{port}"), "profile_id": 1, "auth": "api_key" }, "secret": "SYNTHETIC-KEY" }),
    );
    assert_eq!(e.code, "tls", "{}", e.message);
    let id = t.add(
        "TLS",
        "moonraker",
        &format!("https://127.0.0.1:{port}"),
        "none",
        None,
        None,
    );
    let v = t.ok("printers", json!({}));
    assert_eq!(v[0]["encrypted"], true);
    let p = t.ok("poll", json!({}))["printers"][0].clone();
    assert_eq!(
        (p["id"].as_i64(), p["phase"].as_str()),
        (Some(id), Some("offline"))
    );
    assert_eq!(p["problem"]["code"], "tls");
    assert_eq!(
        served.join().unwrap(),
        0,
        "no request was ever answered over the untrusted connection"
    );
}
