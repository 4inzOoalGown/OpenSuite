use crate::analyze::{now, unique_id};
use crate::error::{Error, Result};
use crate::fsx;
use crate::protect::protected;
use crate::tree::{Dir, Info, Kind};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BinaryHeap, HashMap, HashSet};
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

pub const LEVEL_ROWS: usize = 500;
const FILE_MAX: u64 = 512 << 20;
const NOWHERE: u32 = u32::MAX;

#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub folders: usize,
    pub links: usize,
    pub pending: usize,
    pub depth: usize,
    pub notes: usize,
    pub largest: usize,
}

impl Default for Limits {
    fn default() -> Limits {
        Limits {
            folders: 500_000,
            links: 500_000,
            pending: 1_000_000,
            depth: 1000,
            notes: 1000,
            largest: 100,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FileType {
    Pictures,
    Videos,
    Music,
    Documents,
    Archives,
    Programs,
    Other,
}

const TYPES: &[(FileType, &[&str])] = &[
    (
        FileType::Pictures,
        &[
            "jpg", "jpeg", "png", "gif", "bmp", "tif", "tiff", "webp", "heic", "heif", "avif",
            "svg", "ico", "raw", "cr2", "cr3", "nef", "arw", "orf", "rw2", "raf", "dng", "psd",
            "xcf",
        ],
    ),
    (
        FileType::Videos,
        &[
            "mp4", "m4v", "mov", "mkv", "avi", "wmv", "webm", "mpg", "mpeg", "flv", "mts", "m2ts",
            "3gp", "vob", "ogv",
        ],
    ),
    (
        FileType::Music,
        &[
            "mp3", "flac", "wav", "ogg", "oga", "opus", "m4a", "aac", "wma", "aif", "aiff", "mid",
            "midi", "ape",
        ],
    ),
    (
        FileType::Documents,
        &[
            "doc", "docx", "odt", "rtf", "pdf", "xls", "xlsx", "xlsm", "ods", "csv", "ppt", "pptx",
            "odp", "txt", "md", "epub", "pages", "numbers", "key", "tex", "xps",
        ],
    ),
    (
        FileType::Archives,
        &[
            "zip", "7z", "rar", "tar", "gz", "tgz", "bz2", "xz", "zst", "lz4", "cab", "iso", "img",
            "dmg", "wim",
        ],
    ),
    (
        FileType::Programs,
        &[
            "exe", "msi", "msix", "appx", "dll", "sys", "com", "bat", "cmd", "ps1", "so", "dylib",
            "deb", "rpm", "appimage", "apk", "jar", "sh",
        ],
    ),
];

pub fn file_type(name: &OsStr) -> FileType {
    Path::new(name)
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .and_then(|e| {
            TYPES
                .iter()
                .find(|(_, l)| l.contains(&e.as_str()))
                .map(|(t, _)| *t)
        })
        .unwrap_or(FileType::Other)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TypeSum {
    pub kind: FileType,
    pub files: u64,
    pub bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct BigFile {
    pub bytes: u64,
    pub path: String,
    pub modified: i64,
    pub system: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Missed {
    Unreadable,
    Volume,
    Limit,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Note {
    pub kind: Missed,
    pub path: String,
    pub reason: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DiskScan {
    pub id: String,
    pub created: i64,
    pub duration_ms: u64,
    pub root: String,
    pub bytes: u64,
    pub files: u64,
    pub folders: u64,
    pub modified: i64,
    pub types: Vec<TypeSum>,
    pub largest: Vec<BigFile>,
    pub unreadable: u64,
    pub volumes: u64,
    pub limited: u64,
    pub notes: Vec<Note>,
    pub links: u64,
    pub special: u64,
    pub placeholders: u64,
    pub placeholder_bytes: u64,
    pub hard_links: u64,
    pub hard_link_bytes: u64,
    pub hard_links_over: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Rest {
    pub count: u64,
    pub files: u64,
    pub bytes: u64,
    pub modified: i64,
}

type Row = (String, u32, u64, u64, u64, u64, i64, u32, u32);

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(from = "Row", into = "Row")]
struct Folder {
    name: String,
    parent: u32,
    own_bytes: u64,
    own_files: u64,
    bytes: u64,
    files: u64,
    modified: i64,
    missed: u32,
    subs: u32,
}

impl From<Row> for Folder {
    fn from(r: Row) -> Folder {
        Folder {
            name: r.0,
            parent: r.1,
            own_bytes: r.2,
            own_files: r.3,
            bytes: r.4,
            files: r.5,
            modified: r.6,
            missed: r.7,
            subs: r.8,
        }
    }
}

impl From<Folder> for Row {
    fn from(f: Folder) -> Row {
        (
            f.name,
            f.parent,
            f.own_bytes,
            f.own_files,
            f.bytes,
            f.files,
            f.modified,
            f.missed,
            f.subs,
        )
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiskTree {
    pub scan: DiskScan,
    real: PathBuf,
    folders: Vec<Folder>,
    folded: BTreeMap<u32, Rest>,
    links: Vec<(u64, u64, u32)>,
    #[serde(skip)]
    raw: HashMap<u32, OsString>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Crumb {
    pub folder: u32,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DiskEntry {
    pub folder: Option<u32>,
    pub name: String,
    pub path: String,
    pub bytes: u64,
    pub files: u64,
    pub modified: i64,
    pub missed: u32,
    pub system: bool,
    pub linked: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Level {
    pub scan: String,
    pub folder: u32,
    pub path: String,
    pub crumbs: Vec<Crumb>,
    pub bytes: u64,
    pub files: u64,
    pub system: bool,
    pub entries: Vec<DiskEntry>,
    pub more: Option<Rest>,
    pub folded: Option<Rest>,
    pub changed: bool,
    pub problem: Option<String>,
}

fn secs(ns: i64) -> i64 {
    ns.div_euclid(1_000_000_000)
}

fn shown(real: &Path) -> PathBuf {
    if cfg!(windows) {
        let s = real.to_string_lossy();
        if let Some(r) = s.strip_prefix(r"\\?\UNC\") {
            return PathBuf::from(format!(r"\\{r}"));
        }
        if let Some(r) = s.strip_prefix(r"\\?\") {
            return PathBuf::from(r);
        }
    }
    real.to_path_buf()
}

fn text(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

fn look(dir: &Dir, name: &OsStr) -> io::Result<Info> {
    dir.stat(name).or_else(|e| {
        let p = dir.path().join(name);
        let m = fs::symlink_metadata(&p).map_err(|_| e)?;
        let x = fsx::meta(&p, &m);
        Ok(Info {
            kind: match () {
                _ if x.reparse => Kind::Link,
                _ if m.is_dir() => Kind::Dir,
                _ if m.is_file() => Kind::File,
                _ => Kind::Other,
            },
            size: m.len(),
            id: x.id,
            mtime_ns: x.mtime_ns,
            ctime_ns: 0,
            mode: 0,
            links: x.links,
            placeholder: x.placeholder,
            owned: fsx::owned(&m),
        })
    })
}

struct Todo {
    owner: u32,
    folded: Option<PathBuf>,
}

struct Walk<'a> {
    tree: DiskTree,
    limits: &'a Limits,
    volume: Option<u64>,
    pending: Vec<Todo>,
    ids: HashMap<(u64, u64), u32>,
    types: BTreeMap<FileType, (u64, u64)>,
    largest: BinaryHeap<std::cmp::Reverse<BigFile>>,
    root: PathBuf,
}

impl Walk<'_> {
    fn shown(&self, real: &Path) -> PathBuf {
        match real.strip_prefix(&self.tree.real) {
            Ok(r) if r.as_os_str().is_empty() => self.root.clone(),
            Ok(r) => self.root.join(r),
            Err(_) => real.to_path_buf(),
        }
    }

    fn miss(&mut self, owner: u32, kind: Missed, real: &Path, reason: String) {
        let n = match kind {
            Missed::Unreadable => &mut self.tree.scan.unreadable,
            Missed::Volume => &mut self.tree.scan.volumes,
            Missed::Limit => &mut self.tree.scan.limited,
        };
        *n += 1;
        let f = &mut self.tree.folders[owner as usize];
        f.missed = f.missed.saturating_add(1);
        if self.tree.scan.notes.len() < self.limits.notes {
            let path = text(&self.shown(real));
            self.tree.scan.notes.push(Note { kind, path, reason });
        }
    }

    fn entry(&mut self, dir: &Dir, name: &OsStr, at: &Todo) {
        let owner = at.owner;
        let real = || dir.path().join(name);
        let i = match look(dir, name) {
            Ok(i) => i,
            Err(e) => return self.miss(owner, Missed::Unreadable, &real(), fsx::reason(&e)),
        };
        if i.kind == Kind::Link {
            self.tree.scan.links += 1;
            return;
        }
        if i.placeholder {
            self.tree.scan.placeholders += 1;
            let b = &mut self.tree.scan.placeholder_bytes;
            *b = b.saturating_add(i.size);
            return;
        }
        if i.kind == Kind::Other {
            self.tree.scan.special += 1;
            return;
        }
        if matches!((i.id, self.volume), (Some((v, _)), Some(w)) if v != w) {
            return self.miss(owner, Missed::Volume, &real(), "another volume".into());
        }
        if i.kind == Kind::Dir {
            self.folder(real(), name, at);
        } else {
            self.file(dir, name, at, &i);
        }
    }

    fn folder(&mut self, real: PathBuf, name: &OsStr, at: &Todo) {
        self.tree.scan.folders += 1;
        if at.folded.is_none() && self.tree.folders.len() < self.limits.folders {
            let id = self.tree.folders.len() as u32;
            if name.to_str().is_none() {
                self.tree.raw.insert(id, name.to_os_string());
            }
            self.tree.folders.push(Folder {
                name: name.to_string_lossy().into_owned(),
                parent: at.owner,
                ..Folder::default()
            });
            self.tree.folders[at.owner as usize].subs += 1;
            self.pending.push(Todo {
                owner: id,
                folded: None,
            });
            return;
        }
        if self.pending.len() >= self.limits.pending {
            return self.miss(at.owner, Missed::Limit, &real, "too many folders".into());
        }
        self.tree.folded.entry(at.owner).or_default().count += 1;
        self.pending.push(Todo {
            owner: at.owner,
            folded: Some(real),
        });
    }

    fn file(&mut self, dir: &Dir, name: &OsStr, at: &Todo, i: &Info) {
        if let (Some(id), true) = (i.id, i.links > 1) {
            if self.ids.contains_key(&id) {
                self.tree.scan.hard_links += 1;
                let b = &mut self.tree.scan.hard_link_bytes;
                *b = b.saturating_add(i.size);
                return;
            }
            if self.ids.len() < self.limits.links {
                let by = if at.folded.is_some() {
                    NOWHERE
                } else {
                    at.owner
                };
                self.ids.insert(id, by);
            } else {
                self.tree.scan.hard_links_over = true;
            }
        }
        let modified = secs(i.mtime_ns);
        let scan = &mut self.tree.scan;
        scan.files += 1;
        scan.bytes = scan.bytes.saturating_add(i.size);
        if at.folded.is_some() {
            let r = self.tree.folded.entry(at.owner).or_default();
            r.files += 1;
            r.bytes = r.bytes.saturating_add(i.size);
            r.modified = r.modified.max(modified);
        } else {
            let f = &mut self.tree.folders[at.owner as usize];
            f.own_files += 1;
            f.own_bytes = f.own_bytes.saturating_add(i.size);
            f.modified = f.modified.max(modified);
        }
        let t = self.types.entry(file_type(name)).or_default();
        t.0 += 1;
        t.1 = t.1.saturating_add(i.size);
        let full = self.largest.len() >= self.limits.largest;
        if full && self.largest.peek().is_none_or(|m| m.0.bytes >= i.size) {
            return;
        }
        if full {
            self.largest.pop();
        }
        let path = self.shown(&dir.path().join(name));
        self.largest.push(std::cmp::Reverse(BigFile {
            bytes: i.size,
            system: protected(&path).is_some(),
            path: text(&path),
            modified,
        }));
    }

    fn finish(mut self, started: Instant) -> DiskTree {
        let t = &mut self.tree;
        for f in t.folders.iter_mut() {
            f.bytes = f.own_bytes;
            f.files = f.own_files;
        }
        for (id, r) in &t.folded {
            let f = &mut t.folders[*id as usize];
            f.bytes = f.bytes.saturating_add(r.bytes);
            f.files += r.files;
            f.modified = f.modified.max(r.modified);
        }
        for n in (1..t.folders.len()).rev() {
            let (up, rest) = t.folders.split_at_mut(n);
            let f = &rest[0];
            let p = &mut up[f.parent as usize];
            p.bytes = p.bytes.saturating_add(f.bytes);
            p.files += f.files;
            p.modified = p.modified.max(f.modified);
            p.missed = p.missed.saturating_add(f.missed);
        }
        t.links = self.ids.into_iter().map(|((a, b), f)| (a, b, f)).collect();
        t.links.sort_unstable();
        t.scan.modified = t.folders[0].modified;
        t.scan.types = self
            .types
            .into_iter()
            .map(|(kind, (files, bytes))| TypeSum { kind, files, bytes })
            .collect();
        t.scan.types.sort_by_key(|k| std::cmp::Reverse(k.bytes));
        t.scan.largest = self.largest.into_iter().map(|r| r.0).collect();
        t.scan
            .largest
            .sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.path.cmp(&b.path)));
        t.scan.duration_ms = started.elapsed().as_millis() as u64;
        self.tree
    }
}

pub fn scan(
    root: &Path,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<DiskTree> {
    scan_with(root, &Limits::default(), cancel, progress)
}

pub fn scan_with(
    root: &Path,
    limits: &Limits,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<DiskTree> {
    let started = Instant::now();
    if !root.is_absolute() {
        return Err(Error::Invalid(format!("not a full path: {}", text(root))));
    }
    let real = fs::canonicalize(root)
        .map_err(|e| Error::NotFound(format!("{}: {}", text(root), fsx::reason(&e))))?;
    if !fs::metadata(&real)?.is_dir() {
        return Err(Error::Invalid(format!("not a folder: {}", text(root))));
    }
    let top = shown(&real);
    let mut w = Walk {
        limits,
        volume: fsx::volume_of(&real),
        pending: vec![Todo {
            owner: 0,
            folded: None,
        }],
        ids: HashMap::new(),
        types: BTreeMap::new(),
        largest: BinaryHeap::new(),
        tree: DiskTree {
            scan: DiskScan {
                id: unique_id(),
                created: now(),
                root: text(&top),
                ..DiskScan::default()
            },
            folders: vec![Folder {
                name: text(&top),
                ..Folder::default()
            }],
            real,
            folded: BTreeMap::new(),
            links: vec![],
            raw: HashMap::new(),
        },
        root: top,
    };
    let base = w.tree.real.components().count();
    let mut last = Instant::now();
    let mut stopped = false;
    progress(0, 0);
    while let Some(at) = w.pending.pop() {
        let path = match &at.folded {
            Some(p) => p.clone(),
            None => w.tree.real_path(at.owner),
        };
        if path.components().count() - base > limits.depth {
            w.miss(at.owner, Missed::Limit, &path, "nested too deeply".into());
            continue;
        }
        let read = Dir::open_nofollow(&path).and_then(|d| {
            d.each(&mut |name| {
                if cancel.load(Ordering::Relaxed) {
                    stopped = true;
                    return false;
                }
                w.entry(&d, name, &at);
                if last.elapsed().as_millis() >= 200 {
                    last = Instant::now();
                    progress(w.tree.scan.files, w.tree.scan.bytes);
                }
                true
            })
        });
        if stopped || cancel.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        if let Err(e) = read {
            w.miss(at.owner, Missed::Unreadable, &path, fsx::reason(&e));
        }
    }
    progress(w.tree.scan.files, w.tree.scan.bytes);
    Ok(w.finish(started))
}

fn rows(entries: &mut Vec<DiskEntry>, more: &mut Rest, max: usize) {
    entries.sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.name.cmp(&b.name)));
    for e in entries.drain(max.min(entries.len())..) {
        more.count += 1;
        more.files += e.files;
        more.bytes = more.bytes.saturating_add(e.bytes);
        more.modified = more.modified.max(e.modified);
    }
}

impl DiskTree {
    fn chain(&self, mut id: u32) -> Vec<u32> {
        let mut out = vec![id];
        while id != 0 {
            id = self.folders[id as usize].parent;
            out.push(id);
        }
        out.reverse();
        out
    }

    fn real_path(&self, id: u32) -> PathBuf {
        let mut p = self.real.clone();
        for n in &self.chain(id)[1..] {
            match self.raw.get(n) {
                Some(r) => p.push(r),
                None => p.push(&self.folders[*n as usize].name),
            }
        }
        p
    }

    pub fn level(&self, folder: u32, max: usize) -> Result<Level> {
        let at = self
            .folders
            .get(folder as usize)
            .ok_or_else(|| Error::NotFound(format!("folder {folder}")))?;
        let chain = self.chain(folder);
        let mut path = PathBuf::from(&self.scan.root);
        for n in &chain[1..] {
            path.push(&self.folders[*n as usize].name);
        }
        let mut more = Rest::default();
        let mut entries = vec![];
        let (mut bytes, mut files) = (0u64, 0u64);
        for (n, f) in self.folders.iter().enumerate().skip(1) {
            if f.parent != folder {
                continue;
            }
            bytes = bytes.saturating_add(f.bytes);
            files += f.files;
            let p = path.join(&f.name);
            entries.push(DiskEntry {
                folder: Some(n as u32),
                name: f.name.clone(),
                bytes: f.bytes,
                files: f.files,
                modified: f.modified,
                missed: f.missed,
                system: protected(&p).is_some(),
                linked: false,
                path: text(&p),
            });
            if entries.len() >= max.saturating_mul(2).max(1000) {
                rows(&mut entries, &mut more, max);
            }
        }
        let folded = self.folded.get(&folder).copied();
        if let Some(r) = &folded {
            bytes = bytes.saturating_add(r.bytes);
            files += r.files;
        }

        let volume = fsx::volume_of(&self.real);
        let mut seen = HashSet::new();
        let (mut own_bytes, mut own_files, mut subs) = (0u64, 0u64, 0u32);
        let read = Dir::open_nofollow(&self.real_path(folder)).and_then(|d| {
            d.each(&mut |name| {
                let Ok(i) = look(&d, name) else {
                    return true;
                };
                if i.placeholder
                    || matches!((i.id, volume), (Some((v, _)), Some(w)) if v != w)
                    || !matches!(i.kind, Kind::File | Kind::Dir)
                {
                    return true;
                }
                if i.kind == Kind::Dir {
                    subs = subs.saturating_add(1);
                    return true;
                }
                let linked = i.links > 1
                    && i.id.is_some_and(|(a, b)| {
                        self.links
                            .binary_search_by_key(&(a, b), |l| (l.0, l.1))
                            .is_ok_and(|n| self.links[n].2 != folder || !seen.insert((a, b)))
                    });
                let size = if linked { 0 } else { i.size };
                own_bytes = own_bytes.saturating_add(size);
                own_files += !linked as u64;
                let p = path.join(name);
                entries.push(DiskEntry {
                    folder: None,
                    name: name.to_string_lossy().into_owned(),
                    bytes: size,
                    files: !linked as u64,
                    modified: secs(i.mtime_ns),
                    missed: 0,
                    system: protected(&p).is_some(),
                    linked,
                    path: text(&p),
                });
                if entries.len() >= max.saturating_mul(2).max(1000) {
                    rows(&mut entries, &mut more, max);
                }
                true
            })
        });
        rows(&mut entries, &mut more, max);
        let same = own_bytes == at.own_bytes && own_files == at.own_files;
        Ok(Level {
            scan: self.scan.id.clone(),
            folder,
            system: protected(&path).is_some(),
            path: text(&path),
            crumbs: chain
                .iter()
                .map(|n| Crumb {
                    folder: *n,
                    name: self.folders[*n as usize].name.clone(),
                })
                .collect(),
            bytes: bytes.saturating_add(own_bytes),
            files: files + own_files,
            entries,
            more: (more.count > 0).then_some(more),
            changed: read.is_ok() && (!same || (folded.is_none() && subs != at.subs)),
            folded,
            problem: read.err().map(|e| fsx::reason(&e)),
        })
    }

    pub fn contains(&self, path: &str) -> bool {
        if self.scan.largest.iter().any(|f| f.path == path) {
            return true;
        }
        let Ok(rel) = Path::new(path).strip_prefix(&self.scan.root) else {
            return false;
        };
        let mut names = vec![];
        for c in rel.components() {
            match c {
                Component::Normal(n) => names.push(n.to_string_lossy()),
                _ => return false,
            }
        }
        let mut at = 0u32;
        for n in names.iter().take(names.len().saturating_sub(1)) {
            let next = self
                .folders
                .iter()
                .enumerate()
                .skip(1)
                .find(|(_, f)| f.parent == at && f.name == **n);
            match next {
                Some((i, _)) => at = i as u32,
                None => return false,
            }
        }
        true
    }

    pub fn save(&self, file: &Path) -> Result<()> {
        fsx::write_durable(file, &serde_json::to_vec(self)?)?;
        Ok(())
    }

    pub fn load(file: &Path) -> Option<DiskTree> {
        if fs::metadata(file).ok()?.len() > FILE_MAX {
            return None;
        }
        let t: DiskTree = serde_json::from_slice(&fs::read(file).ok()?).ok()?;
        let n = t.folders.len();
        let sound = n > 0
            && t.folders
                .iter()
                .enumerate()
                .skip(1)
                .all(|(i, f)| (f.parent as usize) < i && plain(&f.name))
            && t.folded.keys().all(|k| (*k as usize) < n)
            && t.links.windows(2).all(|w| w[0] < w[1])
            && t.real.is_absolute();
        sound.then_some(t)
    }
}

fn plain(name: &str) -> bool {
    let mut c = Path::new(name).components();
    matches!((c.next(), c.next()), (Some(Component::Normal(_)), None))
}
