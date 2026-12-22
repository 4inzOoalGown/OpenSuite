use crate::{Error, Result};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    TempWritten,
    TempSynced,
    TempVerified,
    BackupWritten,
    Renamed,
    DirSynced,
}

pub const STEPS: [Step; 6] = [
    Step::TempWritten,
    Step::TempSynced,
    Step::TempVerified,
    Step::BackupWritten,
    Step::Renamed,
    Step::DirSynced,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fault {
    None,
    Crash,
    Fail,
}

pub fn backup_path(path: &Path) -> PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push(".bak");
    PathBuf::from(s)
}

fn sibling(path: &Path, tag: &str) -> PathBuf {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "vault".into());
    path.with_file_name(format!(
        ".{name}.{tag}-{}-{}",
        std::process::id(),
        crate::random_id()
    ))
}

fn create_private(path: &Path) -> std::io::Result<File> {
    let mut o = OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600);
    }
    o.open(path)
}

pub fn read_limited(path: &Path, max: usize) -> Result<Vec<u8>> {
    let f = File::open(path).map_err(|e| Error::io(path, &e))?;
    let len = f.metadata().map_err(|e| Error::io(path, &e))?.len();
    if !f.metadata().map(|m| m.is_file()).unwrap_or(false) {
        return Err(Error::new("not_a_file", "not a file").with("path", path.display().to_string()));
    }
    if len > max as u64 {
        return Err(Error::new("too_large", "the file is too large")
            .with("path", path.display().to_string())
            .with("max", max / (1024 * 1024)));
    }
    let mut v = Vec::with_capacity(len as usize);
    f.take(max as u64 + 1)
        .read_to_end(&mut v)
        .map_err(|e| Error::io(path, &e))?;
    if v.len() > max {
        return Err(
            Error::new("too_large", "the file is too large").with("max", max / (1024 * 1024))
        );
    }
    Ok(v)
}

fn sync_dir(dir: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        File::open(dir)?.sync_all()?;
    }
    #[cfg(not(unix))]
    let _ = dir;
    Ok(())
}

fn crash(step: Step) -> Error {
    Error::new("crash_simulated", format!("simulated crash after {step:?}"))
}

fn injected(path: &Path, step: Step) -> Error {
    Error::io(
        path,
        &std::io::Error::other(format!("injected failure after {step:?}")),
    )
}

pub fn write_atomic(
    path: &Path,
    bytes: &[u8],
    keep_backup: bool,
    verify: &dyn Fn(&[u8]) -> Result<()>,
    hook: &mut dyn FnMut(Step) -> Fault,
) -> Result<()> {
    let dir = match path.parent() {
        Some(d) if !d.as_os_str().is_empty() => d.to_path_buf(),
        _ => PathBuf::from("."),
    };
    fs::create_dir_all(&dir).map_err(|e| Error::io(&dir, &e))?;
    let tmp = sibling(path, "tmp");
    macro_rules! step {
        ($s:expr, $cleanup:expr) => {
            match hook($s) {
                Fault::None => {}
                Fault::Crash => return Err(crash($s)),
                Fault::Fail => {
                    $cleanup;
                    return Err(injected(path, $s));
                }
            }
        };
    }
    let cleanup = |p: &Path| {
        let _ = fs::remove_file(p);
    };
    let res = (|| -> std::io::Result<File> {
        let mut f = create_private(&tmp)?;
        f.write_all(bytes)?;
        Ok(f)
    })();
    let f = match res {
        Ok(f) => f,
        Err(e) => {
            cleanup(&tmp);
            return Err(Error::io(path, &e));
        }
    };
    step!(Step::TempWritten, cleanup(&tmp));
    if let Err(e) = f.sync_all() {
        cleanup(&tmp);
        return Err(Error::io(path, &e));
    }
    drop(f);
    step!(Step::TempSynced, cleanup(&tmp));
    let back = match read_limited(&tmp, bytes.len() + 1) {
        Ok(b) => b,
        Err(e) => {
            cleanup(&tmp);
            return Err(e);
        }
    };
    if back != bytes {
        cleanup(&tmp);
        return Err(Error::new(
            "verify_failed",
            "the written file differs from what was written; nothing was replaced",
        ));
    }
    if let Err(e) = verify(&back) {
        cleanup(&tmp);
        return Err(e);
    }
    step!(Step::TempVerified, cleanup(&tmp));
    if keep_backup && path.exists() {
        let bak = backup_path(path);
        let bak_tmp = sibling(path, "bak");
        let r = (|| -> std::io::Result<()> {
            let mut src = File::open(path)?;
            let mut dst = create_private(&bak_tmp)?;
            std::io::copy(&mut src, &mut dst)?;
            dst.sync_all()?;
            drop(dst);
            fs::rename(&bak_tmp, &bak)
        })();
        if let Err(e) = r {
            cleanup(&bak_tmp);
            cleanup(&tmp);
            return Err(Error::io(&bak, &e));
        }
        step!(Step::BackupWritten, cleanup(&tmp));
    }
    if let Err(e) = fs::rename(&tmp, path) {
        cleanup(&tmp);
        return Err(Error::io(path, &e));
    }
    step!(Step::Renamed, {});
    let _ = sync_dir(&dir);
    step!(Step::DirSynced, {});
    Ok(())
}

pub fn write_new(path: &Path, bytes: &[u8], verify: &dyn Fn(&[u8]) -> Result<()>) -> Result<()> {
    if path.exists() {
        return Err(Error::new(
            "file_exists",
            "the file exists already and is not overwritten",
        )
        .with("path", path.display().to_string()));
    }
    write_atomic(path, bytes, false, verify, &mut |_| Fault::None)
}

pub fn stray_temp_files(path: &Path) -> Vec<PathBuf> {
    let Some(dir) = path.parent() else {
        return Vec::new();
    };
    let Some(name) = path.file_name().map(|n| n.to_string_lossy().into_owned()) else {
        return Vec::new();
    };
    let prefix = format!(".{name}.");
    fs::read_dir(if dir.as_os_str().is_empty() {
        Path::new(".")
    } else {
        dir
    })
    .map(|rd| {
        rd.filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| {
                p.file_name()
                    .map(|n| n.to_string_lossy().starts_with(&prefix))
                    .unwrap_or(false)
            })
            .collect()
    })
    .unwrap_or_default()
}
