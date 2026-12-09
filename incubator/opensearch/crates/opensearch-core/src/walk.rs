use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    File,
    Dir,
    Link,
}

impl Kind {
    pub fn code(self) -> i64 {
        match self {
            Kind::File => 0,
            Kind::Dir => 1,
            Kind::Link => 2,
        }
    }
    pub fn from_code(c: i64) -> Kind {
        match c {
            1 => Kind::Dir,
            2 => Kind::Link,
            _ => Kind::File,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Entry {
    pub path: PathBuf,
    pub kind: Kind,
    pub size: u64,
    pub mtime: i64,
}

pub enum Visit {
    Entry(Entry),
    Error(PathBuf, std::io::Error),
}

pub trait Walker {
    fn walk(
        &self,
        root: &Path,
        skip: &dyn Fn(&Path, &str) -> bool,
        visit: &mut dyn FnMut(Visit) -> bool,
    );
}

pub struct PortableWalker;

#[cfg(unix)]
fn identity(p: &Path, m: &fs::Metadata) -> (u64, u64, PathBuf) {
    use std::os::unix::fs::MetadataExt;
    let _ = p;
    (m.dev(), m.ino(), PathBuf::new())
}

#[cfg(not(unix))]
fn identity(p: &Path, _m: &fs::Metadata) -> (u64, u64, PathBuf) {
    (
        0,
        0,
        fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf()),
    )
}

fn mtime(m: &fs::Metadata) -> i64 {
    m.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

impl Walker for PortableWalker {
    fn walk(
        &self,
        root: &Path,
        skip: &dyn Fn(&Path, &str) -> bool,
        visit: &mut dyn FnMut(Visit) -> bool,
    ) {
        let mut seen = HashSet::new();
        if let Ok(m) = fs::metadata(root) {
            seen.insert(identity(root, &m));
        }
        let mut stack = vec![root.to_path_buf()];
        while let Some(dir) = stack.pop() {
            let rd = match fs::read_dir(&dir) {
                Ok(rd) => rd,
                Err(e) => {
                    if !visit(Visit::Error(dir, e)) {
                        return;
                    }
                    continue;
                }
            };
            for item in rd {
                let item = match item {
                    Ok(i) => i,
                    Err(e) => {
                        if !visit(Visit::Error(dir.clone(), e)) {
                            return;
                        }
                        continue;
                    }
                };
                let path = item.path();
                let name = item.file_name().to_string_lossy().into_owned();
                if skip(&path, &name) {
                    continue;
                }
                let m = match fs::symlink_metadata(&path) {
                    Ok(m) => m,
                    Err(e) => {
                        if !visit(Visit::Error(path, e)) {
                            return;
                        }
                        continue;
                    }
                };
                let ft = m.file_type();
                let kind = if ft.is_symlink() {
                    Kind::Link
                } else if ft.is_dir() {
                    Kind::Dir
                } else {
                    Kind::File
                };
                if kind == Kind::Dir && seen.insert(identity(&path, &m)) {
                    stack.push(path.clone());
                }
                let size = if kind == Kind::File { m.len() } else { 0 };
                let e = Entry {
                    path,
                    kind,
                    size,
                    mtime: mtime(&m),
                };
                if !visit(Visit::Entry(e)) {
                    return;
                }
            }
        }
    }
}
