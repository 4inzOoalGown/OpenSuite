use crate::bandwidth;
use crate::connection::{self, Env};
use crate::dns;
use crate::limits::{self, Limiter, Limits};
use crate::local;
use crate::netlog;
use crate::probe::{self, Probe};
use crate::report;
use crate::scope::{self, Entry, Scope};
use crate::snmp;
use crate::store::{self, Target};
use crate::topology;
use crate::trace;
use crate::{now_ms, Error, Result};
use rusqlite::Connection;
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::{json, Value};
use std::net::{IpAddr, SocketAddr};
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wait {
    Background,
    Foreground,
}

#[derive(Default)]
struct Monitor {
    on: AtomicBool,
    started: AtomicBool,
    last_pass: Mutex<Option<i64>>,
    last_error: Mutex<Option<String>>,
}

#[derive(Clone)]
pub struct Host {
    pub data: PathBuf,
    pub wait: Wait,
    pub trace_port: u16,
    lim: Arc<Limiter>,
    bw: Arc<Mutex<Option<bandwidth::Server>>>,
    mon: Arc<Monitor>,
    lock: Arc<Mutex<()>>,
}

pub fn arg<T: DeserializeOwned>(args: &Value, key: &str) -> Result<Option<T>> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => serde_json::from_value(v.clone())
            .map(Some)
            .map_err(|e| Error::invalid(key, format!("{key}: {e}"))),
    }
}

pub fn need<T: DeserializeOwned>(args: &Value, key: &str) -> Result<T> {
    arg(args, key)?.ok_or_else(|| Error::required(key))
}

fn text(args: &Value, key: &str) -> Result<String> {
    let s: String = need(args, key)?;
    let s = s.trim().to_string();
    if s.is_empty() {
        return Err(Error::required(key));
    }
    Ok(s)
}

fn since(range: &str, now: i64) -> Result<i64> {
    let h: i64 = match range {
        "1h" => 1,
        "24h" => 24,
        "7d" => 24 * 7,
        "30d" => 24 * 30,
        "90d" => 24 * 90,
        _ => return Err(Error::invalid("range", format!("unknown range {range}"))),
    };
    Ok(now - h * 3_600_000)
}

fn clean_ports(ports: &[u16]) -> Result<Vec<u16>> {
    if ports.len() > limits::MAX_PORTS {
        return Err(Error::new(
            "too_many_ports",
            format!("at most {} service ports", limits::MAX_PORTS),
        )
        .with("max", limits::MAX_PORTS as u64));
    }
    let mut v: Vec<u16> = Vec::new();
    for p in ports {
        if *p == 0 {
            return Err(Error::invalid("ports", "port 0 is not a service port"));
        }
        if !v.contains(p) {
            v.push(*p);
        }
    }
    Ok(v)
}

fn check_len(field: &str, s: &str, max: usize) -> Result<()> {
    if s.chars().count() > max {
        return Err(
            Error::new("too_long", format!("{field}: at most {max} characters"))
                .with("field", field)
                .with("max", max as u64),
        );
    }
    if s.chars().any(|c| c.is_control() && c != '\n') {
        return Err(Error::new(
            "control_chars",
            format!("{field} contains control characters"),
        )
        .with("field", field));
    }
    Ok(())
}

#[derive(Debug, Clone, Serialize)]
pub struct CheckResult {
    pub check_id: Option<i64>,
    pub target_id: Option<i64>,
    pub address: String,
    pub resolved: Option<probe::Resolved>,
    pub at: i64,
    pub up: bool,
    pub rtt_ms: Option<f64>,
    pub method: String,
    pub probes: Vec<Probe>,
    pub error: Option<String>,
}

impl Host {
    pub fn new(data: PathBuf, wait: Wait) -> Host {
        let h = Host {
            data,
            wait,
            trace_port: trace::DEFAULT_PORT,
            lim: Limiter::new(Limits::default()),
            bw: Arc::new(Mutex::new(None)),
            mon: Arc::new(Monitor::default()),
            lock: Arc::new(Mutex::new(())),
        };
        if let Ok(c) = h.db() {
            if let Ok(Some(l)) = store::get_setting::<Limits>(&c, "limits") {
                let _ = h.lim.set_limits(l);
            }
            if let Ok(Some(on)) = store::get_setting::<bool>(&c, "monitor_on") {
                h.mon.on.store(on, Ordering::Relaxed);
            }
            let _ = store::prune(&c, now_ms());
        }
        h
    }

    pub fn limiter(&self) -> &Arc<Limiter> {
        &self.lim
    }

    pub fn db_path(&self) -> PathBuf {
        self.data.join("opennet.sqlite")
    }

    fn db(&self) -> Result<Connection> {
        store::open(&self.db_path())
    }

    pub(crate) fn guard(&self) -> MutexGuard<'_, ()> {
        self.lock.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn dispatch(&self, cmd: &str, args: &Value) -> std::result::Result<Value, String> {
        self.run(cmd, args).map_err(|e| e.to_json())
    }

    pub fn scope(&self) -> Result<Scope> {
        Ok(store::get_setting::<Scope>(&self.db()?, "scope")?.unwrap_or_default())
    }

    fn timeout(&self) -> Duration {
        self.lim.limits().timeout()
    }

    fn resolve(&self, target: &str) -> Result<probe::Resolved> {
        probe::resolve_in_scope(&self.scope()?, target)
    }

    fn scoped_addr(&self, target: &str, port: u16) -> Result<(probe::Resolved, SocketAddr)> {
        let r = self.resolve(target)?;
        let a = SocketAddr::new(r.ip, port);
        Ok((r, a))
    }

    pub fn run(&self, cmd: &str, args: &Value) -> Result<Value> {
        let v = match cmd {
            "info" => self.info()?,
            "scope" => self.scope_view(&self.scope()?),
            "scope_save" => self.scope_save(args)?,
            "scope_test" => self.scope_test(&text(args, "target")?)?,
            "limits" => {
                json!({ "limits": self.lim.limits(), "caps": Limits::caps(), "defaults": Limits::default() })
            }
            "limits_save" => {
                let l: Limits = need(args, "limits")?;
                let _g = self.guard();
                self.lim.set_limits(l)?;
                store::set_setting(&self.db()?, "limits", &l)?;
                json!({ "limits": l })
            }
            "targets" => self.targets()?,
            "target_save" => self.target_save(args)?,
            "target_delete" => {
                let id: i64 = need(args, "id")?;
                store::delete_target(&self.db()?, id)?;
                json!({ "deleted": id })
            }
            "check" => json!(self.check(args)?),
            "connection" => json!({
                "address": connection::internet_address(self)?,
                "in_scope": connection::internet_in_scope(self)?,
                "suggested": connection::SUGGESTED,
                "dns_name": connection::DNS_NAME,
                "router_port": connection::ROUTER_PORT,
                "internet_port": connection::INTERNET_PORT,
            }),
            "connection_allow" => {
                let confirm: bool = arg(args, "confirm")?.unwrap_or(false);
                self.scope_view(&connection::allow_internet(
                    self,
                    &text(args, "address")?,
                    confirm,
                )?)
            }
            "connection_check" => json!(connection::run(self, &Env::read())?),
            "netlog" => self.netlog(&Env::read())?,
            "netlog_start" => self.netlog_start(&Env::read())?,
            "netlog_export" => {
                let lang: String = arg(args, "lang")?.unwrap_or_else(|| "en".into());
                netlog::export(self, &PathBuf::from(text(args, "dir")?), &lang)?
            }
            "latency" => self.latency(args)?,
            "history" => self.history(args)?,
            "check_detail" => {
                let id: i64 = need(args, "check_id")?;
                json!(store::probes_of(&self.db()?, id)?)
            }
            "trace" => self.trace(args)?,
            "trace_status" => json!(trace::status()),
            "dns_query" => self.dns_query(args)?,
            "dns_system" => {
                let r = dns::system_lookup(&self.lim, &text(args, "name")?)?;
                let sum = if r.error.is_some() {
                    "error".to_string()
                } else {
                    r.addresses.join(", ")
                };
                store::log(
                    &self.db()?,
                    "dns",
                    "system",
                    &format!("{} → {sum}", r.name),
                    &r,
                )?;
                json!(r)
            }
            "resolvers" => json!(local::resolvers()),
            "interfaces" => json!(local::interfaces()),
            "routes" => json!(local::routes()),
            "neighbours" => json!(local::neighbours()),
            "devices" => self.devices()?,
            "device_check" => self.device_check(args)?,
            "device_name" => {
                let ip = text(args, "ip")?;
                let name: String = need(args, "name")?;
                check_len("name", &name, 80)?;
                store::set_device_name(&self.db()?, &ip, name.trim())?;
                json!({ "ip": ip })
            }
            "device_delete" => {
                store::delete_device(&self.db()?, &text(args, "ip")?)?;
                json!({})
            }
            "snmp_get" | "snmp_walk" | "snmp_if" => self.snmp(cmd, args)?,
            "bw_server_start" => self.bw_start(args)?,
            "bw_server_stop" => {
                let s = self.bw.lock().unwrap_or_else(|e| e.into_inner()).take();
                if let Some(s) = s {
                    s.stop();
                }
                json!({ "running": false })
            }
            "bw_server" => self.bw_status(),
            "bw_run" => self.bw_run(args)?,
            "topology" => json!(self.topology()?),
            "logs" => {
                let kind: Option<String> = arg(args, "kind")?;
                let limit: usize = arg(args, "limit")?.unwrap_or(200);
                json!(store::logs(&self.db()?, kind.as_deref(), limit.min(2000))?)
            }
            "report" => {
                let range: String = arg(args, "range")?.unwrap_or_else(|| "24h".into());
                report::build(self, &range)?
            }
            "report_export" => {
                let dir = PathBuf::from(text(args, "dir")?);
                let range: String = arg(args, "range")?.unwrap_or_else(|| "24h".into());
                json!(report::export(self, &dir, &range)?)
            }
            "monitor" => self.monitor_status(),
            "monitor_set" => {
                self.set_monitor(need(args, "on")?)?;
                self.monitor_status()
            }
            "monitor_pass" => {
                let force: bool = arg(args, "force")?.unwrap_or(false);
                json!(self.monitor_pass(force)?)
            }
            "activity" => json!({ "issued": self.lim.issued(), "recent": self.lim.recent() }),
            _ => {
                return Err(
                    Error::new("unknown_command", format!("unknown command {cmd}"))
                        .with("cmd", cmd),
                )
            }
        };
        Ok(v)
    }

    fn info(&self) -> Result<Value> {
        let sc = self.scope()?;
        Ok(json!({
            "version": env!("CARGO_PKG_VERSION"),
            "data": self.data.display().to_string(),
            "db": self.db_path().display().to_string(),
            "os": if cfg!(windows) { "windows" } else if cfg!(target_os = "macos") { "macos" } else { "linux" },
            "icmp": probe::icmp_status(),
            "trace": trace::status(),
            "limits": self.lim.limits(),
            "caps": Limits::caps(),
            "scope_confirmed": sc.confirmed,
            "scope_entries": sc.entries.len(),
            "monitor": self.mon.on.load(Ordering::Relaxed),
            "issued": self.lim.issued(),
            "bw_server": self.bw.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|s| s.info().addr),
        }))
    }

    fn scope_view(&self, s: &Scope) -> Value {
        let entries: Vec<Value> = s
            .entries
            .iter()
            .enumerate()
            .map(|(i, e)| match scope::check_entry(i, e) {
                Ok((_, c)) => json!(c),
                Err(err) => json!({ "net": e.net, "label": e.label, "public": e.public, "error": serde_json::from_str::<Value>(&err.to_json()).unwrap_or(Value::Null) }),
            })
            .collect();
        json!({ "entries": entries, "confirmed": s.confirmed, "confirmed_at": s.confirmed_at, "defaults": Scope::default().entries })
    }

    fn scope_save(&self, args: &Value) -> Result<Value> {
        let entries: Vec<Entry> = need(args, "entries")?;
        let confirm: bool = arg(args, "confirm")?.unwrap_or(false);
        let checked = Scope::validate(&entries)?;
        let entries: Vec<Entry> = checked
            .iter()
            .map(|c| Entry {
                net: c.net.clone(),
                label: c.label.clone(),
                public: c.public,
            })
            .collect();
        let s = Scope {
            entries,
            confirmed: confirm,
            confirmed_at: confirm.then(now_ms),
        };
        let _g = self.guard();
        store::set_setting(&self.db()?, "scope", &s)?;
        Ok(self.scope_view(&s))
    }

    fn scope_test(&self, target: &str) -> Result<Value> {
        let sc = self.scope()?;
        let (all, via) = probe::resolve(target)?;
        let rows: Vec<Value> = all
            .iter()
            .map(|ip| {
                let r = sc.check(*ip);
                json!({
                    "ip": ip.to_string(),
                    "class": scope::classify(*ip),
                    "allowed": r.is_ok(),
                    "reason": r.err().map(|e| e.code),
                })
            })
            .collect();
        Ok(json!({ "target": target, "via": via, "addresses": rows, "confirmed": sc.confirmed }))
    }

    fn targets(&self) -> Result<Value> {
        let c = self.db()?;
        let now = now_ms();
        let day = now - 86_400_000;
        let mut out = Vec::new();
        for t in store::targets(&c)? {
            let a = store::availability(&c, t.id, day)?;
            let next = if t.monitor && self.mon.on.load(Ordering::Relaxed) {
                Some(
                    a.last_at
                        .map(|l| l + t.interval_s as i64 * 1000)
                        .unwrap_or(now)
                        .max(now),
                )
            } else {
                None
            };
            out.push(json!({ "target": t, "day": a, "next_check": next }));
        }
        Ok(json!(out))
    }

    fn target_save(&self, args: &Value) -> Result<Value> {
        let mut t: Target = need(args, "target")?;
        t.name = t.name.trim().to_string();
        t.address = t.address.trim().to_string();
        if t.name.is_empty() {
            return Err(Error::required("name"));
        }
        check_len("name", &t.name, 80)?;
        check_len("notes", &t.notes, 500)?;
        if t.address.is_empty() {
            return Err(Error::required("address"));
        }
        if IpAddr::from_str(&t.address).is_err()
            && !probe::valid_host(t.address.trim_end_matches('.'))
        {
            return Err(Error::new(
                "bad_target",
                format!("{} is not an IP address or host name", t.address),
            )
            .with("target", t.address.clone()));
        }
        if let Ok(ip) = IpAddr::from_str(&t.address) {
            if scope::classify(ip) == scope::Class::Forbidden {
                return Err(
                    Error::new("forbidden_target", format!("{ip} cannot be a target"))
                        .with("ip", ip.to_string()),
                );
            }
        }
        t.ports = clean_ports(&t.ports)?;
        if !(limits::MIN_MONITOR_INTERVAL_S..=limits::MAX_MONITOR_INTERVAL_S)
            .contains(&t.interval_s)
        {
            return Err(Error::new(
                "limit_range",
                format!(
                    "interval must be between {} and {} seconds",
                    limits::MIN_MONITOR_INTERVAL_S,
                    limits::MAX_MONITOR_INTERVAL_S
                ),
            )
            .with("field", "interval_s")
            .with("min", limits::MIN_MONITOR_INTERVAL_S)
            .with("max", limits::MAX_MONITOR_INTERVAL_S));
        }
        let c = self.db()?;
        let id = store::save_target(&c, &t)?;
        Ok(json!({ "id": id, "target": store::target(&c, id)? }))
    }

    pub fn check_target(
        &self,
        target_id: Option<i64>,
        address: &str,
        ports: &[u16],
    ) -> Result<CheckResult> {
        let ports = clean_ports(ports)?;
        let at = now_ms();
        let resolved = match self.resolve(address) {
            Ok(r) => r,
            Err(e) if e.code == "resolve_failed" && target_id.is_some() => {
                let c = self.db()?;
                let id = store::insert_check(
                    &c,
                    at,
                    target_id,
                    address,
                    None,
                    false,
                    None,
                    None,
                    Some("resolve_failed"),
                    &[],
                )?;
                return Ok(CheckResult {
                    check_id: Some(id),
                    target_id,
                    address: address.into(),
                    resolved: None,
                    at,
                    up: false,
                    rtt_ms: None,
                    method: String::new(),
                    probes: vec![],
                    error: Some("resolve_failed".into()),
                });
            }
            Err(e) => return Err(e),
        };
        let ip = resolved.ip;
        let icmp = probe::icmp_usable(ip);
        if !icmp && ports.is_empty() {
            return Err(Error::new("no_method", "ICMP is not available here and no service port is set; add a port for a TCP connect check")
                .with("reason", probe::icmp_status().reason.unwrap_or("icmp_ipv6")));
        }
        let to = self.timeout();
        let mut probes = Vec::new();
        if icmp {
            probes.push(probe::ping(&self.lim, ip, to));
        }
        for p in &ports {
            probes.push(probe::tcp_connect(&self.lim, ip, *p, to));
        }
        let up = probes.iter().any(|p| p.ok);
        let rtt = probes
            .iter()
            .find(|p| p.method == "icmp" && p.ok)
            .and_then(|p| p.rtt_ms)
            .or_else(|| {
                probes
                    .iter()
                    .filter(|p| p.ok)
                    .filter_map(|p| p.rtt_ms)
                    .reduce(f64::min)
            });
        let method = match (icmp, ports.is_empty()) {
            (true, true) => "icmp",
            (true, false) => "icmp+tcp",
            _ => "tcp",
        };
        let c = self.db()?;
        let id = store::insert_check(
            &c,
            at,
            target_id,
            address,
            Some(&ip.to_string()),
            up,
            rtt,
            Some(method),
            None,
            &probes,
        )?;
        store::upsert_device(&c, &ip.to_string(), None, None, "check", at)?;
        store::set_device_check(&c, &ip.to_string(), at, up, rtt, method)?;
        Ok(CheckResult {
            check_id: Some(id),
            target_id,
            address: address.into(),
            resolved: Some(resolved),
            at,
            up,
            rtt_ms: rtt,
            method: method.into(),
            probes,
            error: None,
        })
    }

    fn target_or_address(&self, args: &Value) -> Result<(Option<i64>, String, Vec<u16>)> {
        if let Some(id) = arg::<i64>(args, "id")? {
            let t = store::target(&self.db()?, id)?;
            return Ok((Some(id), t.address, t.ports));
        }
        let ports: Vec<u16> = arg(args, "ports")?.unwrap_or_default();
        Ok((None, text(args, "address")?, ports))
    }

    fn check(&self, args: &Value) -> Result<CheckResult> {
        let (id, addr, ports) = self.target_or_address(args)?;
        self.check_target(id, &addr, &ports)
    }

    fn latency(&self, args: &Value) -> Result<Value> {
        let (id, addr, ports) = self.target_or_address(args)?;
        let count: u32 = arg(args, "count")?.unwrap_or(5);
        if !(1..=limits::MAX_LATENCY_COUNT).contains(&count) {
            return Err(Error::new(
                "limit_range",
                format!("count must be between 1 and {}", limits::MAX_LATENCY_COUNT),
            )
            .with("field", "count")
            .with("min", 1)
            .with("max", limits::MAX_LATENCY_COUNT));
        }
        let port: Option<u16> = arg(args, "port")?;
        let method: String = arg(args, "method")?.unwrap_or_else(|| "auto".into());
        let r = self.resolve(&addr)?;
        let use_icmp = match method.as_str() {
            "icmp" => {
                if !probe::icmp_usable(r.ip) {
                    return Err(Error::new("icmp_unavailable", "ICMP is not available here")
                        .with("reason", probe::icmp_status().reason.unwrap_or("icmp_ipv6")));
                }
                true
            }
            "tcp" => false,
            "auto" => probe::icmp_usable(r.ip),
            m => return Err(Error::invalid("method", format!("unknown method {m}"))),
        };
        let port = port.or(ports.first().copied());
        if !use_icmp && port.is_none() {
            return Err(Error::new("no_method", "ICMP is not available here and no service port is set; add a port for a TCP connect check")
                .with("reason", probe::icmp_status().reason.unwrap_or("icmp_ipv6")));
        }
        let to = self.timeout();
        let samples: Vec<Probe> = (0..count)
            .map(|_| {
                if use_icmp {
                    probe::ping(&self.lim, r.ip, to)
                } else {
                    probe::tcp_connect(&self.lim, r.ip, port.unwrap_or(0), to)
                }
            })
            .collect();
        let stats = probe::stats(&samples);
        let out = json!({
            "target_id": id, "address": addr, "ip": r.ip.to_string(), "method": if use_icmp { "icmp" } else { "tcp" },
            "port": if use_icmp { None } else { port }, "samples": samples, "stats": stats, "at": now_ms(),
            "icmp": probe::icmp_status(),
        });
        let sum = format!(
            "{} {}: {}/{} avg {}",
            out["method"].as_str().unwrap_or(""),
            r.ip,
            stats.received,
            stats.sent,
            stats
                .avg_ms
                .map(|a| format!("{a} ms"))
                .unwrap_or_else(|| "–".into())
        );
        store::log(&self.db()?, "latency", &addr, &sum, &out)?;
        Ok(out)
    }

    fn history(&self, args: &Value) -> Result<Value> {
        let id: i64 = need(args, "id")?;
        let range: String = arg(args, "range")?.unwrap_or_else(|| "24h".into());
        let now = now_ms();
        let from = since(&range, now)?;
        let c = self.db()?;
        let t = store::target(&c, id)?;
        Ok(json!({
            "target": t,
            "range": range,
            "from": from,
            "to": now,
            "checks": store::checks(&c, id, from, 5000)?,
            "availability": store::availability(&c, id, from)?,
        }))
    }

    fn trace(&self, args: &Value) -> Result<Value> {
        let (id, addr, _) = self.target_or_address(args)?;
        let hops: u8 = arg(args, "max_hops")?.unwrap_or(limits::MAX_HOPS);
        if !(1..=limits::MAX_HOPS).contains(&hops) {
            return Err(Error::new(
                "limit_range",
                format!("max_hops must be between 1 and {}", limits::MAX_HOPS),
            )
            .with("field", "max_hops")
            .with("min", 1)
            .with("max", limits::MAX_HOPS));
        }
        let r = self.resolve(&addr)?;
        let t = trace::run(
            &self.lim,
            &addr,
            r.ip,
            hops,
            self.timeout(),
            self.trace_port,
        )?;
        let sum = if let Some(u) = &t.unavailable {
            u.clone()
        } else {
            format!(
                "{} hops{}",
                t.hops.len(),
                if t.reached { "" } else { ", not reached" }
            )
        };
        let mut v = json!(t);
        v["target_id"] = json!(id);
        store::log(&self.db()?, "trace", &addr, &sum, &v)?;
        Ok(v)
    }

    fn dns_query(&self, args: &Value) -> Result<Value> {
        let server = dns::server_addr(&text(args, "server")?)?;
        self.scope()?.check(server.ip())?;
        let name = text(args, "name")?;
        let rtype: String = arg(args, "rtype")?.unwrap_or_else(|| "A".into());
        let r = dns::query(&self.lim, server, &name, &rtype, self.timeout())?;
        let sum = format!(
            "{} {} @{} → {} ({} answers)",
            r.name,
            r.rtype,
            r.server,
            r.rcode,
            r.answers.len()
        );
        store::log(&self.db()?, "dns", &r.server, &sum, &r)?;
        Ok(json!(r))
    }

    fn devices(&self) -> Result<Value> {
        let c = self.db()?;
        let now = now_ms();
        let n = local::neighbours();
        for d in &n.items {
            if d.mac.is_some() || d.state != "incomplete" {
                store::upsert_device(
                    &c,
                    &d.ip,
                    d.mac.as_deref(),
                    Some(&d.interface),
                    "neighbour",
                    now,
                )?;
            }
        }
        let sc = self.scope()?;
        let list: Vec<Value> = store::devices(&c)?
            .into_iter()
            .map(|d| {
                let ip = IpAddr::from_str(&d.ip).ok();
                let mut v = json!(d);
                v["class"] = json!(ip.map(scope::classify));
                v["in_scope"] = json!(ip.is_some_and(|i| sc.check(i).is_ok()));
                v["neighbour"] = json!(n
                    .items
                    .iter()
                    .find(|x| x.ip == d.ip)
                    .map(|x| x.state.clone()));
                v
            })
            .collect();
        Ok(
            json!({ "devices": list, "source": n.source, "unavailable": n.unavailable, "notes": n.notes }),
        )
    }

    fn device_check(&self, args: &Value) -> Result<Value> {
        let ips: Vec<String> = need(args, "ips")?;
        if ips.is_empty() || ips.len() > 64 {
            return Err(Error::invalid("ips", "between 1 and 64 addresses"));
        }
        let ports: Vec<u16> = clean_ports(&arg::<Vec<u16>>(args, "ports")?.unwrap_or_default())?;
        let sc = self.scope()?;
        let mut parsed = Vec::new();
        for s in &ips {
            let ip = IpAddr::from_str(s).map_err(|_| {
                Error::new("bad_target", format!("{s} is not an IP address"))
                    .with("target", s.clone())
            })?;
            sc.check(ip).map_err(|e| e.with("target", s.clone()))?;
            parsed.push(ip);
        }
        let mut out = Vec::new();
        for ip in parsed {
            out.push(json!(self.check_target(None, &ip.to_string(), &ports)?));
        }
        Ok(json!(out))
    }

    fn snmp(&self, cmd: &str, args: &Value) -> Result<Value> {
        let target = text(args, "target")?;
        let port: u16 = arg(args, "port")?.unwrap_or(161);
        let creds: snmp::Creds = need(args, "creds")?;
        let (_, addr) = self.scoped_addr(&target, port)?;
        let to = self.timeout();
        let (res, extra) = match cmd {
            "snmp_get" => {
                let oids: Vec<String> = arg(args, "oids")?
                    .unwrap_or_else(|| snmp::SYSTEM.iter().map(|(o, _)| o.to_string()).collect());
                (snmp::get(&self.lim, addr, &creds, &oids, to)?, Value::Null)
            }
            "snmp_walk" => {
                let root: String = arg(args, "root")?.unwrap_or_else(|| "1.3.6.1.2.1.1".into());
                let max: usize = arg(args, "max")?.unwrap_or(500);
                (
                    snmp::walk(&self.lim, addr, &creds, &root, max, to)?,
                    Value::Null,
                )
            }
            _ => {
                let r = snmp::walk(
                    &self.lim,
                    addr,
                    &creds,
                    snmp::IF_ENTRY,
                    limits::MAX_WALK,
                    to,
                )?;
                let rows = snmp::if_table(&r);
                (r, json!(rows))
            }
        };
        let sum = format!(
            "{} {} v{}: {} values, {} requests",
            res.op,
            res.root,
            res.version,
            res.varbinds.len(),
            res.requests
        );
        store::log(
            &self.db()?,
            "snmp",
            &res.target,
            &sum,
            &json!({ "op": res.op, "root": res.root, "count": res.varbinds.len(), "requests": res.requests, "complete": res.complete, "note": res.note }),
        )?;
        let mut v = json!(res);
        v["interfaces"] = extra;
        Ok(v)
    }

    fn bw_start(&self, args: &Value) -> Result<Value> {
        let bind: String = arg(args, "bind")?.unwrap_or_else(|| "127.0.0.1".into());
        let port: u16 = arg(args, "port")?.unwrap_or(bandwidth::DEFAULT_PORT);
        let ip = IpAddr::from_str(bind.trim())
            .map_err(|_| Error::invalid("bind", format!("{bind} is not an IP address")))?;
        let local_ok = ip.is_loopback()
            || ip.is_unspecified()
            || local::interfaces().iter().any(|i| {
                i.ipv4
                    .iter()
                    .chain(i.ipv6.iter())
                    .any(|a| a.ip == ip.to_string())
            });
        if !local_ok {
            return Err(Error::new(
                "bw_bind",
                format!("{ip} is not an address of this computer"),
            )
            .with("addr", ip.to_string())
            .with("detail", "not local"));
        }
        let mut g = self.bw.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(s) = g.take() {
            s.stop();
        }
        let code: String = arg(args, "code")?.unwrap_or_else(bandwidth::new_code);
        *g = Some(bandwidth::Server::start(SocketAddr::new(ip, port), code)?);
        drop(g);
        Ok(self.bw_status())
    }

    fn bw_status(&self) -> Value {
        let g = self.bw.lock().unwrap_or_else(|e| e.into_inner());
        match g.as_ref() {
            Some(s) => json!({ "running": true, "server": s.info() }),
            None => json!({ "running": false }),
        }
    }

    fn bw_run(&self, args: &Value) -> Result<Value> {
        let peer = text(args, "peer")?;
        let port: u16 = arg(args, "port")?.unwrap_or(bandwidth::DEFAULT_PORT);
        let code = text(args, "code")?;
        let mode: String = arg(args, "mode")?.unwrap_or_else(|| "up".into());
        let secs: u64 = arg(args, "secs")?.unwrap_or(5);
        let (_, addr) = self.scoped_addr(&peer, port)?;
        let r = bandwidth::run(&self.lim, addr, &code, &mode, secs, self.timeout())?;
        store::log(
            &self.db()?,
            "bandwidth",
            &r.peer,
            &format!("{} {} Mbit/s", r.mode, r.mbps),
            &r,
        )?;
        Ok(json!(r))
    }

    pub fn topology(&self) -> Result<topology::Topology> {
        let c = self.db()?;
        let ifs = local::interfaces();
        let routes = local::routes().items;
        let traces = store::logs(&c, Some("trace"), 500)?;
        let mut tinfo = Vec::new();
        for t in store::targets(&c)? {
            let a = store::availability(&c, t.id, 0)?;
            let tr = traces
                .iter()
                .find(|l| l.data["target_id"] == json!(t.id))
                .and_then(|l| serde_json::from_value::<trace::Trace>(l.data.clone()).ok())
                .filter(|t| t.unavailable.is_none());
            let ip = IpAddr::from_str(&t.address)
                .ok()
                .or_else(|| tr.as_ref().and_then(|x| IpAddr::from_str(&x.ip).ok()));
            tinfo.push(topology::TargetInfo {
                id: t.id,
                name: t.name,
                ip,
                up: a.last_up,
                trace: tr,
            });
        }
        let devs: Vec<topology::DeviceInfo> = store::devices(&c)?
            .into_iter()
            .filter(|d| d.source.contains("neighbour"))
            .filter_map(|d| {
                IpAddr::from_str(&d.ip).ok().map(|ip| topology::DeviceInfo {
                    ip,
                    label: if d.name.is_empty() {
                        d.ip.clone()
                    } else {
                        d.name.clone()
                    },
                    up: d.check_up,
                })
            })
            .collect();
        Ok(topology::build(&ifs, &routes, &tinfo, &devs))
    }

    pub fn netlog(&self, env: &Env) -> Result<Value> {
        let mut v = netlog::view(self, env)?;
        v["monitor"] = json!(self.mon.on.load(Ordering::Relaxed));
        Ok(v)
    }

    pub fn netlog_start(&self, env: &Env) -> Result<Value> {
        {
            let _g = self.guard();
            netlog::start(self, env)?;
        }
        self.set_monitor(true)?;
        self.netlog(env)
    }

    fn set_monitor(&self, on: bool) -> Result<()> {
        self.mon.on.store(on, Ordering::Relaxed);
        store::set_setting(&self.db()?, "monitor_on", &on)?;
        if on {
            self.start_monitor();
        }
        Ok(())
    }

    fn monitor_status(&self) -> Value {
        json!({
            "on": self.mon.on.load(Ordering::Relaxed),
            "running": self.mon.started.load(Ordering::Relaxed),
            "last_pass": *self.mon.last_pass.lock().unwrap_or_else(|e| e.into_inner()),
            "last_error": self.mon.last_error.lock().unwrap_or_else(|e| e.into_inner()).clone(),
            "min_interval_s": limits::MIN_MONITOR_INTERVAL_S,
        })
    }

    pub fn monitor_pass(&self, force: bool) -> Result<Vec<CheckResult>> {
        let c = self.db()?;
        let now = now_ms();
        let mut due = Vec::new();
        for t in store::targets(&c)?.into_iter().filter(|t| t.monitor) {
            let last = store::last_check_at(&c, t.id)?;
            if force
                || last.is_none_or(|l| {
                    l + (t.interval_s.max(limits::MIN_MONITOR_INTERVAL_S) as i64) * 1000 <= now
                })
            {
                due.push(t);
            }
        }
        drop(c);
        let mut out = Vec::new();
        let mut err = None;
        for t in due {
            match self.check_target(Some(t.id), &t.address, &t.ports) {
                Ok(r) => out.push(r),
                Err(e) => err = Some(format!("{}: {}", t.name, e.to_json())),
            }
        }
        *self.mon.last_pass.lock().unwrap_or_else(|e| e.into_inner()) = Some(now_ms());
        *self
            .mon
            .last_error
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = err;
        Ok(out)
    }

    pub fn start_monitor(&self) {
        if self.wait != Wait::Background || self.mon.started.swap(true, Ordering::SeqCst) {
            return;
        }
        let h = self.clone();
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_secs(2));
            if h.mon.on.load(Ordering::Relaxed) {
                let _ = h.monitor_pass(false);
            }
        });
    }

    pub fn data_dir(&self) -> &Path {
        &self.data
    }

    pub(crate) fn conn(&self) -> Result<Connection> {
        self.db()
    }
}
