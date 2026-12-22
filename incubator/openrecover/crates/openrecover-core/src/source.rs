use crate::output::Seg;
use crate::{Error, Result};
use serde::Serialize;
use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

pub const MAKE_IMAGE: &str =
    "Make an image first with a separate tool (for example ddrescue or dd), then open the image file";

#[derive(Debug, Clone, Serialize)]
pub struct SourceInfo {
    pub path: PathBuf,
    pub size: u64,
}

pub fn is_device_path(p: &Path) -> bool {
    let s = p.to_string_lossy().replace('/', "\\").to_ascii_lowercase();
    if s.starts_with("\\\\.\\") {
        return true;
    }
    if let Some(rest) = s.strip_prefix("\\\\?\\") {
        let b = rest.as_bytes();
        let drive = b.len() >= 3 && b[0].is_ascii_alphabetic() && &b[1..3] == b":\\";
        return !(drive || rest.starts_with("unc\\"));
    }
    s.starts_with("\\dev\\") || s.starts_with("\\proc\\") || s.starts_with("\\sys\\")
}

fn device_error(p: &Path) -> Error {
    Error::Refused(format!(
        "{} is a raw device. OpenRecover only reads disk image files. {MAKE_IMAGE}.",
        p.display()
    ))
}

#[cfg(unix)]
fn special(m: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::FileTypeExt;
    let t = m.file_type();
    t.is_block_device() || t.is_char_device()
}

#[cfg(not(unix))]
fn special(_: &std::fs::Metadata) -> bool {
    false
}

pub fn check_source(p: &Path) -> Result<SourceInfo> {
    if p.as_os_str().is_empty() {
        return Err(Error::Refused("choose a disk image file".into()));
    }
    if is_device_path(p) {
        return Err(device_error(p));
    }
    let m = std::fs::metadata(p).map_err(|e| match e.kind() {
        io::ErrorKind::NotFound => Error::Refused(format!("{} does not exist", p.display())),
        _ => Error::Io(format!("cannot read {}: {e}", p.display())),
    })?;
    if special(&m) {
        return Err(device_error(p));
    }
    if !m.is_file() {
        return Err(Error::Refused(format!(
            "{} is not a regular file. Only disk image files (.img, .dd, .raw, .bin) can be opened.",
            p.display()
        )));
    }
    let path = std::fs::canonicalize(p).map_err(|e| Error::Io(e.to_string()))?;
    if is_device_path(&path) {
        return Err(device_error(p));
    }
    if m.len() == 0 {
        return Err(Error::Refused(format!("{} is empty", p.display())));
    }
    Ok(SourceInfo {
        path,
        size: m.len(),
    })
}

pub fn open(p: &Path) -> Result<(File, SourceInfo)> {
    let info = check_source(p)?;
    let f = File::open(&info.path)
        .map_err(|e| Error::Io(format!("cannot open {}: {e}", info.path.display())))?;
    let m = f.metadata()?;
    if special(&m) || !m.is_file() {
        return Err(device_error(p));
    }
    Ok((
        f,
        SourceInfo {
            size: m.len(),
            ..info
        },
    ))
}

#[cfg(unix)]
fn pread(f: &File, buf: &mut [u8], off: u64) -> io::Result<usize> {
    std::os::unix::fs::FileExt::read_at(f, buf, off)
}

#[cfg(windows)]
fn pread(f: &File, buf: &mut [u8], off: u64) -> io::Result<usize> {
    std::os::windows::fs::FileExt::seek_read(f, buf, off)
}

pub fn read_full_at(f: &File, buf: &mut [u8], off: u64) -> io::Result<usize> {
    let mut n = 0;
    while n < buf.len() {
        match pread(f, &mut buf[n..], off + n as u64) {
            Ok(0) => break,
            Ok(k) => n += k,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(n)
}

const WIN: usize = 1 << 20;

pub struct Reader<'a> {
    f: &'a File,
    segs: Option<&'a [Seg]>,
    pub len: u64,
    buf: Vec<u8>,
    start: u64,
    cancel: &'a AtomicBool,
}

impl<'a> Reader<'a> {
    pub fn new(f: &'a File, len: u64, cancel: &'a AtomicBool) -> Self {
        Reader {
            f,
            segs: None,
            len,
            buf: Vec::with_capacity(WIN),
            start: 0,
            cancel,
        }
    }

    // file content spread over the image
    pub fn over(f: &'a File, segs: &'a [Seg], cancel: &'a AtomicBool) -> Self {
        Reader {
            segs: Some(segs),
            ..Reader::new(f, segs.iter().map(Seg::len).sum(), cancel)
        }
    }

    fn fill(&mut self, at: u64) -> io::Result<usize> {
        let Some(segs) = self.segs else {
            return read_full_at(self.f, &mut self.buf, at);
        };
        let (mut pos, mut n) = (0u64, 0usize);
        for s in segs {
            let end = pos + s.len();
            let from = at + n as u64;
            if n < self.buf.len() && from < end {
                let skip = from - pos;
                let want = (s.len() - skip).min((self.buf.len() - n) as u64) as usize;
                let out = &mut self.buf[n..n + want];
                match s {
                    Seg::Zero(_) => out.fill(0),
                    Seg::Bytes(b) => out.copy_from_slice(&b[skip as usize..skip as usize + want]),
                    Seg::Disk { off, .. } => {
                        let got = read_full_at(self.f, out, off + skip)?;
                        if got < want {
                            return Ok(n + got);
                        }
                    }
                }
                n += want;
            }
            pos = end;
        }
        Ok(n)
    }

    fn end(&self) -> u64 {
        self.start + self.buf.len() as u64
    }

    fn load(&mut self, at: u64) -> Result<()> {
        if self.cancel.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        let n = (WIN as u64).min(self.len.saturating_sub(at)) as usize;
        self.buf.resize(n, 0);
        let got = self.fill(at)?;
        self.buf.truncate(got);
        self.start = at;
        Ok(())
    }

    pub fn get(&mut self, at: u64, n: usize) -> Result<Option<&[u8]>> {
        if n > WIN || at.checked_add(n as u64).is_none_or(|e| e > self.len) {
            return Ok(None);
        }
        if at < self.start || at + n as u64 > self.end() {
            self.load(at)?;
            if at + n as u64 > self.end() {
                return Ok(None);
            }
        }
        let i = (at - self.start) as usize;
        Ok(Some(&self.buf[i..i + n]))
    }

    pub fn byte(&mut self, at: u64) -> Result<Option<u8>> {
        Ok(self.get(at, 1)?.map(|b| b[0]))
    }

    pub fn array<const N: usize>(&mut self, at: u64) -> Result<Option<[u8; N]>> {
        Ok(self.get(at, N)?.map(|b| b.try_into().unwrap()))
    }

    pub fn find(&mut self, from: u64, to: u64, pat: &[u8]) -> Result<Option<u64>> {
        let to = to.min(self.len);
        let p = pat.len() as u64;
        let mut at = from;
        while at + p <= to {
            if at < self.start || at + p > self.end() {
                self.load(at)?;
                if at + p > self.end() {
                    break;
                }
            }
            let end = to.min(self.end());
            let s = &self.buf[(at - self.start) as usize..(end - self.start) as usize];
            let hit = if p == 1 {
                memchr::memchr(pat[0], s)
            } else {
                memchr::memmem::find(s, pat)
            };
            if let Some(i) = hit {
                return Ok(Some(at + i as u64));
            }
            if end >= to {
                break;
            }
            at = end + 1 - p;
        }
        Ok(None)
    }

    pub fn each(&mut self, from: u64, to: u64, mut f: impl FnMut(&[u8])) -> Result<bool> {
        let mut at = from;
        while at < to {
            if at < self.start || at >= self.end() {
                self.load(at)?;
                if at >= self.end() {
                    return Ok(false);
                }
            }
            let end = to.min(self.end());
            f(&self.buf[(at - self.start) as usize..(end - self.start) as usize]);
            at = end;
        }
        Ok(true)
    }
}
