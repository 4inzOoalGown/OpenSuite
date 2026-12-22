use crate::library::{self, clean_tags, validate, Entry, Library};
use crate::playlog::{self, Record};
use crate::{iso, now_ms, stamp, Error, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashSet};
use std::io::Write;
use std::path::{Path, PathBuf};

pub const FORMAT: &str = "openlauncher-export";
pub const VERSION: u32 = 1;
pub const MAX_IMPORT: u64 = 32 << 20;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MetaOut {
    #[serde(default)]
    pub favourite: bool,
    #[serde(default)]
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Export {
    pub format: String,
    pub version: u32,
    #[serde(default)]
    pub exported_at: String,
    #[serde(default)]
    pub app_version: String,
    #[serde(default)]
    pub entries: Vec<Entry>,
    #[serde(default)]
    pub meta: BTreeMap<String, MetaOut>,
    #[serde(default)]
    pub plays: Vec<Record>,
}

pub fn build(lib: &Library, plays: &[Record]) -> Export {
    Export {
        format: FORMAT.into(),
        version: VERSION,
        exported_at: iso(now_ms()),
        app_version: env!("CARGO_PKG_VERSION").into(),
        entries: lib.entries.clone(),
        meta: lib
            .meta
            .iter()
            .filter(|(_, m)| m.favourite || !m.tags.is_empty())
            .map(|(k, m)| {
                (
                    k.clone(),
                    MetaOut {
                        favourite: m.favourite,
                        tags: m.tags.clone(),
                    },
                )
            })
            .collect(),
        plays: plays.to_vec(),
    }
}

fn create_new(dir: &Path, base: &str) -> Result<(PathBuf, std::fs::File)> {
    for n in 1..1000 {
        let name = if n == 1 {
            format!("{base}.json")
        } else {
            format!("{base}-{n}.json")
        };
        let p = dir.join(name);
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&p)
        {
            Ok(f) => return Ok((p, f)),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(Error::io(&p, &e)),
        }
    }
    Err(Error::new("io", "no free file name"))
}

pub fn write(dir: &Path, doc: &Export) -> Result<PathBuf> {
    if !dir.is_dir() {
        return Err(
            Error::new("not_a_folder", format!("{} is not a folder", dir.display()))
                .with("path", dir.display().to_string()),
        );
    }
    let (p, mut f) = create_new(dir, &format!("openlauncher-library-{}", stamp(now_ms())))?;
    let bytes = serde_json::to_vec_pretty(doc).map_err(|e| Error::new("io", e.to_string()))?;
    let r = f.write_all(&bytes).and_then(|_| f.sync_all());
    if let Err(e) = r {
        drop(f);
        let _ = std::fs::remove_file(&p);
        return Err(Error::io(&p, &e));
    }
    Ok(p)
}

#[derive(Debug, Clone, Serialize)]
pub struct Issue {
    pub at: String,
    pub code: &'static str,
    pub message: String,
    pub params: serde_json::Map<String, Value>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Preview {
    pub file: String,
    pub exported_at: String,
    pub new_entries: Vec<String>,
    pub changed_entries: Vec<String>,
    pub same_entries: usize,
    pub meta_changes: usize,
    pub new_plays: usize,
    pub known_plays: usize,
    pub issues: Vec<Issue>,
}

struct Checked {
    preview: Preview,
    entries: Vec<Entry>,
    meta: BTreeMap<String, MetaOut>,
    plays: Vec<Record>,
}

fn read_doc(path: &Path) -> Result<Export> {
    let m = std::fs::metadata(path).map_err(|e| Error::io(path, &e))?;
    if !m.is_file() {
        return Err(
            Error::new("not_a_file", format!("{} is not a file", path.display()))
                .with("path", path.display().to_string()),
        );
    }
    if m.len() > MAX_IMPORT {
        return Err(Error::new(
            "too_large",
            format!("{} is larger than {} MiB", path.display(), MAX_IMPORT >> 20),
        )
        .with("max", MAX_IMPORT >> 20));
    }
    let bytes = std::fs::read(path).map_err(|e| Error::io(path, &e))?;
    let v: Value = serde_json::from_slice(&bytes).map_err(|e| {
        Error::new("not_json", format!("not valid JSON: {e}")).with("detail", e.to_string())
    })?;
    if v.get("format").and_then(Value::as_str) != Some(FORMAT) {
        return Err(Error::new(
            "wrong_format",
            "not an OpenLauncher library export",
        ));
    }
    if v.get("version")
        .and_then(Value::as_u64)
        .is_none_or(|x| x > VERSION as u64)
    {
        return Err(Error::new(
            "newer_format",
            "the export was written by a newer OpenLauncher",
        ));
    }
    serde_json::from_value(v).map_err(|e| {
        Error::new("wrong_format", format!("unexpected content: {e}")).with("detail", e.to_string())
    })
}

fn issue(at: String, e: Error) -> Issue {
    Issue {
        at,
        code: e.code,
        message: e.message,
        params: e.params,
    }
}

fn check(data: &Path, path: &Path) -> Result<Checked> {
    let doc = read_doc(path)?;
    let lib = library::load(data)?;
    let log = playlog::read(data)?;
    let mut p = Preview {
        file: path.display().to_string(),
        exported_at: doc.exported_at.clone(),
        ..Preview::default()
    };
    let mut ids = HashSet::new();
    let mut entries = Vec::new();
    for (i, e) in doc.entries.iter().enumerate() {
        let at = format!("entries[{i}]");
        match validate(e) {
            Err(err) => p.issues.push(issue(at, err)),
            Ok(e) => {
                if !ids.insert(e.id.clone()) {
                    p.issues.push(issue(
                        at,
                        Error::new("duplicate_id", format!("entry id {} appears twice", e.id))
                            .with("id", e.id.clone()),
                    ));
                    continue;
                }
                match lib.entries.iter().find(|x| x.id == e.id) {
                    None => p.new_entries.push(e.name.clone()),
                    Some(x) if x == &e => p.same_entries += 1,
                    Some(_) => p.changed_entries.push(e.name.clone()),
                }
                entries.push(e);
            }
        }
    }
    let mut meta = BTreeMap::new();
    for (k, m) in &doc.meta {
        let at = format!("meta[{k}]");
        if k.is_empty() || k.len() > 300 || k.chars().any(char::is_control) || !k.contains(':') {
            p.issues.push(issue(
                at,
                Error::invalid("key", format!("invalid game key {k:?}")),
            ));
            continue;
        }
        match clean_tags(&m.tags) {
            Err(err) => p.issues.push(issue(at, err)),
            Ok(tags) => {
                let cur = lib.meta.get(k);
                if cur.is_none_or(|c| c.favourite != m.favourite || c.tags != tags) {
                    p.meta_changes += 1;
                }
                meta.insert(
                    k.clone(),
                    MetaOut {
                        favourite: m.favourite,
                        tags,
                    },
                );
            }
        }
    }
    let known: HashSet<(String, &str)> = log.records.iter().map(Record::ident).collect();
    let mut plays = Vec::new();
    let mut seen = HashSet::new();
    for (i, r) in doc.plays.iter().enumerate() {
        let s = r.session();
        if s.is_empty() || s.len() > 100 {
            p.issues.push(issue(
                format!("plays[{i}]"),
                Error::invalid("session", "invalid session id"),
            ));
            continue;
        }
        let id = r.ident();
        if known.contains(&id) || !seen.insert(id) {
            p.known_plays += 1;
        } else {
            plays.push(r.clone());
        }
    }
    p.new_plays = plays.len();
    Ok(Checked {
        preview: p,
        entries,
        meta,
        plays,
    })
}

pub fn preview(data: &Path, path: &Path) -> Result<Preview> {
    Ok(check(data, path)?.preview)
}

pub fn commit(data: &Path, path: &Path) -> Result<Value> {
    let c = check(data, path)?;
    if !c.preview.issues.is_empty() {
        return Err(Error::new(
            "import_errors",
            format!(
                "{} problems in the file; nothing was imported",
                c.preview.issues.len()
            ),
        )
        .with("count", c.preview.issues.len()));
    }
    let mut lib = library::load(data)?;
    for e in c.entries {
        match lib.entries.iter_mut().find(|x| x.id == e.id) {
            Some(x) => *x = e,
            None => lib.entries.push(e),
        }
    }
    for (k, m) in c.meta {
        let cur = lib.meta.entry(k).or_default();
        cur.favourite = m.favourite;
        cur.tags = m.tags;
    }
    library::save(data, &lib)?;
    playlog::append(data, &c.plays)?;
    Ok(json!({
        "entries_new": c.preview.new_entries.len(),
        "entries_changed": c.preview.changed_entries.len(),
        "meta": c.preview.meta_changes,
        "plays": c.plays.len(),
    }))
}
