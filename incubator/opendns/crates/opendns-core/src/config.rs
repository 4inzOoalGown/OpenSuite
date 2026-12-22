use crate::{domain, exposure, write_atomic, Error, Result};
use serde::{Deserialize, Serialize};
use std::net::IpAddr;
use std::path::{Path, PathBuf};

pub const FORMAT: &str = "opendns-config";
pub const FORMAT_VERSION: u32 = 1;
pub const MAX_ITEMS: usize = 1000;
pub const MAX_RULES: usize = 20_000;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Config {
    pub format: String,
    pub version: u32,
    pub revision: u64,
    pub listen: Listen,
    pub exposure: Exposure,
    pub upstreams: Vec<Upstream>,
    pub cache: CacheCfg,
    pub blocking: Blocking,
    pub lists: Vec<FilterList>,
    pub rules: Rules,
    pub records: Vec<LocalRecord>,
    pub groups: Vec<Group>,
    pub default_group: GroupPolicy,
    pub privacy: Privacy,
    pub limits: Limits,
    pub updates: Updates,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Listen {
    pub address: String,
    pub port: u16,
    pub tcp: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Exposure {
    pub allowed_clients: Vec<String>,
    pub confirm_public: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum UpstreamKind {
    Udp,
    Tcp,
    Tls,
    Https,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Upstream {
    pub id: String,
    pub name: String,
    pub kind: UpstreamKind,
    pub address: String,
    pub server_name: String,
    pub url: String,
    pub bootstrap: String,
    pub enabled: bool,
}

impl Default for Upstream {
    fn default() -> Self {
        Upstream {
            id: String::new(),
            name: String::new(),
            kind: UpstreamKind::Udp,
            address: String::new(),
            server_name: String::new(),
            url: String::new(),
            bootstrap: String::new(),
            enabled: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct CacheCfg {
    pub enabled: bool,
    pub max_entries: usize,
    pub min_ttl: u32,
    pub max_ttl: u32,
    pub negative_max_ttl: u32,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum BlockMode {
    NullIp,
    Nxdomain,
    Refused,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Blocking {
    pub enabled: bool,
    pub mode: BlockMode,
    pub blocked_ttl: u32,
    pub cname_inspection: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum Category {
    Ads,
    Tracking,
    Malware,
    Other,
}

pub const CATEGORIES: [Category; 4] = [
    Category::Ads,
    Category::Tracking,
    Category::Malware,
    Category::Other,
];

impl Category {
    pub fn as_str(self) -> &'static str {
        match self {
            Category::Ads => "ads",
            Category::Tracking => "tracking",
            Category::Malware => "malware",
            Category::Other => "other",
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ListKind {
    Block,
    Allow,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ListSource {
    Url,
    File,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct FilterList {
    pub id: String,
    pub name: String,
    pub kind: ListKind,
    pub category: Category,
    pub source: ListSource,
    pub url: String,
    pub path: String,
    pub enabled: bool,
}

impl Default for FilterList {
    fn default() -> Self {
        FilterList {
            id: String::new(),
            name: String::new(),
            kind: ListKind::Block,
            category: Category::Ads,
            source: ListSource::Url,
            url: String::new(),
            path: String::new(),
            enabled: true,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Rules {
    pub block: Vec<String>,
    pub allow: Vec<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum RecordType {
    A,
    AAAA,
    CNAME,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct LocalRecord {
    pub name: String,
    #[serde(rename = "type")]
    pub rtype: RecordType,
    pub value: String,
    pub ttl: u32,
}

impl Default for LocalRecord {
    fn default() -> Self {
        LocalRecord {
            name: String::new(),
            rtype: RecordType::A,
            value: String::new(),
            ttl: 300,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct GroupPolicy {
    pub blocking: bool,
    pub categories: Vec<Category>,
}

impl Default for GroupPolicy {
    fn default() -> Self {
        GroupPolicy {
            blocking: true,
            categories: CATEGORIES.to_vec(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Group {
    pub id: String,
    pub name: String,
    pub clients: Vec<String>,
    #[serde(flatten)]
    pub policy: GroupPolicy,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum LogMode {
    Off,
    Anonymised,
    Full,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Privacy {
    pub log_mode: LogMode,
    pub log_retention_days: u32,
    pub max_log_rows: u64,
    pub ipv4_prefix: u8,
    pub ipv6_prefix: u8,
    pub stats: bool,
    pub stats_retention_days: u32,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum AnyPolicy {
    Minimal,
    Refuse,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Limits {
    pub rate_qps: u32,
    pub rate_burst: u32,
    pub udp_max_size: u16,
    pub any: AnyPolicy,
    pub upstream_timeout_ms: u64,
    pub max_tcp_clients: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Updates {
    pub enabled: bool,
    pub interval_hours: u32,
    pub max_list_mib: u32,
}

impl Default for Listen {
    fn default() -> Self {
        Listen {
            address: "127.0.0.1".into(),
            port: 5335,
            tcp: true,
        }
    }
}

impl Default for Exposure {
    fn default() -> Self {
        Exposure {
            allowed_clients: vec!["127.0.0.0/8".into(), "::1/128".into()],
            confirm_public: false,
        }
    }
}

impl Default for CacheCfg {
    fn default() -> Self {
        CacheCfg {
            enabled: true,
            max_entries: 10_000,
            min_ttl: 0,
            max_ttl: 86_400,
            negative_max_ttl: 3_600,
        }
    }
}

impl Default for Blocking {
    fn default() -> Self {
        Blocking {
            enabled: true,
            mode: BlockMode::NullIp,
            blocked_ttl: 60,
            cname_inspection: true,
        }
    }
}

impl Default for Privacy {
    fn default() -> Self {
        Privacy {
            log_mode: LogMode::Anonymised,
            log_retention_days: 7,
            max_log_rows: 200_000,
            ipv4_prefix: 24,
            ipv6_prefix: 48,
            stats: true,
            stats_retention_days: 90,
        }
    }
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            rate_qps: 50,
            rate_burst: 300,
            udp_max_size: 1232,
            any: AnyPolicy::Minimal,
            upstream_timeout_ms: 2_000,
            max_tcp_clients: 128,
        }
    }
}

impl Default for Updates {
    fn default() -> Self {
        Updates {
            enabled: true,
            interval_hours: 24,
            max_list_mib: 32,
        }
    }
}

pub fn default_upstreams() -> Vec<Upstream> {
    vec![
        Upstream {
            id: "quad9-dot".into(),
            name: "Quad9 (DNS-over-TLS)".into(),
            kind: UpstreamKind::Tls,
            address: "9.9.9.9:853".into(),
            server_name: "dns.quad9.net".into(),
            ..Upstream::default()
        },
        Upstream {
            id: "quad9-doh".into(),
            name: "Quad9 (DNS-over-HTTPS)".into(),
            kind: UpstreamKind::Https,
            url: "https://dns.quad9.net/dns-query".into(),
            bootstrap: "149.112.112.112".into(),
            ..Upstream::default()
        },
    ]
}

impl Default for Config {
    fn default() -> Self {
        Config {
            format: FORMAT.into(),
            version: FORMAT_VERSION,
            revision: 0,
            listen: Listen::default(),
            exposure: Exposure::default(),
            upstreams: default_upstreams(),
            cache: CacheCfg::default(),
            blocking: Blocking::default(),
            lists: Vec::new(),
            rules: Rules::default(),
            records: Vec::new(),
            groups: Vec::new(),
            default_group: GroupPolicy::default(),
            privacy: Privacy::default(),
            limits: Limits::default(),
            updates: Updates::default(),
        }
    }
}

pub fn config_path(data: &Path) -> PathBuf {
    data.join("config.json")
}

pub fn load(data: &Path) -> Result<Config> {
    let p = config_path(data);
    let bytes = match std::fs::read(&p) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Config::default()),
        Err(e) => return Err(Error::io(&p, &e)),
    };
    let c: Config = serde_json::from_slice(&bytes).map_err(|e| {
        Error::new("config_corrupt", format!("{}: {e}", p.display()))
            .with("path", p.display().to_string())
    })?;
    if c.format != FORMAT {
        return Err(Error::new("config_corrupt", "not an OpenDNS configuration")
            .with("path", p.display().to_string()));
    }
    if c.version > FORMAT_VERSION {
        return Err(Error::new("config_newer", "written by a newer OpenDNS")
            .with("path", p.display().to_string()));
    }
    Ok(c)
}

pub fn save(data: &Path, c: &Config, base_revision: Option<u64>) -> Result<Config> {
    let current = load(data)?;
    if let Some(b) = base_revision {
        if b != current.revision {
            return Err(Error::new(
                "config_changed",
                "the configuration was changed in the meantime",
            )
            .with("revision", current.revision));
        }
    }
    let mut c = c.clone();
    c.format = FORMAT.into();
    c.version = FORMAT_VERSION;
    validate(&c)?;
    c.revision = current.revision + 1;
    let bytes = serde_json::to_vec_pretty(&c).map_err(|e| Error::new("io", e.to_string()))?;
    write_atomic(&config_path(data), &bytes)?;
    Ok(c)
}

fn check_text(field: &str, s: &str, max: usize, required: bool) -> Result<()> {
    if required && s.trim().is_empty() {
        return Err(Error::required(field));
    }
    if s.chars().count() > max {
        return Err(
            Error::new("too_long", format!("{field}: at most {max} characters"))
                .with("field", field)
                .with("max", max as u64),
        );
    }
    if s.chars().any(char::is_control) {
        return Err(Error::new(
            "control_chars",
            format!("{field} contains control characters"),
        )
        .with("field", field));
    }
    Ok(())
}

fn check_id(field: &str, id: &str) -> Result<()> {
    check_text(field, id, 64, true)?;
    if !id
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err(Error::invalid(
            field,
            format!("{field}: letters, digits, - and _ only"),
        ));
    }
    Ok(())
}

fn out_of_range(field: &str, min: u64, max: u64) -> Error {
    Error::new("out_of_range", format!("{field}: {min} to {max}"))
        .with("field", field)
        .with("min", min)
        .with("max", max)
}

fn too_many(field: &str, max: usize) -> Error {
    Error::new("too_many", format!("{field}: at most {max} entries"))
        .with("field", field)
        .with("max", max as u64)
}

pub fn parse_socket(field: &str, s: &str, default_port: u16) -> Result<std::net::SocketAddr> {
    let s = s.trim();
    if let Ok(a) = s.parse::<std::net::SocketAddr>() {
        return Ok(a);
    }
    if let Ok(ip) = s.parse::<IpAddr>() {
        return Ok(std::net::SocketAddr::new(ip, default_port));
    }
    Err(
        Error::invalid(field, format!("{field}: an IP address with optional port"))
            .with("value", s),
    )
}

pub fn validate(c: &Config) -> Result<()> {
    exposure::check(&c.listen, &c.exposure, false)?;
    if c.upstreams.len() > 32 {
        return Err(too_many("upstreams", 32));
    }
    let mut ids = std::collections::HashSet::new();
    for u in &c.upstreams {
        check_id("upstream.id", &u.id)?;
        if !ids.insert(u.id.as_str()) {
            return Err(Error::new("duplicate_id", "an id appears twice").with("id", u.id.clone()));
        }
        check_text("upstream.name", &u.name, 120, false)?;
        match u.kind {
            UpstreamKind::Udp | UpstreamKind::Tcp => {
                parse_socket("upstream.address", &u.address, 53)?;
            }
            UpstreamKind::Tls => {
                parse_socket("upstream.address", &u.address, 853)?;
                if rustls::pki_types::ServerName::try_from(u.server_name.trim().to_string())
                    .is_err()
                    || u.server_name.trim().is_empty()
                {
                    return Err(Error::invalid(
                        "upstream.server_name",
                        "TLS server name must be a host name or IP address",
                    ));
                }
            }
            UpstreamKind::Https => {
                check_https("upstream.url", &u.url)?;
                if !u.bootstrap.trim().is_empty() && u.bootstrap.trim().parse::<IpAddr>().is_err() {
                    return Err(Error::invalid(
                        "upstream.bootstrap",
                        "bootstrap must be an IP address",
                    ));
                }
            }
        }
    }
    if c.cache.max_entries > 1_000_000 {
        return Err(out_of_range("cache.max_entries", 0, 1_000_000));
    }
    if c.cache.min_ttl > c.cache.max_ttl {
        return Err(
            Error::new("ttl_order", "minimum TTL above maximum TTL").with("field", "cache.min_ttl")
        );
    }
    if c.lists.len() > 64 {
        return Err(too_many("lists", 64));
    }
    let mut lids = std::collections::HashSet::new();
    for l in &c.lists {
        check_id("list.id", &l.id)?;
        if !lids.insert(l.id.as_str()) {
            return Err(Error::new("duplicate_id", "an id appears twice").with("id", l.id.clone()));
        }
        check_text("list.name", &l.name, 120, true)?;
        match l.source {
            ListSource::Url => check_https("list.url", &l.url)?,
            ListSource::File => {
                check_text("list.path", &l.path, 1024, true)?;
                if !Path::new(l.path.trim()).is_absolute() {
                    return Err(Error::new("not_absolute", "not an absolute path")
                        .with("field", "list.path")
                        .with("path", l.path.clone()));
                }
            }
        }
    }
    for (field, v) in [
        ("rules.block", &c.rules.block),
        ("rules.allow", &c.rules.allow),
    ] {
        if v.len() > MAX_RULES {
            return Err(too_many(field, MAX_RULES));
        }
        for r in v {
            if domain::parse_rule(r).is_none() {
                return Err(Error::new("bad_domain", format!("not a domain: {r}"))
                    .with("field", field)
                    .with("value", r.clone()));
            }
        }
    }
    if c.records.len() > MAX_ITEMS {
        return Err(too_many("records", MAX_ITEMS));
    }
    for r in &c.records {
        let name = domain::normalize(&r.name).ok_or_else(|| {
            Error::new("bad_domain", format!("not a domain: {}", r.name))
                .with("field", "record.name")
                .with("value", r.name.clone())
        })?;
        match r.rtype {
            RecordType::A => {
                if r.value.trim().parse::<std::net::Ipv4Addr>().is_err() {
                    return Err(Error::invalid("record.value", "an IPv4 address")
                        .with("value", r.value.clone()));
                }
            }
            RecordType::AAAA => {
                if r.value.trim().parse::<std::net::Ipv6Addr>().is_err() {
                    return Err(Error::invalid("record.value", "an IPv6 address")
                        .with("value", r.value.clone()));
                }
            }
            RecordType::CNAME => {
                let t = domain::normalize(&r.value).ok_or_else(|| {
                    Error::new("bad_domain", format!("not a domain: {}", r.value))
                        .with("field", "record.value")
                        .with("value", r.value.clone())
                })?;
                if t == name {
                    return Err(Error::invalid(
                        "record.value",
                        "a CNAME cannot point to itself",
                    ));
                }
                if c.records.iter().any(|o| {
                    o.rtype != RecordType::CNAME
                        && domain::normalize(&o.name).as_deref() == Some(&name)
                }) {
                    return Err(Error::new(
                        "cname_conflict",
                        "a name with a CNAME cannot have other records",
                    )
                    .with("name", name));
                }
            }
        }
        if r.ttl > 604_800 {
            return Err(out_of_range("record.ttl", 0, 604_800));
        }
    }
    if c.groups.len() > 64 {
        return Err(too_many("groups", 64));
    }
    let mut gids = std::collections::HashSet::new();
    for g in &c.groups {
        check_id("group.id", &g.id)?;
        if !gids.insert(g.id.as_str()) {
            return Err(Error::new("duplicate_id", "an id appears twice").with("id", g.id.clone()));
        }
        check_text("group.name", &g.name, 120, true)?;
        if g.clients.len() > 256 {
            return Err(too_many("group.clients", 256));
        }
        for cl in &g.clients {
            exposure::parse_net(cl).map_err(|e| e.with("field", "group.clients"))?;
        }
    }
    let p = &c.privacy;
    if p.ipv4_prefix > 32 || p.ipv6_prefix > 128 {
        return Err(if p.ipv4_prefix > 32 {
            out_of_range("privacy.ipv4_prefix", 0, 32)
        } else {
            out_of_range("privacy.ipv6_prefix", 0, 128)
        });
    }
    if p.log_retention_days == 0 || p.log_retention_days > 365 {
        return Err(out_of_range("privacy.log_retention_days", 1, 365));
    }
    if p.stats_retention_days == 0 || p.stats_retention_days > 730 {
        return Err(out_of_range("privacy.stats_retention_days", 1, 730));
    }
    let l = &c.limits;
    if l.udp_max_size < 512 || l.udp_max_size > 4096 {
        return Err(out_of_range("limits.udp_max_size", 512, 4096));
    }
    if l.upstream_timeout_ms < 100 || l.upstream_timeout_ms > 30_000 {
        return Err(out_of_range("limits.upstream_timeout_ms", 100, 30_000));
    }
    if l.max_tcp_clients == 0 || l.max_tcp_clients > 10_000 {
        return Err(out_of_range("limits.max_tcp_clients", 1, 10_000));
    }
    let u = &c.updates;
    if u.interval_hours == 0 || u.interval_hours > 24 * 30 {
        return Err(out_of_range("updates.interval_hours", 1, 720));
    }
    if u.max_list_mib == 0 || u.max_list_mib > 256 {
        return Err(out_of_range("updates.max_list_mib", 1, 256));
    }
    Ok(())
}

pub fn check_https(field: &str, url: &str) -> Result<()> {
    check_text(field, url, 2048, true)?;
    let u = url.trim();
    let rest = u.strip_prefix("https://").ok_or_else(|| {
        Error::new("not_https", "only https:// addresses are accepted").with("field", field)
    })?;
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    if host.is_empty() || host.contains('@') || host.contains(char::is_whitespace) {
        return Err(Error::invalid(field, "not a valid https address"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_is_valid_and_loopback_only() {
        let c = Config::default();
        validate(&c).unwrap();
        assert_eq!(c.listen.address, "127.0.0.1");
        assert!(c.lists.is_empty());
    }

    #[test]
    fn save_checks_revision() {
        let d = tempfile::tempdir().unwrap();
        let c = save(d.path(), &Config::default(), Some(0)).unwrap();
        assert_eq!(c.revision, 1);
        let e = save(d.path(), &c, Some(0)).unwrap_err();
        assert_eq!(e.code, "config_changed");
        assert_eq!(load(d.path()).unwrap().revision, 1);
    }

    #[test]
    fn rejects_plain_http_list() {
        let mut c = Config::default();
        c.lists.push(FilterList {
            id: "x".into(),
            name: "X".into(),
            url: "http://example.test/list.txt".into(),
            ..FilterList::default()
        });
        assert_eq!(validate(&c).unwrap_err().code, "not_https");
    }

    #[test]
    fn rejects_cname_conflicts() {
        let records = vec![
            LocalRecord {
                name: "nas.lan".into(),
                rtype: RecordType::A,
                value: "192.168.1.5".into(),
                ttl: 60,
            },
            LocalRecord {
                name: "nas.lan".into(),
                rtype: RecordType::CNAME,
                value: "x.lan".into(),
                ttl: 60,
            },
        ];
        let c = Config {
            records,
            ..Config::default()
        };
        assert_eq!(validate(&c).unwrap_err().code, "cname_conflict");
    }
}
