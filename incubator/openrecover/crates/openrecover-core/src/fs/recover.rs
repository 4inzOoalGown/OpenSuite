use super::{
    open_partition, scan_partition, segments, Confidence, Entry, FsProgress, FsType, Layout, Note,
    Overwrite, Run,
};
use crate::carve::Outcome;
use crate::integrity::{self, FormatCheck, Integrity};
use crate::manifest::Selection;
use crate::output::{self, write_new, FreeSpace};
use crate::{now_secs, source, stamp, Error, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

pub const MODE: &str = "filesystem";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FsRecovered {
    pub id: u64,
    pub name: String,
    pub path: Option<String>,
    pub size: u64,
    pub method: String,
    pub layout: Layout,
    pub confidence: Confidence,
    pub overwritten: Overwrite,
    pub clusters: u64,
    pub allocated: u64,
    pub notes: Vec<Note>,
    pub runs: Vec<Run>,
    pub sha256: Option<String>,
    pub file: Option<String>,
    pub error: Option<String>,
    #[serde(default)]
    pub live: bool,
    #[serde(default)]
    pub integrity: Option<Integrity>,
    #[serde(default)]
    pub format: Option<FormatCheck>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FsReport {
    pub id: String,
    pub mode: String,
    pub source: String,
    pub source_size: u64,
    pub output: String,
    pub partition: u32,
    pub fs: FsType,
    pub started: u64,
    pub finished: u64,
    pub duration_ms: u64,
    pub outcome: Outcome,
    pub error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selection: Option<Selection>,
    pub files: Vec<FsRecovered>,
}

impl FsReport {
    pub fn written(&self) -> usize {
        self.files.iter().filter(|f| f.sha256.is_some()).count()
    }
}

pub fn clean_component(s: &str) -> String {
    let mut out: String = s
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') {
                '_'
            } else {
                c
            }
        })
        .collect();
    while out.ends_with(['.', ' ']) {
        out.pop();
    }
    if out.is_empty() || out == "." || out == ".." {
        out = "_".into();
    }
    let stem = out.split('.').next().unwrap_or("").to_ascii_uppercase();
    let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.as_bytes()[3].is_ascii_digit());
    if reserved {
        out.insert(0, '_');
    }
    out
}

pub fn type_folder(name: &str) -> String {
    match name.rsplit_once('.') {
        Some((stem, x))
            if !stem.is_empty()
                && (1..=10).contains(&x.len())
                && x.bytes().all(|b| b.is_ascii_alphanumeric()) =>
        {
            clean_component(&x.to_ascii_lowercase())
        }
        _ => "_other".into(),
    }
}

pub fn relative_name(partition: u32, e: &Entry) -> String {
    let mut parts = vec![format!("partition-{partition}")];
    match &e.path {
        Some(p) => parts.extend(p.split('/').filter(|s| !s.is_empty()).map(clean_component)),
        None => {
            parts.push("_path_unknown".into());
            parts.push(clean_component(&e.name));
        }
    }
    parts.join("/")
}

fn with_id(rel: &str, id: u64) -> String {
    let (dir, file) = rel.rsplit_once('/').unwrap_or(("", rel));
    let named = match file.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => format!("{stem} (#{id}).{ext}"),
        _ => format!("{file} (#{id})"),
    };
    if dir.is_empty() {
        named
    } else {
        format!("{dir}/{named}")
    }
}

fn record(e: &Entry) -> FsRecovered {
    FsRecovered {
        id: e.id,
        name: e.name.clone(),
        path: e.path.clone(),
        size: e.size,
        method: MODE.into(),
        layout: e.layout,
        confidence: e.confidence,
        overwritten: e.overwritten,
        clusters: e.clusters,
        allocated: e.allocated,
        notes: e.notes.clone(),
        runs: e.runs.clone(),
        sha256: None,
        file: None,
        error: None,
        live: e.live,
        integrity: None,
        format: None,
    }
}

pub fn id<T: Serialize>(v: &T) -> String {
    serde_json::to_value(v)
        .ok()
        .and_then(|v| v.as_str().map(String::from))
        .unwrap_or_default()
}

pub fn csv(r: &FsReport) -> String {
    let q = |s: &str| format!("\"{}\"", s.replace('"', "\"\""));
    let mut s = String::from("id,path,size,method,layout,confidence,overwritten,clusters,allocated_clusters,runs,notes,sha256,file,error,integrity,format,live\n");
    for f in &r.files {
        s.push_str(&format!(
            "{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}\n",
            f.id,
            q(&f.path.clone().unwrap_or_else(|| format!("?/{}", f.name))),
            f.size,
            f.method,
            id(&f.layout),
            id(&f.confidence),
            id(&f.overwritten),
            f.clusters,
            f.allocated,
            f.runs.len(),
            q(&f.notes.iter().map(id).collect::<Vec<_>>().join(" ")),
            f.sha256.clone().unwrap_or_default(),
            q(&f.file.clone().unwrap_or_default()),
            q(&f.error.clone().unwrap_or_default()),
            f.integrity.map(|i| i.id()).unwrap_or(""),
            f.format
                .map(|c| format!(
                    "{}{}",
                    c.kind.id(),
                    if c.complete { "" } else { " (broken)" }
                ))
                .unwrap_or_default(),
            f.live,
        ));
    }
    s
}

#[allow(clippy::too_many_arguments)]
pub fn fs_recover(
    src: &Path,
    output_dir: &Path,
    partition: u32,
    ids: &[u64],
    cancel: &AtomicBool,
    free: &FreeSpace,
    tick: &mut dyn FnMut(&FsProgress),
) -> Result<FsReport> {
    fs_recover_selected(src, output_dir, partition, ids, false, cancel, free, tick)
}

#[allow(clippy::too_many_arguments)]
pub fn fs_recover_selected(
    src: &Path,
    output_dir: &Path,
    partition: u32,
    ids: &[u64],
    by_type: bool,
    cancel: &AtomicBool,
    free: &FreeSpace,
    tick: &mut dyn FnMut(&FsProgress),
) -> Result<FsReport> {
    if ids.is_empty() {
        return Err(Error::Refused("choose at least one deleted file".into()));
    }
    let (file, info) = source::open(src)?;
    let out = output::check_output(output_dir, Some(&info.path))?;
    output::ensure_space(free, &out, 0)?;
    let (disk, p) = open_partition(&file, &info, partition, cancel)?;
    let started = now_secs();
    let t0 = Instant::now();
    let vol = scan_partition(&disk, &p, tick)?;
    let id = format!(
        "{}-{:09}",
        started,
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.subsec_nanos())
            .unwrap_or(0)
    );
    let dir = output::make_run_dir(&out, &stamp(started))?;
    let vol_end = p.start + p.length;
    let mut files = Vec::new();
    let mut used = HashSet::new();
    let mut fatal = None;
    let mut seen = HashSet::new();
    for (n, &want) in ids.iter().enumerate() {
        if !seen.insert(want) {
            continue;
        }
        tick(&FsProgress {
            stage: "copy".into(),
            partition,
            done: n as u64,
            total: ids.len() as u64,
            found: files.len(),
        });
        let Some(e) = vol.entries.iter().find(|e| e.id == want) else {
            files.push(FsRecovered {
                id: want,
                name: String::new(),
                path: None,
                size: 0,
                method: MODE.into(),
                layout: Layout::Unreadable,
                confidence: Confidence::Low,
                overwritten: Overwrite::None,
                clusters: 0,
                allocated: 0,
                notes: vec![],
                runs: vec![],
                sha256: None,
                file: None,
                error: Some(format!(
                    "entry {want} is not an entry of partition {partition}"
                )),
                live: false,
                integrity: None,
                format: None,
            });
            continue;
        };
        let mut r = record(e);
        if e.dir {
            r.error = Some("folders are not copied; select the files inside".into());
            files.push(r);
            continue;
        }
        if !e.recoverable {
            r.error = Some("the content cannot be read from the file system metadata".into());
            files.push(r);
            continue;
        }
        let segs = match segments(e, vol_end) {
            Ok(s) => s,
            Err(x) => {
                r.error = Some(x.to_string());
                files.push(r);
                continue;
            }
        };
        if let Err(x) = output::ensure_space(free, &dir, e.size) {
            fatal = Some(x);
            break;
        }
        let mut rel = relative_name(partition, e);
        if by_type {
            let top = format!("partition-{partition}/");
            rel = rel.replacen(&top, &format!("{top}{}/", type_folder(&e.name)), 1);
        }
        if used.contains(&rel.to_lowercase()) || dir.join(&rel).exists() {
            rel = with_id(&rel, e.id);
        }
        used.insert(rel.to_lowercase());
        match output::copy_segments(&file, &segs, &dir, &rel, cancel, &mut |_| {}) {
            Ok(sha) => {
                let check = integrity::check_file(&dir.join(&rel), cancel)
                    .ok()
                    .flatten();
                r.integrity = Some(integrity::fs_file(e, check.as_ref()));
                r.format = check;
                r.sha256 = Some(sha);
                r.file = Some(rel);
            }
            Err(x @ (Error::Cancelled | Error::NoSpace { .. })) => {
                fatal = Some(x);
                break;
            }
            Err(x) => r.error = Some(x.to_string()),
        }
        files.push(r);
    }
    let (outcome, error) = match fatal {
        None => (Outcome::Completed, None),
        Some(Error::Cancelled) => (Outcome::Cancelled, None),
        Some(e @ Error::NoSpace { .. }) => (Outcome::NoSpace, Some(e.to_string())),
        Some(e) => (Outcome::Failed, Some(e.to_string())),
    };
    let mut seen = HashSet::new();
    let chosen: Vec<u64> = ids.iter().copied().filter(|i| seen.insert(*i)).collect();
    let bytes = vol
        .entries
        .iter()
        .filter(|e| seen.contains(&e.id))
        .fold(0u64, |a, e| a.saturating_add(e.size));
    let mut rep = FsReport {
        id,
        mode: MODE.into(),
        source: info.path.display().to_string(),
        source_size: info.size,
        output: dir.display().to_string(),
        partition,
        fs: vol.fs,
        started,
        finished: now_secs(),
        duration_ms: t0.elapsed().as_millis() as u64,
        outcome,
        error,
        selection: Some(Selection {
            by_type,
            files: chosen.len(),
            bytes,
            items: vec![],
            ids: chosen,
        }),
        files,
    };
    let manifest = serde_json::to_vec_pretty(&rep).map_err(|e| Error::Io(e.to_string()));
    let res = manifest.and_then(|m| {
        write_new(&dir, crate::manifest::JSON, &m)?;
        write_new(&dir, crate::manifest::CSV, csv(&rep).as_bytes())
    });
    if let Err(e) = res {
        rep.outcome = Outcome::Failed;
        rep.error = Some(format!("manifest not written: {e}"));
    }
    tick(&FsProgress {
        stage: "done".into(),
        partition,
        done: ids.len() as u64,
        total: ids.len() as u64,
        found: rep.files.len(),
    });
    Ok(rep)
}
