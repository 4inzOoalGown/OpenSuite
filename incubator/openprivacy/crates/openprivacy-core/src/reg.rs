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

mod hex {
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
