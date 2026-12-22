pub mod exfat;
pub mod ext4;
pub mod fat;
pub mod ntfs;
pub mod part;
pub mod recover;

pub use crate::output::Seg;
use crate::source::{self, read_full_at, SourceInfo};
use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

pub use part::{Found, FsType, Partition, Scheme, Table};
pub use recover::{fs_recover, fs_recover_selected, FsRecovered, FsReport};

pub const MAX_ENTRIES: usize = 200_000;
pub const MAX_TABLE: u64 = 512 << 20;

pub struct Disk<'a> {
    pub f: &'a File,
    pub size: u64,
    pub cancel: &'a AtomicBool,
}

impl Disk<'_> {
    pub fn read(&self, off: u64, len: usize) -> Result<Vec<u8>> {
        if self.cancel.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        let end = off
            .checked_add(len as u64)
            .ok_or_else(|| Error::Io("offset overflow".into()))?;
        if end > self.size {
            return Err(Error::Io(format!(
                "read of {len} bytes at offset {off} goes beyond the end of the image ({} bytes)",
                self.size
            )));
        }
        let mut b = vec![0u8; len];
        let got = read_full_at(self.f, &mut b, off)?;
        if got < len {
            return Err(Error::Io(format!(
                "the image ended early at offset {}",
                off + got as u64
            )));
        }
        Ok(b)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Layout {
    Runs,
    Resident,
    ContiguousAssumed,
    Empty,
    Unreadable,
    ChainLost,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Overwrite {
    None,
    Partial,
    Full,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Confidence {
    High,
    Medium,
    Low,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Note {
    ContiguityAssumed,
    FirstCharUnknown,
    ShortNameOnly,
    InDeletedFolder,
    PathUnknown,
    Compressed,
    Encrypted,
    Sparse,
    OutsideVolume,
    RecordDamaged,
    RunsIncomplete,
    NamedStreams,
    FolderOverwritten,
    ChainLost,
    ChainFromFreedFat,
    ChecksumMismatch,
    BeyondValidLength,
    ExtentsCleared,
    InodeReused,
    Uninitialized,
    InlineData,
    AttributeList,
    AttributeListUnreadable,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Run {
    pub vcn: u64,
    pub lcn: Option<u64>,
    pub clusters: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub id: u64,
    pub partition: u32,
    pub name: String,
    pub path: Option<String>,
    pub dir: bool,
    pub size: u64,
    pub created: Option<i64>,
    pub modified: Option<i64>,
    pub accessed: Option<i64>,
    pub local_time: bool,
    pub layout: Layout,
    pub runs: Vec<Run>,
    pub run_offset: u64,
    pub cluster_size: u32,
    pub clusters: u64,
    pub allocated: u64,
    pub overwritten: Overwrite,
    pub confidence: Confidence,
    pub recoverable: bool,
    pub notes: Vec<Note>,
    #[serde(default)]
    pub live: bool,
    // from the metadata only
    #[serde(default)]
    pub integrity: Option<crate::Integrity>,
    #[serde(default)]
    pub inode: Option<u64>,
    #[serde(skip)]
    pub resident: Option<Vec<u8>>,
    #[serde(skip)]
    pub init_size: Option<u64>,
}

impl Entry {
    pub fn display_path(&self) -> String {
        self.path
            .clone()
            .unwrap_or_else(|| format!("?/{}", self.name))
    }

    pub fn finish(&mut self, multi_cluster_medium: bool) {
        self.overwritten = if self.allocated == 0 {
            Overwrite::None
        } else if self.allocated >= self.clusters {
            Overwrite::Full
        } else {
            Overwrite::Partial
        };
        let blocked = self.notes.iter().any(|n| {
            matches!(
                n,
                Note::Compressed | Note::Encrypted | Note::OutsideVolume | Note::RecordDamaged
            )
        });
        if self.dir || blocked || self.layout == Layout::Unreadable {
            self.recoverable = false;
        }
        self.confidence = if !self.recoverable
            || self.overwritten != Overwrite::None
            || self.notes.contains(&Note::RunsIncomplete)
            || self.notes.contains(&Note::ChecksumMismatch)
        {
            Confidence::Low
        } else if multi_cluster_medium && self.clusters > 1 {
            Confidence::Medium
        } else {
            Confidence::High
        };
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Volume {
    pub partition: u32,
    pub fs: FsType,
    pub label: Option<String>,
    pub cluster_size: u32,
    pub total_clusters: u64,
    pub free_clusters: Option<u64>,
    pub scanned_records: u64,
    pub entries: Vec<Entry>,
    pub truncated: bool,
    pub error: Option<String>,
    #[serde(default)]
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Analysis {
    pub source: String,
    pub source_size: u64,
    pub table: Table,
    pub volumes: Vec<Volume>,
    pub duration_ms: u64,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct FsProgress {
    pub stage: String,
    pub partition: u32,
    pub done: u64,
    pub total: u64,
    pub found: usize,
}

pub fn segments(e: &Entry, vol_end: u64) -> Result<Vec<Seg>> {
    if let Some(b) = &e.resident {
        return Ok(vec![Seg::Bytes(
            b[..(e.size as usize).min(b.len())].to_vec(),
        )]);
    }
    let cs = u64::from(e.cluster_size);
    let init = e.init_size.unwrap_or(e.size).min(e.size);
    let mut out = Vec::new();
    let mut pos = 0u64;
    for r in &e.runs {
        if pos >= e.size {
            break;
        }
        let len = (r.clusters * cs).min(e.size - pos);
        match r.lcn {
            None => out.push(Seg::Zero(len)),
            Some(l) => {
                let off = e.run_offset.wrapping_add(l * cs);
                if off + len > vol_end {
                    return Err(Error::Io(format!(
                        "{}: a run lies outside the volume",
                        e.name
                    )));
                }
                let real = len.min(init.saturating_sub(pos));
                if real > 0 {
                    out.push(Seg::Disk { off, len: real });
                }
                if real < len {
                    out.push(Seg::Zero(len - real));
                }
            }
        }
        pos += len;
    }
    if pos < e.size {
        return Err(Error::Io(format!(
            "{}: the runs cover {pos} of {} bytes",
            e.name, e.size
        )));
    }
    Ok(out)
}

pub fn read_head(disk: &Disk, e: &Entry, vol_end: u64, n: usize) -> Result<Vec<u8>> {
    let mut out = Vec::with_capacity(n);
    for s in segments(e, vol_end)? {
        if out.len() >= n {
            break;
        }
        let want = n - out.len();
        match s {
            Seg::Bytes(b) => out.extend_from_slice(&b[..want.min(b.len())]),
            Seg::Zero(l) => out.resize(out.len() + want.min(l as usize), 0),
            Seg::Disk { off, len } => out.extend(disk.read(off, want.min(len as usize))?),
        }
    }
    Ok(out)
}

pub fn count_runs(runs: &[Run], mut allocated: impl FnMut(u64) -> bool) -> (u64, u64) {
    let mut total = 0;
    let mut used = 0;
    for r in runs {
        if let Some(l) = r.lcn {
            for c in l..l + r.clusters {
                total += 1;
                if allocated(c) {
                    used += 1;
                }
            }
        }
    }
    (total, used)
}

pub fn u16le(b: &[u8], o: usize) -> u16 {
    b.get(o..o + 2)
        .map_or(0, |x| u16::from_le_bytes([x[0], x[1]]))
}

pub fn u32le(b: &[u8], o: usize) -> u32 {
    b.get(o..o + 4)
        .map_or(0, |x| u32::from_le_bytes(x.try_into().unwrap()))
}

pub fn u64le(b: &[u8], o: usize) -> u64 {
    b.get(o..o + 8)
        .map_or(0, |x| u64::from_le_bytes(x.try_into().unwrap()))
}

pub fn utf16(b: &[u8]) -> String {
    let units: Vec<u16> = b
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| u16::from_le_bytes(*c))
        .take_while(|&u| u != 0)
        .collect();
    String::from_utf16_lossy(&units)
}

pub fn analyze(
    path: &Path,
    only: Option<u32>,
    cancel: &AtomicBool,
    tick: &mut dyn FnMut(&FsProgress),
) -> Result<Analysis> {
    let t0 = std::time::Instant::now();
    let (file, info) = source::open(path)?;
    let disk = Disk {
        f: &file,
        size: info.size,
        cancel,
    };
    let mut table = part::read_table(&disk)?;
    let mut volumes = Vec::new();
    for p in table.partitions.iter_mut() {
        if only.is_some_and(|i| i != p.index) || !p.supported {
            continue;
        }
        let v = match scan_partition(&disk, p, tick) {
            Ok(v) => v,
            Err(Error::Cancelled) => return Err(Error::Cancelled),
            Err(e) => Volume {
                partition: p.index,
                fs: p.fs,
                label: p.label.clone(),
                cluster_size: p.cluster_size.unwrap_or(0),
                total_clusters: 0,
                free_clusters: None,
                scanned_records: 0,
                entries: vec![],
                truncated: false,
                error: Some(e.to_string()),
                warnings: vec![],
            },
        };
        p.deleted = Some(v.entries.iter().filter(|e| !e.dir && !e.live).count());
        if p.label.is_none() {
            p.label = v.label.clone();
        }
        volumes.push(v);
    }
    Ok(Analysis {
        source: info.path.display().to_string(),
        source_size: info.size,
        table,
        volumes,
        duration_ms: t0.elapsed().as_millis() as u64,
    })
}

pub fn open_partition<'a>(
    file: &'a File,
    info: &SourceInfo,
    index: u32,
    cancel: &'a AtomicBool,
) -> Result<(Disk<'a>, Partition)> {
    let disk = Disk {
        f: file,
        size: info.size,
        cancel,
    };
    let table = part::read_table(&disk)?;
    let p = table
        .partitions
        .into_iter()
        .find(|p| p.index == index)
        .ok_or_else(|| Error::Refused(format!("partition {index} not found")))?;
    if !p.supported {
        return Err(Error::Refused(format!(
            "partition {index}: {}",
            p.note
                .clone()
                .unwrap_or_else(|| "file system not supported".into())
        )));
    }
    Ok((disk, p))
}

pub fn scan_partition(
    disk: &Disk,
    p: &Partition,
    tick: &mut dyn FnMut(&FsProgress),
) -> Result<Volume> {
    let mut v = match p.fs {
        FsType::Fat12 | FsType::Fat16 | FsType::Fat32 => fat::scan(disk, p, tick),
        FsType::Ntfs => ntfs::scan(disk, p, tick),
        FsType::Exfat => exfat::scan(disk, p, tick),
        FsType::Ext => ext4::scan(disk, p, tick),
        _ => Err(Error::Refused("file system not supported".into())),
    }?;
    for e in v.entries.iter_mut().filter(|e| e.recoverable && !e.dir) {
        e.integrity = Some(crate::integrity::fs_file(e, None));
    }
    Ok(v)
}

pub fn find_entry(disk: &Disk, p: &Partition, id: u64) -> Result<Entry> {
    match p.fs {
        FsType::Ntfs => ntfs::entry_at(disk, p, id),
        FsType::Fat12 | FsType::Fat16 | FsType::Fat32 => fat::entry_at(disk, p, id),
        _ => scan_partition(disk, p, &mut |_| {})?
            .entries
            .into_iter()
            .find(|e| e.id == id)
            .ok_or_else(|| {
                Error::Refused(format!("no deleted entry {id} in partition {}", p.index))
            }),
    }
}

pub fn preview(
    path: &Path,
    partition: u32,
    id: u64,
    n: usize,
    cancel: &AtomicBool,
) -> Result<Vec<u8>> {
    let (file, info) = source::open(path)?;
    let (disk, p) = open_partition(&file, &info, partition, cancel)?;
    let e = find_entry(&disk, &p, id)?;
    if !e.recoverable || e.dir {
        return Ok(vec![]);
    }
    read_head(&disk, &e, p.start + p.length, n)
}
