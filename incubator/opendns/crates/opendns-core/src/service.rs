use crate::config::{self, Config, ListKind, LogMode};
use crate::db::{self, LogFilter};
use crate::domain::Pattern;
use crate::engine::{self, explain, Cached, Compiled, Who};
use crate::exposure;
use crate::filter::{list_file, Filters};
use crate::pause::{self, Pause, Pauses};
use crate::server::{key_path, read_status, status_path, Options, ServerHandle};
use crate::tls::Roots;
use crate::{now_ms, updater, Error, Result};
use hickory_proto::op::Message;
use hickory_proto::rr::{RData, RecordType};
use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use std::net::{IpAddr, SocketAddr, UdpSocket};
use std::path::PathBuf;
use std::str::FromStr;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

pub const STALE_MS: i64 = 15_000;

#[derive(Clone)]
pub struct Host {
    pub data: PathBuf,
    pub roots: Roots,
    pub can_serve: bool,
    server: Arc<Mutex<Option<ServerHandle>>>,
    lock: Arc<Mutex<()>>,
}

fn arg<T: DeserializeOwned>(args: &Value, key: &str) -> Result<Option<T>> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => serde_json::from_value(v.clone())
            .map(Some)
            .map_err(|e| Error::invalid(key, format!("{key}: {e}"))),
    }
}

fn need<T: DeserializeOwned>(args: &Value, key: &str) -> Result<T> {
    arg(args, key)?.ok_or_else(|| Error::required(key))
}

fn runtime() -> Result<tokio::runtime::Runtime> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| Error::new("io", e.to_string()))
}

fn bad_domain(name: &str) -> Error {
    Error::new("bad_domain", format!("not a domain: {name}")).with("value", name)
}

fn same_rule(a: &str, b: &str) -> bool {
    crate::domain::parse_rule(a) == crate::domain::parse_rule(b)
}

enum Asked {
    Client(IpAddr),
    Group(String),
}

impl Asked {
    fn from_args(args: &Value) -> Result<Asked> {
        let text = |key| -> Result<Option<String>> {
            Ok(arg::<String>(args, key)?
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty()))
        };
        if let Some(g) = text("group")? {
            return Ok(Asked::Group(g));
        }
        match text("client")? {
            Some(c) => c
                .parse()
                .map(Asked::Client)
                .map_err(|_| Error::invalid("client", "not an IP address")),
            None => Ok(Asked::Client(IpAddr::from([127, 0, 0, 1]))),
        }
    }

    fn explain(&self, c: &Compiled, name: &str, cached: &Cached) -> Result<engine::Explain> {
        let who = match self {
            Asked::Client(ip) => Who::Client(*ip),
            Asked::Group(g) if c.group_by_id(g).is_none() => {
                return Err(Error::not_found("group", g))
            }
            Asked::Group(g) => Who::Group(g),
        };
        explain(c, name, &who, cached).ok_or_else(|| bad_domain(name))
    }
}

fn reachable(mut a: SocketAddr) -> SocketAddr {
    if a.ip().is_unspecified() {
        a.set_ip(if a.is_ipv4() {
            IpAddr::from([127, 0, 0, 1])
        } else {
            IpAddr::from([0u16, 0, 0, 0, 0, 0, 0, 1])
        });
    }
    a
}

fn exchange(target: SocketAddr, q: &Message, timeout: Duration) -> Result<Message> {
    let bind: SocketAddr = if target.is_ipv4() {
        ([0, 0, 0, 0], 0).into()
    } else {
        ([0u16; 8], 0).into()
    };
    let io = |e: std::io::Error| Error::new("io", e.to_string());
    let s = UdpSocket::bind(bind).map_err(io)?;
    s.set_read_timeout(Some(timeout)).map_err(io)?;
    let bytes = q.to_vec().map_err(|e| Error::new("io", e.to_string()))?;
    s.send_to(&bytes, target)
        .map_err(|e| Error::new("lookup_failed", e.to_string()))?;
    let mut buf = vec![0u8; 4096];
    let n = loop {
        let (n, from) = s.recv_from(&mut buf).map_err(|_| {
            Error::new(
                "lookup_timeout",
                format!(
                    "no answer from the DNS service within {} s",
                    timeout.as_secs()
                ),
            )
        })?;
        if from == target {
            break n;
        }
    };
    Message::from_vec(&buf[..n]).map_err(|e| Error::new("lookup_failed", e.to_string()))
}

impl Host {
    pub fn new(data: PathBuf, roots: Roots, can_serve: bool) -> Host {
        Host {
            data,
            roots,
            can_serve,
            server: Arc::new(Mutex::new(None)),
            lock: Arc::new(Mutex::new(())),
        }
    }

    pub fn system(data: PathBuf, can_serve: bool) -> Host {
        Host::new(data, Roots::system(), can_serve)
    }

    fn server(&self) -> MutexGuard<'_, Option<ServerHandle>> {
        self.server.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn guard(&self) -> MutexGuard<'_, ()> {
        self.lock.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn dispatch(&self, cmd: &str, args: &Value) -> std::result::Result<Value, String> {
        self.run(cmd, args).map_err(|e| e.to_json())
    }

    pub fn run(&self, cmd: &str, args: &Value) -> Result<Value> {
        match cmd {
            "info" => Ok(self.info()),
            "status" => self.status(),
            "config" => Ok(serde_json::to_value(config::load(&self.data)?).unwrap_or(Value::Null)),
            "save_config" => {
                let c: Config = need(args, "config")?;
                let rev: Option<u64> = arg(args, "revision")?;
                self.save(&c, rev)
            }
            "validate_config" => {
                let c: Config = need(args, "config")?;
                match config::validate(&c) {
                    Ok(()) => Ok(json!({ "ok": true })),
                    Err(e) => Ok(json!({ "ok": false, "error": e.to_value() })),
                }
            }
            "add_rule" | "remove_rule" => {
                let kind: String = need(args, "kind")?;
                let rule: String = need(args, "rule")?;
                self.rule(cmd == "add_rule", &kind, &rule)
            }
            "lists" => self.lists(),
            "update_lists" => {
                let id: Option<String> = arg(args, "id")?;
                self.update_lists(id.as_deref())
            }
            "querylog" => {
                let f: LogFilter = arg(args, "filter")?.unwrap_or_default();
                let c = db::open(&self.data)?;
                Ok(json!({ "rows": db::query_log(&c, &f)?, "total": db::log_count(&c)? }))
            }
            "stats" => {
                let hours: i64 = arg(args, "hours")?.unwrap_or(24);
                let top: usize = arg(args, "top")?.unwrap_or(20);
                let c = db::open(&self.data)?;
                Ok(
                    serde_json::to_value(db::stats(&c, hours, now_ms(), top.min(200))?)
                        .unwrap_or(Value::Null),
                )
            }
            "clear_log" => {
                let stats: bool = arg(args, "stats")?.unwrap_or(false);
                let c = db::open(&self.data)?;
                let n = c.execute("DELETE FROM querylog", []).map_err(Error::db)?;
                let s = if stats {
                    c.execute("DELETE FROM stats", []).map_err(Error::db)?
                } else {
                    0
                };
                Ok(json!({ "log_rows": n, "stats_rows": s }))
            }
            "explain" => {
                let name: String = need(args, "name")?;
                let who = Asked::from_args(args)?;
                self.explain(&name, &who)
            }
            "preview_rule" => {
                let kind: String = need(args, "kind")?;
                let name: String = need(args, "name")?;
                let who = Asked::from_args(args)?;
                self.preview_rule(&kind, &name, &who)
            }
            "recent_blocked" => {
                let limit: usize = arg(args, "limit")?.unwrap_or(20);
                let cfg = config::load(&self.data)?;
                if cfg.privacy.log_mode == LogMode::Off {
                    return Ok(json!({ "log": false, "rows": [] }));
                }
                let c = db::open(&self.data)?;
                Ok(json!({ "log": true, "rows": db::recent_blocked(&c, limit)? }))
            }
            "pause" => {
                let length: String = need(args, "length")?;
                let group: Option<String> = arg(args, "group")?;
                self.pause(group.as_deref(), &length)
            }
            "resume" => {
                let group: Option<String> = arg(args, "group")?;
                pause::resume(&self.data, group.as_deref())?;
                self.pauses_changed()
            }
            "lookup" => {
                let name: String = need(args, "name")?;
                let t: String = arg(args, "type")?.unwrap_or_else(|| "A".into());
                self.lookup(&name, &t)
            }
            "start" => self.start(),
            "stop" => self.stop(),
            "presets" => Ok(presets()),
            _ => Err(
                Error::new("unknown_command", format!("unknown command {cmd}")).with("cmd", cmd),
            ),
        }
    }

    fn pause(&self, group: Option<&str>, length: &str) -> Result<Value> {
        let group = group.unwrap_or(pause::ALL);
        let cfg = config::load(&self.data)?;
        if group != pause::ALL && group != "default" && !cfg.groups.iter().any(|g| g.id == group) {
            return Err(Error::not_found("group", group));
        }
        pause::start(&self.data, group, length, now_ms())?;
        self.pauses_changed()
    }

    fn pauses_changed(&self) -> Result<Value> {
        if let Some(h) = self.server().as_ref() {
            h.sync_pauses();
        }
        Ok(json!({ "pauses": self.active_pauses(&config::load(&self.data)?) }))
    }

    fn active_pauses(&self, cfg: &Config) -> Vec<Value> {
        let now = now_ms();
        let known = |p: &Pause| {
            p.group == pause::ALL
                || p.group == "default"
                || cfg.groups.iter().any(|g| g.id == p.group)
        };
        pause::load(&self.data)
            .iter()
            .filter(|p| known(p))
            .filter_map(|p| {
                let left = p.left(now)?;
                Some(json!({ "group": p.group, "until": p.until, "left_ms": left }))
            })
            .collect()
    }

    fn explain(&self, name: &str, who: &Asked) -> Result<Value> {
        let cached = self.cached_names(name);
        let running = self.server().as_ref().map(|h| h.engine.state());
        let c = match running {
            Some(c) => c,
            None => {
                let cfg = config::load(&self.data)?;
                let filters = Filters::load(&self.data, &cfg);
                let pauses = Pauses::default();
                pauses.set(pause::load(&self.data), now_ms(), Instant::now());
                Arc::new(Compiled::new(cfg, filters, Arc::new(pauses)))
            }
        };
        let e = who.explain(&c, name, &cached)?;
        Ok(serde_json::to_value(e).unwrap_or(Value::Null))
    }

    fn preview_rule(&self, kind: &str, name: &str, who: &Asked) -> Result<Value> {
        let rule = crate::domain::normalize(name).ok_or_else(|| bad_domain(name))?;
        let cached = self.cached_names(&rule);
        let mut cfg = config::load(&self.data)?;
        let compile =
            |cfg, filters| Compiled::new(cfg, Arc::new(filters), Arc::new(Pauses::default()));
        let c = compile(cfg.clone(), Filters::read(&self.data, &cfg));
        let before = who.explain(&c, &rule, &cached)?;
        let mut filters =
            Arc::try_unwrap(c.filters).map_err(|_| Error::new("io", "filters in use"))?;
        let (own, set, against) = match kind {
            "block" => (
                &mut cfg.rules.block,
                &mut filters.user_block,
                ListKind::Allow,
            ),
            "allow" => (
                &mut cfg.rules.allow,
                &mut filters.user_allow,
                ListKind::Block,
            ),
            _ => return Err(Error::invalid("kind", "block or allow")),
        };
        let exists = own.iter().any(|r| same_rule(r, &rule));
        own.push(rule.clone());
        set.insert_rule(&rule);
        let below = filters.rules_below(&rule, against);
        let after = who.explain(&compile(cfg, filters), &rule, &cached)?;
        Ok(
            json!({ "kind": kind, "rule": rule, "exists": exists, "before": before, "after": after, "below": below }),
        )
    }

    fn cached_names(&self, name: &str) -> Cached {
        let Some(n) = crate::domain::normalize(name) else {
            return Cached::Unavailable;
        };
        if let Some(h) = self.server().as_ref() {
            return h.engine.cached_names(&n);
        }
        let ask = || -> Option<Cached> {
            let key = std::fs::read(key_path(&self.data)).ok()?;
            let q = engine::cached_names_query(&n, &key)?;
            let m = exchange(self.target().ok()?, &q, Duration::from_secs(1)).ok()?;
            match engine::rcode_name(m.metadata.response_code).as_str() {
                "NOERROR" if !m.metadata.truncation => Some(Cached::Names(m.answers)),
                "NXDOMAIN" => Some(Cached::Missing),
                _ => None,
            }
        };
        ask().unwrap_or(Cached::Unavailable)
    }

    fn info(&self) -> Value {
        json!({
            "version": crate::VERSION,
            "data": self.data.display().to_string(),
            "config_file": config::config_path(&self.data).display().to_string(),
            "db_file": db::db_path(&self.data).display().to_string(),
            "status_file": status_path(&self.data).display().to_string(),
            "os": std::env::consts::OS,
            "can_serve": self.can_serve,
            "roots": crate::tls::root_source(),
        })
    }

    pub fn status(&self) -> Result<Value> {
        let cfg = config::load(&self.data);
        let (cfg_v, exposure_v) = match &cfg {
            Ok(c) => (
                json!({ "revision": c.revision, "listen": c.listen, "lists": c.lists.len(), "records": c.records.len(),
                        "groups": c.groups.len(), "upstreams": c.upstreams.iter().filter(|u| u.enabled).count(),
                        "log_mode": c.privacy.log_mode, "blocking": c.blocking.enabled }),
                match exposure::check(&c.listen, &c.exposure, false) {
                    Ok(s) => json!({ "ok": true, "summary": s }),
                    Err(e) => json!({ "ok": false, "error": e.to_value() }),
                },
            ),
            Err(e) => (json!({ "error": e.to_value() }), Value::Null),
        };
        let now = now_ms();
        let (mode, live) = if let Some(h) = self.server().as_ref() {
            ("in_process", Some(h.status()))
        } else {
            match read_status(&self.data) {
                Some(s) if s["heartbeat"].as_i64().is_some_and(|h| now - h < STALE_MS) => {
                    ("external", Some(s))
                }
                Some(s) => ("stale", Some(s)),
                None => ("stopped", None),
            }
        };
        let log_rows = db::open(&self.data).and_then(|c| db::log_count(&c)).ok();
        Ok(json!({
            "mode": mode,
            "server": live,
            "config": cfg_v,
            "exposure": exposure_v,
            "pauses": cfg.as_ref().map(|c| self.active_pauses(c)).unwrap_or_default(),
            "log_rows": log_rows,
            "now": now,
            "can_serve": self.can_serve,
        }))
    }

    fn save(&self, c: &Config, rev: Option<u64>) -> Result<Value> {
        let _g = self.guard();
        let saved = config::save(&self.data, c, rev)?;
        self.purge_lists(&saved);
        if let Some(h) = self.server().as_ref() {
            let _ = h.reload_now();
        }
        Ok(serde_json::to_value(saved).unwrap_or(Value::Null))
    }

    fn purge_lists(&self, c: &Config) {
        let dir = self.data.join("lists");
        let Ok(rd) = std::fs::read_dir(&dir) else {
            return;
        };
        let conn = db::open(&self.data).ok();
        for e in rd.flatten() {
            let p = e.path();
            if p.extension().and_then(|x| x.to_str()) != Some("txt") {
                continue;
            }
            let id = p
                .file_stem()
                .and_then(|x| x.to_str())
                .unwrap_or("")
                .to_string();
            if !c.lists.iter().any(|l| l.id == id) {
                let _ = std::fs::remove_file(&p);
                if let Some(c) = &conn {
                    let _ = db::delete_list_state(c, &id);
                }
            }
        }
    }

    fn rule(&self, add: bool, kind: &str, rule: &str) -> Result<Value> {
        let mut c = config::load(&self.data)?;
        let (n, p) = crate::domain::parse_rule(rule).ok_or_else(|| bad_domain(rule))?;
        let n = match p {
            Pattern::SubdomainsOnly => format!("*.{n}"),
            _ => n,
        };
        let v = match kind {
            "block" => &mut c.rules.block,
            "allow" => &mut c.rules.allow,
            _ => return Err(Error::invalid("kind", "block or allow")),
        };
        let same = |r: &String| same_rule(r, &n);
        if add {
            if !v.iter().any(same) {
                v.push(n.clone());
            }
        } else {
            v.retain(|r| !same(r));
        }
        let rev = c.revision;
        self.save(&c, Some(rev))
    }

    fn lists(&self) -> Result<Value> {
        let c = config::load(&self.data)?;
        let conn = db::open(&self.data)?;
        let mut out = Vec::new();
        for l in &c.lists {
            let st = db::list_state(&conn, &l.id)?;
            out.push(
                json!({ "list": l, "state": st, "stored": list_file(&self.data, &l.id).exists() }),
            );
        }
        Ok(json!({ "lists": out, "updates": c.updates }))
    }

    fn update_lists(&self, id: Option<&str>) -> Result<Value> {
        let c = config::load(&self.data)?;
        if let Some(id) = id {
            if !c.lists.iter().any(|l| l.id == id) {
                return Err(Error::not_found("list", id));
            }
        }
        let rt = runtime()?;
        let r = rt.block_on(updater::update_all(&self.data, &c, &self.roots, id));
        if let Some(h) = self.server().as_ref() {
            let _ = h.reload_now();
        }
        Ok(json!({ "results": r }))
    }

    fn target(&self) -> Result<SocketAddr> {
        if let Some(h) = self.server().as_ref() {
            return Ok(reachable(h.udp_addr));
        }
        let s = read_status(&self.data)
            .filter(|s| {
                s["heartbeat"]
                    .as_i64()
                    .is_some_and(|h| now_ms() - h < STALE_MS)
            })
            .ok_or_else(|| Error::new("not_running", "the DNS service is not running"))?;
        s["udp"]
            .as_str()
            .and_then(|a| a.parse().ok())
            .map(reachable)
            .ok_or_else(|| Error::new("not_running", "the DNS service is not running"))
    }

    fn lookup(&self, name: &str, t: &str) -> Result<Value> {
        let target = self.target()?;
        let qtype = RecordType::from_str(&t.to_ascii_uppercase())
            .map_err(|_| Error::invalid("type", "unknown record type"))?;
        let q = engine::client_query(name, qtype, Some(1232)).ok_or_else(|| bad_domain(name))?;
        let started = Instant::now();
        let m = exchange(target, &q, Duration::from_secs(5))?;
        Ok(json!({
            "server": target.to_string(),
            "rcode": engine::rcode_name(m.metadata.response_code),
            "authoritative": m.metadata.authoritative,
            "truncated": m.metadata.truncation,
            "elapsed_ms": started.elapsed().as_secs_f64() * 1000.0,
            "answers": m.answers.iter().map(|r| json!({
                "name": r.name.to_ascii(),
                "type": r.record_type().to_string(),
                "ttl": r.ttl,
                "data": rdata_text(&r.data),
            })).collect::<Vec<_>>(),
        }))
    }

    fn start(&self) -> Result<Value> {
        if !self.can_serve {
            return Err(Error::new(
                "desktop_only",
                "run `opendns serve` to start the service from the command line",
            ));
        }
        let mut g = self.server();
        if g.is_some() {
            return Err(Error::new(
                "already_running",
                "the DNS service is already running",
            ));
        }
        if read_status(&self.data).is_some_and(|s| {
            s["heartbeat"]
                .as_i64()
                .is_some_and(|h| now_ms() - h < STALE_MS)
        }) {
            return Err(Error::new(
                "already_running",
                "another OpenDNS service uses this data folder",
            ));
        }
        let opts = Options {
            roots: self.roots.clone(),
            ..Options::service()
        };
        let h = ServerHandle::start(&self.data, opts)?;
        let s = h.status();
        *g = Some(h);
        Ok(s)
    }

    fn stop(&self) -> Result<Value> {
        let h = self.server().take();
        match h {
            Some(h) => {
                h.stop();
                Ok(json!({ "stopped": true }))
            }
            None => Err(Error::new(
                "not_running",
                "the DNS service is not running in this app",
            )),
        }
    }

    pub fn shutdown(&self) {
        if let Some(h) = self.server().take() {
            h.stop();
        }
    }
}

pub fn rdata_text(d: &RData) -> String {
    match d {
        RData::A(a) => a.0.to_string(),
        RData::AAAA(a) => a.0.to_string(),
        RData::CNAME(c) => c.0.to_ascii(),
        RData::PTR(p) => p.0.to_ascii(),
        other => other.to_string(),
    }
}

pub fn presets() -> Value {
    json!({
        "lists": [
            { "id": "stevenblack-hosts", "name": "StevenBlack Unified hosts", "category": "ads", "kind": "block",
              "url": "https://raw.githubusercontent.com/StevenBlack/hosts/master/hosts", "format": "hosts", "licence": "MIT" },
            { "id": "adguard-dns", "name": "AdGuard DNS filter", "category": "ads", "kind": "block",
              "url": "https://adguardteam.github.io/AdGuardSDNSFilter/Filters/filter.txt", "format": "adblock", "licence": "GPL-3.0" },
            { "id": "hagezi-light", "name": "HaGeZi Multi LIGHT", "category": "ads", "kind": "block",
              "url": "https://raw.githubusercontent.com/hagezi/dns-blocklists/main/domains/light.txt", "format": "domains", "licence": "GPL-3.0" },
            { "id": "easyprivacy", "name": "EasyPrivacy", "category": "tracking", "kind": "block",
              "url": "https://easylist.to/easylist/easyprivacy.txt", "format": "adblock", "licence": "GPL-3.0-or-later / CC BY-SA 3.0" },
            { "id": "urlhaus-hosts", "name": "URLhaus malware hosts (abuse.ch)", "category": "malware", "kind": "block",
              "url": "https://urlhaus.abuse.ch/downloads/hostfile/", "format": "hosts", "licence": "CC0-1.0" }
        ],
        "upstreams": [
            { "id": "quad9-dot", "name": "Quad9 (DNS-over-TLS)", "kind": "tls", "address": "9.9.9.9:853", "server_name": "dns.quad9.net" },
            { "id": "quad9-doh", "name": "Quad9 (DNS-over-HTTPS)", "kind": "https", "url": "https://dns.quad9.net/dns-query", "bootstrap": "149.112.112.112" },
            { "id": "cloudflare-dot", "name": "Cloudflare (DNS-over-TLS)", "kind": "tls", "address": "1.1.1.1:853", "server_name": "cloudflare-dns.com" },
            { "id": "cloudflare-doh", "name": "Cloudflare (DNS-over-HTTPS)", "kind": "https", "url": "https://cloudflare-dns.com/dns-query", "bootstrap": "1.1.1.1" },
            { "id": "mullvad-dot", "name": "Mullvad (DNS-over-TLS)", "kind": "tls", "address": "194.242.2.2:853", "server_name": "dns.mullvad.net" },
            { "id": "digiges-dot", "name": "Digitale Gesellschaft (DNS-over-TLS)", "kind": "tls", "address": "185.95.218.42:853", "server_name": "dns.digitale-gesellschaft.ch" }
        ]
    })
}
