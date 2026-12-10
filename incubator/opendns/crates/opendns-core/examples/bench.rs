use hickory_proto::op::{Message, MessageType, OpCode};
use hickory_proto::rr::rdata::A;
use hickory_proto::rr::{RData, Record, RecordType};
use opendns_core::config::{Config, LogMode, Upstream, UpstreamKind};
use opendns_core::engine::client_query;
use opendns_core::server::{Options, ServerHandle};
use std::net::{SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

fn fake_upstream() -> SocketAddr {
    let s = UdpSocket::bind("127.0.0.1:0").unwrap();
    let a = s.local_addr().unwrap();
    std::thread::spawn(move || {
        let mut b = [0u8; 4096];
        loop {
            let Ok((n, p)) = s.recv_from(&mut b) else {
                continue;
            };
            let Ok(req) = Message::from_vec(&b[..n]) else {
                continue;
            };
            let q = req.queries[0].clone();
            let mut m = Message::new(req.metadata.id, MessageType::Response, OpCode::Query);
            m.metadata.recursion_desired = true;
            m.metadata.recursion_available = true;
            m.add_query(q.clone());
            if q.query_type() == RecordType::A {
                m.add_answer(Record::from_rdata(
                    q.name().clone(),
                    3600,
                    RData::A(A::new(192, 0, 2, 1)),
                ));
            }
            let _ = s.send_to(&m.to_vec().unwrap(), p);
        }
    });
    a
}

fn arg(name: &str, default: &str) -> String {
    let args: Vec<String> = std::env::args().collect();
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1).cloned())
        .unwrap_or_else(|| default.to_string())
}

fn ask(s: &UdpSocket, q: &[u8], buf: &mut [u8]) -> usize {
    s.send(q).unwrap();
    s.recv(buf).expect("answer within the timeout")
}

fn latency(server: SocketAddr, q: &[u8], n: usize) -> Vec<f64> {
    let s = UdpSocket::bind("127.0.0.1:0").unwrap();
    s.connect(server).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
    let mut buf = [0u8; 4096];
    for _ in 0..200 {
        ask(&s, q, &mut buf);
    }
    let mut out = Vec::with_capacity(n);
    for _ in 0..n {
        let t = Instant::now();
        ask(&s, q, &mut buf);
        out.push(t.elapsed().as_secs_f64() * 1e6);
    }
    out.sort_by(|a, b| a.partial_cmp(b).unwrap());
    out
}

fn throughput(server: SocketAddr, q: &[u8], clients: usize, secs: f64) -> f64 {
    let stop = Arc::new(AtomicBool::new(false));
    let count = Arc::new(AtomicU64::new(0));
    let threads: Vec<_> = (0..clients)
        .map(|_| {
            let (stop, count, q) = (stop.clone(), count.clone(), q.to_vec());
            std::thread::spawn(move || {
                let s = UdpSocket::bind("127.0.0.1:0").unwrap();
                s.connect(server).unwrap();
                s.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
                let mut buf = [0u8; 4096];
                let mut n = 0;
                while !stop.load(Ordering::Relaxed) {
                    ask(&s, &q, &mut buf);
                    n += 1;
                }
                count.fetch_add(n, Ordering::Relaxed);
            })
        })
        .collect();
    let t = Instant::now();
    std::thread::sleep(Duration::from_secs_f64(secs));
    stop.store(true, Ordering::Relaxed);
    for h in threads {
        h.join().unwrap();
    }
    count.load(Ordering::Relaxed) as f64 / t.elapsed().as_secs_f64()
}

fn pct(v: &[f64], p: f64) -> f64 {
    v[((v.len() as f64 - 1.0) * p).round() as usize]
}

fn main() {
    let n: usize = arg("--queries", "20000").parse().unwrap();
    let secs: f64 = arg("--seconds", "5").parse().unwrap();
    let log = match arg("--log", "anonymised").as_str() {
        "off" => LogMode::Off,
        "full" => LogMode::Full,
        _ => LogMode::Anonymised,
    };
    let dir = tempfile::tempdir().unwrap();
    let mut c = Config::default();
    c.listen.port = 0;
    c.upstreams = vec![Upstream {
        id: "bench".into(),
        name: "Local bench upstream".into(),
        kind: UpstreamKind::Udp,
        address: fake_upstream().to_string(),
        ..Upstream::default()
    }];
    c.limits.rate_qps = 0;
    c.privacy.log_mode = log;
    c.rules.block = vec!["blocked.bench.test".into()];
    let h = ServerHandle::start_with(dir.path(), c, Options::default()).unwrap();
    let server = h.udp_addr;
    println!(
        "opendns {} bench: server {server}, log mode {log:?}, rate limit off, 2 tokio workers",
        opendns_core::VERSION
    );
    println!(
        "cpus available: {}",
        std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(0)
    );
    for (label, name) in [
        ("cache hit", "cached.bench.test"),
        ("blocked", "blocked.bench.test"),
    ] {
        let q = client_query(name, RecordType::A, None)
            .unwrap()
            .to_vec()
            .unwrap();
        let v = latency(server, &q, n);
        let mean = v.iter().sum::<f64>() / v.len() as f64;
        println!(
            "{label:9} latency  n={n} mean={mean:.1}us p50={:.1}us p90={:.1}us p99={:.1}us max={:.1}us",
            pct(&v, 0.5),
            pct(&v, 0.9),
            pct(&v, 0.99),
            v[v.len() - 1]
        );
        for clients in [1, 4, 16] {
            let qps = throughput(server, &q, clients, secs);
            println!("{label:9} throughput clients={clients:2} seconds={secs} qps={qps:.0}");
        }
    }
    let st = h.status();
    println!(
        "counters: total={} cached={} blocked={} forwarded={} rate_limited={}",
        st["counters"]["total"],
        st["counters"]["cached"],
        st["counters"]["blocked"],
        st["counters"]["forwarded"],
        st["counters"]["rate_limited"]
    );
    h.stop();
}
