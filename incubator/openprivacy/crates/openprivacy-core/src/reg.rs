use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum RegValue {
    Dword(u32),
    Qword(u64),
    Sz(String),
    ExpandSz(String),
    MultiSz(Vec<String>),
    Binary(#[serde(with = "hex")] Vec<u8>),
    Other(u32),
}

pub(crate) mod hex {
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(b: &[u8], s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&super::hex_string(b, ""))
    }

    pub fn deserialize<'d, D: Deserializer<'d>>(d: D) -> Result<Vec<u8>, D::Error> {
        let s: String = String::deserialize(d)?;
        let s: String = s.chars().filter(|c| !c.is_whitespace()).collect();
        let (pairs, rest) = s.as_bytes().as_chunks::<2>();
        if !rest.is_empty() {
            return Err(serde::de::Error::custom("odd number of hex digits"));
        }
        pairs
            .iter()
            .map(|p| {
                std::str::from_utf8(p)
                    .ok()
                    .and_then(|h| u8::from_str_radix(h, 16).ok())
                    .ok_or_else(|| serde::de::Error::custom("invalid hex digit"))
            })
            .collect()
    }
}

pub fn hex_string(b: &[u8], sep: &str) -> String {
    b.iter()
        .map(|x| format!("{x:02x}"))
        .collect::<Vec<_>>()
        .join(sep)
}

impl RegValue {
    pub fn type_name(&self) -> String {
        match self {
            RegValue::Dword(_) => "REG_DWORD".into(),
            RegValue::Qword(_) => "REG_QWORD".into(),
            RegValue::Sz(_) => "REG_SZ".into(),
            RegValue::ExpandSz(_) => "REG_EXPAND_SZ".into(),
            RegValue::MultiSz(_) => "REG_MULTI_SZ".into(),
            RegValue::Binary(_) => "REG_BINARY".into(),
            RegValue::Other(t) => format!("type {t}"),
        }
    }

    pub fn display(&self) -> String {
        match self {
            RegValue::Dword(v) => format!("{v} (REG_DWORD 0x{v:08x})"),
            RegValue::Qword(v) => format!("{v} (REG_QWORD)"),
            RegValue::Sz(s) | RegValue::ExpandSz(s) => format!("\"{s}\" ({})", self.type_name()),
            RegValue::MultiSz(l) => format!("{:?} (REG_MULTI_SZ)", l),
            RegValue::Binary(b) => {
                let shown = hex_string(&b[..b.len().min(16)], " ");
                let more = if b.len() > 16 { " …" } else { "" };
                format!("{shown}{more} (REG_BINARY, {} bytes)", b.len())
            }
            RegValue::Other(t) => format!("(registry type {t}, not decoded)"),
        }
    }

    pub fn as_u32(&self) -> Option<u32> {
        match self {
            RegValue::Dword(v) => Some(*v),
            RegValue::Qword(v) => u32::try_from(*v).ok(),
            _ => None,
        }
    }

    pub fn as_u64(&self) -> Option<u64> {
        match self {
            RegValue::Dword(v) => Some(u64::from(*v)),
            RegValue::Qword(v) => Some(*v),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            RegValue::Sz(s) | RegValue::ExpandSz(s) => Some(s),
            _ => None,
        }
    }
}

pub const REG_SZ: u32 = 1;
pub const REG_EXPAND_SZ: u32 = 2;
pub const REG_BINARY: u32 = 3;
pub const REG_DWORD: u32 = 4;
pub const REG_MULTI_SZ: u32 = 7;
pub const REG_QWORD: u32 = 11;

fn utf16(b: &[u8]) -> String {
    let w: Vec<u16> = b
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| u16::from_le_bytes(*c))
        .collect();
    String::from_utf16_lossy(&w)
}

pub fn decode(vtype: u32, b: &[u8]) -> RegValue {
    match vtype {
        REG_DWORD if b.len() >= 4 => RegValue::Dword(u32::from_le_bytes([b[0], b[1], b[2], b[3]])),
        REG_QWORD if b.len() >= 8 => {
            let mut a = [0u8; 8];
            a.copy_from_slice(&b[..8]);
            RegValue::Qword(u64::from_le_bytes(a))
        }
        REG_SZ => RegValue::Sz(utf16(b).trim_end_matches('\0').to_string()),
        REG_EXPAND_SZ => RegValue::ExpandSz(utf16(b).trim_end_matches('\0').to_string()),
        REG_MULTI_SZ => RegValue::MultiSz(
            utf16(b)
                .split('\0')
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect(),
        ),
        REG_BINARY => RegValue::Binary(b.to_vec()),
        t => RegValue::Other(t),
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct RawValue {
    #[serde(rename = "type")]
    pub vtype: u32,
    #[serde(with = "hex")]
    pub data: Vec<u8>,
}

impl RawValue {
    pub fn dword(v: u32) -> RawValue {
        RawValue {
            vtype: REG_DWORD,
            data: v.to_le_bytes().to_vec(),
        }
    }

    pub fn decode(&self) -> RegValue {
        decode(self.vtype, &self.data)
    }

    pub fn type_name(&self) -> String {
        match self.vtype {
            REG_SZ => "REG_SZ".into(),
            REG_EXPAND_SZ => "REG_EXPAND_SZ".into(),
            REG_BINARY => "REG_BINARY".into(),
            REG_DWORD => "REG_DWORD".into(),
            REG_MULTI_SZ => "REG_MULTI_SZ".into(),
            REG_QWORD => "REG_QWORD".into(),
            t => format!("type {t}"),
        }
    }

    pub fn display(&self) -> String {
        match self.decode() {
            RegValue::Other(_) => format!(
                "{} ({}, {} bytes)",
                hex_string(&self.data, " "),
                self.type_name(),
                self.data.len()
            ),
            v => v.display(),
        }
    }

    pub fn as_dword(&self) -> Option<u32> {
        match (self.vtype, self.data.len()) {
            (REG_DWORD, 4) => Some(u32::from_le_bytes([
                self.data[0],
                self.data[1],
                self.data[2],
                self.data[3],
            ])),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Read<T> {
    Ok(T),
    Missing,
    Denied,
    Error(String),
}

impl<T> Read<T> {
    pub fn ok(self) -> Option<T> {
        match self {
            Read::Ok(v) => Some(v),
            _ => None,
        }
    }

    pub fn map<U>(self, f: impl FnOnce(T) -> U) -> Read<U> {
        match self {
            Read::Ok(v) => Read::Ok(f(v)),
            Read::Missing => Read::Missing,
            Read::Denied => Read::Denied,
            Read::Error(e) => Read::Error(e),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartupFolder {
    User,
    Common,
}

pub trait Source {
    fn value(&self, key: &str, name: &str) -> Read<RegValue>;
    fn values(&self, key: &str) -> Read<Vec<(String, RegValue)>>;
    fn subkeys(&self, key: &str) -> Read<Vec<String>>;
    fn startup_folder(&self, which: StartupFolder) -> (String, Read<Vec<String>>);
    fn tasks_csv(&self) -> Read<String>;
}

#[derive(Deserialize, Default)]
struct FixtureFolder {
    path: String,
    files: Option<Vec<String>>,
    error: Option<String>,
}

#[derive(Deserialize)]
struct FixtureFile {
    description: String,
    #[serde(default)]
    keys: BTreeMap<String, BTreeMap<String, RegValue>>,
    #[serde(default)]
    denied: Vec<String>,
    #[serde(default)]
    startup_folders: BTreeMap<String, FixtureFolder>,
    tasks_csv: Option<String>,
    tasks_error: Option<String>,
}

pub struct Fixture {
    pub description: String,
    keys: Vec<(String, BTreeMap<String, RegValue>)>,
    denied: Vec<String>,
    folders: BTreeMap<String, FixtureFolder>,
    tasks: Read<String>,
}

fn norm(k: &str) -> String {
    k.trim_matches('\\').to_ascii_lowercase()
}

impl Fixture {
    pub fn parse(text: &str) -> Result<Fixture, String> {
        let f: FixtureFile =
            serde_json::from_str(text).map_err(|e| format!("invalid fixture: {e}"))?;
        let tasks = match (f.tasks_csv, f.tasks_error) {
            (_, Some(e)) => Read::Error(e),
            (Some(t), None) => Read::Ok(t),
            (None, None) => Read::Missing,
        };
        Ok(Fixture {
            description: f.description,
            keys: f.keys.into_iter().collect(),
            denied: f.denied.iter().map(|d| norm(d)).collect(),
            folders: f.startup_folders,
            tasks,
        })
    }

    fn denied(&self, key: &str) -> bool {
        let k = norm(key);
        self.denied
            .iter()
            .any(|d| k == *d || k.starts_with(&format!("{d}\\")))
    }

    fn exists(&self, key: &str) -> bool {
        let k = norm(key);
        self.keys.iter().any(|(p, _)| {
            let p = norm(p);
            p == k || p.starts_with(&format!("{k}\\"))
        })
    }

    fn key(&self, key: &str) -> Option<&BTreeMap<String, RegValue>> {
        let k = norm(key);
        self.keys.iter().find(|(p, _)| norm(p) == k).map(|(_, v)| v)
    }
}

impl Source for Fixture {
    fn value(&self, key: &str, name: &str) -> Read<RegValue> {
        if self.denied(key) {
            return Read::Denied;
        }
        match self.key(key).and_then(|m| {
            m.iter()
                .find(|(n, _)| n.eq_ignore_ascii_case(name))
                .map(|(_, v)| v.clone())
        }) {
            Some(v) => Read::Ok(v),
            None => Read::Missing,
        }
    }

    fn values(&self, key: &str) -> Read<Vec<(String, RegValue)>> {
        if self.denied(key) {
            return Read::Denied;
        }
        if !self.exists(key) {
            return Read::Missing;
        }
        Read::Ok(
            self.key(key)
                .map(|m| m.iter().map(|(n, v)| (n.clone(), v.clone())).collect())
                .unwrap_or_default(),
        )
    }

    fn subkeys(&self, key: &str) -> Read<Vec<String>> {
        if self.denied(key) {
            return Read::Denied;
        }
        if !self.exists(key) {
            return Read::Missing;
        }
        let prefix = format!("{}\\", norm(key));
        let mut out: Vec<String> = Vec::new();
        for (p, _) in &self.keys {
            let trimmed = p.trim_matches('\\');
            if trimmed.to_ascii_lowercase().starts_with(&prefix) {
                let rest = &trimmed[prefix.len()..];
                let child = rest.split('\\').next().unwrap_or(rest).to_string();
                if !child.is_empty() && !out.iter().any(|c| c.eq_ignore_ascii_case(&child)) {
                    out.push(child);
                }
            }
        }
        Read::Ok(out)
    }

    fn startup_folder(&self, which: StartupFolder) -> (String, Read<Vec<String>>) {
        let name = match which {
            StartupFolder::User => "user",
            StartupFolder::Common => "common",
        };
        match self.folders.get(name) {
            None => (String::new(), Read::Missing),
            Some(f) => (
                f.path.clone(),
                match (&f.files, &f.error) {
                    (_, Some(e)) => Read::Error(e.clone()),
                    (Some(l), None) => Read::Ok(l.clone()),
                    (None, None) => Read::Missing,
                },
            ),
        }
    }

    fn tasks_csv(&self) -> Read<String> {
        self.tasks.clone()
    }
}

pub fn filetime_to_unix(ft: u64) -> Option<i64> {
    if ft == 0 {
        return None;
    }
    let secs = (ft / 10_000_000) as i64 - 11_644_473_600;
    (secs > 0).then_some(secs)
}
