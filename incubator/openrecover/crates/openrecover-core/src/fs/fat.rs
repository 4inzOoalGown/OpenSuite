use super::{
    count_runs, u16le, u32le, Disk, Entry, FsProgress, FsType, Layout, Note, Overwrite, Partition,
    Run, Volume, MAX_ENTRIES, MAX_TABLE,
};
use crate::{Error, Result};
use std::collections::HashSet;

type Clusters = Vec<(u64, Vec<u8>)>;

const MAX_DIR_CLUSTERS: u64 = 65_536;
const MAX_DEPTH: usize = 64;

pub struct Fat<'a> {
    disk: &'a Disk<'a>,
    kind: FsType,
    start: u64,
    end: u64,
    cs: u64,
    root_off: u64,
    root_len: u64,
    data_off: u64,
    clusters: u64,
    root_cluster: u32,
    table: Vec<u8>,
}

impl<'a> Fat<'a> {
    pub fn open(disk: &'a Disk<'a>, p: &Partition) -> Result<Fat<'a>> {
        let b = disk.read(p.start, 512)?;
        let bad = |s: &str| Error::Io(format!("partition {}: {s}", p.index));
        let bps = u64::from(u16le(&b, 11));
        let spc = u64::from(b[13]);
        let reserved = u64::from(u16le(&b, 14));
        let fats = u64::from(b[16]);
        let root_entries = u64::from(u16le(&b, 17));
        let total = match u16le(&b, 19) {
            0 => u64::from(u32le(&b, 32)),
            t => u64::from(t),
        };
        let fatsz = match u16le(&b, 22) {
            0 => u64::from(u32le(&b, 36)),
            f => u64::from(f),
        };
        if bps == 0 || spc == 0 {
            return Err(bad("invalid FAT boot sector"));
        }
        let root_secs = (root_entries * 32).div_ceil(bps);
        let first_data = reserved + fats * fatsz + root_secs;
        let clusters = total.saturating_sub(first_data) / spc;
        let kind = if clusters < 4085 {
            FsType::Fat12
        } else if clusters < 65525 {
            FsType::Fat16
        } else {
            FsType::Fat32
        };
        let fat_bytes = fatsz * bps;
        if fat_bytes > MAX_TABLE {
            return Err(bad("the FAT is larger than 512 MiB"));
        }
        let end = p.start + p.length.min(total * bps);
        if p.start + first_data * bps > end {
            return Err(bad("the FAT layout does not fit into the partition"));
        }
        let table = disk.read(p.start + reserved * bps, fat_bytes as usize)?;
        Ok(Fat {
            disk,
            kind,
            start: p.start,
            end,
            cs: bps * spc,
            root_off: p.start + (reserved + fats * fatsz) * bps,
            root_len: root_entries * 32,
            data_off: p.start + first_data * bps,
            clusters,
            root_cluster: if kind == FsType::Fat32 {
                u32le(&b, 44)
            } else {
                0
            },
            table,
        })
    }

    fn entry(&self, c: u64) -> u32 {
        match self.kind {
            FsType::Fat12 => {
                let o = (c + c / 2) as usize;
                let v = u16le(&self.table, o);
                u32::from(if c & 1 == 1 { v >> 4 } else { v & 0x0FFF })
            }
            FsType::Fat16 => u32::from(u16le(&self.table, c as usize * 2)),
            _ => u32le(&self.table, c as usize * 4) & 0x0FFF_FFFF,
        }
    }

    fn valid(&self, c: u64) -> bool {
        c >= 2 && c < self.clusters + 2
    }

    pub fn allocated(&self, c: u64) -> bool {
        self.valid(c) && self.entry(c) != 0
    }

    fn eoc(&self, v: u32) -> bool {
        match self.kind {
            FsType::Fat12 => v >= 0xFF7,
            FsType::Fat16 => v >= 0xFFF7,
            _ => v >= 0x0FFF_FFF7,
        }
    }

    fn off(&self, c: u64) -> u64 {
        self.data_off + (c - 2) * self.cs
    }

    fn chain(&self, first: u64) -> Vec<u64> {
        let mut out = Vec::new();
        let mut c = first;
        let mut seen = HashSet::new();
        while self.valid(c) && seen.insert(c) && (out.len() as u64) < MAX_DIR_CLUSTERS {
            out.push(c);
            let v = self.entry(c);
            if v < 2 || self.eoc(v) {
                break;
            }
            c = u64::from(v);
        }
        out
    }

    fn read_clusters(&self, cl: &[u64]) -> Result<Clusters> {
        cl.iter()
            .map(|&c| Ok((self.off(c), self.disk.read(self.off(c), self.cs as usize)?)))
            .collect()
    }

    fn looks_like_dir(b: &[u8]) -> bool {
        b.len() >= 64 && &b[0..11] == b".          " && &b[32..43] == b"..         "
    }

    fn deleted_dir(&self, first: u64) -> Result<Option<Clusters>> {
        if !self.valid(first) || self.allocated(first) {
            return Ok(None);
        }
        let b = self.disk.read(self.off(first), self.cs as usize)?;
        if !Self::looks_like_dir(&b) {
            return Ok(None);
        }
        let mut out = vec![(self.off(first), b)];
        let mut c = first + 1;
        while self.valid(c) && !self.allocated(c) && (out.len() as u64) < MAX_DIR_CLUSTERS {
            if out
                .last()
                .unwrap()
                .1
                .as_chunks::<32>()
                .0
                .iter()
                .any(|e| e[0] == 0)
            {
                break;
            }
            let b = self.disk.read(self.off(c), self.cs as usize)?;
            if !b.as_chunks::<32>().0.iter().all(|e| plausible_dirent(e)) {
                break;
            }
            out.push((self.off(c), b));
            c += 1;
        }
        Ok(Some(out))
    }

    fn root(&self) -> Result<Vec<(u64, Vec<u8>)>> {
        if self.kind == FsType::Fat32 {
            self.read_clusters(&self.chain(u64::from(self.root_cluster)))
        } else {
            Ok(vec![(
                self.root_off,
                self.disk.read(self.root_off, self.root_len as usize)?,
            )])
        }
    }

    fn first_cluster(&self, e: &[u8]) -> u64 {
        let lo = u64::from(u16le(e, 26));
        if self.kind == FsType::Fat32 {
            lo | (u64::from(u16le(e, 20)) << 16)
        } else {
            lo
        }
    }

    pub fn make_entry(&self, partition: u32, id: u64, e: &[u8]) -> Entry {
        let dir = e[11] & 0x10 != 0;
        let size = if dir { 0 } else { u64::from(u32le(e, 28)) };
        let first = self.first_cluster(e);
        let n = size.div_ceil(self.cs);
        let mut notes = Vec::new();
        let (layout, runs) = if dir || size == 0 {
            (Layout::Empty, vec![])
        } else {
            if n > 1 {
                notes.push(Note::ContiguityAssumed);
            }
            if !self.valid(first) || !self.valid(first + n - 1) || self.off(first) + size > self.end
            {
                notes.push(Note::OutsideVolume);
            }
            (
                Layout::ContiguousAssumed,
                vec![Run {
                    vcn: 0,
                    lcn: Some(first),
                    clusters: n,
                }],
            )
        };
        let (clusters, allocated) = if notes.contains(&Note::OutsideVolume) {
            (n, 0)
        } else {
            count_runs(&runs, |c| self.allocated(c))
        };
        let mut x = Entry {
            id,
            partition,
            name: String::new(),
            path: None,
            dir,
            size,
            created: fat_time(u16le(e, 16), u16le(e, 14), e[13]),
            modified: fat_time(u16le(e, 24), u16le(e, 22), 0),
            accessed: fat_time(u16le(e, 18), 0, 0),
            local_time: true,
            layout,
            runs,
            run_offset: self.data_off.wrapping_sub(2 * self.cs),
            cluster_size: self.cs as u32,
            clusters,
            allocated,
            overwritten: Overwrite::None,
            confidence: super::Confidence::Low,
            recoverable: true,
            notes,
            resident: None,
            init_size: None,
            live: false,
            integrity: None,
            inode: None,
        };
        x.finish(true);
        x
    }
}

fn plausible_dirent(e: &[u8]) -> bool {
    if e[0] == 0 {
        return true;
    }
    let attr = e[11];
    if attr == 0x0F {
        return true;
    }
    attr & 0xC0 == 0 && e[0] >= 0x20 && e[1..11].iter().all(|&c| c >= 0x20 && c != 0x7F)
}

fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

pub fn fat_time(date: u16, time: u16, tenth: u8) -> Option<i64> {
    if date == 0 {
        return None;
    }
    let y = 1980 + i64::from(date >> 9);
    let m = i64::from((date >> 5) & 15);
    let d = i64::from(date & 31);
    let (hh, mm, ss) = (
        i64::from(time >> 11),
        i64::from((time >> 5) & 63),
        i64::from(time & 31) * 2,
    );
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) || hh > 23 || mm > 59 || ss > 59 {
        return None;
    }
    Some(days_from_civil(y, m, d) * 86_400 + hh * 3600 + mm * 60 + ss + i64::from(tenth / 100))
}

pub fn lfn_checksum(n: &[u8]) -> u8 {
    n.iter().fold(0u8, |s, &c| {
        ((s & 1) << 7).wrapping_add(s >> 1).wrapping_add(c)
    })
}

fn short_name(n: &[u8], case: u8) -> String {
    let conv = |b: &[u8], lower: bool| -> String {
        let s: String = b
            .iter()
            .map(|&c| {
                if c.is_ascii() && c >= 0x20 {
                    c as char
                } else {
                    '_'
                }
            })
            .collect::<String>()
            .trim_end()
            .to_string();
        if lower {
            s.to_ascii_lowercase()
        } else {
            s
        }
    };
    let base = conv(&n[0..8], case & 0x08 != 0);
    let ext = conv(&n[8..11], case & 0x10 != 0);
    if ext.is_empty() {
        base
    } else {
        format!("{base}.{ext}")
    }
}

fn lfn_name(parts: &[[u8; 32]]) -> Option<String> {
    let mut units = Vec::new();
    for e in parts.iter().rev() {
        for r in [1..11, 14..26, 28..32] {
            units.extend(
                e[r].as_chunks::<2>()
                    .0
                    .iter()
                    .map(|c| u16::from_le_bytes(*c)),
            );
        }
    }
    let end = units
        .iter()
        .position(|&u| u == 0 || u == 0xFFFF)
        .unwrap_or(units.len());
    let s = String::from_utf16(&units[..end]).ok()?;
    (!s.is_empty() && !s.contains(['/', '\\', '\0'])).then_some(s)
}

fn resolve_name(lfn: &[[u8; 32]], sfn: &[u8], deleted: bool) -> (String, Vec<Note>) {
    let mut name11 = [0u8; 11];
    name11.copy_from_slice(&sfn[0..11]);
    let tail: Vec<[u8; 32]> = match lfn.last() {
        Some(l) => {
            let chk = l[13];
            let k = lfn.iter().rev().take_while(|e| e[13] == chk).count();
            lfn[lfn.len() - k..].to_vec()
        }
        None => vec![],
    };
    let chk = tail.last().map(|e| e[13]);
    if deleted {
        let found = chk.and_then(|chk| {
            (1..=255u8).find(|&c| {
                name11[0] = c;
                c != 0xE5 && lfn_checksum(&name11) == chk
            })
        });
        match found {
            Some(c) => name11[0] = if c == 0x05 { 0xE5 } else { c },
            None => {
                let mut n = short_name(
                    &{
                        let mut x = name11;
                        x[0] = b'_';
                        x
                    },
                    sfn[12],
                );
                if n.starts_with('_') && n.len() == 1 {
                    n = "_".into();
                }
                return (n, vec![Note::FirstCharUnknown, Note::ShortNameOnly]);
            }
        }
    } else if name11[0] == 0x05 {
        name11[0] = 0xE5;
    }
    if let Some(chk) = chk {
        let mut probe = name11;
        if probe[0] == 0xE5 {
            probe[0] = 0x05;
        }
        if lfn_checksum(&probe) == chk {
            if let Some(n) = lfn_name(&tail) {
                return (n, vec![]);
            }
        }
    }
    (short_name(&name11, sfn[12]), vec![Note::ShortNameOnly])
}

struct Walk<'a, 'b> {
    fat: &'b Fat<'a>,
    partition: u32,
    out: Vec<Entry>,
    seen: HashSet<u64>,
    truncated: bool,
    dirs: u64,
    tick: &'b mut dyn FnMut(&FsProgress),
}

impl Walk<'_, '_> {
    fn dir(
        &mut self,
        clusters: Vec<(u64, Vec<u8>)>,
        path: &str,
        in_deleted: bool,
        depth: usize,
    ) -> Result<()> {
        self.dirs += 1;
        (self.tick)(&FsProgress {
            stage: "folders".into(),
            partition: self.partition,
            done: self.dirs,
            total: 0,
            found: self.out.len(),
        });
        let mut lfn: Vec<[u8; 32]> = Vec::new();
        let mut sub: Vec<(String, u64, bool)> = Vec::new();
        'outer: for (base, data) in &clusters {
            for (i, e) in data.as_chunks::<32>().0.iter().enumerate() {
                let off = base + i as u64 * 32;
                if e[0] == 0 {
                    break 'outer;
                }
                if e[11] == 0x0F {
                    lfn.push(*e);
                    continue;
                }
                let pending = std::mem::take(&mut lfn);
                let deleted = e[0] == 0xE5;
                if e[11] & 0x08 != 0 || (e[0] == b'.' && (e[1] == b' ' || e[1] == b'.')) {
                    continue;
                }
                if !deleted && !in_deleted {
                    if e[11] & 0x10 != 0 {
                        let (name, _) = resolve_name(&pending, e, false);
                        sub.push((format!("{path}/{name}"), self.fat.first_cluster(e), false));
                    }
                    continue;
                }
                if !plausible_dirent(&{
                    let mut x = [0u8; 32];
                    x.copy_from_slice(e);
                    x[0] = b'A';
                    x
                }) {
                    continue;
                }
                if self.out.len() >= MAX_ENTRIES {
                    self.truncated = true;
                    break 'outer;
                }
                let (name, mut notes) = resolve_name(&pending, e, deleted);
                let mut x = self.fat.make_entry(self.partition, off, e);
                x.name = name.clone();
                x.path = Some(format!("{path}/{name}"));
                if in_deleted {
                    notes.push(Note::InDeletedFolder);
                }
                x.notes.extend(notes);
                if x.dir {
                    sub.push((format!("{path}/{name}"), self.fat.first_cluster(e), true));
                }
                self.out.push(x);
            }
        }
        if depth >= MAX_DEPTH {
            return Ok(());
        }
        for (p, first, deleted) in sub {
            if !self.seen.insert(first) {
                continue;
            }
            if deleted {
                match self.fat.deleted_dir(first)? {
                    Some(cl) => self.dir(cl, &p, true, depth + 1)?,
                    None => {
                        if let Some(x) = self
                            .out
                            .iter_mut()
                            .rev()
                            .find(|x| x.dir && x.path.as_deref() == Some(&p))
                        {
                            x.notes.push(Note::FolderOverwritten);
                        }
                    }
                }
            } else if self.fat.valid(first) {
                let cl = self.fat.read_clusters(&self.fat.chain(first))?;
                self.dir(cl, &p, false, depth + 1)?;
            }
        }
        Ok(())
    }
}

pub fn scan(disk: &Disk, p: &Partition, tick: &mut dyn FnMut(&FsProgress)) -> Result<Volume> {
    let fat = Fat::open(disk, p)?;
    let free = (2..fat.clusters + 2).filter(|&c| fat.entry(c) == 0).count() as u64;
    let root = fat.root()?;
    let mut w = Walk {
        fat: &fat,
        partition: p.index,
        out: Vec::new(),
        seen: HashSet::from([u64::from(fat.root_cluster)]),
        truncated: false,
        dirs: 0,
        tick,
    };
    w.dir(root, "", false, 0)?;
    let entries = w.out;
    Ok(Volume {
        partition: p.index,
        fs: fat.kind,
        label: p.label.clone(),
        cluster_size: fat.cs as u32,
        total_clusters: fat.clusters,
        free_clusters: Some(free),
        scanned_records: w.dirs,
        entries,
        truncated: w.truncated,
        error: None,
        warnings: vec![],
    })
}

pub fn entry_at(disk: &Disk, p: &Partition, id: u64) -> Result<Entry> {
    let fat = Fat::open(disk, p)?;
    let in_root = id >= fat.root_off && id + 32 <= fat.root_off + fat.root_len;
    let in_data = id >= fat.data_off && id + 32 <= fat.end;
    if !id.is_multiple_of(32) || !(in_root || in_data) || id < fat.start {
        return Err(Error::Refused(format!("no directory entry at offset {id}")));
    }
    let e = disk.read(id, 32)?;
    if e[11] == 0x0F || e[11] & 0x08 != 0 || e[0] == 0 {
        return Err(Error::Refused(format!("no file entry at offset {id}")));
    }
    let mut x = fat.make_entry(p.index, id, &e);
    x.name = short_name(&e[0..11], e[12]);
    Ok(x)
}
