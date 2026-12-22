use crate::model::{Project, FORMAT, VERSION};
use crate::{Error, Result};
use serde_json::Value;
use std::io::Write;
use std::path::{Path, PathBuf};

pub const MAX_BYTES: u64 = 256 * 1024 * 1024;
pub const EXT: &str = "oschema";

pub fn from_value(v: Value) -> Result<Project> {
    let format = v.get("format").and_then(|f| f.as_str()).unwrap_or("");
    if format != FORMAT {
        return Err(Error::new("wrong_format", "not an OpenSchema project"));
    }
    let version = v.get("version").and_then(|f| f.as_u64()).unwrap_or(0);
    if version > VERSION as u64 {
        return Err(Error::new(
            "newer_format",
            format!("project format {version} is newer than {VERSION}"),
        )
        .with("version", version));
    }
    if version == 0 {
        return Err(Error::invalid("version", "missing project format version"));
    }
    serde_json::from_value(v)
        .map_err(|e| Error::new("invalid_project", e.to_string()).with("detail", e.to_string()))
}

pub fn parse(bytes: &[u8]) -> Result<Project> {
    let v: Value =
        serde_json::from_slice(bytes).map_err(|e| Error::new("not_json", e.to_string()))?;
    from_value(v)
}

pub fn absolute(p: &Path) -> Result<()> {
    if !p.is_absolute() {
        return Err(
            Error::new("not_absolute", format!("{} is not absolute", p.display()))
                .with("path", p.display().to_string()),
        );
    }
    Ok(())
}

pub fn load(path: &Path) -> Result<Project> {
    absolute(path)?;
    let meta = std::fs::metadata(path).map_err(|e| Error::io(path, &e))?;
    if !meta.is_file() {
        return Err(Error::new("not_a_file", path.display().to_string())
            .with("path", path.display().to_string()));
    }
    if meta.len() > MAX_BYTES {
        return Err(
            Error::new("too_large", "project file too large").with("max", MAX_BYTES / 1024 / 1024)
        );
    }
    let bytes = std::fs::read(path).map_err(|e| Error::io(path, &e))?;
    parse(&bytes)
}

pub fn backup_path(path: &Path) -> PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push(".bak");
    PathBuf::from(s)
}

pub struct Saved {
    pub path: PathBuf,
    pub bytes: usize,
    pub backup: Option<PathBuf>,
}

pub fn write_atomic(path: &Path, data: &[u8], backup: bool) -> Result<Option<PathBuf>> {
    absolute(path)?;
    let dir = path
        .parent()
        .ok_or_else(|| Error::invalid("path", "no parent folder"))?;
    if !dir.is_dir() {
        return Err(Error::new("not_a_folder", dir.display().to_string())
            .with("path", dir.display().to_string()));
    }
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp = dir.join(format!(".{name}.tmp-{}-{nanos}", std::process::id()));
    let res = (|| -> std::io::Result<()> {
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)?;
        f.write_all(data)?;
        f.sync_all()
    })();
    if let Err(e) = res {
        let _ = std::fs::remove_file(&tmp);
        return Err(Error::io(&tmp, &e));
    }
    let mut bak = None;
    if backup && path.is_file() {
        let b = backup_path(path);
        if let Err(e) = std::fs::copy(path, &b) {
            let _ = std::fs::remove_file(&tmp);
            return Err(Error::io(&b, &e));
        }
        bak = Some(b);
    }
    if let Err(e) = std::fs::rename(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(Error::io(path, &e));
    }
    #[cfg(unix)]
    if let Ok(d) = std::fs::File::open(dir) {
        let _ = d.sync_all();
    }
    Ok(bak)
}

pub fn to_bytes(p: &Project) -> Vec<u8> {
    let mut v = serde_json::to_vec_pretty(p).expect("project serialises");
    v.push(b'\n');
    v
}

pub fn save(path: &Path, p: &Project) -> Result<Saved> {
    let mut p = p.clone();
    p.format = FORMAT.into();
    if p.revisions.iter().any(|r| r.stripped) {
        return Err(Error::invalid("revisions", "frozen states are missing"));
    }
    p.version = p.needed_version();
    let data = to_bytes(&p);
    if data.len() as u64 > MAX_BYTES {
        return Err(
            Error::new("too_large", "project file too large").with("max", MAX_BYTES / 1024 / 1024)
        );
    }
    let backup = write_atomic(path, &data, true)?;
    Ok(Saved {
        path: path.to_path_buf(),
        bytes: data.len(),
        backup,
    })
}

pub fn write_export(path: &Path, data: &[u8], overwrite: bool) -> Result<()> {
    absolute(path)?;
    if path.exists() && !overwrite {
        return Err(Error::new("exists", format!("{} exists", path.display()))
            .with("path", path.display().to_string()));
    }
    write_atomic(path, data, false).map(|_| ())
}
