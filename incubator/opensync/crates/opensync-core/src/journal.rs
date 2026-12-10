use crate::index::{meta_dir, mtime_ns, Entry, Index};
use crate::{Error, Result};
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

pub struct Journal {
    path: PathBuf,
    file: std::fs::File,
}

pub fn path(root: &Path) -> PathBuf {
    meta_dir(root).join("journal.jsonl")
}

impl Journal {
    pub fn open(root: &Path) -> Result<Journal> {
        let path = path(root);
        if let Some(d) = path.parent() {
            std::fs::create_dir_all(d).map_err(|e| Error::io(d, &e))?;
        }
        let file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .map_err(|e| Error::io(&path, &e))?;
        Ok(Journal { path, file })
    }
    pub fn done(&mut self, e: &Entry) -> Result<()> {
        let mut line = serde_json::to_vec(e).map_err(|e| Error::new("io", e.to_string()))?;
        line.push(b'\n');
        self.file
            .write_all(&line)
            .and_then(|_| self.file.sync_data())
            .map_err(|e| Error::io(&self.path, &e))
    }
}

pub fn replay(root: &Path, idx: &mut Index) -> Result<usize> {
    let p = path(root);
    let f = match std::fs::File::open(&p) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(0),
        Err(e) => return Err(Error::io(&p, &e)),
    };
    let mut n = 0;
    for line in std::io::BufReader::new(f).lines() {
        let Ok(line) = line else { break };
        let Ok(e) = serde_json::from_str::<Entry>(&line) else {
            break;
        };
        let on_disk = std::fs::metadata(root.join(&e.path)).ok();
        let matches = match (&on_disk, e.deleted) {
            (None, true) => true,
            (Some(m), false) => m.is_file() && m.len() == e.size && mtime_ns(m) == e.mtime,
            _ => false,
        };
        if matches {
            idx.files.insert(e.path.clone(), e);
            n += 1;
        }
    }
    Ok(n)
}

pub fn clear(root: &Path) -> Result<()> {
    let p = path(root);
    match std::fs::remove_file(&p) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(Error::io(&p, &e)),
    }
}
