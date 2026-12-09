use crate::error::{Error, Result};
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

pub(crate) fn mtime_of(m: &fs::Metadata) -> i64 {
    m.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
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
                if excluded(&p, &self.excludes) {
                    continue;
                }
                if protected(&p).is_some() {
                    self.protected += 1;
                    continue;
                }
                let Ok(m) = fs::symlink_metadata(&p) else {
                    self.unreadable += 1;
                    continue;
                };
                if m.file_type().is_symlink() {
                    continue;
                }
                if m.is_dir() {
                    stack.push(p);
                } else {
                    f(&p, &m);
                }
            }
        }
        Ok(())
    }

    fn tree_size(&mut self, root: &Path, phase: &str) -> Result<(u64, u64, i64, u64)> {
        let (mut bytes, mut files, mut newest, mut docs) = (0u64, 0u64, 0i64, 0u64);
        self.walk(root, phase, &mut |p, m| {
            bytes += m.len();
            files += 1;
            newest = newest.max(mtime_of(m));
            docs += is_document(p) as u64;
        })?;
        Ok((bytes, files, newest, docs))
    }
}

#[cfg(unix)]
fn inode(m: &fs::Metadata) -> Option<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    Some((m.dev(), m.ino()))
}

#[cfg(not(unix))]
fn inode(_: &fs::Metadata) -> Option<(u64, u64)> {
    None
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
    let started = Instant::now();
    let mut cx = Ctx {
        cancel,
        progress,
        seen: 0,
        unreadable: 0,
        protected: 0,
        last: Instant::now(),
        excludes: opts.excludes.clone(),
    };
    let mut items: Vec<Item> = Vec::new();
    let mut next = 1u64;
    let mut push = |items: &mut Vec<Item>,
                    category,
                    path: &Path,
                    folder,
                    size,
                    files,
                    mtime,
                    group,
                    location: &Path,
                    documents| {
        items.push(Item {
            documents,
            id: next,
            category,
            path: path.to_string_lossy().into_owned(),
            folder,
            size,
            files,
            mtime,
            group,
            location: location.to_string_lossy().into_owned(),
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
            if protected(&root).is_some() {
                cx.protected += 1;
                continue;
            }
            let Ok(rd) = fs::read_dir(&root) else {
                continue;
            };
            for e in rd.flatten() {
                cx.tick("locations")?;
                let p = e.path();
                if excluded(&p, &cx.excludes) {
                    continue;
                }
                if protected(&p).is_some() {
                    cx.protected += 1;
                    continue;
                }
                let Ok(m) = fs::symlink_metadata(&p) else {
                    cx.unreadable += 1;
                    continue;
                };
                if m.file_type().is_symlink() {
                    continue;
                }
                let (size, files, newest, docs) = if m.is_dir() {
                    cx.tree_size(&p, "locations")?
                } else {
                    (m.len(), 1, mtime_of(&m), is_document(&p) as u64)
                };
                if files == 0 {
                    continue;
                }
                if cat == Category::Temp && newest > cutoff {
                    continue;
                }
                push(
                    &mut items,
                    cat,
                    &p,
                    m.is_dir(),
                    size,
                    files,
                    newest,
                    None,
                    &root,
                    docs,
                );
            }
        }
    }

    let mut seen_large = HashSet::new();
    for r in &opts.large_roots {
        let root = PathBuf::from(r);
        let mut found = vec![];
        cx.walk(&root, "large", &mut |p, m| {
            if m.len() >= opts.large_min {
                found.push((p.to_path_buf(), m.len(), mtime_of(m)));
            }
        })?;
        for (p, size, mt) in found {
            if seen_large.insert(p.clone()) {
                let d = is_document(&p) as u64;
                push(
                    &mut items,
                    Category::Large,
                    &p,
                    false,
                    size,
                    1,
                    mt,
                    None,
                    &root,
                    d,
                );
            }
        }
    }

    let mut by_size: HashMap<u64, Vec<(PathBuf, i64, PathBuf)>> = HashMap::new();
    let mut inodes = HashSet::new();
    let mut seen_paths = HashSet::new();
    for r in &opts.dupe_roots {
        let root = PathBuf::from(r);
        let mut found = vec![];
        cx.walk(&root, "duplicates", &mut |p, m| {
            if m.len() >= opts.dupe_min.max(1) {
                found.push((p.to_path_buf(), m.len(), mtime_of(m), inode(m)));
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
                            Category::Duplicate,
                            p,
                            false,
                            size,
                            1,
                            *mt,
                            Some(gid),
                            root,
                            is_document(p) as u64,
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
        let bytes: u64 = of.iter().map(|i| i.size).sum();
        let reclaimable = match c {
            Category::Duplicate => groups
                .iter()
                .map(|g| g.size * (g.items.len() as u64 - 1))
                .sum(),
            Category::Large => 0,
            _ => bytes,
        };
        Summary {
            category: c,
            count: of.len() as u64,
            bytes,
            reclaimable,
        }
    })
    .collect();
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
    })
}
