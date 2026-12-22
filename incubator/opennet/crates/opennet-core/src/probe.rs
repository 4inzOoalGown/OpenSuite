use crate::limits::Limiter;
use crate::scope::{canonical, Scope};
use crate::{now_ms, Error, Result};
use serde::Serialize;
use std::io::ErrorKind;
use std::net::{IpAddr, SocketAddr, TcpStream, ToSocketAddrs};
use std::str::FromStr;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Serialize)]
pub struct Probe {
    pub at: i64,
    pub ip: String,
    pub method: &'static str,
    pub port: Option<u16>,
    pub state: &'static str,
    pub ok: bool,
    pub reachable: bool,
    pub rtt_ms: Option<f64>,
    pub detail: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct IcmpStatus {
    pub available: bool,
    pub mechanism: Option<&'static str>,
    pub reason: Option<&'static str>,
    pub detail: Option<String>,
    pub ipv6: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Resolved {
    pub input: String,
    pub ip: IpAddr,
    pub all: Vec<String>,
    pub via: &'static str,
}

pub fn valid_host(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 253
        && s.split('.').all(|l| {
            !l.is_empty()
                && l.len() <= 63
                && l.chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        })
}

pub fn resolve(target: &str) -> Result<(Vec<IpAddr>, &'static str)> {
    let t = target.trim().trim_start_matches('[').trim_end_matches(']');
    if let Ok(ip) = IpAddr::from_str(t) {
        return Ok((vec![canonical(ip)], "literal"));
    }
    let t = t.trim_end_matches('.');
    if !valid_host(t) {
        return Err(Error::new(
            "bad_target",
            format!("{target} is not an IP address or host name"),
        )
        .with("target", target));
    }
    let mut out: Vec<IpAddr> = Vec::new();
    match (t, 0u16).to_socket_addrs() {
        Ok(it) => {
            for a in it {
                let ip = canonical(a.ip());
                if !out.contains(&ip) {
                    out.push(ip);
                }
            }
        }
        Err(e) => {
            return Err(Error::new("resolve_failed", format!("{t}: {e}"))
                .with("target", t)
                .with("detail", e.to_string()))
        }
    }
    if out.is_empty() {
        return Err(Error::new("resolve_failed", format!("{t}: no address"))
            .with("target", t)
            .with("detail", ""));
    }
    Ok((out, "system"))
}

pub fn resolve_in_scope(scope: &Scope, target: &str) -> Result<Resolved> {
    let (all, via) = resolve(target)?;
    let mut first_err = None;
    for ip in &all {
        match scope.check(*ip) {
            Ok(()) => {
                return Ok(Resolved {
                    input: target.trim().to_string(),
                    ip: *ip,
                    all: all.iter().map(|i| i.to_string()).collect(),
                    via,
                })
            }
            Err(e) => {
                if first_err.is_none() {
                    first_err = Some(e)
                }
            }
        }
    }
    let e = first_err.unwrap_or_else(|| Error::new("out_of_scope", "no address in scope"));
    Err(e.with("target", target.trim()).with(
        "resolved",
        all.iter()
            .map(|i| i.to_string())
            .collect::<Vec<_>>()
            .join(", "),
    ))
}

fn ms(d: Duration) -> f64 {
    (d.as_secs_f64() * 1_000_000.0).round() / 1000.0
}

pub fn tcp_connect(lim: &Arc<Limiter>, ip: IpAddr, port: u16, timeout: Duration) -> Probe {
    let _p = lim.acquire(ip, "tcp");
    let at = now_ms();
    let start = Instant::now();
    let r = TcpStream::connect_timeout(&SocketAddr::new(ip, port), timeout);
    let el = start.elapsed();
    let (state, ok, reachable, rtt, detail) = match r {
        Ok(s) => {
            drop(s);
            ("open", true, true, Some(ms(el)), None)
        }
        Err(e) => match e.kind() {
            ErrorKind::ConnectionRefused => ("closed", false, true, Some(ms(el)), None),
            ErrorKind::TimedOut | ErrorKind::WouldBlock => ("timeout", false, false, None, None),
            ErrorKind::HostUnreachable | ErrorKind::NetworkUnreachable => {
                ("unreachable", false, false, None, Some(e.to_string()))
            }
            _ => ("error", false, false, None, Some(e.to_string())),
        },
    };
    Probe {
        at,
        ip: ip.to_string(),
        method: "tcp",
        port: Some(port),
        state,
        ok,
        reachable,
        rtt_ms: rtt,
        detail,
    }
}

pub fn icmp_status() -> IcmpStatus {
    static S: OnceLock<IcmpStatus> = OnceLock::new();
    S.get_or_init(sys::status).clone()
}

pub fn icmp_usable(ip: IpAddr) -> bool {
    let s = icmp_status();
    s.available && (s.ipv6 || crate::scope::is_v4(ip))
}

pub fn ping(lim: &Arc<Limiter>, ip: IpAddr, timeout: Duration) -> Probe {
    let st = icmp_status();
    let base = |state: &'static str, detail: Option<String>| Probe {
        at: now_ms(),
        ip: ip.to_string(),
        method: "icmp",
        port: None,
        state,
        ok: false,
        reachable: false,
        rtt_ms: None,
        detail,
    };
    if !icmp_usable(ip) {
        return base("unavailable", st.reason.map(str::to_string));
    }
    let _p = lim.acquire(ip, "icmp");
    let at = now_ms();
    match sys::echo(ip, None, timeout) {
        Ok(Echo::Reply(d)) => Probe {
            at,
            ok: true,
            reachable: true,
            rtt_ms: Some(ms(d)),
            state: "reply",
            ..base("reply", None)
        },
        Ok(Echo::Timeout) => Probe {
            at,
            ..base("timeout", None)
        },
        Ok(Echo::Hop(..)) | Ok(Echo::Unreachable(..)) => Probe {
            at,
            ..base("unreachable", None)
        },
        Err(e) => Probe {
            at,
            ..base("error", Some(e.to_string()))
        },
    }
}

#[derive(Debug, Clone, Copy)]
pub enum Echo {
    Reply(Duration),
    Hop(IpAddr, Duration),
    Unreachable(IpAddr, Duration),
    Timeout,
}

#[allow(dead_code)]
fn checksum(b: &[u8]) -> u16 {
    let mut s: u32 = 0;
    for c in b.chunks(2) {
        let w = if c.len() == 2 {
            u16::from_be_bytes([c[0], c[1]])
        } else {
            u16::from_be_bytes([c[0], 0])
        };
        s += u32::from(w);
    }
    while s >> 16 != 0 {
        s = (s & 0xffff) + (s >> 16);
    }
    !(s as u16)
}

#[cfg(unix)]
mod sys {
    use super::*;
    use socket2::{Domain, Protocol, SockAddr, Socket, Type};
    use std::sync::atomic::{AtomicU32, Ordering};

    static SEQ: AtomicU32 = AtomicU32::new(1);

    fn open(v4: bool) -> std::io::Result<Socket> {
        if v4 {
            Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::ICMPV4))
        } else {
            Socket::new(Domain::IPV6, Type::DGRAM, Some(Protocol::ICMPV6))
        }
    }

    pub fn status() -> IcmpStatus {
        match open(true) {
            Ok(_) => IcmpStatus {
                available: true,
                mechanism: Some("icmp_dgram"),
                reason: None,
                detail: None,
                ipv6: open(false).is_ok(),
            },
            Err(e) => {
                let denied = matches!(e.raw_os_error(), Some(libc::EACCES) | Some(libc::EPERM));
                let range = std::fs::read_to_string("/proc/sys/net/ipv4/ping_group_range")
                    .ok()
                    .map(|s| s.split_whitespace().collect::<Vec<_>>().join(" "));
                IcmpStatus {
                    available: false,
                    mechanism: None,
                    reason: Some(if denied {
                        "icmp_not_permitted"
                    } else {
                        "icmp_error"
                    }),
                    detail: Some(match (denied, range) {
                        (true, Some(r)) => format!("net.ipv4.ping_group_range = {r}"),
                        _ => e.to_string(),
                    }),
                    ipv6: false,
                }
            }
        }
    }

    pub fn echo(ip: IpAddr, ttl: Option<u32>, timeout: Duration) -> std::io::Result<Echo> {
        let v4 = crate::scope::is_v4(ip);
        let s = open(v4)?;
        if let Some(t) = ttl {
            if v4 {
                s.set_ttl_v4(t)?;
            } else {
                s.set_unicast_hops_v6(t)?;
            }
        }
        let seq = SEQ.fetch_add(1, Ordering::Relaxed);
        let token = (u64::from(seq) << 32 | u64::from(std::process::id())).to_be_bytes();
        let (req, rep) = if v4 { (8u8, 0u8) } else { (128u8, 129u8) };
        let mut pkt = vec![req, 0, 0, 0, 0x4f, 0x4e, (seq >> 8) as u8, seq as u8];
        pkt.extend_from_slice(&token);
        if v4 {
            let c = checksum(&pkt);
            pkt[2..4].copy_from_slice(&c.to_be_bytes());
        }
        let start = Instant::now();
        s.send_to(&pkt, &SockAddr::from(SocketAddr::new(ip, 0)))?;
        let sock: std::net::UdpSocket = s.into();
        let mut buf = [0u8; 1500];
        loop {
            let Some(left) = timeout.checked_sub(start.elapsed()) else {
                return Ok(Echo::Timeout);
            };
            sock.set_read_timeout(Some(left.max(Duration::from_millis(1))))?;
            match sock.recv_from(&mut buf) {
                Ok((n, from)) => {
                    let mut p = &buf[..n];
                    if v4 && n >= 20 && p[0] >> 4 == 4 {
                        let ihl = usize::from(p[0] & 0x0f) * 4;
                        p = &p[ihl.min(n)..];
                    }
                    if p.len() >= 16
                        && p[0] == rep
                        && p[8..16] == token
                        && canonical(from.ip()) == ip
                    {
                        return Ok(Echo::Reply(start.elapsed()));
                    }
                }
                Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {
                    return Ok(Echo::Timeout)
                }
                Err(e) => return Err(e),
            }
        }
    }
}

#[cfg(windows)]
pub(crate) mod sys {
    use super::*;
    use std::ffi::c_void;
    use windows_sys::Win32::Foundation::{GetLastError, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::NetworkManagement::IpHelper::{
        IcmpCloseHandle, IcmpCreateFile, IcmpSendEcho2, ICMP_ECHO_REPLY, IP_OPTION_INFORMATION,
    };

    const IP_SUCCESS: u32 = 0;
    const IP_REQ_TIMED_OUT: u32 = 11010;
    const IP_TTL_EXPIRED_TRANSIT: u32 = 11013;

    pub fn status() -> IcmpStatus {
        let h = unsafe { IcmpCreateFile() };
        if h == INVALID_HANDLE_VALUE {
            let e = std::io::Error::last_os_error();
            return IcmpStatus {
                available: false,
                mechanism: None,
                reason: Some("icmp_error"),
                detail: Some(e.to_string()),
                ipv6: false,
            };
        }
        unsafe { IcmpCloseHandle(h) };
        IcmpStatus {
            available: true,
            mechanism: Some("icmp_win"),
            reason: None,
            detail: None,
            ipv6: false,
        }
    }

    pub fn echo(ip: IpAddr, ttl: Option<u32>, timeout: Duration) -> std::io::Result<Echo> {
        let IpAddr::V4(v4) = canonical(ip) else {
            return Err(std::io::Error::new(
                ErrorKind::Unsupported,
                "IPv6 ICMP is not supported on Windows in this version",
            ));
        };
        let h = unsafe { IcmpCreateFile() };
        if h == INVALID_HANDLE_VALUE {
            return Err(std::io::Error::last_os_error());
        }
        let data = [0x4fu8; 16];
        let mut reply = vec![0u8; std::mem::size_of::<ICMP_ECHO_REPLY>() + data.len() + 64];
        let opts = IP_OPTION_INFORMATION {
            Ttl: ttl.unwrap_or(128).min(255) as u8,
            Tos: 0,
            Flags: 0,
            OptionsSize: 0,
            OptionsData: std::ptr::null_mut(),
        };
        let start = Instant::now();
        let n = unsafe {
            IcmpSendEcho2(
                h,
                std::ptr::null_mut(),
                None,
                std::ptr::null(),
                u32::from_ne_bytes(v4.octets()),
                data.as_ptr() as *const c_void,
                data.len() as u16,
                &opts,
                reply.as_mut_ptr() as *mut c_void,
                reply.len() as u32,
                timeout.as_millis().min(u128::from(u32::MAX)) as u32,
            )
        };
        let el = start.elapsed();
        let err = unsafe { GetLastError() };
        unsafe { IcmpCloseHandle(h) };
        if n == 0 {
            if err == IP_REQ_TIMED_OUT {
                return Ok(Echo::Timeout);
            }
            return Err(std::io::Error::from_raw_os_error(err as i32));
        }
        let r: ICMP_ECHO_REPLY =
            unsafe { std::ptr::read_unaligned(reply.as_ptr() as *const ICMP_ECHO_REPLY) };
        let from = IpAddr::from(r.Address.to_ne_bytes());
        Ok(match r.Status {
            IP_SUCCESS => Echo::Reply(el),
            IP_REQ_TIMED_OUT => Echo::Timeout,
            IP_TTL_EXPIRED_TRANSIT => Echo::Hop(from, el),
            _ => Echo::Unreachable(from, el),
        })
    }
}

#[cfg(not(any(unix, windows)))]
mod sys {
    use super::*;
    pub fn status() -> IcmpStatus {
        IcmpStatus {
            available: false,
            mechanism: None,
            reason: Some("icmp_unsupported"),
            detail: None,
            ipv6: false,
        }
    }
    pub fn echo(_: IpAddr, _: Option<u32>, _: Duration) -> std::io::Result<Echo> {
        Err(std::io::Error::new(
            ErrorKind::Unsupported,
            "ICMP not supported",
        ))
    }
}

#[cfg(windows)]
pub(crate) fn echo_ttl(ip: IpAddr, ttl: u32, timeout: Duration) -> std::io::Result<Echo> {
    sys::echo(ip, Some(ttl), timeout)
}

#[derive(Debug, Clone, Serialize)]
pub struct Stats {
    pub sent: u32,
    pub received: u32,
    pub loss_pct: f64,
    pub min_ms: Option<f64>,
    pub avg_ms: Option<f64>,
    pub max_ms: Option<f64>,
    pub jitter_ms: Option<f64>,
}

pub fn stats(ps: &[Probe]) -> Stats {
    let r: Vec<f64> = ps
        .iter()
        .filter(|p| p.reachable)
        .filter_map(|p| p.rtt_ms)
        .collect();
    let sent = ps.len() as u32;
    let received = r.len() as u32;
    let round = |v: f64| (v * 1000.0).round() / 1000.0;
    let jitter = if r.len() > 1 {
        Some(round(
            r.windows(2).map(|w| (w[1] - w[0]).abs()).sum::<f64>() / (r.len() - 1) as f64,
        ))
    } else {
        None
    };
    Stats {
        sent,
        received,
        loss_pct: if sent == 0 {
            0.0
        } else {
            round(100.0 * f64::from(sent - received) / f64::from(sent))
        },
        min_ms: r.iter().copied().reduce(f64::min),
        avg_ms: if r.is_empty() {
            None
        } else {
            Some(round(r.iter().sum::<f64>() / r.len() as f64))
        },
        max_ms: r.iter().copied().reduce(f64::max),
        jitter_ms: jitter,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checksum_of_echo_request() {
        let p = [8u8, 0, 0, 0, 0, 1, 0, 1];
        let c = checksum(&p);
        let mut q = p;
        q[2..4].copy_from_slice(&c.to_be_bytes());
        assert_eq!(checksum(&q), 0);
    }

    #[test]
    fn host_names() {
        assert!(valid_host("router.lan"));
        assert!(valid_host("a-b_c.example"));
        assert!(!valid_host("bad host"));
        assert!(!valid_host("a..b"));
        assert!(!valid_host(""));
        assert_eq!(resolve("bad host").unwrap_err().code, "bad_target");
        assert_eq!(
            resolve("[::1]").unwrap().0,
            vec![IpAddr::from([0u16, 0, 0, 0, 0, 0, 0, 1])]
        );
    }

    #[test]
    fn stats_of_series() {
        let p = |rtt: Option<f64>| Probe {
            at: 0,
            ip: "127.0.0.1".into(),
            method: "tcp",
            port: Some(1),
            state: if rtt.is_some() { "open" } else { "timeout" },
            ok: rtt.is_some(),
            reachable: rtt.is_some(),
            rtt_ms: rtt,
            detail: None,
        };
        let s = stats(&[p(Some(1.0)), p(Some(3.0)), p(None), p(Some(2.0))]);
        assert_eq!((s.sent, s.received), (4, 3));
        assert_eq!(s.loss_pct, 25.0);
        assert_eq!(
            (s.min_ms, s.avg_ms, s.max_ms),
            (Some(1.0), Some(2.0), Some(3.0))
        );
        assert_eq!(s.jitter_ms, Some(1.5));
    }
}
