pub mod epic;
pub mod gog;
pub mod heroic;
pub mod lutris;
pub mod steam;

use crate::env::Env;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StoreId {
    Steam,
    Epic,
    Gog,
    Heroic,
    Lutris,
    Manual,
}

impl StoreId {
    pub const DETECTED: [StoreId; 5] = [
        StoreId::Steam,
        StoreId::Epic,
        StoreId::Gog,
        StoreId::Heroic,
        StoreId::Lutris,
    ];
    pub fn id(self) -> &'static str {
        match self {
            StoreId::Steam => "steam",
            StoreId::Epic => "epic",
            StoreId::Gog => "gog",
            StoreId::Heroic => "heroic",
            StoreId::Lutris => "lutris",
            StoreId::Manual => "manual",
        }
    }
    pub fn parse(s: &str) -> Option<StoreId> {
        StoreId::DETECTED
            .into_iter()
            .chain([StoreId::Manual])
            .find(|x| x.id() == s)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Launch {
    Url {
        url: String,
    },
    Exec {
        program: String,
        args: Vec<String>,
        cwd: Option<String>,
    },
    None {
        reason: String,
    },
}

#[derive(Debug, Clone, Serialize)]
pub struct Game {
    pub key: String,
    pub store: StoreId,
    pub id: String,
    pub name: String,
    pub install_dir: Option<String>,
    pub reported_size: Option<u64>,
    pub launch: Launch,
    pub source: Option<String>,
    pub runner: Option<String>,
    pub platform: Option<String>,
    pub version: Option<String>,
    pub issues: Vec<String>,
    pub added_by_user: bool,
}

impl Game {
    pub fn new(store: StoreId, key: String, id: String, name: String, launch: Launch) -> Game {
        Game {
            key,
            store,
            id,
            name,
            install_dir: None,
            reported_size: None,
            launch,
            source: None,
            runner: None,
            platform: None,
            version: None,
            issues: Vec::new(),
            added_by_user: false,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Searched {
    pub path: String,
    pub found: bool,
    pub extra: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Problem {
    pub path: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Skipped {
    pub path: String,
    pub reason: &'static str,
    pub count: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct StoreReport {
    pub store: StoreId,
    pub found: bool,
    pub searched: Vec<Searched>,
    pub games: usize,
    pub problems: Vec<Problem>,
    pub skipped: Vec<Skipped>,
    pub note: Option<&'static str>,
}

impl StoreReport {
    pub fn new(store: StoreId) -> StoreReport {
        StoreReport {
            store,
            found: false,
            searched: Vec::new(),
            games: 0,
            problems: Vec::new(),
            skipped: Vec::new(),
            note: None,
        }
    }
    pub fn search(&mut self, p: &Path, extra: bool) -> bool {
        let found = p.exists();
        let path = p.display().to_string();
        if !self.searched.iter().any(|s| s.path == path) {
            self.searched.push(Searched { path, found, extra });
        }
        self.found |= found;
        found
    }
    pub fn problem(&mut self, p: &Path, message: impl Into<String>) {
        self.problems.push(Problem {
            path: p.display().to_string(),
            message: message.into(),
        });
    }
    pub fn skip(&mut self, p: &Path, reason: &'static str, count: usize) {
        self.skipped.push(Skipped {
            path: p.display().to_string(),
            reason,
            count,
        });
    }
}

pub type Extra = BTreeMap<StoreId, Vec<PathBuf>>;

#[derive(Debug, Clone, Serialize)]
pub struct Scan {
    pub games: Vec<Game>,
    pub stores: Vec<StoreReport>,
}

pub const MAX_FILE: u64 = 4 << 20;

pub fn read_bytes(p: &Path) -> std::io::Result<Vec<u8>> {
    use std::io::Read;
    if !std::fs::metadata(p)?.is_file() {
        return Err(std::io::Error::other("not a file"));
    }
    let f = std::fs::File::open(p)?;
    let mut s = Vec::new();
    f.take(MAX_FILE + 1).read_to_end(&mut s)?;
    if s.len() as u64 > MAX_FILE {
        return Err(std::io::Error::other(format!(
            "file larger than {} MiB",
            MAX_FILE >> 20
        )));
    }
    Ok(s)
}

pub fn read_text(p: &Path) -> std::io::Result<String> {
    Ok(String::from_utf8_lossy(&read_bytes(p)?).into_owned())
}

pub fn list_files(dir: &Path, pred: impl Fn(&str) -> bool) -> std::io::Result<Vec<PathBuf>> {
    let mut out: Vec<PathBuf> = std::fs::read_dir(dir)?
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().map(|t| t.is_file()).unwrap_or(false))
        .filter(|e| e.file_name().to_str().is_some_and(&pred))
        .map(|e| e.path())
        .collect();
    out.sort();
    Ok(out)
}

pub fn list_dirs(dir: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut out: Vec<PathBuf> = std::fs::read_dir(dir)?
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
        .map(|e| e.path())
        .collect();
    out.sort();
    Ok(out)
}

pub fn safe_id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 200
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

pub fn url_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

pub fn native_path(base: &Path, rel: &str) -> PathBuf {
    let mut p = base.to_path_buf();
    for part in rel
        .split(['\\', '/'])
        .filter(|x| !x.is_empty() && *x != ".")
    {
        p.push(part);
    }
    p
}

pub fn scan_all(env: &Env, extra: &Extra) -> Scan {
    let none = Vec::new();
    let x = |s: StoreId| extra.get(&s).unwrap_or(&none);
    let parts = [
        steam::scan(env, x(StoreId::Steam)),
        epic::scan(env, x(StoreId::Epic)),
        gog::scan(env, x(StoreId::Gog)),
        heroic::scan(env, x(StoreId::Heroic)),
        lutris::scan(env, x(StoreId::Lutris)),
    ];
    let mut games = Vec::new();
    let mut stores = Vec::new();
    let mut seen = HashSet::new();
    for (g, mut r) in parts {
        let mut n = 0;
        for game in g {
            if seen.insert(game.key.clone()) {
                games.push(game);
                n += 1;
            }
        }
        r.games = n;
        stores.push(r);
    }
    Scan { games, stores }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn helpers() {
        assert!(safe_id("570"));
        assert!(safe_id("Fortnite_1.2"));
        assert!(!safe_id("a b"));
        assert!(!safe_id("a&b"));
        assert!(!safe_id(""));
        assert_eq!(url_encode("a b&c"), "a%20b%26c");
        assert_eq!(
            native_path(Path::new("/g"), "bin\\x64\\game.exe"),
            Path::new("/g/bin/x64/game.exe")
        );
    }
}
