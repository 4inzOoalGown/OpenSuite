use crate::fsutil::{ensure_space, is_no_space, link_no_overwrite, MARGIN};
use crate::repo::{parse_id, BlobReader, Index, Repo};
use crate::report::{Op, Outcome, Progress, Report};
use crate::snapshot::{selected, valid_rel, Entry, Kind};
use crate::{random_id, Conflict, Decision, Env, Error, Result};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::Instant;

#[derive(Default)]
pub struct Options {
    pub snapshot: String,
    pub target: PathBuf,
    pub paths: Vec<String>,
    pub conflict: Conflict,
    pub decisions: HashMap<String, Decision>,
}

#[derive(Default)]
pub struct Hooks {
    pub after_bytes: Option<Box<dyn FnMut(u64) + Send>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ConflictItem {
    pub path: String,
    pub dest: String,
    pub existing: String,
    pub existing_size: u64,
    pub existing_mtime_ns: i64,
    #[serde(rename = "type")]
    pub kind: Kind,
    pub size: u64,
    pub mtime_ns: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Blocked {
    pub path: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Plan {
    pub snapshot: String,
    pub target: String,
    pub files: u64,
    pub dirs: u64,
    pub symlinks: u64,
    pub bytes: u64,
    pub conflicts: Vec<ConflictItem>,
    pub conflicts_total: u64,
    pub blocked: Vec<Blocked>,
    pub leftovers: Vec<String>,
    pub free: u64,
    pub needed: u64,
    pub enough_space: bool,
}

pub fn prepare_target(repo: &Repo, target: &Path) -> Result<PathBuf> {
    if target.as_os_str().is_empty() {
        return Err(Error::Refused("choose a folder to restore into".into()));
    }
    if !target.exists() {
        let parent = target
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        if !parent.is_dir() {
            return Err(Error::Refused(format!(
                "the folder {} does not exist",
                parent.display()
            )));
        }
        fs::create_dir(target)
            .map_err(|e| Error::Io(format!("cannot create {}: {e}", target.display())))?;
    }
    let t = crate::fsutil::existing_dir(target, "target")?;
    if t.starts_with(&repo.root) {
        return Err(Error::Refused(
            "the target folder is inside the repository".into(),
        ));
    }
    Ok(t)
}

fn dest_of(target: &Path, rel: &str) -> PathBuf {
    let mut p = target.to_path_buf();
    for c in rel.split('/') {
        p.push(c);
    }
    p
}

fn is_leftover(name: &str) -> bool {
    name.starts_with('.') && name.ends_with(".part") && name.contains(".obk-")
}

fn leftovers_in(dir: &Path) -> Vec<PathBuf> {
    fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| {
            is_leftover(&e.file_name().to_string_lossy())
                && e.file_type().is_ok_and(|t| t.is_file())
        })
        .map(|e| e.path())
        .collect()
}

pub fn renamed(dest: &Path) -> PathBuf {
    let name = dest
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let (stem, ext) = match name.rfind('.') {
        Some(i) if i > 0 => (&name[..i], &name[i..]),
        _ => (name.as_str(), ""),
    };
    (1..)
        .map(|i| dest.with_file_name(format!("{stem} (restored {i}){ext}")))
        .find(|p| fs::symlink_metadata(p).is_err())
        .unwrap()
}

fn kind_name(m: &fs::Metadata) -> &'static str {
    let t = m.file_type();
    if t.is_symlink() {
        "symlink"
    } else if t.is_dir() {
        "dir"
    } else {
        "file"
    }
}

struct Selection<'a> {
    entries: Vec<&'a Entry>,
    blocked: Vec<Blocked>,
}

fn select<'a>(entries: &'a [Entry], paths: &[String]) -> Selection<'a> {
    let mut blocked = Vec::new();
    let mut out = Vec::new();
    for e in entries {
        if !selected(&e.path, paths) {
            continue;
        }
        if !valid_rel(&e.path) {
            blocked.push(Blocked {
                path: e.path.clone(),
                reason: "unsafe path in the snapshot; not restored".into(),
            });
            continue;
        }
        out.push(e);
    }
    Selection {
        entries: out,
        blocked,
    }
}

pub fn plan(repo: &Repo, o: &Options, free: &crate::FreeSpace) -> Result<Plan> {
    let id = repo.resolve_snapshot(&o.snapshot)?;
    let snap = repo.load_snapshot(&id)?;
    let target = prepare_target(repo, &o.target)?;
    let sel = select(&snap.entries, &o.paths);
    let mut p = Plan {
        snapshot: id,
        target: target.display().to_string(),
        files: 0,
        dirs: 0,
        symlinks: 0,
        bytes: 0,
        conflicts: Vec::new(),
        conflicts_total: 0,
        blocked: sel.blocked,
        leftovers: Vec::new(),
        free: 0,
        needed: 0,
        enough_space: true,
    };
    let mut blocked_prefix: Vec<String> = Vec::new();
    let mut dirs_seen = HashSet::new();
    let mut conflict_bytes = 0u64;
    for e in sel.entries {
        if blocked_prefix
            .iter()
            .any(|b| e.path.starts_with(&format!("{b}/")))
        {
            continue;
        }
        let dest = dest_of(&target, &e.path);
        match e.kind {
            Kind::Dir => p.dirs += 1,
            Kind::File => {
                p.files += 1;
                p.bytes += e.size;
            }
            Kind::Symlink => p.symlinks += 1,
        }
        if let Some(parent) = dest.parent() {
            if dirs_seen.insert(parent.to_path_buf()) {
                p.leftovers.extend(
                    leftovers_in(parent)
                        .into_iter()
                        .map(|x| x.display().to_string()),
                );
            }
        }
        let Ok(m) = fs::symlink_metadata(&dest) else {
            continue;
        };
        if e.kind == Kind::Dir {
            if !m.is_dir() {
                p.blocked.push(Blocked {
                    path: e.path.clone(),
                    reason: format!("{} exists and is not a folder", dest.display()),
                });
                blocked_prefix.push(e.path.clone());
            }
            continue;
        }
        p.conflicts_total += 1;
        if e.kind == Kind::File {
            conflict_bytes += e.size;
        }
        if p.conflicts.len() < 5000 {
            p.conflicts.push(ConflictItem {
                path: e.path.clone(),
                dest: dest.display().to_string(),
                existing: kind_name(&m).into(),
                existing_size: m.len(),
                existing_mtime_ns: crate::backup::mtime_ns(&m),
                kind: e.kind,
                size: e.size,
                mtime_ns: e.mtime_ns,
            });
        }
    }
    p.needed = p.bytes - conflict_bytes
        + if o.conflict == Conflict::Skip {
            0
        } else {
            conflict_bytes
        };
    p.free = free(&target).unwrap_or(0);
    p.enough_space = p.needed + MARGIN <= p.free;
    Ok(p)
}

struct Ctx<'r, 'e, 'h> {
    ix: Index,
    reader: BlobReader<'r>,
    env: &'e mut Env<'h>,
    hooks: Hooks,
    prog: Progress,
    started: Instant,
    tick: Instant,
}

fn werr(e: io::Error, p: &Path) -> Error {
    if is_no_space(&e) {
        Error::NoSpace {
            needed: 0,
            available: 0,
        }
    } else {
        Error::Io(format!("{}: {e}", p.display()))
    }
}

#[cfg(unix)]
fn set_mode(p: &Path, mode: Option<u32>) {
    use std::os::unix::fs::PermissionsExt;
    if let Some(m) = mode {
        let _ = fs::set_permissions(p, fs::Permissions::from_mode(m));
    }
}

#[cfg(not(unix))]
fn set_mode(p: &Path, mode: Option<u32>) {
    if mode == Some(0o444) {
        if let Ok(m) = fs::metadata(p) {
            let mut perm = m.permissions();
            perm.set_readonly(true);
            let _ = fs::set_permissions(p, perm);
        }
    }
}

impl Ctx<'_, '_, '_> {
    fn write_file(&mut self, e: &Entry, dest: &Path, overwrite: bool) -> Result<()> {
        let dir = dest.parent().unwrap();
        let name = dest.file_name().unwrap().to_string_lossy();
        let part = dir.join(format!(".{name}.obk-{}.part", random_id(4)));
        let res = (|| {
            let mut f = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&part)
                .map_err(|x| werr(x, &part))?;
            let mut h = blake3::Hasher::new();
            for c in &e.chunks {
                if self.env.cancel.load(Ordering::Relaxed) {
                    return Err(Error::Cancelled);
                }
                let id = parse_id(c).ok_or_else(|| {
                    Error::Corrupt(format!("invalid chunk id in snapshot for {}", e.path))
                })?;
                let plain = self.reader.read(&self.ix, &id)?;
                f.write_all(&plain).map_err(|x| werr(x, &part))?;
                h.update(&plain);
                self.prog.bytes_done += plain.len() as u64;
                if let Some(cb) = self.hooks.after_bytes.as_mut() {
                    cb(self.prog.bytes_done);
                }
                if self.tick.elapsed().as_millis() >= 100 {
                    self.tick = Instant::now();
                    self.prog.elapsed_ms = self.started.elapsed().as_millis() as i64;
                    (self.env.progress)(&self.prog);
                }
            }
            if let Some(want) = &e.blake3 {
                if h.finalize().to_hex().as_str() != want {
                    return Err(Error::Corrupt(format!(
                        "{}: restored content does not match the stored file hash",
                        e.path
                    )));
                }
            }
            f.sync_all().map_err(|x| werr(x, &part))?;
            drop(f);
            let _ = filetime::set_file_mtime(
                &part,
                filetime::FileTime::from_unix_time(
                    e.mtime_ns.div_euclid(1_000_000_000),
                    e.mtime_ns.rem_euclid(1_000_000_000) as u32,
                ),
            );
            set_mode(&part, e.mode);
            if overwrite {
                fs::rename(&part, dest).map_err(|x| werr(x, dest))
            } else {
                link_no_overwrite(&part, dest).map_err(|x| {
                    if x.kind() == io::ErrorKind::AlreadyExists {
                        Error::Refused("appeared during restore; kept".into())
                    } else {
                        werr(x, dest)
                    }
                })
            }
        })();
        if res.is_err() {
            let _ = fs::remove_file(&part);
        }
        res
    }
}

fn safe_parent(
    target: &Path,
    rel: &str,
    ok: &mut HashSet<String>,
) -> std::result::Result<(), String> {
    let comps: Vec<&str> = rel.split('/').collect();
    let mut cur = target.to_path_buf();
    let mut r = String::new();
    for c in &comps[..comps.len() - 1] {
        cur.push(c);
        if !r.is_empty() {
            r.push('/');
        }
        r.push_str(c);
        if ok.contains(&r) {
            continue;
        }
        match fs::symlink_metadata(&cur) {
            Ok(m) if m.is_dir() => {}
            Ok(m) if m.file_type().is_symlink() => {
                return Err(format!(
                    "{} is a symbolic link; not followed",
                    cur.display()
                ))
            }
            Ok(_) => return Err(format!("{} exists and is not a folder", cur.display())),
            Err(_) => {
                fs::create_dir(&cur).map_err(|e| format!("cannot create {}: {e}", cur.display()))?
            }
        }
        ok.insert(r.clone());
    }
    Ok(())
}

pub fn restore(repo: &Repo, o: Options, env: &mut Env, hooks: Hooks) -> Result<Report> {
    let _lock = repo.lock_if_writable(false)?;
    let id = repo.resolve_snapshot(&o.snapshot)?;
    let snap = repo.load_snapshot(&id)?;
    let target = prepare_target(repo, &o.target)?;
    let ix = repo.load_index()?;
    let mut rep = Report::new(
        Op::Restore,
        &repo.root.display().to_string(),
        &repo.config.id,
    );
    rep.snapshot = Some(id.clone());
    rep.source = Some(snap.source.clone());
    rep.target = Some(target.display().to_string());
    let sel = select(&snap.entries, &o.paths);
    for b in &sel.blocked {
        rep.problem("unsafe_path", &b.path, b.reason.clone());
    }
    let files: Vec<&Entry> = sel
        .entries
        .iter()
        .copied()
        .filter(|e| e.kind == Kind::File)
        .collect();
    let prog = Progress {
        op: "restore".into(),
        phase: "write".into(),
        files_total: files.len() as u64,
        bytes_total: files.iter().map(|e| e.size).sum(),
        ..Default::default()
    };
    let mut cx = Ctx {
        ix,
        reader: BlobReader::new(repo),
        env,
        hooks,
        prog,
        started: Instant::now(),
        tick: Instant::now(),
    };
    (cx.env.progress)(&cx.prog);
    let mut c = HashMap::<&str, u64>::new();
    let mut ok_dirs = HashSet::new();
    let mut blocked: Vec<String> = Vec::new();
    let mut made_dirs: Vec<&Entry> = Vec::new();
    let mut cleaned = HashSet::new();
    let mut damaged = false;

    let res: Result<()> = (|| {
        for e in sel.entries.iter().filter(|e| e.kind == Kind::Dir) {
            if blocked.iter().any(|b| e.path.starts_with(&format!("{b}/"))) {
                continue;
            }
            let dest = dest_of(&target, &e.path);
            if let Err(m) = safe_parent(&target, &e.path, &mut ok_dirs) {
                rep.problem("blocked", &e.path, m);
                blocked.push(e.path.clone());
                continue;
            }
            match fs::symlink_metadata(&dest) {
                Ok(m) if m.is_dir() => {}
                Ok(_) => {
                    rep.problem(
                        "blocked",
                        &e.path,
                        format!(
                            "{} exists and is not a folder; its contents are not restored",
                            dest.display()
                        ),
                    );
                    blocked.push(e.path.clone());
                    continue;
                }
                Err(_) => {
                    fs::create_dir(&dest).map_err(|x| werr(x, &dest))?;
                    *c.entry("dirs_created").or_default() += 1;
                    made_dirs.push(e);
                }
            }
            ok_dirs.insert(e.path.clone());
        }
        let need: u64 = files
            .iter()
            .filter(|e| !dest_of(&target, &e.path).exists() || o.conflict != Conflict::Skip)
            .map(|e| e.size)
            .sum();
        ensure_space(cx.env.free, &target, need)?;
        for e in sel.entries.iter().filter(|e| e.kind != Kind::Dir) {
            if cx.env.cancel.load(Ordering::Relaxed) {
                return Err(Error::Cancelled);
            }
            if blocked.iter().any(|b| e.path.starts_with(&format!("{b}/"))) {
                *c.entry("skipped").or_default() += 1;
                continue;
            }
            if let Err(m) = safe_parent(&target, &e.path, &mut ok_dirs) {
                rep.problem("blocked", &e.path, m);
                *c.entry("skipped").or_default() += 1;
                continue;
            }
            let mut dest = dest_of(&target, &e.path);
            let parent = dest.parent().unwrap().to_path_buf();
            if cleaned.insert(parent.clone()) {
                for l in leftovers_in(&parent) {
                    if fs::remove_file(&l).is_ok() {
                        rep.problem(
                            "leftover_removed",
                            &l.display().to_string(),
                            "unfinished file from an interrupted restore was removed",
                        );
                    }
                }
            }
            cx.prog.current = e.path.clone();
            let mut overwrite = false;
            if let Ok(m) = fs::symlink_metadata(&dest) {
                *c.entry("conflicts").or_default() += 1;
                let d = match o.conflict {
                    Conflict::Skip => Decision::Skip,
                    Conflict::Rename => Decision::Rename,
                    Conflict::Ask => match o.decisions.get(&e.path) {
                        Some(d) => *d,
                        None => {
                            rep.problem(
                                "conflict_skipped",
                                &e.path,
                                "exists in the target; no decision given, kept",
                            );
                            *c.entry("skipped_conflicts").or_default() += 1;
                            continue;
                        }
                    },
                };
                match d {
                    Decision::Skip => {
                        rep.problem(
                            "conflict_skipped",
                            &e.path,
                            format!("{} exists; kept unchanged", dest.display()),
                        );
                        *c.entry("skipped_conflicts").or_default() += 1;
                        if e.kind == Kind::File {
                            cx.prog.files_done += 1;
                        }
                        continue;
                    }
                    Decision::Rename => {
                        dest = renamed(&dest);
                        rep.problem(
                            "conflict_renamed",
                            &e.path,
                            format!("restored as {}", dest.display()),
                        );
                        *c.entry("renamed").or_default() += 1;
                    }
                    Decision::Overwrite => {
                        if m.is_dir() || e.kind != Kind::File {
                            rep.problem(
                                "conflict_skipped",
                                &e.path,
                                "only files can be overwritten; kept",
                            );
                            *c.entry("skipped_conflicts").or_default() += 1;
                            continue;
                        }
                        rep.problem(
                            "conflict_overwritten",
                            &e.path,
                            format!("{} was replaced (confirmed)", dest.display()),
                        );
                        *c.entry("overwritten").or_default() += 1;
                        overwrite = true;
                    }
                }
            }
            if e.kind == Kind::Symlink {
                let t = e.target.clone().unwrap_or_default();
                match make_link(&t, &dest) {
                    Ok(()) => *c.entry("symlinks").or_default() += 1,
                    Err(x) => {
                        rep.problem(
                            "symlink_failed",
                            &e.path,
                            format!("link to {t} not created: {x}"),
                        );
                        *c.entry("failed").or_default() += 1;
                    }
                }
                continue;
            }
            match cx.write_file(e, &dest, overwrite) {
                Ok(()) => {
                    *c.entry("files_restored").or_default() += 1;
                    *c.entry("bytes_restored").or_default() += e.size;
                }
                Err(Error::Corrupt(m)) => {
                    damaged = true;
                    rep.problem("damaged", &e.path, format!("not restored: {m}"));
                    *c.entry("failed").or_default() += 1;
                }
                Err(Error::Refused(m)) | Err(Error::Io(m)) => {
                    rep.problem("write_failed", &e.path, m);
                    *c.entry("failed").or_default() += 1;
                }
                Err(x) => return Err(x),
            }
            cx.prog.files_done += 1;
        }
        for e in made_dirs.iter().rev() {
            let d = dest_of(&target, &e.path);
            set_mode(&d, e.mode);
            let _ = filetime::set_file_mtime(
                &d,
                filetime::FileTime::from_unix_time(
                    e.mtime_ns.div_euclid(1_000_000_000),
                    e.mtime_ns.rem_euclid(1_000_000_000) as u32,
                ),
            );
        }
        Ok(())
    })();
    for k in [
        "files_restored",
        "bytes_restored",
        "dirs_created",
        "symlinks",
        "conflicts",
        "skipped_conflicts",
        "renamed",
        "overwritten",
        "failed",
        "skipped",
    ] {
        rep.stat(
            k,
            *c.get(k).unwrap_or(&0),
            if k == "bytes_restored" {
                "bytes"
            } else {
                "count"
            },
        );
    }
    match res {
        Ok(()) => {
            rep.outcome = if damaged {
                Outcome::Damaged
            } else if rep
                .problems
                .iter()
                .any(|p| p.kind != "conflict_renamed" && p.kind != "conflict_overwritten")
                || c.get("failed").copied().unwrap_or(0) > 0
            {
                Outcome::Warnings
            } else {
                Outcome::Completed
            }
        }
        Err(e) => rep.fail(&e),
    }
    rep.details = serde_json::json!({ "paths": o.paths, "conflict": o.conflict });
    rep.finish();
    cx.prog.done = true;
    cx.prog.phase = "done".into();
    cx.prog.elapsed_ms = cx.started.elapsed().as_millis() as i64;
    (cx.env.progress)(&cx.prog);
    Ok(rep)
}

fn make_link(target: &str, dest: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(target, dest)
    }
    #[cfg(windows)]
    {
        let abs = dest.parent().map(|p| p.join(target)).unwrap_or_default();
        if abs.is_dir() {
            std::os::windows::fs::symlink_dir(target, dest)
        } else {
            std::os::windows::fs::symlink_file(target, dest)
        }
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (target, dest);
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "symbolic links are not supported",
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renamed_names() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("report.pdf");
        fs::write(&p, b"x").unwrap();
        assert_eq!(renamed(&p).file_name().unwrap(), "report (restored 1).pdf");
        fs::write(d.path().join("report (restored 1).pdf"), b"x").unwrap();
        assert_eq!(renamed(&p).file_name().unwrap(), "report (restored 2).pdf");
        assert_eq!(
            renamed(&d.path().join(".bashrc")).file_name().unwrap(),
            ".bashrc (restored 1)"
        );
        assert!(is_leftover(".a.txt.obk-1a2b3c4d.part"));
        assert!(!is_leftover("a.part"));
    }
}
