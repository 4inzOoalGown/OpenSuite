use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Meta {
    pub id: Option<(u64, u64)>,
    pub links: u64,
    pub mtime_ns: i64,
    pub reparse: bool,
    pub placeholder: bool,
}

pub fn mtime_ns(m: &fs::Metadata) -> i64 {
    m.modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_nanos().min(i64::MAX as u128) as i64)
        .unwrap_or(0)
}

#[cfg(unix)]
pub fn meta(_path: &Path, m: &fs::Metadata) -> Meta {
    use std::os::unix::fs::MetadataExt;
    Meta {
        id: Some((m.dev(), m.ino())),
        links: m.nlink(),
        mtime_ns: mtime_ns(m),
        reparse: m.file_type().is_symlink(),
        placeholder: false,
    }
}

#[cfg(windows)]
pub fn meta(path: &Path, m: &fs::Metadata) -> Meta {
    use std::os::windows::fs::MetadataExt;
    let attr = m.file_attributes();
    let (id, links) = win::identity(path).unwrap_or((None, 1));
    Meta {
        id,
        links,
        mtime_ns: mtime_ns(m),
        reparse: attr & 0x400 != 0 || m.file_type().is_symlink(),
        placeholder: attr & (0x1000 | 0x40000 | 0x400000) != 0,
    }
}

#[cfg(not(any(unix, windows)))]
pub fn meta(_path: &Path, m: &fs::Metadata) -> Meta {
    Meta {
        id: None,
        links: 1,
        mtime_ns: mtime_ns(m),
        reparse: m.file_type().is_symlink(),
        placeholder: false,
    }
}

#[cfg(unix)]
pub fn owned(m: &fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    m.uid() == unsafe { libc::geteuid() }
}

#[cfg(not(unix))]
pub fn owned(_m: &fs::Metadata) -> bool {
    true
}

pub fn id_string(id: Option<(u64, u64)>) -> Option<String> {
    id.map(|(a, b)| format!("{a:x}:{b:x}"))
}

pub fn volume_of(path: &Path) -> Option<u64> {
    let m = fs::symlink_metadata(path).ok()?;
    meta(path, &m).id.map(|(v, _)| v)
}

#[cfg(target_os = "linux")]
pub fn rename_noreplace(src: &Path, dst: &Path) -> io::Result<()> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    let s = CString::new(src.as_os_str().as_bytes())?;
    let d = CString::new(dst.as_os_str().as_bytes())?;
    let r = unsafe {
        libc::renameat2(
            libc::AT_FDCWD,
            s.as_ptr(),
            libc::AT_FDCWD,
            d.as_ptr(),
            libc::RENAME_NOREPLACE,
        )
    };
    if r == 0 {
        return Ok(());
    }
    let e = io::Error::last_os_error();
    match e.raw_os_error() {
        Some(libc::EINVAL) | Some(libc::ENOSYS) => fallback_noreplace(src, dst),
        _ => Err(e),
    }
}

#[cfg(target_os = "macos")]
pub fn rename_noreplace(src: &Path, dst: &Path) -> io::Result<()> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    let s = CString::new(src.as_os_str().as_bytes())?;
    let d = CString::new(dst.as_os_str().as_bytes())?;
    if unsafe { libc::renamex_np(s.as_ptr(), d.as_ptr(), libc::RENAME_EXCL) } == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

#[cfg(windows)]
pub fn rename_noreplace(src: &Path, dst: &Path) -> io::Result<()> {
    win::move_noreplace(src, dst)
}

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
pub fn rename_noreplace(src: &Path, dst: &Path) -> io::Result<()> {
    fallback_noreplace(src, dst)
}

#[allow(dead_code)]
fn fallback_noreplace(src: &Path, dst: &Path) -> io::Result<()> {
    if fs::symlink_metadata(dst).is_ok() {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "destination exists",
        ));
    }
    let m = fs::symlink_metadata(src)?;
    if m.is_file() {
        fs::hard_link(src, dst)?;
        fs::remove_file(src)
    } else {
        fs::rename(src, dst)
    }
}

#[cfg(unix)]
pub fn free_space(path: &Path) -> io::Result<u64> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    let c = CString::new(path.as_os_str().as_bytes())?;
    let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(c.as_ptr(), &mut s) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(s.f_bavail as u64 * s.f_frsize as u64)
}

#[cfg(windows)]
pub fn free_space(path: &Path) -> io::Result<u64> {
    win::free_space(path)
}

#[cfg(not(any(unix, windows)))]
pub fn free_space(_path: &Path) -> io::Result<u64> {
    Err(io::Error::other("free space unknown on this platform"))
}

pub fn sync_dir(dir: &Path) {
    #[cfg(unix)]
    if let Ok(f) = fs::File::open(dir) {
        let _ = f.sync_all();
    }
    #[cfg(not(unix))]
    let _ = dir;
}

pub fn write_durable(path: &Path, data: &[u8]) -> io::Result<()> {
    let tmp = path.with_extension("tmp");
    {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(data)?;
        f.sync_all()?;
    }
    fs::rename(&tmp, path)?;
    if let Some(p) = path.parent() {
        sync_dir(p);
    }
    Ok(())
}

pub fn hash_file(path: &Path) -> io::Result<String> {
    use sha2::{Digest, Sha256};
    let mut f = fs::File::open(path)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(hex::encode(h.finalize()))
}

pub fn copy_file_hashed(src: &Path, dst: &Path, budget: &mut u64) -> io::Result<String> {
    use sha2::{Digest, Sha256};
    let mut i = fs::File::open(src)?;
    let mut o = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(dst)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = i.read(&mut buf)?;
        if n == 0 {
            break;
        }
        *budget = budget
            .checked_sub(n as u64)
            .ok_or_else(|| io::Error::other("it grew while it was being copied"))?;
        h.update(&buf[..n]);
        o.write_all(&buf[..n])?;
    }
    o.sync_all()?;
    drop(o);
    if let Ok(m) = fs::metadata(src) {
        if let Ok(t) = m.modified() {
            let _ = fs::File::options()
                .write(true)
                .open(dst)
                .and_then(|f| f.set_modified(t));
        }
    }
    Ok(hex::encode(h.finalize()))
}

pub fn walk_files(root: &Path) -> io::Result<Vec<(PathBuf, fs::Metadata)>> {
    let mut out = vec![];
    let mut stack = vec![root.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in fs::read_dir(&d)? {
            let p = e?.path();
            let m = fs::symlink_metadata(&p)?;
            if m.is_dir() && !meta(&p, &m).reparse {
                stack.push(p.clone());
            }
            out.push((p, m));
        }
    }
    Ok(out)
}

pub fn remove_tree(path: &Path, fault: &mut dyn FnMut(usize)) -> io::Result<()> {
    let m = fs::symlink_metadata(path)?;
    if !m.is_dir() || meta(path, &m).reparse {
        return remove_entry(path, &m);
    }
    #[cfg(feature = "fault-injection")]
    if let Some(first) = fs::read_dir(path)?.next() {
        let p = first?.path();
        let m = fs::symlink_metadata(&p)?;
        if m.is_dir() && !meta(&p, &m).reparse {
            fs::remove_dir_all(&p)?;
        } else {
            remove_entry(&p, &m)?;
        }
        fault(0);
    }
    #[cfg(not(feature = "fault-injection"))]
    let _ = fault;
    fs::remove_dir_all(path)
}

fn remove_entry(p: &Path, m: &fs::Metadata) -> io::Result<()> {
    if m.is_dir() && !meta(p, m).reparse {
        fs::remove_dir(p)
    } else if m.is_dir() {
        fs::remove_dir(p).or_else(|_| fs::remove_file(p))
    } else {
        fs::remove_file(p)
    }
}

#[cfg(windows)]
mod win {
    use std::io;
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, GetDiskFreeSpaceExW, GetFileInformationByHandle, MoveFileExW,
        BY_HANDLE_FILE_INFORMATION, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
        FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };

    fn wide(p: &Path) -> Vec<u16> {
        p.as_os_str().encode_wide().chain(Some(0)).collect()
    }

    pub fn identity(path: &Path) -> io::Result<(Option<(u64, u64)>, u64)> {
        let w = wide(path);
        unsafe {
            let h = CreateFileW(
                w.as_ptr(),
                0,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                std::ptr::null(),
                OPEN_EXISTING,
                FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
                std::ptr::null_mut(),
            );
            if h == INVALID_HANDLE_VALUE {
                return Err(io::Error::last_os_error());
            }
            let mut info: BY_HANDLE_FILE_INFORMATION = std::mem::zeroed();
            let ok = GetFileInformationByHandle(h, &mut info);
            CloseHandle(h);
            if ok == 0 {
                return Err(io::Error::last_os_error());
            }
            let index = ((info.nFileIndexHigh as u64) << 32) | info.nFileIndexLow as u64;
            Ok((
                Some((info.dwVolumeSerialNumber as u64, index)),
                info.nNumberOfLinks as u64,
            ))
        }
    }

    pub fn move_noreplace(src: &Path, dst: &Path) -> io::Result<()> {
        let (s, d) = (wide(src), wide(dst));
        if unsafe { MoveFileExW(s.as_ptr(), d.as_ptr(), 0) } == 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(())
        }
    }

    pub fn free_space(path: &Path) -> io::Result<u64> {
        let w = wide(path);
        let mut avail = 0u64;
        if unsafe {
            GetDiskFreeSpaceExW(
                w.as_ptr(),
                &mut avail,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        Ok(avail)
    }
}
