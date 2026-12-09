use crate::analyze::{now, tree_sig, unique_id, Analysis, Category, Item, Root};
use crate::error::{Error, Result};
use crate::fsx::{self, fault};
use crate::protect::protected;
use crate::tree::{self, Dir, Info, Kind};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

pub const DEFAULT_MARGIN: u64 = 1 << 30;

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
    #[serde(default)]
    pub file_id: Option<String>,
    #[serde(default)]
    pub tree: Option<String>,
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

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Settings {
    pub quarantine_limit: Option<u64>,
    pub free_margin: u64,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            quarantine_limit: None,
            free_margin: DEFAULT_MARGIN,
        }
    }
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Usage {
    pub path: String,
    pub batches: u64,
    pub items: u64,
    pub bytes: u64,
    pub attention: u64,
    pub free: Option<u64>,
    pub limit: Option<u64>,
    pub margin: u64,
}

pub type ProbeFn = dyn Fn(&str, &Path) -> io::Result<()> + Send + Sync;

pub struct Store {
    pub dir: PathBuf,
    #[doc(hidden)]
    pub copy_always: bool,
    #[doc(hidden)]
    pub free_space_override: Option<u64>,
    #[doc(hidden)]
    pub probe: Option<Arc<ProbeFn>>,
}

pub struct Lock(#[allow(dead_code)] fs::File);

fn crosses(e: &io::Error) -> bool {
    e.kind() == io::ErrorKind::CrossesDevices
}

fn exists(p: &Path) -> bool {
    fs::symlink_metadata(p).is_ok()
}

fn identical(a: &Path, b: &Path) -> bool {
    matches!((tree::manifest_at(a), tree::manifest_at(b)), (Ok(x), Ok(y)) if tree::same_content(&x, &y))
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

fn volume_of_id(id: &Option<String>) -> Option<u64> {
    id.as_deref()
        .and_then(|s| s.split(':').next())
        .and_then(|v| u64::from_str_radix(v, 16).ok())
}

#[cfg(feature = "fault-injection")]
fn env_probe() -> Option<Arc<ProbeFn>> {
    use std::sync::atomic::AtomicUsize;
    let spec = std::env::var("OPENCLEAN_INJECT").ok()?;
    let mut parts = spec.split(':');
    let point = parts.next()?.to_string();
    let nth: usize = parts.next()?.parse().ok()?;
    let busy = parts.next() == Some("busy");
    let seen = AtomicUsize::new(0);
    Some(Arc::new(move |p: &str, _: &Path| {
        if p == point && seen.fetch_add(1, Ordering::SeqCst) + 1 >= nth {
            return Err(if busy {
                io::Error::from(io::ErrorKind::ResourceBusy)
            } else {
                io::Error::from(io::ErrorKind::PermissionDenied)
            });
        }
        Ok(())
    }))
}

#[cfg(not(feature = "fault-injection"))]
fn env_probe() -> Option<Arc<ProbeFn>> {
    None
}

type Anchor = (Dir, OsString, Option<(u64, u64)>);

struct Source {
    dir: Dir,
    name: OsString,
    info: Info,
    parent_id: Option<(u64, u64)>,
}

enum Moved {
    Done,
    Crosses,
    Failed(String),
    Kept(String),
}

impl Store {
    pub fn open(dir: &Path) -> Result<Store> {
        fs::create_dir_all(dir.join("quarantine"))?;
        Ok(Store {
            dir: dir.to_path_buf(),
            copy_always: cfg!(feature = "fault-injection")
                && std::env::var_os("OPENCLEAN_COPY_ALWAYS").is_some(),
            free_space_override: None,
            probe: env_probe(),
        })
    }

    fn probe(&self, point: &str, path: &Path) -> io::Result<()> {
        match &self.probe {
            Some(p) => p(point, path),
            None => Ok(()),
        }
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

    pub fn settings(&self) -> Settings {
        fs::read(self.dir.join("settings.json"))
            .ok()
            .and_then(|d| serde_json::from_slice(&d).ok())
            .unwrap_or_default()
    }

    pub fn set_settings(&self, s: &Settings) -> Result<Usage> {
        let _lock = self.lock()?;
        self.write_json(Path::new("settings.json"), s)?;
        self.usage()
    }

    pub fn usage(&self) -> Result<Usage> {
        let s = self.settings();
        let mut u = Usage {
            path: self.dir.join("quarantine").display().to_string(),
            batches: 0,
            items: 0,
            bytes: 0,
            attention: 0,
            free: self.free_space(),
            limit: s.quarantine_limit,
            margin: s.free_margin,
        };
        for b in self.batches()? {
            u.batches += 1;
            for e in b.entries.iter().filter(|e| e.held()) {
                u.items += 1;
                u.bytes = u.bytes.saturating_add(e.size);
                u.attention += (e.state == State::Attention) as u64;
            }
        }
        Ok(u)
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

    fn root_of<'a>(it: &Item, roots: &'a [Root]) -> std::result::Result<&'a Root, String> {
        roots
            .iter()
            .find(|r| r.path == it.location)
            .ok_or_else(|| "its location is not part of this analysis; analyse again".to_string())
    }

    fn relative(it: &Item) -> std::result::Result<PathBuf, String> {
        let rel = Path::new(&it.path)
            .strip_prefix(&it.location)
            .map_err(|_| "outside the analysed location".to_string())?;
        if rel.as_os_str().is_empty()
            || rel.components().any(|c| !matches!(c, Component::Normal(_)))
        {
            return Err("outside the analysed location".into());
        }
        Ok(rel.to_path_buf())
    }

    pub fn check_item(&self, it: &Item, roots: &[Root]) -> std::result::Result<fsx::Meta, String> {
        let src = Path::new(&it.path);
        if self.inside_data(src) {
            return Err("inside OpenClean's own data folder".into());
        }
        if let Some(why) = protected(src) {
            return Err(format!("protected ({why})"));
        }
        let root_info = Self::root_of(it, roots)?;
        let rel = Self::relative(it)?;
        let root = Path::new(&it.location);
        let croot = fs::canonicalize(root)
            .map_err(|e| format!("the analysed location is no longer available: {e}"))?;
        let real = croot.join(&rel);
        if let Some(why) = protected(&real) {
            return Err(format!("protected ({why})"));
        }
        if self.inside_data(&real) {
            return Err("inside OpenClean's own data folder".into());
        }
        if croot != Path::new(&root_info.real) {
            return Err(
                "the analysed location now resolves to another place (it was replaced by a link)"
                    .into(),
            );
        }
        let root_id = fs::symlink_metadata(&croot)
            .ok()
            .and_then(|m| fsx::id_string(fsx::meta(&croot, &m).id));
        if root_info.id.is_some() && root_id != root_info.id {
            return Err("the analysed location was replaced since the analysis".into());
        }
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

    fn anchor(&self, it: &Item, root: &Root) -> std::result::Result<Anchor, String> {
        let rel = Self::relative(it)?;
        let gone = |e: io::Error| {
            format!(
                "the analysed location changed (a folder on the way is now a link or was replaced): {}",
                fsx::reason(&e)
            )
        };
        let mut d = Dir::open_nofollow(Path::new(&root.real)).map_err(gone)?;
        let rid = d.info().map_err(gone)?.id;
        if root.id.is_some() && fsx::id_string(rid) != root.id {
            return Err("the analysed location was replaced since the analysis".into());
        }
        if let Some(p) = rel.parent() {
            for c in p.components() {
                d = d.step(c.as_os_str()).map_err(gone)?;
            }
        }
        let pid = d.info().map_err(gone)?.id;
        let name = rel.file_name().ok_or("no file name")?.to_os_string();
        Ok((d, name, pid))
    }

    fn source(&self, it: &Item, root: &Root) -> std::result::Result<Source, String> {
        let (dir, name, parent_id) = self.anchor(it, root)?;
        let info = dir
            .stat(&name)
            .map_err(|e| format!("no longer available: {}", fsx::reason(&e)))?;
        match info.kind {
            Kind::Link => return Err("is now a link or junction".into()),
            Kind::Other => return Err("is now a special file".into()),
            Kind::Dir if !it.folder => return Err("changed since the analysis".into()),
            Kind::File if it.folder => return Err("changed since the analysis".into()),
            _ => {}
        }
        if info.placeholder {
            return Err("is an online-only file".into());
        }
        if it.file_id.is_some() && fsx::id_string(info.id) != it.file_id {
            return Err("was replaced by another file since the analysis".into());
        }
        if !it.folder && (info.size != it.size || info.mtime_ns != it.mtime_ns) {
            return Err("changed since the analysis".into());
        }
        Ok(Source {
            dir,
            name,
            info,
            parent_id,
        })
    }

    fn still_anchored(&self, it: &Item, root: &Root, s: &Source) -> bool {
        self.anchor(it, root)
            .is_ok_and(|(_, _, pid)| pid.is_some() && pid == s.parent_id)
    }

    pub fn recover(&self) -> Result<RecoveryReport> {
        let _lock = self.lock()?;
        self.recover_locked()
    }

    fn copy_verified(&self, stored: &Path, e: &Entry) -> Option<tree::Manifest> {
        let m = tree::manifest_at(stored).ok()?;
        let ok = match (&e.tree, &e.sha256) {
            (Some(d), _) => tree::digest(&m) == *d,
            (None, Some(h)) if !e.folder => {
                m.len() == 1 && m.get(Path::new("")).and_then(|n| n.sha256.as_ref()) == Some(h)
            }
            _ => false,
        };
        ok.then_some(m)
    }

    fn recover_copied(
        &self,
        e: &mut Entry,
        original: &Path,
        stored: &Path,
        rep: &mut RecoveryReport,
    ) -> bool {
        match (exists(original), exists(stored)) {
            (false, true) => {
                e.state = State::Moved;
                rep.completed += 1;
                true
            }
            (false, false) => {
                e.state = State::Attention;
                e.note = "neither the original nor the quarantine copy exists".into();
                rep.attention += 1;
                true
            }
            (true, false) => {
                rep.rolled_back += 1;
                rep.notes.push(format!(
                    "{}: the quarantine copy is missing; the original was left in place",
                    e.original
                ));
                false
            }
            (true, true) => {
                let Some(cm) = self.copy_verified(stored, e) else {
                    e.state = State::Attention;
                    e.note = "the quarantine copy does not match its record; the original was kept"
                        .into();
                    rep.attention += 1;
                    return true;
                };
                let Ok((pd, name)) = tree::split(original) else {
                    e.state = State::Attention;
                    e.note = "the original location cannot be opened; both are kept".into();
                    rep.attention += 1;
                    return true;
                };
                let om = match tree::manifest(&pd, &name) {
                    Ok(m) if tree::covered(&m, &cm) => m,
                    _ => {
                        e.state = State::Attention;
                        e.note = "the original changed after it was copied; both are kept".into();
                        rep.attention += 1;
                        return true;
                    }
                };
                let probe = |p: &str, q: &Path| self.probe(p, q);
                match tree::remove_verified(&pd, &name, &om, &probe) {
                    Ok(()) => {
                        e.state = State::Moved;
                        rep.completed += 1;
                        true
                    }
                    Err(f) => {
                        let back = tree::put_back(&pd, &name, &cm, stored).is_ok()
                            && tree::manifest(&pd, &name)
                                .is_ok_and(|m| tree::same_content(&m, &cm));
                        if back {
                            discard(stored);
                            rep.rolled_back += 1;
                            rep.notes.push(format!(
                                "{}: could not be removed ({}); left in place",
                                e.original,
                                fsx::reason(&f.error)
                            ));
                            false
                        } else {
                            e.state = State::Attention;
                            e.note = format!(
                                "the original was only partly removed ({}); the complete copy is in the quarantine",
                                fsx::reason(&f.error)
                            );
                            rep.attention += 1;
                            true
                        }
                    }
                }
            }
        }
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
                            (false, true) => {
                                let id = fs::symlink_metadata(&stored)
                                    .ok()
                                    .and_then(|m| fsx::id_string(fsx::meta(&stored, &m).id));
                                if e.method == Method::Rename
                                    && e.file_id.is_some()
                                    && id != e.file_id
                                {
                                    e.state = State::Attention;
                                    e.note = "the object in the quarantine is not the analysed item; check the original location".into();
                                    rep.attention += 1;
                                } else {
                                    e.state = State::Moved;
                                    rep.completed += 1;
                                }
                            }
                            (true, true)
                                if e.method == Method::Copy && identical(&original, &stored) =>
                            {
                                discard(&stored);
                                rep.rolled_back += 1;
                                rep.notes.push(format!("{}: left in place", e.original));
                                continue;
                            }
                            (true, true)
                                if e.method == Method::Rename
                                    && fs::symlink_metadata(&stored).is_ok_and(|m| m.is_file())
                                    && same_file(&original, &stored) =>
                            {
                                let _ = fs::remove_file(&stored);
                                rep.rolled_back += 1;
                                rep.notes.push(format!("{}: left in place", e.original));
                                continue;
                            }
                            (true, true) => {
                                e.state = State::Attention;
                                e.note = "interrupted; the original and a different quarantine copy both exist and are kept".into();
                                rep.attention += 1;
                            }
                            (false, false) => {
                                e.state = State::Attention;
                                e.note = "interrupted; check the original location".into();
                                rep.attention += 1;
                            }
                        }
                    }
                    State::Copied => {
                        if !self.recover_copied(&mut e, &original, &stored, &mut rep) {
                            continue;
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
        let settings = self.settings();
        let data_volume = fsx::volume_of(&self.dir);
        let mut free = self.free_space();
        let total_bytes = wanted
            .iter()
            .fold(0u64, |n, i| n.saturating_add(by_id[i].size));
        if let Some(limit) = settings.quarantine_limit {
            let held = self.usage()?.bytes;
            if held.saturating_add(total_bytes) > limit {
                return Err(Error::Refused(format!(
                    "the quarantine would hold {} bytes, more than its limit of {} bytes ({} bytes held now); restore or delete older batches, or raise the limit",
                    held.saturating_add(total_bytes),
                    limit,
                    held
                )));
            }
        }
        let copy_bytes = wanted
            .iter()
            .filter(|i| {
                self.copy_always
                    || data_volume.is_none()
                    || volume_of_id(&by_id[i].file_id) != data_volume
            })
            .fold(0u64, |n, i| n.saturating_add(by_id[i].size));
        if copy_bytes > 0 {
            match free {
                Some(f) if f >= copy_bytes.saturating_add(settings.free_margin) => {}
                Some(f) => {
                    return Err(Error::Refused(format!(
                        "not enough free space on the quarantine volume: {} bytes must be copied and {} bytes kept free, {} bytes are free",
                        copy_bytes, settings.free_margin, f
                    )))
                }
                None => {
                    return Err(Error::Refused(
                        "free space of the quarantine volume is unknown; items on other volumes cannot be copied".into(),
                    ))
                }
            }
        }
        let mut rep = CleanReport {
            selected: wanted.len() as u64,
            selected_bytes: total_bytes,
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
                    self.check_item(by_id[i], &a.roots).is_ok()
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
            let x = match self.check_item(it, &a.roots) {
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
                if let Err(why) = Self::reserve(&mut free, it.size, settings.free_margin) {
                    rep.failed.push(fail(why));
                    continue;
                }
            }
            let root = match Self::root_of(it, &a.roots) {
                Ok(r) => r,
                Err(why) => {
                    rep.failed.push(fail(why));
                    continue;
                }
            };
            let source = match self.source(it, root) {
                Ok(s) => s,
                Err(why) => {
                    rep.failed.push(fail(why));
                    continue;
                }
            };
            let slot = bdir.join("files").join(n.to_string());
            let slot_dir = match fs::create_dir(&slot).and_then(|_| Dir::open(&slot)) {
                Ok(d) => d,
                Err(e) => {
                    discard(&slot);
                    rep.failed.push(fail(format!(
                        "the quarantine folder cannot be written: {}",
                        fsx::reason(&e)
                    )));
                    continue;
                }
            };
            let dname = source.name.clone();
            let dst = slot.join(&dname);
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
                file_id: fsx::id_string(source.info.id),
                tree: None,
            });
            self.save_batch(&batch)?;
            fault("after-pending");
            let k = batch.entries.len() - 1;
            let anchored = || self.still_anchored(it, root, &source);
            let result = if batch.entries[k].method == Method::Rename {
                match self.move_in(&source, &slot_dir, &dname, &anchored) {
                    Moved::Done => Ok(()),
                    Moved::Failed(why) => Err(why),
                    Moved::Kept(note) => {
                        batch.entries[k].state = State::Attention;
                        batch.entries[k].note = note.clone();
                        Err(note)
                    }
                    Moved::Crosses => match Self::reserve(&mut free, it.size, settings.free_margin)
                    {
                        Err(why) => Err(why),
                        Ok(()) => {
                            batch.entries[k].method = Method::Copy;
                            self.save_batch(&batch)?;
                            self.copy_in(&mut batch, k, it, &a.roots, &source, &dst, &anchored)
                        }
                    },
                }
            } else {
                self.copy_in(&mut batch, k, it, &a.roots, &source, &dst, &anchored)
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

    fn reserve(free: &mut Option<u64>, size: u64, margin: u64) -> std::result::Result<(), String> {
        let need = size.saturating_add(margin);
        match *free {
            Some(f) if f >= need => {
                *free = Some(f - size);
                Ok(())
            }
            Some(f) => Err(format!(
                "not enough free space for the quarantine copy (needs {need} bytes including the free-space margin, {f} free)"
            )),
            None => Err("free space of the quarantine volume is unknown".into()),
        }
    }

    fn move_in(&self, s: &Source, slot: &Dir, dname: &OsStr, anchored: &dyn Fn() -> bool) -> Moved {
        let at = s.dir.path().join(&s.name);
        if let Err(e) = self.probe("before-rename", &at) {
            return Moved::Failed(fsx::reason(&e));
        }
        match s.dir.stat(&s.name) {
            Ok(now) if now.unchanged(&s.info) => {}
            _ => return Moved::Failed("changed just before it was moved; left in place".into()),
        }
        let r = fsx::retry(|| {
            self.probe("rename", &at)?;
            s.dir.rename(&s.name, slot, dname)
        });
        match r {
            Err(e) if crosses(&e) => return Moved::Crosses,
            Err(e) => return Moved::Failed(format!("{}; left in place", fsx::reason(&e))),
            Ok(()) => {}
        }
        fault("after-rename");
        let _ = self.probe("after-rename", &at);
        let same = slot.stat(dname).is_ok_and(|i| i.same_object(&s.info));
        if same && anchored() {
            fsx::sync_dir(slot.path());
            return Moved::Done;
        }
        match fsx::retry(|| slot.rename(dname, &s.dir, &s.name)) {
            Ok(()) => Moved::Failed(
                "it or its folder was replaced while it was being moved; what was moved was put back"
                    .into(),
            ),
            Err(e) => Moved::Kept(format!(
                "it or its folder was replaced while it was being moved and what was moved could not be put back ({}); it is kept in the quarantine",
                fsx::reason(&e)
            )),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn copy_in(
        &self,
        batch: &mut Batch,
        k: usize,
        it: &Item,
        roots: &[Root],
        s: &Source,
        dst: &Path,
        anchored: &dyn Fn() -> bool,
    ) -> std::result::Result<(), String> {
        let partial = partial_of(dst);
        let probe = |p: &str, q: &Path| self.probe(p, q);
        let cm = match tree::copy_out(&s.dir, &s.name, &partial, &mut it.size.clone(), &probe) {
            Ok(m) => m,
            Err(e) => {
                discard(&partial);
                return Err(format!("copy failed: {}; left in place", fsx::reason(&e)));
            }
        };
        if let Err(e) = fsx::retry(|| {
            self.probe("partial-rename", &partial)?;
            fsx::rename_noreplace(&partial, dst)
        }) {
            discard(&partial);
            return Err(format!("copy failed: {}; left in place", fsx::reason(&e)));
        }
        if let Some(p) = dst.parent() {
            fsx::sync_dir(p);
        }
        if !it.folder && batch.entries[k].sha256.is_none() {
            batch.entries[k].sha256 = cm.get(Path::new("")).and_then(|n| n.sha256.clone());
        }
        batch.entries[k].tree = Some(tree::digest(&cm));
        batch.entries[k].state = State::Copied;
        self.save_batch(batch).map_err(|e| e.to_string())?;
        fault("after-copied");
        let at = s.dir.path().join(&s.name);
        let _ = self.probe("after-copied", &at);
        if let Err(why) = self.check_item(it, roots) {
            discard(dst);
            return Err(format!(
                "changed while it was copied ({why}); left in place"
            ));
        }
        let same = match tree::manifest(&s.dir, &s.name) {
            Ok(sm) => {
                let ok = tree::same_content(&sm, &cm)
                    && sm
                        .get(Path::new(""))
                        .is_some_and(|n| n.info.same_object(&s.info))
                    && anchored();
                ok.then_some(sm)
            }
            Err(_) => None,
        };
        let Some(sm) = same else {
            discard(dst);
            return Err(
                "changed while it was copied: the original no longer matches the copy file by file; left in place"
                    .into(),
            );
        };
        fault("before-source-removal");
        let _ = self.probe("before-source-removal", &at);
        match tree::remove_verified(&s.dir, &s.name, &sm, &probe) {
            Ok(()) => {
                fsx::sync_dir(s.dir.path());
                Ok(())
            }
            Err(f) if f.removed == 0 => {
                discard(dst);
                Err(format!(
                    "could not be removed: {}; left in place",
                    fsx::reason(&f.error)
                ))
            }
            Err(f) => {
                let back = tree::put_back(&s.dir, &s.name, &sm, dst).is_ok()
                    && tree::manifest(&s.dir, &s.name).is_ok_and(|m| tree::same_content(&m, &cm));
                if back {
                    discard(dst);
                    Err(format!(
                        "could not be removed completely: {}; the removed part was put back from the verified copy and the item was left in place",
                        fsx::reason(&f.error)
                    ))
                } else {
                    batch.entries[k].state = State::Attention;
                    batch.entries[k].note = format!(
                        "the original was only partly removed ({}) and could not be put back completely; the complete copy is in the quarantine",
                        fsx::reason(&f.error)
                    );
                    Err(batch.entries[k].note.clone())
                }
            }
        }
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
                if let Err(err) = fs::create_dir_all(parent) {
                    rep.failed.push(Failure {
                        path: e.original.clone(),
                        reason: fsx::reason(&err),
                    });
                    continue;
                }
            }
            let previous = b.entries[n].state;
            b.entries[n].state = State::Restoring;
            self.save_batch(&b)?;
            let mut outcome = if self.copy_always {
                Err(io::Error::from(io::ErrorKind::CrossesDevices))
            } else {
                fsx::retry(|| {
                    self.probe("restore-rename", &stored)?;
                    fsx::rename_noreplace(&stored, &dst)
                })
            };
            if matches!(&outcome, Err(e) if crosses(e)) {
                let partial = restore_partial(&dst, id, n);
                discard(&partial);
                let probe = |p: &str, q: &Path| self.probe(p, q);
                outcome = tree::split(&stored)
                    .and_then(|(d, name)| {
                        tree::copy_out(&d, &name, &partial, &mut b.entries[n].size.clone(), &probe)
                    })
                    .and_then(|_| fsx::retry(|| fsx::rename_noreplace(&partial, &dst)))
                    .inspect_err(|_| discard(&partial));
                if outcome.is_ok() {
                    b.entries[n].method = Method::Copy;
                    self.save_batch(&b)?;
                    fault("restore-after-copy");
                    if let Err(err) = fsx::remove_tree(&stored, &mut |_| {}) {
                        b.entries[n].note = format!(
                            "restored; the quarantine copy could not be removed completely ({})",
                            fsx::reason(&err)
                        );
                    }
                }
            }
            match outcome {
                Ok(()) => {
                    fault("restore-after-rename");
                    b.entries[n].state = State::Restored;
                    b.entries[n].restored = true;
                    if !b.entries[n].note.starts_with("restored;") {
                        b.entries[n].note.clear();
                    }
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
                            reason: fsx::reason(&err),
                        });
                    }
                }
            }
            self.save_batch(&b)?;
        }
        if b.entries.iter().all(|e| !e.held()) {
            let _ = fs::remove_dir_all(self.dir.join("quarantine").join(id));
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

fn same_file(a: &Path, b: &Path) -> bool {
    let id = |p: &Path| {
        fs::symlink_metadata(p)
            .ok()
            .and_then(|m| fsx::meta(p, &m).id)
    };
    matches!((id(a), id(b)), (Some(x), Some(y)) if x == y)
}
