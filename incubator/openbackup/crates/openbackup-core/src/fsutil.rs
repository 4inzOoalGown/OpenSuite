use crate::{Error, Result};
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

pub const MARGIN: u64 = 64 << 20;

pub type FreeSpace = dyn Fn(&Path) -> io::Result<u64> + Send + Sync;

pub fn system_free(p: &Path) -> io::Result<u64> {
    fs4::available_space(p)
}

pub fn is_no_space(e: &io::Error) -> bool {
    if e.kind() == io::ErrorKind::StorageFull || e.kind() == io::ErrorKind::QuotaExceeded {
        return true;
    }
    #[cfg(windows)]
    return matches!(e.raw_os_error(), Some(39) | Some(112));
    #[cfg(not(windows))]
    return matches!(e.raw_os_error(), Some(28) | Some(122));
}

pub fn ensure_space(free: &FreeSpace, dir: &Path, len: u64) -> Result<()> {
    let available = free(dir).map_err(|e| {
        Error::Destination(format!("cannot read free space of {}: {e}", dir.display()))
    })?;
    let needed = len.saturating_add(MARGIN);
    if needed > available {
        return Err(Error::NoSpace { needed, available });
    }
    Ok(())
}

pub fn sync_dir(dir: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        fs::File::open(dir)?.sync_all()
    }
    #[cfg(not(unix))]
    {
        let _ = dir;
        Ok(())
    }
}

pub fn write_atomic(path: &Path, data: &[u8]) -> io::Result<()> {
    let dir = path.parent().unwrap_or(Path::new("."));
    let tmp = dir.join(format!(
        ".{}.{}.tmp",
        path.file_name().and_then(|n| n.to_str()).unwrap_or("file"),
        crate::random_id(6)
    ));
    let res = (|| {
        let mut f = OpenOptions::new().write(true).create_new(true).open(&tmp)?;
        f.write_all(data)?;
        f.sync_all()?;
        drop(f);
        fs::rename(&tmp, path)?;
        sync_dir(dir)
    })();
    if res.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    res
}

pub fn link_no_overwrite(from: &Path, to: &Path) -> io::Result<()> {
    match fs::hard_link(from, to) {
        Ok(()) => {
            fs::remove_file(from)?;
            Ok(())
        }
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Err(e),
        Err(_) => {
            if fs::symlink_metadata(to).is_ok() {
                return Err(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    "target exists",
                ));
            }
            fs::rename(from, to)
        }
    }
}

pub fn same_or_inside(a: &Path, b: &Path) -> bool {
    match (fs::canonicalize(a), fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a.starts_with(&b),
        _ => false,
    }
}

pub fn existing_dir(p: &Path, what: &str) -> Result<PathBuf> {
    if p.as_os_str().is_empty() {
        return Err(Error::Refused(format!("choose a {what} folder")));
    }
    let m = fs::metadata(p).map_err(|e| match e.kind() {
        io::ErrorKind::NotFound => {
            Error::Refused(format!("the {what} folder {} does not exist", p.display()))
        }
        _ => Error::Io(format!("cannot read {}: {e}", p.display())),
    })?;
    if !m.is_dir() {
        return Err(Error::Refused(format!("{} is not a folder", p.display())));
    }
    Ok(fs::canonicalize(p)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atomic_write_and_no_overwrite_link() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("a.json");
        write_atomic(&p, b"one").unwrap();
        write_atomic(&p, b"two").unwrap();
        assert_eq!(fs::read(&p).unwrap(), b"two");
        assert_eq!(fs::read_dir(d.path()).unwrap().count(), 1);
        let part = d.path().join("x.part");
        fs::write(&part, b"new").unwrap();
        let e = link_no_overwrite(&part, &p).unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read(&p).unwrap(), b"two");
        link_no_overwrite(&part, &d.path().join("b")).unwrap();
        assert!(!part.exists());
        assert!(ensure_space(&|_: &Path| Ok(10), d.path(), 1).is_err());
        assert!(ensure_space(&|_: &Path| Ok(MARGIN + 10), d.path(), 1).is_ok());
        #[cfg(unix)]
        assert!(is_no_space(&io::Error::from_raw_os_error(28)));
    }
}
