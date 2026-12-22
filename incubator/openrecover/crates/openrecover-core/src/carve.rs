use crate::formats::{self, End, Kind, LOOKAHEAD, SIGNATURES};
use crate::manifest::{Item, Selection};
use crate::output::{self, FreeSpace};
use crate::source::{self, read_full_at, Reader};
use crate::{manifest, now_secs, stamp, Error, Result};
use memchr::memmem::Finder;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs::File;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

pub const DEFAULT_CHUNK: usize = 8 << 20;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Options {
    pub kinds: Vec<Kind>,
    pub caps: BTreeMap<Kind, u64>,
    pub chunk: usize,
    pub tick_ms: u64,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            kinds: Kind::ALL.to_vec(),
            caps: BTreeMap::new(),
            chunk: DEFAULT_CHUNK,
            tick_ms: 100,
        }
    }
}

impl Options {
    pub fn cap(&self, k: Kind) -> u64 {
        self.caps
            .get(&k)
            .copied()
            .filter(|&c| c > 0)
            .unwrap_or(k.default_cap())
    }

    fn wants(&self, sig: Kind) -> bool {
        sig.family().iter().any(|k| self.kinds.contains(k))
    }
}

fn carve_at(r: &mut Reader, sig: Kind, at: u64, opts: &Options) -> Result<Option<formats::Found>> {
    let wanted = sig.family().iter().filter(|k| opts.kinds.contains(k));
    let Some(cap) = wanted.map(|k| opts.cap(*k)).max() else {
        return Ok(None);
    };
    let Some(mut f) = formats::carve(sig, r, at, cap)? else {
        return Ok(None);
    };
    let own = opts.cap(f.kind);
    if f.len > own && opts.kinds.contains(&f.kind) {
        f.len = own;
        f.end = End::MaxSize;
        f.complete = false;
        f.skip = false;
    }
    Ok(Some(f))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Complete,
    Truncated,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Completed,
    Cancelled,
    NoSpace,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Recovered {
    pub offset: u64,
    pub length: u64,
    #[serde(rename = "type")]
    pub kind: Kind,
    pub ext: String,
    pub status: Status,
    pub end: End,
    pub sha256: String,
    pub file: String,
    #[serde(default)]
    pub integrity: Option<crate::Integrity>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Report {
    pub id: String,
    pub source: String,
    pub source_size: u64,
    pub output: String,
    pub started: u64,
    pub finished: u64,
    pub duration_ms: u64,
    pub scanned: u64,
    pub outcome: Outcome,
    pub error: Option<String>,
    pub kinds: Vec<Kind>,
    pub caps: BTreeMap<Kind, u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selection: Option<Selection>,
    pub files: Vec<Recovered>,
}

impl Report {
    pub fn complete(&self) -> usize {
        self.files
            .iter()
            .filter(|f| f.status == Status::Complete)
            .count()
    }
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Progress {
    pub scanned: u64,
    pub total: u64,
    pub found: usize,
    pub written: u64,
    pub elapsed_ms: u64,
    pub copying: Option<u64>,
    pub done: bool,
    // files found since the last report
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub fresh: Vec<Recovered>,
}

pub fn name_for(off: u64, ext: &str) -> String {
    format!("{off:012x}.{ext}")
}

struct Run<'a> {
    file: &'a File,
    len: u64,
    // None: only list
    dir: Option<&'a Path>,
    by_type: bool,
    opts: &'a Options,
    cancel: &'a AtomicBool,
    free: &'a FreeSpace,
    tick: &'a mut dyn FnMut(&Progress),
    p: Progress,
    t0: Instant,
    last: Instant,
    files: Vec<Recovered>,
}

impl Run<'_> {
    fn emit(&mut self, force: bool) {
        if force || self.last.elapsed() >= Duration::from_millis(self.opts.tick_ms) {
            self.p.elapsed_ms = self.t0.elapsed().as_millis() as u64;
            self.p.found = self.files.len();
            self.last = Instant::now();
            (self.tick)(&self.p);
            self.p.fresh.clear();
        }
    }

    fn scan(&mut self) -> Result<()> {
        let opts = self.opts;
        let finders: Vec<(Kind, usize, Finder)> = SIGNATURES
            .iter()
            .filter(|(k, _, _)| opts.wants(*k))
            .map(|(k, at, s)| (*k, *at, Finder::new(s)))
            .collect();
        let chunk = opts.chunk.max(64) as u64;
        let mut buf = vec![0u8; chunk as usize + LOOKAHEAD];
        let mut reader = Reader::new(self.file, self.len, self.cancel);
        let mut skip_to = 0u64;
        // inside a complete file of a type that was not chosen
        let mut unwanted: Option<(Kind, u64)> = None;
        let mut pos = 0u64;
        let mut cands: Vec<(usize, Kind)> = Vec::new();
        while pos < self.len {
            if self.cancel.load(Ordering::Relaxed) {
                return Err(Error::Cancelled);
            }
            let want = (chunk + LOOKAHEAD as u64).min(self.len - pos) as usize;
            let n = read_full_at(self.file, &mut buf[..want], pos)?;
            let main = (chunk.min(self.len - pos) as usize).min(n);
            cands.clear();
            for (k, at, f) in &finders {
                cands.extend(
                    f.find_iter(&buf[..n])
                        .filter_map(|i| i.checked_sub(*at))
                        .take_while(|&i| i < main)
                        .filter(|&i| formats::plausible(*k, &buf[i..n.min(i + LOOKAHEAD)]))
                        .map(|i| (i, *k)),
                );
            }
            cands.sort_unstable();
            for &(i, k) in &cands {
                let at = pos + i as u64;
                if at < skip_to || unwanted.is_some_and(|(s, to)| s == k && at < to) {
                    continue;
                }
                let Some(found) = carve_at(&mut reader, k, at, opts)? else {
                    continue;
                };
                if !opts.kinds.contains(&found.kind) {
                    if found.skip {
                        unwanted = Some((k, at + found.len));
                    }
                    continue;
                }
                self.save(at, &found)?;
                if found.skip {
                    skip_to = at + found.len;
                }
            }
            pos += chunk;
            self.p.scanned = pos.min(self.len);
            self.emit(false);
        }
        Ok(())
    }

    fn save(&mut self, at: u64, f: &formats::Found) -> Result<()> {
        let mut item = Recovered {
            offset: at,
            length: f.len,
            kind: f.kind,
            ext: f.ext.into(),
            status: if f.complete {
                Status::Complete
            } else {
                Status::Truncated
            },
            end: f.end,
            sha256: String::new(),
            file: String::new(),
            integrity: Some(crate::integrity::carved(f.kind, f.complete)),
            error: None,
        };
        if let Some(dir) = self.dir {
            output::ensure_space(self.free, dir, f.len)?;
            item.file = name_for(at, f.ext);
            if self.by_type {
                item.file = format!("{}/{}", f.ext, item.file);
            }
            self.p.copying = Some(at);
            self.emit(true);
            let base = self.p.written;
            let (cancel, file) = (self.cancel, self.file);
            let mut tick = |n: u64| {
                self.p.written = base + n;
                self.emit(false);
            };
            item.sha256 = output::copy_out(file, at, f.len, dir, &item.file, cancel, &mut tick)?;
            self.p.copying = None;
        }
        self.add(item);
        Ok(())
    }

    fn add(&mut self, item: Recovered) {
        self.p.fresh.push(item.clone());
        self.files.push(item);
        self.emit(false);
    }

    fn selected(&mut self, items: &[Item]) -> Result<()> {
        let mut reader = Reader::new(self.file, self.len, self.cancel);
        for x in items {
            if self.cancel.load(Ordering::Relaxed) {
                return Err(Error::Cancelled);
            }
            let sig = match reader.get(x.offset, LOOKAHEAD.min((self.len - x.offset) as usize))? {
                Some(h) => formats::identify(h),
                None => None,
            };
            let found = match sig {
                Some(k) => carve_at(&mut reader, k, x.offset, self.opts)?,
                None => None,
            };
            match found {
                Some(f)
                    if f.kind == x.kind
                        && f.len == x.length
                        && self.opts.kinds.contains(&f.kind) =>
                {
                    self.save(x.offset, &f)?
                }
                _ => self.add(Recovered {
                    offset: x.offset,
                    length: x.length,
                    kind: x.kind,
                    ext: String::new(),
                    status: Status::Truncated,
                    end: End::InvalidData,
                    sha256: String::new(),
                    file: String::new(),
                    integrity: None,
                    error: Some(NOT_AS_SCANNED.into()),
                }),
            }
            self.p.scanned = self.p.written;
        }
        Ok(())
    }
}

pub const NOT_AS_SCANNED: &str = "the image no longer holds this file as it was found; scan again";

enum Job<'a> {
    All,
    List,
    Selected { items: &'a [Item], by_type: bool },
}

pub fn recover(
    source: &Path,
    output: &Path,
    opts: &Options,
    cancel: &AtomicBool,
    free: &FreeSpace,
    tick: &mut dyn FnMut(&Progress),
) -> Result<Report> {
    run(source, Some(output), opts, Job::All, cancel, free, tick)
}

pub fn scan(
    source: &Path,
    opts: &Options,
    cancel: &AtomicBool,
    tick: &mut dyn FnMut(&Progress),
) -> Result<Report> {
    run(source, None, opts, Job::List, cancel, &|_| Ok(0), tick)
}

#[allow(clippy::too_many_arguments)]
pub fn recover_selected(
    source: &Path,
    output: &Path,
    opts: &Options,
    items: &[Item],
    by_type: bool,
    cancel: &AtomicBool,
    free: &FreeSpace,
    tick: &mut dyn FnMut(&Progress),
) -> Result<Report> {
    if items.is_empty() {
        return Err(Error::Refused("choose at least one found file".into()));
    }
    let job = Job::Selected { items, by_type };
    run(source, Some(output), opts, job, cancel, free, tick)
}

fn run(
    source: &Path,
    output: Option<&Path>,
    opts: &Options,
    job: Job,
    cancel: &AtomicBool,
    free: &FreeSpace,
    tick: &mut dyn FnMut(&Progress),
) -> Result<Report> {
    if opts.kinds.is_empty() {
        return Err(Error::Refused("choose at least one file type".into()));
    }
    let (file, info) = source::open(source)?;
    let mut selection = None;
    let mut total = info.size;
    if let Job::Selected { items, by_type } = &job {
        let mut list = items.to_vec();
        list.sort_by_key(|x| (x.offset, x.kind));
        list.dedup_by_key(|x| (x.offset, x.kind));
        if list.iter().any(|x| x.offset >= info.size) {
            return Err(Error::Refused(NOT_AS_SCANNED.into()));
        }
        total = list.iter().fold(0, |a: u64, x| a.saturating_add(x.length));
        selection = Some(Selection {
            by_type: *by_type,
            files: list.len(),
            bytes: total,
            items: list,
            ids: vec![],
        });
    }
    let out = match output {
        Some(o) => Some(output::check_output(o, Some(&info.path))?),
        None => None,
    };
    if let Some(out) = &out {
        output::ensure_space(free, out, if selection.is_some() { total } else { 0 })?;
    }
    let started = now_secs();
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(0);
    let dir = match &out {
        Some(out) => Some(output::make_run_dir(out, &stamp(started))?),
        None => None,
    };
    let t0 = Instant::now();
    let mut run = Run {
        file: &file,
        len: info.size,
        dir: dir.as_deref(),
        by_type: selection.as_ref().is_some_and(|s| s.by_type),
        opts,
        cancel,
        free,
        tick,
        p: Progress {
            total,
            ..Progress::default()
        },
        t0,
        last: t0,
        files: Vec::new(),
    };
    let res = match &selection {
        Some(s) => run.selected(&s.items),
        None => run.scan(),
    };
    run.p.copying = None;
    let (outcome, error) = match res {
        Ok(()) => (Outcome::Completed, None),
        Err(Error::Cancelled) => (Outcome::Cancelled, None),
        Err(e @ Error::NoSpace { .. }) => (Outcome::NoSpace, Some(e.to_string())),
        Err(e) => (Outcome::Failed, Some(e.to_string())),
    };
    let mut kinds = opts.kinds.clone();
    kinds.sort();
    kinds.dedup();
    let caps = kinds.iter().map(|&k| (k, opts.cap(k))).collect();
    let shown = |p: &Path| p.display().to_string();
    let mut rep = Report {
        id: match &dir {
            Some(_) => format!("{started}-{nanos:09}"),
            None => String::new(),
        },
        source: shown(&info.path),
        source_size: info.size,
        output: dir.as_deref().map(shown).unwrap_or_default(),
        started,
        finished: now_secs(),
        duration_ms: t0.elapsed().as_millis() as u64,
        scanned: run.p.scanned,
        outcome,
        error,
        kinds,
        caps,
        selection,
        files: std::mem::take(&mut run.files),
    };
    if let Some(Err(e)) = dir.as_deref().map(|d| manifest::write(d, &rep)) {
        rep.outcome = Outcome::Failed;
        rep.error = Some(match rep.error.take() {
            Some(x) => format!("{x}; manifest not written: {e}"),
            None => format!("manifest not written: {e}"),
        });
    }
    run.p.done = true;
    run.p.found = rep.files.len();
    run.p.elapsed_ms = t0.elapsed().as_millis() as u64;
    (run.tick)(&run.p);
    Ok(rep)
}
