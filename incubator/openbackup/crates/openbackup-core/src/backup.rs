use crate::fsutil::{existing_dir, MARGIN};
use crate::pack::{Faults, PackWriter};
use crate::repo::{host, parse_id, Index, Repo};
use crate::report::{Op, Outcome, Progress, Report};
use crate::snapshot::{Entry, Kind, Mode, Snapshot, Summary};
use crate::{hex, now_ms, Env, Error, Result};
use fastcdc::v2020::{Normalization, StreamCDC};
use globset::{GlobBuilder, GlobSet, GlobSetBuilder};
use std::collections::HashMap;
use std::fs::{self, File, Metadata};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::Instant;

pub type ReadHook = Box<dyn FnMut(&str) + Send>;

#[derive(Default)]
pub struct Hooks {
    pub after_read: Option<ReadHook>,
    pub deny_read: Vec<String>,
}

pub struct Options {
    pub source: PathBuf,
    pub excludes: Vec<String>,
    pub mode: Mode,
    pub profile: Option<String>,
    pub faults: Faults,
    pub hooks: Hooks,
}

impl Options {
    pub fn new(source: impl Into<PathBuf>) -> Options {
        Options {
            source: source.into(),
            excludes: Vec::new(),
            mode: Mode::Incremental,
            profile: None,
            faults: Faults::default(),
            hooks: Hooks::default(),
        }
    }
}

pub struct Excludes {
    set: GlobSet,
    dir_only: GlobSet,
}

impl Excludes {
    pub fn new(patterns: &[String]) -> Result<Excludes> {
        let mut a = GlobSetBuilder::new();
        let mut d = GlobSetBuilder::new();
        for raw in patterns {
            let p = raw.trim();
            if p.is_empty() || p.starts_with('#') {
                continue;
            }
            let dir = p.ends_with('/');
            let p = p.trim_end_matches('/').replace('\\', "/");
            let g = if p.starts_with('/') || p.trim_start_matches("**/").contains('/') {
                p.trim_start_matches('/').to_string()
            } else if p.starts_with("**/") {
                p.clone()
            } else {
                format!("**/{p}")
            };
            let glob = GlobBuilder::new(&g)
                .literal_separator(true)
                .case_insensitive(cfg!(windows))
                .build()
                .map_err(|e| Error::Refused(format!("invalid exclusion rule {raw}: {e}")))?;
            if dir {
                d.add(glob);
            } else {
                a.add(glob);
            }
        }
        Ok(Excludes {
            set: a.build().map_err(|e| Error::Refused(e.to_string()))?,
            dir_only: d.build().map_err(|e| Error::Refused(e.to_string()))?,
        })
    }

    pub fn excluded(&self, rel: &str, is_dir: bool) -> bool {
        self.set.is_match(rel) || (is_dir && self.dir_only.is_match(rel))
    }
}

struct HashRead<R> {
    inner: R,
    hasher: blake3::Hasher,
    n: u64,
}

impl<R: Read> Read for HashRead<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.inner.read(buf)?;
        self.hasher.update(&buf[..n]);
        self.n += n as u64;
        Ok(n)
    }
}

pub fn mtime_ns(m: &Metadata) -> i64 {
    m.modified()
        .ok()
        .map(|t| match t.duration_since(std::time::UNIX_EPOCH) {
            Ok(d) => d.as_nanos() as i64,
            Err(e) => -(e.duration().as_nanos() as i64),
        })
        .unwrap_or(0)
}

#[cfg(unix)]
fn unix_bits(m: &Metadata) -> (Option<u32>, Option<u64>) {
    use std::os::unix::fs::MetadataExt;
    (Some(m.mode() & 0o7777), Some(m.ino()))
}

#[cfg(not(unix))]
fn unix_bits(m: &Metadata) -> (Option<u32>, Option<u64>) {
    (
        if m.permissions().readonly() {
            Some(0o444)
        } else {
            None
        },
        None,
    )
}

struct Found {
    rel: String,
    abs: PathBuf,
    meta: Metadata,
}

fn io_kind(e: &io::Error) -> &'static str {
    match e.kind() {
        io::ErrorKind::PermissionDenied => "permission_denied",
        io::ErrorKind::NotFound => "vanished",
        _ => "read_error",
    }
}

fn walk(
    root: &Path,
    ex: &Excludes,
    skip: Option<&Path>,
    rep: &mut Report,
    cancel: &std::sync::atomic::AtomicBool,
) -> Result<(Vec<Found>, u64)> {
    let mut out = Vec::new();
    let mut excluded = 0u64;
    let mut stack = vec![(root.to_path_buf(), String::new())];
    while let Some((dir, rel)) = stack.pop() {
        if cancel.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        let rd = match fs::read_dir(&dir) {
            Ok(r) => r,
            Err(e) => {
                if rel.is_empty() {
                    return Err(Error::Refused(format!(
                        "cannot read the source folder {}: {e}",
                        root.display()
                    )));
                }
                rep.problem(io_kind(&e), &rel, format!("folder not read: {e}"));
                continue;
            }
        };
        let mut items: Vec<(String, PathBuf)> = Vec::new();
        for e in rd {
            match e {
                Ok(e) => match e.file_name().into_string() {
                    Ok(n) => items.push((n, e.path())),
                    Err(n) => rep.problem(
                        "invalid_name",
                        &format!("{rel}/{}", n.to_string_lossy()),
                        "the name is not valid Unicode and was skipped",
                    ),
                },
                Err(e) => rep.problem(io_kind(&e), &rel, format!("folder listing incomplete: {e}")),
            }
        }
        items.sort_by(|a, b| b.0.cmp(&a.0));
        let mut subdirs = Vec::new();
        for (name, abs) in items.into_iter().rev() {
            let r = if rel.is_empty() {
                name.clone()
            } else {
                format!("{rel}/{name}")
            };
            let meta = match fs::symlink_metadata(&abs) {
                Ok(m) => m,
                Err(e) => {
                    rep.problem(io_kind(&e), &r, e.to_string());
                    continue;
                }
            };
            let ft = meta.file_type();
            if skip.is_some_and(|s| fs::canonicalize(&abs).is_ok_and(|c| c == s)) {
                rep.problem(
                    "repository_excluded",
                    &r,
                    "the repository is inside the source folder and is not backed up",
                );
                continue;
            }
            if ex.excluded(&r, ft.is_dir()) {
                excluded += 1;
                continue;
            }
            if ft.is_dir() {
                subdirs.push((abs.clone(), r.clone()));
            } else if !ft.is_file() && !ft.is_symlink() {
                rep.problem("special_file", &r, "device, socket or pipe; not backed up");
                continue;
            }
            out.push(Found { rel: r, abs, meta });
        }
        for s in subdirs.into_iter().rev() {
            stack.push(s);
        }
    }
    Ok((out, excluded))
}

fn find_parent(repo: &Repo, source: &str, rep: &mut Report) -> Option<(String, Snapshot)> {
    let heads = repo.snapshot_heads().ok()?;
    let (id, _) = heads
        .into_iter()
        .rev()
        .find(|(_, h)| h.as_ref().is_ok_and(|h| h.source == source))?;
    match repo.load_snapshot(&id) {
        Ok(s) => Some((id, s)),
        Err(e) => {
            rep.problem(
                "parent_unreadable",
                "",
                format!("parent snapshot {id} cannot be read ({e}); all files are read again"),
            );
            None
        }
    }
}

pub fn backup(repo: &Repo, data_opts: Options, env: &mut Env) -> Result<Report> {
    let mut o = data_opts;
    let started = Instant::now();
    let source = existing_dir(&o.source, "source")?;
    if source.starts_with(&repo.root) {
        return Err(Error::Refused(
            "the source folder is inside the repository".into(),
        ));
    }
    let ex = Excludes::new(&o.excludes)?;
    let mut lock = repo.lock(false)?;
    let src = source.display().to_string();
    let mut rep = Report::new(
        Op::Backup,
        &repo.root.display().to_string(),
        &repo.config.id,
    );
    rep.source = Some(src.clone());
    rep.profile = o.profile.clone();
    let mut prog = Progress {
        op: "backup".into(),
        phase: "scan".into(),
        ..Default::default()
    };
    (env.progress)(&prog);

    let mut ix = repo.load_index()?;
    for p in &ix.problems {
        rep.problem(
            "index_damaged",
            "",
            format!("{p}; affected data is stored again"),
        );
    }
    let parent = if o.mode == Mode::Incremental {
        find_parent(repo, &src, &mut rep)
    } else {
        None
    };
    let skip = if repo.root.starts_with(&source) {
        Some(repo.root.as_path())
    } else {
        None
    };
    let (found, excluded) = walk(&source, &ex, skip, &mut rep, env.cancel)?;
    let prev: HashMap<&str, &Entry> = parent
        .as_ref()
        .map(|(_, s)| s.entries.iter().map(|e| (e.path.as_str(), e)).collect())
        .unwrap_or_default();

    let unchanged = |f: &Found, ix: &Index| -> Option<Entry> {
        let p = prev.get(f.rel.as_str())?;
        let (mode, inode) = unix_bits(&f.meta);
        let ok = p.kind == Kind::File
            && !p.changed
            && p.size == f.meta.len()
            && p.mtime_ns == mtime_ns(&f.meta)
            && (p.inode.is_none() || inode.is_none() || p.inode == inode)
            && p.chunks
                .iter()
                .all(|c| parse_id(c).is_some_and(|id| ix.map.contains_key(&id)));
        ok.then(|| Entry {
            mode,
            inode,
            ..(*p).clone()
        })
    };

    let files: Vec<&Found> = found.iter().filter(|f| f.meta.is_file()).collect();
    prog.files_total = files.len() as u64;
    prog.bytes_total = files.iter().map(|f| f.meta.len()).sum();
    let to_read: u64 = files
        .iter()
        .filter(|f| unchanged(f, &ix).is_none())
        .map(|f| f.meta.len())
        .sum();
    let available = (env.free)(&repo.root)
        .map_err(|e| Error::Destination(format!("cannot read free space: {e}")))?;
    if available < MARGIN {
        return Err(Error::NoSpace {
            needed: MARGIN,
            available,
        });
    }
    if available < to_read + MARGIN {
        rep.problem("space_low", "", format!("up to {} of new data may be written but only {} is free; the backup stops safely if the destination becomes full", crate::mib(to_read), crate::mib(available)));
    }

    let mut pw = PackWriter::new(repo, env.free, std::mem::take(&mut o.faults));
    let mut sum = Summary::default();
    let mut entries: Vec<Entry> = Vec::with_capacity(found.len());
    let mut last_tick = Instant::now();
    let (min, avg, max) = (
        repo.config.chunker.min,
        repo.config.chunker.avg,
        repo.config.chunker.max,
    );
    let seed = if repo.config.chunker.seeded {
        repo.keys.chunker_seed
    } else {
        0
    };
    prog.phase = "read".into();

    let res: Result<()> = (|| {
        for f in &found {
            if env.cancel.load(Ordering::Relaxed) {
                return Err(Error::Cancelled);
            }
            let (mode, inode) = unix_bits(&f.meta);
            let ft = f.meta.file_type();
            if ft.is_dir() {
                sum.dirs += 1;
                entries.push(Entry {
                    path: f.rel.clone(),
                    kind: Kind::Dir,
                    size: 0,
                    mtime_ns: mtime_ns(&f.meta),
                    mode,
                    inode: None,
                    target: None,
                    chunks: vec![],
                    blake3: None,
                    changed: false,
                });
                continue;
            }
            if ft.is_symlink() {
                match fs::read_link(&f.abs) {
                    Ok(t) => {
                        sum.symlinks += 1;
                        entries.push(Entry {
                            path: f.rel.clone(),
                            kind: Kind::Symlink,
                            size: 0,
                            mtime_ns: mtime_ns(&f.meta),
                            mode: None,
                            inode: None,
                            target: Some(t.to_string_lossy().into_owned()),
                            chunks: vec![],
                            blake3: None,
                            changed: false,
                        });
                    }
                    Err(e) => {
                        rep.problem(io_kind(&e), &f.rel, format!("link target not read: {e}"))
                    }
                }
                continue;
            }
            prog.current = f.rel.clone();
            if let Some(e) = unchanged(f, &ix) {
                sum.files += 1;
                sum.files_unchanged += 1;
                sum.bytes += e.size;
                sum.chunks += e.chunks.len() as u64;
                prog.files_done += 1;
                prog.bytes_done += e.size;
                entries.push(e);
                continue;
            }
            let opened = if o.hooks.deny_read.iter().any(|d| d == &f.rel) {
                Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    "Permission denied (os error 13)",
                ))
            } else {
                File::open(&f.abs)
            };
            let file = match opened {
                Ok(x) => x,
                Err(e) => {
                    rep.problem(io_kind(&e), &f.rel, format!("not backed up: {e}"));
                    prog.files_done += 1;
                    prog.bytes_done += f.meta.len();
                    continue;
                }
            };
            let before = file.metadata().unwrap_or_else(|_| f.meta.clone());
            let mut rd = HashRead {
                inner: file,
                hasher: blake3::Hasher::new(),
                n: 0,
            };
            let mut chunks = Vec::new();
            let mut read_err = None;
            for c in
                StreamCDC::with_level_and_seed(&mut rd, min, avg, max, Normalization::Level1, seed)
            {
                if env.cancel.load(Ordering::Relaxed) {
                    return Err(Error::Cancelled);
                }
                let c = match c {
                    Ok(c) => c,
                    Err(e) => {
                        read_err = Some(io::Error::from(e));
                        break;
                    }
                };
                let id = repo.keys.chunk_id(&c.data);
                if !ix.map.contains_key(&id) {
                    pw.add(&mut ix, id, &c.data)?;
                    sum.new_chunks += 1;
                    sum.new_bytes += c.length as u64;
                    prog.new_bytes += c.length as u64;
                }
                chunks.push(hex(&id));
                prog.bytes_done += c.length as u64;
                if last_tick.elapsed().as_millis() >= 100 {
                    last_tick = Instant::now();
                    prog.elapsed_ms = started.elapsed().as_millis() as i64;
                    lock.refresh();
                    (env.progress)(&prog);
                }
            }
            if let Some(e) = read_err {
                rep.problem(
                    io_kind(&e),
                    &f.rel,
                    format!("read failed, not backed up: {e}"),
                );
                prog.files_done += 1;
                continue;
            }
            let n = rd.n;
            let digest = rd.hasher.finalize();
            drop(rd);
            if let Some(h) = o.hooks.after_read.as_mut() {
                h(&f.rel);
            }
            let after = fs::symlink_metadata(&f.abs);
            let changed = match &after {
                Ok(a) => {
                    a.len() != before.len() || mtime_ns(a) != mtime_ns(&before) || n != before.len()
                }
                Err(_) => true,
            };
            if changed {
                sum.changed_during_backup += 1;
                let what = match &after {
                    Ok(a) => format!(
                        "size {} -> {} bytes, {} bytes read; the stored copy may be inconsistent",
                        before.len(),
                        a.len(),
                        n
                    ),
                    Err(e) => format!("the file disappeared while it was read ({e})"),
                };
                rep.problem(
                    "changed_during_backup",
                    &f.rel,
                    format!("changed while it was read: {what}"),
                );
            }
            sum.files += 1;
            sum.files_read += 1;
            sum.bytes += n;
            sum.bytes_read += n;
            sum.chunks += chunks.len() as u64;
            prog.files_done += 1;
            entries.push(Entry {
                path: f.rel.clone(),
                kind: Kind::File,
                size: n,
                mtime_ns: mtime_ns(&before),
                mode,
                inode,
                target: None,
                chunks,
                blake3: Some(digest.to_hex().to_string()),
                changed,
            });
        }
        pw.finish()?;
        Ok(())
    })();

    sum.packs_written = pw.packs_written;
    sum.stored_bytes_added = pw.bytes_written;
    sum.warnings = rep.problems_total;
    rep.stat("files", sum.files, "count");
    rep.stat("dirs", sum.dirs, "count");
    rep.stat("symlinks", sum.symlinks, "count");
    rep.stat("bytes", sum.bytes, "bytes");
    rep.stat("files_read", sum.files_read, "count");
    rep.stat("files_unchanged", sum.files_unchanged, "count");
    rep.stat("bytes_read", sum.bytes_read, "bytes");
    rep.stat("chunks", sum.chunks, "count");
    rep.stat("new_chunks", sum.new_chunks, "count");
    rep.stat("new_bytes", sum.new_bytes, "bytes");
    rep.stat("packs_written", sum.packs_written, "count");
    rep.stat("excluded", excluded, "count");
    rep.stat("changed_during_backup", sum.changed_during_backup, "count");

    let res = res.and_then(|_| {
        let now = now_ms();
        sum.duration_ms = now - rep.started;
        let snap = Snapshot {
            version: 1,
            time: rep.started,
            finished: now,
            host: host(),
            source: src.clone(),
            profile: o.profile.clone(),
            parent: parent.as_ref().map(|(id, _)| id.clone()),
            mode: o.mode,
            excludes: o.excludes.clone(),
            summary: sum.clone(),
            entries: std::mem::take(&mut entries),
        };
        repo.save_snapshot(&snap)
    });
    match res {
        Ok(id) => {
            rep.snapshot = Some(id);
            if rep.problems_total > 0 {
                rep.outcome = Outcome::Warnings;
            }
        }
        Err(e) => {
            if matches!(e, Error::Cancelled) {
                let _ = pw.finish();
            }
            pw.abort();
            rep.fail(&e);
        }
    }
    rep.stat("stored_bytes_added", pw.bytes_written, "bytes");
    rep.details = serde_json::json!({ "mode": o.mode, "parent": parent.as_ref().map(|(id, _)| id.clone()), "excludes": o.excludes });
    rep.finish();
    prog.phase = "done".into();
    prog.done = true;
    prog.elapsed_ms = started.elapsed().as_millis() as i64;
    (env.progress)(&prog);
    drop(lock);
    Ok(rep)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exclusion_rules() {
        let ex = Excludes::new(&[
            "*.tmp".into(),
            "node_modules/".into(),
            "/build".into(),
            "docs/private/**".into(),
            "# comment".into(),
            "".into(),
        ])
        .unwrap();
        assert!(ex.excluded("a.tmp", false));
        assert!(ex.excluded("x/y/a.tmp", false));
        assert!(!ex.excluded("a.tmpx", false));
        assert!(ex.excluded("web/node_modules", true));
        assert!(!ex.excluded("web/node_modules", false));
        assert!(ex.excluded("build", true));
        assert!(!ex.excluded("src/build", true));
        assert!(ex.excluded("docs/private/a/b.txt", false));
        assert!(!ex.excluded("docs/public.txt", false));
        assert!(Excludes::new(&["a[".into()]).is_err());
    }
}
