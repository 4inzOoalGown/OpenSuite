use crate::local::{self, Interface, Route};
use crate::probe::{self, Probe};
use crate::scope::{self, canonical, Class, Entry, Scope};
use crate::service::Host;
use crate::{dns, now_ms, store, Error, Result};
use serde::{Deserialize, Serialize};
use std::net::IpAddr;
use std::str::FromStr;
use std::time::Instant;

pub const ROUTER_PORT: u16 = 80;
pub const INTERNET_PORT: u16 = 443;
pub const SUGGESTED: &str = "9.9.9.9";
pub const DNS_NAME: &str = "example.com";
const SETTING: &str = "internet";
const LABEL: &str = "Internet";

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Internet {
    address: String,
    confirmed_at: i64,
}

pub fn internet_address(h: &Host) -> Result<Option<String>> {
    Ok(store::get_setting::<Internet>(&h.conn()?, SETTING)?.map(|i| i.address))
}

pub fn internet_in_scope(h: &Host) -> Result<bool> {
    let scope = h.scope()?;
    Ok(internet_address(h)?
        .and_then(|a| IpAddr::from_str(&a).ok())
        .is_some_and(|ip| scope.check(ip).is_ok()))
}

pub fn allow_internet(h: &Host, address: &str, confirm: bool) -> Result<Scope> {
    let ip = IpAddr::from_str(address.trim())
        .map(canonical)
        .map_err(|_| {
            Error::new("not_an_address", format!("{address} is not an IP address"))
                .with("target", address)
        })?;
    if scope::classify(ip) != Class::Public {
        return Err(Error::new(
            "not_public",
            format!("{ip} is not an address on the internet"),
        )
        .with("ip", ip.to_string()));
    }
    let _g = h.guard();
    let mut s = h.scope()?;
    if !s.confirmed {
        return Err(Error::new(
            "scope_unconfirmed",
            "the scope is not confirmed",
        ));
    }
    if !confirm {
        return Err(Error::new(
            "public_needs_ack",
            format!("{ip} is a public address; confirm that you want to contact it"),
        )
        .with("net", ip.to_string()));
    }
    if s.check(ip).is_err() {
        s.entries.push(Entry {
            net: ip.to_string(),
            label: LABEL.into(),
            public: true,
        });
        s.entries = Scope::validate(&s.entries)?
            .into_iter()
            .map(|c| Entry {
                net: c.net,
                label: c.label,
                public: c.public,
            })
            .collect();
        s.confirmed_at = Some(now_ms());
    }
    let c = h.conn()?;
    store::set_setting(&c, "scope", &s)?;
    store::set_setting(
        &c,
        SETTING,
        &Internet {
            address: ip.to_string(),
            confirmed_at: now_ms(),
        },
    )?;
    Ok(s)
}

fn ms(t: Instant) -> f64 {
    (t.elapsed().as_secs_f64() * 1_000_000.0).round() / 1000.0
}

pub struct Env {
    pub interfaces: Vec<Interface>,
    pub routes: Vec<Route>,
    pub resolvers: Vec<String>,
    pub read_ms: f64,
}

impl Env {
    pub fn read() -> Env {
        let t = Instant::now();
        Env {
            interfaces: local::interfaces(),
            routes: local::routes().items,
            resolvers: local::resolvers().items,
            read_ms: ms(t),
        }
    }

    pub fn gateway(&self) -> std::result::Result<IpAddr, &'static str> {
        let mut routes: Vec<&Route> = self.routes.iter().filter(|r| r.default).collect();
        routes.sort_by_key(|r| r.metric);
        let all: Vec<IpAddr> = self
            .interfaces
            .iter()
            .filter(|i| i.default && usable(i))
            .flat_map(|i| i.gateway.iter())
            .chain(routes.iter().filter_map(|r| r.gateway.as_ref()))
            .filter_map(|g| IpAddr::from_str(g).ok())
            .map(canonical)
            .filter(|g| !g.is_unspecified())
            .collect();
        let local6 =
            |g: &IpAddr| matches!(g, IpAddr::V6(_)) && scope::classify(*g) == Class::LinkLocal;
        if let Some(g) = all
            .iter()
            .find(|g| g.is_ipv4())
            .or_else(|| all.iter().find(|g| !local6(g)))
        {
            return Ok(*g);
        }
        Err(if !all.is_empty() {
            "router_link_local"
        } else if !routes.is_empty() {
            "router_on_link"
        } else {
            "router_none"
        })
    }
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Ok,
    Problem,
    Unchecked,
}

#[derive(Debug, Clone, Serialize)]
pub struct Step {
    pub id: &'static str,
    pub status: Status,
    pub code: &'static str,
    pub method: &'static str,
    pub address: Option<String>,
    pub detail: Option<String>,
    pub rtt_ms: Option<f64>,
    pub took_ms: f64,
}

impl Step {
    fn new(id: &'static str, status: Status, code: &'static str) -> Step {
        Step {
            id,
            status,
            code,
            method: "none",
            address: None,
            detail: None,
            rtt_ms: None,
            took_ms: 0.0,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Outcome {
    pub at: i64,
    pub steps: Vec<Step>,
    pub hint: &'static str,
}

fn usable(i: &Interface) -> bool {
    !i.loopback && i.up && !matches!(i.state.as_str(), "down" | "notpresent" | "lowerlayerdown")
}

fn adapter(env: &Env) -> Step {
    let up: Vec<&Interface> = env.interfaces.iter().filter(|i| usable(i)).collect();
    let class = |ip: &str| IpAddr::from_str(ip).ok().map(scope::classify);
    let real = |i: &Interface| {
        i.ipv4
            .iter()
            .chain(i.ipv6.iter())
            .find(|a| {
                !matches!(
                    class(&a.ip),
                    None | Some(Class::LinkLocal | Class::Forbidden)
                )
            })
            .map(|a| a.ip.clone())
    };
    let mut s = Step::new("adapter", Status::Problem, "adapter_down");
    s.method = "local";
    let first = |v: &[&Interface]| {
        v.iter()
            .find_map(|i| real(i).map(|a| (i.friendly.clone().unwrap_or(i.name.clone()), a)))
    };
    let default: Vec<&Interface> = up.iter().filter(|i| i.default).copied().collect();
    if let Some((name, ip)) = first(&default).or_else(|| first(&up)) {
        s.status = Status::Ok;
        s.code = "adapter_ok";
        s.address = Some(ip);
        s.detail = Some(name);
    } else if let Some(a) = up
        .iter()
        .flat_map(|i| i.ipv4.iter())
        .find(|a| class(&a.ip) == Some(Class::LinkLocal))
    {
        s.code = "adapter_self_assigned";
        s.address = Some(a.ip.clone());
    } else if !up.is_empty() {
        s.code = "adapter_no_address";
    }
    s
}

fn reach(h: &Host, ip: IpAddr, port: u16) -> (Option<Probe>, &'static str) {
    let to = h.limiter().limits().timeout();
    let icmp = probe::icmp_usable(ip);
    for _ in 0..2 {
        let p = if icmp {
            probe::ping(h.limiter(), ip, to)
        } else {
            probe::tcp_connect(h.limiter(), ip, port, to)
        };
        if p.reachable {
            let m = p.method;
            return (Some(p), m);
        }
    }
    if !icmp {
        return (None, "tcp");
    }
    let p = probe::tcp_connect(h.limiter(), ip, port, to);
    if p.reachable {
        (Some(p), "tcp")
    } else {
        (None, "icmp+tcp")
    }
}

fn host_step(
    h: &Host,
    id: &'static str,
    ip: IpAddr,
    port: u16,
    ok: &'static str,
    bad: &'static str,
) -> Result<Step> {
    let mut s = Step::new(id, Status::Ok, ok);
    if let Err(e) = h.scope()?.check(ip) {
        s.status = Status::Unchecked;
        s.code = e.code;
    } else {
        let (p, method) = reach(h, ip, port);
        s.method = method;
        match p {
            Some(p) => s.rtt_ms = p.rtt_ms,
            None => {
                s.status = Status::Problem;
                s.code = bad;
            }
        }
    }
    s.address = Some(ip.to_string());
    Ok(s)
}

fn router(h: &Host, env: &Env) -> Result<Step> {
    match env.gateway() {
        Ok(ip) => host_step(
            h,
            "router",
            ip,
            ROUTER_PORT,
            "router_ok",
            "router_no_answer",
        ),
        Err("router_none") => Ok(Step::new("router", Status::Problem, "router_none")),
        Err(c) => Ok(Step::new("router", Status::Unchecked, c)),
    }
}

fn resolver(h: &Host, env: &Env) -> Result<(Step, Option<IpAddr>)> {
    let mut s = Step::new("dns", Status::Problem, "dns_none");
    let sc = h.scope()?;
    let mut servers = Vec::new();
    for r in &env.resolvers {
        let Ok(a) = dns::server_addr(r) else { continue };
        match sc.check(a.ip()) {
            Ok(()) => servers.push(a),
            Err(e) if s.address.is_none() => {
                s.status = Status::Unchecked;
                s.code = e.code;
                s.address = Some(a.ip().to_string());
            }
            Err(_) => {}
        }
    }
    if servers.is_empty() {
        return Ok((s, None));
    }
    servers.truncate(2);
    if servers.len() == 1 {
        servers.push(servers[0]);
    }
    s.method = "dns";
    s.status = Status::Problem;
    s.code = "dns_no_answer";
    s.address = Some(servers[0].ip().to_string());
    let mut answered = None;
    let to = h.limiter().limits().timeout();
    for a in servers {
        let Ok(r) = dns::query(h.limiter(), a, DNS_NAME, "A", to) else {
            continue;
        };
        answered = Some(a.ip());
        s.address = Some(a.ip().to_string());
        s.rtt_ms = Some(r.rtt_ms);
        if r.rcode == "NOERROR" && !r.answers.is_empty() {
            s.status = Status::Ok;
            s.code = "dns_ok";
            s.detail = None;
            break;
        }
        s.code = "dns_failed";
        s.detail = Some(r.rcode);
    }
    Ok((s, answered))
}

fn internet(h: &Host) -> Result<Step> {
    let ip = internet_address(h)?.and_then(|a| IpAddr::from_str(&a).ok());
    match ip {
        Some(ip) => host_step(
            h,
            "internet",
            ip,
            INTERNET_PORT,
            "internet_ok",
            "internet_no_answer",
        ),
        None => Ok(Step::new(
            "internet",
            Status::Unchecked,
            if h.scope()?.confirmed {
                "internet_not_set"
            } else {
                "scope_unconfirmed"
            },
        )),
    }
}

pub fn diagnose(steps: &mut [Step], dns_from: Option<IpAddr>) -> &'static str {
    let [a, r, d, i] = steps else {
        return "unknown";
    };
    if a.status == Status::Problem {
        return a.code;
    }
    let router_answered_dns = dns_from.is_some_and(|x| r.address == Some(x.to_string()));
    if r.code == "router_no_answer" && (i.status == Status::Ok || router_answered_dns) {
        r.status = Status::Unchecked;
        r.code = "router_silent";
    }
    let router_ok = r.status == Status::Ok || router_answered_dns;
    match (r.status, d.status, i.status) {
        (Status::Problem, _, _) => r.code,
        (_, Status::Problem, Status::Ok) => "names_fail",
        (_, Status::Problem, Status::Unchecked) => "names_or_internet",
        (_, Status::Ok, Status::Problem) => "address_only",
        (_, _, Status::Problem) if router_ok => "router_no_internet",
        (_, _, Status::Problem) => "internet_away",
        _ if [&*r, &*d, &*i]
            .iter()
            .any(|s| s.code == "scope_unconfirmed") =>
        {
            "scope_unconfirmed"
        }
        (Status::Ok, Status::Ok, Status::Ok) => "all_ok",
        (_, Status::Ok, Status::Ok) if r.code == "router_silent" => "all_ok",
        _ => "partly_ok",
    }
}

pub fn run(h: &Host, env: &Env) -> Result<Outcome> {
    let at = now_ms();
    let timed = |f: &mut dyn FnMut() -> Result<Step>| -> Result<Step> {
        let t = Instant::now();
        let mut s = f()?;
        s.took_ms = ms(t);
        Ok(s)
    };
    let mut a = timed(&mut || Ok(adapter(env)))?;
    a.took_ms += env.read_ms;
    let mut from = None;
    let mut steps = if a.status == Status::Problem {
        let skip = |id| Step::new(id, Status::Unchecked, "skipped");
        vec![a, skip("router"), skip("dns"), skip("internet")]
    } else {
        vec![
            a,
            timed(&mut || router(h, env))?,
            timed(&mut || {
                let (s, x) = resolver(h, env)?;
                from = x;
                Ok(s)
            })?,
            timed(&mut || internet(h))?,
        ]
    };
    let hint = diagnose(&mut steps, from);
    let out = Outcome { at, steps, hint };
    let sum = out
        .steps
        .iter()
        .map(|s| {
            format!(
                "{} {}",
                s.id,
                match s.status {
                    Status::Ok => "ok",
                    Status::Problem => "problem",
                    Status::Unchecked => "not checked",
                }
            )
        })
        .collect::<Vec<_>>()
        .join(", ");
    store::log(
        &h.conn()?,
        "connection",
        "",
        &format!("{sum}: {}", explain(hint)),
        &out,
    )?;
    Ok(out)
}

pub fn explain(hint: &str) -> &'static str {
    match hint {
        "all_ok" => "The connection works.",
        "partly_ok" => "What could be checked works.",
        "scope_unconfirmed" => "The scope is not confirmed, so nothing was contacted.",
        "adapter_down" => "No network adapter is connected. Check the cable or Wi-Fi.",
        "adapter_no_address" | "adapter_self_assigned" => {
            "The computer is connected but got no address from the router. Reconnect or restart the router."
        }
        "router_none" => "The computer knows no router. Check the cable or Wi-Fi.",
        "router_no_answer" => {
            "The router does not answer. Check the cable or Wi-Fi and restart the router."
        }
        "names_fail" => "The internet answers, but names cannot be resolved. Restart the router or use another DNS server.",
        "names_or_internet" => {
            "Names cannot be resolved. Either the router has no internet or its DNS server is faulty."
        }
        "address_only" => "Names are resolved, but the internet address does not answer. Try another address.",
        "router_no_internet" => "The computer reaches the router, but the router has no internet. Restart the router or ask the provider.",
        "internet_away" => "The internet does not answer. The router could not be checked.",
        _ => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn iface(name: &str, up: bool, ip: Option<&str>, default: bool, gw: &[&str]) -> Interface {
        Interface {
            index: 1,
            name: name.into(),
            friendly: None,
            kind: "Ethernet".into(),
            mac: None,
            up,
            state: if up { "up" } else { "down" }.into(),
            loopback: false,
            mtu: None,
            speed_bps: None,
            ipv4: ip
                .map(|i| local::Addr {
                    ip: i.into(),
                    prefix: 24,
                    network: String::new(),
                })
                .into_iter()
                .collect(),
            ipv6: vec![],
            gateway: gw.iter().map(|g| g.to_string()).collect(),
            dns: vec![],
            default,
            rx_bytes: None,
            tx_bytes: None,
            dhcp4: None,
        }
    }

    fn route(gw: Option<&str>, metric: u32) -> Route {
        Route {
            destination: "0.0.0.0/0".into(),
            gateway: gw.map(str::to_string),
            interface: "e".into(),
            metric,
            family: 4,
            default: true,
        }
    }

    fn env(interfaces: Vec<Interface>, routes: Vec<Route>) -> Env {
        Env {
            interfaces,
            routes,
            resolvers: vec![],
            read_ms: 0.0,
        }
    }

    #[test]
    fn adapter_states() {
        let code = |v| adapter(&env(v, vec![])).code;
        assert_eq!(code(vec![]), "adapter_down");
        assert_eq!(
            code(vec![iface("e", false, Some("192.168.1.5"), true, &[])]),
            "adapter_down"
        );
        assert_eq!(
            code(vec![iface("e", true, None, true, &[])]),
            "adapter_no_address"
        );
        assert_eq!(
            code(vec![iface("e", true, Some("169.254.3.4"), true, &[])]),
            "adapter_self_assigned"
        );
        let s = adapter(&env(
            vec![
                iface("v", true, Some("172.20.0.1"), false, &[]),
                iface("e", true, Some("192.168.1.5"), true, &[]),
            ],
            vec![],
        ));
        assert_eq!(
            (s.code, s.detail.as_deref(), s.address.as_deref()),
            ("adapter_ok", Some("e"), Some("192.168.1.5"))
        );
    }

    #[test]
    fn gateway_choice() {
        let g = |i, r| env(i, r).gateway().map(|x| x.to_string());
        assert_eq!(g(vec![], vec![]), Err("router_none"));
        assert_eq!(g(vec![], vec![route(None, 0)]), Err("router_on_link"));
        assert_eq!(
            g(vec![], vec![route(Some("fe80::1"), 0)]),
            Err("router_link_local")
        );
        assert_eq!(
            g(
                vec![],
                vec![
                    route(Some("192.168.1.1"), 200),
                    route(Some("192.168.2.1"), 100)
                ]
            ),
            Ok("192.168.2.1".into())
        );
        assert_eq!(
            g(
                vec![iface(
                    "e",
                    true,
                    Some("10.0.0.2"),
                    true,
                    &["fe80::1", "10.0.0.1"]
                )],
                vec![route(Some("192.168.1.1"), 1)]
            ),
            Ok("10.0.0.1".into())
        );
    }

    fn hint(r: &'static str, d: &'static str, i: &'static str) -> (&'static str, &'static str) {
        let st = |c: &str| match c {
            "router_ok" | "dns_ok" | "internet_ok" => Status::Ok,
            "router_none" | "router_no_answer" | "dns_no_answer" | "dns_failed"
            | "internet_no_answer" => Status::Problem,
            _ => Status::Unchecked,
        };
        let mut v = vec![
            Step::new("adapter", Status::Ok, "adapter_ok"),
            Step::new("router", st(r), r),
            Step::new("dns", st(d), d),
            Step::new("internet", st(i), i),
        ];
        let h = diagnose(&mut v, None);
        assert!(!explain(h).is_empty(), "{h}");
        (h, v[1].code)
    }

    #[test]
    fn hints_name_the_cause() {
        let h = |r, d, i| hint(r, d, i).0;
        assert_eq!(h("router_ok", "dns_ok", "internet_ok"), "all_ok");
        assert_eq!(
            h("router_ok", "dns_no_answer", "internet_no_answer"),
            "router_no_internet"
        );
        assert_eq!(
            h("router_ok", "out_of_scope", "internet_no_answer"),
            "router_no_internet"
        );
        assert_eq!(h("router_ok", "dns_failed", "internet_ok"), "names_fail");
        assert_eq!(
            h("router_ok", "dns_failed", "internet_not_set"),
            "names_or_internet"
        );
        assert_eq!(
            h("router_ok", "dns_ok", "internet_no_answer"),
            "address_only"
        );
        assert_eq!(
            h("router_no_answer", "dns_no_answer", "internet_no_answer"),
            "router_no_answer"
        );
        assert_eq!(
            h("router_none", "dns_no_answer", "internet_no_answer"),
            "router_none"
        );
        assert_eq!(
            h("out_of_scope", "dns_no_answer", "internet_no_answer"),
            "internet_away"
        );
        assert_eq!(h("router_ok", "dns_ok", "internet_not_set"), "partly_ok");
        assert_eq!(
            h(
                "scope_unconfirmed",
                "scope_unconfirmed",
                "scope_unconfirmed"
            ),
            "scope_unconfirmed"
        );
        assert_eq!(
            hint("router_no_answer", "dns_ok", "internet_ok"),
            ("all_ok", "router_silent")
        );
    }

    #[test]
    fn dns_answer_from_the_router_proves_the_router() {
        let mut v = vec![
            Step::new("adapter", Status::Ok, "adapter_ok"),
            Step::new("router", Status::Problem, "router_no_answer"),
            Step::new("dns", Status::Problem, "dns_failed"),
            Step::new("internet", Status::Problem, "internet_no_answer"),
        ];
        v[1].address = Some("192.168.1.1".into());
        let h = diagnose(&mut v, IpAddr::from_str("192.168.1.1").ok());
        assert_eq!((h, v[1].code), ("router_no_internet", "router_silent"));
    }
}
