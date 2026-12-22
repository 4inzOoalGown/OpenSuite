use crate::model::Project;
use crate::{write_atomic, Error, Result};
use std::path::{Path, PathBuf};

pub const MAX_BYTES: u64 = 512 * 1024 * 1024;

pub fn backup_path(path: &Path) -> PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push(".bak");
    PathBuf::from(s)
}

pub fn load(path: &Path) -> Result<Project> {
    let meta = std::fs::metadata(path).map_err(|e| Error::io(path, &e))?;
    if !meta.is_file() {
        return Err(
            Error::new("not_a_file", format!("not a file: {}", path.display()))
                .with("path", path.display().to_string()),
        );
    }
    if meta.len() > MAX_BYTES {
        return Err(
            Error::new("too_large", "project file too large").with("max", MAX_BYTES / 1024 / 1024)
        );
    }
    let bytes = std::fs::read(path).map_err(|e| Error::io(path, &e))?;
    parse(&bytes).map_err(|e| e.with("path", path.display().to_string()))
}

pub fn parse(bytes: &[u8]) -> Result<Project> {
    let v: serde_json::Value = serde_json::from_slice(bytes)
        .map_err(|e| Error::new("not_json", format!("not valid JSON: {e}")))?;
    if v.get("format").and_then(|f| f.as_str()) != Some(crate::model::FORMAT) {
        return Err(Error::new("wrong_format", "not an OpenCable project"));
    }
    if let Some(n) = v.get("version").and_then(|n| n.as_u64()) {
        if n > crate::model::VERSION as u64 {
            return Err(
                Error::new("newer_format", "project from a newer OpenCable").with("version", n)
            );
        }
    }
    let p: Project = serde_json::from_value(v)
        .map_err(|e| Error::new("bad_project", format!("project file is damaged: {e}")))?;
    p.check_loaded()?;
    Ok(p)
}

pub fn save(path: &Path, p: &Project) -> Result<Option<PathBuf>> {
    let mut head = std::borrow::Cow::Borrowed(p);
    if p.version != p.needed_version() {
        head.to_mut().version = p.needed_version();
    }
    let bytes = serde_json::to_vec_pretty(head.as_ref())
        .map_err(|e| Error::new("encode", e.to_string()))?;
    let mut backup = None;
    if path.is_file() {
        let b = backup_path(path);
        std::fs::copy(path, &b).map_err(|e| Error::io(&b, &e))?;
        backup = Some(b);
    }
    write_atomic(path, &bytes)?;
    Ok(backup)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_keeps_backup_of_previous_version() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("p.ocable.json");
        let mut p = Project::new("A");
        assert_eq!(save(&f, &p).unwrap(), None);
        p.name = "B".into();
        let b = save(&f, &p).unwrap().unwrap();
        assert_eq!(load(&b).unwrap().name, "A");
        assert_eq!(load(&f).unwrap().name, "B");
    }

    #[test]
    fn rejects_foreign_and_newer_files() {
        assert_eq!(parse(b"{}").unwrap_err().code, "wrong_format");
        assert_eq!(parse(b"nope").unwrap_err().code, "not_json");
        let newer = br#"{"format":"opencable-project","version":99,"name":"x"}"#;
        assert_eq!(parse(newer).unwrap_err().code, "newer_format");
        let dangling = br#"{"format":"opencable-project","version":1,"name":"x","segments":[{"id":"S1","from":"N1","to":"N2","kind":"tray","width_mm":100}]}"#;
        assert_eq!(parse(dangling).unwrap_err().code, "dangling_segment");
    }
}
