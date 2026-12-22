use crate::cache::{self, Cache};
use crate::config::{
    AnyPolicy, BlockMode, Category, Config, GroupPolicy, LocalRecord, Privacy, RecordType as RT,
};
use crate::db::{Event, Logger, Outcome};
use crate::domain;
use crate::exposure::{canonical, parse_net, Acl};
use crate::filter::{Check, Decision, Filters};
use crate::now_ms;
use crate::pause::Pauses;
use crate::tls::Roots;
use crate::upstream::{build_query, HealthView, Upstreams};
use hickory_proto::op::{Edns, Message, MessageType, OpCode, Query, ResponseCode};
use hickory_proto::rr::rdata::opt::{EdnsCode, EdnsOption};
use hickory_proto::rr::rdata::{A, AAAA, CNAME, HINFO, PTR};
use hickory_proto::rr::{DNSClass, Name, RData, Record, RecordType};
use ipnet::IpNet;
use serde::Serialize;
use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Proto {
    Udp,
    Tcp,
}

impl Proto {
    fn as_str(self) -> &'static str {
        match self {
            Proto::Udp => "udp",
            Proto::Tcp => "tcp",
        }
    }
}

#[derive(Default)]
pub struct Counters {
    pub total: AtomicU64,
    pub forwarded: AtomicU64,
    pub cached: AtomicU64,
    pub blocked: AtomicU64,
    pub local: AtomicU64,
    pub refused: AtomicU64,
    pub rate_limited: AtomicU64,
    pub failed: AtomicU64,
    pub rejected: AtomicU64,
    pub malformed: AtomicU64,
    pub truncated: AtomicU64,
}

#[derive(Debug, Clone, Serialize, PartialEq, Default)]
pub struct CountersView {
    pub total: u64,
    pub forwarded: u64,
    pub cached: u64,
    pub blocked: u64,
    pub local: u64,
    pub refused: u64,
    pub rate_limited: u64,
    pub failed: u64,
    pub rejected: u64,
    pub malformed: u64,
    pub truncated: u64,
}

impl Counters {
    pub fn view(&self) -> CountersView {
        let g = |a: &AtomicU64| a.load(Ordering::Relaxed);
        CountersView {
            total: g(&self.total),
            forwarded: g(&self.forwarded),
            cached: g(&self.cached),
            blocked: g(&self.blocked),
            local: g(&self.local),
            refused: g(&self.refused),
            rate_limited: g(&self.rate_limited),
            failed: g(&self.failed),
            rejected: g(&self.rejected),
            malformed: g(&self.malformed),
            truncated: g(&self.truncated),
        }
    }
    fn count(&self, o: Outcome) {
        let c = match o {
            Outcome::Forwarded => &self.forwarded,
            Outcome::Cached => &self.cached,
            Outcome::Blocked => &self.blocked,
            Outcome::Local => &self.local,
            Outcome::Refused => &self.refused,
            Outcome::RateLimited => &self.rate_limited,
            Outcome::Failed => &self.failed,
            Outcome::Rejected => &self.rejected,
        };
        c.fetch_add(1, Ordering::Relaxed);
    }
}

pub struct Compiled {
    pub cfg: Config,
    pub acl: Acl,
    pub groups: Vec<(String, Vec<IpNet>, GroupPolicy)>,
    pub filters: Arc<Filters>,
    pub records: HashMap<String, Vec<LocalRecord>>,
    pub ptr: HashMap<String, String>,
    pub pauses: Arc<Pauses>,
}

pub fn reverse_name(ip: IpAddr) -> String {
    match ip {
        IpAddr::V4(v) => {
            let o = v.octets();
            format!("{}.{}.{}.{}.in-addr.arpa", o[3], o[2], o[1], o[0])
        }
        IpAddr::V6(v) => {
            let mut s = String::new();
            for b in v.octets().iter().rev() {
                s.push_str(&format!("{:x}.{:x}.", b & 0xf, b >> 4));
            }
            s.push_str("ip6.arpa");
            s
        }
    }
}

impl Compiled {
    pub fn new(cfg: Config, filters: Arc<Filters>, pauses: Arc<Pauses>) -> Compiled {
        let mut records: HashMap<String, Vec<LocalRecord>> = HashMap::new();
        let mut ptr = HashMap::new();
        for r in &cfg.records {
            if let Some(n) = domain::normalize(&r.name) {
                if r.rtype != RT::CNAME {
                    if let Ok(ip) = r.value.trim().parse::<IpAddr>() {
                        ptr.entry(reverse_name(ip)).or_insert_with(|| n.clone());
                    }
                }
                records.entry(n).or_default().push(r.clone());
            }
        }
        let groups = cfg
            .groups
            .iter()
            .map(|g| {
                (
                    g.id.clone(),
                    g.clients.iter().filter_map(|c| parse_net(c).ok()).collect(),
                    g.policy.clone(),
                )
            })
            .collect();
        Compiled {
            acl: Acl::new(&cfg.exposure),
            groups,
            filters,
            records,
            ptr,
            pauses,
            cfg,
        }
    }

    pub fn group_for(&self, ip: IpAddr) -> (&str, &GroupPolicy) {
        let ip = canonical(ip);
        for (id, nets, p) in &self.groups {
            if nets.iter().any(|n| n.contains(&ip)) {
                return (id, p);
            }
        }
        ("default", &self.cfg.default_group)
    }

    pub fn group_by_id(&self, id: &str) -> Option<(&str, &GroupPolicy)> {
        if id == "default" {
            return Some(("default", &self.cfg.default_group));
        }
        self.groups
            .iter()
            .find(|(g, _, _)| g == id)
            .map(|(g, _, p)| (g.as_str(), p))
    }

    pub fn decide(
        &self,
        name: &str,
        group: &str,
        policy: &GroupPolicy,
        on: &mut dyn FnMut(Step),
    ) -> Decision {
        if !self.cfg.blocking.enabled || !policy.blocking {
            on(Step::FilterOff {
                everywhere: !self.cfg.blocking.enabled,
            });
            return Decision::None;
        }
        if let Some(left_ms) = self.pauses.left(group) {
            on(Step::Paused { left_ms });
            return Decision::None;
        }
        self.filters.walk(name, &policy.categories, &mut |check| {
            on(Step::Rule { name, check })
        })
    }

    fn checks_targets(&self, group: &str, policy: &GroupPolicy, first: &Decision) -> bool {
        *first == Decision::None
            && self.cfg.blocking.cname_inspection
            && self.cfg.blocking.enabled
            && policy.blocking
            && self.pauses.left(group).is_none()
    }

    fn decide_targets(
        &self,
        name: &str,
        group: &str,
        policy: &GroupPolicy,
        first: &Decision,
        answers: &[Record],
        on: &mut dyn FnMut(Step),
    ) -> Decision {
        if !self.checks_targets(group, policy, first) {
            return Decision::None;
        }
        let mut seen = vec![name.to_string()];
        for r in answers {
            let target = match &r.data {
                RData::CNAME(c) => Some(name_of(&c.0)),
                _ => None,
            };
            for n in [Some(name_of(&r.name)), target].into_iter().flatten() {
                if seen.contains(&n) {
                    continue;
                }
                if let Decision::Blocked { by, rule, category } = self.decide(&n, group, policy, on)
                {
                    return Decision::Blocked {
                        by,
                        rule: format!("CNAME {n} → {rule}"),
                        category,
                    };
                }
                seen.push(n);
            }
        }
        Decision::None
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "step", rename_all = "snake_case")]
pub enum Step<'a> {
    FilterOff {
        everywhere: bool,
    },
    Paused {
        left_ms: i64,
    },
    Rule {
        name: &'a str,
        #[serde(flatten)]
        check: Check<'a>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Targets {
    NotNeeded,
    NotCached,
    Unavailable,
    None,
    Known,
}

#[derive(Debug, Clone)]
pub enum Cached {
    Unavailable,
    Missing,
    Names(Vec<Record>),
}

#[derive(Debug, Clone, Serialize)]
pub struct Explain {
    pub name: String,
    pub client: Option<String>,
    pub allowed_client: bool,
    pub group: String,
    pub blocking: bool,
    pub categories: Vec<Category>,
    pub local: Vec<LocalRecord>,
    pub decision: Decision,
    pub steps: Vec<serde_json::Value>,
    pub targets: Targets,
}

pub enum Who<'a> {
    Client(IpAddr),
    Group(&'a str),
}

pub fn explain(c: &Compiled, name: &str, who: &Who, cached: &Cached) -> Option<Explain> {
    let n = domain::normalize(name)?;
    let (g, p) = match who {
        Who::Client(ip) => c.group_for(*ip),
        Who::Group(id) => c.group_by_id(id)?,
    };
    let client = match who {
        Who::Client(ip) => Some(canonical(*ip)),
        Who::Group(_) => None,
    };
    let mut e = Explain {
        local: c.records.get(&n).cloned().unwrap_or_default(),
        decision: Decision::None,
        client: client.map(|ip| ip.to_string()),
        allowed_client: client.is_none_or(|ip| c.acl.allows(ip)),
        group: g.to_string(),
        blocking: c.cfg.blocking.enabled && p.blocking,
        categories: p.categories.clone(),
        steps: Vec::new(),
        targets: Targets::NotNeeded,
        name: n,
    };
    let mut steps = Vec::new();
    let mut on = |s: Step| steps.push(serde_json::to_value(s).unwrap_or_default());
    e.decision = c.decide(&e.name, g, p, &mut on);
    let forwarded = e.allowed_client && e.local.is_empty();
    if forwarded && c.checks_targets(g, p, &e.decision) {
        match cached {
            Cached::Unavailable => e.targets = Targets::Unavailable,
            Cached::Missing => e.targets = Targets::NotCached,
            Cached::Names(r) => {
                e.targets = if r.is_empty() {
                    Targets::None
                } else {
                    Targets::Known
                };
                e.decision = c.decide_targets(&e.name, g, p, &e.decision, r, &mut on);
            }
        }
    }
    e.steps = steps;
    Some(e)
}

const CONTROL_OPTION: u16 = 65001;
const MAX_CACHED_NAMES: usize = 16;

pub fn cached_names_query(name: &str, key: &[u8]) -> Option<Message> {
    let mut m = client_query(name, RecordType::TXT, Some(1232))?;
    m.queries[0].set_query_class(DNSClass::CH);
    if let Some(e) = m.edns.as_mut() {
        e.options_mut()
            .insert(EdnsOption::Unknown(CONTROL_OPTION, key.to_vec()));
    }
    Some(m)
}

struct Bucket {
    tokens: f64,
    last: Instant,
}

pub struct Engine {
    state: RwLock<Arc<Compiled>>,
    upstreams: RwLock<Arc<Upstreams>>,
    cache: RwLock<Arc<Cache>>,
    limiter: Mutex<HashMap<IpAddr, Bucket>>,
    pub counters: Counters,
    pub logger: Option<Arc<Logger>>,
    pub privacy: Arc<RwLock<Privacy>>,
    pub pauses: Arc<Pauses>,
    pub control_key: Option<Vec<u8>>,
    roots: Roots,
}

pub fn rcode_name(rc: ResponseCode) -> String {
    match u16::from(rc) {
        0 => "NOERROR".into(),
        1 => "FORMERR".into(),
        2 => "SERVFAIL".into(),
        3 => "NXDOMAIN".into(),
        4 => "NOTIMP".into(),
        5 => "REFUSED".into(),
        n => format!("RCODE{n}"),
    }
}

fn name_of(n: &Name) -> String {
    let s = n.to_ascii();
    s.trim_end_matches('.').to_ascii_lowercase()
}

fn fqdn(s: &str) -> Option<Name> {
    Name::from_ascii(format!("{s}.")).ok()
}

struct Answer {
    body: Message,
    outcome: Outcome,
    upstream: Option<String>,
    rule: Option<String>,
    list: Option<String>,
    category: Option<Category>,
}

impl Answer {
    fn new(body: Message, outcome: Outcome) -> Answer {
        Answer {
            body,
            outcome,
            upstream: None,
            rule: None,
            list: None,
            category: None,
        }
    }
}

fn empty(rc: ResponseCode) -> Message {
    let mut m = Message::new(0, MessageType::Response, OpCode::Query);
    m.metadata.response_code = rc;
    m
}

fn local_rdata(r: &LocalRecord) -> Option<RData> {
    Some(match r.rtype {
        RT::A => RData::A(A::from(r.value.trim().parse::<Ipv4Addr>().ok()?)),
        RT::AAAA => RData::AAAA(AAAA::from(r.value.trim().parse::<Ipv6Addr>().ok()?)),
        RT::CNAME => RData::CNAME(CNAME(fqdn(&domain::normalize(&r.value)?)?)),
    })
}

fn rt_matches(r: RT, q: RecordType) -> bool {
    matches!(
        (r, q),
        (RT::A, RecordType::A) | (RT::AAAA, RecordType::AAAA) | (RT::CNAME, RecordType::CNAME)
    )
}

impl Engine {
    pub fn new(
        cfg: Config,
        filters: Arc<Filters>,
        roots: Roots,
        logger: Option<Arc<Logger>>,
    ) -> Engine {
        let timeout = Duration::from_millis(cfg.limits.upstream_timeout_ms);
        let ups = Upstreams::new(&cfg.upstreams, &roots, timeout);
        let cache = Cache::new(&cfg.cache);
        let privacy = Arc::new(RwLock::new(cfg.privacy.clone()));
        let pauses = Arc::new(Pauses::default());
        Engine {
            state: RwLock::new(Arc::new(Compiled::new(cfg, filters, pauses.clone()))),
            upstreams: RwLock::new(Arc::new(ups)),
            cache: RwLock::new(Arc::new(cache)),
            limiter: Mutex::new(HashMap::new()),
            counters: Counters::default(),
            logger,
            privacy,
            pauses,
            control_key: None,
            roots,
        }
    }

    pub fn state(&self) -> Arc<Compiled> {
        self.state.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn cache(&self) -> Arc<Cache> {
        self.cache.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn upstreams(&self) -> Arc<Upstreams> {
        self.upstreams
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    pub fn upstream_views(&self) -> Vec<HealthView> {
        self.upstreams().views()
    }

    pub fn reload(&self, cfg: Config, filters: Arc<Filters>) {
        let old = self.state();
        if old.cfg.upstreams != cfg.upstreams
            || old.cfg.limits.upstream_timeout_ms != cfg.limits.upstream_timeout_ms
        {
            let t = Duration::from_millis(cfg.limits.upstream_timeout_ms);
            *self.upstreams.write().unwrap_or_else(|e| e.into_inner()) =
                Arc::new(Upstreams::new(&cfg.upstreams, &self.roots, t));
            self.cache().clear();
        }
        if old.cfg.cache != cfg.cache {
            *self.cache.write().unwrap_or_else(|e| e.into_inner()) =
                Arc::new(Cache::new(&cfg.cache));
        }
        *self.privacy.write().unwrap_or_else(|e| e.into_inner()) = cfg.privacy.clone();
        *self.state.write().unwrap_or_else(|e| e.into_inner()) =
            Arc::new(Compiled::new(cfg, filters, self.pauses.clone()));
    }

    pub fn cached_names(&self, name: &str) -> Cached {
        let cache = self.cache();
        let mut found = false;
        let mut names: Vec<Record> = Vec::new();
        for qtype in [RecordType::A, RecordType::AAAA, RecordType::HTTPS] {
            for flags in 0..4 {
                let key = cache::Key {
                    name: name.to_string(),
                    qtype: u16::from(qtype),
                    qclass: u16::from(DNSClass::IN),
                    dnssec_ok: flags & 1 != 0,
                    checking_disabled: flags & 2 != 0,
                };
                let Some(m) = cache.peek(&key) else { continue };
                found = true;
                for r in m.answers {
                    if matches!(r.data, RData::CNAME(_))
                        && names.len() < MAX_CACHED_NAMES
                        && !names.iter().any(|x| x.name == r.name && x.data == r.data)
                    {
                        names.push(r);
                    }
                }
            }
        }
        if found {
            Cached::Names(names)
        } else {
            Cached::Missing
        }
    }

    fn is_control(&self, st: &Compiled, req: &Message, client: IpAddr) -> bool {
        let Some(key) = self.control_key.as_deref() else {
            return false;
        };
        let ip = canonical(client);
        let here = ip.is_loopback() || st.cfg.listen.address.trim().parse() == Ok(ip);
        let sent = req
            .edns
            .as_ref()
            .and_then(|e| e.option(EdnsCode::Unknown(CONTROL_OPTION)));
        let same = matches!(sent, Some(EdnsOption::Unknown(_, k))
            if k.len() == key.len() && k.iter().zip(key).fold(0, |a, (x, y)| a | (x ^ y)) == 0);
        here && same
            && st.acl.allows(client)
            && req.metadata.op_code == OpCode::Query
            && req.queries.len() == 1
            && req.queries[0].query_class() == DNSClass::CH
            && req.queries[0].query_type() == RecordType::TXT
    }

    fn allow_rate(&self, ip: IpAddr, qps: u32, burst: u32) -> bool {
        if qps == 0 {
            return true;
        }
        let now = Instant::now();
        let mut m = self.limiter.lock().unwrap_or_else(|e| e.into_inner());
        if m.len() >= 65_536 && !m.contains_key(&ip) {
            m.retain(|_, b| now.duration_since(b.last) < Duration::from_secs(60));
            if m.len() >= 65_536 {
                return false;
            }
        }
        let cap = f64::from(burst.max(1));
        let b = m.entry(ip).or_insert(Bucket {
            tokens: cap,
            last: now,
        });
        let dt = now.duration_since(b.last).as_secs_f64();
        b.tokens = (b.tokens + dt * f64::from(qps)).min(cap);
        b.last = now;
        if b.tokens >= 1.0 {
            b.tokens -= 1.0;
            true
        } else {
            false
        }
    }

    fn log(
        &self,
        client: IpAddr,
        group: &str,
        q: Option<&Query>,
        a: &Answer,
        proto: Proto,
        started: Instant,
    ) {
        self.counters.count(a.outcome);
        let Some(l) = &self.logger else { return };
        let p = self.privacy.read().unwrap_or_else(|e| e.into_inner());
        if p.log_mode == crate::config::LogMode::Off && !p.stats {
            return;
        }
        drop(p);
        l.log(Event {
            ts: now_ms(),
            client,
            group: group.to_string(),
            qname: q.map(|q| name_of(q.name())).unwrap_or_default(),
            qtype: q.map(|q| q.query_type().to_string()).unwrap_or_default(),
            outcome: a.outcome,
            rcode: rcode_name(a.body.metadata.response_code),
            upstream: a.upstream.clone(),
            rule: a.rule.clone(),
            list: a.list.clone(),
            category: a.category,
            elapsed_us: started.elapsed().as_micros() as u64,
            proto: proto.as_str(),
        });
    }

    pub async fn handle(&self, buf: &[u8], client: IpAddr, proto: Proto) -> Option<Vec<u8>> {
        let started = Instant::now();
        self.counters.total.fetch_add(1, Ordering::Relaxed);
        let st = self.state();
        let lim = &st.cfg.limits;
        if !self.allow_rate(canonical(client), lim.rate_qps, lim.rate_burst) {
            self.counters.rate_limited.fetch_add(1, Ordering::Relaxed);
            return None;
        }
        let req = match Message::from_vec(buf) {
            Ok(m) => m,
            Err(_) => {
                self.counters.malformed.fetch_add(1, Ordering::Relaxed);
                return formerr_raw(buf);
            }
        };
        if req.metadata.message_type != MessageType::Query {
            self.counters.malformed.fetch_add(1, Ordering::Relaxed);
            return None;
        }
        if self.is_control(&st, &req, client) {
            self.counters.total.fetch_sub(1, Ordering::Relaxed);
            let mut m = empty(ResponseCode::NoError);
            match self.cached_names(&name_of(req.queries[0].name())) {
                Cached::Names(names) => m.answers = names,
                _ => m.metadata.response_code = ResponseCode::NXDomain,
            }
            return self.encode(&st, &req, m, proto, false);
        }
        let q = req.queries.first().cloned();
        if !st.acl.allows(client) {
            let a = Answer::new(empty(ResponseCode::Refused), Outcome::Refused);
            self.log(client, "-", q.as_ref(), &a, proto, started);
            return self.encode(&st, &req, a.body, proto, false);
        }
        let (group, policy) = st.group_for(client);
        let group = group.to_string();
        let policy = policy.clone();
        let a = self.answer(&st, &req, &group, &policy).await;
        self.log(client, &group, q.as_ref(), &a, proto, started);
        let aa = a.outcome == Outcome::Local;
        self.encode(&st, &req, a.body, proto, aa)
    }

    async fn answer(
        &self,
        st: &Compiled,
        req: &Message,
        group: &str,
        policy: &GroupPolicy,
    ) -> Answer {
        if req.metadata.op_code != OpCode::Query {
            return Answer::new(empty(ResponseCode::NotImp), Outcome::Rejected);
        }
        if req.queries.len() != 1 {
            return Answer::new(empty(ResponseCode::FormErr), Outcome::Rejected);
        }
        let q = &req.queries[0];
        if q.query_class() != DNSClass::IN {
            return Answer::new(empty(ResponseCode::Refused), Outcome::Rejected);
        }
        let qtype = q.query_type();
        if matches!(qtype, RecordType::AXFR | RecordType::IXFR) {
            return Answer::new(empty(ResponseCode::Refused), Outcome::Rejected);
        }
        if qtype == RecordType::ANY {
            return match st.cfg.limits.any {
                AnyPolicy::Refuse => Answer::new(empty(ResponseCode::NotImp), Outcome::Rejected),
                AnyPolicy::Minimal => {
                    let mut m = empty(ResponseCode::NoError);
                    m.add_answer(Record::from_rdata(
                        q.name().clone(),
                        3600,
                        RData::HINFO(HINFO::new("RFC8482".into(), String::new())),
                    ));
                    let mut a = Answer::new(m, Outcome::Rejected);
                    a.rule = Some("RFC 8482".into());
                    a
                }
            };
        }
        let name = name_of(q.name());
        let dnssec_ok = req
            .edns
            .as_ref()
            .map(|e| e.flags().dnssec_ok)
            .unwrap_or(false);
        let cd = req.metadata.checking_disabled;

        if let Some(a) = self.local(st, q, &name, dnssec_ok, cd).await {
            return a;
        }

        let first = st.decide(&name, group, policy, &mut |_| {});
        if let Decision::Blocked { by, rule, category } = first {
            return self.blocked(st, q, by, rule, category);
        }

        match self.forward(q, dnssec_ok, cd).await {
            Ok((m, upstream, cached)) => {
                if let Decision::Blocked { by, rule, category } =
                    st.decide_targets(&name, group, policy, &first, &m.answers, &mut |_| {})
                {
                    return self.blocked(st, q, by, rule, category);
                }
                let mut a = Answer::new(
                    m,
                    if cached {
                        Outcome::Cached
                    } else {
                        Outcome::Forwarded
                    },
                );
                a.upstream = upstream;
                a
            }
            Err(e) => {
                let mut a = Answer::new(empty(ResponseCode::ServFail), Outcome::Failed);
                a.rule = Some(e.chars().take(300).collect());
                a
            }
        }
    }

    fn blocked(
        &self,
        st: &Compiled,
        q: &Query,
        by: String,
        rule: String,
        category: Option<Category>,
    ) -> Answer {
        let ttl = st.cfg.blocking.blocked_ttl;
        let m = match st.cfg.blocking.mode {
            BlockMode::Nxdomain => empty(ResponseCode::NXDomain),
            BlockMode::Refused => empty(ResponseCode::Refused),
            BlockMode::NullIp => {
                let mut m = empty(ResponseCode::NoError);
                match q.query_type() {
                    RecordType::A => {
                        m.add_answer(Record::from_rdata(
                            q.name().clone(),
                            ttl,
                            RData::A(A::new(0, 0, 0, 0)),
                        ));
                    }
                    RecordType::AAAA => {
                        m.add_answer(Record::from_rdata(
                            q.name().clone(),
                            ttl,
                            RData::AAAA(AAAA::from(Ipv6Addr::UNSPECIFIED)),
                        ));
                    }
                    _ => {}
                }
                m
            }
        };
        let mut a = Answer::new(m, Outcome::Blocked);
        a.list = Some(by);
        a.rule = Some(rule);
        a.category = category;
        a
    }

    async fn local(
        &self,
        st: &Compiled,
        q: &Query,
        name: &str,
        dnssec_ok: bool,
        cd: bool,
    ) -> Option<Answer> {
        let qtype = q.query_type();
        if qtype == RecordType::PTR {
            if let Some(target) = st.ptr.get(name) {
                let mut m = empty(ResponseCode::NoError);
                m.add_answer(Record::from_rdata(
                    q.name().clone(),
                    300,
                    RData::PTR(PTR(fqdn(target)?)),
                ));
                let mut a = Answer::new(m, Outcome::Local);
                a.rule = Some(target.clone());
                return Some(a);
            }
            return None;
        }
        let first = st.records.get(name)?;
        let mut m = empty(ResponseCode::NoError);
        let mut cur_name = q.name().clone();
        let mut cur = first;
        let mut seen = vec![name.to_string()];
        loop {
            if let Some(c) = cur.iter().find(|r| r.rtype == RT::CNAME) {
                let rd = local_rdata(c)?;
                m.add_answer(Record::from_rdata(cur_name.clone(), c.ttl, rd));
                if qtype == RecordType::CNAME {
                    break;
                }
                let t = domain::normalize(&c.value)?;
                if seen.contains(&t) || seen.len() > 8 {
                    break;
                }
                seen.push(t.clone());
                cur_name = fqdn(&t)?;
                match st.records.get(&t) {
                    Some(next) => {
                        cur = next;
                        continue;
                    }
                    None => {
                        let fq = Query::query(cur_name.clone(), qtype);
                        if let Ok((up, _, _)) = self.forward(&fq, dnssec_ok, cd).await {
                            m.metadata.response_code = up.metadata.response_code;
                            for r in up.answers {
                                m.add_answer(r);
                            }
                        }
                        break;
                    }
                }
            }
            for r in cur.iter().filter(|r| rt_matches(r.rtype, qtype)) {
                m.add_answer(Record::from_rdata(cur_name.clone(), r.ttl, local_rdata(r)?));
            }
            break;
        }
        let mut a = Answer::new(m, Outcome::Local);
        a.rule = Some(seen.join(" → "));
        Some(a)
    }

    async fn forward(
        &self,
        q: &Query,
        dnssec_ok: bool,
        cd: bool,
    ) -> Result<(Message, Option<String>, bool), String> {
        let key = cache::Key {
            name: name_of(q.name()),
            qtype: u16::from(q.query_type()),
            qclass: u16::from(q.query_class()),
            dnssec_ok,
            checking_disabled: cd,
        };
        let cache = self.cache();
        if let Some(m) = cache.get(&key) {
            return Ok((m, None, true));
        }
        let req = build_query(q, dnssec_ok, cd);
        let ups = self.upstreams();
        let (m, id) = ups.query(&req).await?;
        cache.put(key, &m);
        Ok((m, Some(id), false))
    }

    fn encode(
        &self,
        st: &Compiled,
        req: &Message,
        body: Message,
        proto: Proto,
        aa: bool,
    ) -> Option<Vec<u8>> {
        let dnssec_ok = req
            .edns
            .as_ref()
            .map(|e| e.flags().dnssec_ok)
            .unwrap_or(false);
        let mut r = Message::response(req.metadata.id, req.metadata.op_code);
        r.metadata.recursion_desired = req.metadata.recursion_desired;
        r.metadata.recursion_available = true;
        r.metadata.checking_disabled = req.metadata.checking_disabled;
        r.metadata.authoritative = aa;
        r.metadata.authentic_data =
            body.metadata.authentic_data && (dnssec_ok || req.metadata.authentic_data);
        r.metadata.response_code = body.metadata.response_code;
        r.queries = req.queries.clone();
        r.answers = body.answers;
        r.authorities = body.authorities;
        r.additionals = body
            .additionals
            .into_iter()
            .filter(|x| x.record_type() != RecordType::OPT)
            .collect();
        let max = st.cfg.limits.udp_max_size;
        if req.edns.is_some() {
            let mut e = Edns::new();
            e.set_max_payload(max);
            e.set_dnssec_ok(dnssec_ok);
            r.set_edns(e);
        }
        let r = r.maybe_strip_dnssec_records(dnssec_ok);
        let bytes = match r.to_vec() {
            Ok(b) => b,
            Err(_) => {
                let mut e = Message::error_msg(
                    req.metadata.id,
                    req.metadata.op_code,
                    ResponseCode::ServFail,
                );
                e.queries = req.queries.clone();
                return e.to_vec().ok();
            }
        };
        if proto == Proto::Udp {
            let limit = match &req.edns {
                Some(e) => usize::from(e.max_payload().clamp(512, max)),
                None => 512,
            };
            if bytes.len() > limit {
                self.counters.truncated.fetch_add(1, Ordering::Relaxed);
                return r.truncate().to_vec().ok();
            }
        }
        Some(bytes)
    }
}

fn formerr_raw(buf: &[u8]) -> Option<Vec<u8>> {
    if buf.len() < 12 || buf[2] & 0x80 != 0 {
        return None;
    }
    let mut out = buf[..12].to_vec();
    out[2] = 0x80 | (buf[2] & 0x79);
    out[3] = 0x01;
    for b in &mut out[4..12] {
        *b = 0;
    }
    Some(out)
}

pub fn client_query(name: &str, qtype: RecordType, edns: Option<u16>) -> Option<Message> {
    let mut m = Message::query();
    m.metadata.recursion_desired = true;
    m.add_query(Query::query(fqdn(&domain::normalize(name)?)?, qtype));
    if let Some(p) = edns {
        let mut e = Edns::new();
        e.set_max_payload(p);
        m.set_edns(e);
    }
    Some(m)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reverse_names() {
        assert_eq!(
            reverse_name("192.168.1.5".parse().unwrap()),
            "5.1.168.192.in-addr.arpa"
        );
        assert!(reverse_name("fd00::1".parse().unwrap()).starts_with("1.0.0.0."));
        assert!(reverse_name("fd00::1".parse().unwrap()).ends_with(".d.f.ip6.arpa"));
    }

    #[test]
    fn formerr_from_garbage_header() {
        let r = formerr_raw(&[0x12, 0x34, 0x01, 0x00, 0, 1, 0, 0, 0, 0, 0, 0, 0xff]).unwrap();
        assert_eq!(&r[..2], &[0x12, 0x34]);
        assert_eq!(r[2] & 0x80, 0x80);
        assert_eq!(r[3] & 0x0f, 1);
        assert!(formerr_raw(&[1, 2, 3]).is_none());
        assert!(formerr_raw(&[0x12, 0x34, 0x81, 0x80, 0, 0, 0, 0, 0, 0, 0, 0]).is_none());
    }
}
