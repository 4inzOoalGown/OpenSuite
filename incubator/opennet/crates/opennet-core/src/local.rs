use serde::Serialize;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

#[derive(Debug, Clone, Serialize)]
pub struct Addr {
    pub ip: String,
    pub prefix: u8,
    pub network: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Interface {
    pub index: u32,
    pub name: String,
    pub friendly: Option<String>,
    pub kind: String,
    pub mac: Option<String>,
    pub up: bool,
    pub state: String,
    pub loopback: bool,
    pub mtu: Option<u32>,
    pub speed_bps: Option<u64>,
    pub ipv4: Vec<Addr>,
    pub ipv6: Vec<Addr>,
    pub gateway: Vec<String>,
    pub dns: Vec<String>,
    pub default: bool,
    pub rx_bytes: Option<u64>,
    pub tx_bytes: Option<u64>,
    pub dhcp4: Option<bool>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Route {
    pub destination: String,
    pub gateway: Option<String>,
    pub interface: String,
    pub metric: u32,
    pub family: u8,
    pub default: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Neighbour {
    pub ip: String,
    pub mac: Option<String>,
    pub interface: String,
    pub state: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Listing<T> {
    pub items: Vec<T>,
    pub source: &'static str,
    pub unavailable: Option<&'static str>,
    pub notes: Vec<&'static str>,
}

fn mac_text(b: &[u8]) -> Option<String> {
    if b.is_empty() || b.iter().all(|x| *x == 0) {
        return None;
    }
    Some(
        b.iter()
            .map(|x| format!("{x:02x}"))
            .collect::<Vec<_>>()
            .join(":"),
    )
}

pub fn interfaces() -> Vec<Interface> {
    let mut out: Vec<Interface> = netdev::get_interfaces()
        .into_iter()
        .map(|i| {
            let up = i.is_up();
            let loopback = i.is_loopback();
            let gateway = i
                .gateway
                .as_ref()
                .map(|g| {
                    g.ipv4
                        .iter()
                        .map(|a| a.to_string())
                        .chain(g.ipv6.iter().map(|a| a.to_string()))
                        .collect()
                })
                .unwrap_or_default();
            Interface {
                index: i.index,
                friendly: i.friendly_name.clone().filter(|f| f != &i.name),
                kind: i.if_type.name(),
                mac: i.mac_addr.map(|m| m.octets()).and_then(|o| mac_text(&o)),
                up,
                state: format!("{:?}", i.oper_state).to_lowercase(),
                loopback,
                mtu: i.mtu,
                speed_bps: i.transmit_speed.or(i.receive_speed),
                ipv4: i
                    .ipv4
                    .iter()
                    .map(|n| Addr {
                        ip: n.addr().to_string(),
                        prefix: n.prefix_len(),
                        network: n.trunc().to_string(),
                    })
                    .collect(),
                ipv6: i
                    .ipv6
                    .iter()
                    .map(|n| Addr {
                        ip: n.addr().to_string(),
                        prefix: n.prefix_len(),
                        network: n.trunc().to_string(),
                    })
                    .collect(),
                gateway,
                dns: i.dns_servers.iter().map(|d| d.to_string()).collect(),
                default: i.default,
                rx_bytes: i.stats.as_ref().map(|s| s.rx_bytes),
                tx_bytes: i.stats.as_ref().map(|s| s.tx_bytes),
                dhcp4: i.dhcp_v4_enabled,
                name: i.name,
            }
        })
        .collect();
    out.sort_by(|a, b| {
        b.default
            .cmp(&a.default)
            .then(a.loopback.cmp(&b.loopback))
            .then(a.index.cmp(&b.index))
    });
    out
}

pub fn hex_v4_le(s: &str) -> Option<Ipv4Addr> {
    let v = u32::from_str_radix(s, 16).ok()?;
    Some(Ipv4Addr::from(v.to_le_bytes()))
}

fn mask_len(m: Ipv4Addr) -> u8 {
    u32::from(m).count_ones() as u8
}

pub fn parse_proc_route(text: &str) -> Vec<Route> {
    let mut out = Vec::new();
    for l in text.lines().skip(1) {
        let f: Vec<&str> = l.split_whitespace().collect();
        if f.len() < 8 {
            continue;
        }
        let (Some(dst), Some(gw), Some(mask)) = (hex_v4_le(f[1]), hex_v4_le(f[2]), hex_v4_le(f[7]))
        else {
            continue;
        };
        let flags = u32::from_str_radix(f[3], 16).unwrap_or(0);
        if flags & 1 == 0 {
            continue;
        }
        let len = mask_len(mask);
        out.push(Route {
            destination: format!("{dst}/{len}"),
            gateway: (!gw.is_unspecified()).then(|| gw.to_string()),
            interface: f[0].to_string(),
            metric: f[6].parse().unwrap_or(0),
            family: 4,
            default: len == 0,
        });
    }
    out
}

fn hex_v6(s: &str) -> Option<Ipv6Addr> {
    if s.len() != 32 {
        return None;
    }
    let mut b = [0u8; 16];
    for (i, x) in b.iter_mut().enumerate() {
        *x = u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(Ipv6Addr::from(b))
}

pub fn parse_proc_route6(text: &str) -> Vec<Route> {
    let mut out = Vec::new();
    for l in text.lines() {
        let f: Vec<&str> = l.split_whitespace().collect();
        if f.len() < 10 {
            continue;
        }
        let (Some(dst), Ok(len), Some(gw)) =
            (hex_v6(f[0]), u8::from_str_radix(f[1], 16), hex_v6(f[4]))
        else {
            continue;
        };
        let flags = u32::from_str_radix(f[8], 16).unwrap_or(0);
        if flags & 1 == 0 || f[9] == "lo" && !dst.is_loopback() || dst.is_multicast() {
            continue;
        }
        out.push(Route {
            destination: format!("{dst}/{len}"),
            gateway: (!gw.is_unspecified()).then(|| gw.to_string()),
            interface: f[9].to_string(),
            metric: u32::from_str_radix(f[5], 16).unwrap_or(0),
            family: 6,
            default: len == 0,
        });
    }
    out
}

pub fn parse_proc_arp(text: &str) -> Vec<Neighbour> {
    let mut out = Vec::new();
    for l in text.lines().skip(1) {
        let f: Vec<&str> = l.split_whitespace().collect();
        if f.len() < 6 {
            continue;
        }
        let Ok(ip) = f[0].parse::<Ipv4Addr>() else {
            continue;
        };
        let flags = u32::from_str_radix(f[2].trim_start_matches("0x"), 16).unwrap_or(0);
        let mac = (f[3] != "00:00:00:00:00:00").then(|| f[3].to_lowercase());
        out.push(Neighbour {
            ip: ip.to_string(),
            mac,
            interface: f[5].to_string(),
            state: if flags & 0x4 != 0 {
                "permanent".into()
            } else if flags & 0x2 != 0 {
                "reachable".into()
            } else {
                "incomplete".into()
            },
        });
    }
    out
}

pub fn routes() -> Listing<Route> {
    sys::routes()
}

pub fn neighbours() -> Listing<Neighbour> {
    sys::neighbours()
}

pub fn parse_resolv_conf(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|l| {
            let l = l.trim();
            let rest = l.strip_prefix("nameserver")?;
            let a = rest.split_whitespace().next()?;
            a.split('%')
                .next()?
                .parse::<IpAddr>()
                .ok()
                .map(|ip| ip.to_string())
        })
        .collect()
}

pub fn resolvers() -> Listing<String> {
    let mut items: Vec<String> = Vec::new();
    let mut source = "interfaces";
    #[cfg(unix)]
    if let Ok(t) = std::fs::read_to_string("/etc/resolv.conf") {
        items = parse_resolv_conf(&t);
        source = "/etc/resolv.conf";
    }
    if items.is_empty() {
        for i in interfaces() {
            for d in i.dns {
                if !items.contains(&d) {
                    items.push(d);
                }
            }
        }
        source = "interfaces";
    }
    Listing {
        unavailable: items.is_empty().then_some("no_resolvers"),
        items,
        source,
        notes: vec![],
    }
}

#[cfg(target_os = "linux")]
mod sys {
    use super::*;
    pub fn routes() -> Listing<Route> {
        let mut items = Vec::new();
        let mut notes = Vec::new();
        match std::fs::read_to_string("/proc/net/route") {
            Ok(t) => items.extend(parse_proc_route(&t)),
            Err(_) => notes.push("route4_unreadable"),
        }
        match std::fs::read_to_string("/proc/net/ipv6_route") {
            Ok(t) => items.extend(parse_proc_route6(&t)),
            Err(_) => notes.push("route6_unreadable"),
        }
        Listing {
            unavailable: None,
            items,
            source: "/proc/net/route, /proc/net/ipv6_route",
            notes,
        }
    }
    pub fn neighbours() -> Listing<Neighbour> {
        match std::fs::read_to_string("/proc/net/arp") {
            Ok(t) => Listing {
                items: parse_proc_arp(&t),
                source: "/proc/net/arp",
                unavailable: None,
                notes: vec!["ipv6_neighbours_not_read"],
            },
            Err(_) => Listing {
                items: vec![],
                source: "/proc/net/arp",
                unavailable: Some("neighbours_unreadable"),
                notes: vec![],
            },
        }
    }
}

#[cfg(windows)]
mod sys {
    use super::*;
    use windows_sys::Win32::NetworkManagement::IpHelper::{
        FreeMibTable, GetIpForwardTable2, GetIpNetTable2, MIB_IPFORWARD_TABLE2, MIB_IPNET_TABLE2,
    };
    use windows_sys::Win32::Networking::WinSock::{AF_INET, AF_INET6, AF_UNSPEC, SOCKADDR_INET};

    fn sa(a: &SOCKADDR_INET) -> Option<IpAddr> {
        unsafe {
            match a.si_family {
                AF_INET => Some(IpAddr::from(a.Ipv4.sin_addr.S_un.S_addr.to_ne_bytes())),
                AF_INET6 => Some(IpAddr::from(a.Ipv6.sin6_addr.u.Byte)),
                _ => None,
            }
        }
    }

    fn names() -> std::collections::HashMap<u32, String> {
        interfaces()
            .into_iter()
            .map(|i| (i.index, i.friendly.unwrap_or(i.name)))
            .collect()
    }

    pub fn routes() -> Listing<Route> {
        let mut t: *mut MIB_IPFORWARD_TABLE2 = std::ptr::null_mut();
        let r = unsafe { GetIpForwardTable2(AF_UNSPEC, &mut t) };
        if r != 0 || t.is_null() {
            return Listing {
                items: vec![],
                source: "GetIpForwardTable2",
                unavailable: Some("routes_unreadable"),
                notes: vec![],
            };
        }
        let n = names();
        let mut items = Vec::new();
        unsafe {
            let rows = std::slice::from_raw_parts((*t).Table.as_ptr(), (*t).NumEntries as usize);
            for row in rows {
                let Some(dst) = sa(&row.DestinationPrefix.Prefix) else {
                    continue;
                };
                if dst.is_multicast() || matches!(dst, IpAddr::V4(v) if v.is_broadcast()) {
                    continue;
                }
                let len = row.DestinationPrefix.PrefixLength;
                let gw = sa(&row.NextHop).filter(|g| !g.is_unspecified());
                items.push(Route {
                    destination: format!("{dst}/{len}"),
                    gateway: gw.map(|g| g.to_string()),
                    interface: n
                        .get(&row.InterfaceIndex)
                        .cloned()
                        .unwrap_or_else(|| row.InterfaceIndex.to_string()),
                    metric: row.Metric,
                    family: if dst.is_ipv4() { 4 } else { 6 },
                    default: len == 0,
                });
            }
            FreeMibTable(t as *const _);
        }
        Listing {
            items,
            source: "GetIpForwardTable2",
            unavailable: None,
            notes: vec![],
        }
    }

    pub fn neighbours() -> Listing<Neighbour> {
        let mut t: *mut MIB_IPNET_TABLE2 = std::ptr::null_mut();
        let r = unsafe { GetIpNetTable2(AF_UNSPEC, &mut t) };
        if r != 0 || t.is_null() {
            return Listing {
                items: vec![],
                source: "GetIpNetTable2",
                unavailable: Some("neighbours_unreadable"),
                notes: vec![],
            };
        }
        let n = names();
        let mut items = Vec::new();
        unsafe {
            let rows = std::slice::from_raw_parts((*t).Table.as_ptr(), (*t).NumEntries as usize);
            for row in rows {
                let Some(ip) = sa(&row.Address) else { continue };
                if ip.is_multicast()
                    || matches!(ip, IpAddr::V4(v) if v.is_broadcast() || v.octets()[3] == 255)
                {
                    continue;
                }
                let len = (row.PhysicalAddressLength as usize).min(row.PhysicalAddress.len());
                let state = match row.State {
                    0 => "unreachable",
                    1 => "incomplete",
                    2 => "probe",
                    3 => "delay",
                    4 => "stale",
                    5 => "reachable",
                    6 => "permanent",
                    _ => "unknown",
                };
                items.push(Neighbour {
                    ip: ip.to_string(),
                    mac: mac_text(&row.PhysicalAddress[..len]),
                    interface: n
                        .get(&row.InterfaceIndex)
                        .cloned()
                        .unwrap_or_else(|| row.InterfaceIndex.to_string()),
                    state: state.into(),
                });
            }
            FreeMibTable(t as *const _);
        }
        Listing {
            items,
            source: "GetIpNetTable2",
            unavailable: None,
            notes: vec![],
        }
    }
}

#[cfg(not(any(target_os = "linux", windows)))]
mod sys {
    use super::*;
    pub fn routes() -> Listing<Route> {
        let mut items = Vec::new();
        for i in interfaces() {
            for g in &i.gateway {
                items.push(Route {
                    destination: if g.contains(':') {
                        "::/0".into()
                    } else {
                        "0.0.0.0/0".into()
                    },
                    gateway: Some(g.clone()),
                    interface: i.name.clone(),
                    metric: 0,
                    family: if g.contains(':') { 6 } else { 4 },
                    default: true,
                });
            }
        }
        Listing {
            items,
            source: "default gateway only",
            unavailable: None,
            notes: vec!["routes_default_only"],
        }
    }
    pub fn neighbours() -> Listing<Neighbour> {
        Listing {
            items: vec![],
            source: "",
            unavailable: Some("neighbours_unsupported_os"),
            notes: vec![],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROUTE: &str =
        "Iface\tDestination\tGateway \tFlags\tRefCnt\tUse\tMetric\tMask\t\tMTU\tWindow\tIRTT\n\
eth0\t00000000\t0101A8C0\t0003\t0\t0\t100\t00000000\t0\t0\t0\n\
eth0\t0001A8C0\t00000000\t0001\t0\t0\t100\t00FFFFFF\t0\t0\t0\n\
eth1\t0000000A\t00000000\t0000\t0\t0\t0\t000000FF\t0\t0\t0\n";

    #[test]
    fn proc_route() {
        let r = parse_proc_route(ROUTE);
        assert_eq!(r.len(), 2);
        assert_eq!(r[0].destination, "0.0.0.0/0");
        assert_eq!(r[0].gateway.as_deref(), Some("192.168.1.1"));
        assert!(r[0].default);
        assert_eq!(r[1].destination, "192.168.1.0/24");
        assert_eq!(r[1].gateway, None);
        assert_eq!(r[1].metric, 100);
    }

    #[test]
    fn proc_route6() {
        let t = "00000000000000000000000000000000 00 00000000000000000000000000000000 00 fe800000000000000000000000000001 00000400 00000001 00000000 00000003 eth0\n\
fd000000000000000000000000000000 40 00000000000000000000000000000000 00 00000000000000000000000000000000 00000100 00000001 00000000 00000001 eth0\n\
ff000000000000000000000000000000 08 00000000000000000000000000000000 00 00000000000000000000000000000000 00000100 00000001 00000000 00000001 eth0\n";
        let r = parse_proc_route6(t);
        assert_eq!(r.len(), 2);
        assert_eq!(r[0].destination, "::/0");
        assert_eq!(r[0].gateway.as_deref(), Some("fe80::1"));
        assert_eq!(r[0].metric, 1024);
        assert_eq!(r[1].destination, "fd00::/64");
    }

    #[test]
    fn proc_arp() {
        let t = "IP address       HW type     Flags       HW address            Mask     Device\n\
192.168.1.1      0x1         0x2         aa:bb:cc:00:11:22     *        eth0\n\
192.168.1.77     0x1         0x0         00:00:00:00:00:00     *        eth0\n";
        let n = parse_proc_arp(t);
        assert_eq!(n.len(), 2);
        assert_eq!(n[0].mac.as_deref(), Some("aa:bb:cc:00:11:22"));
        assert_eq!(n[0].state, "reachable");
        assert_eq!(n[1].mac, None);
        assert_eq!(n[1].state, "incomplete");
    }

    #[test]
    fn resolv_conf() {
        let t = "# synthetic\nnameserver 127.0.0.53\nnameserver fe80::1%eth0\noptions edns0\nsearch lan\n";
        assert_eq!(parse_resolv_conf(t), vec!["127.0.0.53", "fe80::1"]);
    }

    #[test]
    fn interface_list_has_loopback() {
        let i = interfaces();
        assert!(i.iter().any(|x| x.loopback), "{i:?}");
    }
}
