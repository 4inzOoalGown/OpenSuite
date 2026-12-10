use crate::formats::{self, End, Kind, LOOKAHEAD, SIGNATURES};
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
}

pub fn name_for(off: u64, ext: &str) -> String {
    format!("{off:012x}.{ext}")
}

struct Run<'a> {
    file: &'a File,
    len: u64,
    dir: &'a Path,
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
        }
    }

    fn scan(&mut self) -> Result<()> {
        let opts = self.opts;
        let kinds = &opts.kinds;
        let finders: Vec<(Kind, Finder)> = SIGNATURES
            .iter()
            .filter(|(k, _)| kinds.contains(k))
            .map(|(k, s)| (*k, Finder::new(s)))
            .collect();
        let chunk = opts.chunk.max(64) as u64;
        let mut buf = vec![0u8; chunk as usize + LOOKAHEAD];
        let mut reader = Reader::new(self.file, self.len, self.cancel);
        let mut skip_to = 0u64;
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
            for (k, f) in &finders {
                cands.extend(
                    f.find_iter(&buf[..n])
                        .take_while(|&i| i < main)
                        .filter(|&i| formats::plausible(*k, &buf[i..n.min(i + LOOKAHEAD)]))
                        .map(|i| (i, *k)),
                );
            }
            cands.sort_unstable();
            for &(i, k) in &cands {
                let at = pos + i as u64;
                if at < skip_to {
                    continue;
                }
                let Some(found) = formats::carve(k, &mut reader, at, opts.cap(k))? else {
                    continue;
                };
                self.save(at, k, &found)?;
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

    fn save(&mut self, at: u64, k: Kind, f: &formats::Found) -> Result<()> {
        output::ensure_space(self.free, self.dir, f.len)?;
        let name = name_for(at, f.ext);
        self.p.copying = Some(at);
        self.emit(true);
        let base = self.p.written;
        let (cancel, file, dir) = (self.cancel, self.file, self.dir);
        let sha = {
            let mut tick = |n: u64| {
                self.p.written = base + n;
                self.emit(false);
            };
            output::copy_out(file, at, f.len, dir, &name, cancel, &mut tick)?
        };
        self.p.copying = None;
        self.files.push(Recovered {
            offset: at,
            length: f.len,
            kind: k,
            ext: f.ext.into(),
            status: if f.complete {
                Status::Complete
            } else {
                Status::Truncated
            },
            end: f.end,
            sha256: sha,
            file: name,
            integrity: Some(crate::integrity::carved(k, f.complete)),
        });
        Ok(())
    }
}

pub fn recover(
    source: &Path,
    output: &Path,
    opts: &Options,
    cancel: &AtomicBool,
    free: &FreeSpace,
    tick: &mut dyn FnMut(&Progress),
) -> Result<Report> {
    if opts.kinds.is_empty() {
        return Err(Error::Refused("choose at least one file type".into()));
    }
    let (file, info) = source::open(source)?;
    let out = output::check_output(output, Some(&info.path))?;
    output::ensure_space(free, &out, 0)?;
    let started = now_secs();
    let id = format!(
        "{}-{:09}",
        started,
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.subsec_nanos())
            .unwrap_or(0)
    );
    let dir = output::make_run_dir(&out, &stamp(started))?;
    let t0 = Instant::now();
    let mut run = Run {
        file: &file,
        len: info.size,
        dir: &dir,
        opts,
        cancel,
        free,
        tick,
        p: Progress {
            total: info.size,
            ..Progress::default()
        },
        t0,
        last: t0,
        files: Vec::new(),
    };
    let res = run.scan();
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
    let mut rep = Report {
        id,
        source: info.path.display().to_string(),
        source_size: info.size,
        output: dir.display().to_string(),
        started,
        finished: now_secs(),
        duration_ms: t0.elapsed().as_millis() as u64,
        scanned: run.p.scanned,
        outcome,
        error,
        kinds,
        caps,
        files: std::mem::take(&mut run.files),
    };
    if let Err(e) = manifest::write(&dir, &rep) {
        rep.outcome = Outcome::Failed;
        rep.error = Some(match rep.error.take() {
            Some(x) => format!("{x}; manifest not written: {e}"),
            None => format!("manifest not written: {e}"),
        });
    }
    run.p.done = true;
    run.files = rep.files.clone();
    run.emit(true);
    Ok(rep)
}
