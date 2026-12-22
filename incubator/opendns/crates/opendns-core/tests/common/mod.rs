#![allow(dead_code)]

use hickory_proto::op::{Edns, Message, MessageType, OpCode, Query, ResponseCode};
use hickory_proto::rr::rdata::{A, AAAA, CNAME, SOA, TXT};
use hickory_proto::rr::{Name, RData, Record, RecordType};
use opendns_core::config::{Config, Upstream, UpstreamKind};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr, UdpSocket};
use std::str::FromStr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, UdpSocket as TokioUdp};

pub fn answer(req: &Message) -> Message {
    let q = req.queries[0].clone();
    let name = q
        .name()
        .to_ascii()
        .trim_end_matches('.')
        .to_ascii_lowercase();
    let mut m = Message::new(req.metadata.id, MessageType::Response, OpCode::Query);
    m.metadata.recursion_desired = req.metadata.recursion_desired;
    m.metadata.recursion_available = true;
    m.add_query(q.clone());
    if req.edns.is_some() {
        let mut e = Edns::new();
        e.set_max_payload(1232);
        m.set_edns(e);
    }
    let qn = q.name().clone();
    match name.as_str() {
        "nx.test" => {
            m.metadata.response_code = ResponseCode::NXDomain;
            let zone = Name::from_str("test.").unwrap();
            let soa = SOA::new(zone.clone(), zone.clone(), 1, 3600, 600, 86400, 60);
            m.add_authority(Record::from_rdata(zone, 300, RData::SOA(soa)));
        }
        "cname-cloak.test" => {
            let t = Name::from_str("tracker.metrics.test.").unwrap();
            m.add_answer(Record::from_rdata(qn, 300, RData::CNAME(CNAME(t.clone()))));
            m.add_answer(Record::from_rdata(t, 300, RData::A(A::new(192, 0, 2, 99))));
        }
        "big.test" => {
            for i in 0..40 {
                let s = format!("{i:02}-{}", "x".repeat(60));
                m.add_answer(Record::from_rdata(
                    qn.clone(),
                    300,
                    RData::TXT(TXT::try_new(std::iter::once(s.into_bytes())).unwrap()),
                ));
            }
        }
        _ => match q.query_type() {
            RecordType::A => {
                m.add_answer(Record::from_rdata(qn, 300, RData::A(A::new(192, 0, 2, 1))));
            }
            RecordType::AAAA => {
                m.add_answer(Record::from_rdata(
                    qn,
                    300,
                    RData::AAAA(AAAA::from_str("2001:db8::1").unwrap()),
                ));
            }
            _ => {
                let zone = Name::from_str("test.").unwrap();
                let soa = SOA::new(zone.clone(), zone.clone(), 1, 3600, 600, 86400, 60);
                m.add_authority(Record::from_rdata(zone, 300, RData::SOA(soa)));
            }
        },
    }
    m
}

pub struct Fake {
    pub addr: SocketAddr,
    pub count: Arc<AtomicU64>,
    pub names: Arc<Mutex<Vec<String>>>,
    _rt: tokio::runtime::Runtime,
}

fn record(names: &Mutex<Vec<String>>, m: &Message) {
    if let Some(q) = m.queries.first() {
        names.lock().unwrap().push(
            q.name()
                .to_ascii()
                .trim_end_matches('.')
                .to_ascii_lowercase(),
        );
    }
}

pub fn fake_upstream() -> Fake {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .unwrap();
    let count = Arc::new(AtomicU64::new(0));
    let names = Arc::new(Mutex::new(Vec::new()));
    let (udp, tcp) = rt.block_on(async {
        let u = TokioUdp::bind("127.0.0.1:0").await.unwrap();
        let p = u.local_addr().unwrap().port();
        let t = TcpListener::bind(("127.0.0.1", p)).await.unwrap();
        (u, t)
    });
    let addr = udp.local_addr().unwrap();
    let (c, n) = (count.clone(), names.clone());
    rt.spawn(async move {
        let mut buf = vec![0u8; 4096];
        loop {
            let Ok((len, peer)) = udp.recv_from(&mut buf).await else {
                continue;
            };
            let Ok(req) = Message::from_vec(&buf[..len]) else {
                continue;
            };
            c.fetch_add(1, Ordering::SeqCst);
            record(&n, &req);
            let mut resp = answer(&req);
            let bytes = resp.to_vec().unwrap();
            if bytes.len() > 1232 {
                resp = resp.truncate();
            }
            let _ = udp.send_to(&resp.to_vec().unwrap(), peer).await;
        }
    });
    let (c, n) = (count.clone(), names.clone());
    rt.spawn(async move {
        loop {
            let Ok((mut s, _)) = tcp.accept().await else {
                continue;
            };
            let c = c.clone();
            let n = n.clone();
            tokio::spawn(async move {
                while let Ok(len) = s.read_u16().await {
                    let mut b = vec![0u8; len as usize];
                    if s.read_exact(&mut b).await.is_err() {
                        return;
                    }
                    let Ok(req) = Message::from_vec(&b) else {
                        return;
                    };
                    c.fetch_add(1, Ordering::SeqCst);
                    record(&n, &req);
                    let out = answer(&req).to_vec().unwrap();
                    let mut w = (out.len() as u16).to_be_bytes().to_vec();
                    w.extend(out);
                    if s.write_all(&w).await.is_err() {
                        return;
                    }
                }
            });
        }
    });
    Fake {
        addr,
        count,
        names,
        _rt: rt,
    }
}

pub fn config_with(upstream: SocketAddr) -> Config {
    let mut c = Config::default();
    c.listen.port = 0;
    c.upstreams = vec![Upstream {
        id: "fake".into(),
        name: "Fake upstream".into(),
        kind: UpstreamKind::Udp,
        address: upstream.to_string(),
        ..Upstream::default()
    }];
    c.limits.upstream_timeout_ms = 1500;
    c
}

pub fn query_msg(name: &str, t: RecordType, edns: Option<u16>) -> Message {
    let mut m = Message::query();
    m.metadata.recursion_desired = true;
    m.add_query(Query::query(
        Name::from_str(&format!("{name}.")).unwrap(),
        t,
    ));
    if let Some(p) = edns {
        let mut e = Edns::new();
        e.set_max_payload(p);
        m.set_edns(e);
    }
    m
}

pub fn udp_from(
    src: IpAddr,
    server: SocketAddr,
    m: &Message,
    timeout: Duration,
) -> Option<Message> {
    let s = UdpSocket::bind(SocketAddr::new(src, 0)).ok()?;
    s.set_read_timeout(Some(timeout)).unwrap();
    s.send_to(&m.to_vec().unwrap(), server).unwrap();
    let mut buf = vec![0u8; 65535];
    let (n, _) = s.recv_from(&mut buf).ok()?;
    let r = Message::from_vec(&buf[..n]).unwrap();
    assert_eq!(r.metadata.id, m.metadata.id);
    Some(r)
}

pub fn udp(server: SocketAddr, name: &str, t: RecordType) -> Message {
    udp_from(
        IpAddr::from([127, 0, 0, 1]),
        server,
        &query_msg(name, t, Some(1232)),
        Duration::from_secs(5),
    )
    .expect("answer")
}

pub fn tcp(server: SocketAddr, m: &Message) -> Message {
    use std::io::{Read, Write};
    let mut s = std::net::TcpStream::connect(server).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let b = m.to_vec().unwrap();
    let mut w = (b.len() as u16).to_be_bytes().to_vec();
    w.extend(b);
    s.write_all(&w).unwrap();
    let mut l = [0u8; 2];
    s.read_exact(&mut l).unwrap();
    let mut r = vec![0u8; u16::from_be_bytes(l) as usize];
    s.read_exact(&mut r).unwrap();
    Message::from_vec(&r).unwrap()
}

pub fn ips(m: &Message) -> Vec<String> {
    m.answers
        .iter()
        .filter_map(|r| match &r.data {
            RData::A(a) => Some(a.0.to_string()),
            RData::AAAA(a) => Some(a.0.to_string()),
            _ => None,
        })
        .collect()
}

pub fn wait_until(what: &str, timeout: Duration, mut f: impl FnMut() -> bool) {
    let end = Instant::now() + timeout;
    while !f() {
        assert!(Instant::now() < end, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

pub struct TestPki {
    pub ca: CertificateDer<'static>,
    pub cert: CertificateDer<'static>,
    pub key: Vec<u8>,
}

pub fn pki(names: &[&str]) -> TestPki {
    use rcgen::{BasicConstraints, CertificateParams, DnType, IsCa, Issuer, KeyPair};
    let ca_key = KeyPair::generate().unwrap();
    let mut cp = CertificateParams::new(Vec::<String>::new()).unwrap();
    cp.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    cp.distinguished_name
        .push(DnType::CommonName, "OpenDNS synthetic test CA");
    let ca = cp.self_signed(&ca_key).unwrap();
    let issuer = Issuer::new(cp, ca_key);
    let key = KeyPair::generate().unwrap();
    let sp =
        CertificateParams::new(names.iter().map(|s| s.to_string()).collect::<Vec<_>>()).unwrap();
    let cert = sp.signed_by(&key, &issuer).unwrap();
    TestPki {
        ca: ca.der().clone(),
        cert: cert.der().clone(),
        key: key.serialize_der(),
    }
}

pub fn acceptor(p: &TestPki, alpn: &[&[u8]]) -> tokio_rustls::TlsAcceptor {
    let mut cfg = rustls::ServerConfig::builder_with_provider(opendns_core::tls::provider())
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(
            vec![p.cert.clone()],
            PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(p.key.clone())),
        )
        .unwrap();
    cfg.alpn_protocols = alpn.iter().map(|a| a.to_vec()).collect();
    tokio_rustls::TlsAcceptor::from(Arc::new(cfg))
}

pub struct TlsServer {
    pub addr: SocketAddr,
    pub count: Arc<AtomicU64>,
    pub routes: Arc<Mutex<HashMap<String, Route>>>,
    pub requests: Arc<Mutex<Vec<String>>>,
    _rt: tokio::runtime::Runtime,
}

#[derive(Clone)]
pub struct Route {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    pub etag: Option<String>,
}

impl Route {
    pub fn ok(body: &str, etag: Option<&str>) -> Route {
        Route {
            status: 200,
            headers: Vec::new(),
            body: body.as_bytes().to_vec(),
            etag: etag.map(str::to_string),
        }
    }
}

pub fn dot_server(p: &TestPki) -> TlsServer {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .unwrap();
    let l = rt.block_on(TcpListener::bind("127.0.0.1:0")).unwrap();
    let addr = l.local_addr().unwrap();
    let acc = acceptor(p, &[b"dot"]);
    let count = Arc::new(AtomicU64::new(0));
    let c = count.clone();
    rt.spawn(async move {
        loop {
            let Ok((s, _)) = l.accept().await else {
                continue;
            };
            let acc = acc.clone();
            let c = c.clone();
            tokio::spawn(async move {
                let Ok(mut s) = acc.accept(s).await else {
                    return;
                };
                while let Ok(len) = s.read_u16().await {
                    let mut b = vec![0u8; len as usize];
                    if s.read_exact(&mut b).await.is_err() {
                        return;
                    }
                    let Ok(req) = Message::from_vec(&b) else {
                        return;
                    };
                    c.fetch_add(1, Ordering::SeqCst);
                    let out = answer(&req).to_vec().unwrap();
                    let mut w = (out.len() as u16).to_be_bytes().to_vec();
                    w.extend(out);
                    if s.write_all(&w).await.is_err() || s.flush().await.is_err() {
                        return;
                    }
                }
            });
        }
    });
    TlsServer {
        addr,
        count,
        routes: Arc::new(Mutex::new(HashMap::new())),
        requests: Arc::new(Mutex::new(Vec::new())),
        _rt: rt,
    }
}

pub fn https_server(p: &TestPki) -> TlsServer {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .unwrap();
    let l = rt.block_on(TcpListener::bind("127.0.0.1:0")).unwrap();
    let addr = l.local_addr().unwrap();
    let acc = acceptor(p, &[b"http/1.1"]);
    let count = Arc::new(AtomicU64::new(0));
    let routes: Arc<Mutex<HashMap<String, Route>>> = Arc::new(Mutex::new(HashMap::new()));
    let requests = Arc::new(Mutex::new(Vec::new()));
    let (c, r, rq) = (count.clone(), routes.clone(), requests.clone());
    rt.spawn(async move {
        loop {
            let Ok((s, _)) = l.accept().await else {
                continue;
            };
            let (acc, c, r, rq) = (acc.clone(), c.clone(), r.clone(), rq.clone());
            tokio::spawn(async move {
                let Ok(mut s) = acc.accept(s).await else {
                    return;
                };
                loop {
                    let mut head = Vec::new();
                    let mut byte = [0u8; 1];
                    while !head.ends_with(b"\r\n\r\n") {
                        match s.read(&mut byte).await {
                            Ok(1) => head.push(byte[0]),
                            _ => return,
                        }
                        if head.len() > 16384 {
                            return;
                        }
                    }
                    let text = String::from_utf8_lossy(&head).to_string();
                    let mut lines = text.split("\r\n");
                    let first = lines.next().unwrap_or("").to_string();
                    let mut hdr = HashMap::new();
                    for l in lines {
                        if let Some((k, v)) = l.split_once(':') {
                            hdr.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
                        }
                    }
                    let len: usize = hdr
                        .get("content-length")
                        .and_then(|v| v.parse().ok())
                        .unwrap_or(0);
                    let mut body = vec![0u8; len];
                    if s.read_exact(&mut body).await.is_err() {
                        return;
                    }
                    rq.lock().unwrap().push(format!(
                        "{first} inm={}",
                        hdr.get("if-none-match").cloned().unwrap_or_default()
                    ));
                    let path = first.split_whitespace().nth(1).unwrap_or("/").to_string();
                    let (status, headers, out) = if first.starts_with("POST /dns-query") {
                        c.fetch_add(1, Ordering::SeqCst);
                        match Message::from_vec(&body) {
                            Ok(req) => (
                                200,
                                vec![(
                                    "content-type".to_string(),
                                    "application/dns-message".to_string(),
                                )],
                                answer(&req).to_vec().unwrap(),
                            ),
                            Err(_) => (400, vec![], b"bad".to_vec()),
                        }
                    } else {
                        let route = r.lock().unwrap().get(&path).cloned();
                        match route {
                            Some(rt) => {
                                if rt.etag.is_some() && hdr.get("if-none-match") == rt.etag.as_ref()
                                {
                                    (304, vec![], Vec::new())
                                } else {
                                    let mut h = rt.headers.clone();
                                    h.push(("content-type".into(), "text/plain".into()));
                                    if let Some(e) = &rt.etag {
                                        h.push(("etag".into(), e.clone()));
                                    }
                                    (rt.status, h, rt.body.clone())
                                }
                            }
                            None => (404, vec![], b"not found".to_vec()),
                        }
                    };
                    let mut resp =
                        format!("HTTP/1.1 {status} X\r\ncontent-length: {}\r\n", out.len());
                    for (k, v) in headers {
                        resp.push_str(&format!("{k}: {v}\r\n"));
                    }
                    resp.push_str("\r\n");
                    let mut w = resp.into_bytes();
                    w.extend(out);
                    if s.write_all(&w).await.is_err() || s.flush().await.is_err() {
                        return;
                    }
                }
            });
        }
    });
    TlsServer {
        addr,
        count,
        routes,
        requests,
        _rt: rt,
    }
}
