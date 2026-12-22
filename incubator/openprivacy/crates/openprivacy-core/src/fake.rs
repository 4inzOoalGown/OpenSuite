use crate::change::{write_atomic, Registry};
use crate::reg::{RawValue, Read, RegValue, Source, StartupFolder};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct FakeState {
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub keys: BTreeMap<String, BTreeMap<String, RawValue>>,
    #[serde(default)]
    pub denied: Vec<String>,
    #[serde(default)]
    pub fail_writes: bool,
    #[serde(default)]
    pub corrupt_writes: bool,
}

type Hook = Box<dyn Fn(&str, &str) + Send + Sync>;

pub struct MemRegistry {
    state: Mutex<FakeState>,
    hook: Option<Hook>,
    file: Option<PathBuf>,
}

fn norm(k: &str) -> String {
    k.trim_matches('\\').to_ascii_lowercase()
}

impl FakeState {
    fn key_name(&self, key: &str) -> Option<String> {
        let k = norm(key);
        self.keys.keys().find(|p| norm(p) == k).cloned()
    }

    fn denied(&self, key: &str) -> bool {
        let k = norm(key);
        self.denied
            .iter()
            .map(|d| norm(d))
            .any(|d| k == d || k.starts_with(&format!("{d}\\")))
    }

    fn exists(&self, key: &str) -> bool {
        let k = norm(key);
        self.keys
            .keys()
            .map(|p| norm(p))
            .any(|p| p == k || p.starts_with(&format!("{k}\\")))
    }

    fn get(&self, key: &str, name: &str) -> Read<RawValue> {
        if self.denied(key) {
            return Read::Denied;
        }
        self.key_name(key)
            .and_then(|k| {
                self.keys[&k]
                    .iter()
                    .find(|(n, _)| n.eq_ignore_ascii_case(name))
                    .map(|(_, v)| v.clone())
            })
            .map(Read::Ok)
            .unwrap_or(Read::Missing)
    }
}

impl MemRegistry {
    pub fn new(state: FakeState) -> MemRegistry {
        MemRegistry {
            state: Mutex::new(state),
            hook: None,
            file: None,
        }
    }

    pub fn empty() -> MemRegistry {
        MemRegistry::new(FakeState::default())
    }

    pub fn with_hook(mut self, hook: Hook) -> MemRegistry {
        self.hook = Some(hook);
        self
    }

    pub fn open(path: &Path) -> Result<MemRegistry, String> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| format!("cannot read simulated registry {}: {e}", path.display()))?;
        let state: FakeState = serde_json::from_str(&text)
            .map_err(|e| format!("invalid simulated registry {}: {e}", path.display()))?;
        Ok(MemRegistry {
            state: Mutex::new(state),
            hook: None,
            file: Some(path.to_path_buf()),
        })
    }

    pub fn file(&self) -> Option<&Path> {
        self.file.as_deref()
    }

    pub fn snapshot(&self) -> FakeState {
        self.lock().clone()
    }

    pub fn put(&self, key: &str, name: &str, v: RawValue) {
        let mut s = self.lock();
        let k = s.key_name(key).unwrap_or_else(|| key.to_string());
        let m = s.keys.entry(k).or_default();
        let n = m
            .keys()
            .find(|n| n.eq_ignore_ascii_case(name))
            .cloned()
            .unwrap_or_else(|| name.to_string());
        m.insert(n, v);
    }

    pub fn configure(&self, f: impl FnOnce(&mut FakeState)) {
        f(&mut self.lock());
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, FakeState> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn persist(&self, s: &FakeState) -> Result<(), String> {
        match &self.file {
            Some(p) => {
                let t = serde_json::to_string_pretty(s).map_err(|e| e.to_string())?;
                write_atomic(p, t.as_bytes())
            }
            None => Ok(()),
        }
    }
}

impl Registry for MemRegistry {
    fn get(&self, key: &str, name: &str) -> Read<RawValue> {
        self.lock().get(key, name)
    }

    fn set(&self, key: &str, name: &str, value: &RawValue) -> Result<(), String> {
        if let Some(h) = &self.hook {
            h(key, name);
        }
        {
            let s = self.lock();
            if s.fail_writes {
                return Err("simulated write failure".into());
            }
            if s.denied(key) {
                return Err("access denied".into());
            }
        }
        let mut v = value.clone();
        if self.lock().corrupt_writes {
            v.data.iter_mut().for_each(|b| *b ^= 0x5a);
        }
        self.put(key, name, v);
        let s = self.lock().clone();
        self.persist(&s)
    }

    fn delete(&self, key: &str, name: &str) -> Result<(), String> {
        if let Some(h) = &self.hook {
            h(key, name);
        }
        let snapshot = {
            let mut s = self.lock();
            if s.fail_writes {
                return Err("simulated write failure".into());
            }
            if s.denied(key) {
                return Err("access denied".into());
            }
            if !s.corrupt_writes {
                if let Some(k) = s.key_name(key) {
                    if let Some(m) = s.keys.get_mut(&k) {
                        m.retain(|n, _| !n.eq_ignore_ascii_case(name));
                    }
                }
            }
            s.clone()
        };
        self.persist(&snapshot)
    }
}

impl Source for MemRegistry {
    fn value(&self, key: &str, name: &str) -> Read<RegValue> {
        self.lock().get(key, name).map(|v| v.decode())
    }

    fn values(&self, key: &str) -> Read<Vec<(String, RegValue)>> {
        let s = self.lock();
        if s.denied(key) {
            return Read::Denied;
        }
        if !s.exists(key) {
            return Read::Missing;
        }
        Read::Ok(
            s.key_name(key)
                .map(|k| {
                    s.keys[&k]
                        .iter()
                        .map(|(n, v)| (n.clone(), v.decode()))
                        .collect()
                })
                .unwrap_or_default(),
        )
    }

    fn subkeys(&self, key: &str) -> Read<Vec<String>> {
        let s = self.lock();
        if s.denied(key) {
            return Read::Denied;
        }
        if !s.exists(key) {
            return Read::Missing;
        }
        let prefix = format!("{}\\", norm(key));
        let mut out: Vec<String> = Vec::new();
        for p in s.keys.keys() {
            let t = p.trim_matches('\\');
            if t.to_ascii_lowercase().starts_with(&prefix) {
                let rest = &t[prefix.len()..];
                let child = rest.split('\\').next().unwrap_or(rest).to_string();
                if !child.is_empty() && !out.iter().any(|c| c.eq_ignore_ascii_case(&child)) {
                    out.push(child);
                }
            }
        }
        Read::Ok(out)
    }

    fn startup_folder(&self, _which: StartupFolder) -> (String, Read<Vec<String>>) {
        (String::new(), Read::Missing)
    }

    fn tasks_csv(&self) -> Read<String> {
        Read::Missing
    }
}
