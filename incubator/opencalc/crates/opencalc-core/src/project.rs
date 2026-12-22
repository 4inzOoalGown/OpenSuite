use crate::study::{Variant, VARIANTS_MAX, VARIANTS_MIN};
use crate::{calcs, now_secs};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

pub const FORMAT: u32 = 2;
const FORMAT_PLAIN: u32 = 1;
pub const COMPARISONS_MAX: usize = 200;
pub const NAME_MAX: usize = 200;
pub const NOTES_MAX: usize = 20_000;
pub const INPUTS_MAX: usize = 64 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Entry {
    pub id: String,
    pub name: String,
    pub calc: String,
    #[serde(default)]
    pub mode: String,
    #[serde(default)]
    pub inputs: Map<String, Value>,
    #[serde(default)]
    pub notes: String,
    pub created: u64,
    pub modified: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Comparison {
    pub id: String,
    pub name: String,
    pub calc: String,
    #[serde(default)]
    pub mode: String,
    #[serde(default)]
    pub notes: String,
    pub variants: Vec<Variant>,
    pub created: u64,
    pub modified: u64,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ComparisonInput {
    #[serde(default)]
    pub id: Option<String>,
    pub name: String,
    pub calc: String,
    #[serde(default)]
    pub mode: String,
    #[serde(default)]
    pub notes: String,
    pub variants: Vec<Variant>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Project {
    pub format: u32,
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub notes: String,
    pub created: u64,
    pub modified: u64,
    #[serde(default)]
    pub entries: Vec<Entry>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub comparisons: Vec<Comparison>,
}

impl Project {
    fn stamp(&mut self) {
        self.format = if self.comparisons.is_empty() {
            FORMAT_PLAIN
        } else {
            FORMAT
        };
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Summary {
    pub id: String,
    pub name: String,
    pub entries: usize,
    pub modified: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Broken {
    pub file: String,
    pub error: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct EntryInput {
    #[serde(default)]
    pub id: Option<String>,
    pub name: String,
    pub calc: String,
    #[serde(default)]
    pub mode: String,
    #[serde(default)]
    pub inputs: Map<String, Value>,
    #[serde(default)]
    pub notes: String,
}

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn pid() -> u32 {
    #[cfg(target_os = "wasi")]
    return 0;
    #[cfg(not(target_os = "wasi"))]
    std::process::id()
}

pub fn new_id(prefix: &str) -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("{prefix}{:x}-{:x}{:x}", nanos, pid() % 0xffff, n)
}

pub fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

pub fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let dir = path.parent().unwrap_or(Path::new("."));
    fs::create_dir_all(dir)?;
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("file");
    let tmp = dir.join(format!(
        ".{name}.tmp-{}-{}",
        pid(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    let res = (|| {
        let mut f = OpenOptions::new().write(true).create_new(true).open(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        fs::rename(&tmp, path)
    })();
    if res.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    res?;
    #[cfg(unix)]
    if let Ok(d) = fs::File::open(dir) {
        let _ = d.sync_all();
    }
    Ok(())
}

pub fn write_new(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut f = OpenOptions::new().write(true).create_new(true).open(path)?;
    let res = f.write_all(bytes).and_then(|()| f.sync_all());
    drop(f);
    if res.is_err() {
        let _ = fs::remove_file(path);
    }
    res
}

fn clean_name(name: &str) -> Result<String, String> {
    let n: String = name.trim().chars().filter(|c| !c.is_control()).collect();
    if n.is_empty() {
        return Err("name must not be empty".into());
    }
    if n.chars().count() > NAME_MAX {
        return Err(format!("name is longer than {NAME_MAX} characters"));
    }
    Ok(n)
}

fn check_notes(notes: &str) -> Result<(), String> {
    if notes.chars().count() > NOTES_MAX {
        return Err(format!("notes are longer than {NOTES_MAX} characters"));
    }
    Ok(())
}

pub struct Store {
    dir: PathBuf,
}

fn write_lock() -> std::sync::MutexGuard<'static, ()> {
    static WRITE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    WRITE.lock().unwrap_or_else(|e| e.into_inner())
}

impl Store {
    pub fn new(data: &Path) -> Store {
        Store {
            dir: data.join("projects"),
        }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn path(&self, id: &str) -> Result<PathBuf, String> {
        if !valid_id(id) {
            return Err(format!("invalid project id {id:?}"));
        }
        Ok(self.dir.join(format!("{id}.json")))
    }

    pub fn list(&self) -> Result<(Vec<Summary>, Vec<Broken>), String> {
        let mut ok = vec![];
        let mut broken = vec![];
        let rd = match fs::read_dir(&self.dir) {
            Ok(r) => r,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok((ok, broken)),
            Err(e) => return Err(format!("cannot read {}: {e}", self.dir.display())),
        };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            let Some(id) = name.strip_suffix(".json") else {
                continue;
            };
            if !valid_id(id) {
                continue;
            }
            match self.get(id) {
                Ok(p) => ok.push(Summary {
                    id: p.id,
                    name: p.name,
                    entries: p.entries.len(),
                    modified: p.modified,
                }),
                Err(err) => broken.push(Broken {
                    file: name,
                    error: err,
                }),
            }
        }
        ok.sort_by(|a, b| {
            a.name
                .to_lowercase()
                .cmp(&b.name.to_lowercase())
                .then(a.id.cmp(&b.id))
        });
        broken.sort_by(|a, b| a.file.cmp(&b.file));
        Ok((ok, broken))
    }

    pub fn get(&self, id: &str) -> Result<Project, String> {
        let p = self.path(id)?;
        let b = fs::read(&p).map_err(|e| format!("cannot read project {id}: {e}"))?;
        let pr: Project = serde_json::from_slice(&b)
            .map_err(|e| format!("project file {id}.json is damaged: {e}"))?;
        if pr.format > FORMAT {
            return Err(format!(
                "project {id} was written by a newer version (format {})",
                pr.format
            ));
        }
        if pr.id != id {
            return Err(format!("project file {id}.json contains the id {}", pr.id));
        }
        Ok(pr)
    }

    pub fn save(&self, p: &Project) -> Result<(), String> {
        let path = self.path(&p.id)?;
        let b = serde_json::to_vec_pretty(p).map_err(|e| e.to_string())?;
        write_atomic(&path, &b).map_err(|e| format!("cannot save project {}: {e}", p.name))
    }

    pub fn create(&self, name: &str) -> Result<Project, String> {
        let _write = write_lock();
        self.create_unlocked(name)
    }

    fn create_unlocked(&self, name: &str) -> Result<Project, String> {
        let name = clean_name(name)?;
        let now = now_secs();
        let p = Project {
            format: FORMAT_PLAIN,
            id: new_id("p"),
            name,
            notes: String::new(),
            created: now,
            modified: now,
            entries: vec![],
            comparisons: vec![],
        };
        fs::create_dir_all(&self.dir)
            .map_err(|e| format!("cannot create {}: {e}", self.dir.display()))?;
        let path = self.path(&p.id)?;
        if path.exists() {
            return Err("project id collision, try again".into());
        }
        self.save(&p)?;
        Ok(p)
    }

    pub fn update(
        &self,
        id: &str,
        name: Option<&str>,
        notes: Option<&str>,
    ) -> Result<Project, String> {
        let _write = write_lock();
        let mut p = self.get(id)?;
        if let Some(n) = name {
            p.name = clean_name(n)?;
        }
        if let Some(n) = notes {
            check_notes(n)?;
            p.notes = n.to_string();
        }
        p.modified = now_secs();
        self.save(&p)?;
        Ok(p)
    }

    pub fn duplicate(&self, id: &str, name: Option<&str>) -> Result<Project, String> {
        let _write = write_lock();
        let src = self.get(id)?;
        let name = match name {
            Some(n) => clean_name(n)?,
            None => clean_name(&format!("{} (2)", src.name)).unwrap_or(src.name.clone()),
        };
        let mut p = self.create_unlocked(&name)?;
        p.notes = src.notes.clone();
        let now = now_secs();
        p.entries = src
            .entries
            .iter()
            .map(|e| Entry {
                id: new_id("e"),
                created: now,
                modified: now,
                ..e.clone()
            })
            .collect();
        p.comparisons = src
            .comparisons
            .iter()
            .map(|c| Comparison {
                id: new_id("c"),
                created: now,
                modified: now,
                ..c.clone()
            })
            .collect();
        p.stamp();
        self.save(&p)?;
        Ok(p)
    }

    pub fn delete(&self, id: &str) -> Result<(), String> {
        let _write = write_lock();
        let path = self.path(id)?;
        fs::remove_file(&path).map_err(|e| format!("cannot delete project {id}: {e}"))
    }

    pub fn save_entry(&self, pid: &str, input: EntryInput) -> Result<(Project, String), String> {
        let _write = write_lock();
        let mut p = self.get(pid)?;
        let name = clean_name(&input.name)?;
        if calcs::find(&input.calc).is_none() {
            return Err(format!("unknown calculation {}", input.calc));
        }
        check_notes(&input.notes)?;
        let size = serde_json::to_vec(&input.inputs)
            .map(|v| v.len())
            .unwrap_or(usize::MAX);
        if size > INPUTS_MAX {
            return Err("inputs are too large".into());
        }
        let now = now_secs();
        let id = match input.id.as_deref().filter(|s| !s.is_empty()) {
            Some(id) => {
                let e = p
                    .entries
                    .iter_mut()
                    .find(|e| e.id == id)
                    .ok_or_else(|| format!("calculation {id} is not in project {}", p.name))?;
                e.name = name;
                e.calc = input.calc;
                e.mode = input.mode;
                e.inputs = input.inputs;
                e.notes = input.notes;
                e.modified = now;
                id.to_string()
            }
            None => {
                let id = new_id("e");
                p.entries.push(Entry {
                    id: id.clone(),
                    name,
                    calc: input.calc,
                    mode: input.mode,
                    inputs: input.inputs,
                    notes: input.notes,
                    created: now,
                    modified: now,
                });
                id
            }
        };
        p.modified = now;
        self.save(&p)?;
        Ok((p, id))
    }

    pub fn duplicate_entry(
        &self,
        pid: &str,
        eid: &str,
        name: Option<&str>,
    ) -> Result<(Project, String), String> {
        let _write = write_lock();
        let mut p = self.get(pid)?;
        let i = p
            .entries
            .iter()
            .position(|e| e.id == eid)
            .ok_or_else(|| format!("calculation {eid} not found"))?;
        let now = now_secs();
        let src = p.entries[i].clone();
        let name = match name {
            Some(n) => clean_name(n)?,
            None => clean_name(&format!("{} (2)", src.name)).unwrap_or(src.name.clone()),
        };
        let id = new_id("e");
        p.entries.insert(
            i + 1,
            Entry {
                id: id.clone(),
                name,
                created: now,
                modified: now,
                ..src
            },
        );
        p.modified = now;
        self.save(&p)?;
        Ok((p, id))
    }

    pub fn delete_entry(&self, pid: &str, eid: &str) -> Result<Project, String> {
        let _write = write_lock();
        let mut p = self.get(pid)?;
        let n = p.entries.len();
        p.entries.retain(|e| e.id != eid);
        if p.entries.len() == n {
            return Err(format!("calculation {eid} not found"));
        }
        p.modified = now_secs();
        self.save(&p)?;
        Ok(p)
    }

    pub fn save_comparison(
        &self,
        pid: &str,
        input: ComparisonInput,
    ) -> Result<(Project, String), String> {
        let _write = write_lock();
        let mut p = self.get(pid)?;
        let name = clean_name(&input.name)?;
        if calcs::find(&input.calc).is_none() {
            return Err(format!("unknown calculation {}", input.calc));
        }
        check_notes(&input.notes)?;
        if !(VARIANTS_MIN..=VARIANTS_MAX).contains(&input.variants.len()) {
            return Err(format!(
                "a comparison needs {VARIANTS_MIN} to {VARIANTS_MAX} variants"
            ));
        }
        let mut variants = input.variants;
        for v in &mut variants {
            v.name = clean_name(&v.name)?;
            let size = serde_json::to_vec(&v.inputs).map_or(usize::MAX, |b| b.len());
            if size > INPUTS_MAX {
                return Err("inputs are too large".into());
            }
        }
        let now = now_secs();
        let id = match input.id.as_deref().filter(|s| !s.is_empty()) {
            Some(id) => {
                let c = p
                    .comparisons
                    .iter_mut()
                    .find(|c| c.id == id)
                    .ok_or_else(|| format!("comparison {id} is not in project {}", p.name))?;
                c.name = name;
                c.calc = input.calc;
                c.mode = input.mode;
                c.notes = input.notes;
                c.variants = variants;
                c.modified = now;
                id.to_string()
            }
            None => {
                if p.comparisons.len() >= COMPARISONS_MAX {
                    return Err(format!(
                        "a project can hold {COMPARISONS_MAX} comparisons at most"
                    ));
                }
                let id = new_id("c");
                p.comparisons.push(Comparison {
                    id: id.clone(),
                    name,
                    calc: input.calc,
                    mode: input.mode,
                    notes: input.notes,
                    variants,
                    created: now,
                    modified: now,
                });
                id
            }
        };
        p.stamp();
        p.modified = now;
        self.save(&p)?;
        Ok((p, id))
    }

    pub fn delete_comparison(&self, pid: &str, cid: &str) -> Result<Project, String> {
        let _write = write_lock();
        let mut p = self.get(pid)?;
        let n = p.comparisons.len();
        p.comparisons.retain(|c| c.id != cid);
        if p.comparisons.len() == n {
            return Err(format!("comparison {cid} not found"));
        }
        p.stamp();
        p.modified = now_secs();
        self.save(&p)?;
        Ok(p)
    }
}
