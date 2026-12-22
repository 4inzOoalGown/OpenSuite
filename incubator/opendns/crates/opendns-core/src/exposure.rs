use crate::config::{Exposure, Listen};
use crate::{Error, Result};
use ipnet::IpNet;
use serde::Serialize;
use std::net::IpAddr;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    Loopback,
    Private,
    Unspecified,
    Public,
}

pub fn parse_net(s: &str) -> Result<IpNet> {
    let t = s.trim();
    let net = t
        .parse::<IpNet>()
        .or_else(|_| t.parse::<IpAddr>().map(IpNet::from))
        .map_err(|_| {
            Error::new("bad_cidr", format!("not an IP address or CIDR range: {t}")).with("value", t)
        })?;
    Ok(net.trunc())
}

pub fn ip_scope(ip: IpAddr) -> Scope {
    let ip = match ip {
        IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
            Some(v4) => IpAddr::V4(v4),
            None => IpAddr::V6(v6),
        },
        v => v,
    };
    if ip.is_unspecified() {
        return Scope::Unspecified;
    }
    if ip.is_loopback() {
        return Scope::Loopback;
    }
    let private = match ip {
        IpAddr::V4(v4) => {
            let o = v4.octets();
            v4.is_private() || v4.is_link_local() || (o[0] == 100 && (o[1] & 0xc0) == 64)
        }
        IpAddr::V6(v6) => {
            let s = v6.segments()[0];
            (s & 0xfe00) == 0xfc00 || (s & 0xffc0) == 0xfe80
        }
    };
    if private {
        Scope::Private
    } else {
        Scope::Public
    }
}

pub fn net_scope(n: &IpNet) -> Scope {
    let a = ip_scope(n.network());
    let b = ip_scope(n.broadcast());
    match (a, b) {
        (Scope::Loopback, Scope::Loopback) => Scope::Loopback,
        (Scope::Private | Scope::Loopback, Scope::Private | Scope::Loopback)
            if same_private_block(n) =>
        {
            Scope::Private
        }
        _ => Scope::Public,
    }
}

fn same_private_block(n: &IpNet) -> bool {
    let blocks: [&str; 9] = [
        "10.0.0.0/8",
        "172.16.0.0/12",
        "192.168.0.0/16",
        "100.64.0.0/10",
        "169.254.0.0/16",
        "127.0.0.0/8",
        "fc00::/7",
        "fe80::/10",
        "::1/128",
    ];
    blocks
        .iter()
        .filter_map(|b| b.parse::<IpNet>().ok())
        .any(|b| b.contains(n))
}

#[derive(Debug, Clone, Serialize)]
pub struct Summary {
    pub bind: String,
    pub bind_scope: Scope,
    pub clients: Vec<ClientRange>,
    pub confirmed_public: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ClientRange {
    pub net: String,
    pub scope: Scope,
}

pub fn check(listen: &Listen, exp: &Exposure, confirm_flag: bool) -> Result<Summary> {
    let bind: IpAddr = listen.address.trim().parse().map_err(|_| {
        Error::invalid("listen.address", "the listen address must be an IP address")
            .with("value", listen.address.clone())
    })?;
    if exp.allowed_clients.is_empty() {
        return Err(
            Error::new("no_clients", "at least one allowed client range is needed")
                .with("field", "exposure.allowed_clients"),
        );
    }
    if exp.allowed_clients.len() > 256 {
        return Err(Error::new("too_many", "at most 256 entries")
            .with("field", "exposure.allowed_clients")
            .with("max", 256));
    }
    let confirmed = confirm_flag || exp.confirm_public;
    let mut clients = Vec::new();
    for c in &exp.allowed_clients {
        let n = parse_net(c).map_err(|e| e.with("field", "exposure.allowed_clients"))?;
        let min = if n.network().is_ipv4() { 8 } else { 16 };
        if n.prefix_len() < min {
            return Err(Error::new(
                "open_resolver",
                format!("{n} is too broad: an open resolver is never allowed"),
            )
            .with("field", "exposure.allowed_clients")
            .with("value", n.to_string()));
        }
        let scope = net_scope(&n);
        if scope == Scope::Public && !confirmed {
            return Err(Error::new(
                "public_clients",
                format!("{n} contains public addresses; confirm public exposure to allow it"),
            )
            .with("field", "exposure.allowed_clients")
            .with("value", n.to_string()));
        }
        clients.push(ClientRange {
            net: n.to_string(),
            scope,
        });
    }
    let bind_scope = ip_scope(bind);
    if bind_scope != Scope::Loopback && clients.iter().all(|c| c.scope == Scope::Loopback) {
        return Err(Error::new(
            "no_lan_clients",
            "listening on a network address needs an allowed client range of that network",
        )
        .with("field", "exposure.allowed_clients"));
    }
    if matches!(bind_scope, Scope::Public | Scope::Unspecified) && !confirmed {
        return Err(Error::new(
            "public_bind",
            format!("{bind} can be reachable from the internet; confirm public exposure to listen there"),
        )
        .with("field", "listen.address")
        .with("value", bind.to_string()));
    }
    Ok(Summary {
        bind: bind.to_string(),
        bind_scope,
        clients,
        confirmed_public: confirmed,
    })
}

#[derive(Debug, Clone, Default)]
pub struct Acl {
    nets: Vec<IpNet>,
}

impl Acl {
    pub fn new(exp: &Exposure) -> Acl {
        Acl {
            nets: exp
                .allowed_clients
                .iter()
                .filter_map(|c| parse_net(c).ok())
                .collect(),
        }
    }
    pub fn allows(&self, ip: IpAddr) -> bool {
        let ip = canonical(ip);
        self.nets.iter().any(|n| n.contains(&ip))
    }
}

pub fn canonical(ip: IpAddr) -> IpAddr {
    match ip {
        IpAddr::V6(v6) => v6.to_ipv4_mapped().map(IpAddr::V4).unwrap_or(ip),
        v => v,
    }
}

pub fn anonymise(ip: IpAddr, v4: u8, v6: u8) -> String {
    let ip = canonical(ip);
    let p = if ip.is_ipv4() {
        v4.min(32)
    } else {
        v6.min(128)
    };
    match IpNet::new(ip, p) {
        Ok(n) => n.trunc().to_string(),
        Err(_) => ip.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn listen(a: &str) -> Listen {
        Listen {
            address: a.into(),
            port: 5335,
            tcp: true,
        }
    }
    fn exp(c: &[&str]) -> Exposure {
        Exposure {
            allowed_clients: c.iter().map(|s| s.to_string()).collect(),
            confirm_public: false,
        }
    }

    #[test]
    fn loopback_default_is_fine() {
        let s = check(&listen("127.0.0.1"), &Exposure::default(), false).unwrap();
        assert_eq!(s.bind_scope, Scope::Loopback);
    }

    #[test]
    fn lan_bind_needs_lan_clients() {
        let e = check(&listen("192.168.1.10"), &Exposure::default(), false).unwrap_err();
        assert_eq!(e.code, "no_lan_clients");
        let s = check(&listen("192.168.1.10"), &exp(&["192.168.1.0/24"]), false).unwrap();
        assert_eq!(s.bind_scope, Scope::Private);
        assert_eq!(s.clients[0].scope, Scope::Private);
    }

    #[test]
    fn public_or_wildcard_bind_needs_confirmation() {
        for a in ["0.0.0.0", "::", "203.0.113.7"] {
            let e = check(&listen(a), &exp(&["192.168.0.0/16"]), false).unwrap_err();
            assert_eq!(e.code, "public_bind", "{a}");
            check(&listen(a), &exp(&["192.168.0.0/16"]), true).unwrap();
        }
    }

    #[test]
    fn open_resolver_ranges_are_never_allowed() {
        for c in ["0.0.0.0/0", "::/0", "0.0.0.0/4"] {
            let e = check(&listen("0.0.0.0"), &exp(&[c]), true).unwrap_err();
            assert_eq!(e.code, "open_resolver", "{c}");
        }
    }

    #[test]
    fn public_client_ranges_need_confirmation() {
        let e = check(&listen("127.0.0.1"), &exp(&["198.51.100.0/24"]), false).unwrap_err();
        assert_eq!(e.code, "public_clients");
        let e = check(&listen("127.0.0.1"), &exp(&["192.0.0.0/8"]), false).unwrap_err();
        assert_eq!(e.code, "public_clients");
        check(&listen("127.0.0.1"), &exp(&["198.51.100.0/24"]), true).unwrap();
    }

    #[test]
    fn acl_and_anonymisation() {
        let a = Acl::new(&exp(&["192.168.1.0/24", "fd00::/8"]));
        assert!(a.allows("192.168.1.77".parse().unwrap()));
        assert!(a.allows("::ffff:192.168.1.77".parse().unwrap()));
        assert!(!a.allows("192.168.2.1".parse().unwrap()));
        assert!(!a.allows("8.8.8.8".parse().unwrap()));
        assert!(a.allows("fd12::1".parse().unwrap()));
        assert_eq!(
            anonymise("192.168.1.77".parse().unwrap(), 24, 48),
            "192.168.1.0/24"
        );
        assert_eq!(
            anonymise("2001:db8:aa:bb::1".parse().unwrap(), 24, 48),
            "2001:db8:aa::/48"
        );
        assert_eq!(
            anonymise("10.1.2.3".parse().unwrap(), 32, 48),
            "10.1.2.3/32"
        );
    }
}
