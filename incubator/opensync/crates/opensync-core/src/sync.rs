use crate::config::Versioning;
use crate::index::{compare, merge, meta_dir, mtime_ns, system_time, Entry, Index, Order, BLOCK};
use crate::journal::Journal;
use crate::limit::Bucket;
use crate::proto::{self, Req, Resp};
use crate::select::{remote_ok, Selection};
use crate::stats::{Failure, FolderReport};
use crate::versions::{self, split_ext};
use crate::{fault, hex, now_ms, stamp, sync_dir, Error, Result};
use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

pub const CONFLICT_MARK: &str = ".sync-conflict-";

#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    Download { entry: Entry, conflict: bool },
    Delete { entry: Entry },
    Meta { entry: Entry },
}

#[derive(Debug, Default)]
pub struct Plan {
    pub actions: Vec<Action>,
    pub deletes: u64,
    pub needed_bytes: u64,
}

pub fn vkey(id: &str) -> String {
    id.chars().take(13).collect()
}

pub fn conflict_name(path: &str, mtime_ns: i64, by: &str) -> String {
    let (parent, name) = match path.rfind('/') {
        Some(i) => (&path[..i + 1], &path[i + 1..]),
        None => ("", path),
    };
    let (stem, ext) = split_ext(name);
    let dev: String = by.chars().take(7).collect();
    format!(
        "{parent}{stem}{CONFLICT_MARK}{}-{dev}{ext}",
        stamp(mtime_ns.div_euclid(1_000_000))
    )
}

pub fn conflict_original(path: &str) -> Option<String> {
    let (parent, name) = match path.rfind('/') {
        Some(i) => (&path[..i + 1], &path[i + 1..]),
        None => ("", path),
    };
    let at = name.find(CONFLICT_MARK)?;
    let stem = &name[..at];
    let rest = &name[at + CONFLICT_MARK.len()..];
    if rest.len() < 15 + 1
        || crate::parse_stamp(&rest[..15]).is_none()
        || rest.as_bytes()[15] != b'-'
    {
        return None;
    }
    let tail = &rest[16..];
    let ext = tail.find('.').map(|i| &tail[i..]).unwrap_or("");
    Some(format!("{parent}{stem}{ext}"))
}

fn remote_wins(l: &Entry, r: &Entry) -> bool {
    if l.deleted != r.deleted {
        return l.deleted;
    }
    if l.mtime != r.mtime {
        return r.mtime > l.mtime;
    }
    r.by > l.by
}

fn well_formed(r: &Entry) -> bool {
    if r.deleted {
        return true;
    }
    let want = r.size.div_ceil(BLOCK as u64) as usize;
    let hexok = |s: &str| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit());
    r.blocks.len() == want && hexok(&r.hash) && r.blocks.iter().all(|b| hexok(b))
}

pub fn plan(local: &Index, remote: &[Entry], sel: &Selection, failed: &mut Vec<Failure>) -> Plan {
    let mut p = Plan::default();
    for r in remote {
        if !remote_ok(&r.path) || !well_formed(r) {
            failed.push(Failure {
                path: r.path.chars().take(300).collect(),
                code: "invalid_entry".into(),
                message: "the peer sent an invalid path or block list".into(),
            });
            continue;
        }
        if !sel.selected(&r.path) {
            continue;
        }
        let act = match local.files.get(&r.path) {
            None if r.deleted => Some(Action::Meta { entry: r.clone() }),
            None => Some(Action::Download {
                entry: r.clone(),
                conflict: false,
            }),
            Some(l) => match compare(&r.version, &l.version) {
                Order::Equal | Order::Less => None,
                Order::Greater => Some(if r.deleted {
                    if l.deleted {
                        Action::Meta { entry: r.clone() }
                    } else {
                        Action::Delete { entry: r.clone() }
                    }
                } else if l.same_content(r) {
                    Action::Meta { entry: r.clone() }
                } else {
                    Action::Download {
                        entry: r.clone(),
                        conflict: false,
                    }
                }),
                Order::Concurrent => {
                    let mut e = r.clone();
                    e.version = merge(&l.version, &r.version);
                    if l.same_content(r) || (l.deleted && r.deleted) {
                        if l.deleted {
                            Some(Action::Meta { entry: e })
                        } else {
                            let mut keep = l.clone();
                            keep.version = e.version;
                            Some(Action::Meta { entry: keep })
                        }
                    } else if remote_wins(l, r) {
                        Some(Action::Download {
                            entry: e,
                            conflict: !l.deleted,
                        })
                    } else {
                        None
                    }
                }
            },
        };
        if let Some(a) = act {
            match &a {
                Action::Delete { .. } => p.deletes += 1,
                Action::Download { entry, .. } => p.needed_bytes += entry.size,
                Action::Meta { .. } => {}
            }
            p.actions.push(a);
        }
    }
    p.actions.sort_by_key(|a| match a {
        Action::Meta { .. } => 0,
        Action::Download { .. } => 1,
        Action::Delete { .. } => 2,
    });
    p
}

pub fn case_insensitive(root: &Path) -> bool {
    meta_dir(root)
        .join(crate::node::MARKER.to_uppercase())
        .exists()
}

fn prefixes(path: &str) -> impl Iterator<Item = &str> {
    path.match_indices('/')
        .map(|(i, _)| &path[..i])
        .chain([path])
}

pub fn skip_case_clashes(plan: &mut Plan, local: &Index, failed: &mut Vec<Failure>) {
    let mut names: HashMap<String, String> = HashMap::new();
    for e in local.live() {
        for p in prefixes(&e.path) {
            names.entry(p.to_lowercase()).or_insert_with(|| p.into());
        }
    }
    plan.actions.retain(|a| {
        let Action::Download { entry, .. } = a else {
            return true;
        };
        if local.files.get(&entry.path).is_some_and(|l| !l.deleted) {
            return true;
        }
        let clash = prefixes(&entry.path)
            .find_map(|p| names.get(&p.to_lowercase()).filter(|have| *have != p));
        if let Some(have) = clash {
            failed.push(Failure {
                path: entry.path.clone(),
                code: "case_clash".into(),
                message: format!("differs only in upper and lower case from {have}"),
            });
            return false;
        }
        for p in prefixes(&entry.path) {
            names.entry(p.to_lowercase()).or_insert_with(|| p.into());
        }
        true
    });
}

#[derive(Default)]
pub struct Progress {
    pub file: Mutex<String>,
    pub bytes_in: AtomicU64,
    pub done_files: AtomicU64,
    pub total_files: AtomicU64,
}

pub struct Fetcher {
    pub conn: quinn::Connection,
    pub folder: String,
    pub down: Arc<Bucket>,
    pub progress: Arc<Progress>,
}

impl Fetcher {
    pub async fn fetch(&self, path: &str, offset: u64, size: u32, hash: &str) -> Result<Vec<u8>> {
        let (mut s, mut r) = self
            .conn
            .open_bi()
            .await
            .map_err(|e| Error::net(e.to_string()))?;
        proto::write(
            &mut s,
            &Req::Block {
                folder: self.folder.clone(),
                path: path.into(),
                offset,
                size,
                hash: hash.into(),
            },
        )
        .await?;
        let _ = s.finish();
        match proto::read::<Resp>(&mut r).await? {
            Resp::Block { size: n } if n == size => {
                self.down.take(u64::from(n)).await;
                let mut b = vec![0u8; n as usize];
                r.read_exact(&mut b)
                    .await
                    .map_err(|e| Error::net(e.to_string()))?;
                self.progress
                    .bytes_in
                    .fetch_add(u64::from(n), Ordering::Relaxed);
                Ok(b)
            }
            Resp::Err { code, message } => {
                Err(Error::new("peer_refused", message).with("peer_code", code))
            }
            _ => Err(Error::new("protocol", "unexpected answer to block request")),
        }
    }
}

pub fn tmp_path(root: &Path, e: &Entry) -> PathBuf {
    meta_dir(root)
        .join("tmp")
        .join(format!("{}.part", &e.hash[..32.min(e.hash.len())]))
}

fn matches_disk(root: &Path, l: &Entry) -> bool {
    std::fs::symlink_metadata(root.join(&l.path))
        .map(|m| !l.deleted && m.is_file() && m.len() == l.size && mtime_ns(&m) == l.mtime)
        .unwrap_or(false)
}

fn local_unchanged(root: &Path, path: &str, l: Option<&Entry>) -> bool {
    let m = std::fs::symlink_metadata(root.join(path)).ok();
    match (l, m) {
        (None, None) => true,
        (None, Some(_)) => false,
        (Some(_), None) => true,
        (Some(l), Some(m)) => {
            !l.deleted && m.is_file() && m.len() == l.size && mtime_ns(&m) == l.mtime
        }
    }
}

fn read_at(f: &mut std::fs::File, off: u64, len: usize) -> std::io::Result<Vec<u8>> {
    f.seek(SeekFrom::Start(off))?;
    let mut b = vec![0u8; len];
    let mut n = 0;
    while n < len {
        let r = f.read(&mut b[n..])?;
        if r == 0 {
            break;
        }
        n += r;
    }
    b.truncate(n);
    Ok(b)
}

pub struct Applier<'a> {
    pub root: &'a Path,
    pub idx: &'a mut Index,
    pub journal: Journal,
    pub fetch: &'a Fetcher,
    pub report: &'a mut FolderReport,
    pub versioning: Versioning,
    pub me: &'a str,
}

fn ioe(p: &Path) -> impl Fn(std::io::Error) -> Error + '_ {
    move |e| Error::io(p, &e)
}

impl Applier<'_> {
    pub async fn run(&mut self, plan: Plan) -> Result<()> {
        self.fetch
            .progress
            .total_files
            .store(plan.actions.len() as u64, Ordering::Relaxed);
        for a in plan.actions {
            let path = match &a {
                Action::Download { entry, .. }
                | Action::Delete { entry }
                | Action::Meta { entry } => entry.path.clone(),
            };
            *self
                .fetch
                .progress
                .file
                .lock()
                .unwrap_or_else(|e| e.into_inner()) = path.clone();
            let res = match a {
                Action::Meta { entry } => self.meta(entry),
                Action::Download { entry, conflict } => self.download(entry, conflict).await,
                Action::Delete { entry } => self.delete(entry),
            };
            self.fetch
                .progress
                .done_files
                .fetch_add(1, Ordering::Relaxed);
            match res {
                Ok(()) => {}
                Err(e) if matches!(e.code, "network" | "fault" | "protocol") => return Err(e),
                Err(e) => self.report.failed.push(Failure {
                    path,
                    code: e.code.to_string(),
                    message: e.message,
                }),
            }
            if fault::file() {
                return Err(Error::new("fault", "injected interruption after a file"));
            }
        }
        Ok(())
    }

    fn record(&mut self, e: Entry) -> Result<()> {
        self.journal.done(&e)?;
        self.idx.files.insert(e.path.clone(), e);
        Ok(())
    }

    fn meta(&mut self, e: Entry) -> Result<()> {
        if !e.deleted {
            let p = self.root.join(&e.path);
            if let Ok(m) = std::fs::metadata(&p) {
                if mtime_ns(&m) != e.mtime {
                    if let Ok(f) = std::fs::OpenOptions::new().write(true).open(&p) {
                        let _ = f.set_modified(system_time(e.mtime));
                    }
                }
                let mut e = e;
                if let Ok(m) = std::fs::metadata(&p) {
                    e.mtime = mtime_ns(&m);
                }
                self.report.meta += 1;
                return self.record(e);
            }
            return Ok(());
        }
        self.report.meta += 1;
        self.record(e)
    }

    fn delete(&mut self, e: Entry) -> Result<()> {
        let l = self.idx.files.get(&e.path).cloned();
        let p = self.root.join(&e.path);
        if p.exists() {
            if !local_unchanged(self.root, &e.path, l.as_ref()) {
                return Err(Error::new(
                    "changed_locally",
                    "the file was changed here after the last scan",
                ));
            }
            versions::archive_move(self.root, &e.path)?;
            remove_empty_parents(self.root, &e.path);
        }
        self.report.deleted += 1;
        self.record(e)
    }

    async fn download(&mut self, mut e: Entry, conflict: bool) -> Result<()> {
        let root = self.root.to_path_buf();
        let l = self.idx.files.get(&e.path).cloned();
        if !local_unchanged(&root, &e.path, l.as_ref()) {
            return Err(Error::new(
                "changed_locally",
                "the file was changed here after the last scan",
            ));
        }
        let tmp = tmp_path(&root, &e);
        std::fs::create_dir_all(tmp.parent().expect("tmp dir")).map_err(ioe(&tmp))?;
        let existed = tmp.exists();
        let mut out = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&tmp)
            .map_err(ioe(&tmp))?;
        let had = out.metadata().map(|m| m.len()).unwrap_or(0);
        out.set_len(e.size).map_err(ioe(&tmp))?;
        let real = root.join(&e.path);
        let mut old: Option<(std::fs::File, HashMap<String, usize>)> = None;
        if let Some(le) = l.as_ref().filter(|le| matches_disk(&root, le)) {
            if let Ok(f) = std::fs::File::open(&real) {
                let map = le
                    .blocks
                    .iter()
                    .enumerate()
                    .map(|(i, h)| (h.clone(), i))
                    .collect();
                old = Some((f, map));
            }
        }
        for (i, bh) in e.blocks.iter().enumerate() {
            let off = (i * BLOCK) as u64;
            let len = (e.size - off).min(BLOCK as u64) as usize;
            if existed && off + len as u64 <= had {
                let cur = read_at(&mut out, off, len).map_err(ioe(&tmp))?;
                if hex(blake3::hash(&cur).as_bytes()) == *bh {
                    self.report.resumed += len as u64;
                    continue;
                }
            }
            if let Some((f, map)) = old.as_mut() {
                if let Some(j) = map.get(bh) {
                    let data = read_at(f, (*j * BLOCK) as u64, len).map_err(ioe(&real))?;
                    if data.len() == len && hex(blake3::hash(&data).as_bytes()) == *bh {
                        out.seek(SeekFrom::Start(off)).map_err(ioe(&tmp))?;
                        out.write_all(&data).map_err(ioe(&tmp))?;
                        self.report.reused += len as u64;
                        continue;
                    }
                }
            }
            let data = self.fetch.fetch(&e.path, off, len as u32, bh).await?;
            if hex(blake3::hash(&data).as_bytes()) != *bh {
                return Err(Error::new(
                    "integrity",
                    "a received block does not match its hash",
                ));
            }
            out.seek(SeekFrom::Start(off)).map_err(ioe(&tmp))?;
            out.write_all(&data).map_err(ioe(&tmp))?;
            self.report.bytes_in += len as u64;
            if fault::block() {
                let _ = out.sync_all();
                return Err(Error::new("fault", "injected interruption after a block"));
            }
        }
        out.sync_all().map_err(ioe(&tmp))?;
        drop(out);
        let got = crate::index::hash_file(&tmp)?;
        if got.hash != e.hash || got.size != e.size {
            let _ = std::fs::remove_file(&tmp);
            return Err(Error::new(
                "integrity",
                "the assembled file does not match its hash",
            ));
        }
        {
            let f = std::fs::OpenOptions::new()
                .write(true)
                .open(&tmp)
                .map_err(ioe(&tmp))?;
            f.set_modified(system_time(e.mtime)).map_err(ioe(&tmp))?;
            f.sync_all().map_err(ioe(&tmp))?;
        }
        if !local_unchanged(&root, &e.path, l.as_ref()) {
            return Err(Error::new(
                "changed_locally",
                "the file was changed here during the transfer",
            ));
        }
        if let Some(parent) = real.parent() {
            std::fs::create_dir_all(parent).map_err(ioe(parent))?;
        }
        let mut linked = None;
        if real.exists() {
            if conflict {
                let le = l.as_ref().expect("conflict has a local entry");
                let mut name = conflict_name(&e.path, le.mtime, &le.by);
                let mut n = 1;
                while root.join(&name).exists() {
                    let (s, x) = split_ext(&name);
                    name = format!("{s}-{n}{x}");
                    n += 1;
                }
                std::fs::rename(&real, root.join(&name)).map_err(ioe(&real))?;
                self.report.conflicts += 1;
                let mut copy = le.clone();
                copy.version = self.idx.bump(self.me, &Default::default());
                copy.by = self.me.to_string();
                copy.path = name;
                self.record(copy)?;
            } else if self.versioning.keep > 0 {
                linked = Some(versions::archive_link(&root, &e.path)?);
            }
        }
        if let Err(err) = std::fs::rename(&tmp, &real) {
            if let Some(l) = linked {
                let _ = std::fs::remove_file(l);
            }
            return Err(Error::io(&real, &err));
        }
        if let Some(parent) = real.parent() {
            sync_dir(parent);
        }
        if let Ok(m) = std::fs::metadata(&real) {
            e.mtime = mtime_ns(&m);
        }
        self.report.files_in += 1;
        self.record(e)
    }
}

pub fn remove_empty_parents(root: &Path, rel: &str) {
    let mut p = Path::new(rel).parent();
    while let Some(d) = p {
        if d.as_os_str().is_empty() || std::fs::remove_dir(root.join(d)).is_err() {
            break;
        }
        p = d.parent();
    }
}

pub fn clean_tmp(root: &Path, max_age_ms: i64) -> u64 {
    let d = meta_dir(root).join("tmp");
    let mut n = 0;
    if let Ok(rd) = std::fs::read_dir(&d) {
        for e in rd.flatten() {
            let old = e
                .metadata()
                .ok()
                .map(|m| now_ms() - mtime_ns(&m) / 1_000_000 > max_age_ms)
                .unwrap_or(false);
            if old && std::fs::remove_file(e.path()).is_ok() {
                n += 1;
            }
        }
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::index::Vv;

    fn e(path: &str, v: &[(&str, u64)], hash: &str, deleted: bool, mtime: i64) -> Entry {
        Entry {
            path: path.into(),
            size: if deleted { 0 } else { 3 },
            mtime,
            hash: if deleted {
                String::new()
            } else {
                hash.repeat(64)
            },
            blocks: if deleted {
                vec![]
            } else {
                vec![hash.repeat(64)]
            },
            version: v.iter().map(|(k, x)| (k.to_string(), *x)).collect::<Vv>(),
            by: v.last().map(|x| x.0.to_string()).unwrap_or_default(),
            deleted,
        }
    }

    #[test]
    fn conflict_names() {
        let n = conflict_name(
            "docs/report.final.pdf",
            1_796_299_200_000_000_000,
            "ABCDEFGHIJ",
        );
        assert_eq!(
            n,
            "docs/report.final.sync-conflict-20261203-120000-ABCDEFG.pdf"
        );
        assert_eq!(
            conflict_original(&n).as_deref(),
            Some("docs/report.final.pdf")
        );
        assert_eq!(
            conflict_original("Makefile.sync-conflict-20261203-120000-ABCDEFG").as_deref(),
            Some("Makefile")
        );
        assert_eq!(conflict_original("plain.txt"), None);
    }

    #[test]
    fn names_differing_only_in_case_are_skipped() {
        let mut local = Index::default();
        for x in [
            e("Readme.md", &[("A", 1)], "a", false, 1),
            e("Docs/a.txt", &[("A", 1)], "a", false, 1),
            e("gone.txt", &[("A", 1)], "", true, 1),
        ] {
            local.files.insert(x.path.clone(), x);
        }
        let v = [("B", 1u64)];
        let remote = vec![
            e("Docs/b.txt", &v, "b", false, 1),
            e("GONE.txt", &v, "b", false, 1),
            e("Neu/Über.txt", &v, "b", false, 1),
            e("Neu/über.txt", &v, "b", false, 1),
            e("README.md", &v, "b", false, 1),
            e("Readme.md", &[("A", 1), ("B", 1)], "b", false, 1),
            e("docs/c.txt", &v, "b", false, 1),
        ];
        let mut failed = vec![];
        let mut p = plan(&local, &remote, &Selection::default(), &mut failed);
        assert!(failed.is_empty());
        skip_case_clashes(&mut p, &local, &mut failed);
        let left: Vec<&str> = p
            .actions
            .iter()
            .map(|a| match a {
                Action::Download { entry, .. }
                | Action::Delete { entry }
                | Action::Meta { entry } => entry.path.as_str(),
            })
            .collect();
        assert_eq!(
            left,
            ["Docs/b.txt", "GONE.txt", "Neu/Über.txt", "Readme.md"]
        );
        let skipped: Vec<&str> = failed.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(skipped, ["Neu/über.txt", "README.md", "docs/c.txt"]);
        assert!(failed.iter().all(|f| f.code == "case_clash"));
        assert!(failed[2].message.ends_with("from Docs"));
    }

    #[test]
    fn planning_rules() {
        let mut local = Index::default();
        for x in [
            e("same", &[("A", 1)], "a", false, 1),
            e("older", &[("A", 1)], "a", false, 1),
            e("newer_remote", &[("A", 1)], "a", false, 1),
            e("del_remote", &[("A", 1)], "a", false, 1),
            e("conc_lose", &[("A", 2)], "a", false, 10),
            e("conc_win", &[("A", 2)], "a", false, 30),
            e("conc_same", &[("A", 2)], "c", false, 30),
            e("mod_vs_del", &[("A", 2)], "a", false, 1),
        ] {
            local.files.insert(x.path.clone(), x);
        }
        let remote = vec![
            e("same", &[("A", 1)], "a", false, 1),
            e("older", &[("A", 0)], "b", false, 1),
            e("newer_remote", &[("A", 1), ("B", 1)], "b", false, 1),
            e("del_remote", &[("A", 1), ("B", 1)], "", true, 1),
            e("conc_lose", &[("A", 1), ("B", 1)], "b", false, 20),
            e("conc_win", &[("A", 1), ("B", 1)], "b", false, 20),
            e("conc_same", &[("A", 1), ("B", 1)], "c", false, 20),
            e("mod_vs_del", &[("A", 1), ("B", 1)], "", true, 99),
            e("new", &[("B", 1)], "b", false, 1),
            e("gone_unknown", &[("B", 1)], "", true, 1),
            e("../evil", &[("B", 1)], "b", false, 1),
            e("ignored.tmp", &[("B", 1)], "b", false, 1),
        ];
        let sel = Selection::new(&["*.tmp".into()], &[]).unwrap();
        let mut failed = vec![];
        let p = plan(&local, &remote, &sel, &mut failed);
        assert_eq!(failed.len(), 1);
        let find = |path: &str| {
            p.actions.iter().find(|a| match a {
                Action::Download { entry, .. }
                | Action::Delete { entry }
                | Action::Meta { entry } => entry.path == path,
            })
        };
        assert!(find("same").is_none());
        assert!(find("older").is_none());
        assert!(matches!(
            find("newer_remote"),
            Some(Action::Download {
                conflict: false,
                ..
            })
        ));
        assert!(matches!(find("del_remote"), Some(Action::Delete { .. })));
        match find("conc_lose") {
            Some(Action::Download {
                entry,
                conflict: true,
            }) => {
                assert_eq!(entry.version.get("A"), Some(&2));
                assert_eq!(entry.version.get("B"), Some(&1));
            }
            other => panic!("{other:?}"),
        }
        assert!(find("conc_win").is_none());
        assert!(matches!(find("conc_same"), Some(Action::Meta { .. })));
        assert!(find("mod_vs_del").is_none());
        assert!(matches!(
            find("new"),
            Some(Action::Download {
                conflict: false,
                ..
            })
        ));
        assert!(matches!(find("gone_unknown"), Some(Action::Meta { .. })));
        assert!(find("ignored.tmp").is_none());
        assert_eq!(p.deletes, 1);
    }
}
