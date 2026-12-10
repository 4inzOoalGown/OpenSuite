use crate::carve::Outcome;
use crate::output::{self, FreeSpace};
use crate::source::{self, is_device_path, read_full_at};
use crate::{now_secs, Error, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

pub const CHUNK: usize = 1 << 20;
pub const SECTOR: usize = 512;
pub const DEVICES_DISABLED: &str = "Imaging physical devices is disabled: reading a physical disk safely (device identity, exclusive read-only access, removal and error handling) has not been verified yet. Use a separate imaging tool such as ddrescue for physical disks and open the resulting image file";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Identity {
    pub path: String,
    pub size: u64,
    pub device: Option<u64>,
    pub inode: Option<u64>,
    pub modified: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BadRange {
    pub offset: u64,
    pub length: u64,
    pub error: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Sidecar {
    pub source: Identity,
    pub destination: String,
    pub chunk: usize,
    pub copied: u64,
    pub bad: Vec<BadRange>,
    pub started: u64,
    pub updated: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImagingReport {
    pub mode: String,
    pub source: Identity,
    pub destination: String,
    pub size: u64,
    pub copied: u64,
    pub sha256: Option<String>,
    pub verified: Option<bool>,
    pub source_unchanged: Option<bool>,
    pub bad: Vec<BadRange>,
    pub bad_bytes: u64,
    pub resumed_from: Option<u64>,
    pub outcome: Outcome,
    pub error: Option<String>,
    pub started: u64,
    pub finished: u64,
    pub duration_ms: u64,
    pub part: Option<String>,
    pub log: Option<String>,
    pub report: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct ImagingProgress {
    pub copied: u64,
    pub total: u64,
    pub bad: usize,
    pub elapsed_ms: u64,
    pub done: bool,
}

pub trait ReadAt {
    fn read_at(&self, buf: &mut [u8], off: u64) -> io::Result<usize>;
}

impl ReadAt for File {
    fn read_at(&self, buf: &mut [u8], off: u64) -> io::Result<usize> {
        read_full_at(self, buf, off)
    }
}

pub fn part_path(dest: &Path) -> PathBuf {
    let mut s = dest.as_os_str().to_owned();
    s.push(".part");
    PathBuf::from(s)
}

pub fn log_path(dest: &Path) -> PathBuf {
    let mut s = dest.as_os_str().to_owned();
    s.push(".part.json");
    PathBuf::from(s)
}

fn sibling(dest: &Path, ext: &str) -> PathBuf {
    let mut s = dest.as_os_str().to_owned();
    s.push(ext);
    PathBuf::from(s)
}

pub fn identity(path: &Path, f: &File) -> Result<Identity> {
    let m = f.metadata()?;
    #[cfg(unix)]
    let (device, inode) = {
        use std::os::unix::fs::MetadataExt;
        (Some(m.dev()), Some(m.ino()))
    };
    #[cfg(not(unix))]
    let (device, inode) = (None, None);
    let modified = m
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64);
    Ok(Identity {
        path: path.display().to_string(),
        size: m.len(),
        device,
        inode,
        modified,
    })
}

fn refuse(s: impl Into<String>) -> Error {
    Error::Refused(s.into())
}

pub fn open_source(p: &Path) -> Result<(File, Identity)> {
    if is_device_path(p) {
        return Err(refuse(format!("{}: {DEVICES_DISABLED}.", p.display())));
    }
    let (f, info) = source::open(p).map_err(|e| match e {
        Error::Refused(s) if s.contains("raw device") => {
            refuse(format!("{}: {DEVICES_DISABLED}.", p.display()))
        }
        e => e,
    })?;
    let id = identity(&info.path, &f)?;
    Ok((f, id))
}

fn same_file(a: &Path, id: &Identity) -> bool {
    let Ok(m) = fs::metadata(a) else {
        return false;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if Some(m.dev()) == id.device && Some(m.ino()) == id.inode {
            return true;
        }
    }
    let _ = m;
    fs::canonicalize(a).is_ok_and(|c| c.display().to_string() == id.path)
}

pub fn check_destination(dest: &Path, src: &Identity, resume: bool) -> Result<PathBuf> {
    if dest.as_os_str().is_empty() {
        return Err(refuse("choose a destination file for the image"));
    }
    if is_device_path(dest) {
        return Err(refuse(format!(
            "{} is a device path; the image is only written to a regular file",
            dest.display()
        )));
    }
    let name = dest
        .file_name()
        .ok_or_else(|| refuse("the destination must be a file name"))?;
    let parent = match dest.parent() {
        Some(p) if !p.as_os_str().is_empty() => p.to_path_buf(),
        _ => PathBuf::from("."),
    };
    let dir = fs::canonicalize(&parent).map_err(|_| {
        refuse(format!(
            "the destination folder {} does not exist",
            parent.display()
        ))
    })?;
    if !fs::metadata(&dir)?.is_dir() {
        return Err(refuse(format!("{} is not a folder", parent.display())));
    }
    let dest = dir.join(name);
    if dest.display().to_string() == src.path || same_file(&dest, src) {
        return Err(refuse(
            "the destination is the source itself; the source is never written",
        ));
    }
    for p in [part_path(&dest), log_path(&dest)] {
        if same_file(&p, src) {
            return Err(refuse(
                "the destination is the source itself; the source is never written",
            ));
        }
    }
    for p in [
        dest.clone(),
        sibling(&dest, ".sha256"),
        sibling(&dest, ".imaging.json"),
    ] {
        if fs::symlink_metadata(&p).is_ok() {
            return Err(refuse(format!(
                "{} already exists; OpenRecover never overwrites files",
                p.display()
            )));
        }
    }
    let part = fs::symlink_metadata(part_path(&dest)).is_ok();
    let log = fs::symlink_metadata(log_path(&dest)).is_ok();
    if !resume && (part || log) {
        return Err(refuse(format!(
            "an interrupted image {} exists; resume it or choose another name",
            part_path(&dest).display()
        )));
    }
    if resume && !(part && log) {
        return Err(refuse(format!(
            "nothing to resume: {} or its log is missing",
            part_path(&dest).display()
        )));
    }
    if fs::metadata(&dir)?.permissions().readonly() {
        return Err(refuse(format!(
            "the destination folder {} is not writable",
            dir.display()
        )));
    }
    Ok(dest)
}

pub fn read_log(dest: &Path) -> Result<Sidecar> {
    let p = log_path(dest);
    let b = fs::read(&p).map_err(|e| Error::Io(format!("cannot read {}: {e}", p.display())))?;
    serde_json::from_slice(&b).map_err(|e| Error::Io(format!("{}: {e}", p.display())))
}

fn write_log(dest: &Path, s: &Sidecar) -> Result<()> {
    let p = log_path(dest);
    let tmp = sibling(dest, ".part.json.tmp");
    let body = serde_json::to_vec_pretty(s).map_err(|e| Error::Io(e.to_string()))?;
    let mut f = File::create(&tmp)?;
    f.write_all(&body)?;
    f.sync_all()?;
    fs::rename(&tmp, &p)?;
    Ok(())
}

fn add_bad(bad: &mut Vec<BadRange>, off: u64, len: u64, err: &str) {
    if let Some(b) = bad.last_mut() {
        if b.offset + b.length == off && b.error == err {
            b.length += len;
            return;
        }
    }
    bad.push(BadRange {
        offset: off,
        length: len,
        error: err.to_string(),
    });
}

fn read_chunk(src: &dyn ReadAt, buf: &mut [u8], off: u64, bad: &mut Vec<BadRange>) -> Result<()> {
    match src.read_at(buf, off) {
        Ok(n) if n == buf.len() => return Ok(()),
        Ok(n) => {
            return Err(Error::Io(format!(
                "the source ended early at offset {} (it was {} bytes when imaging started)",
                off + n as u64,
                off + buf.len() as u64
            )))
        }
        Err(_) => {}
    }
    for (i, s) in buf.chunks_mut(SECTOR).enumerate() {
        let at = off + (i * SECTOR) as u64;
        match src.read_at(s, at) {
            Ok(n) if n == s.len() => {}
            Ok(_) => {
                return Err(Error::Io(format!("the source ended early at offset {at}")));
            }
            Err(e) => {
                s.fill(0);
                add_bad(bad, at, s.len() as u64, &e.to_string());
            }
        }
    }
    Ok(())
}

fn hash_prefix(part: &Path, len: u64, cancel: &AtomicBool) -> Result<Sha256> {
    let mut h = Sha256::new();
    let mut f = File::open(part)?;
    let mut buf = vec![0u8; CHUNK];
    let mut left = len;
    while left > 0 {
        if cancel.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        let n = (left as usize).min(buf.len());
        f.read_exact(&mut buf[..n])?;
        h.update(&buf[..n]);
        left -= n as u64;
    }
    Ok(h)
}

#[allow(clippy::too_many_arguments)]
pub fn create(
    source: &Path,
    dest: &Path,
    resume: bool,
    cancel: &AtomicBool,
    free: &FreeSpace,
    tick: &mut dyn FnMut(&ImagingProgress),
) -> Result<ImagingReport> {
    let (f, id) = open_source(source)?;
    create_from(&f, &id, dest, resume, CHUNK, cancel, free, tick)
}

#[allow(clippy::too_many_arguments)]
pub fn create_from(
    src: &dyn ReadAt,
    id: &Identity,
    dest: &Path,
    resume: bool,
    chunk: usize,
    cancel: &AtomicBool,
    free: &FreeSpace,
    tick: &mut dyn FnMut(&ImagingProgress),
) -> Result<ImagingReport> {
    let chunk = chunk.clamp(SECTOR, 64 << 20) / SECTOR * SECTOR;
    let dest = check_destination(dest, id, resume)?;
    let part = part_path(&dest);
    if !resume {
        output::ensure_space(free, dest.parent().unwrap_or(Path::new(".")), id.size)?;
    }
    let t0 = Instant::now();
    let started = now_secs();
    let (mut log, mut out) = if resume {
        let log = read_log(&dest)?;
        if log.source != *id {
            return Err(refuse(format!(
                "the source no longer matches the interrupted image (expected {} bytes from {}, device {:?}, inode {:?}, modified {:?}); start a new image",
                log.source.size, log.source.path, log.source.device, log.source.inode, log.source.modified
            )));
        }
        let mut out = OpenOptions::new().write(true).open(&part)?;
        let len = out.metadata()?.len();
        if len < log.copied {
            return Err(refuse(format!(
                "{} is shorter ({len} bytes) than its log says ({} bytes); start a new image",
                part.display(),
                log.copied
            )));
        }
        out.set_len(log.copied)?;
        out.seek(SeekFrom::Start(log.copied))?;
        (log, out)
    } else {
        let out = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&part)
            .map_err(|e| Error::Io(format!("cannot create {}: {e}", part.display())))?;
        let log = Sidecar {
            source: id.clone(),
            destination: dest.display().to_string(),
            chunk,
            copied: 0,
            bad: vec![],
            started,
            updated: started,
        };
        write_log(&dest, &log)?;
        (log, out)
    };
    let resumed_from = resume.then_some(log.copied);
    let dir = dest.parent().unwrap_or(Path::new("."));
    output::ensure_space(free, dir, id.size - log.copied)?;
    let mut h = hash_prefix(&part, log.copied, cancel)?;
    let mut buf = vec![0u8; chunk];
    let mut last_log = Instant::now();
    let mut fatal = None;
    while log.copied < id.size {
        if cancel.load(Ordering::Relaxed) {
            fatal = Some(Error::Cancelled);
            break;
        }
        let n = (chunk as u64).min(id.size - log.copied) as usize;
        let at = log.copied;
        if let Err(e) = read_chunk(src, &mut buf[..n], at, &mut log.bad) {
            fatal = Some(e);
            break;
        }
        if let Err(e) = out.write_all(&buf[..n]) {
            fatal = Some(Error::Io(format!("cannot write {}: {e}", part.display())));
            break;
        }
        h.update(&buf[..n]);
        log.copied += n as u64;
        if last_log.elapsed().as_millis() >= 500 || log.copied == id.size {
            out.sync_data()?;
            log.updated = now_secs();
            write_log(&dest, &log)?;
            last_log = Instant::now();
        }
        tick(&ImagingProgress {
            copied: log.copied,
            total: id.size,
            bad: log.bad.len(),
            elapsed_ms: t0.elapsed().as_millis() as u64,
            done: false,
        });
    }
    out.sync_all()?;
    drop(out);
    log.updated = now_secs();
    write_log(&dest, &log)?;
    let bad_bytes = log.bad.iter().map(|b| b.length).sum();
    let mut rep = ImagingReport {
        mode: "imaging".into(),
        source: id.clone(),
        destination: dest.display().to_string(),
        size: id.size,
        copied: log.copied,
        sha256: None,
        verified: None,
        source_unchanged: None,
        bad: log.bad.clone(),
        bad_bytes,
        resumed_from,
        outcome: Outcome::Completed,
        error: None,
        started,
        finished: now_secs(),
        duration_ms: 0,
        part: Some(part.display().to_string()),
        log: Some(log_path(&dest).display().to_string()),
        report: None,
    };
    if let Some(e) = fatal {
        rep.outcome = match e {
            Error::Cancelled => Outcome::Cancelled,
            Error::NoSpace { .. } => Outcome::NoSpace,
            _ => Outcome::Failed,
        };
        if !matches!(e, Error::Cancelled) {
            rep.error = Some(e.to_string());
        }
        rep.duration_ms = t0.elapsed().as_millis() as u64;
        return Ok(rep);
    }
    let sha = output::hex(&h.finalize());
    let check = hash_prefix(&part, id.size, cancel).map(|h| output::hex(&h.finalize()));
    rep.verified = Some(check.as_deref().ok() == Some(sha.as_str()));
    rep.sha256 = Some(sha.clone());
    let now = fs::metadata(&id.path)
        .ok()
        .and_then(|_| File::open(&id.path).ok())
        .and_then(|f| identity(Path::new(&id.path), &f).ok());
    rep.source_unchanged = Some(now.as_ref() == Some(id));
    if rep.verified != Some(true) {
        rep.outcome = Outcome::Failed;
        rep.error =
            Some("the written image does not match the data read; it was kept as .part".into());
        rep.duration_ms = t0.elapsed().as_millis() as u64;
        return Ok(rep);
    }
    output::finalize(&part, &dest).map_err(|e| {
        if e.kind() == io::ErrorKind::AlreadyExists {
            refuse(format!(
                "{} already exists; OpenRecover never overwrites files",
                dest.display()
            ))
        } else {
            Error::Io(format!("cannot write {}: {e}", dest.display()))
        }
    })?;
    let _ = fs::remove_file(log_path(&dest));
    let name = dest
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let dir = dest.parent().unwrap_or(Path::new("."));
    output::write_new(
        dir,
        &format!("{name}.sha256"),
        format!("{sha}  {name}\n").as_bytes(),
    )?;
    rep.part = None;
    rep.log = None;
    rep.finished = now_secs();
    rep.duration_ms = t0.elapsed().as_millis() as u64;
    let report = format!("{name}.imaging.json");
    rep.report = Some(dir.join(&report).display().to_string());
    let body = serde_json::to_vec_pretty(&rep).map_err(|e| Error::Io(e.to_string()))?;
    output::write_new(dir, &report, &body)?;
    tick(&ImagingProgress {
        copied: rep.copied,
        total: rep.size,
        bad: rep.bad.len(),
        elapsed_ms: rep.duration_ms,
        done: true,
    });
    Ok(rep)
}

pub fn status(dest: &Path) -> Option<Sidecar> {
    read_log(dest).ok()
}
