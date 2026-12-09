use crate::stores::{Game, Launch, StoreId};
use crate::{now_ms, write_atomic, Error, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub const FILE: &str = "library.json";
pub const FORMAT: &str = "openlauncher-library";
pub const VERSION: u32 = 1;
const MAX_TEXT: usize = 4096;
const MAX_NAME: usize = 200;
const MAX_TAG: usize = 40;
const MAX_TAGS: usize = 20;
pub const MAX_EXTRA: usize = 32;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub id: String,
    pub name: String,
    pub program: String,
    #[serde(default)]
    pub args: String,
    #[serde(default)]
    pub working_dir: String,
    #[serde(default)]
    pub added_at: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SizeInfo {
    pub bytes: u64,
    pub files: u64,
    pub skipped: u64,
    pub at: i64,
    pub path: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Meta {
    #[serde(default)]
    pub favourite: bool,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confirmed: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<SizeInfo>,
}

impl Meta {
    pub fn is_empty(&self) -> bool {
        !self.favourite && self.tags.is_empty() && self.confirmed.is_none() && self.size.is_none()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    #[serde(default)]
    pub extra_dirs: BTreeMap<StoreId, Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Library {
    pub format: String,
    pub version: u32,
    #[serde(default)]
    pub entries: Vec<Entry>,
    #[serde(default)]
    pub meta: BTreeMap<String, Meta>,
    #[serde(default)]
    pub settings: Settings,
}

impl Default for Library {
    fn default() -> Library {
        Library {
            format: FORMAT.into(),
            version: VERSION,
            entries: Vec::new(),
            meta: BTreeMap::new(),
            settings: Settings::default(),
        }
    }
}

pub fn path(data: &Path) -> PathBuf {
    data.join(FILE)
}

pub fn load(data: &Path) -> Result<Library> {
    let p = path(data);
    let bytes = match std::fs::read(&p) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Library::default()),
        Err(e) => return Err(Error::io(&p, &e)),
    };
    let lib: Library = serde_json::from_slice(&bytes).map_err(|e| {
        Error::new(
            "library_corrupt",
            format!("{} cannot be read: {e}", p.display()),
        )
        .with("path", p.display().to_string())
    })?;
    if lib.format != FORMAT {
        return Err(Error::new(
            "library_corrupt",
            format!("{} is not an OpenLauncher library", p.display()),
        )
        .with("path", p.display().to_string()));
    }
    if lib.version > VERSION {
        return Err(Error::new(
            "library_newer",
            format!("{} was written by a newer OpenLauncher", p.display()),
        )
        .with("path", p.display().to_string()));
    }
    Ok(lib)
}

pub fn save(data: &Path, lib: &Library) -> Result<()> {
    let mut lib = lib.clone();
    lib.meta.retain(|_, m| !m.is_empty());
    let bytes = serde_json::to_vec_pretty(&lib).map_err(|e| Error::new("io", e.to_string()))?;
    write_atomic(&path(data), &bytes)
}

fn check_text(field: &str, v: &str, max: usize, required: bool) -> Result<String> {
    let t = v.trim();
    if required && t.is_empty() {
        return Err(Error::required(field));
    }
    if t.chars().count() > max {
        return Err(
            Error::new("too_long", format!("{field}: at most {max} characters"))
                .with("field", field)
                .with("max", max),
        );
    }
    if t.chars().any(|c| c.is_control() && c != '\t') {
        return Err(Error::new(
            "control_chars",
            format!("{field} contains control characters"),
        )
        .with("field", field));
    }
    Ok(t.to_string())
}

pub fn clean_tags(tags: &[String]) -> Result<Vec<String>> {
    let mut out: Vec<String> = Vec::new();
    for t in tags {
        let t = check_text("tags", t, MAX_TAG, false)?;
        if !t.is_empty() && !out.iter().any(|x| x.to_lowercase() == t.to_lowercase()) {
            out.push(t);
        }
    }
    if out.len() > MAX_TAGS {
        return Err(
            Error::new("too_many_tags", format!("at most {MAX_TAGS} tags"))
                .with("field", "tags")
                .with("max", MAX_TAGS),
        );
    }
    Ok(out)
}

pub fn validate(e: &Entry) -> Result<Entry> {
    let id = e.id.trim();
    if id.is_empty() || id.len() > 64 || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
    {
        return Err(Error::invalid("id", format!("invalid entry id {id:?}")));
    }
    Ok(Entry {
        id: id.to_string(),
        name: check_text("name", &e.name, MAX_NAME, true)?,
        program: check_text("program", &e.program, MAX_TEXT, true)?,
        args: check_text("args", &e.args, MAX_TEXT, false)?,
        working_dir: check_text("working_dir", &e.working_dir, MAX_TEXT, false)?,
        added_at: e.added_at,
    })
}

pub fn new_id(lib: &Library) -> String {
    let mut n = now_ms();
    loop {
        let id = format!("m{n:x}");
        if !lib.entries.iter().any(|e| e.id == id) {
            return id;
        }
        n += 1;
    }
}

pub fn clean_extra(
    extra: &BTreeMap<StoreId, Vec<String>>,
) -> Result<BTreeMap<StoreId, Vec<String>>> {
    let mut out = BTreeMap::new();
    for (k, v) in extra {
        if *k == StoreId::Manual {
            continue;
        }
        let mut list: Vec<String> = Vec::new();
        for p in v {
            let p = check_text("extra_dirs", p, MAX_TEXT, false)?;
            if p.is_empty() || list.contains(&p) {
                continue;
            }
            if !Path::new(&p).is_absolute() {
                return Err(
                    Error::new("not_absolute", format!("{p} is not an absolute path"))
                        .with("field", "extra_dirs")
                        .with("path", p),
                );
            }
            list.push(p);
        }
        if list.len() > MAX_EXTRA {
            return Err(Error::new(
                "too_many_dirs",
                format!("at most {MAX_EXTRA} folders per store"),
            )
            .with("max", MAX_EXTRA));
        }
        if !list.is_empty() {
            out.insert(*k, list);
        }
    }
    Ok(out)
}

pub const KEY_PREFIX: &str = "manual:";

pub fn entry_game(e: &Entry) -> Game {
    let args = crate::launch::split_args(&e.args);
    let cwd = Some(e.working_dir.clone()).filter(|w| !w.is_empty());
    let mut g = Game::new(
        StoreId::Manual,
        format!("{KEY_PREFIX}{}", e.id),
        e.id.clone(),
        e.name.clone(),
        Launch::Exec {
            program: e.program.clone(),
            args,
            cwd: cwd.clone(),
        },
    );
    g.install_dir = cwd.or_else(|| {
        Path::new(&e.program)
            .parent()
            .filter(|p| p.is_absolute())
            .map(|p| p.display().to_string())
    });
    g
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags_and_validation() {
        assert_eq!(
            clean_tags(&[" Co-op ".into(), "co-op".into(), "".into(), "RPG".into()]).unwrap(),
            vec!["Co-op", "RPG"]
        );
        assert_eq!(clean_tags(&["x".repeat(41)]).unwrap_err().code, "too_long");
        let many: Vec<String> = (0..21).map(|i| format!("t{i}")).collect();
        assert_eq!(clean_tags(&many).unwrap_err().code, "too_many_tags");
        let e = Entry {
            id: "m1".into(),
            name: "  Game ".into(),
            program: "/opt/game/run".into(),
            args: String::new(),
            working_dir: String::new(),
            added_at: 0,
        };
        assert_eq!(validate(&e).unwrap().name, "Game");
        assert_eq!(
            validate(&Entry {
                name: " ".into(),
                ..e.clone()
            })
            .unwrap_err()
            .code,
            "required"
        );
        assert_eq!(
            validate(&Entry {
                program: "a\u{7}b".into(),
                ..e.clone()
            })
            .unwrap_err()
            .code,
            "control_chars"
        );
        assert_eq!(
            validate(&Entry {
                id: "../x".into(),
                ..e
            })
            .unwrap_err()
            .code,
            "invalid"
        );
    }
}
