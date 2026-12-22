use crate::index::Vv;
use crate::{identity, now_ms, read_json, write_atomic, Error, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const CONFIG_FILE: &str = "config.json";
pub const DEFAULT_LISTEN: &str = "0.0.0.0:22700";
pub const MAX_PENDING: usize = 50;
pub const MAX_PAUSE_PATHS: usize = 100_000;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Config {
    pub format: u32,
    pub device_name: String,
    pub listen: String,
    pub interval_secs: u64,
    pub watch: bool,
    pub discovery: bool,
    pub limits: Limits,
    pub devices: Vec<Device>,
    pub folders: Vec<Folder>,
    pub pending_devices: Vec<PendingDevice>,
    pub pending_folders: Vec<PendingFolder>,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            format: 1,
            device_name: default_name(),
            listen: DEFAULT_LISTEN.into(),
            interval_secs: 60,
            watch: true,
            discovery: false,
            limits: Limits::default(),
            devices: vec![],
            folders: vec![],
            pending_devices: vec![],
            pending_folders: vec![],
        }
    }
}

fn default_name() -> String {
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .ok()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            std::fs::read_to_string("/etc/hostname")
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        })
        .unwrap_or_else(|| "OpenSync device".into())
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct Limits {
    pub up_kib: u64,
    pub down_kib: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub address: String,
    pub paused: bool,
    pub added_at: i64,
    pub last_seen: Option<i64>,
    pub last_address: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct PendingDevice {
    pub id: String,
    pub first: i64,
    pub last: i64,
    pub attempts: u64,
    pub address: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct PendingFolder {
    pub id: String,
    pub label: String,
    pub device: String,
    pub at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct Share {
    pub device: String,
    pub include: Vec<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Versioning {
    pub keep: u32,
    pub days: u32,
}

impl Default for Versioning {
    fn default() -> Self {
        Versioning { keep: 5, days: 30 }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Guard {
    pub max_percent: u32,
    pub max_count: u64,
    pub min_files: u64,
}

impl Default for Guard {
    fn default() -> Self {
        Guard {
            max_percent: 50,
            max_count: 1000,
            min_files: 10,
        }
    }
}

impl Guard {
    pub fn trips(&self, deletes: u64, existing: u64) -> bool {
        if deletes == 0 {
            return false;
        }
        if self.max_count > 0 && deletes > self.max_count {
            return true;
        }
        existing >= self.min_files && deletes * 100 > existing * u64::from(self.max_percent)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct PausedDelete {
    pub path: String,
    pub version: Vv,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct Pause {
    pub reason: String,
    pub device: Option<String>,
    pub deletes: u64,
    pub total: u64,
    pub at: i64,
    pub paths: Vec<PausedDelete>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct Folder {
    pub id: String,
    pub label: String,
    pub path: String,
    pub shares: Vec<Share>,
    pub ignore: Vec<String>,
    pub include: Vec<String>,
    pub versioning: Versioning,
    pub guard: Guard,
    pub paused: Option<Pause>,
    pub approved: Option<Approval>,
    pub added_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct Approval {
    pub reason: String,
    pub device: Option<String>,
    pub deletes: u64,
    pub at: i64,
}

impl Folder {
    pub fn root(&self) -> PathBuf {
        PathBuf::from(&self.path)
    }
    pub fn share(&self, device: &str) -> Option<&Share> {
        self.shares.iter().find(|s| s.device == device)
    }
}

impl Config {
    pub fn device(&self, id: &str) -> Option<&Device> {
        self.devices.iter().find(|d| d.id == id)
    }
    pub fn folder(&self, id: &str) -> Result<&Folder> {
        self.folders
            .iter()
            .find(|f| f.id == id)
            .ok_or_else(|| Error::not_found("folder", id))
    }
    pub fn folder_mut(&mut self, id: &str) -> Result<&mut Folder> {
        self.folders
            .iter_mut()
            .find(|f| f.id == id)
            .ok_or_else(|| Error::not_found("folder", id))
    }
    pub fn note_refused(&mut self, id: &str, address: Option<String>) {
        let now = now_ms();
        if let Some(p) = self.pending_devices.iter_mut().find(|p| p.id == id) {
            p.last = now;
            p.attempts += 1;
            if address.is_some() {
                p.address = address;
            }
            return;
        }
        if self.pending_devices.len() >= MAX_PENDING {
            self.pending_devices.sort_by_key(|p| p.last);
            self.pending_devices.remove(0);
        }
        self.pending_devices.push(PendingDevice {
            id: id.into(),
            first: now,
            last: now,
            attempts: 1,
            address,
        });
    }
}

#[derive(Clone, Debug)]
pub struct Store {
    pub dir: PathBuf,
}

impl Store {
    pub fn new(dir: impl Into<PathBuf>) -> Store {
        Store { dir: dir.into() }
    }
    pub fn path(&self) -> PathBuf {
        self.dir.join(CONFIG_FILE)
    }
    pub fn load(&self) -> Result<Config> {
        let c: Option<Config> = read_json(&self.path())?;
        let c = c.unwrap_or_default();
        if c.format > 1 {
            return Err(
                Error::new("config_newer", "config was written by a newer OpenSync")
                    .with("path", self.path().display().to_string()),
            );
        }
        Ok(c)
    }
    pub fn update<T>(&self, f: impl FnOnce(&mut Config) -> Result<T>) -> Result<T> {
        let _lock = FileLock::acquire(&self.dir.join("config.lock"))?;
        let mut c = self.load()?;
        let before = c.clone();
        let out = f(&mut c)?;
        if c != before {
            let bytes =
                serde_json::to_vec_pretty(&c).map_err(|e| Error::new("io", e.to_string()))?;
            write_atomic(&self.path(), &bytes)?;
        }
        Ok(out)
    }
}

pub struct FileLock(#[allow(dead_code)] std::fs::File);

impl FileLock {
    pub fn acquire(path: &Path) -> Result<FileLock> {
        if let Some(d) = path.parent() {
            std::fs::create_dir_all(d).map_err(|e| Error::io(d, &e))?;
        }
        let f = std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(path)
            .map_err(|e| Error::io(path, &e))?;
        f.lock().map_err(|e| Error::io(path, &e))?;
        Ok(FileLock(f))
    }
    pub fn try_acquire(path: &Path) -> Result<Option<FileLock>> {
        if let Some(d) = path.parent() {
            std::fs::create_dir_all(d).map_err(|e| Error::io(d, &e))?;
        }
        let f = std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(path)
            .map_err(|e| Error::io(path, &e))?;
        match f.try_lock() {
            Ok(()) => Ok(Some(FileLock(f))),
            Err(std::fs::TryLockError::WouldBlock) => Ok(None),
            Err(std::fs::TryLockError::Error(e)) => Err(Error::io(path, &e)),
        }
    }
}

pub fn valid_folder_id(id: &str) -> bool {
    (1..=64).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b'.')
}

pub fn new_folder_id() -> String {
    let mut b = [0u8; 8];
    let h = blake3::Hasher::new()
        .update(&now_ms().to_le_bytes())
        .update(&std::process::id().to_le_bytes())
        .update(format!("{:?}", std::time::Instant::now()).as_bytes())
        .finalize();
    b.copy_from_slice(&h.as_bytes()[..8]);
    let s = data_encoding::BASE32_NOPAD.encode(&b).to_lowercase();
    format!("{}-{}", &s[..5], &s[5..10])
}

pub fn clean_name(field: &str, s: &str, max: usize) -> Result<String> {
    let s = s.trim();
    if s.chars().any(|c| c.is_control()) {
        return Err(Error::new(
            "control_chars",
            format!("{field} contains control characters"),
        )
        .with("field", field));
    }
    if s.chars().count() > max {
        return Err(Error::new(
            "too_long",
            format!("{field} is longer than {max} characters"),
        )
        .with("field", field)
        .with("max", max));
    }
    Ok(s.to_string())
}

pub fn device_id(field: &str, s: &str) -> Result<String> {
    identity::normalize(s).ok_or_else(|| {
        Error::new(
            "bad_device_id",
            "not a valid device ID (52 characters A-Z, 2-7)",
        )
        .with("field", field)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guard_thresholds() {
        let g = Guard::default();
        assert!(!g.trips(0, 100));
        assert!(!g.trips(50, 100));
        assert!(g.trips(51, 100));
        assert!(!g.trips(5, 6));
        assert!(g.trips(1001, 1_000_000));
        let g = Guard {
            max_percent: 100,
            max_count: 0,
            min_files: 0,
        };
        assert!(!g.trips(10, 10));
    }

    #[test]
    fn older_config_gets_defaults_for_new_settings() {
        let d = tempfile::tempdir().unwrap();
        let s = Store::new(d.path());
        std::fs::write(
            s.path(),
            r#"{"format":1,"device_name":"Desk","listen":"0.0.0.0:22700","interval_secs":120,"limits":{"up_kib":7,"down_kib":0},
                "devices":[{"id":"X","name":"Laptop","address":"10.0.0.5:22700","paused":false,"added_at":5}],
                "folders":[{"id":"docs","label":"Docs","path":"/tmp/docs","shares":[{"device":"X","include":[]}]}]}"#,
        )
        .unwrap();
        let c = s.load().unwrap();
        assert!(c.watch && !c.discovery);
        assert_eq!((c.interval_secs, c.limits.up_kib), (120, 7));
        s.update(|c| {
            c.watch = false;
            c.discovery = true;
            Ok(())
        })
        .unwrap();
        let c = s.load().unwrap();
        assert!(!c.watch && c.discovery);
        assert_eq!(c.devices[0].address, "10.0.0.5:22700");
        assert_eq!(c.folders[0].shares[0].device, "X");
    }

    #[test]
    fn store_roundtrip_and_pending_cap() {
        let d = tempfile::tempdir().unwrap();
        let s = Store::new(d.path());
        assert_eq!(s.load().unwrap(), Config::default());
        s.update(|c| {
            for i in 0..(MAX_PENDING + 5) {
                c.note_refused(&format!("D{i}"), None);
            }
            c.note_refused("D60", Some("127.0.0.1:1".into()));
            Ok(())
        })
        .unwrap();
        let c = s.load().unwrap();
        assert_eq!(c.pending_devices.len(), MAX_PENDING);
        let p = c.pending_devices.iter().find(|p| p.id == "D54").unwrap();
        assert_eq!(p.attempts, 1);
        assert!(valid_folder_id(&new_folder_id()));
        assert!(!valid_folder_id("../x"));
    }
}
