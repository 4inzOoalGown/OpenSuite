use crate::error::{Error, Result};
use crate::fsx;
use crate::protect::{is_document, protected};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Category {
    Temp,
    Cache,
    Large,
    Duplicate,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Item {
    pub id: u64,
    pub category: Category,
    pub path: String,
    pub folder: bool,
    pub size: u64,
    pub files: u64,
    pub mtime: i64,
    pub group: Option<u64>,
    pub location: String,
    pub documents: u64,
    #[serde(default)]
    pub file_id: Option<String>,
    #[serde(default)]
    pub mtime_ns: i64,
    #[serde(default = "one")]
    pub links: u64,
    #[serde(default)]
    pub kind: Kind,
    #[serde(default)]
    pub recommended: bool,
}

fn one() -> u64 {
    1
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    OsTemp,
    KnownCache,
    #[default]
    AppData,
    UserFiles,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Group {
    pub id: u64,
    pub size: u64,
    pub sha256: String,
    pub items: Vec<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Summary {
    pub category: Category,
    pub count: u64,
    pub bytes: u64,
    pub reclaimable: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Root {
    pub path: String,
    pub real: String,
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub volume: Option<fsx::Volume>,
}

fn note_root(roots: &mut Vec<Root>, root: &Path) {
    let path = root.to_string_lossy().into_owned();
    if roots.iter().any(|r| r.path == path) {
        return;
    }
    let Ok(real) = fs::canonicalize(root) else {
        return;
    };
    let id = fs::symlink_metadata(&real)
        .ok()
        .and_then(|m| fsx::id_string(fsx::meta(&real, &m).id));
    roots.push(Root {
        path,
        volume: fsx::volume(&real).ok(),
        real: real.to_string_lossy().into_owned(),
        id,
    });
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Analysis {
    pub id: String,
    pub created: i64,
    pub options: Options,
    pub items: Vec<Item>,
    pub groups: Vec<Group>,
    pub summary: Vec<Summary>,
    pub unreadable: u64,
    pub protected_skipped: u64,
    pub duration_ms: u64,
    #[serde(default)]
    pub links_skipped: u64,
    #[serde(default)]
    pub placeholders_skipped: u64,
    #[serde(default)]
    pub roots: Vec<Root>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Options {
    pub temp: bool,
    pub cache: bool,
    pub temp_dirs: Vec<String>,
    pub cache_dirs: Vec<String>,
    pub temp_min_age_days: u32,
    pub large_roots: Vec<String>,
    pub large_min: u64,
    pub dupe_roots: Vec<String>,
    pub dupe_min: u64,
    pub excludes: Vec<String>,
}

impl Default for Options {
    fn default() -> Options {
        let (t, c) = default_locations();
        Options {
            temp: true,
            cache: true,
            temp_dirs: t,
            cache_dirs: c,
            temp_min_age_days: 2,
            large_roots: vec![],
            large_min: 256 << 20,
            dupe_roots: vec![],
            dupe_min: 1 << 20,
            excludes: vec![],
        }
    }
}

fn env_path(k: &str) -> Option<PathBuf> {
    std::env::var_os(k)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

pub fn default_locations() -> (Vec<String>, Vec<String>) {
    let s = |p: PathBuf| p.to_string_lossy().into_owned();
    let temp = vec![s(std::env::temp_dir())];
    let mut cache = vec![];
    if cfg!(windows) {
        if let Some(l) = env_path("LOCALAPPDATA") {
            for sub in [
                "CrashDumps",
                "D3DSCache",
                "Microsoft\\Windows\\WER\\ReportArchive",
                "Microsoft\\Windows\\WER\\ReportQueue",
            ] {
                cache.push(s(l.join(sub)));
            }
        }
    } else if cfg!(target_os = "macos") {
        if let Some(h) = env_path("HOME") {
            cache.push(s(h.join("Library/Caches")));
        }
    } else if let Some(c) =
        env_path("XDG_CACHE_HOME").or_else(|| env_path("HOME").map(|h| h.join(".cache")))
    {
        cache.push(s(c));
    }
    (temp, cache)
}

const KNOWN_CACHES: &[&str] = &[
    "thumbnails",
    "fontconfig",
    "mesa_shader_cache",
    "mesa_shader_cache_db",
    "pip",
    "go-build",
    "crashdumps",
    "d3dscache",
    "reportarchive",
    "reportqueue",
];

pub fn classify(cat: Category, root: &Path, path: &Path) -> Kind {
    match cat {
        Category::Temp => Kind::OsTemp,
        Category::Cache => {
            let name = |p: &Path| {
                p.file_name()
                    .map(|n| n.to_string_lossy().to_lowercase())
                    .unwrap_or_default()
            };
            if KNOWN_CACHES.contains(&name(root).as_str())
                || KNOWN_CACHES.contains(&name(path).as_str())
            {
                Kind::KnownCache
            } else {
                Kind::AppData
            }
        }
        Category::Large | Category::Duplicate => Kind::UserFiles,
    }
}

pub(crate) fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub(crate) fn unique_id() -> String {
    let n = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("{n:x}")
}

fn protected_in(p: &Path, root: &Path, canon: Option<&Path>) -> bool {
    protected(p).is_some()
        || canon.is_some_and(|c| {
            p.strip_prefix(root)
                .is_ok_and(|r| protected(&c.join(r)).is_some())
        })
}

fn root_protected(root: &Path) -> bool {
    protected(root).is_some()
        || fs::canonicalize(root)
            .ok()
            .is_some_and(|c| protected(&c).is_some())
}

fn glob(p: &str, t: &str) -> bool {
    let (p, t): (Vec<char>, Vec<char>) = (p.chars().collect(), t.chars().collect());
    let (mut pi, mut ti, mut star, mut mark) = (0, 0, None, 0);
    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            mark = ti;
            pi += 1;
        } else if let Some(s) = star {
            pi = s + 1;
            mark += 1;
            ti = mark;
        } else {
            return false;
        }
    }
    p[pi..].iter().all(|c| *c == '*')
}

pub(crate) fn excluded(path: &Path, excludes: &[String]) -> bool {
    let full = path.to_string_lossy().to_lowercase();
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    excludes
        .iter()
        .map(|e| e.trim().to_lowercase())
        .filter(|e| !e.is_empty())
        .any(|e| {
            if e.contains('/') || e.contains('\\') {
                full == e
                    || full.starts_with(&format!(
                        "{}{}",
                        e.trim_end_matches(['/', '\\']),
                        std::path::MAIN_SEPARATOR
                    ))
            } else {
                glob(&e, &name)
            }
        })
}

struct Ctx<'a> {
    cancel: &'a AtomicBool,
    progress: &'a mut dyn FnMut(&str, u64),
    seen: u64,
    unreadable: u64,
    protected: u64,
    last: Instant,
    excludes: Vec<String>,
    skip: Vec<PathBuf>,
    links: u64,
    placeholders: u64,
    held_back: u64,
    odd: u64,
}

impl Ctx<'_> {
    fn tick(&mut self, phase: &str) -> Result<()> {
        if self.cancel.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        self.seen += 1;
        if self.last.elapsed().as_millis() >= 200 {
            self.last = Instant::now();
            (self.progress)(phase, self.seen);
        }
        Ok(())
    }

    fn walk(
        &mut self,
        root: &Path,
        phase: &str,
        f: &mut dyn FnMut(&Path, &fs::Metadata),
    ) -> Result<()> {
        let canon = fs::canonicalize(root).ok().filter(|c| c != root);
        let mut stack = vec![root.to_path_buf()];
        while let Some(d) = stack.pop() {
            let rd = match fs::read_dir(&d) {
                Ok(r) => r,
                Err(_) => {
                    self.unreadable += 1;
                    continue;
                }
            };
            for e in rd.flatten() {
                self.tick(phase)?;
                let p = e.path();
                if excluded(&p, &self.excludes) || self.skipped(&p) {
                    self.held_back += 1;
                    continue;
                }
                if protected_in(&p, root, canon.as_deref()) {
                    self.protected += 1;
                    self.held_back += 1;
                    continue;
                }
                let Ok(m) = fs::symlink_metadata(&p) else {
                    self.unreadable += 1;
                    continue;
                };
                let x = fsx::meta(&p, &m);
                if x.reparse {
                    self.links += 1;
                    continue;
                }
                if x.placeholder {
                    self.placeholders += 1;
                    continue;
                }
                if !fsx::owned(&m) {
                    self.odd += 1;
                }
                if m.is_dir() {
                    stack.push(p);
                } else if m.is_file() {
                    f(&p, &m);
                } else {
                    self.odd += 1;
                }
            }
        }
        Ok(())
    }

    fn skipped(&self, p: &Path) -> bool {
        self.skip.iter().any(|s| p.starts_with(s))
    }

    fn tree_size(&mut self, root: &Path, phase: &str) -> Result<TreeSig> {
        let mut t = TreeSig::default();
        self.walk(root, phase, &mut |p, m| {
            t.bytes = t.bytes.saturating_add(m.len());
            t.files += 1;
            t.newest_ns = t.newest_ns.max(fsx::mtime_ns(m));
            t.docs += is_document(p) as u64;
        })?;
        Ok(t)
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct TreeSig {
    pub bytes: u64,
    pub files: u64,
    pub newest_ns: i64,
    pub docs: u64,
}

pub fn tree_sig(root: &Path) -> std::io::Result<(TreeSig, bool)> {
    let mut t = TreeSig::default();
    let mut special = false;
    for (p, m) in fsx::walk_files(root)? {
        let x = fsx::meta(&p, &m);
        if x.reparse || x.placeholder || !fsx::owned(&m) || !(m.is_file() || m.is_dir()) {
            special = true;
            continue;
        }
        if m.is_file() {
            t.bytes = t.bytes.saturating_add(m.len());
            t.files += 1;
            t.newest_ns = t.newest_ns.max(x.mtime_ns);
            t.docs += is_document(&p) as u64;
        }
    }
    Ok((t, special))
}

fn hash(path: &Path, limit: Option<u64>, cancel: &AtomicBool) -> Result<String> {
    let mut f = fs::File::open(path)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    let mut left = limit.unwrap_or(u64::MAX);
    while left > 0 {
        if cancel.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        let take = left.min(buf.len() as u64) as usize;
        let n = f.read(&mut buf[..take])?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
        left -= n as u64;
    }
    Ok(hex::encode(h.finalize()))
}

pub fn analyze(
    opts: &Options,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(&str, u64),
) -> Result<Analysis> {
    analyze_skipping(opts, &[], cancel, progress)
}

struct Found<'a> {
    category: Category,
    path: &'a Path,
    folder: bool,
    size: u64,
    files: u64,
    mtime_ns: i64,
    group: Option<u64>,
    location: &'a Path,
    documents: u64,
}

pub fn analyze_skipping(
    opts: &Options,
    skip: &[PathBuf],
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(&str, u64),
) -> Result<Analysis> {
    let started = Instant::now();
    let mut cx = Ctx {
        cancel,
        progress,
        seen: 0,
        unreadable: 0,
        protected: 0,
        last: Instant::now(),
        excludes: opts.excludes.clone(),
        skip: skip
            .iter()
            .flat_map(|p| [p.clone(), fs::canonicalize(p).unwrap_or(p.clone())])
            .collect(),
        links: 0,
        placeholders: 0,
        held_back: 0,
        odd: 0,
    };
    let mut items: Vec<Item> = Vec::new();
    let mut roots: Vec<Root> = Vec::new();
    let mut next = 1u64;
    let mut push = |items: &mut Vec<Item>, f: Found| {
        let x = fs::symlink_metadata(f.path)
            .ok()
            .map(|m| fsx::meta(f.path, &m));
        let kind = classify(f.category, f.location, f.path);
        let links = if f.folder {
            1
        } else {
            x.map(|x| x.links).unwrap_or(1)
        };
        let recommended =
            matches!(kind, Kind::OsTemp | Kind::KnownCache) && f.documents == 0 && links <= 1;
        items.push(Item {
            documents: f.documents,
            id: next,
            category: f.category,
            path: f.path.to_string_lossy().into_owned(),
            folder: f.folder,
            size: f.size,
            files: f.files,
            mtime: f.mtime_ns.div_euclid(1_000_000_000),
            group: f.group,
            location: f.location.to_string_lossy().into_owned(),
            file_id: fsx::id_string(x.and_then(|x| x.id)),
            mtime_ns: f.mtime_ns,
            links,
            kind,
            recommended,
        });
        next += 1;
        next - 1
    };

    let cutoff = now() - opts.temp_min_age_days as i64 * 86400;
    for (on, dirs, cat) in [
        (opts.temp, &opts.temp_dirs, Category::Temp),
        (opts.cache, &opts.cache_dirs, Category::Cache),
    ] {
        if !on {
            continue;
        }
        for d in dirs {
            let root = PathBuf::from(d);
            if root_protected(&root) {
                cx.protected += 1;
                continue;
            }
            if cx.skipped(&root) {
                continue;
            }
            let Ok(rd) = fs::read_dir(&root) else {
                continue;
            };
            note_root(&mut roots, &root);
            let canon = fs::canonicalize(&root).ok().filter(|c| *c != root);
            for e in rd.flatten() {
                cx.tick("locations")?;
                let p = e.path();
                if excluded(&p, &cx.excludes) || cx.skipped(&p) {
                    continue;
                }
                if protected_in(&p, &root, canon.as_deref()) {
                    cx.protected += 1;
                    continue;
                }
                let Ok(m) = fs::symlink_metadata(&p) else {
                    cx.unreadable += 1;
                    continue;
                };
                let x = fsx::meta(&p, &m);
                if x.reparse {
                    cx.links += 1;
                    continue;
                }
                if x.placeholder {
                    cx.placeholders += 1;
                    continue;
                }
                if !m.is_dir() && !m.is_file() {
                    continue;
                }
                if !fsx::owned(&m) {
                    cx.protected += 1;
                    continue;
                }
                let t = if m.is_dir() {
                    let state =
                        |c: &Ctx| (c.held_back, c.links, c.placeholders, c.unreadable, c.odd);
                    let before = state(&cx);
                    let t = cx.tree_size(&p, "locations")?;
                    if state(&cx) != before {
                        cx.protected += 1;
                        continue;
                    }
                    t
                } else {
                    TreeSig {
                        bytes: m.len(),
                        files: 1,
                        newest_ns: x.mtime_ns,
                        docs: is_document(&p) as u64,
                    }
                };
                if t.files == 0 {
                    continue;
                }
                if cat == Category::Temp && t.newest_ns.div_euclid(1_000_000_000) > cutoff {
                    continue;
                }
                push(
                    &mut items,
                    Found {
                        category: cat,
                        path: &p,
                        folder: m.is_dir(),
                        size: t.bytes,
                        files: t.files,
                        mtime_ns: t.newest_ns,
                        group: None,
                        location: &root,
                        documents: t.docs,
                    },
                );
            }
        }
    }

    let mut seen_large = HashSet::new();
    for r in &opts.large_roots {
        let root = PathBuf::from(r);
        if root_protected(&root) {
            cx.protected += 1;
            continue;
        }
        note_root(&mut roots, &root);
        let mut found = vec![];
        cx.walk(&root, "large", &mut |p, m| {
            if m.len() >= opts.large_min {
                found.push((p.to_path_buf(), m.len(), fsx::mtime_ns(m)));
            }
        })?;
        for (p, size, mt) in found {
            if seen_large.insert(p.clone()) {
                let d = is_document(&p) as u64;
                push(
                    &mut items,
                    Found {
                        category: Category::Large,
                        path: &p,
                        folder: false,
                        size,
                        files: 1,
                        mtime_ns: mt,
                        group: None,
                        location: &root,
                        documents: d,
                    },
                );
            }
        }
    }

    let mut by_size: HashMap<u64, Vec<(PathBuf, i64, PathBuf)>> = HashMap::new();
    let mut inodes = HashSet::new();
    let mut seen_paths = HashSet::new();
    for r in &opts.dupe_roots {
        let root = PathBuf::from(r);
        if root_protected(&root) {
            cx.protected += 1;
            continue;
        }
        note_root(&mut roots, &root);
        let mut found = vec![];
        cx.walk(&root, "duplicates", &mut |p, m| {
            if m.len() >= opts.dupe_min.max(1) {
                found.push((
                    p.to_path_buf(),
                    m.len(),
                    fsx::mtime_ns(m),
                    fsx::meta(p, m).id,
                ));
            }
        })?;
        for (p, size, mt, ino) in found {
            if !seen_paths.insert(p.clone()) {
                continue;
            }
            if let Some(i) = ino {
                if !inodes.insert(i) {
                    continue;
                }
            }
            by_size.entry(size).or_default().push((p, mt, root.clone()));
        }
    }
    let mut groups = Vec::new();
    let mut gid = 1u64;
    let mut sizes: Vec<_> = by_size.into_iter().filter(|(_, v)| v.len() > 1).collect();
    sizes.sort_by_key(|(s, _)| std::cmp::Reverse(*s));
    for (size, files) in sizes {
        let mut by_head: HashMap<String, Vec<(PathBuf, i64, PathBuf)>> = HashMap::new();
        for f in files {
            cx.tick("duplicates")?;
            match hash(&f.0, Some(1 << 16), cancel) {
                Ok(h) => by_head.entry(h).or_default().push(f),
                Err(Error::Cancelled) => return Err(Error::Cancelled),
                Err(_) => cx.unreadable += 1,
            }
        }
        for (_, files) in by_head.into_iter().filter(|(_, v)| v.len() > 1) {
            let mut by_full: HashMap<String, Vec<(PathBuf, i64, PathBuf)>> = HashMap::new();
            for f in files {
                let h = if size <= 1 << 16 {
                    hash(&f.0, Some(1 << 16), cancel)
                } else {
                    hash(&f.0, None, cancel)
                };
                match h {
                    Ok(h) => by_full.entry(h).or_default().push(f),
                    Err(Error::Cancelled) => return Err(Error::Cancelled),
                    Err(_) => cx.unreadable += 1,
                }
            }
            let mut full: Vec<_> = by_full.into_iter().filter(|(_, v)| v.len() > 1).collect();
            full.sort_by(|a, b| a.0.cmp(&b.0));
            for (sha, mut files) in full {
                files.sort_by(|a, b| a.0.cmp(&b.0));
                let ids = files
                    .iter()
                    .map(|(p, mt, root)| {
                        push(
                            &mut items,
                            Found {
                                category: Category::Duplicate,
                                path: p,
                                folder: false,
                                size,
                                files: 1,
                                mtime_ns: *mt,
                                group: Some(gid),
                                location: root,
                                documents: is_document(p) as u64,
                            },
                        )
                    })
                    .collect();
                groups.push(Group {
                    id: gid,
                    size,
                    sha256: sha,
                    items: ids,
                });
                gid += 1;
            }
        }
    }

    let summary = [
        Category::Temp,
        Category::Cache,
        Category::Large,
        Category::Duplicate,
    ]
    .into_iter()
    .map(|c| {
        let of: Vec<&Item> = items.iter().filter(|i| i.category == c).collect();
        let bytes = of.iter().fold(0u64, |n, i| n.saturating_add(i.size));
        let single = |id: &u64| items.iter().any(|i| i.id == *id && i.links <= 1);
        let reclaimable = match c {
            Category::Duplicate => groups
                .iter()
                .map(|g| {
                    let k = g.items.iter().filter(|i| single(i)).count() as u64;
                    g.size.saturating_mul(k.min(g.items.len() as u64 - 1))
                })
                .fold(0u64, u64::saturating_add),
            Category::Large => 0,
            _ => of
                .iter()
                .filter(|i| i.links <= 1)
                .fold(0u64, |n, i| n.saturating_add(i.size)),
        };
        Summary {
            category: c,
            count: of.len() as u64,
            bytes,
            reclaimable,
        }
    })
    .collect();
    for i in items.iter_mut() {
        let vol = roots
            .iter()
            .find(|r| r.path == i.location)
            .and_then(|r| r.volume.as_ref());
        if vol.is_none_or(|v| v.needs_confirmation() || v.read_only) {
            i.recommended = false;
        }
    }
    Ok(Analysis {
        id: unique_id(),
        created: now(),
        options: opts.clone(),
        items,
        groups,
        summary,
        unreadable: cx.unreadable,
        protected_skipped: cx.protected,
        duration_ms: started.elapsed().as_millis() as u64,
        links_skipped: cx.links,
        placeholders_skipped: cx.placeholders,
        roots,
    })
}
