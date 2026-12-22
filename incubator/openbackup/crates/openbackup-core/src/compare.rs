use crate::fsutil::{ensure_space, existing_dir, is_no_space, link_no_overwrite};
use crate::repo::Repo;
use crate::report::Progress;
use crate::scan::{file_size, scan, Series};
use crate::snapshot::Kind;
use crate::{random_id, stamp, Env, Error, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::Instant;

pub const MAX_ENTRIES: usize = 2_000_000;
pub const MAX_ROWS: usize = 50_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Change {
    Added,
    Removed,
    Changed,
    Renamed,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct State {
    #[serde(rename = "type")]
    pub kind: Kind,
    pub size: u64,
    pub mtime_ns: i64,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Row {
    pub change: Change,
    pub path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    pub old: Option<State>,
    pub new: Option<State>,
}

#[derive(Debug, Clone, Serialize, Default, PartialEq)]
pub struct Totals {
    pub added: u64,
    pub removed: u64,
    pub changed: u64,
    pub renamed: u64,
    pub unchanged: u64,
    pub attributes_only: u64,
    pub added_bytes: u64,
    pub removed_bytes: u64,
    pub dirs_added: u64,
    pub dirs_removed: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Side {
    pub id: String,
    pub time: i64,
    #[serde(flatten)]
    pub series: Series,
    pub files: u64,
    pub bytes: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Comparison {
    pub older: Side,
    pub newer: Side,
    pub totals: Totals,
    pub skipped: u64,
    pub rows: Vec<Row>,
    pub rows_total: usize,
}

struct Rec {
    kind: Kind,
    size: u64,
    mtime_ns: i64,
    mode: Option<u32>,
    target: Option<Box<str>>,
    hash: Option<[u8; 32]>,
}

impl Rec {
    fn state(&self) -> State {
        State {
            kind: self.kind,
            size: self.size,
            mtime_ns: self.mtime_ns,
        }
    }

    fn same_content(&self, o: &Rec) -> bool {
        self.kind == o.kind
            && match self.kind {
                Kind::Dir => true,
                Kind::Symlink => self.target == o.target,
                Kind::File => {
                    self.size == o.size
                        && match (&self.hash, &o.hash) {
                            (Some(a), Some(b)) => a == b,
                            _ => self.mtime_ns == o.mtime_ns,
                        }
                }
            }
    }

    fn content(&self) -> Option<[u8; 32]> {
        self.hash
            .filter(|_| self.kind == Kind::File && self.size > 0)
    }
}

type Tree = HashMap<Box<str>, Rec>;

struct Loaded {
    side: Side,
    tree: Tree,
    skipped: u64,
}

fn load(repo: &Repo, id: &str, max: usize, env: &mut Env, prog: &mut Progress) -> Result<Loaded> {
    let mut tree = Tree::new();
    let (mut files, mut bytes) = (0u64, 0u64);
    let s = scan(repo, id, env.cancel, |e| {
        if tree.len() >= max {
            return Err(Error::Refused(format!(
                "the snapshot has more than {max} entries; it is too large to compare"
            )));
        }
        let rec = Rec {
            kind: e.kind,
            size: e.size,
            mtime_ns: e.mtime_ns,
            mode: e.mode,
            target: e.target.map(|t| t.into()),
            hash: e.hash,
        };
        if rec.kind == Kind::File {
            files += 1;
            bytes = bytes.saturating_add(rec.size);
        }
        tree.entry(e.path.into()).or_insert(rec);
        Ok(())
    })?;
    prog.files_done += 1;
    prog.bytes_done += file_size(repo, id);
    (env.progress)(prog);
    Ok(Loaded {
        side: Side {
            id: id.to_string(),
            time: s.time,
            series: s.series,
            files,
            bytes,
        },
        tree,
        skipped: s.skipped,
    })
}

pub fn same_profile(a: &Series, b: &Series) -> bool {
    a.host == b.host
        && match (&a.profile, &b.profile) {
            (Some(x), Some(y)) => x == y,
            (None, None) => a.source == b.source,
            _ => false,
        }
}

fn diff(older: &Tree, newer: &Tree) -> (Vec<Row>, Totals) {
    let mut t = Totals::default();
    let mut rows = Vec::new();
    let (mut added, mut removed) = (Vec::new(), Vec::new());
    for (path, n) in newer {
        match older.get(path) {
            Some(o) if (o.kind == Kind::Dir) == (n.kind == Kind::Dir) => {
                if !o.same_content(n) {
                    t.changed += 1;
                    rows.push(Row {
                        change: Change::Changed,
                        path: path.to_string(),
                        from: None,
                        old: Some(o.state()),
                        new: Some(n.state()),
                    });
                } else if n.kind != Kind::Dir {
                    t.unchanged += 1;
                    if o.mtime_ns != n.mtime_ns || o.mode != n.mode {
                        t.attributes_only += 1;
                    }
                }
            }
            _ if n.kind == Kind::Dir => t.dirs_added += 1,
            _ => added.push((path, n)),
        }
    }
    for (path, o) in older {
        match newer.get(path) {
            Some(n) if (o.kind == Kind::Dir) == (n.kind == Kind::Dir) => {}
            _ if o.kind == Kind::Dir => t.dirs_removed += 1,
            _ => removed.push((path, o)),
        }
    }
    let mut seen: HashMap<[u8; 32], (u32, u32)> = removed
        .iter()
        .filter_map(|(_, r)| r.content())
        .map(|h| (h, (0, 0)))
        .collect();
    for r in older.values() {
        if let Some(c) = r.content().and_then(|h| seen.get_mut(&h)) {
            c.0 += 1;
        }
    }
    for r in newer.values() {
        if let Some(c) = r.content().and_then(|h| seen.get_mut(&h)) {
            c.1 += 1;
        }
    }
    let unique = |r: &Rec| r.content().filter(|h| seen.get(h) == Some(&(1, 1)));
    let mut gone: HashMap<[u8; 32], (&Box<str>, &Rec)> = HashMap::new();
    let mut left = Vec::new();
    for (path, r) in removed {
        match unique(r) {
            Some(h) => {
                gone.insert(h, (path, r));
            }
            None => left.push((path, r)),
        }
    }
    for (path, n) in added {
        let from = unique(n).and_then(|h| gone.remove(&h));
        if from.is_some() {
            t.renamed += 1;
        } else {
            t.added += 1;
            t.added_bytes = t.added_bytes.saturating_add(n.size);
        }
        rows.push(Row {
            change: if from.is_some() {
                Change::Renamed
            } else {
                Change::Added
            },
            path: path.to_string(),
            from: from.map(|(p, _)| p.to_string()),
            old: from.map(|(_, r)| r.state()),
            new: Some(n.state()),
        });
    }
    for (path, o) in left.into_iter().chain(gone.into_values()) {
        t.removed += 1;
        t.removed_bytes = t.removed_bytes.saturating_add(o.size);
        rows.push(Row {
            change: Change::Removed,
            path: path.to_string(),
            from: None,
            old: Some(o.state()),
            new: None,
        });
    }
    rows.sort_by_cached_key(|r| (r.path.to_lowercase(), r.path.clone()));
    (rows, t)
}

pub fn compare(repo: &Repo, a: &str, b: &str, env: &mut Env) -> Result<Comparison> {
    compare_limited(repo, a, b, MAX_ENTRIES, env)
}

pub fn compare_limited(
    repo: &Repo,
    a: &str,
    b: &str,
    max_entries: usize,
    env: &mut Env,
) -> Result<Comparison> {
    let (a, b) = (repo.resolve_snapshot(a)?, repo.resolve_snapshot(b)?);
    if a == b {
        return Err(Error::Refused("choose two different snapshots".into()));
    }
    let started = Instant::now();
    let mut prog = Progress {
        op: "compare".into(),
        phase: "snapshots".into(),
        files_total: 2,
        bytes_total: file_size(repo, &a) + file_size(repo, &b),
        ..Default::default()
    };
    (env.progress)(&prog);
    let mut older = load(repo, &a, max_entries, env, &mut prog)?;
    if env.cancel.load(Ordering::Relaxed) {
        return Err(Error::Cancelled);
    }
    let mut newer = load(repo, &b, max_entries, env, &mut prog)?;
    if !same_profile(&older.side.series, &newer.side.series) {
        return Err(Error::Refused(
            "the two snapshots belong to different profiles or computers".into(),
        ));
    }
    if (older.side.time, &older.side.id) > (newer.side.time, &newer.side.id) {
        std::mem::swap(&mut older, &mut newer);
    }
    let (rows, totals) = diff(&older.tree, &newer.tree);
    prog.done = true;
    prog.phase = "done".into();
    prog.elapsed_ms = started.elapsed().as_millis() as i64;
    (env.progress)(&prog);
    Ok(Comparison {
        older: older.side,
        newer: newer.side,
        totals,
        skipped: older.skipped + newer.skipped,
        rows_total: rows.len(),
        rows,
    })
}

#[derive(Debug, Default)]
pub struct Filter {
    pub change: Option<Change>,
    pub text: String,
}

impl Filter {
    pub fn keeps(&self, r: &Row) -> bool {
        let q = self.text.trim().to_lowercase();
        self.change.is_none_or(|c| c == r.change)
            && (q.is_empty()
                || r.path.to_lowercase().contains(&q)
                || r.from
                    .as_ref()
                    .is_some_and(|f| f.to_lowercase().contains(&q)))
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Exported {
    pub path: String,
    pub rows: u64,
}

fn cell(s: &str, sep: char) -> String {
    let guard = if s.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        "'"
    } else {
        ""
    };
    if s.contains([sep, '"', '\n', '\r']) {
        format!("\"{guard}{}\"", s.replace('"', "\"\""))
    } else {
        format!("{guard}{s}")
    }
}

fn line(r: &Row, de: bool, sep: char) -> String {
    let change = match (r.change, de) {
        (Change::Added, false) => "added",
        (Change::Removed, false) => "removed",
        (Change::Changed, false) => "changed",
        (Change::Renamed, false) => "renamed or moved",
        (Change::Added, true) => "neu",
        (Change::Removed, true) => "entfernt",
        (Change::Changed, true) => "geändert",
        (Change::Renamed, true) => "umbenannt oder verschoben",
    };
    let size = |s: &Option<State>| s.as_ref().map(|s| s.size.to_string()).unwrap_or_default();
    let time = |s: &Option<State>| {
        s.as_ref()
            .map(|s| stamp(s.mtime_ns.div_euclid(1_000_000)))
            .unwrap_or_default()
    };
    [
        change.to_string(),
        cell(&r.path, sep),
        cell(r.from.as_deref().unwrap_or(""), sep),
        size(&r.old),
        size(&r.new),
        time(&r.old),
        time(&r.new),
    ]
    .join(&sep.to_string())
}

fn free_name(dir: &Path, c: &Comparison, n: u32) -> PathBuf {
    let base = format!("openbackup-{}-{}", &c.older.id[..8], &c.newer.id[..8]);
    dir.join(match n {
        1 => format!("{base}.csv"),
        n => format!("{base} ({n}).csv"),
    })
}

pub fn export_csv(
    repo: &Repo,
    c: &Comparison,
    filter: &Filter,
    dir: &Path,
    de: bool,
    env: &mut Env,
) -> Result<Exported> {
    refuse_encrypted(repo)?;
    let dir = existing_dir(dir, "target")?;
    if dir.starts_with(&repo.root) {
        return Err(Error::Refused(
            "the target folder is inside the repository".into(),
        ));
    }
    ensure_space(env.free, &dir, c.rows.len() as u64 * 256)?;
    let sep = if de { ';' } else { ',' };
    let head = if de {
        "Änderung;Pfad;Früherer Pfad;Grösse vorher (Bytes);Grösse nachher (Bytes);Geändert vorher;Geändert nachher"
    } else {
        "Change,Path,Previous path,Old size (bytes),New size (bytes),Old modified time,New modified time"
    };
    let part = dir.join(format!(".openbackup-{}.csv.part", random_id(4)));
    let err = |e: io::Error| {
        if is_no_space(&e) {
            Error::NoSpace {
                needed: 0,
                available: 0,
            }
        } else {
            Error::Io(format!("{}: {e}", dir.display()))
        }
    };
    let res = (|| {
        let f = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&part)
            .map_err(err)?;
        let mut w = BufWriter::new(f);
        write!(w, "\u{feff}{head}\r\n").map_err(err)?;
        let mut rows = 0;
        for r in c.rows.iter().filter(|r| filter.keeps(r)) {
            if env.cancel.load(Ordering::Relaxed) {
                return Err(Error::Cancelled);
            }
            write!(w, "{}\r\n", line(r, de, sep)).map_err(err)?;
            rows += 1;
        }
        let f = w.into_inner().map_err(|e| err(e.into_error()))?;
        f.sync_all().map_err(err)?;
        drop(f);
        for n in 1..1000 {
            let p = free_name(&dir, c, n);
            match link_no_overwrite(&part, &p) {
                Ok(()) => {
                    return Ok(Exported {
                        path: p.display().to_string(),
                        rows,
                    })
                }
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(err(e)),
            }
        }
        Err(Error::Refused(
            "the folder already contains many exports of this comparison".into(),
        ))
    })();
    if res.is_err() {
        let _ = fs::remove_file(&part);
    }
    res
}

pub fn refuse_encrypted(repo: &Repo) -> Result<()> {
    if repo.keys.encrypted() {
        return Err(Error::Refused(
            "the repository is encrypted; its file names are not written to an unencrypted file"
                .into(),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cells_are_quoted_and_formulas_are_disarmed() {
        assert_eq!(cell("a b.txt", ','), "a b.txt");
        assert_eq!(cell("a,b", ','), "\"a,b\"");
        assert_eq!(cell("a,b", ';'), "a,b");
        assert_eq!(cell("a\"b\n", ';'), "\"a\"\"b\n\"");
        assert_eq!(cell("=1+2", ';'), "'=1+2");
        assert_eq!(cell("@x;y", ';'), "\"'@x;y\"");
    }
}
