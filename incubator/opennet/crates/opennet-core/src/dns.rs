use crate::limits::Limiter;
use crate::{now_ms, Error, Result};
use hickory_proto::op::{Message, Query};
use hickory_proto::rr::{Name, Record, RecordType};
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::net::{IpAddr, SocketAddr, TcpStream, ToSocketAddrs, UdpSocket};
use std::str::FromStr;
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const TYPES: &[&str] = &[
    "A", "AAAA", "CNAME", "MX", "NS", "PTR", "SOA", "TXT", "SRV", "CAA",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Answer {
    pub name: String,
    pub rtype: String,
    pub ttl: u32,
    pub data: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DnsResult {
    pub at: i64,
    pub server: String,
    pub name: String,
    pub rtype: String,
    pub rcode: String,
    pub transport: String,
    pub authoritative: bool,
    pub recursion_available: bool,
    pub truncated: bool,
    pub answers: Vec<Answer>,
    pub authority: Vec<Answer>,
    pub rtt_ms: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct SystemLookup {
    pub at: i64,
    pub name: String,
    pub addresses: Vec<String>,
    pub rtt_ms: f64,
    pub error: Option<String>,
}

fn ms(d: Duration) -> f64 {
    (d.as_secs_f64() * 1_000_000.0).round() / 1000.0
}

pub fn query_name(name: &str, rtype: RecordType) -> Result<Name> {
    let n = name.trim();
    if rtype == RecordType::PTR {
        if let Ok(ip) = IpAddr::from_str(n) {
            return Ok(Name::from(ip));
        }
    }
    let fq = if n.ends_with('.') {
        n.to_string()
    } else {
        format!("{n}.")
    };
    if n.is_empty() || n.len() > 253 {
        return Err(
            Error::new("bad_name", format!("{name} is not a valid DNS name")).with("name", name),
        );
    }
    Name::from_utf8(&fq)
        .map_err(|e| Error::new("bad_name", format!("{name}: {e}")).with("name", name))
}

pub fn record_type(s: &str) -> Result<RecordType> {
    let up = s.trim().to_ascii_uppercase();
    if !TYPES.contains(&up.as_str()) {
        return Err(
            Error::new("bad_rtype", format!("unsupported record type {s}")).with("rtype", s),
        );
    }
    RecordType::from_str(&up).map_err(|_| {
        Error::new("bad_rtype", format!("unsupported record type {s}")).with("rtype", s)
    })
}

fn answer(r: &Record) -> Answer {
    Answer {
        name: r.name.to_string(),
        rtype: r.record_type().to_string(),
        ttl: r.ttl,
        data: r.data.to_string(),
    }
}

fn io_err(server: SocketAddr, e: std::io::Error) -> Error {
    let code = match e.kind() {
        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut => "dns_timeout",
        _ => "dns_io",
    };
    Error::new(code, format!("{server}: {e}"))
        .with("server", server.to_string())
        .with("detail", e.to_string())
}

fn udp(server: SocketAddr, req: &[u8], id: u16, timeout: Duration) -> std::io::Result<Vec<u8>> {
    let bind = if server.is_ipv4() {
        "0.0.0.0:0"
    } else {
        "[::]:0"
    };
    let s = UdpSocket::bind(bind)?;
    s.connect(server)?;
    s.send(req)?;
    let start = Instant::now();
    let mut buf = vec![0u8; 4096];
    loop {
        let left = timeout
            .checked_sub(start.elapsed())
            .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::TimedOut, "no answer"))?;
        s.set_read_timeout(Some(left.max(Duration::from_millis(1))))?;
        let n = s.recv(&mut buf)?;
        if n >= 2 && u16::from_be_bytes([buf[0], buf[1]]) == id {
            buf.truncate(n);
            return Ok(buf);
        }
    }
}

fn tcp(server: SocketAddr, req: &[u8], timeout: Duration) -> std::io::Result<Vec<u8>> {
    let mut s = TcpStream::connect_timeout(&server, timeout)?;
    s.set_read_timeout(Some(timeout))?;
    s.set_write_timeout(Some(timeout))?;
    let mut out = (req.len() as u16).to_be_bytes().to_vec();
    out.extend_from_slice(req);
    s.write_all(&out)?;
    let mut len = [0u8; 2];
    s.read_exact(&mut len)?;
    let mut buf = vec![0u8; usize::from(u16::from_be_bytes(len))];
    s.read_exact(&mut buf)?;
    Ok(buf)
}

pub fn query(
    lim: &Arc<Limiter>,
    server: SocketAddr,
    name: &str,
    rtype: &str,
    timeout: Duration,
) -> Result<DnsResult> {
    let rt = record_type(rtype)?;
    let qn = query_name(name, rt)?;
    let mut msg = Message::query();
    msg.metadata.recursion_desired = true;
    msg.add_query(Query::query(qn.clone(), rt));
    let id = msg.metadata.id;
    let req = msg
        .to_vec()
        .map_err(|e| Error::new("bad_name", e.to_string()).with("name", name))?;
    let at = now_ms();
    let start;
    let mut transport = "udp";
    let raw = {
        let _p = lim.acquire(server.ip(), "dns");
        start = Instant::now();
        udp(server, &req, id, timeout).map_err(|e| io_err(server, e))?
    };
    let mut el = start.elapsed();
    let mut resp = Message::from_vec(&raw).map_err(|e| {
        Error::new("dns_bad_response", e.to_string()).with("server", server.to_string())
    })?;
    if resp.metadata.truncation {
        let _p = lim.acquire(server.ip(), "dns");
        let t = Instant::now();
        if let Ok(raw) = tcp(server, &req, timeout) {
            if let Ok(m) = Message::from_vec(&raw) {
                if m.metadata.id == id {
                    resp = m;
                    transport = "tcp";
                    el = t.elapsed();
                }
            }
        }
    }
    Ok(DnsResult {
        at,
        server: server.to_string(),
        name: qn.to_string(),
        rtype: rt.to_string(),
        rcode: rcode_name(u16::from(resp.metadata.response_code)),
        transport: transport.into(),
        authoritative: resp.metadata.authoritative,
        recursion_available: resp.metadata.recursion_available,
        truncated: resp.metadata.truncation,
        answers: resp.answers.iter().map(answer).collect(),
        authority: resp.authorities.iter().map(answer).collect(),
        rtt_ms: ms(el),
    })
}

pub fn system_lookup(lim: &Arc<Limiter>, name: &str) -> Result<SystemLookup> {
    let n = name.trim().trim_end_matches('.');
    if !crate::probe::valid_host(n) {
        return Err(
            Error::new("bad_name", format!("{name} is not a valid host name")).with("name", name),
        );
    }
    let _p = lim.acquire(IpAddr::from([0u8, 0, 0, 0]), "resolve");
    let at = now_ms();
    let start = Instant::now();
    let r = (n, 0u16).to_socket_addrs();
    let el = start.elapsed();
    let (addresses, error) = match r {
        Ok(it) => {
            let mut v: Vec<String> = Vec::new();
            for a in it {
                let s = crate::scope::canonical(a.ip()).to_string();
                if !v.contains(&s) {
                    v.push(s);
                }
            }
            (v, None)
        }
        Err(e) => (vec![], Some(e.to_string())),
    };
    Ok(SystemLookup {
        at,
        name: n.to_string(),
        addresses,
        rtt_ms: ms(el),
        error,
    })
}

fn rcode_name(c: u16) -> String {
    match c {
        0 => "NOERROR".into(),
        1 => "FORMERR".into(),
        2 => "SERVFAIL".into(),
        3 => "NXDOMAIN".into(),
        4 => "NOTIMP".into(),
        5 => "REFUSED".into(),
        n => format!("RCODE {n}"),
    }
}

pub fn server_addr(s: &str) -> Result<SocketAddr> {
    let s = s.trim();
    if let Ok(a) = SocketAddr::from_str(s) {
        return Ok(a);
    }
    if let Ok(ip) = IpAddr::from_str(s.trim_start_matches('[').trim_end_matches(']')) {
        return Ok(SocketAddr::new(ip, 53));
    }
    Err(Error::new("bad_server", format!("{s} is not an IP address or IP:port")).with("server", s))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_types() {
        assert_eq!(
            query_name("example.lan", RecordType::A)
                .unwrap()
                .to_string(),
            "example.lan."
        );
        assert_eq!(
            query_name("192.168.1.5", RecordType::PTR)
                .unwrap()
                .to_string(),
            "5.1.168.192.in-addr.arpa."
        );
        assert!(query_name("", RecordType::A).is_err());
        assert_eq!(record_type("aaaa").unwrap(), RecordType::AAAA);
        assert_eq!(record_type("AXFR").unwrap_err().code, "bad_rtype");
        assert_eq!(record_type("ANY").unwrap_err().code, "bad_rtype");
        assert_eq!(server_addr("127.0.0.1").unwrap().port(), 53);
        assert_eq!(server_addr("127.0.0.1:47353").unwrap().port(), 47353);
        assert_eq!(server_addr("[::1]:5353").unwrap().port(), 5353);
        assert!(server_addr("dns.example").is_err());
    }
}
