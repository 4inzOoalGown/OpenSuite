use crate::pending::Marker;
use crate::rng::Rng;
use crate::tests::TestId;
use crate::{Error, Result, Stop};
use serde::{Deserialize, Serialize};
use std::alloc::{alloc_zeroed, dealloc, Layout};
use std::fs::{self, File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Barrier;
use std::time::{Duration, Instant};

pub const ALIGN: usize = 4096;
pub const SEQ_BLOCK: usize = 1 << 20;
pub const RAND_BLOCK: usize = 4096;
pub const MARGIN: u64 = 64 << 20;
pub const MAX_REP_SECONDS: f64 = 300.0;
pub const MAX_LATENCY_SAMPLES: usize = 4_000_000;
pub const MIN_FILE_MIB: u64 = 16;
pub const MAX_FILE_MIB: u64 = 32 * 1024;
pub const MT_THREADS: usize = 4;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StorageConfig {
    pub folder: PathBuf,
    pub file_mib: u64,
    pub random_seconds: f64,
    #[serde(default = "yes")]
    pub direct: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fail_after_ops: Option<u64>,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IoMode {
    Direct,
    Cached,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct IoInfo {
    pub mode: IoMode,
    pub method: String,
    pub note: Option<String>,
}

pub fn direct_method() -> &'static str {
    if cfg!(target_os = "linux") {
        "O_DIRECT"
    } else if cfg!(windows) {
        "FILE_FLAG_NO_BUFFERING"
    } else if cfg!(target_os = "macos") {
        "F_NOCACHE"
    } else {
        "none"
    }
}

pub fn device_path(p: &str) -> bool {
    let s = p.replace('/', "\\").to_ascii_lowercase();
    if s.starts_with("\\\\.\\") || s.starts_with("\\??\\") || s.starts_with("\\\\?\\globalroot") {
        return true;
    }
    if let Some(rest) = s.strip_prefix("\\\\?\\") {
        let drive = rest.len() >= 3 && rest.as_bytes()[1] == b':' && rest.as_bytes()[2] == b'\\';
        return !(drive || rest.starts_with("unc\\"));
    }
    let u = p.replace('\\', "/");
    ["/dev", "/proc", "/sys"]
        .iter()
        .any(|d| u == *d || u.starts_with(&format!("{d}/")))
}

pub fn check_folder(p: &Path) -> std::result::Result<PathBuf, String> {
    let raw = p.to_string_lossy().to_string();
    if raw.trim().is_empty() {
        return Err("choose a folder for the storage test file".into());
    }
    let refuse = |x: &str| {
        format!("{x} is a device or system path. OpenBench only writes a temporary test file into a normal folder and never opens raw devices.")
    };
    if device_path(&raw) {
        return Err(refuse(&raw));
    }
    let meta = fs::metadata(p).map_err(|e| format!("{raw} cannot be used: {e}"))?;
    if !meta.is_dir() {
        return Err(format!("{raw} is not a folder"));
    }
    let canon = fs::canonicalize(p).map_err(|e| format!("{raw} cannot be used: {e}"))?;
    let c = canon.to_string_lossy();
    if device_path(&c) {
        return Err(refuse(&c));
    }
    Ok(strip_verbatim(canon))
}

fn strip_verbatim(p: PathBuf) -> PathBuf {
    let s = p.to_string_lossy();
    match s.strip_prefix("\\\\?\\") {
        Some(rest) if !rest.to_ascii_lowercase().starts_with("unc\\") => PathBuf::from(rest),
        _ => p,
    }
}

pub fn free_space(dir: &Path) -> io::Result<u64> {
    fs4::available_space(dir)
}

pub struct AlignedBuf {
    ptr: *mut u8,
    len: usize,
}

unsafe impl Send for AlignedBuf {}

impl AlignedBuf {
    pub fn new(len: usize) -> AlignedBuf {
        let layout = Layout::from_size_align(len.max(ALIGN), ALIGN).expect("layout");
        let ptr = unsafe { alloc_zeroed(layout) };
        if ptr.is_null() {
            std::alloc::handle_alloc_error(layout);
        }
        AlignedBuf { ptr, len }
    }
}

impl std::ops::Deref for AlignedBuf {
    type Target = [u8];
    fn deref(&self) -> &[u8] {
        unsafe { std::slice::from_raw_parts(self.ptr, self.len) }
    }
}

impl std::ops::DerefMut for AlignedBuf {
    fn deref_mut(&mut self) -> &mut [u8] {
        unsafe { std::slice::from_raw_parts_mut(self.ptr, self.len) }
    }
}

impl Drop for AlignedBuf {
    fn drop(&mut self) {
        let layout = Layout::from_size_align(self.len.max(ALIGN), ALIGN).expect("layout");
        unsafe { dealloc(self.ptr, layout) }
    }
}

#[cfg(unix)]
fn write_at(f: &File, buf: &[u8], off: u64) -> io::Result<()> {
    use std::os::unix::fs::FileExt;
    f.write_all_at(buf, off)
}

#[cfg(unix)]
fn read_at(f: &File, buf: &mut [u8], off: u64) -> io::Result<()> {
    use std::os::unix::fs::FileExt;
    f.read_exact_at(buf, off)
}

#[cfg(windows)]
fn write_at(f: &File, mut buf: &[u8], mut off: u64) -> io::Result<()> {
    use std::os::windows::fs::FileExt;
    while !buf.is_empty() {
        let n = f.seek_write(buf, off)?;
        if n == 0 {
            return Err(io::ErrorKind::WriteZero.into());
        }
        buf = &buf[n..];
        off += n as u64;
    }
    Ok(())
}

#[cfg(windows)]
fn read_at(f: &File, mut buf: &mut [u8], mut off: u64) -> io::Result<()> {
    use std::os::windows::fs::FileExt;
    while !buf.is_empty() {
        let n = f.seek_read(buf, off)?;
        if n == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        buf = &mut buf[n..];
        off += n as u64;
    }
    Ok(())
}

fn open(path: &Path, direct: bool, create: bool) -> io::Result<File> {
    let mut o = OpenOptions::new();
    o.read(true).write(true);
    if create {
        o.create_new(true);
    }
    #[cfg(target_os = "linux")]
    if direct {
        use std::os::unix::fs::OpenOptionsExt;
        o.custom_flags(libc::O_DIRECT);
    }
    #[cfg(windows)]
    if direct {
        use std::os::windows::fs::OpenOptionsExt;
        o.custom_flags(0x2000_0000);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        o.share_mode(3);
    }
    let f = o.open(path)?;
    #[cfg(target_os = "macos")]
    if direct {
        use std::os::unix::io::AsRawFd;
        if unsafe { libc::fcntl(f.as_raw_fd(), libc::F_NOCACHE, 1) } == -1 {
            return Err(io::Error::last_os_error());
        }
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
    if direct {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "no direct I/O on this platform",
        ));
    }
    Ok(f)
}

pub struct TempFile {
    path: PathBuf,
    file: Option<File>,
    pub io: IoInfo,
    pub size: u64,
    removed: bool,
    marker: Option<Marker>,
}

pub fn temp_name() -> String {
    let n = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!(
        "openbench-{}-{:x}.tmp",
        std::process::id(),
        n & 0xffff_ffff_ffff
    )
}

impl TempFile {
    pub fn create(
        dir: &Path,
        size: u64,
        want_direct: bool,
    ) -> std::result::Result<TempFile, String> {
        TempFile::create_in(dir, size, want_direct, None)
    }

    pub fn create_in(
        dir: &Path,
        size: u64,
        want_direct: bool,
        data: Option<&Path>,
    ) -> std::result::Result<TempFile, String> {
        let path = dir.join(temp_name());
        let marker = data.and_then(|d| Marker::create(d, &path, size));
        match TempFile::open_new(dir, path, size, want_direct) {
            Ok(mut t) => {
                t.marker = marker;
                Ok(t)
            }
            Err(e) => {
                if let Some(m) = marker {
                    m.clear();
                }
                Err(e)
            }
        }
    }

    fn open_new(
        dir: &Path,
        path: PathBuf,
        size: u64,
        want_direct: bool,
    ) -> std::result::Result<TempFile, String> {
        let cached_note = |why: String| IoInfo {
            mode: IoMode::Cached,
            method: "buffered".into(),
            note: Some(why),
        };
        let (file, io) = if want_direct && direct_method() != "none" {
            match open(&path, true, true) {
                Ok(f) => {
                    let mut probe = AlignedBuf::new(ALIGN);
                    probe[0] = 1;
                    match write_at(&f, &probe, 0) {
                        Ok(()) => (
                            f,
                            IoInfo {
                                mode: IoMode::Direct,
                                method: direct_method().into(),
                                note: None,
                            },
                        ),
                        Err(e) => {
                            drop(f);
                            let f = open(&path, false, false).map_err(|e| cleanup_err(&path, e))?;
                            (
                                f,
                                cached_note(format!(
                                    "{} write failed ({e}); results may include OS cache",
                                    direct_method()
                                )),
                            )
                        }
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                    return Err(format!("{} already exists", path.display()))
                }
                Err(e) => {
                    let _ = fs::remove_file(&path);
                    let f = open(&path, false, true).map_err(|e| {
                        format!("cannot create the test file in {}: {e}", dir.display())
                    })?;
                    (
                        f,
                        cached_note(format!(
                            "{} is not supported here ({e}); results may include OS cache",
                            direct_method()
                        )),
                    )
                }
            }
        } else {
            let f = open(&path, false, true)
                .map_err(|e| format!("cannot create the test file in {}: {e}", dir.display()))?;
            let why = if want_direct {
                "direct I/O is not available on this platform; results may include OS cache"
                    .to_string()
            } else {
                "direct I/O was switched off; results may include OS cache".to_string()
            };
            (f, cached_note(why))
        };
        Ok(TempFile {
            path,
            file: Some(file),
            io,
            size,
            removed: false,
            marker: None,
        })
    }

    #[cfg(not(windows))]
    fn worker_handle(&self) -> io::Result<File> {
        self.file().try_clone()
    }

    #[cfg(windows)]
    fn worker_handle(&self) -> io::Result<File> {
        open(&self.path, self.io.mode == IoMode::Direct, false)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn file(&self) -> &File {
        self.file.as_ref().expect("open test file")
    }

    pub fn remove(&mut self) -> std::result::Result<(), String> {
        if self.removed {
            return Ok(());
        }
        self.file.take();
        let gone = match fs::remove_file(&self.path) {
            Ok(()) => true,
            Err(e) if e.kind() == io::ErrorKind::NotFound => true,
            Err(e) => {
                return Err(format!("could not delete {}: {e}", self.path.display()));
            }
        };
        self.removed = gone;
        if let Some(m) = self.marker.take() {
            m.clear();
        }
        Ok(())
    }
}

fn cleanup_err(path: &Path, e: io::Error) -> String {
    let _ = fs::remove_file(path);
    format!("cannot reopen {}: {e}", path.display())
}

impl Drop for TempFile {
    fn drop(&mut self) {
        let _ = self.remove();
    }
}

pub struct RepOut {
    pub seconds: f64,
    pub ops: u64,
    pub bytes: u64,
    pub latencies_ns: Vec<u64>,
}

pub struct Session {
    pub tmp: TempFile,
    buf: AlignedBuf,
    fail_after: Option<u64>,
    ops: u64,
}

impl Session {
    pub fn open(cfg: &StorageConfig, dir: &Path) -> std::result::Result<Session, String> {
        Session::open_in(cfg, dir, None)
    }

    pub fn open_in(
        cfg: &StorageConfig,
        dir: &Path,
        data: Option<&Path>,
    ) -> std::result::Result<Session, String> {
        let size = cfg.file_mib.clamp(MIN_FILE_MIB, MAX_FILE_MIB) << 20;
        let free = free_space(dir)
            .map_err(|e| format!("cannot read the free space of {}: {e}", dir.display()))?;
        if free < size + MARGIN {
            return Err(format!(
                "not enough free space in {}: the test file needs {} MiB plus a {} MiB margin, {} MiB are free",
                dir.display(),
                size >> 20,
                MARGIN >> 20,
                free >> 20
            ));
        }
        let tmp = TempFile::create_in(dir, size, cfg.direct, data)?;
        let mut buf = AlignedBuf::new(SEQ_BLOCK);
        Rng::new(crate::cpu::SEED ^ 0x5354).fill(&mut buf);
        Ok(Session {
            tmp,
            buf,
            fail_after: cfg.fail_after_ops,
            ops: 0,
        })
    }

    fn op(&mut self) -> Result<()> {
        self.ops += 1;
        if let Some(n) = self.fail_after {
            if self.ops > n {
                return Err(Error::Failed("injected I/O error (test)".into()));
            }
        }
        Ok(())
    }

    fn stamp(&mut self, a: u64, b: u64) {
        self.buf[..8].copy_from_slice(&a.to_le_bytes());
        self.buf[8..16].copy_from_slice(&b.to_le_bytes());
    }

    pub fn fill(&mut self, stop: &Stop, tick: &mut dyn FnMut(f64)) -> Result<()> {
        self.sequential(true, u64::MAX, stop, tick).map(|_| ())
    }

    fn sequential(
        &mut self,
        write: bool,
        rep: u64,
        stop: &Stop,
        tick: &mut dyn FnMut(f64),
    ) -> Result<RepOut> {
        let size = self.tmp.size;
        let t0 = Instant::now();
        let mut last = t0;
        let mut off = 0u64;
        while off < size {
            stop.check()?;
            self.op()?;
            let n = (SEQ_BLOCK as u64).min(size - off) as usize;
            if write {
                self.stamp(off, rep);
                write_at(self.tmp.file(), &self.buf[..n], off)
            } else {
                read_at(self.tmp.file(), &mut self.buf[..n], off)
            }
            .map_err(|e| {
                Error::Failed(format!(
                    "{} failed at offset {off}: {e}",
                    if write { "write" } else { "read" }
                ))
            })?;
            off += n as u64;
            if last.elapsed().as_millis() >= 100 {
                last = Instant::now();
                tick(off as f64 / size as f64);
                if t0.elapsed().as_secs_f64() > MAX_REP_SECONDS {
                    return Err(Error::Failed(format!(
                        "one repetition exceeded the limit of {MAX_REP_SECONDS} s"
                    )));
                }
            }
        }
        if write {
            self.tmp
                .file()
                .sync_all()
                .map_err(|e| Error::Failed(format!("fsync failed: {e}")))?;
        }
        Ok(RepOut {
            seconds: t0.elapsed().as_secs_f64(),
            ops: size.div_ceil(SEQ_BLOCK as u64),
            bytes: size,
            latencies_ns: vec![],
        })
    }

    fn random(
        &mut self,
        write: bool,
        rep: u64,
        seconds: f64,
        stop: &Stop,
        tick: &mut dyn FnMut(f64),
    ) -> Result<RepOut> {
        let blocks = self.tmp.size / RAND_BLOCK as u64;
        let mut r = Rng::new(crate::cpu::SEED ^ (rep + 1).wrapping_mul(0x9e37) ^ write as u64);
        let mut lat = Vec::with_capacity(1 << 16);
        let mut ops = 0u64;
        let t0 = Instant::now();
        let mut last = t0;
        let limit = seconds.clamp(0.05, 60.0);
        loop {
            let el = t0.elapsed().as_secs_f64();
            if el >= limit {
                break;
            }
            if ops.is_multiple_of(64) {
                stop.check()?;
                if last.elapsed().as_millis() >= 100 {
                    last = Instant::now();
                    tick(el / limit);
                }
            }
            self.op()?;
            let off = r.below(blocks) * RAND_BLOCK as u64;
            let s = Instant::now();
            if write {
                self.stamp(off, rep);
                write_at(self.tmp.file(), &self.buf[..RAND_BLOCK], off)
            } else {
                read_at(self.tmp.file(), &mut self.buf[..RAND_BLOCK], off)
            }
            .map_err(|e| {
                Error::Failed(format!(
                    "{} failed at offset {off}: {e}",
                    if write { "write" } else { "read" }
                ))
            })?;
            let ns = s.elapsed().as_nanos() as u64;
            if lat.len() < MAX_LATENCY_SAMPLES {
                lat.push(ns);
            }
            ops += 1;
        }
        if write {
            self.tmp
                .file()
                .sync_all()
                .map_err(|e| Error::Failed(format!("fsync failed: {e}")))?;
        }
        Ok(RepOut {
            seconds: t0.elapsed().as_secs_f64(),
            ops,
            bytes: ops * RAND_BLOCK as u64,
            latencies_ns: lat,
        })
    }

    fn random_mt(
        &mut self,
        write: bool,
        rep: u64,
        seconds: f64,
        stop: &Stop,
        tick: &mut dyn FnMut(f64),
    ) -> Result<RepOut> {
        let blocks = self.tmp.size / RAND_BLOCK as u64;
        let limit = seconds.clamp(0.05, 60.0);
        let ops = AtomicU64::new(self.ops);
        let abort = AtomicBool::new(false);
        let barrier = Barrier::new(MT_THREADS + 1);
        let workers = (0..MT_THREADS)
            .map(|i| {
                Ok(Worker {
                    file: self
                        .tmp
                        .worker_handle()
                        .map_err(|e| Error::Failed(format!("cannot reopen the test file: {e}")))?,
                    index: i as u64,
                    blocks,
                    write,
                    rep,
                    limit,
                    fail_after: self.fail_after,
                })
            })
            .collect::<Result<Vec<_>>>()?;
        let (t0, results) = std::thread::scope(|sc| {
            let handles: Vec<_> = workers
                .into_iter()
                .map(|w| {
                    let (b, o, a) = (&barrier, &ops, &abort);
                    sc.spawn(move || {
                        let mut buf = AlignedBuf::new(RAND_BLOCK);
                        Rng::new(crate::cpu::SEED ^ 0x5354 ^ ((w.index + 1) << 32)).fill(&mut buf);
                        b.wait();
                        let r = w.run(&mut buf, o, a, stop);
                        if r.is_err() {
                            a.store(true, Ordering::Relaxed);
                        }
                        r
                    })
                })
                .collect();
            barrier.wait();
            let t0 = Instant::now();
            let mut last = t0;
            while !handles.iter().all(|h| h.is_finished()) {
                std::thread::sleep(Duration::from_millis(10));
                if last.elapsed().as_millis() >= 100 {
                    last = Instant::now();
                    tick((t0.elapsed().as_secs_f64() / limit).min(1.0));
                }
            }
            let r: Vec<Result<WorkerOut>> = handles
                .into_iter()
                .map(|h| {
                    h.join()
                        .unwrap_or_else(|_| Err(Error::Failed("worker thread panicked".into())))
                })
                .collect();
            (t0, r)
        });
        self.ops = ops.into_inner();
        stop.check()?;
        let outs = results.into_iter().collect::<Result<Vec<_>>>()?;
        let end = outs.iter().map(|o| o.end).max().unwrap_or(t0);
        let mut total = end.saturating_duration_since(t0).as_secs_f64();
        if write {
            let s = Instant::now();
            self.tmp
                .file()
                .sync_all()
                .map_err(|e| Error::Failed(format!("fsync failed: {e}")))?;
            total += s.elapsed().as_secs_f64();
        }
        let done: u64 = outs.iter().map(|o| o.ops).sum();
        Ok(RepOut {
            seconds: total,
            ops: done,
            bytes: done * RAND_BLOCK as u64,
            latencies_ns: outs.into_iter().flat_map(|o| o.latencies_ns).collect(),
        })
    }

    pub fn measure(
        &mut self,
        test: TestId,
        rep: u64,
        seconds: f64,
        stop: &Stop,
        tick: &mut dyn FnMut(f64),
    ) -> Result<RepOut> {
        match test {
            TestId::SeqWrite => self.sequential(true, rep, stop, tick),
            TestId::SeqRead => self.sequential(false, rep, stop, tick),
            TestId::RandRead => self.random(false, rep, seconds, stop, tick),
            TestId::RandWrite => self.random(true, rep, seconds, stop, tick),
            TestId::RandReadMt => self.random_mt(false, rep, seconds, stop, tick),
            TestId::RandWriteMt => self.random_mt(true, rep, seconds, stop, tick),
            other => Err(Error::Failed(format!(
                "{} is not a storage test",
                other.id()
            ))),
        }
    }
}

struct Worker {
    file: File,
    index: u64,
    blocks: u64,
    write: bool,
    rep: u64,
    limit: f64,
    fail_after: Option<u64>,
}

struct WorkerOut {
    ops: u64,
    end: Instant,
    latencies_ns: Vec<u64>,
}

impl Worker {
    fn run(
        &self,
        buf: &mut AlignedBuf,
        all_ops: &AtomicU64,
        abort: &AtomicBool,
        stop: &Stop,
    ) -> Result<WorkerOut> {
        let mut r = Rng::new(
            crate::cpu::SEED
                ^ (self.rep + 1).wrapping_mul(0x9e37)
                ^ self.write as u64
                ^ ((self.index + 1) << 40),
        );
        let mut lat = Vec::with_capacity(1 << 16);
        let mut ops = 0u64;
        let t0 = Instant::now();
        while t0.elapsed().as_secs_f64() < self.limit {
            if ops.is_multiple_of(64) {
                stop.check()?;
                if abort.load(Ordering::Relaxed) {
                    break;
                }
            }
            if let Some(n) = self.fail_after {
                if all_ops.fetch_add(1, Ordering::Relaxed) >= n {
                    return Err(Error::Failed("injected I/O error (test)".into()));
                }
            }
            let off = r.below(self.blocks) * RAND_BLOCK as u64;
            let s = Instant::now();
            if self.write {
                buf[..8].copy_from_slice(&off.to_le_bytes());
                buf[8..16].copy_from_slice(&self.rep.to_le_bytes());
                buf[16..24].copy_from_slice(&self.index.to_le_bytes());
                write_at(&self.file, buf, off)
            } else {
                read_at(&self.file, buf, off)
            }
            .map_err(|e| {
                Error::Failed(format!(
                    "{} failed at offset {off}: {e}",
                    if self.write { "write" } else { "read" }
                ))
            })?;
            let ns = s.elapsed().as_nanos() as u64;
            if lat.len() < MAX_LATENCY_SAMPLES / MT_THREADS {
                lat.push(ns);
            }
            ops += 1;
        }
        Ok(WorkerOut {
            ops,
            end: Instant::now(),
            latencies_ns: lat,
        })
    }
}

pub fn describe(test: TestId, file_mib: u64, seconds: f64) -> String {
    match test {
        TestId::SeqWrite => format!("write the {file_mib} MiB test file in 1 MiB blocks, then fsync (included in the time)"),
        TestId::SeqRead => format!("read the {file_mib} MiB test file in 1 MiB blocks"),
        TestId::RandRead => format!("random 4 KiB reads, queue depth 1, {seconds} s over the {file_mib} MiB test file"),
        TestId::RandWrite => format!("random 4 KiB writes, queue depth 1, {seconds} s over the {file_mib} MiB test file, then fsync (included in the time, not in the per-operation latency)"),
        TestId::RandReadMt => format!("random 4 KiB reads, {MT_THREADS} threads with queue depth 1 each, {seconds} s over the {file_mib} MiB test file"),
        TestId::RandWriteMt => format!("random 4 KiB writes, {MT_THREADS} threads with queue depth 1 each, {seconds} s over the {file_mib} MiB test file, then fsync (included in the time, not in the per-operation latency)"),
        _ => String::new(),
    }
}

pub fn probe(dir: &Path, want_direct: bool) -> std::result::Result<IoInfo, String> {
    let mut t = TempFile::create(dir, ALIGN as u64, want_direct)?;
    let io = t.io.clone();
    t.remove()?;
    Ok(io)
}

#[cfg(test)]
mod t {
    use super::*;

    #[test]
    fn device_paths_are_recognised() {
        for p in [
            "/dev/sda",
            "/dev",
            "/proc/self",
            "/sys/block",
            "\\\\.\\PhysicalDrive0",
            "//./C:",
            "\\\\?\\GLOBALROOT\\Device\\Harddisk0",
            "\\??\\C:",
            "\\\\?\\Volume{abc}\\",
        ] {
            assert!(device_path(p), "{p}");
        }
        for p in [
            "/home/x",
            "/tmp",
            "C:\\Temp",
            "\\\\?\\C:\\Temp",
            "\\\\?\\UNC\\srv\\share",
            "/devices",
            "D:\\dev",
        ] {
            assert!(!device_path(p), "{p}");
        }
    }

    #[test]
    fn aligned_buffers_are_aligned() {
        let b = AlignedBuf::new(SEQ_BLOCK);
        assert_eq!(b.as_ptr() as usize % ALIGN, 0);
        assert_eq!(b.len(), SEQ_BLOCK);
        assert!(b.iter().all(|x| *x == 0));
    }
}
