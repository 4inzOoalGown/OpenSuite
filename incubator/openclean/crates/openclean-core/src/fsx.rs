use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum VolumeClass {
    #[default]
    Local,
    Network,
    Userspace,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Volume {
    pub fs_type: String,
    pub class: VolumeClass,
    pub read_only: bool,
}

impl Volume {
    pub fn needs_confirmation(&self) -> bool {
        self.class != VolumeClass::Local
    }

    pub fn describe(&self) -> String {
        let what = match self.class {
            VolumeClass::Local => "a local file system",
            VolumeClass::Network => "a network file system",
            VolumeClass::Userspace => "a user-space (FUSE) file system",
            VolumeClass::Unknown => "a file system of unknown kind",
        };
        format!("{what} ({})", self.fs_type)
    }
}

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

pub const RETRIES: u32 = 5;

#[cfg(windows)]
const WIN_TRANSIENT: &[i32] = &[5, 32, 33];

pub fn transient(e: &io::Error) -> bool {
    #[cfg(windows)]
    if e.raw_os_error().is_some_and(|c| WIN_TRANSIENT.contains(&c)) {
        return true;
    }
    e.kind() == io::ErrorKind::ResourceBusy
}

pub fn retry<T>(mut f: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    let mut wait = 25;
    for _ in 0..RETRIES {
        match f() {
            Err(e) if transient(&e) => {
                std::thread::sleep(std::time::Duration::from_millis(wait));
                wait *= 2;
            }
            r => return r,
        }
    }
    f()
}

pub fn reason(e: &io::Error) -> String {
    #[cfg(windows)]
    match e.raw_os_error() {
        Some(32) | Some(33) => return format!("in use by another program (sharing violation: {e})"),
        Some(5) => {
            return format!(
                "access denied: no permission, read-only, or held open by another program such as an antivirus scanner ({e})"
            )
        }
        _ => {}
    }
    let what = match e.kind() {
        io::ErrorKind::PermissionDenied => "permission denied",
        io::ErrorKind::ReadOnlyFilesystem => "read-only file system",
        io::ErrorKind::ResourceBusy => "in use",
        io::ErrorKind::StorageFull => "no space left on the device",
        io::ErrorKind::NotFound => "no longer available",
        _ => return e.to_string(),
    };
    format!("{what} ({e})")
}

#[cfg(feature = "fault-injection")]
pub(crate) fn fault(point: &str) {
    if std::env::var("OPENCLEAN_FAULT").as_deref() == Ok(point) {
        std::process::abort();
    }
}

#[cfg(not(feature = "fault-injection"))]
pub(crate) fn fault(_: &str) {}

pub fn changed() -> io::Error {
    io::Error::other("it changed since it was checked")
}

pub fn is_changed(e: &io::Error) -> bool {
    e.kind() == io::ErrorKind::Other && e.to_string() == "it changed since it was checked"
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
    win::rename_path(src, dst)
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

#[cfg(target_os = "linux")]
fn linux_fs(t: u64) -> (&'static str, VolumeClass) {
    use VolumeClass::*;
    match t & 0xFFFF_FFFF {
        0x6969 => ("nfs", Network),
        0x517B => ("smb", Network),
        0xFF53_4D42 => ("cifs", Network),
        0xFE53_4D42 => ("smb2", Network),
        0x7375_7245 => ("coda", Network),
        0x5346_414F | 0x6B41_4653 => ("afs", Network),
        0x00C3_6400 => ("ceph", Network),
        0x0102_1997 => ("9p", Network),
        0x0BD0_0BD0 => ("lustre", Network),
        0x4750_4653 => ("gpfs", Network),
        0x6573_5546 => ("fuse", Userspace),
        0xEF53 => ("ext", Local),
        0x9123_683E => ("btrfs", Local),
        0x5846_5342 => ("xfs", Local),
        0x0102_1994 => ("tmpfs", Local),
        0x794C_7630 => ("overlay", Local),
        0x2FC1_2FC1 => ("zfs", Local),
        0x4D44 => ("vfat", Local),
        0x2011_BAB0 => ("exfat", Local),
        0x5346_544E | 0x7366_746E => ("ntfs", Local),
        0xF2F5_2010 => ("f2fs", Local),
        0x7371_7368 => ("squashfs", Local),
        0x3434 => ("nilfs", Local),
        0x9660 => ("iso9660", Local),
        0xF15F => ("ecryptfs", Local),
        0x5265_4973 => ("reiserfs", Local),
        0x3153_464A => ("jfs", Local),
        0x482B => ("hfsplus", Local),
        0x1501_3346 => ("udf", Local),
        0xCA45_1A4E => ("bcachefs", Local),
        0xE0F5_E1E2 => ("erofs", Local),
        0x8584_58F6 => ("ramfs", Local),
        _ => ("", Unknown),
    }
}

#[cfg(target_os = "linux")]
pub fn volume(path: &Path) -> io::Result<Volume> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    let c = CString::new(path.as_os_str().as_bytes())?;
    let mut s: libc::statfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statfs(c.as_ptr(), &mut s) } != 0 {
        return Err(io::Error::last_os_error());
    }
    let mut v: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(c.as_ptr(), &mut v) } != 0 {
        return Err(io::Error::last_os_error());
    }
    #[allow(clippy::unnecessary_cast)]
    let t = s.f_type as u64;
    let (name, class) = linux_fs(t);
    Ok(Volume {
        fs_type: if name.is_empty() {
            format!("0x{:x}", t & 0xFFFF_FFFF)
        } else {
            name.into()
        },
        class,
        read_only: v.f_flag & libc::ST_RDONLY != 0,
    })
}

#[cfg(target_os = "macos")]
pub fn volume(path: &Path) -> io::Result<Volume> {
    use std::ffi::{CStr, CString};
    use std::os::unix::ffi::OsStrExt;
    let c = CString::new(path.as_os_str().as_bytes())?;
    let mut s: libc::statfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statfs(c.as_ptr(), &mut s) } != 0 {
        return Err(io::Error::last_os_error());
    }
    let name = unsafe { CStr::from_ptr(s.f_fstypename.as_ptr()) }
        .to_string_lossy()
        .into_owned();
    let class = if name.contains("fuse") {
        VolumeClass::Userspace
    } else if s.f_flags & libc::MNT_LOCAL as u32 == 0 {
        VolumeClass::Network
    } else {
        VolumeClass::Local
    };
    Ok(Volume {
        fs_type: name,
        class,
        read_only: s.f_flags & libc::MNT_RDONLY as u32 != 0,
    })
}

#[cfg(windows)]
pub fn volume(path: &Path) -> io::Result<Volume> {
    win::volume(path)
}

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
pub fn volume(_path: &Path) -> io::Result<Volume> {
    Ok(Volume {
        fs_type: "unknown".into(),
        class: VolumeClass::Unknown,
        read_only: false,
    })
}

pub fn volume_near(path: &Path) -> io::Result<Volume> {
    let mut p = path;
    loop {
        match volume(p) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                p = p.parent().ok_or(e)?;
            }
            r => return r,
        }
    }
}

pub fn folds_case(dir: &Path) -> io::Result<bool> {
    let stamp = format!(
        "{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    );
    let a = dir.join(format!(".openclean-case-{stamp}-aB"));
    let b = dir.join(format!(".openclean-case-{stamp}-Ab"));
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&a)?;
    let r = fs::symlink_metadata(&b).is_ok();
    let _ = fs::remove_file(&a);
    Ok(r)
}

#[cfg(target_os = "linux")]
pub fn locked_inodes() -> HashSet<u64> {
    let Ok(t) = fs::read_to_string("/proc/locks") else {
        return HashSet::new();
    };
    t.lines()
        .flat_map(|l| l.split_whitespace())
        .filter(|w| w.matches(':').count() == 2)
        .filter_map(|w| w.rsplit(':').next()?.parse().ok())
        .collect()
}

#[cfg(not(target_os = "linux"))]
pub fn locked_inodes() -> HashSet<u64> {
    HashSet::new()
}

#[cfg(unix)]
pub fn lock_held(path: &Path, folder: bool, set: &HashSet<u64>) -> bool {
    use std::os::unix::fs::MetadataExt;
    if set.is_empty() {
        return false;
    }
    if fs::symlink_metadata(path).is_ok_and(|m| set.contains(&m.ino())) {
        return true;
    }
    folder
        && walk_files(path)
            .map(|v| v.iter().any(|(_, m)| set.contains(&m.ino())))
            .unwrap_or(false)
}

#[cfg(not(unix))]
pub fn lock_held(_path: &Path, _folder: bool, _set: &HashSet<u64>) -> bool {
    false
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
    Ok(hash_reader(&mut fs::File::open(path)?)?.0)
}

pub fn copy_file_hashed(src: &Path, dst: &Path, budget: &mut u64) -> io::Result<String> {
    let mut i = fs::File::open(src)?;
    let h = copy_stream_hashed(&mut i, dst, budget)?.0;
    if let Ok(t) = fs::metadata(src).and_then(|m| m.modified()) {
        let _ = fs::File::options()
            .write(true)
            .open(dst)
            .and_then(|f| f.set_modified(t));
    }
    Ok(h)
}

pub fn copy_stream_hashed(
    i: &mut impl Read,
    dst: &Path,
    budget: &mut u64,
) -> io::Result<(String, u64)> {
    use sha2::{Digest, Sha256};
    let mut o = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(dst)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    let mut n_all = 0u64;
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
        n_all += n as u64;
    }
    o.sync_all()?;
    Ok((hex::encode(h.finalize()), n_all))
}

pub fn hash_reader(r: &mut impl Read) -> io::Result<(String, u64)> {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    let mut total = 0u64;
    loop {
        let n = r.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
        total += n as u64;
    }
    Ok((hex::encode(h.finalize()), total))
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
pub mod win {
    use super::{Volume, VolumeClass};
    use std::ffi::OsStr;
    use std::io;
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::io::AsRawHandle;
    use std::path::Path;
    use windows_sys::Wdk::Storage::FileSystem::{
        FileRenameInformation, FileRenameInformationEx, NtSetInformationFile,
        FILE_INFORMATION_CLASS, FILE_RENAME_INFORMATION,
    };
    use windows_sys::Win32::Foundation::{
        CloseHandle, RtlNtStatusToDosError, HANDLE, INVALID_HANDLE_VALUE, NTSTATUS,
        STATUS_INVALID_INFO_CLASS, STATUS_INVALID_PARAMETER, STATUS_NOT_SUPPORTED,
    };
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, FileBasicInfo, FileDispositionInfo, GetDiskFreeSpaceExW, GetDriveTypeW,
        GetFileInformationByHandle, GetFileInformationByHandleEx, GetVolumeInformationW,
        GetVolumePathNameW, SetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION, DELETE,
        FILE_ATTRIBUTE_READONLY, FILE_BASIC_INFO, FILE_DISPOSITION_INFO,
        FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_READ_ATTRIBUTES,
        FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };
    use windows_sys::Win32::System::IO::IO_STATUS_BLOCK;

    const SYNCHRONIZE: u32 = 0x0010_0000;
    const FILE_TRAVERSE: u32 = 0x20;
    const FILE_ADD_FILE: u32 = 0x2;
    const FILE_ADD_SUBDIRECTORY: u32 = 0x4;
    const ATTR_DIRECTORY: u32 = 0x10;
    const ATTR_REPARSE: u32 = 0x400;
    const DRIVE_REMOTE: u32 = 4;
    const READ_ONLY_VOLUME: u32 = 0x0008_0000;

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct Ident {
        pub id: (u64, u64),
        pub links: u64,
        pub change: i64,
        pub attributes: u32,
    }

    fn wide(p: &Path) -> Vec<u16> {
        p.as_os_str().encode_wide().chain(Some(0)).collect()
    }

    struct Handle(HANDLE);

    impl Drop for Handle {
        fn drop(&mut self) {
            unsafe { CloseHandle(self.0) };
        }
    }

    fn open(path: &Path, access: u32) -> io::Result<Handle> {
        let w = wide(path);
        let h = unsafe {
            CreateFileW(
                w.as_ptr(),
                access,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                std::ptr::null(),
                OPEN_EXISTING,
                FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
                std::ptr::null_mut(),
            )
        };
        if h == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        Ok(Handle(h))
    }

    fn ident_of(h: HANDLE) -> io::Result<Ident> {
        unsafe {
            let mut info: BY_HANDLE_FILE_INFORMATION = std::mem::zeroed();
            if GetFileInformationByHandle(h, &mut info) == 0 {
                return Err(io::Error::last_os_error());
            }
            let mut basic: FILE_BASIC_INFO = std::mem::zeroed();
            let change = if GetFileInformationByHandleEx(
                h,
                FileBasicInfo,
                &mut basic as *mut FILE_BASIC_INFO as *mut core::ffi::c_void,
                std::mem::size_of::<FILE_BASIC_INFO>() as u32,
            ) != 0
            {
                basic.ChangeTime
            } else {
                0
            };
            let index = ((info.nFileIndexHigh as u64) << 32) | info.nFileIndexLow as u64;
            Ok(Ident {
                id: (info.dwVolumeSerialNumber as u64, index),
                links: info.nNumberOfLinks as u64,
                change,
                attributes: info.dwFileAttributes,
            })
        }
    }

    pub fn ident(path: &Path) -> io::Result<Ident> {
        let h = open(path, 0)?;
        ident_of(h.0)
    }

    pub fn ident_file(f: &std::fs::File) -> io::Result<Ident> {
        ident_of(f.as_raw_handle() as HANDLE)
    }

    pub fn identity(path: &Path) -> io::Result<(Option<(u64, u64)>, u64)> {
        let i = ident(path)?;
        Ok((Some(i.id), i.links))
    }

    pub fn delete_checked(path: &Path, check: &dyn Fn(&Ident) -> bool) -> io::Result<()> {
        let h = open(path, DELETE | FILE_READ_ATTRIBUTES)?;
        let i = ident_of(h.0)?;
        if !check(&i) {
            return Err(super::changed());
        }
        let d = FILE_DISPOSITION_INFO { DeleteFile: true };
        if unsafe {
            SetFileInformationByHandle(
                h.0,
                FileDispositionInfo,
                &d as *const FILE_DISPOSITION_INFO as *const core::ffi::c_void,
                std::mem::size_of::<FILE_DISPOSITION_INFO>() as u32,
            )
        } == 0
        {
            let e = io::Error::last_os_error();
            if e.raw_os_error() == Some(5) && i.attributes & FILE_ATTRIBUTE_READONLY != 0 {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    "the file is read-only",
                ));
            }
            return Err(e);
        }
        Ok(())
    }

    fn set_rename(
        h: HANDLE,
        root: HANDLE,
        name: &[u16],
        class: FILE_INFORMATION_CLASS,
    ) -> Result<(), NTSTATUS> {
        let head = std::mem::offset_of!(FILE_RENAME_INFORMATION, FileName);
        let len = (head + name.len() * 2).max(std::mem::size_of::<FILE_RENAME_INFORMATION>());
        let mut buf = vec![0u64; len.div_ceil(8)];
        let info = buf.as_mut_ptr() as *mut FILE_RENAME_INFORMATION;
        unsafe {
            (*info).Anonymous.Flags = 0;
            (*info).RootDirectory = root;
            (*info).FileNameLength = (name.len() * 2) as u32;
            std::ptr::copy_nonoverlapping(
                name.as_ptr(),
                std::ptr::addr_of_mut!((*info).FileName) as *mut u16,
                name.len(),
            );
            let mut iosb: IO_STATUS_BLOCK = std::mem::zeroed();
            let st = NtSetInformationFile(
                h,
                &mut iosb,
                info as *const core::ffi::c_void,
                len as u32,
                class,
            );
            if st < 0 {
                Err(st)
            } else {
                Ok(())
            }
        }
    }

    fn nt_error(st: NTSTATUS) -> io::Error {
        io::Error::from_raw_os_error(unsafe { RtlNtStatusToDosError(st) } as i32)
    }

    fn unsupported(st: NTSTATUS) -> bool {
        st == STATUS_INVALID_INFO_CLASS
            || st == STATUS_NOT_SUPPORTED
            || st == STATUS_INVALID_PARAMETER
    }

    pub fn rename_by_handle(
        src: &Path,
        dst_dir: &Path,
        dst_name: &OsStr,
        between: &dyn Fn() -> io::Result<()>,
        check: &dyn Fn(&Ident) -> bool,
        dir_check: &dyn Fn(&Ident) -> bool,
    ) -> io::Result<()> {
        let name: Vec<u16> = dst_name.encode_wide().collect();
        if name.is_empty() || name.iter().any(|&c| c == b'\\' as u16 || c == b'/' as u16) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "not a plain name",
            ));
        }
        let h = open(src, DELETE | FILE_READ_ATTRIBUTES | SYNCHRONIZE)?;
        if !check(&ident_of(h.0)?) {
            return Err(super::changed());
        }
        let d = open(
            dst_dir,
            FILE_TRAVERSE
                | FILE_ADD_FILE
                | FILE_ADD_SUBDIRECTORY
                | FILE_READ_ATTRIBUTES
                | SYNCHRONIZE,
        )?;
        let di = ident_of(d.0)?;
        if di.attributes & ATTR_DIRECTORY == 0
            || di.attributes & ATTR_REPARSE != 0
            || !dir_check(&di)
        {
            return Err(super::changed());
        }
        between()?;
        match set_rename(h.0, d.0, &name, FileRenameInformationEx) {
            Err(st) if unsupported(st) => match set_rename(h.0, d.0, &name, FileRenameInformation) {
                Err(st) if unsupported(st) => Err(io::Error::new(
                    io::ErrorKind::Unsupported,
                    "this volume does not support moving an opened file by its handle; nothing was moved",
                )),
                r => r.map_err(nt_error),
            },
            r => r.map_err(nt_error),
        }
    }

    pub fn rename_path(src: &Path, dst: &Path) -> io::Result<()> {
        let name = dst
            .file_name()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "no file name"))?;
        let parent = dst
            .parent()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "no parent folder"))?;
        rename_by_handle(src, parent, name, &|| Ok(()), &|_| true, &|_| true)
    }

    pub fn volume(path: &Path) -> io::Result<Volume> {
        let w = wide(path);
        let mut root = vec![0u16; 1024];
        if unsafe { GetVolumePathNameW(w.as_ptr(), root.as_mut_ptr(), root.len() as u32) } == 0 {
            return Err(io::Error::last_os_error());
        }
        let kind = unsafe { GetDriveTypeW(root.as_ptr()) };
        let mut flags = 0u32;
        let mut fsname = vec![0u16; 64];
        let ok = unsafe {
            GetVolumeInformationW(
                root.as_ptr(),
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                &mut flags,
                fsname.as_mut_ptr(),
                fsname.len() as u32,
            )
        } != 0;
        let end = fsname.iter().position(|&c| c == 0).unwrap_or(fsname.len());
        Ok(Volume {
            fs_type: if ok {
                String::from_utf16_lossy(&fsname[..end])
            } else {
                "unknown".into()
            },
            class: match kind {
                DRIVE_REMOTE => VolumeClass::Network,
                0 | 1 => VolumeClass::Unknown,
                _ => VolumeClass::Local,
            },
            read_only: ok && flags & READ_ONLY_VOLUME != 0,
        })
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
