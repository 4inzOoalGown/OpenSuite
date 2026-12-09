use crate::source::{is_device_path, read_full_at};
use crate::{Error, Result};
use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

pub const MARGIN: u64 = 64 << 20;
const BLOCK: usize = 1 << 20;

pub type FreeSpace = dyn Fn(&Path) -> io::Result<u64> + Send + Sync;

pub fn system_free(p: &Path) -> io::Result<u64> {
    fs4::available_space(p)
}

pub fn check_output(out: &Path, source: Option<&Path>) -> Result<PathBuf> {
    if out.as_os_str().is_empty() {
        return Err(Error::Refused("choose an output folder".into()));
    }
    if is_device_path(out) {
        return Err(Error::Refused(format!(
            "{} is a device path; choose a folder",
            out.display()
        )));
    }
    let m = fs::metadata(out).map_err(|e| match e.kind() {
        io::ErrorKind::NotFound => Error::Refused(format!(
            "the output folder {} does not exist",
            out.display()
        )),
        _ => Error::Io(format!("cannot read {}: {e}", out.display())),
    })?;
    let dir = fs::canonicalize(out)?;
    if let Some(src) = source {
        if fs::canonicalize(src).is_ok_and(|s| s == dir) {
            return Err(Error::Refused(
                "the output path is the image itself; choose a folder".into(),
            ));
        }
    }
    if !m.is_dir() {
        return Err(Error::Refused(format!("{} is not a folder", out.display())));
    }
    if m.permissions().readonly() {
        return Err(Error::Refused(format!(
            "the output folder {} is not writable",
            out.display()
        )));
    }
    Ok(dir)
}

pub fn ensure_space(free: &FreeSpace, dir: &Path, len: u64) -> Result<()> {
    let available = free(dir).map_err(|e| Error::Io(format!("cannot read free space: {e}")))?;
    let needed = len.saturating_add(MARGIN);
    if needed > available {
        return Err(Error::NoSpace { needed, available });
    }
    Ok(())
}

pub fn make_run_dir(out: &Path, stamp: &str) -> Result<PathBuf> {
    for i in 1..1000 {
        let name = if i == 1 {
            format!("recovered-{stamp}")
        } else {
            format!("recovered-{stamp}-{i}")
        };
        let p = out.join(name);
        match fs::create_dir(&p) {
            Ok(()) => return Ok(p),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) if e.kind() == io::ErrorKind::PermissionDenied => {
                return Err(Error::Refused(format!(
                    "the output folder {} is not writable",
                    out.display()
                )))
            }
            Err(e) => return Err(Error::Io(format!("cannot create {}: {e}", p.display()))),
        }
    }
    Err(Error::Io(
        "too many run folders with the same time stamp".into(),
    ))
}

struct Part(Option<PathBuf>);

impl Drop for Part {
    fn drop(&mut self) {
        if let Some(p) = self.0.take() {
            let _ = fs::remove_file(p);
        }
    }
}

pub fn finalize(part: &Path, dest: &Path) -> io::Result<()> {
    match fs::hard_link(part, dest) {
        Ok(()) => fs::remove_file(part),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Err(e),
        Err(_) => {
            OpenOptions::new().write(true).create_new(true).open(dest)?;
            fs::rename(part, dest)
        }
    }
}

fn exists(p: &Path) -> bool {
    fs::symlink_metadata(p).is_ok()
}

fn refuse_existing(dest: &Path) -> Error {
    Error::Refused(format!(
        "{} already exists; OpenRecover never overwrites files",
        dest.display()
    ))
}

fn create_part(dir: &Path, name: &str) -> Result<(PathBuf, File, Part)> {
    let dest = dir.join(name);
    if exists(&dest) {
        return Err(refuse_existing(&dest));
    }
    let part = dir.join(format!("{name}.part"));
    let f = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&part)
        .map_err(|e| Error::Io(format!("cannot create {}: {e}", part.display())))?;
    Ok((dest, f, Part(Some(part))))
}

fn commit(mut guard: Part, dest: &Path) -> Result<()> {
    let part = guard.0.clone().unwrap();
    finalize(&part, dest).map_err(|e| {
        if e.kind() == io::ErrorKind::AlreadyExists {
            refuse_existing(dest)
        } else {
            Error::Io(format!("cannot write {}: {e}", dest.display()))
        }
    })?;
    guard.0 = None;
    Ok(())
}

pub enum Seg {
    Disk { off: u64, len: u64 },
    Zero(u64),
    Bytes(Vec<u8>),
}

impl Seg {
    pub fn len(&self) -> u64 {
        match self {
            Seg::Disk { len, .. } | Seg::Zero(len) => *len,
            Seg::Bytes(b) => b.len() as u64,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

pub fn copy_out(
    src: &File,
    off: u64,
    len: u64,
    dir: &Path,
    name: &str,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(u64),
) -> Result<String> {
    copy_segments(src, &[Seg::Disk { off, len }], dir, name, cancel, progress)
}

pub fn copy_segments(
    src: &File,
    segs: &[Seg],
    dir: &Path,
    name: &str,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(u64),
) -> Result<String> {
    let total: u64 = segs.iter().map(Seg::len).sum();
    if let Some(parent) = dir.join(name).parent() {
        fs::create_dir_all(parent)
            .map_err(|e| Error::Io(format!("cannot create {}: {e}", parent.display())))?;
    }
    let (dest, mut f, guard) = create_part(dir, name)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; BLOCK.min(total as usize).max(1)];
    let mut done = 0u64;
    for s in segs {
        let mut put = |b: &[u8], done: &mut u64| -> Result<()> {
            h.update(b);
            f.write_all(b)
                .map_err(|e| Error::Io(format!("cannot write {name}: {e}")))?;
            *done += b.len() as u64;
            progress(*done);
            Ok(())
        };
        match s {
            Seg::Bytes(b) => put(b, &mut done)?,
            Seg::Zero(len) => {
                let z = vec![0u8; BLOCK.min(*len as usize).max(1)];
                let mut left = *len;
                while left > 0 {
                    if cancel.load(Ordering::Relaxed) {
                        return Err(Error::Cancelled);
                    }
                    let n = z.len().min(left as usize);
                    put(&z[..n], &mut done)?;
                    left -= n as u64;
                }
            }
            Seg::Disk { off, len } => {
                let mut at = 0u64;
                while at < *len {
                    if cancel.load(Ordering::Relaxed) {
                        return Err(Error::Cancelled);
                    }
                    let n = buf.len().min((len - at) as usize);
                    let got = read_full_at(src, &mut buf[..n], off + at)?;
                    if got < n {
                        return Err(Error::Io(format!(
                            "the image ended early at offset {}",
                            off + at + got as u64
                        )));
                    }
                    put(&buf[..n], &mut done)?;
                    at += n as u64;
                }
            }
        }
    }
    f.sync_all()?;
    drop(f);
    if cancel.load(Ordering::Relaxed) {
        return Err(Error::Cancelled);
    }
    commit(guard, &dest)?;
    Ok(hex(&h.finalize()))
}

pub fn write_new(dir: &Path, name: &str, body: &[u8]) -> Result<PathBuf> {
    let (dest, mut f, guard) = create_part(dir, name)?;
    f.write_all(body)?;
    f.sync_all()?;
    drop(f);
    commit(guard, &dest)?;
    Ok(dest)
}

pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}
