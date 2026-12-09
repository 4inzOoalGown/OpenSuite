use crate::analyze::{now, tree_sig, unique_id, Analysis, Category, Item};
use crate::error::{Error, Result};
use crate::fsx;
use crate::protect::protected;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

const MARGIN: u64 = 64 << 20;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "kebab-case")]
pub enum State {
    Pending,
    Copied,
    #[default]
    Moved,
    Restoring,
    Restored,
    Attention,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "kebab-case")]
pub enum Method {
    #[default]
    Rename,
    Copy,
}

fn one() -> u64 {
    1
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Entry {
    pub original: String,
    pub stored: String,
    pub size: u64,
    pub folder: bool,
    pub category: Category,
    #[serde(default)]
    pub restored: bool,
    #[serde(default)]
    pub state: State,
    #[serde(default)]
    pub method: Method,
    #[serde(default)]
    pub sha256: Option<String>,
    #[serde(default = "one")]
    pub links: u64,
    #[serde(default)]
    pub note: String,
}

impl Entry {
    pub fn held(&self) -> bool {
        matches!(self.state, State::Moved | State::Attention | State::Copied)
    }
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
            .filter(|e| e.held())
            .fold(0u64, |n, e| n.saturating_add(e.size))
    }

    pub fn reclaimable(&self) -> u64 {
        self.entries
            .iter()
            .filter(|e| e.held() && e.links <= 1)
            .fold(0u64, |n, e| n.saturating_add(e.size))
    }
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Failure {
    pub path: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Default)]
pub struct CleanReport {
    pub batch: Option<String>,
    pub moved: u64,
    pub bytes: u64,
    pub selected: u64,
    pub selected_bytes: u64,
    pub same_volume_bytes: u64,
    pub other_volume_bytes: u64,
    pub reclaimable_after_purge: u64,
    pub failed: Vec<Failure>,
    pub cancelled: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct PurgeReport {
    pub batch: String,
    pub items: u64,
    pub bytes: u64,
    pub reclaimable: u64,
    pub free_before: Option<u64>,
    pub free_after: Option<u64>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Default)]
pub struct RecoveryReport {
    pub completed: u64,
    pub rolled_back: u64,
    pub attention: u64,
    pub notes: Vec<String>,
}

impl RecoveryReport {
    fn changed(&self) -> bool {
        self.completed + self.rolled_back + self.attention > 0
    }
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
    #[doc(hidden)]
    pub copy_always: bool,
    #[doc(hidden)]
    pub free_space_override: Option<u64>,
}

pub struct Lock(#[allow(dead_code)] fs::File);

#[cfg(feature = "fault-injection")]
fn fault(point: &str) {
    if std::env::var("OPENCLEAN_FAULT").as_deref() == Ok(point) {
        std::process::abort();
    }
}

#[cfg(not(feature = "fault-injection"))]
fn fault(_: &str) {}

fn crosses(e: &io::Error) -> bool {
    e.kind() == io::ErrorKind::CrossesDevices
}

fn exists(p: &Path) -> bool {
    fs::symlink_metadata(p).is_ok()
}

fn copy_tree_verified(src: &Path, dst: &Path, budget: &mut u64) -> io::Result<()> {
    let m = fs::symlink_metadata(src)?;
    if fsx::meta(src, &m).reparse {
        return Err(io::Error::other("contains a link or junction"));
    }
    if !m.is_dir() && !m.is_file() {
        return Err(io::Error::other("contains a special file"));
    }
    if !m.is_dir() {
        let h = fsx::copy_file_hashed(src, dst, budget)?;
        fault("mid-copy");
        if fsx::hash_file(dst)? != h {
            return Err(io::Error::other("the copy does not match the original"));
        }
        return Ok(());
    }
    fs::create_dir(dst)?;
    for e in fs::read_dir(src)? {
        let e = e?;
        copy_tree_verified(&e.path(), &dst.join(e.file_name()), budget)?;
    }
    fsx::sync_dir(dst);
    Ok(())
}

fn same_content(a: &Path, b: &Path) -> bool {
    let (Ok(ma), Ok(mb)) = (fs::symlink_metadata(a), fs::symlink_metadata(b)) else {
        return false;
    };
    if ma.is_dir() != mb.is_dir() {
        return false;
    }
    if !ma.is_dir() {
        return ma.len() == mb.len()
            && matches!((fsx::hash_file(a), fsx::hash_file(b)), (Ok(x), Ok(y)) if x == y);
    }
    let Ok(files) = fsx::walk_files(a) else {
        return false;
    };
    files.iter().all(|(p, m)| {
        let Ok(rel) = p.strip_prefix(a) else {
            return false;
        };
        let q = b.join(rel);
        if m.is_dir() {
            q.is_dir()
        } else {
            same_content(p, &q)
        }
    })
}

fn identical(a: &Path, b: &Path) -> bool {
    let (Ok(ma), Ok(mb)) = (fs::symlink_metadata(a), fs::symlink_metadata(b)) else {
        return false;
    };
    let (ta, tb) = (ma.file_type(), mb.file_type());
    if ta.is_symlink() || tb.is_symlink() {
        return ta.is_symlink()
            && tb.is_symlink()
            && matches!((fs::read_link(a), fs::read_link(b)), (Ok(x), Ok(y)) if x == y);
    }
    if ta.is_file() && tb.is_file() {
        return ma.len() == mb.len()
            && matches!((fsx::hash_file(a), fsx::hash_file(b)), (Ok(x), Ok(y)) if x == y);
    }
    if !(ta.is_dir() && tb.is_dir()) {
        return false;
    }
    let names = |p: &Path| -> Option<Vec<std::ffi::OsString>> {
        let mut v = fs::read_dir(p)
            .ok()?
            .map(|e| e.map(|e| e.file_name()))
            .collect::<io::Result<Vec<_>>>()
            .ok()?;
        v.sort();
        Some(v)
    };
    match (names(a), names(b)) {
        (Some(x), Some(y)) if x == y => x.iter().all(|n| identical(&a.join(n), &b.join(n))),
        _ => false,
    }
}

fn same_file(a: &Path, b: &Path) -> bool {
    let id = |p: &Path| {
        fs::symlink_metadata(p)
            .ok()
            .and_then(|m| fsx::meta(p, &m).id)
    };
    matches!((id(a), id(b)), (Some(x), Some(y)) if x == y)
}

fn partial_of(dst: &Path) -> PathBuf {
    let name = dst
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    dst.with_file_name(format!(".partial-{name}"))
}

fn restore_partial(original: &Path, batch: &str, n: usize) -> PathBuf {
    original.with_file_name(format!(".openclean-restore-{batch}-{n}"))
}

fn discard(p: &Path) {
    if exists(p) {
        let _ = fsx::remove_tree(p, &mut |_| {});
    }
}

impl Store {
    pub fn open(dir: &Path) -> Result<Store> {
        fs::create_dir_all(dir.join("quarantine"))?;
        Ok(Store {
            dir: dir.to_path_buf(),
            copy_always: cfg!(feature = "fault-injection")
                && std::env::var_os("OPENCLEAN_COPY_ALWAYS").is_some(),
            free_space_override: None,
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
        fsx::write_durable(&self.dir.join(rel), &serde_json::to_vec_pretty(v)?)?;
        Ok(())
    }

    fn save_batch(&self, b: &Batch) -> Result<()> {
        self.write_json(
            &Path::new("quarantine").join(&b.id).join("manifest.json"),
            b,
        )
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
        f.sync_all()?;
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

    fn free_space(&self) -> Option<u64> {
        self.free_space_override
            .or_else(|| fsx::free_space(&self.dir).ok())
    }

    fn inside_data(&self, p: &Path) -> bool {
        p.starts_with(&self.dir)
            || fs::canonicalize(&self.dir)
                .ok()
                .zip(p.parent().and_then(|q| fs::canonicalize(q).ok()))
                .is_some_and(|(d, q)| q.starts_with(d))
    }

    pub fn check_item(&self, it: &Item) -> std::result::Result<fsx::Meta, String> {
        let src = Path::new(&it.path);
        if self.inside_data(src) {
            return Err("inside OpenClean's own data folder".into());
        }
        if let Some(why) = protected(src) {
            return Err(format!("protected ({why})"));
        }
        let root = Path::new(&it.location);
        let rel = src
            .strip_prefix(root)
            .map_err(|_| "outside the analysed location".to_string())?;
        let croot = fs::canonicalize(root)
            .map_err(|e| format!("the analysed location is no longer available: {e}"))?;
        let parent = src.parent().ok_or("no parent folder")?;
        let cparent = fs::canonicalize(parent).map_err(|e| format!("no longer available: {e}"))?;
        let expected = match rel.parent() {
            Some(r) if !r.as_os_str().is_empty() => croot.join(r),
            _ => croot,
        };
        if cparent != expected {
            return Err(
                "the path now resolves outside the analysed location (a folder was replaced by a link)"
                    .into(),
            );
        }
        let name = src.file_name().ok_or("no file name")?;
        if let Some(why) = protected(&cparent.join(name)) {
            return Err(format!("protected ({why})"));
        }
        let m = fs::symlink_metadata(src).map_err(|e| format!("no longer available: {e}"))?;
        let x = fsx::meta(src, &m);
        if x.reparse {
            return Err("is now a link or junction".into());
        }
        if x.placeholder {
            return Err("is an online-only file".into());
        }
        if m.is_dir() != it.folder {
            return Err("changed since the analysis".into());
        }
        if let (Some(want), Some(have)) = (&it.file_id, fsx::id_string(x.id)) {
            if *want != have {
                return Err("was replaced by another file since the analysis".into());
            }
        }
        if it.folder {
            let (t, special) = tree_sig(src).map_err(|e| format!("cannot be read: {e}"))?;
            if special {
                return Err("it now holds links, special files or files of another user".into());
            }
            if t.bytes != it.size || t.files != it.files || t.newest_ns != it.mtime_ns {
                return Err("changed since the analysis".into());
            }
        } else if m.len() != it.size || x.mtime_ns != it.mtime_ns {
            return Err("changed since the analysis".into());
        }
        Ok(x)
    }

    pub fn recover(&self) -> Result<RecoveryReport> {
        let _lock = self.lock()?;
        self.recover_locked()
    }

    fn recover_locked(&self) -> Result<RecoveryReport> {
        let mut rep = RecoveryReport::default();
        for d in fs::read_dir(self.dir.join("quarantine"))?.flatten() {
            let path = d.path();
            let Ok(data) = fs::read(path.join("manifest.json")) else {
                if fsx::walk_files(&path)
                    .map(|v| v.iter().all(|(_, m)| m.is_dir()))
                    .unwrap_or(false)
                {
                    let _ = fs::remove_dir_all(&path);
                }
                continue;
            };
            let mut b: Batch = serde_json::from_slice(&data)?;
            let before = rep.clone();
            let mut keep = vec![];
            for (n, mut e) in std::mem::take(&mut b.entries).into_iter().enumerate() {
                let original = PathBuf::from(&e.original);
                let stored = self.dir.join(&e.stored);
                match e.state {
                    State::Pending => {
                        discard(&partial_of(&stored));
                        match (exists(&original), exists(&stored)) {
                            (true, false) => {
                                rep.rolled_back += 1;
                                rep.notes.push(format!("{}: left in place", e.original));
                                continue;
                            }
                            (true, true) if e.method == Method::Copy => {
                                discard(&stored);
                                rep.rolled_back += 1;
                                rep.notes.push(format!("{}: left in place", e.original));
                                continue;
                            }
                            (false, true) => {
                                e.state = State::Moved;
                                rep.completed += 1;
                            }
                            (true, true) if same_file(&original, &stored) => {
                                discard(&stored);
                                rep.rolled_back += 1;
                                rep.notes.push(format!("{}: left in place", e.original));
                                continue;
                            }
                            _ => {
                                e.state = State::Attention;
                                e.note = "interrupted; check the original location".into();
                                rep.attention += 1;
                            }
                        }
                    }
                    State::Copied => {
                        if !exists(&original) {
                            e.state = State::Moved;
                            rep.completed += 1;
                        } else if self.remainder_matches(&original, &stored, &e) {
                            match fsx::remove_tree(&original, &mut |_| {}) {
                                Ok(()) => {
                                    e.state = State::Moved;
                                    rep.completed += 1;
                                }
                                Err(err) => {
                                    e.state = State::Attention;
                                    e.note = format!("original only partly removed: {err}");
                                    rep.attention += 1;
                                }
                            }
                        } else {
                            e.state = State::Attention;
                            e.note =
                                "the original changed after it was copied; both are kept".into();
                            rep.attention += 1;
                        }
                    }
                    State::Restoring => {
                        discard(&restore_partial(&original, &b.id, n));
                        match (exists(&original), exists(&stored)) {
                            (true, false) => {
                                e.state = State::Restored;
                                e.restored = true;
                                rep.completed += 1;
                            }
                            (false, true) => {
                                e.state = State::Moved;
                                rep.rolled_back += 1;
                            }
                            (true, true) => {
                                if e.method == Method::Copy && identical(&original, &stored) {
                                    discard(&stored);
                                    e.state = State::Restored;
                                    e.restored = true;
                                    rep.completed += 1;
                                } else {
                                    e.state = State::Moved;
                                    e.note = "something exists at the original place; nothing was overwritten".into();
                                    rep.rolled_back += 1;
                                }
                            }
                            (false, false) => {
                                e.state = State::Attention;
                                e.note =
                                    "neither the original nor the quarantine copy exists".into();
                                rep.attention += 1;
                            }
                        }
                    }
                    _ => {}
                }
                keep.push(e);
            }
            b.entries = keep;
            if b.entries.iter().all(|e| !e.held()) {
                if fsx::walk_files(&path.join("files"))
                    .map(|v| v.iter().all(|(_, m)| m.is_dir()))
                    .unwrap_or(true)
                {
                    let _ = fs::remove_dir_all(&path);
                } else {
                    self.save_batch(&b)?;
                }
            } else if rep != before {
                self.save_batch(&b)?;
            }
        }
        if rep.changed() {
            self.log(&HistoryEntry {
                at: now(),
                action: "recover".into(),
                batch: String::new(),
                items: rep.completed + rep.rolled_back,
                bytes: 0,
                failed: rep.attention,
            })?;
        }
        Ok(rep)
    }

    fn remainder_matches(&self, original: &Path, stored: &Path, e: &Entry) -> bool {
        if !e.folder {
            return e.sha256.is_some() && fsx::hash_file(original).ok() == e.sha256;
        }
        same_content(original, stored)
    }

    pub fn clean(
        &self,
        analysis_id: &str,
        selection: &[u64],
        cancel: &AtomicBool,
        progress: &mut dyn FnMut(u64, u64),
    ) -> Result<CleanReport> {
        let _lock = self.lock()?;
        self.recover_locked()?;
        let a = self.analysis()?;
        if a.id != analysis_id {
            return Err(Error::Refused(
                "the analysis changed; analyse again before cleaning".into(),
            ));
        }
        let mut wanted: HashSet<u64> = selection.iter().copied().collect();
        if wanted.is_empty() {
            return Err(Error::Invalid("nothing selected".into()));
        }
        let by_id: HashMap<u64, &Item> = a.items.iter().map(|i| (i.id, i)).collect();
        if let Some(bad) = wanted.iter().find(|id| !by_id.contains_key(id)) {
            return Err(Error::NotFound(format!("item {bad}")));
        }
        let doomed: Vec<(PathBuf, bool)> = wanted
            .iter()
            .map(|i| (PathBuf::from(&by_id[i].path), by_id[i].folder))
            .collect();
        let selected = wanted.clone();
        let stays = |i: &u64| {
            let p = Path::new(&by_id[i].path);
            !selected.contains(i)
                && !doomed
                    .iter()
                    .any(|(d, folder)| p == d || (*folder && p.starts_with(d)))
        };
        for g in &a.groups {
            if !g.items.iter().any(stays) {
                return Err(Error::Refused(format!("every copy of a duplicate group would be removed ({} files); keep at least one", g.items.len())));
            }
        }
        let mut rep = CleanReport {
            selected: wanted.len() as u64,
            selected_bytes: wanted
                .iter()
                .fold(0u64, |n, i| n.saturating_add(by_id[i].size)),
            ..Default::default()
        };
        let mut sha_of: HashMap<u64, String> = HashMap::new();
        for g in &a.groups {
            if !g.items.iter().any(|i| wanted.contains(i)) {
                continue;
            }
            let kept_ok = g
                .items
                .iter()
                .filter(|i| stays(i))
                .filter(|i| {
                    self.check_item(by_id[i]).is_ok()
                        && fsx::hash_file(Path::new(&by_id[i].path)).ok().as_ref()
                            == Some(&g.sha256)
                })
                .count();
            let chosen: Vec<u64> = g
                .items
                .iter()
                .copied()
                .filter(|i| wanted.contains(i))
                .collect();
            for i in &chosen {
                if kept_ok == 0 {
                    rep.failed.push(Failure {
                        path: by_id[i].path.clone(),
                        reason: "no verified copy of this file would remain".into(),
                    });
                    wanted.remove(i);
                } else {
                    sha_of.insert(*i, g.sha256.clone());
                }
            }
        }
        let data_volume = fsx::volume_of(&self.dir);
        let mut free = self.free_space();
        let id = loop {
            let id = unique_id();
            match fs::create_dir(self.dir.join("quarantine").join(&id)) {
                Ok(()) => break id,
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e.into()),
            }
        };
        let bdir = self.dir.join("quarantine").join(&id);
        fs::create_dir(bdir.join("files"))?;
        let mut batch = Batch {
            id: id.clone(),
            created: now(),
            entries: vec![],
        };
        self.save_batch(&batch)?;
        rep.batch = Some(id.clone());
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
            let x = match self.check_item(it) {
                Ok(x) => x,
                Err(why) => {
                    rep.failed.push(fail(why));
                    continue;
                }
            };
            if let Some(want) = sha_of.get(iid) {
                if fsx::hash_file(&src).ok().as_ref() != Some(want) {
                    rep.failed.push(fail("changed since the analysis".into()));
                    continue;
                }
            }
            let other_volume =
                self.copy_always || x.id.map(|(v, _)| v) != data_volume || data_volume.is_none();
            if other_volume {
                let need = it.size.saturating_add(MARGIN);
                match free {
                    Some(f) if f >= need => free = Some(f - it.size),
                    Some(f) => {
                        rep.failed.push(fail(format!(
                            "not enough free space for the quarantine copy (needs {} bytes, {} free)",
                            need, f
                        )));
                        continue;
                    }
                    None => {
                        rep.failed.push(fail(
                            "free space of the quarantine volume is unknown".into(),
                        ));
                        continue;
                    }
                }
            }
            let slot = bdir.join("files").join(n.to_string());
            fs::create_dir(&slot)?;
            let name = src
                .file_name()
                .map(|n| n.to_os_string())
                .unwrap_or_default();
            let dst = slot.join(name);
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
                state: State::Pending,
                method: if other_volume {
                    Method::Copy
                } else {
                    Method::Rename
                },
                sha256: sha_of.get(iid).cloned(),
                links: it.links,
                note: String::new(),
            });
            self.save_batch(&batch)?;
            fault("after-pending");
            let k = batch.entries.len() - 1;
            let result = if batch.entries[k].method == Method::Rename {
                match fsx::rename_noreplace(&src, &dst) {
                    Err(e) if crosses(&e) => {
                        batch.entries[k].method = Method::Copy;
                        self.save_batch(&batch)?;
                        self.copy_in(&mut batch, k, it, &src, &dst)
                    }
                    Err(e) => Err(e.to_string()),
                    Ok(()) => {
                        fsx::sync_dir(&slot);
                        Ok(())
                    }
                }
            } else {
                self.copy_in(&mut batch, k, it, &src, &dst)
            };
            match result {
                Ok(()) => {
                    batch.entries[k].state = State::Moved;
                    self.save_batch(&batch)?;
                    fault("after-moved");
                    rep.moved += 1;
                    rep.bytes = rep.bytes.saturating_add(it.size);
                    if batch.entries[k].method == Method::Copy {
                        rep.other_volume_bytes = rep.other_volume_bytes.saturating_add(it.size);
                    } else {
                        rep.same_volume_bytes = rep.same_volume_bytes.saturating_add(it.size);
                    }
                    if it.links <= 1 {
                        rep.reclaimable_after_purge =
                            rep.reclaimable_after_purge.saturating_add(it.size);
                    }
                }
                Err(reason) => {
                    if batch.entries[k].state == State::Attention {
                        self.save_batch(&batch)?;
                    } else {
                        batch.entries.pop();
                        self.save_batch(&batch)?;
                        discard(&slot);
                    }
                    rep.failed.push(fail(reason));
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

    fn copy_in(
        &self,
        batch: &mut Batch,
        k: usize,
        it: &Item,
        src: &Path,
        dst: &Path,
    ) -> std::result::Result<(), String> {
        let partial = partial_of(dst);
        if let Err(e) = copy_tree_verified(src, &partial, &mut it.size.clone()) {
            discard(&partial);
            return Err(format!("copy failed: {e}"));
        }
        if let Err(e) = fsx::rename_noreplace(&partial, dst) {
            discard(&partial);
            return Err(format!("copy failed: {e}"));
        }
        if let Some(p) = dst.parent() {
            fsx::sync_dir(p);
        }
        if !it.folder && batch.entries[k].sha256.is_none() {
            batch.entries[k].sha256 = fsx::hash_file(dst).ok();
        }
        batch.entries[k].state = State::Copied;
        self.save_batch(batch).map_err(|e| e.to_string())?;
        fault("after-copied");
        if let Err(why) = self.check_item(it) {
            discard(dst);
            return Err(format!(
                "changed while it was copied ({why}); left in place"
            ));
        }
        let mut first = true;
        if let Err(e) = fsx::remove_tree(src, &mut |_| {
            if first {
                first = false;
                fault("mid-source-removal");
            }
        }) {
            if exists(src) && self.check_item(it).is_ok() {
                discard(dst);
                return Err(format!("could not be removed: {e}; left in place"));
            }
            batch.entries[k].state = State::Attention;
            batch.entries[k].note = format!(
                "the original was only partly removed ({e}); the complete copy is in the quarantine"
            );
            return Err(batch.entries[k].note.clone());
        }
        if let Some(p) = src.parent() {
            fsx::sync_dir(p);
        }
        Ok(())
    }

    pub fn restore(&self, id: &str) -> Result<CleanReport> {
        let _lock = self.lock()?;
        self.recover_locked()?;
        let mut b = self.batch(id)?;
        let mut rep = CleanReport {
            batch: Some(id.into()),
            ..Default::default()
        };
        for n in 0..b.entries.len() {
            let e = &b.entries[n];
            if !e.held() {
                continue;
            }
            let dst = PathBuf::from(&e.original);
            let stored = self.dir.join(&e.stored);
            let conflict = |rep: &mut CleanReport, path: &str| {
                rep.failed.push(Failure {
                    path: path.into(),
                    reason: "a file with this name exists again".into(),
                })
            };
            if exists(&dst) {
                conflict(&mut rep, &e.original);
                continue;
            }
            if !exists(&stored) {
                rep.failed.push(Failure {
                    path: e.original.clone(),
                    reason: "the quarantine copy is missing".into(),
                });
                continue;
            }
            if let Some(parent) = dst.parent() {
                fs::create_dir_all(parent)?;
            }
            let previous = b.entries[n].state;
            b.entries[n].state = State::Restoring;
            self.save_batch(&b)?;
            let mut outcome = if self.copy_always {
                Err(io::Error::from(io::ErrorKind::CrossesDevices))
            } else {
                fsx::rename_noreplace(&stored, &dst)
            };
            if matches!(&outcome, Err(e) if crosses(e)) {
                let partial = restore_partial(&dst, id, n);
                discard(&partial);
                outcome = copy_tree_verified(&stored, &partial, &mut b.entries[n].size.clone())
                    .and_then(|_| fsx::rename_noreplace(&partial, &dst))
                    .inspect_err(|_| discard(&partial));
                if outcome.is_ok() {
                    b.entries[n].method = Method::Copy;
                    self.save_batch(&b)?;
                    fault("restore-after-copy");
                    outcome = fsx::remove_tree(&stored, &mut |_| {});
                }
            }
            match outcome {
                Ok(()) => {
                    fault("restore-after-rename");
                    b.entries[n].state = State::Restored;
                    b.entries[n].restored = true;
                    b.entries[n].note.clear();
                    rep.moved += 1;
                    rep.bytes = rep.bytes.saturating_add(b.entries[n].size);
                }
                Err(err) => {
                    b.entries[n].state = previous;
                    if err.kind() == io::ErrorKind::AlreadyExists {
                        conflict(&mut rep, &b.entries[n].original);
                    } else {
                        rep.failed.push(Failure {
                            path: b.entries[n].original.clone(),
                            reason: err.to_string(),
                        });
                    }
                }
            }
            self.save_batch(&b)?;
        }
        if b.entries.iter().all(|e| !e.held()) {
            fs::remove_dir_all(self.dir.join("quarantine").join(id))?;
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

    pub fn purge(&self, id: &str) -> Result<PurgeReport> {
        let _lock = self.lock()?;
        self.recover_locked()?;
        let b = self.batch(id)?;
        let free_before = self.free_space();
        fs::remove_dir_all(self.dir.join("quarantine").join(id))?;
        fsx::sync_dir(&self.dir.join("quarantine"));
        let rep = PurgeReport {
            batch: id.into(),
            items: b.entries.iter().filter(|e| e.held()).count() as u64,
            bytes: b.bytes(),
            reclaimable: b.reclaimable(),
            free_before,
            free_after: self.free_space(),
        };
        self.log(&HistoryEntry {
            at: now(),
            action: "purge".into(),
            batch: id.into(),
            items: rep.items,
            bytes: rep.bytes,
            failed: 0,
        })?;
        Ok(rep)
    }
}
