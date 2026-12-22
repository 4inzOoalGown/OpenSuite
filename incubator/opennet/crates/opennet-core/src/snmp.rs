use crate::limits::{Limiter, MAX_WALK};
use crate::{now_ms, Error, Result};
use serde::{Deserialize, Serialize};
use snmp2::v3::{Auth, AuthProtocol, Cipher, Security};
use snmp2::{Oid, SyncSession, Value};
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

pub const SYSTEM: &[(&str, &str)] = &[
    ("1.3.6.1.2.1.1.1.0", "sysDescr"),
    ("1.3.6.1.2.1.1.2.0", "sysObjectID"),
    ("1.3.6.1.2.1.1.3.0", "sysUpTime"),
    ("1.3.6.1.2.1.1.4.0", "sysContact"),
    ("1.3.6.1.2.1.1.5.0", "sysName"),
    ("1.3.6.1.2.1.1.6.0", "sysLocation"),
];
pub const IF_ENTRY: &str = "1.3.6.1.2.1.2.2.1";
const BULK: u32 = 20;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Creds {
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub community: String,
    #[serde(default)]
    pub user: String,
    #[serde(default)]
    pub auth_protocol: String,
    #[serde(default)]
    pub auth_password: String,
    #[serde(default)]
    pub priv_protocol: String,
    #[serde(default)]
    pub priv_password: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Varbind {
    pub oid: String,
    pub name: Option<&'static str>,
    pub kind: &'static str,
    pub value: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct SnmpResult {
    pub at: i64,
    pub target: String,
    pub version: String,
    pub op: &'static str,
    pub root: String,
    pub varbinds: Vec<Varbind>,
    pub requests: u32,
    pub complete: bool,
    pub note: Option<&'static str>,
}

pub fn parse_oid(s: &str) -> Result<Vec<u64>> {
    let t = s.trim().trim_start_matches('.');
    let parts: Option<Vec<u64>> = t.split('.').map(|p| p.parse::<u64>().ok()).collect();
    match parts {
        Some(p) if p.len() >= 2 && p.len() <= 128 && p[0] <= 2 => Ok(p),
        _ => Err(Error::new("bad_oid", format!("{s} is not a numeric OID")).with("oid", s)),
    }
}

fn oid(parts: &[u64]) -> Result<Oid<'static>> {
    Oid::from(parts).map_err(|_| Error::new("bad_oid", "invalid OID").with("oid", dotted(parts)))
}

fn dotted(p: &[u64]) -> String {
    p.iter()
        .map(|x| x.to_string())
        .collect::<Vec<_>>()
        .join(".")
}

fn oid_parts(o: &Oid) -> Vec<u64> {
    o.iter().map(|it| it.collect()).unwrap_or_default()
}

fn printable(b: &[u8]) -> Option<String> {
    let s = std::str::from_utf8(b).ok()?;
    s.chars()
        .all(|c| !c.is_control() || c == '\n' || c == '\r' || c == '\t')
        .then(|| s.to_string())
}

fn uptime(t: u32) -> String {
    let s = t / 100;
    format!(
        "{t} ({}d {:02}:{:02}:{:02})",
        s / 86400,
        s % 86400 / 3600,
        s % 3600 / 60,
        s % 60
    )
}

fn fmt_value(v: &Value) -> (&'static str, String) {
    match v {
        Value::Boolean(b) => ("Boolean", b.to_string()),
        Value::Null => ("Null", String::new()),
        Value::Integer(i) => ("Integer", i.to_string()),
        Value::OctetString(b) => match printable(b) {
            Some(s) => ("OctetString", s),
            None => (
                "Hex",
                b.iter()
                    .map(|x| format!("{x:02x}"))
                    .collect::<Vec<_>>()
                    .join(" "),
            ),
        },
        Value::ObjectIdentifier(o) => ("OID", dotted(&oid_parts(o))),
        Value::IpAddress(a) => ("IpAddress", IpAddr::from(*a).to_string()),
        Value::Counter32(c) => ("Counter32", c.to_string()),
        Value::Unsigned32(c) => ("Gauge32", c.to_string()),
        Value::Timeticks(t) => ("Timeticks", uptime(*t)),
        Value::Opaque(b) => (
            "Opaque",
            b.iter()
                .map(|x| format!("{x:02x}"))
                .collect::<Vec<_>>()
                .join(" "),
        ),
        Value::Counter64(c) => ("Counter64", c.to_string()),
        Value::EndOfMibView => ("EndOfMibView", String::new()),
        Value::NoSuchObject => ("NoSuchObject", String::new()),
        Value::NoSuchInstance => ("NoSuchInstance", String::new()),
        _ => ("Other", String::new()),
    }
}

fn known(o: &str) -> Option<&'static str> {
    SYSTEM.iter().find(|(k, _)| *k == o).map(|(_, n)| *n)
}

fn snmp_err(e: snmp2::Error) -> Error {
    let code = match e {
        snmp2::Error::Receive => "snmp_timeout",
        snmp2::Error::Send => "snmp_io",
        snmp2::Error::AuthFailure(_) | snmp2::Error::AuthUpdated => "snmp_auth",
        snmp2::Error::CommunityMismatch => "snmp_auth",
        _ => "snmp_protocol",
    };
    Error::new(code, e.to_string()).with("detail", e.to_string())
}

fn status_err(status: u32) -> Error {
    let name = match status {
        1 => "tooBig",
        2 => "noSuchName",
        3 => "badValue",
        5 => "genErr",
        6 => "noAccess",
        16 => "authorizationError",
        _ => "error",
    };
    Error::new("snmp_status", format!("agent returned {name} ({status})")).with("status", name)
}

pub fn validate(c: &Creds) -> Result<()> {
    match c.version.as_str() {
        "2c" => {
            if c.community.is_empty() || c.community.len() > 64 {
                return Err(Error::required("community"));
            }
        }
        "3" => {
            if c.user.is_empty() || c.user.len() > 64 {
                return Err(Error::required("user"));
            }
            auth_protocol(&c.auth_protocol)?;
            cipher(&c.priv_protocol)?;
            if c.auth_password.len() < 8 {
                return Err(Error::new(
                    "snmp_password",
                    "authentication password needs at least 8 characters",
                )
                .with("field", "auth_password"));
            }
            if c.priv_password.len() < 8 {
                return Err(Error::new(
                    "snmp_password",
                    "privacy password needs at least 8 characters",
                )
                .with("field", "priv_password"));
            }
        }
        v => {
            return Err(Error::new(
                "snmp_version",
                format!("SNMP version {v} is not supported; use 2c or 3"),
            )
            .with("version", v))
        }
    }
    Ok(())
}

fn auth_protocol(s: &str) -> Result<AuthProtocol> {
    Ok(match s {
        "sha1" => AuthProtocol::Sha1,
        "sha224" => AuthProtocol::Sha224,
        "sha256" => AuthProtocol::Sha256,
        "sha384" => AuthProtocol::Sha384,
        "sha512" => AuthProtocol::Sha512,
        "md5" => AuthProtocol::Md5,
        _ => {
            return Err(Error::invalid(
                "auth_protocol",
                format!("unknown authentication protocol {s}"),
            ))
        }
    })
}

fn cipher(s: &str) -> Result<Cipher> {
    Ok(match s {
        "aes128" => Cipher::Aes128,
        "aes192" => Cipher::Aes192,
        "aes256" => Cipher::Aes256,
        "des" => Cipher::Des,
        _ => {
            return Err(Error::invalid(
                "priv_protocol",
                format!("unknown privacy protocol {s}"),
            ))
        }
    })
}

struct Reader {
    s: SyncSession,
    lim: Arc<Limiter>,
    ip: IpAddr,
    requests: u32,
}

impl Reader {
    fn open(lim: &Arc<Limiter>, addr: SocketAddr, c: &Creds, timeout: Duration) -> Result<Reader> {
        validate(c)?;
        let io =
            |e: std::io::Error| Error::new("snmp_io", e.to_string()).with("detail", e.to_string());
        let mut r = if c.version == "3" {
            let sec = Security::new(c.user.as_bytes(), c.auth_password.as_bytes())
                .with_auth_protocol(auth_protocol(&c.auth_protocol)?)
                .with_auth(Auth::AuthPriv {
                    cipher: cipher(&c.priv_protocol)?,
                    privacy_password: c.priv_password.as_bytes().to_vec(),
                });
            let s = SyncSession::new_v3(addr, Some(timeout), 1, sec).map_err(io)?;
            Reader {
                s,
                lim: lim.clone(),
                ip: addr.ip(),
                requests: 0,
            }
        } else {
            let s =
                SyncSession::new_v2c(addr, c.community.as_bytes(), Some(timeout), 1).map_err(io)?;
            Reader {
                s,
                lim: lim.clone(),
                ip: addr.ip(),
                requests: 0,
            }
        };
        if c.version == "3" {
            let _p = r.lim.acquire(r.ip, "snmp");
            r.requests += 1;
            r.s.init().map_err(snmp_err)?;
        }
        Ok(r)
    }

    fn get(&mut self, oids: &[Vec<u64>]) -> Result<Vec<Varbind>> {
        let os: Vec<Oid> = oids.iter().map(|o| oid(o)).collect::<Result<_>>()?;
        let refs: Vec<&Oid> = os.iter().collect();
        let _p = self.lim.acquire(self.ip, "snmp");
        self.requests += 1;
        let pdu = self.s.get_many(&refs).map_err(snmp_err)?;
        if pdu.error_status != 0 {
            return Err(status_err(pdu.error_status));
        }
        Ok(pdu
            .varbinds
            .map(|(o, v)| {
                let id = dotted(&oid_parts(&o));
                let (kind, value) = fmt_value(&v);
                Varbind {
                    name: known(&id),
                    oid: id,
                    kind,
                    value,
                }
            })
            .collect())
    }

    fn bulk(&mut self, from: &[u64]) -> Result<Vec<(Vec<u64>, Varbind)>> {
        let o = oid(from)?;
        let _p = self.lim.acquire(self.ip, "snmp");
        self.requests += 1;
        let pdu = self.s.getbulk(&[&o], 0, BULK).map_err(snmp_err)?;
        if pdu.error_status != 0 {
            return Err(status_err(pdu.error_status));
        }
        Ok(pdu
            .varbinds
            .map(|(o, v)| {
                let p = oid_parts(&o);
                let id = dotted(&p);
                let (kind, value) = fmt_value(&v);
                (
                    p,
                    Varbind {
                        name: known(&id),
                        oid: id,
                        kind,
                        value,
                    },
                )
            })
            .collect())
    }
}

pub fn get(
    lim: &Arc<Limiter>,
    addr: SocketAddr,
    c: &Creds,
    oids: &[String],
    timeout: Duration,
) -> Result<SnmpResult> {
    if oids.is_empty() || oids.len() > 32 {
        return Err(Error::invalid("oids", "between 1 and 32 OIDs"));
    }
    let parsed: Vec<Vec<u64>> = oids.iter().map(|o| parse_oid(o)).collect::<Result<_>>()?;
    let at = now_ms();
    let mut r = Reader::open(lim, addr, c, timeout)?;
    let varbinds = r.get(&parsed)?;
    Ok(SnmpResult {
        at,
        target: addr.to_string(),
        version: c.version.clone(),
        op: "get",
        root: oids.join(", "),
        varbinds,
        requests: r.requests,
        complete: true,
        note: None,
    })
}

pub fn walk(
    lim: &Arc<Limiter>,
    addr: SocketAddr,
    c: &Creds,
    root: &str,
    max: usize,
    timeout: Duration,
) -> Result<SnmpResult> {
    let root_p = parse_oid(root)?;
    let max = max.clamp(1, MAX_WALK);
    let at = now_ms();
    let mut r = Reader::open(lim, addr, c, timeout)?;
    let mut out: Vec<Varbind> = Vec::new();
    let mut cur = root_p.clone();
    let mut note = None;
    let mut complete = false;
    'outer: loop {
        let batch = r.bulk(&cur)?;
        if batch.is_empty() {
            complete = true;
            break;
        }
        for (p, vb) in batch {
            if !p.starts_with(&root_p) || vb.kind == "EndOfMibView" {
                complete = true;
                break 'outer;
            }
            if p <= cur {
                note = Some("not_increasing");
                break 'outer;
            }
            cur = p;
            out.push(vb);
            if out.len() >= max {
                note = Some("limit_reached");
                break 'outer;
            }
        }
    }
    Ok(SnmpResult {
        at,
        target: addr.to_string(),
        version: c.version.clone(),
        op: "walk",
        root: dotted(&root_p),
        varbinds: out,
        requests: r.requests,
        complete,
        note,
    })
}

#[derive(Debug, Clone, Serialize)]
pub struct IfRow {
    pub index: u64,
    pub descr: String,
    pub if_type: String,
    pub speed: Option<u64>,
    pub oper: String,
    pub in_octets: Option<u64>,
    pub out_octets: Option<u64>,
}

pub fn if_table(res: &SnmpResult) -> Vec<IfRow> {
    let base = parse_oid(IF_ENTRY).unwrap_or_default();
    let mut rows: std::collections::BTreeMap<u64, IfRow> = std::collections::BTreeMap::new();
    for v in &res.varbinds {
        let Ok(p) = parse_oid(&v.oid) else { continue };
        if p.len() != base.len() + 2 || !p.starts_with(&base) {
            continue;
        }
        let (col, idx) = (p[base.len()], p[base.len() + 1]);
        let row = rows.entry(idx).or_insert_with(|| IfRow {
            index: idx,
            descr: String::new(),
            if_type: String::new(),
            speed: None,
            oper: String::new(),
            in_octets: None,
            out_octets: None,
        });
        match col {
            2 => row.descr = v.value.clone(),
            3 => row.if_type = v.value.clone(),
            5 => row.speed = v.value.parse().ok(),
            8 => {
                row.oper = match v.value.as_str() {
                    "1" => "up",
                    "2" => "down",
                    "3" => "testing",
                    "5" => "dormant",
                    "6" => "notPresent",
                    "7" => "lowerLayerDown",
                    _ => "unknown",
                }
                .into()
            }
            10 => row.in_octets = v.value.parse().ok(),
            16 => row.out_octets = v.value.parse().ok(),
            _ => {}
        }
    }
    rows.into_values().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oids_and_creds() {
        assert_eq!(parse_oid(".1.3.6.1").unwrap(), vec![1, 3, 6, 1]);
        assert!(parse_oid("1").is_err());
        assert!(parse_oid("1.3.x").is_err());
        assert!(parse_oid("5.1").is_err());
        let mut c = Creds {
            version: "2c".into(),
            community: "public".into(),
            ..Default::default()
        };
        assert!(validate(&c).is_ok());
        c.version = "1".into();
        assert_eq!(validate(&c).unwrap_err().code, "snmp_version");
        let mut v3 = Creds {
            version: "3".into(),
            user: "u".into(),
            auth_protocol: "sha256".into(),
            auth_password: "short".into(),
            priv_protocol: "aes128".into(),
            priv_password: "longenough".into(),
            ..Default::default()
        };
        assert_eq!(validate(&v3).unwrap_err().code, "snmp_password");
        v3.auth_password = "longenough".into();
        assert!(validate(&v3).is_ok());
        assert_eq!(uptime(8_640_123), "8640123 (1d 00:00:01)");
    }
}
