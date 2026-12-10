use crate::local::{Interface, Route};
use crate::trace::Trace;
use ipnet::IpNet;
use serde::Serialize;
use std::collections::BTreeMap;
use std::net::IpAddr;
use std::str::FromStr;

#[derive(Debug, Clone, Serialize)]
pub struct Node {
    pub id: String,
    pub kind: &'static str,
    pub roles: Vec<&'static str>,
    pub label: String,
    pub ip: Option<String>,
    pub up: Option<bool>,
    pub layer: u32,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Edge {
    pub from: String,
    pub to: String,
    pub kind: &'static str,
}

#[derive(Debug, Clone, Serialize)]
pub struct Topology {
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
    pub inferred: bool,
}

pub struct TargetInfo {
    pub id: i64,
    pub name: String,
    pub ip: Option<IpAddr>,
    pub up: Option<bool>,
    pub trace: Option<Trace>,
}

pub struct DeviceInfo {
    pub ip: IpAddr,
    pub label: String,
    pub up: Option<bool>,
}

fn rank(k: &str) -> u8 {
    match k {
        "host" => 0,
        "interface" => 1,
        "target" => 2,
        "gateway" => 3,
        "hop" => 4,
        _ => 5,
    }
}

#[derive(Default)]
struct G {
    nodes: BTreeMap<String, Node>,
    edges: Vec<Edge>,
}

impl G {
    fn node(&mut self, id: &str, kind: &'static str, label: &str, ip: Option<IpAddr>, layer: u32) {
        let n = self.nodes.entry(id.to_string()).or_insert_with(|| Node {
            id: id.to_string(),
            kind,
            roles: vec![],
            label: label.to_string(),
            ip: ip.map(|i| i.to_string()),
            up: None,
            layer,
        });
        if !n.roles.contains(&kind) {
            n.roles.push(kind);
        }
        if rank(kind) < rank(n.kind) {
            n.kind = kind;
            n.label = label.to_string();
        }
        n.layer = n.layer.max(layer);
    }
    fn edge(&mut self, from: &str, to: &str, kind: &'static str) {
        if from == to {
            return;
        }
        let e = Edge {
            from: from.into(),
            to: to.into(),
            kind,
        };
        if !self.edges.iter().any(|x| x.from == e.from && x.to == e.to) {
            self.edges.push(e);
        }
    }
}

fn iface_for(ifaces: &[(String, Vec<IpNet>)], ip: IpAddr) -> Option<String> {
    ifaces
        .iter()
        .filter_map(|(id, nets)| {
            nets.iter()
                .filter(|n| n.contains(&ip))
                .map(|n| (n.prefix_len(), id))
                .max()
        })
        .max()
        .map(|(_, id)| id.clone())
}

pub fn build(
    ifs: &[Interface],
    routes: &[Route],
    targets: &[TargetInfo],
    devices: &[DeviceInfo],
) -> Topology {
    let mut g = G::default();
    g.node("host", "host", "", None, 0);
    let needs_lo = targets
        .iter()
        .any(|t| t.ip.is_some_and(|i| i.is_loopback()));
    let mut nets: Vec<(String, Vec<IpNet>)> = Vec::new();
    for i in ifs {
        if !i.up || (i.loopback && !needs_lo) || (i.ipv4.is_empty() && i.ipv6.is_empty()) {
            continue;
        }
        let id = format!("if:{}", i.name);
        let label = i.friendly.clone().unwrap_or_else(|| i.name.clone());
        g.node(&id, "interface", &label, None, 1);
        if let Some(n) = g.nodes.get_mut(&id) {
            n.ip = i.ipv4.first().or(i.ipv6.first()).map(|a| a.ip.clone());
        }
        g.edge("host", &id, "local");
        let mut v: Vec<IpNet> = Vec::new();
        for a in i.ipv4.iter().chain(i.ipv6.iter()) {
            if let Ok(n) = IpNet::from_str(&format!("{}/{}", a.ip, a.prefix)) {
                v.push(n);
            }
        }
        nets.push((id, v));
    }
    let if_by_name = |name: &str| -> Option<String> {
        let id = format!("if:{name}");
        nets.iter()
            .any(|(i, _)| *i == id)
            .then_some(id)
            .or_else(|| {
                ifs.iter()
                    .find(|i| i.friendly.as_deref() == Some(name))
                    .map(|i| format!("if:{}", i.name))
                    .filter(|id| nets.iter().any(|(i, _)| i == id))
            })
    };
    let mut gateways: Vec<(String, String)> = Vec::new();
    for r in routes.iter().filter(|r| r.default) {
        let Some(gw) = r.gateway.as_deref().and_then(|s| IpAddr::from_str(s).ok()) else {
            continue;
        };
        let Some(ifid) = if_by_name(&r.interface).or_else(|| iface_for(&nets, gw)) else {
            continue;
        };
        let id = format!("ip:{gw}");
        g.node(&id, "gateway", &gw.to_string(), Some(gw), 2);
        g.edge(&ifid, &id, "route");
        gateways.push((ifid, id));
    }
    for d in devices {
        let Some(ifid) = iface_for(&nets, d.ip) else {
            continue;
        };
        let id = format!("ip:{}", d.ip);
        g.node(&id, "device", &d.label, Some(d.ip), 2);
        if let Some(n) = g.nodes.get_mut(&id) {
            if n.up.is_none() {
                n.up = d.up;
            }
        }
        g.edge(&ifid, &id, "neighbour");
    }
    for t in targets {
        let Some(ip) = t.ip else { continue };
        let tid = format!("ip:{ip}");
        let hops: Vec<IpAddr> = t
            .trace
            .as_ref()
            .map(|tr| {
                tr.hops
                    .iter()
                    .filter_map(|h| h.ip.as_deref().and_then(|s| IpAddr::from_str(s).ok()))
                    .collect()
            })
            .unwrap_or_default();
        let first = hops.first().copied().unwrap_or(ip);
        let ifid = iface_for(&nets, first)
            .or_else(|| {
                if ip.is_loopback() {
                    nets.iter()
                        .find(|(i, _)| {
                            ifs.iter()
                                .any(|x| x.loopback && format!("if:{}", x.name) == *i)
                        })
                        .map(|x| x.0.clone())
                } else {
                    None
                }
            })
            .or_else(|| gateways.first().map(|g| g.0.clone()));
        let mut prev = ifid.clone().unwrap_or_else(|| "host".into());
        let mut layer = 2;
        if hops.is_empty() && iface_for(&nets, ip).is_none() && !ip.is_loopback() {
            if let Some((_, gw)) = gateways.first() {
                prev = gw.clone();
                layer = 3;
            }
        }
        for h in hops.iter().filter(|h| **h != ip) {
            let id = format!("ip:{h}");
            g.node(&id, "hop", &h.to_string(), Some(*h), layer);
            g.edge(&prev, &id, "trace");
            prev = id;
            layer += 1;
        }
        g.node(&tid, "target", &t.name, Some(ip), layer);
        if let Some(n) = g.nodes.get_mut(&tid) {
            n.up = t.up;
            n.label = t.name.clone();
        }
        g.edge(
            &prev,
            &tid,
            if hops.is_empty() { "inferred" } else { "trace" },
        );
    }
    Topology {
        nodes: g.nodes.into_values().collect(),
        edges: g.edges,
        inferred: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::local::Addr;
    use crate::trace::Hop;

    fn iface(name: &str, ip: &str, prefix: u8, lo: bool) -> Interface {
        Interface {
            index: 1,
            name: name.into(),
            friendly: None,
            kind: "Ethernet".into(),
            mac: None,
            up: true,
            state: "up".into(),
            loopback: lo,
            mtu: None,
            speed_bps: None,
            ipv4: vec![Addr {
                ip: ip.into(),
                prefix,
                network: String::new(),
            }],
            ipv6: vec![],
            gateway: vec![],
            dns: vec![],
            default: !lo,
            rx_bytes: None,
            tx_bytes: None,
            dhcp4: None,
        }
    }

    #[test]
    fn gateway_devices_and_traced_target() {
        let ifs = vec![
            iface("eth0", "192.168.1.20", 24, false),
            iface("lo", "127.0.0.1", 8, true),
        ];
        let routes = vec![Route {
            destination: "0.0.0.0/0".into(),
            gateway: Some("192.168.1.1".into()),
            interface: "eth0".into(),
            metric: 100,
            family: 4,
            default: true,
        }];
        let trace = Trace {
            at: 0,
            target: "10.9.0.5".into(),
            ip: "10.9.0.5".into(),
            method: None,
            reached: true,
            unavailable: None,
            detail: None,
            hops: vec![
                Hop {
                    ttl: 1,
                    ip: Some("192.168.1.1".into()),
                    rtt_ms: Some(1.0),
                    kind: "hop".into(),
                },
                Hop {
                    ttl: 2,
                    ip: None,
                    rtt_ms: None,
                    kind: "no_reply".into(),
                },
                Hop {
                    ttl: 3,
                    ip: Some("10.9.0.1".into()),
                    rtt_ms: Some(2.0),
                    kind: "hop".into(),
                },
                Hop {
                    ttl: 4,
                    ip: Some("10.9.0.5".into()),
                    rtt_ms: Some(3.0),
                    kind: "reached".into(),
                },
            ],
        };
        let targets = vec![
            TargetInfo {
                id: 1,
                name: "Server".into(),
                ip: Some("10.9.0.5".parse().unwrap()),
                up: Some(true),
                trace: Some(trace),
            },
            TargetInfo {
                id: 2,
                name: "Printer".into(),
                ip: Some("192.168.1.30".parse().unwrap()),
                up: Some(false),
                trace: None,
            },
        ];
        let devices = vec![DeviceInfo {
            ip: "192.168.1.1".parse().unwrap(),
            label: "".into(),
            up: None,
        }];
        let t = build(&ifs, &routes, &targets, &devices);
        let n = |id: &str| t.nodes.iter().find(|n| n.id == id).unwrap();
        assert!(t.nodes.iter().all(|n| n.id != "if:lo"));
        assert_eq!(n("ip:192.168.1.1").kind, "gateway");
        assert!(
            n("ip:192.168.1.1").roles.contains(&"device")
                && n("ip:192.168.1.1").roles.contains(&"hop")
        );
        assert_eq!(n("ip:10.9.0.5").label, "Server");
        assert!(t.edges.contains(&Edge {
            from: "ip:192.168.1.1".into(),
            to: "ip:10.9.0.1".into(),
            kind: "trace"
        }));
        assert!(t.edges.contains(&Edge {
            from: "ip:10.9.0.1".into(),
            to: "ip:10.9.0.5".into(),
            kind: "trace"
        }));
        assert!(t.edges.contains(&Edge {
            from: "if:eth0".into(),
            to: "ip:192.168.1.30".into(),
            kind: "inferred"
        }));
        assert_eq!(n("ip:192.168.1.30").up, Some(false));
        assert!(t.inferred);
    }
}
