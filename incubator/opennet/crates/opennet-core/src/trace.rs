use crate::limits::Limiter;
use crate::{now_ms, Result};
use serde::{Deserialize, Serialize};
use std::net::IpAddr;
use std::sync::Arc;
use std::time::Duration;

pub const DEFAULT_PORT: u16 = 33434;
const GIVE_UP_AFTER: u8 = 5;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Hop {
    pub ttl: u8,
    pub ip: Option<String>,
    pub rtt_ms: Option<f64>,
    pub kind: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Trace {
    pub at: i64,
    pub target: String,
    pub ip: String,
    pub method: Option<String>,
    pub hops: Vec<Hop>,
    pub reached: bool,
    pub unavailable: Option<String>,
    pub detail: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Status {
    pub available: bool,
    pub method: Option<&'static str>,
    pub reason: Option<&'static str>,
    pub ipv6: bool,
}

pub fn status() -> Status {
    if cfg!(target_os = "linux") {
        Status {
            available: true,
            method: Some("udp_recverr"),
            reason: None,
            ipv6: true,
        }
    } else if cfg!(windows) {
        let s = crate::probe::icmp_status();
        Status {
            available: s.available,
            method: s.available.then_some("icmp_win"),
            reason: if s.available {
                None
            } else {
                Some("icmp_error")
            },
            ipv6: false,
        }
    } else {
        Status {
            available: false,
            method: None,
            reason: Some("trace_unsupported_os"),
            ipv6: false,
        }
    }
}

fn ms(d: Duration) -> f64 {
    (d.as_secs_f64() * 1_000_000.0).round() / 1000.0
}

pub fn run(
    lim: &Arc<Limiter>,
    target: &str,
    ip: IpAddr,
    max_hops: u8,
    timeout: Duration,
    port: u16,
) -> Result<Trace> {
    let st = status();
    let mut t = Trace {
        at: now_ms(),
        target: target.to_string(),
        ip: ip.to_string(),
        method: st.method.map(str::to_string),
        hops: Vec::new(),
        reached: false,
        unavailable: None,
        detail: None,
    };
    if !st.available || (!st.ipv6 && !crate::scope::is_v4(ip)) {
        t.unavailable = Some(st.reason.unwrap_or("trace_ipv6_unsupported").to_string());
        return Ok(t);
    }
    let max_hops = max_hops.clamp(1, crate::limits::MAX_HOPS);
    let mut silent = 0u8;
    for ttl in 1..=max_hops {
        let _p = lim.acquire(ip, "trace");
        let r = sys::probe(ip, ttl, timeout, port.wrapping_add(u16::from(ttl)));
        let hop = match r {
            Ok(Some((from, kind, d))) => Hop {
                ttl,
                ip: Some(from.to_string()),
                rtt_ms: Some(ms(d)),
                kind: kind.to_string(),
            },
            Ok(None) => Hop {
                ttl,
                ip: None,
                rtt_ms: None,
                kind: "no_reply".into(),
            },
            Err(e) => {
                t.detail = Some(e.to_string());
                t.unavailable = Some("trace_error".into());
                break;
            }
        };
        let done = hop.kind == "reached" || hop.kind == "unreachable";
        t.reached = hop.kind == "reached";
        silent = if hop.ip.is_none() { silent + 1 } else { 0 };
        t.hops.push(hop);
        if done || silent >= GIVE_UP_AFTER {
            break;
        }
    }
    Ok(t)
}

#[cfg(target_os = "linux")]
mod sys {
    use super::*;
    use std::net::{SocketAddr, UdpSocket};
    use std::os::fd::AsRawFd;
    use std::time::Instant;

    fn setopt(fd: i32, level: i32, name: i32, v: i32) -> std::io::Result<()> {
        let r = unsafe {
            libc::setsockopt(
                fd,
                level,
                name,
                &v as *const i32 as *const libc::c_void,
                std::mem::size_of::<i32>() as libc::socklen_t,
            )
        };
        if r < 0 {
            Err(std::io::Error::last_os_error())
        } else {
            Ok(())
        }
    }

    fn offender(ee: *const libc::sock_extended_err) -> Option<IpAddr> {
        let sa = unsafe { ee.add(1) as *const libc::sockaddr };
        let fam = unsafe { (*sa).sa_family } as i32;
        if fam == libc::AF_INET {
            let a = unsafe { &*(sa as *const libc::sockaddr_in) };
            Some(IpAddr::from(u32::from_be(a.sin_addr.s_addr).to_be_bytes()))
        } else if fam == libc::AF_INET6 {
            let a = unsafe { &*(sa as *const libc::sockaddr_in6) };
            Some(IpAddr::from(a.sin6_addr.s6_addr))
        } else {
            None
        }
    }

    fn read_err(fd: i32, v4: bool) -> std::io::Result<Option<(IpAddr, u8, u8)>> {
        let mut data = [0u8; 512];
        let mut ctrl = [0u64; 64];
        let mut name: libc::sockaddr_storage = unsafe { std::mem::zeroed() };
        let mut iov = libc::iovec {
            iov_base: data.as_mut_ptr() as *mut libc::c_void,
            iov_len: data.len(),
        };
        let mut msg: libc::msghdr = unsafe { std::mem::zeroed() };
        msg.msg_name = &mut name as *mut _ as *mut libc::c_void;
        msg.msg_namelen = std::mem::size_of::<libc::sockaddr_storage>() as libc::socklen_t;
        msg.msg_iov = &mut iov;
        msg.msg_iovlen = 1;
        msg.msg_control = ctrl.as_mut_ptr() as *mut libc::c_void;
        msg.msg_controllen = std::mem::size_of_val(&ctrl) as _;
        let n = unsafe { libc::recvmsg(fd, &mut msg, libc::MSG_ERRQUEUE | libc::MSG_DONTWAIT) };
        if n < 0 {
            let e = std::io::Error::last_os_error();
            if e.kind() == std::io::ErrorKind::WouldBlock {
                return Ok(None);
            }
            return Err(e);
        }
        let (lvl, ty) = if v4 {
            (libc::SOL_IP, libc::IP_RECVERR)
        } else {
            (libc::SOL_IPV6, libc::IPV6_RECVERR)
        };
        let mut c = unsafe { libc::CMSG_FIRSTHDR(&msg) };
        while !c.is_null() {
            let h = unsafe { &*c };
            if h.cmsg_level == lvl && h.cmsg_type == ty {
                let ee = unsafe { libc::CMSG_DATA(c) as *const libc::sock_extended_err };
                let e = unsafe { std::ptr::read_unaligned(ee) };
                let origin_icmp = if v4 {
                    libc::SO_EE_ORIGIN_ICMP
                } else {
                    libc::SO_EE_ORIGIN_ICMP6
                };
                if e.ee_origin == origin_icmp {
                    if let Some(from) = offender(ee) {
                        return Ok(Some((crate::scope::canonical(from), e.ee_type, e.ee_code)));
                    }
                }
            }
            c = unsafe { libc::CMSG_NXTHDR(&msg, c) };
        }
        Ok(None)
    }

    pub fn probe(
        ip: IpAddr,
        ttl: u8,
        timeout: Duration,
        port: u16,
    ) -> std::io::Result<Option<(IpAddr, &'static str, Duration)>> {
        let v4 = crate::scope::is_v4(ip);
        let sock = if v4 {
            UdpSocket::bind("0.0.0.0:0")?
        } else {
            UdpSocket::bind("[::]:0")?
        };
        let fd = sock.as_raw_fd();
        if v4 {
            setopt(fd, libc::SOL_IP, libc::IP_RECVERR, 1)?;
            sock.set_ttl(u32::from(ttl))?;
        } else {
            setopt(fd, libc::SOL_IPV6, libc::IPV6_RECVERR, 1)?;
            setopt(fd, libc::SOL_IPV6, libc::IPV6_UNICAST_HOPS, i32::from(ttl))?;
        }
        let start = Instant::now();
        sock.send_to(b"OPENNET-TRACE", SocketAddr::new(ip, port))?;
        loop {
            let Some(left) = timeout.checked_sub(start.elapsed()) else {
                return Ok(None);
            };
            let mut pfd = libc::pollfd {
                fd,
                events: libc::POLLIN,
                revents: 0,
            };
            let r = unsafe { libc::poll(&mut pfd, 1, left.as_millis().max(1) as i32) };
            if r < 0 {
                return Err(std::io::Error::last_os_error());
            }
            if r == 0 {
                return Ok(None);
            }
            let el = start.elapsed();
            if pfd.revents & libc::POLLERR != 0 {
                if let Some((from, ty, code)) = read_err(fd, v4)? {
                    let kind = match (v4, ty, code) {
                        (true, 11, _) | (false, 3, _) => "hop",
                        (true, 3, 3) | (false, 1, 4) if from == ip => "reached",
                        _ => "unreachable",
                    };
                    return Ok(Some((from, kind, el)));
                }
            } else if pfd.revents & libc::POLLIN != 0 {
                let mut b = [0u8; 64];
                if let Ok((_, from)) = sock.recv_from(&mut b) {
                    if crate::scope::canonical(from.ip()) == ip {
                        return Ok(Some((ip, "reached", el)));
                    }
                }
            }
        }
    }
}

#[cfg(windows)]
mod sys {
    use super::*;
    use crate::probe::{echo_ttl, Echo};

    pub fn probe(
        ip: IpAddr,
        ttl: u8,
        timeout: Duration,
        _port: u16,
    ) -> std::io::Result<Option<(IpAddr, &'static str, Duration)>> {
        Ok(match echo_ttl(ip, u32::from(ttl), timeout)? {
            Echo::Reply(d) => Some((ip, "reached", d)),
            Echo::Hop(from, d) => Some((from, "hop", d)),
            Echo::Unreachable(from, d) => Some((from, "unreachable", d)),
            Echo::Timeout => None,
        })
    }
}

#[cfg(not(any(target_os = "linux", windows)))]
mod sys {
    use super::*;
    pub fn probe(
        _: IpAddr,
        _: u8,
        _: Duration,
        _: u16,
    ) -> std::io::Result<Option<(IpAddr, &'static str, Duration)>> {
        Err(std::io::Error::new(
            std::io::ErrorKind::Unsupported,
            "traceroute not supported",
        ))
    }
}
