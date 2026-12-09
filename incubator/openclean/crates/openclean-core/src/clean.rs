use crate::analyze::{mtime_of, now, unique_id, Analysis, Category};
use crate::error::{Error, Result};
use crate::protect::protected;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Entry {
    pub original: String,
    pub stored: String,
    pub size: u64,
    pub folder: bool,
    pub category: Category,
    #[serde(default)]
    pub restored: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Batch {
    pub id: String,
    pub created: i64,
    pub entries: Vec<Entry>,
}

impl Batch {
    pub fn bytes(&self) -> u64 {
        self.entries
            .iter()
            .filter(|e| !e.restored)
            .map(|e| e.size)
            .sum()
    }
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Failure {
    pub path: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct CleanReport {
    pub batch: Option<String>,
    pub moved: u64,
    pub bytes: u64,
    pub failed: Vec<Failure>,
    pub cancelled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct HistoryEntry {
    pub at: i64,
    pub action: String,
    pub batch: String,
    pub items: u64,
    pub bytes: u64,
    pub failed: u64,
}

pub struct Store {
    pub dir: PathBuf,
}

pub struct Lock(#[allow(dead_code)] fs::File);

impl Store {
    pub fn open(dir: &Path) -> Result<Store> {
        fs::create_dir_all(dir.join("quarantine"))?;
        Ok(Store {
            dir: dir.to_path_buf(),
        })
    }

    pub fn lock(&self) -> Result<Lock> {
        let f = fs::File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(self.dir.join("openclean.lock"))?;
        match f.try_lock() {
            Ok(()) => Ok(Lock(f)),
            Err(fs::TryLockError::WouldBlock) => {
                Err(Error::Busy("another OpenClean operation is running".into()))
            }
            Err(fs::TryLockError::Error(e)) => Err(e.into()),
        }
    }

    fn write_json<T: Serialize>(&self, rel: &Path, v: &T) -> Result<()> {
        let p = self.dir.join(rel);
        let tmp = p.with_extension("tmp");
        fs::write(&tmp, serde_json::to_vec_pretty(v)?)?;
        fs::rename(tmp, p)?;
        Ok(())
    }

    pub fn save_analysis(&self, a: &Analysis) -> Result<()> {
        self.write_json(Path::new("analysis.json"), a)
    }

    pub fn analysis(&self) -> Result<Analysis> {
        let p = self.dir.join("analysis.json");
        if !p.exists() {
            return Err(Error::NotFound(
                "no analysis yet; run an analysis first".into(),
            ));
        }
        Ok(serde_json::from_slice(&fs::read(p)?)?)
    }

    fn log(&self, h: &HistoryEntry) -> Result<()> {
        use std::io::Write;
        let mut f = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.dir.join("history.jsonl"))?;
        writeln!(f, "{}", serde_json::to_string(h)?)?;
        Ok(())
    }

    pub fn history(&self) -> Result<Vec<HistoryEntry>> {
        let p = self.dir.join("history.jsonl");
        if !p.exists() {
            return Ok(vec![]);
        }
        Ok(fs::read_to_string(p)?
            .lines()
            .filter_map(|l| serde_json::from_str(l).ok())
            .collect())
    }

    pub fn batches(&self) -> Result<Vec<Batch>> {
        let mut out = vec![];
        for e in fs::read_dir(self.dir.join("quarantine"))?.flatten() {
            if let Ok(b) = fs::read(e.path().join("manifest.json"))
                .map_err(Error::from)
                .and_then(|d| Ok(serde_json::from_slice::<Batch>(&d)?))
            {
                out.push(b);
            }
        }
        out.sort_by(|a, b| b.created.cmp(&a.created).then(b.id.cmp(&a.id)));
        Ok(out)
    }

    fn batch(&self, id: &str) -> Result<Batch> {
        if id.is_empty() || id.contains(['/', '\\', '.']) {
            return Err(Error::Invalid(format!("batch {id}")));
        }
        let p = self.dir.join("quarantine").join(id).join("manifest.json");
        Ok(serde_json::from_slice(
            &fs::read(&p).map_err(|_| Error::NotFound(format!("batch {id}")))?,
        )?)
    }

    pub fn clean(
        &self,
        analysis_id: &str,
        selection: &[u64],
        cancel: &AtomicBool,
        progress: &mut dyn FnMut(u64, u64),
    ) -> Result<CleanReport> {
        let _lock = self.lock()?;
        let a = self.analysis()?;
        if a.id != analysis_id {
            return Err(Error::Refused(
                "the analysis changed; analyse again before cleaning".into(),
            ));
        }
        let wanted: HashSet<u64> = selection.iter().copied().collect();
        if wanted.is_empty() {
            return Err(Error::Invalid("nothing selected".into()));
        }
        let by_id: HashMap<u64, _> = a.items.iter().map(|i| (i.id, i)).collect();
        if let Some(bad) = wanted.iter().find(|id| !by_id.contains_key(id)) {
            return Err(Error::NotFound(format!("item {bad}")));
        }
        for g in &a.groups {
            if g.items.iter().all(|i| wanted.contains(i)) {
                return Err(Error::Refused(format!("every copy of a duplicate group would be removed ({} files); keep at least one", g.items.len())));
            }
        }
        let mut id = unique_id();
        while self.dir.join("quarantine").join(&id).exists() {
            id.push('a');
        }
        let bdir = self.dir.join("quarantine").join(&id);
        fs::create_dir_all(bdir.join("files"))?;
        let mut batch = Batch {
            id: id.clone(),
            created: now(),
            entries: vec![],
        };
        let mut rep = CleanReport {
            batch: Some(id.clone()),
            moved: 0,
            bytes: 0,
            failed: vec![],
            cancelled: false,
        };
        let mut order: Vec<u64> = wanted.into_iter().collect();
        order.sort();
        let total = order.len() as u64;
        for (n, iid) in order.iter().enumerate() {
            if cancel.load(Ordering::Relaxed) {
                rep.cancelled = true;
                break;
            }
            progress(n as u64, total);
            let it = by_id[iid];
            let src = PathBuf::from(&it.path);
            let fail = |reason: String| Failure {
                path: it.path.clone(),
                reason,
            };
            if let Some(why) = protected(&src) {
                rep.failed.push(fail(format!("protected ({why})")));
                continue;
            }
            let m = match fs::symlink_metadata(&src) {
                Ok(m) => m,
                Err(e) => {
                    rep.failed.push(fail(format!("no longer available: {e}")));
                    continue;
                }
            };
            if m.file_type().is_symlink() || m.is_dir() != it.folder {
                rep.failed.push(fail("changed since the analysis".into()));
                continue;
            }
            if !it.folder && (m.len() != it.size || mtime_of(&m) != it.mtime) {
                rep.failed.push(fail("changed since the analysis".into()));
                continue;
            }
            let stored = bdir.join("files").join(n.to_string());
            fs::create_dir_all(&stored)?;
            let name = src
                .file_name()
                .map(|n| n.to_os_string())
                .unwrap_or_default();
            let dst = stored.join(name);
            match move_path(&src, &dst) {
                Ok(()) => {
                    rep.moved += 1;
                    rep.bytes += it.size;
                    batch.entries.push(Entry {
                        original: it.path.clone(),
                        stored: dst
                            .strip_prefix(&self.dir)
                            .unwrap_or(&dst)
                            .to_string_lossy()
                            .into_owned(),
                        size: it.size,
                        folder: it.folder,
                        category: it.category,
                        restored: false,
                    });
                    self.write_json(
                        &bdir.strip_prefix(&self.dir).unwrap().join("manifest.json"),
                        &batch,
                    )?;
                }
                Err(e) => {
                    let _ = fs::remove_dir(&stored);
                    rep.failed.push(fail(e.to_string()));
                }
            }
        }
        progress(total, total);
        if batch.entries.is_empty() {
            let _ = fs::remove_dir_all(&bdir);
            rep.batch = None;
        }
        self.log(&HistoryEntry {
            at: now(),
            action: "clean".into(),
            batch: id,
            items: rep.moved,
            bytes: rep.bytes,
            failed: rep.failed.len() as u64,
        })?;
        Ok(rep)
    }

    pub fn restore(&self, id: &str) -> Result<CleanReport> {
        let _lock = self.lock()?;
        let mut b = self.batch(id)?;
        let mut rep = CleanReport {
            batch: Some(id.into()),
            moved: 0,
            bytes: 0,
            failed: vec![],
            cancelled: false,
        };
        for e in b.entries.iter_mut().filter(|e| !e.restored) {
            let dst = PathBuf::from(&e.original);
            if dst.exists() {
                rep.failed.push(Failure {
                    path: e.original.clone(),
                    reason: "a file with this name exists again".into(),
                });
                continue;
            }
            if let Some(parent) = dst.parent() {
                fs::create_dir_all(parent)?;
            }
            match move_path(&self.dir.join(&e.stored), &dst) {
                Ok(()) => {
                    e.restored = true;
                    rep.moved += 1;
                    rep.bytes += e.size;
                }
                Err(err) => rep.failed.push(Failure {
                    path: e.original.clone(),
                    reason: err.to_string(),
                }),
            }
        }
        let rel = Path::new("quarantine").join(id);
        if b.entries.iter().all(|e| e.restored) {
            fs::remove_dir_all(self.dir.join(&rel))?;
        } else {
            self.write_json(&rel.join("manifest.json"), &b)?;
        }
        self.log(&HistoryEntry {
            at: now(),
            action: "restore".into(),
            batch: id.into(),
            items: rep.moved,
            bytes: rep.bytes,
            failed: rep.failed.len() as u64,
        })?;
        Ok(rep)
    }

    pub fn purge(&self, id: &str) -> Result<u64> {
        let _lock = self.lock()?;
        let b = self.batch(id)?;
        fs::remove_dir_all(self.dir.join("quarantine").join(id))?;
        let bytes = b.bytes();
        self.log(&HistoryEntry {
            at: now(),
            action: "purge".into(),
            batch: id.into(),
            items: b.entries.iter().filter(|e| !e.restored).count() as u64,
            bytes,
            failed: 0,
        })?;
        Ok(bytes)
    }
}

fn move_path(src: &Path, dst: &Path) -> std::io::Result<()> {
    match fs::rename(src, dst) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::CrossesDevices => {
            copy_tree(src, dst)?;
            if src.is_dir() {
                fs::remove_dir_all(src)
            } else {
                fs::remove_file(src)
            }
        }
        Err(e) => Err(e),
    }
}

fn copy_tree(src: &Path, dst: &Path) -> std::io::Result<()> {
    let m = fs::symlink_metadata(src)?;
    if m.is_dir() {
        fs::create_dir_all(dst)?;
        for e in fs::read_dir(src)? {
            let e = e?;
            copy_tree(&e.path(), &dst.join(e.file_name()))?;
        }
        Ok(())
    } else if m.file_type().is_symlink() {
        Ok(())
    } else {
        fs::copy(src, dst).map(|_| ())
    }
}
