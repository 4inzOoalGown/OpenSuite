#![allow(dead_code)]
use hickory_proto::op::{Message, MessageType, OpCode};
use hickory_proto::rr::rdata::{A, TXT};
use hickory_proto::rr::{RData, Record, RecordType};
use opennet_core::service::{Host, Wait};
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

pub struct T {
    pub dir: tempfile::TempDir,
    pub h: Host,
}

pub fn fast() -> Value {
    json!({ "rate": 10, "concurrency": 4, "host_interval_ms": 250, "timeout_ms": 1000 })
}

pub fn host_with(entries: Value, confirm: bool) -> T {
    let dir = tempfile::tempdir().unwrap();
    let mut h = Host::new(dir.path().join("data"), Wait::Foreground);
    h.trace_port = 47380;
    h.run("limits_save", &json!({ "limits": fast() })).unwrap();
    h.run(
        "scope_save",
        &json!({ "entries": entries, "confirm": confirm }),
    )
    .unwrap();
    T { dir, h }
}

pub fn host() -> T {
    host_with(json!([{ "net": "127.0.0.1", "label": "loopback" }]), true)
}

pub fn code(r: Result<Value, opennet_core::Error>) -> &'static str {
    r.unwrap_err().code
}

pub fn closed_port() -> u16 {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let p = l.local_addr().unwrap().port();
    drop(l);
    p
}

pub fn listener() -> (TcpListener, u16) {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let p = l.local_addr().unwrap().port();
    (l, p)
}

pub struct FakeDns {
    pub addr: SocketAddr,
    pub queries: Arc<AtomicUsize>,
    stop: Arc<AtomicBool>,
}

impl Drop for FakeDns {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

fn answer(req: &Message, truncate: bool) -> Vec<u8> {
    let mut m = Message::response(req.metadata.id, OpCode::Query);
    m.metadata.message_type = MessageType::Response;
    m.metadata.recursion_available = true;
    m.metadata.authoritative = true;
    m.add_queries(req.queries.clone());
    if let Some(q) = req.queries.first() {
        let name = q.name().clone();
        let n = name.to_string();
        if n == "nx.opennet.test." {
            m.metadata.response_code = hickory_proto::op::ResponseCode::NXDomain;
        } else if q.query_type() == RecordType::A {
            m.add_answer(Record::from_rdata(
                name.clone(),
                300,
                RData::A(A::new(10, 0, 0, 7)),
            ));
            if n == "big.opennet.test." {
                m.add_answer(Record::from_rdata(name, 300, RData::A(A::new(10, 0, 0, 8))));
            }
        } else if q.query_type() == RecordType::TXT {
            m.add_answer(Record::from_rdata(
                name,
                60,
                RData::TXT(TXT::try_new(std::iter::once(b"synthetic=1".to_vec())).unwrap()),
            ));
        }
    }
    if truncate {
        m.answers.clear();
        m.metadata.truncation = true;
    }
    m.to_vec().unwrap()
}

pub fn fake_dns() -> FakeDns {
    let mut last = None;
    for i in 0..200 {
        let pair = if i % 2 == 0 {
            UdpSocket::bind("127.0.0.1:0").and_then(|u| {
                let a = u.local_addr()?;
                TcpListener::bind(a).map(|t| (u, t))
            })
        } else {
            TcpListener::bind("127.0.0.1:0").and_then(|t| {
                let a = t.local_addr()?;
                UdpSocket::bind(a).map(|u| (u, t))
            })
        };
        let (u, t) = match pair {
            Ok(p) => p,
            Err(e) => {
                last = Some(e);
                continue;
            }
        };
        let addr = u.local_addr().unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let queries = Arc::new(AtomicUsize::new(0));
        u.set_read_timeout(Some(Duration::from_millis(100)))
            .unwrap();
        let (s1, q1) = (stop.clone(), queries.clone());
        std::thread::spawn(move || {
            let mut b = [0u8; 1500];
            while !s1.load(Ordering::Relaxed) {
                if let Ok((n, from)) = u.recv_from(&mut b) {
                    q1.fetch_add(1, Ordering::SeqCst);
                    let req = Message::from_vec(&b[..n]).unwrap();
                    let big = req
                        .queries
                        .first()
                        .is_some_and(|q| q.name().to_string() == "big.opennet.test.");
                    u.send_to(&answer(&req, big), from).unwrap();
                }
            }
        });
        t.set_nonblocking(true).unwrap();
        let (s2, q2) = (stop.clone(), queries.clone());
        std::thread::spawn(move || {
            while !s2.load(Ordering::Relaxed) {
                match t.accept() {
                    Ok((mut s, _)) => {
                        s.set_nonblocking(false).unwrap();
                        q2.fetch_add(1, Ordering::SeqCst);
                        let mut len = [0u8; 2];
                        s.read_exact(&mut len).unwrap();
                        let mut b = vec![0u8; u16::from_be_bytes(len) as usize];
                        s.read_exact(&mut b).unwrap();
                        let out = answer(&Message::from_vec(&b).unwrap(), false);
                        s.write_all(&(out.len() as u16).to_be_bytes()).unwrap();
                        s.write_all(&out).unwrap();
                    }
                    Err(_) => std::thread::sleep(Duration::from_millis(20)),
                }
            }
        });
        return FakeDns {
            addr,
            queries,
            stop,
        };
    }
    panic!("no port free for both UDP and TCP for the fake DNS server: {last:?}");
}

#[derive(Clone)]
pub enum V {
    Str(&'static str),
    Int(i64),
    Ticks(u32),
    Counter(u32),
    Gauge(u32),
    Oid(&'static [u32]),
}

fn tlv(tag: u8, body: &[u8]) -> Vec<u8> {
    let mut v = vec![tag];
    let n = body.len();
    if n < 128 {
        v.push(n as u8);
    } else if n < 256 {
        v.extend([0x81, n as u8]);
    } else {
        v.extend([0x82, (n >> 8) as u8, n as u8]);
    }
    v.extend_from_slice(body);
    v
}

fn int_body(i: i64) -> Vec<u8> {
    let b = i.to_be_bytes();
    let mut s = 0;
    while s < 7 && ((b[s] == 0 && b[s + 1] & 0x80 == 0) || (b[s] == 0xff && b[s + 1] & 0x80 != 0)) {
        s += 1;
    }
    b[s..].to_vec()
}

fn uint_body(u: u32) -> Vec<u8> {
    int_body(i64::from(u))
}

fn oid_body(o: &[u32]) -> Vec<u8> {
    let mut v = vec![(o[0] * 40 + o[1]) as u8];
    for &x in &o[2..] {
        let mut stack = vec![(x & 0x7f) as u8];
        let mut y = x >> 7;
        while y > 0 {
            stack.push((y & 0x7f) as u8 | 0x80);
            y >>= 7;
        }
        stack.reverse();
        v.extend(stack);
    }
    v
}

fn value(v: &V) -> Vec<u8> {
    match v {
        V::Str(s) => tlv(0x04, s.as_bytes()),
        V::Int(i) => tlv(0x02, &int_body(*i)),
        V::Ticks(t) => tlv(0x43, &uint_body(*t)),
        V::Counter(c) => tlv(0x41, &uint_body(*c)),
        V::Gauge(g) => tlv(0x42, &uint_body(*g)),
        V::Oid(o) => tlv(0x06, &oid_body(o)),
    }
}

pub fn mib() -> Vec<(Vec<u32>, V)> {
    let s = |x: &[u32]| [&[1u32, 3, 6, 1, 2, 1][..], x].concat();
    let mut m = vec![
        (
            s(&[1, 1, 0]),
            V::Str("Synthetic SNMP agent for OpenNet tests"),
        ),
        (s(&[1, 2, 0]), V::Oid(&[1, 3, 6, 1, 4, 1, 99999])),
        (s(&[1, 3, 0]), V::Ticks(8_640_123)),
        (s(&[1, 4, 0]), V::Str("lab@example.invalid")),
        (s(&[1, 5, 0]), V::Str("fake-agent")),
        (s(&[1, 6, 0]), V::Str("Test bench")),
    ];
    for (i, name, oper, inb, outb) in [
        (1u32, "lo", 1i64, 1000u32, 1000u32),
        (2, "eth0", 1, 123_456, 654_321),
        (3, "eth1", 2, 0, 0),
    ] {
        m.push((s(&[2, 2, 1, 2, i]), V::Str(name)));
        m.push((s(&[2, 2, 1, 3, i]), V::Int(if i == 1 { 24 } else { 6 })));
        m.push((s(&[2, 2, 1, 5, i]), V::Gauge(1_000_000_000)));
        m.push((s(&[2, 2, 1, 8, i]), V::Int(oper)));
        m.push((s(&[2, 2, 1, 10, i]), V::Counter(inb)));
        m.push((s(&[2, 2, 1, 16, i]), V::Counter(outb)));
    }
    m.sort_by(|a, b| a.0.cmp(&b.0));
    m
}

pub struct FakeAgent {
    pub addr: SocketAddr,
    pub requests: Arc<AtomicUsize>,
    pub sets: Arc<AtomicUsize>,
    stop: Arc<AtomicBool>,
}

impl Drop for FakeAgent {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

pub fn fake_agent(community: &'static str) -> FakeAgent {
    let u = UdpSocket::bind("127.0.0.1:0").unwrap();
    let addr = u.local_addr().unwrap();
    u.set_read_timeout(Some(Duration::from_millis(100)))
        .unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let requests = Arc::new(AtomicUsize::new(0));
    let sets = Arc::new(AtomicUsize::new(0));
    let (s1, r1, w1) = (stop.clone(), requests.clone(), sets.clone());
    let m = mib();
    std::thread::spawn(move || {
        let mut b = [0u8; 4096];
        while !s1.load(Ordering::Relaxed) {
            let Ok((n, from)) = u.recv_from(&mut b) else {
                continue;
            };
            r1.fetch_add(1, Ordering::SeqCst);
            let Ok(p) = snmp2::Pdu::from_bytes(&b[..n]) else {
                continue;
            };
            if p.community != community.as_bytes() {
                continue;
            }
            let req: Vec<Vec<u32>> = p
                .varbinds
                .clone()
                .map(|(o, _)| {
                    o.iter()
                        .map(|it| it.map(|x| x as u32).collect())
                        .unwrap_or_default()
                })
                .collect();
            let mut out: Vec<(Vec<u32>, Vec<u8>)> = Vec::new();
            match p.message_type {
                snmp2::MessageType::GetRequest => {
                    for o in req {
                        let v = m
                            .iter()
                            .find(|(k, _)| *k == o)
                            .map(|(_, v)| value(v))
                            .unwrap_or_else(|| vec![0x80, 0]);
                        out.push((o, v));
                    }
                }
                snmp2::MessageType::GetBulkRequest | snmp2::MessageType::GetNextRequest => {
                    let count = if p.message_type == snmp2::MessageType::GetNextRequest {
                        1
                    } else {
                        20
                    };
                    let mut cur = req[0].clone();
                    for _ in 0..count {
                        match m.iter().find(|(k, _)| *k > cur) {
                            Some((k, v)) => {
                                out.push((k.clone(), value(v)));
                                cur = k.clone();
                            }
                            None => {
                                out.push((cur.clone(), vec![0x82, 0]));
                                break;
                            }
                        }
                    }
                }
                snmp2::MessageType::SetRequest => {
                    w1.fetch_add(1, Ordering::SeqCst);
                    continue;
                }
                _ => continue,
            }
            let vbs: Vec<u8> = out
                .iter()
                .flat_map(|(o, v)| tlv(0x30, &[tlv(0x06, &oid_body(o)), v.clone()].concat()))
                .collect();
            let pdu = [
                tlv(0x02, &int_body(i64::from(p.req_id))),
                tlv(0x02, &[0]),
                tlv(0x02, &[0]),
                tlv(0x30, &vbs),
            ]
            .concat();
            let msg = tlv(
                0x30,
                &[
                    tlv(0x02, &[1]),
                    tlv(0x04, community.as_bytes()),
                    tlv(0xa2, &pdu),
                ]
                .concat(),
            );
            let _ = u.send_to(&msg, from);
        }
    });
    FakeAgent {
        addr,
        requests,
        sets,
        stop,
    }
}
