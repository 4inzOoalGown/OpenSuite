use crate::{CsvLayout, Sample};
use serde::{Deserialize, Serialize};
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

pub const DEFAULT_MAX_BYTES: u64 = 50 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RecordStatus {
    pub active: bool,
    pub path: String,
    pub file: String,
    pub part: u32,
    pub rows: u64,
    pub bytes: u64,
    pub total_bytes: u64,
    pub max_bytes: u64,
    pub error: Option<String>,
}

pub fn part_path(base: &Path, part: u32) -> PathBuf {
    if part <= 1 {
        return base.to_path_buf();
    }
    let stem = base
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "openmonitor".into());
    let name = match base.extension() {
        Some(e) => format!("{stem}-{part}.{}", e.to_string_lossy()),
        None => format!("{stem}-{part}"),
    };
    base.with_file_name(name)
}

pub struct Recorder {
    base: PathBuf,
    max_bytes: u64,
    part: u32,
    file: Option<File>,
    layout: Option<CsvLayout>,
    bytes: u64,
    total: u64,
    rows: u64,
}

impl Recorder {
    pub fn create(base: &Path, max_bytes: u64) -> std::io::Result<Recorder> {
        if let Some(d) = base.parent().filter(|d| !d.as_os_str().is_empty()) {
            std::fs::create_dir_all(d)?;
        }
        let mut r = Recorder {
            base: base.to_path_buf(),
            max_bytes: max_bytes.max(64 * 1024),
            part: 0,
            file: None,
            layout: None,
            bytes: 0,
            total: 0,
            rows: 0,
        };
        r.open_next()?;
        Ok(r)
    }

    fn open_next(&mut self) -> std::io::Result<()> {
        self.part += 1;
        let p = part_path(&self.base, self.part);
        self.file = Some(OpenOptions::new().write(true).create_new(true).open(&p)?);
        self.layout = None;
        self.bytes = 0;
        Ok(())
    }

    fn put(&mut self, line: &str) -> std::io::Result<()> {
        let f = self.file.as_mut().expect("open file");
        f.write_all(line.as_bytes())?;
        f.write_all(b"\n")?;
        self.bytes += line.len() as u64 + 1;
        self.total += line.len() as u64 + 1;
        Ok(())
    }

    pub fn write(&mut self, s: &Sample) -> std::io::Result<()> {
        let fresh = self.layout.is_none();
        let layout = self
            .layout
            .take()
            .unwrap_or_else(|| CsvLayout::from_samples([s]));
        let row = layout.row(s);
        if !fresh && self.bytes + row.len() as u64 + 1 > self.max_bytes {
            self.open_next()?;
            return self.write(s);
        }
        if fresh {
            self.put(&layout.header())?;
        }
        self.layout = Some(layout);
        self.put(&row)?;
        self.rows += 1;
        Ok(())
    }

    pub fn status(&self) -> RecordStatus {
        RecordStatus {
            active: true,
            path: self.base.display().to_string(),
            file: part_path(&self.base, self.part).display().to_string(),
            part: self.part,
            rows: self.rows,
            bytes: self.bytes,
            total_bytes: self.total,
            max_bytes: self.max_bytes,
            error: None,
        }
    }
}
