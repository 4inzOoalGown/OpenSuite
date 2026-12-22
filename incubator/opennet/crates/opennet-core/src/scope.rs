use crate::{Error, Result};
use ipnet::IpNet;
use serde::{Deserialize, Serialize};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::str::FromStr;

pub const MAX_ENTRIES: usize = 256;
pub const MAX_LABEL: usize = 80;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Entry {
    pub net: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub public: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Scope {
    pub entries: Vec<Entry>,
    #[serde(default)]
    pub confirmed: bool,
    #[serde(default)]
    pub confirmed_at: Option<i64>,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Class {
    Loopback,
    Private,
    LinkLocal,
    Shared,
    UniqueLocal,
    Public,
    Forbidden,
}

impl Class {
    pub fn is_public(self) -> bool {
        self == Class::Public
    }
}

fn ranges() -> &'static [(IpNet, Class)] {
    use std::sync::OnceLock;
    static R: OnceLock<Vec<(IpNet, Class)>> = OnceLock::new();
    R.get_or_init(|| {
        [
            ("127.0.0.0/8", Class::Loopback),
            ("10.0.0.0/8", Class::Private),
            ("172.16.0.0/12", Class::Private),
            ("192.168.0.0/16", Class::Private),
            ("169.254.0.0/16", Class::LinkLocal),
            ("100.64.0.0/10", Class::Shared),
            ("::1/128", Class::Loopback),
            ("fe80::/10", Class::LinkLocal),
            ("fc00::/7", Class::UniqueLocal),
        ]
        .iter()
        .map(|(n, c)| (IpNet::from_str(n).unwrap(), *c))
        .collect()
    })
}

pub fn canonical(ip: IpAddr) -> IpAddr {
    match ip {
        IpAddr::V6(v6) => v6
            .to_ipv4_mapped()
            .map(IpAddr::V4)
            .unwrap_or(IpAddr::V6(v6)),
        v4 => v4,
    }
}

fn forbidden(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            v4.is_unspecified()
                || v4.is_multicast()
                || v4.is_broadcast()
                || v4.octets()[0] == 0
                || v4.octets()[0] >= 240
        }
        IpAddr::V6(v6) => v6.is_unspecified() || v6.is_multicast(),
    }
}

pub fn classify(ip: IpAddr) -> Class {
    let ip = canonical(ip);
    if forbidden(ip) {
        return Class::Forbidden;
    }
    ranges()
        .iter()
        .find(|(n, _)| n.contains(&ip))
        .map(|(_, c)| *c)
        .unwrap_or(Class::Public)
}

fn net_class(net: &IpNet) -> Class {
    if forbidden(net.network()) || forbidden(net.broadcast()) {
        return Class::Forbidden;
    }
    let bad = match net {
        IpNet::V4(n) => ["0.0.0.0/8", "224.0.0.0/4", "240.0.0.0/4"].iter().any(|r| {
            ipnet::Ipv4Net::from_str(r).unwrap().contains(n)
                || n.contains(&ipnet::Ipv4Net::from_str(r).unwrap())
        }),
        IpNet::V6(n) => {
            n.contains(&ipnet::Ipv6Net::from_str("ff00::/8").unwrap())
                || ipnet::Ipv6Net::from_str("ff00::/8").unwrap().contains(n)
        }
    };
    if bad {
        return Class::Forbidden;
    }
    ranges()
        .iter()
        .find(|(r, _)| r.contains(net))
        .map(|(_, c)| *c)
        .unwrap_or(Class::Public)
}

pub fn parse_net(s: &str) -> Option<IpNet> {
    let s = s.trim();
    if let Ok(n) = IpNet::from_str(s) {
        return Some(n.trunc());
    }
    IpAddr::from_str(s)
        .ok()
        .map(|ip| IpNet::from(canonical(ip)))
}

#[derive(Debug, Clone, Serialize)]
pub struct CheckedEntry {
    pub net: String,
    pub label: String,
    pub public: bool,
    pub class: Class,
    pub addresses: String,
}

fn size_text(n: &IpNet) -> String {
    let bits = n.max_prefix_len() - n.prefix_len();
    if bits >= 64 {
        format!("2^{bits}")
    } else {
        (1u128 << bits).to_string()
    }
}

pub fn check_entry(i: usize, e: &Entry) -> Result<(IpNet, CheckedEntry)> {
    let at = |code: &'static str, msg: String| {
        Error::new(code, msg)
            .with("index", i as u64)
            .with("net", e.net.clone())
    };
    let n = parse_net(&e.net).ok_or_else(|| {
        at(
            "bad_network",
            format!("{} is not an IP address or CIDR network", e.net),
        )
    })?;
    if e.label.chars().count() > MAX_LABEL {
        return Err(at("too_long", format!("label longer than {MAX_LABEL}"))
            .with("max", MAX_LABEL as u64)
            .with("field", "label"));
    }
    let class = net_class(&n);
    match class {
        Class::Forbidden => {
            return Err(at(
                "forbidden_range",
                format!("{n} contains broadcast, multicast, unspecified or reserved addresses"),
            ))
        }
        Class::Public => {
            if n.prefix_len() != n.max_prefix_len() {
                return Err(at(
                    "public_range",
                    format!(
                        "{n} contains public addresses; add public targets one address at a time"
                    ),
                ));
            }
            if !e.public {
                return Err(at(
                    "public_needs_ack",
                    format!("{n} is a public address; confirm that you are authorised to test it"),
                ));
            }
        }
        _ => {}
    }
    Ok((
        n,
        CheckedEntry {
            net: n.to_string(),
            label: e.label.trim().to_string(),
            public: class.is_public(),
            class,
            addresses: size_text(&n),
        },
    ))
}

impl Default for Scope {
    fn default() -> Scope {
        let e = |net: &str, label: &str| Entry {
            net: net.into(),
            label: label.into(),
            public: false,
        };
        Scope {
            entries: vec![
                e("127.0.0.0/8", "Loopback"),
                e("::1/128", "Loopback IPv6"),
                e("10.0.0.0/8", "Private (RFC 1918)"),
                e("172.16.0.0/12", "Private (RFC 1918)"),
                e("192.168.0.0/16", "Private (RFC 1918)"),
                e("fc00::/7", "Unique local IPv6"),
            ],
            confirmed: false,
            confirmed_at: None,
        }
    }
}

impl Scope {
    pub fn validate(entries: &[Entry]) -> Result<Vec<CheckedEntry>> {
        if entries.len() > MAX_ENTRIES {
            return Err(Error::new(
                "too_many_entries",
                format!("at most {MAX_ENTRIES} scope entries"),
            )
            .with("max", MAX_ENTRIES as u64));
        }
        let mut out: Vec<CheckedEntry> = Vec::new();
        for (i, e) in entries.iter().enumerate() {
            let (_, c) = check_entry(i, e)?;
            if out.iter().any(|x| x.net == c.net) {
                return Err(
                    Error::new("duplicate_entry", format!("{} appears twice", c.net))
                        .with("index", i as u64)
                        .with("net", c.net.clone()),
                );
            }
            out.push(c);
        }
        Ok(out)
    }

    pub fn nets(&self) -> Vec<IpNet> {
        self.entries
            .iter()
            .enumerate()
            .filter_map(|(i, e)| check_entry(i, e).ok().map(|(n, _)| n))
            .collect()
    }

    pub fn contains(&self, ip: IpAddr) -> bool {
        let ip = canonical(ip);
        self.nets().iter().any(|n| n.contains(&ip))
    }

    pub fn check(&self, ip: IpAddr) -> Result<()> {
        let ip = canonical(ip);
        if classify(ip) == Class::Forbidden {
            return Err(Error::new(
                "forbidden_target",
                format!("{ip} is a broadcast, multicast, unspecified or reserved address"),
            )
            .with("ip", ip.to_string()));
        }
        if !self.confirmed {
            return Err(Error::new(
                "scope_unconfirmed",
                "the scope has not been confirmed; no probe is sent",
            ));
        }
        if self.contains(ip) {
            Ok(())
        } else {
            Err(Error::new(
                "out_of_scope",
                format!("{ip} is not inside the confirmed scope"),
            )
            .with("ip", ip.to_string()))
        }
    }
}

pub fn is_v4(ip: IpAddr) -> bool {
    matches!(canonical(ip), IpAddr::V4(_))
}

pub const LOOPBACK4: IpAddr = IpAddr::V4(Ipv4Addr::LOCALHOST);
pub const LOOPBACK6: IpAddr = IpAddr::V6(Ipv6Addr::LOCALHOST);

#[cfg(test)]
mod tests {
    use super::*;

    fn ent(net: &str, public: bool) -> Entry {
        Entry {
            net: net.into(),
            label: String::new(),
            public,
        }
    }

    #[test]
    fn classification() {
        let c = |s: &str| classify(s.parse().unwrap());
        assert_eq!(c("127.0.0.1"), Class::Loopback);
        assert_eq!(c("192.168.1.10"), Class::Private);
        assert_eq!(c("172.31.255.1"), Class::Private);
        assert_eq!(c("172.32.0.1"), Class::Public);
        assert_eq!(c("8.8.8.8"), Class::Public);
        assert_eq!(c("224.0.0.1"), Class::Forbidden);
        assert_eq!(c("255.255.255.255"), Class::Forbidden);
        assert_eq!(c("0.0.0.0"), Class::Forbidden);
        assert_eq!(c("::ffff:10.1.2.3"), Class::Private);
        assert_eq!(c("fe80::1"), Class::LinkLocal);
        assert_eq!(c("fd00::5"), Class::UniqueLocal);
        assert_eq!(c("2001:db8::1"), Class::Public);
        assert_eq!(c("ff02::1"), Class::Forbidden);
    }

    #[test]
    fn entries() {
        assert!(check_entry(0, &ent("10.1.0.0/16", false)).is_ok());
        assert_eq!(
            check_entry(0, &ent("10.1.2.3/16", false)).unwrap().1.net,
            "10.1.0.0/16"
        );
        assert_eq!(
            check_entry(0, &ent("8.8.0.0/16", true)).unwrap_err().code,
            "public_range"
        );
        assert_eq!(
            check_entry(0, &ent("0.0.0.0/0", true)).unwrap_err().code,
            "forbidden_range"
        );
        assert_eq!(
            check_entry(0, &ent("8.8.8.8", false)).unwrap_err().code,
            "public_needs_ack"
        );
        assert_eq!(
            check_entry(0, &ent("8.8.8.8", true)).unwrap().1.class,
            Class::Public
        );
        assert_eq!(
            check_entry(0, &ent("172.0.0.0/8", false)).unwrap_err().code,
            "public_range"
        );
        assert_eq!(
            check_entry(0, &ent("224.0.0.0/24", false))
                .unwrap_err()
                .code,
            "forbidden_range"
        );
        assert_eq!(
            check_entry(0, &ent("::/0", true)).unwrap_err().code,
            "forbidden_range"
        );
        assert_eq!(
            check_entry(0, &ent("nonsense", false)).unwrap_err().code,
            "bad_network"
        );
        assert_eq!(
            check_entry(0, &ent("192.168.0.0/24", false))
                .unwrap()
                .1
                .addresses,
            "256"
        );
    }

    #[test]
    fn check_needs_confirmation_and_membership() {
        let mut s = Scope::default();
        let lo: IpAddr = "127.0.0.1".parse().unwrap();
        assert_eq!(s.check(lo).unwrap_err().code, "scope_unconfirmed");
        s.confirmed = true;
        assert!(s.check(lo).is_ok());
        assert_eq!(
            s.check("8.8.8.8".parse().unwrap()).unwrap_err().code,
            "out_of_scope"
        );
        assert_eq!(
            s.check("255.255.255.255".parse().unwrap())
                .unwrap_err()
                .code,
            "forbidden_target"
        );
        s.entries = vec![ent("127.0.0.1", false)];
        assert_eq!(
            s.check("127.0.0.2".parse().unwrap()).unwrap_err().code,
            "out_of_scope"
        );
        assert!(s.check("::ffff:127.0.0.1".parse().unwrap()).is_ok());
        s.entries.push(ent("203.0.113.9", true));
        assert!(s.check("203.0.113.9".parse().unwrap()).is_ok());
        assert_eq!(
            s.check("203.0.113.10".parse().unwrap()).unwrap_err().code,
            "out_of_scope"
        );
    }

    #[test]
    fn invalid_entries_never_widen_the_scope() {
        let s = Scope {
            entries: vec![ent("0.0.0.0/0", true), ent("8.0.0.0/8", true)],
            confirmed: true,
            confirmed_at: None,
        };
        assert!(s.nets().is_empty());
        assert_eq!(
            s.check("8.8.8.8".parse().unwrap()).unwrap_err().code,
            "out_of_scope"
        );
    }
}
