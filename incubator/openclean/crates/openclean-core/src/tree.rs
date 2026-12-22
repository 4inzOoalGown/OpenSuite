use crate::fsx::{self, changed};
use std::collections::{BTreeMap, HashMap};
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    File,
    Dir,
    Link,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Info {
    pub kind: Kind,
    pub size: u64,
    pub id: Option<(u64, u64)>,
    pub mtime_ns: i64,
    pub ctime_ns: i64,
    pub mode: u32,
    pub links: u64,
    pub placeholder: bool,
    pub owned: bool,
}

impl Info {
    pub fn same_object(&self, o: &Info) -> bool {
        self.kind == o.kind && self.id.is_some() && self.id == o.id
    }

    pub fn unchanged(&self, o: &Info) -> bool {
        self.same_object(o)
            && (self.kind == Kind::Dir
                || (self.size == o.size
                    && self.mtime_ns == o.mtime_ns
                    && self.ctime_ns == o.ctime_ns))
    }
}

pub type Probe<'a> = &'a dyn Fn(&str, &Path) -> io::Result<()>;

pub fn no_probe(_: &str, _: &Path) -> io::Result<()> {
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Node {
    pub kind: Kind,
    pub size: u64,
    pub sha256: Option<String>,
    pub target: Option<PathBuf>,
    pub info: Info,
}

pub type Manifest = BTreeMap<PathBuf, Node>;

fn same_node(a: &Node, b: &Node) -> bool {
    a.kind == b.kind && a.size == b.size && a.sha256 == b.sha256 && a.target == b.target
}

pub fn same_content(a: &Manifest, b: &Manifest) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|((ka, na), (kb, nb))| ka == kb && same_node(na, nb))
}

pub fn covered(part: &Manifest, full: &Manifest) -> bool {
    part.iter()
        .all(|(k, n)| full.get(k).is_some_and(|f| same_node(n, f)))
}

pub fn digest(m: &Manifest) -> String {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    for (rel, n) in m {
        let k = match n.kind {
            Kind::File => "f",
            Kind::Dir => "d",
            Kind::Link => "l",
            Kind::Other => "o",
        };
        h.update(rel.to_string_lossy().as_bytes());
        h.update([0]);
        h.update(k.as_bytes());
        h.update(n.size.to_le_bytes());
        h.update(n.sha256.as_deref().unwrap_or("").as_bytes());
        h.update([0]);
        if let Some(t) = &n.target {
            h.update(t.to_string_lossy().as_bytes());
        }
        h.update([1]);
    }
    hex::encode(h.finalize())
}

pub fn meta_digest(m: &Manifest) -> String {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    for (rel, n) in m {
        h.update(rel.to_string_lossy().as_bytes());
        h.update([0]);
        h.update(format!("{:?}", n.kind).as_bytes());
        h.update(n.info.size.to_le_bytes());
        h.update(n.info.mtime_ns.to_le_bytes());
        let (a, b) = n.info.id.unwrap_or((0, 0));
        h.update(a.to_le_bytes());
        h.update(b.to_le_bytes());
        if let Some(t) = &n.target {
            h.update(t.to_string_lossy().as_bytes());
        }
        h.update([1]);
    }
    hex::encode(h.finalize())
}

pub fn listing_at(path: &Path) -> io::Result<Manifest> {
    let (d, n) = split(path)?;
    listing(&d, &n)
}

pub fn listing(dir: &Dir, name: &OsStr) -> io::Result<Manifest> {
    let mut m = Manifest::new();
    list(dir, name, PathBuf::new(), &mut m)?;
    Ok(m)
}

fn list(dir: &Dir, name: &OsStr, rel: PathBuf, m: &mut Manifest) -> io::Result<()> {
    let info = dir.stat(name)?;
    let target = match info.kind {
        Kind::Link => Some(dir.readlink(name)?),
        _ => None,
    };
    m.insert(
        rel.clone(),
        Node {
            kind: info.kind,
            size: if info.kind == Kind::File {
                info.size
            } else {
                0
            },
            sha256: None,
            target,
            info,
        },
    );
    if info.kind == Kind::Dir {
        let sub = dir.sub(name)?;
        if !sub.info()?.same_object(&info) {
            return Err(changed());
        }
        for n in sub.entries()? {
            list(&sub, &n, rel.join(&n), m)?;
        }
    }
    Ok(())
}

pub fn case_collision(names: &[OsString]) -> bool {
    let mut seen = std::collections::HashSet::new();
    names
        .iter()
        .any(|n| !seen.insert(n.to_string_lossy().to_lowercase()))
}

pub fn split(path: &Path) -> io::Result<(Dir, OsString)> {
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "no file name"))?;
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    Ok((Dir::open(parent)?, name.to_os_string()))
}

pub fn manifest_at(path: &Path) -> io::Result<Manifest> {
    let (d, n) = split(path)?;
    manifest(&d, &n)
}

pub fn manifest(dir: &Dir, name: &OsStr) -> io::Result<Manifest> {
    let mut m = Manifest::new();
    scan(dir, name, PathBuf::new(), &mut m)?;
    Ok(m)
}

fn scan(dir: &Dir, name: &OsStr, rel: PathBuf, m: &mut Manifest) -> io::Result<()> {
    let info = dir.stat(name)?;
    let node = match info.kind {
        Kind::File => {
            let (mut f, opened) = fsx::retry(|| dir.open_file(name))?;
            if !opened.same_object(&info) {
                return Err(changed());
            }
            let (sha, n) = fsx::hash_reader(&mut f)?;
            if n != info.size || !dir.stat(name)?.unchanged(&info) {
                return Err(changed());
            }
            Node {
                kind: Kind::File,
                size: n,
                sha256: Some(sha),
                target: None,
                info,
            }
        }
        Kind::Dir => {
            let sub = dir.sub(name)?;
            if !sub.info()?.same_object(&info) {
                return Err(changed());
            }
            m.insert(
                rel.clone(),
                Node {
                    kind: Kind::Dir,
                    size: 0,
                    sha256: None,
                    target: None,
                    info,
                },
            );
            for n in sub.entries()? {
                scan(&sub, &n, rel.join(&n), m)?;
            }
            return Ok(());
        }
        Kind::Link => Node {
            kind: Kind::Link,
            size: 0,
            sha256: None,
            target: Some(dir.readlink(name)?),
            info,
        },
        Kind::Other => Node {
            kind: Kind::Other,
            size: 0,
            sha256: None,
            target: None,
            info,
        },
    };
    m.insert(rel, node);
    Ok(())
}

fn set_times(dst: &Path, info: &Info) {
    if info.mtime_ns > 0 {
        let t = std::time::UNIX_EPOCH + std::time::Duration::from_nanos(info.mtime_ns as u64);
        let _ = fs::File::options()
            .write(true)
            .open(dst)
            .and_then(|f| f.set_modified(t));
    }
}

#[cfg(unix)]
fn set_mode(f: &fs::File, info: &Info) {
    use std::os::unix::fs::PermissionsExt;
    let _ = f.set_permissions(fs::Permissions::from_mode(info.mode & 0o777));
}

#[cfg(not(unix))]
fn set_mode(_f: &fs::File, _info: &Info) {}

pub struct CopyCtx<'a> {
    pub budget: u64,
    pub probe: Probe<'a>,
    pub fold_case: bool,
    first: bool,
}

impl<'a> CopyCtx<'a> {
    pub fn new(budget: u64, probe: Probe<'a>, fold_case: bool) -> CopyCtx<'a> {
        CopyCtx {
            budget,
            probe,
            fold_case,
            first: true,
        }
    }
}

pub fn copy_out(dir: &Dir, name: &OsStr, dst: &Path, cx: &mut CopyCtx) -> io::Result<Manifest> {
    let mut m = Manifest::new();
    copy_walk(dir, name, dst, PathBuf::new(), &mut m, cx)?;
    Ok(m)
}

fn copy_walk(
    dir: &Dir,
    name: &OsStr,
    dst: &Path,
    rel: PathBuf,
    m: &mut Manifest,
    cx: &mut CopyCtx,
) -> io::Result<()> {
    let info = dir.stat(name)?;
    if info.placeholder {
        return Err(io::Error::other("contains an online-only file"));
    }
    match info.kind {
        Kind::Link => Err(io::Error::other("contains a link or junction")),
        Kind::Other => Err(io::Error::other("contains a special file")),
        Kind::File => {
            let at = dir.path().join(name);
            let (mut f, opened) = fsx::retry(|| {
                (cx.probe)("copy-open", &at)?;
                dir.open_file(name)
            })?;
            if !opened.same_object(&info) {
                return Err(changed());
            }
            let (sha, n) = fsx::copy_stream_hashed(&mut f, dst, &mut cx.budget)?;
            if let Ok(o) = fs::File::options().write(true).open(dst) {
                set_mode(&o, &info);
            }
            set_times(dst, &info);
            if std::mem::take(&mut cx.first) {
                fsx::fault("mid-copy");
            }
            if fsx::hash_file(dst)? != sha {
                return Err(io::Error::other("the copy does not match the original"));
            }
            if n != info.size || !dir.stat(name)?.unchanged(&info) {
                return Err(io::Error::other("it changed while it was being copied"));
            }
            m.insert(
                rel,
                Node {
                    kind: Kind::File,
                    size: n,
                    sha256: Some(sha),
                    target: None,
                    info,
                },
            );
            Ok(())
        }
        Kind::Dir => {
            let sub = dir.sub(name)?;
            if !sub.info()?.same_object(&info) {
                return Err(changed());
            }
            fs::create_dir(dst)?;
            m.insert(
                rel.clone(),
                Node {
                    kind: Kind::Dir,
                    size: 0,
                    sha256: None,
                    target: None,
                    info,
                },
            );
            let names = sub.entries()?;
            if cx.fold_case && case_collision(&names) {
                return Err(io::Error::other(
                    "it holds names that differ only in upper and lower case, and the quarantine volume does not tell them apart",
                ));
            }
            for n in names {
                copy_walk(&sub, &n, &dst.join(&n), rel.join(&n), m, cx)?;
            }
            fsx::sync_dir(dst);
            Ok(())
        }
    }
}

fn open_rel<'a>(
    cache: &'a mut HashMap<PathBuf, Dir>,
    top: &Dir,
    name: &OsStr,
    prel: &Path,
    m: Option<&Manifest>,
) -> io::Result<&'a Dir> {
    if !cache.contains_key(prel) {
        let d = match prel.parent() {
            None => top.sub(name)?,
            Some(pp) => {
                let last = prel.file_name().ok_or_else(changed)?.to_os_string();
                let parent = open_rel(cache, top, name, pp, m)?;
                parent.sub(&last)?
            }
        };
        if let Some(m) = m {
            let want = m.get(prel).ok_or_else(changed)?;
            if !d.info()?.same_object(&want.info) {
                return Err(changed());
            }
        }
        cache.insert(prel.to_path_buf(), d);
    }
    Ok(&cache[prel])
}

#[derive(Debug)]
pub struct Partial {
    pub removed: usize,
    pub error: io::Error,
}

pub fn remove_verified(dir: &Dir, name: &OsStr, m: &Manifest, probe: Probe) -> Result<(), Partial> {
    let mut cache = HashMap::new();
    let mut removed = 0;
    for (rel, node) in m.iter().rev() {
        let r = (|| -> io::Result<()> {
            let (parent, last) = match rel.parent() {
                None => (dir, name.to_os_string()),
                Some(pp) => (
                    open_rel(&mut cache, dir, name, pp, Some(m))?,
                    rel.file_name().ok_or_else(changed)?.to_os_string(),
                ),
            };
            let at = parent.path().join(&last);
            fsx::retry(|| {
                probe("unlink", &at)?;
                parent.remove_checked(&last, &node.info, probe)
            })
        })();
        if let Some(d) = cache.remove(rel.as_path()) {
            drop(d);
        }
        match r {
            Ok(()) => {
                removed += 1;
                if removed == 1 {
                    fsx::fault("mid-source-removal");
                }
            }
            Err(error) => return Err(Partial { removed, error }),
        }
    }
    Ok(())
}

pub fn put_back(dir: &Dir, name: &OsStr, m: &Manifest, copy: &Path) -> io::Result<()> {
    let mut cache = HashMap::new();
    let mut made = 0;
    for (rel, node) in m {
        let (parent, last) = match rel.parent() {
            None => (dir, name.to_os_string()),
            Some(pp) => (
                open_rel(&mut cache, dir, name, pp, None)?,
                rel.file_name().ok_or_else(changed)?.to_os_string(),
            ),
        };
        if parent.stat(&last).is_ok() {
            continue;
        }
        match node.kind {
            Kind::Dir => parent.mkdir(&last)?,
            Kind::File => {
                let src = if rel.as_os_str().is_empty() {
                    copy.to_path_buf()
                } else {
                    copy.join(rel)
                };
                let mut i = fs::File::open(&src)?;
                let mut o = parent.create(&last)?;
                io::copy(&mut i, &mut o)?;
                set_mode(&o, &node.info);
                o.sync_all()?;
                drop(o);
                set_times(&parent.path().join(&last), &node.info);
            }
            _ => {
                return Err(io::Error::other(
                    "a link or special file cannot be put back",
                ))
            }
        }
        made += 1;
        if made == 1 {
            fsx::fault("mid-rollback");
        }
    }
    fsx::sync_dir(dir.path());
    Ok(())
}

#[cfg(unix)]
mod imp {
    use super::{Info, Kind, Probe};
    use rustix::fs::{self as rfs, AtFlags, FileType, Mode, OFlags, CWD};
    use std::ffi::{OsStr, OsString};
    use std::fs;
    use std::io;
    use std::os::fd::OwnedFd;
    use std::os::unix::ffi::OsStrExt;
    use std::path::{Component, Path, PathBuf};

    pub struct Dir {
        fd: OwnedFd,
        path: PathBuf,
    }

    #[allow(clippy::unnecessary_cast)]
    fn info(s: &rfs::Stat) -> Info {
        let ft = FileType::from_raw_mode(s.st_mode as _);
        let kind = match ft {
            FileType::RegularFile => Kind::File,
            FileType::Directory => Kind::Dir,
            FileType::Symlink => Kind::Link,
            _ => Kind::Other,
        };
        Info {
            kind,
            size: s.st_size as u64,
            id: Some((s.st_dev as u64, s.st_ino as u64)),
            mtime_ns: (s.st_mtime as i64)
                .saturating_mul(1_000_000_000)
                .saturating_add(s.st_mtime_nsec as i64),
            ctime_ns: (s.st_ctime as i64)
                .saturating_mul(1_000_000_000)
                .saturating_add(s.st_ctime_nsec as i64),
            mode: s.st_mode as u32,
            links: s.st_nlink as u64,
            placeholder: false,
            owned: s.st_uid as u32 == unsafe { libc::geteuid() },
        }
    }

    #[cfg(any(target_os = "linux", target_os = "android"))]
    fn walk_flags() -> OFlags {
        OFlags::PATH | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC
    }

    #[cfg(not(any(target_os = "linux", target_os = "android")))]
    fn walk_flags() -> OFlags {
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC
    }

    impl Dir {
        pub fn open(path: &Path) -> io::Result<Dir> {
            let fd = rfs::openat(
                CWD,
                path,
                OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
                Mode::empty(),
            )?;
            Ok(Dir {
                fd,
                path: path.to_path_buf(),
            })
        }

        pub fn open_nofollow(real: &Path) -> io::Result<Dir> {
            if !real.has_root() {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "not an absolute path",
                ));
            }
            let mut fd = rfs::openat(
                CWD,
                "/",
                OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
                Mode::empty(),
            )?;
            for c in real.components() {
                match c {
                    Component::RootDir => {}
                    Component::Normal(n) => fd = rfs::openat(&fd, n, walk_flags(), Mode::empty())?,
                    _ => {
                        return Err(io::Error::new(
                            io::ErrorKind::InvalidInput,
                            "not a resolved path",
                        ))
                    }
                }
            }
            Ok(Dir {
                fd,
                path: real.to_path_buf(),
            })
        }

        pub fn path(&self) -> &Path {
            &self.path
        }

        pub fn info(&self) -> io::Result<Info> {
            Ok(info(&rfs::fstat(&self.fd)?))
        }

        pub fn stat(&self, name: &OsStr) -> io::Result<Info> {
            Ok(info(&rfs::statat(
                &self.fd,
                name,
                AtFlags::SYMLINK_NOFOLLOW,
            )?))
        }

        pub fn step(&self, name: &OsStr) -> io::Result<Dir> {
            let fd = rfs::openat(&self.fd, name, walk_flags(), Mode::empty())?;
            Ok(Dir {
                fd,
                path: self.path.join(name),
            })
        }

        pub fn sub(&self, name: &OsStr) -> io::Result<Dir> {
            let fd = rfs::openat(
                &self.fd,
                name,
                OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
                Mode::empty(),
            )?;
            Ok(Dir {
                fd,
                path: self.path.join(name),
            })
        }

        pub fn entries(&self) -> io::Result<Vec<OsString>> {
            let mut out = vec![];
            for e in rfs::Dir::read_from(&self.fd)? {
                let e = e?;
                let n = e.file_name().to_bytes();
                if n != b"." && n != b".." {
                    out.push(OsStr::from_bytes(n).to_os_string());
                }
            }
            Ok(out)
        }

        pub fn each(&self, f: &mut dyn FnMut(&OsStr) -> bool) -> io::Result<()> {
            let fd = rfs::openat(
                &self.fd,
                ".",
                OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
                Mode::empty(),
            )?;
            for e in rfs::Dir::new(fd)? {
                let e = e?;
                let n = e.file_name().to_bytes();
                if n != b"." && n != b".." && !f(OsStr::from_bytes(n)) {
                    break;
                }
            }
            Ok(())
        }

        pub fn open_file(&self, name: &OsStr) -> io::Result<(fs::File, Info)> {
            let fd = rfs::openat(
                &self.fd,
                name,
                OFlags::RDONLY
                    | OFlags::NOFOLLOW
                    | OFlags::CLOEXEC
                    | OFlags::NONBLOCK
                    | OFlags::NOCTTY,
                Mode::empty(),
            )?;
            let i = info(&rfs::fstat(&fd)?);
            if i.kind != Kind::File {
                return Err(super::changed());
            }
            Ok((fs::File::from(fd), i))
        }

        pub fn readlink(&self, name: &OsStr) -> io::Result<PathBuf> {
            let t = rfs::readlinkat(&self.fd, name, Vec::new())?;
            Ok(PathBuf::from(OsStr::from_bytes(t.as_bytes())))
        }

        pub fn remove_checked(&self, name: &OsStr, expect: &Info, probe: Probe) -> io::Result<()> {
            let now = self.stat(name)?;
            if !now.unchanged(expect) {
                return Err(super::changed());
            }
            probe("unlink-window", &self.path.join(name))?;
            let flags = if now.kind == Kind::Dir {
                AtFlags::REMOVEDIR
            } else {
                AtFlags::empty()
            };
            Ok(rfs::unlinkat(&self.fd, name, flags)?)
        }

        pub fn mkdir(&self, name: &OsStr) -> io::Result<()> {
            Ok(rfs::mkdirat(&self.fd, name, Mode::from_raw_mode(0o755))?)
        }

        pub fn mkdir_private(&self, name: &OsStr) -> io::Result<Dir> {
            rfs::mkdirat(&self.fd, name, Mode::from_raw_mode(0o700))?;
            let made = self.stat(name)?;
            let d = self.sub(name)?;
            let i = d.info()?;
            if !i.same_object(&made) || !i.owned || i.mode & 0o077 != 0 {
                return Err(super::changed());
            }
            Ok(d)
        }

        pub fn rmdir(&self, name: &OsStr) -> io::Result<()> {
            Ok(rfs::unlinkat(&self.fd, name, AtFlags::REMOVEDIR)?)
        }

        pub fn create(&self, name: &OsStr) -> io::Result<fs::File> {
            let fd = rfs::openat(
                &self.fd,
                name,
                OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC,
                Mode::from_raw_mode(0o600),
            )?;
            Ok(fs::File::from(fd))
        }

        pub fn rename(
            &self,
            name: &OsStr,
            to: &Dir,
            to_name: &OsStr,
            expect: Option<&Info>,
            probe: Probe,
        ) -> io::Result<()> {
            if let Some(e) = expect {
                if !self.stat(name)?.unchanged(e) {
                    return Err(super::changed());
                }
            }
            probe("rename-window", &self.path.join(name))?;
            #[cfg(any(target_os = "linux", target_os = "android", target_os = "macos"))]
            match rfs::renameat_with(&self.fd, name, &to.fd, to_name, rfs::RenameFlags::NOREPLACE) {
                Err(rustix::io::Errno::INVAL) | Err(rustix::io::Errno::NOSYS) => {}
                r => return Ok(r?),
            }
            if to.stat(to_name).is_ok() {
                return Err(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    "destination exists",
                ));
            }
            Ok(rfs::renameat(&self.fd, name, &to.fd, to_name)?)
        }
    }
}

#[cfg(windows)]
mod imp {
    use super::{Info, Kind, Probe};
    use crate::fsx::{self, win};
    use std::ffi::{OsStr, OsString};
    use std::fs;
    use std::io;
    use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
    use std::path::{Component, Path, PathBuf};

    const OPEN_REPARSE_POINT: u32 = 0x0020_0000;

    pub struct Dir {
        path: PathBuf,
        id: Option<(u64, u64)>,
    }

    fn info_of(m: &fs::Metadata, i: &win::Ident) -> Info {
        let attr = m.file_attributes();
        let reparse = attr & 0x400 != 0 || m.file_type().is_symlink();
        let kind = if reparse {
            Kind::Link
        } else if m.is_dir() {
            Kind::Dir
        } else if m.is_file() {
            Kind::File
        } else {
            Kind::Other
        };
        Info {
            kind,
            size: if kind == Kind::File { m.len() } else { 0 },
            id: Some(i.id),
            mtime_ns: fsx::mtime_ns(m),
            ctime_ns: i.change,
            mode: 0,
            links: i.links,
            placeholder: attr & (0x1000 | 0x40000 | 0x400000) != 0,
            owned: true,
        }
    }

    fn stat_path(p: &Path) -> io::Result<Info> {
        let m = fs::symlink_metadata(p)?;
        let i = win::ident(p)?;
        Ok(info_of(&m, &i))
    }

    impl Dir {
        pub fn open(path: &Path) -> io::Result<Dir> {
            if !fs::metadata(path)?.is_dir() {
                return Err(io::Error::new(io::ErrorKind::NotADirectory, "not a folder"));
            }
            Ok(Dir {
                path: path.to_path_buf(),
                id: win::ident(path).ok().map(|i| i.id),
            })
        }

        pub fn open_nofollow(real: &Path) -> io::Result<Dir> {
            let mut at = PathBuf::new();
            let mut id = None;
            for c in real.components() {
                at.push(c);
                if let Component::Normal(_) = c {
                    let i = stat_path(&at)?;
                    if i.kind != Kind::Dir {
                        return Err(io::Error::new(
                            io::ErrorKind::NotADirectory,
                            "a folder on the way is a link or junction",
                        ));
                    }
                    id = i.id;
                }
            }
            Ok(Dir {
                path: real.to_path_buf(),
                id,
            })
        }

        pub fn path(&self) -> &Path {
            &self.path
        }

        pub fn info(&self) -> io::Result<Info> {
            stat_path(&self.path)
        }

        pub fn stat(&self, name: &OsStr) -> io::Result<Info> {
            stat_path(&self.path.join(name))
        }

        pub fn step(&self, name: &OsStr) -> io::Result<Dir> {
            self.sub(name)
        }

        pub fn sub(&self, name: &OsStr) -> io::Result<Dir> {
            let p = self.path.join(name);
            let i = stat_path(&p)?;
            if i.kind != Kind::Dir {
                return Err(io::Error::new(
                    io::ErrorKind::NotADirectory,
                    "not a folder or a link or junction",
                ));
            }
            Ok(Dir { path: p, id: i.id })
        }

        pub fn entries(&self) -> io::Result<Vec<OsString>> {
            fs::read_dir(&self.path)?
                .map(|e| e.map(|e| e.file_name()))
                .collect()
        }

        pub fn each(&self, f: &mut dyn FnMut(&OsStr) -> bool) -> io::Result<()> {
            for e in fs::read_dir(&self.path)? {
                if !f(&e?.file_name()) {
                    break;
                }
            }
            Ok(())
        }

        pub fn open_file(&self, name: &OsStr) -> io::Result<(fs::File, Info)> {
            let f = fs::OpenOptions::new()
                .read(true)
                .custom_flags(OPEN_REPARSE_POINT)
                .open(self.path.join(name))?;
            let m = f.metadata()?;
            let i = info_of(&m, &win::ident_file(&f)?);
            if i.kind != Kind::File {
                return Err(super::changed());
            }
            Ok((f, i))
        }

        pub fn readlink(&self, name: &OsStr) -> io::Result<PathBuf> {
            fs::read_link(self.path.join(name))
        }

        pub fn remove_checked(&self, name: &OsStr, expect: &Info, probe: Probe) -> io::Result<()> {
            let p = self.path.join(name);
            let now = stat_path(&p)?;
            if !now.unchanged(expect) {
                return Err(super::changed());
            }
            probe("unlink-window", &p)?;
            let dir = expect.kind == Kind::Dir;
            win::delete_checked(&p, &|i| {
                Some(i.id) == expect.id && (dir || i.change == expect.ctime_ns)
            })
        }

        pub fn mkdir(&self, name: &OsStr) -> io::Result<()> {
            fs::create_dir(self.path.join(name))
        }

        pub fn mkdir_private(&self, name: &OsStr) -> io::Result<Dir> {
            self.mkdir(name)?;
            self.sub(name)
        }

        pub fn rmdir(&self, name: &OsStr) -> io::Result<()> {
            fs::remove_dir(self.path.join(name))
        }

        pub fn create(&self, name: &OsStr) -> io::Result<fs::File> {
            fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(self.path.join(name))
        }

        pub fn rename(
            &self,
            name: &OsStr,
            to: &Dir,
            to_name: &OsStr,
            expect: Option<&Info>,
            probe: Probe,
        ) -> io::Result<()> {
            let at = self.path.join(name);
            win::rename_by_handle(
                &at,
                &to.path,
                to_name,
                &|| probe("rename-window", &at),
                &|i| {
                    expect.is_none_or(|e| {
                        Some(i.id) == e.id && (e.kind == Kind::Dir || i.change == e.ctime_ns)
                    })
                },
                &|i| to.id.is_none_or(|id| i.id == id),
            )
        }
    }
}

pub use imp::Dir;
