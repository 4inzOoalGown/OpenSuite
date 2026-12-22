use crate::config::Guard;
use crate::select::{valid_path, Selection, META_DIR};
use crate::{hex, now_ms, read_json, write_atomic, Error, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;
use std::path::{Path, PathBuf};

pub const BLOCK: usize = 128 * 1024;
pub type Vv = BTreeMap<String, u64>;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct Entry {
    pub path: String,
    pub size: u64,
    pub mtime: i64,
    pub hash: String,
    pub blocks: Vec<String>,
    pub version: Vv,
    pub by: String,
    pub deleted: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Order {
    Equal,
    Greater,
    Less,
    Concurrent,
}

pub fn compare(a: &Vv, b: &Vv) -> Order {
    let (mut gt, mut lt) = (false, false);
    for k in a.keys().chain(b.keys()) {
        let x = a.get(k).copied().unwrap_or(0);
        let y = b.get(k).copied().unwrap_or(0);
        gt |= x > y;
        lt |= x < y;
    }
    match (gt, lt) {
        (false, false) => Order::Equal,
        (true, false) => Order::Greater,
        (false, true) => Order::Less,
        (true, true) => Order::Concurrent,
    }
}

pub fn merge(a: &Vv, b: &Vv) -> Vv {
    let mut v = a.clone();
    for (k, x) in b {
        let e = v.entry(k.clone()).or_insert(0);
        *e = (*e).max(*x);
    }
    v
}

impl Entry {
    pub fn summary(&self) -> Entry {
        Entry {
            blocks: vec![],
            ..self.clone()
        }
    }
    pub fn same_content(&self, o: &Entry) -> bool {
        !self.deleted && !o.deleted && self.hash == o.hash && self.size == o.size
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Index {
    pub folder: String,
    pub counter: u64,
    pub files: BTreeMap<String, Entry>,
}

pub fn meta_dir(root: &Path) -> PathBuf {
    root.join(META_DIR)
}

impl Index {
    pub fn load(root: &Path) -> Result<Index> {
        Ok(read_json(&meta_dir(root).join("index.json"))?.unwrap_or_default())
    }
    pub fn save(&self, root: &Path) -> Result<()> {
        let b = serde_json::to_vec(self).map_err(|e| Error::new("io", e.to_string()))?;
        write_atomic(&meta_dir(root).join("index.json"), &b)
    }
    pub fn bump(&mut self, me: &str, base: &Vv) -> Vv {
        let secs = (now_ms() / 1000).max(0) as u64;
        let mine = base.get(me).copied().unwrap_or(0);
        self.counter = self.counter.max(mine).max(secs.saturating_sub(1)) + 1;
        let mut v = base.clone();
        v.insert(me.to_string(), self.counter);
        v
    }
    pub fn live(&self) -> impl Iterator<Item = &Entry> {
        self.files.values().filter(|e| !e.deleted)
    }
}

pub fn mtime_ns(m: &std::fs::Metadata) -> i64 {
    m.modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_nanos().min(i64::MAX as u128) as i64)
        .unwrap_or(0)
}

pub fn system_time(ns: i64) -> std::time::SystemTime {
    std::time::UNIX_EPOCH + std::time::Duration::from_nanos(ns.max(0) as u64)
}

pub struct Hashed {
    pub size: u64,
    pub hash: String,
    pub blocks: Vec<String>,
}

pub fn hash_file(path: &Path) -> Result<Hashed> {
    let mut f = std::fs::File::open(path).map_err(|e| Error::io(path, &e))?;
    let mut buf = vec![0u8; BLOCK];
    let mut whole = blake3::Hasher::new();
    let mut blocks = vec![];
    let mut size = 0u64;
    loop {
        let mut n = 0;
        while n < BLOCK {
            let r = f.read(&mut buf[n..]).map_err(|e| Error::io(path, &e))?;
            if r == 0 {
                break;
            }
            n += r;
        }
        if n == 0 {
            break;
        }
        whole.update(&buf[..n]);
        blocks.push(hex(blake3::hash(&buf[..n]).as_bytes()));
        size += n as u64;
        if n < BLOCK {
            break;
        }
    }
    Ok(Hashed {
        size,
        hash: hex(whole.finalize().as_bytes()),
        blocks,
    })
}

#[derive(Debug, Clone, Serialize, Default, PartialEq)]
pub struct ScanReport {
    pub files: u64,
    pub bytes: u64,
    pub added: u64,
    pub changed: u64,
    pub deleted: u64,
    pub hashed_bytes: u64,
    pub skipped: Vec<Skipped>,
    pub blocked_deletes: u64,
    pub ms: i64,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Skipped {
    pub path: String,
    pub reason: String,
}

pub struct Found {
    pub size: u64,
    pub mtime: i64,
}

pub fn walk(
    root: &Path,
    sel: &Selection,
    skipped: &mut Vec<Skipped>,
) -> Result<BTreeMap<String, Found>> {
    let mut out = BTreeMap::new();
    let mut stack = vec![(root.to_path_buf(), String::new())];
    while let Some((dir, rel)) = stack.pop() {
        let rd = match std::fs::read_dir(&dir) {
            Ok(r) => r,
            Err(e) if rel.is_empty() => return Err(Error::io(&dir, &e)),
            Err(e) => {
                skipped.push(Skipped {
                    path: rel.clone(),
                    reason: format!("unreadable: {e}"),
                });
                continue;
            }
        };
        for ent in rd {
            let Ok(ent) = ent else { continue };
            let name = ent.file_name();
            let Some(name) = name.to_str() else {
                skipped.push(Skipped {
                    path: format!("{rel}/{}", name.to_string_lossy()),
                    reason: "name_not_utf8".into(),
                });
                continue;
            };
            let p = if rel.is_empty() {
                name.to_string()
            } else {
                format!("{rel}/{name}")
            };
            if p == META_DIR {
                continue;
            }
            let Ok(ft) = ent.file_type() else { continue };
            if ft.is_symlink() {
                if sel.selected(&p) {
                    skipped.push(Skipped {
                        path: p,
                        reason: "symlink".into(),
                    });
                }
                continue;
            }
            if ft.is_dir() {
                if sel.walk_dir(&p) {
                    stack.push((ent.path(), p));
                }
                continue;
            }
            if !ft.is_file() || !sel.selected(&p) {
                continue;
            }
            if !valid_path(&p) {
                skipped.push(Skipped {
                    path: p,
                    reason: "unsupported_name".into(),
                });
                continue;
            }
            match ent.metadata() {
                Ok(m) => {
                    out.insert(
                        p,
                        Found {
                            size: m.len(),
                            mtime: mtime_ns(&m),
                        },
                    );
                }
                Err(e) => skipped.push(Skipped {
                    path: p,
                    reason: format!("unreadable: {e}"),
                }),
            }
        }
    }
    Ok(out)
}

pub fn differs(root: &Path, idx: &Index, sel: &Selection) -> Result<bool> {
    let mut skipped = vec![];
    let found = walk(root, sel, &mut skipped)?;
    if found.iter().any(|(p, f)| {
        idx.files
            .get(p)
            .is_none_or(|e| e.deleted || e.size != f.size || e.mtime != f.mtime)
    }) {
        return Ok(true);
    }
    let skipped: BTreeSet<&str> = skipped.iter().map(|s| s.path.as_str()).collect();
    Ok(idx.live().any(|e| {
        !found.contains_key(&e.path) && sel.selected(&e.path) && !skipped.contains(e.path.as_str())
    }))
}

pub fn scan(
    root: &Path,
    idx: &mut Index,
    sel: &Selection,
    me: &str,
    guard: Option<&Guard>,
) -> Result<ScanReport> {
    let t0 = now_ms();
    let mut r = ScanReport::default();
    let found = walk(root, sel, &mut r.skipped)?;
    let skipped_paths: BTreeSet<String> = r.skipped.iter().map(|s| s.path.clone()).collect();
    for (p, f) in &found {
        r.files += 1;
        r.bytes += f.size;
        let old = idx.files.get(p);
        if let Some(o) = old {
            if !o.deleted && o.size == f.size && o.mtime == f.mtime {
                continue;
            }
        }
        let h = match hash_file(&root.join(p)) {
            Ok(h) => h,
            Err(e) => {
                r.skipped.push(Skipped {
                    path: p.clone(),
                    reason: format!("unreadable: {}", e.message),
                });
                continue;
            }
        };
        r.hashed_bytes += h.size;
        let after = std::fs::metadata(root.join(p))
            .map(|m| mtime_ns(&m))
            .unwrap_or(0);
        if after != f.mtime {
            r.skipped.push(Skipped {
                path: p.clone(),
                reason: "changing".into(),
            });
            continue;
        }
        match old {
            Some(o) if !o.deleted && o.hash == h.hash && o.size == h.size => {
                let o = idx.files.get_mut(p).expect("present");
                o.mtime = f.mtime;
            }
            _ => {
                let base = old.map(|o| o.version.clone()).unwrap_or_default();
                if old.is_some_and(|o| !o.deleted) {
                    r.changed += 1;
                } else {
                    r.added += 1;
                }
                let version = idx.bump(me, &base);
                idx.files.insert(
                    p.clone(),
                    Entry {
                        path: p.clone(),
                        size: h.size,
                        mtime: f.mtime,
                        hash: h.hash,
                        blocks: h.blocks,
                        version,
                        by: me.to_string(),
                        deleted: false,
                    },
                );
            }
        }
    }
    let gone: Vec<String> = idx
        .files
        .values()
        .filter(|e| {
            !e.deleted
                && !found.contains_key(&e.path)
                && sel.selected(&e.path)
                && !skipped_paths.contains(&e.path)
        })
        .map(|e| e.path.clone())
        .collect();
    let existing = idx.live().count() as u64;
    if guard.is_some_and(|g| g.trips(gone.len() as u64, existing)) {
        r.blocked_deletes = gone.len() as u64;
    } else {
        for p in gone {
            let base = idx.files[&p].version.clone();
            let version = idx.bump(me, &base);
            let e = idx.files.get_mut(&p).expect("present");
            e.deleted = true;
            e.size = 0;
            e.hash = String::new();
            e.blocks.clear();
            e.version = version;
            e.by = me.to_string();
            e.mtime = now_ms() * 1_000_000;
            r.deleted += 1;
        }
    }
    r.ms = now_ms() - t0;
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vv(p: &[(&str, u64)]) -> Vv {
        p.iter().map(|(k, v)| (k.to_string(), *v)).collect()
    }

    #[test]
    fn version_vectors() {
        assert_eq!(compare(&vv(&[("a", 1)]), &vv(&[("a", 1)])), Order::Equal);
        assert_eq!(compare(&vv(&[("a", 2)]), &vv(&[("a", 1)])), Order::Greater);
        assert_eq!(
            compare(&vv(&[("a", 1)]), &vv(&[("a", 1), ("b", 1)])),
            Order::Less
        );
        assert_eq!(
            compare(&vv(&[("a", 2)]), &vv(&[("a", 1), ("b", 1)])),
            Order::Concurrent
        );
        assert_eq!(
            merge(&vv(&[("a", 2)]), &vv(&[("a", 1), ("b", 1)])),
            vv(&[("a", 2), ("b", 1)])
        );
    }

    #[test]
    fn hashing_blocks() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("f");
        std::fs::write(&p, vec![7u8; BLOCK * 2 + 10]).unwrap();
        let h = hash_file(&p).unwrap();
        assert_eq!(h.size, (BLOCK * 2 + 10) as u64);
        assert_eq!(h.blocks.len(), 3);
        assert_eq!(h.blocks[0], h.blocks[1]);
        assert_ne!(h.blocks[1], h.blocks[2]);
        std::fs::write(&p, b"").unwrap();
        let h = hash_file(&p).unwrap();
        assert!(h.blocks.is_empty());
        assert_eq!(h.hash, hex(blake3::hash(b"").as_bytes()));
    }

    #[test]
    fn scan_detects_changes_and_guards_deletes() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        for i in 0..12 {
            std::fs::write(root.join(format!("f{i}.txt")), format!("file {i}")).unwrap();
        }
        std::fs::create_dir_all(root.join(".opensync")).unwrap();
        std::fs::write(root.join(".opensync/x"), "meta").unwrap();
        let sel = Selection::new(&["*.skip".into()], &[]).unwrap();
        std::fs::write(root.join("a.skip"), "x").unwrap();
        let mut idx = Index::default();
        assert!(differs(root, &idx, &sel).unwrap());
        let r = scan(root, &mut idx, &sel, "ME", None).unwrap();
        assert_eq!((r.added, r.files), (12, 12));
        std::fs::write(root.join("b.skip"), "x").unwrap();
        assert!(!differs(root, &idx, &sel).unwrap());
        let v1 = idx.files["f1.txt"].version.clone();
        let r = scan(root, &mut idx, &sel, "ME", None).unwrap();
        assert_eq!((r.added, r.changed, r.hashed_bytes), (0, 0, 0));
        std::fs::write(root.join("f1.txt"), "changed content").unwrap();
        assert!(differs(root, &idx, &sel).unwrap());
        let r = scan(root, &mut idx, &sel, "ME", None).unwrap();
        assert_eq!(r.changed, 1);
        assert_eq!(compare(&idx.files["f1.txt"].version, &v1), Order::Greater);
        for i in 0..8 {
            std::fs::remove_file(root.join(format!("f{i}.txt"))).unwrap();
        }
        assert!(differs(root, &idx, &sel).unwrap());
        let g = Guard::default();
        let r = scan(root, &mut idx, &sel, "ME", Some(&g)).unwrap();
        assert_eq!((r.deleted, r.blocked_deletes), (0, 8));
        assert_eq!(idx.live().count(), 12);
        let r = scan(root, &mut idx, &sel, "ME", None).unwrap();
        assert_eq!(r.deleted, 8);
        assert!(!differs(root, &idx, &sel).unwrap());
        assert!(idx.files["f0.txt"].deleted);
        assert_eq!(idx.live().count(), 4);
    }
}
