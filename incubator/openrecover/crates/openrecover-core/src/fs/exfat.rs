use super::fat::fat_time;
use super::{
    count_runs, u16le, u32le, u64le, Confidence, Disk, Entry, FsProgress, FsType, Layout, Note,
    Overwrite, Partition, Run, Volume, MAX_ENTRIES, MAX_TABLE,
};
use crate::{Error, Result};
use std::collections::HashSet;

const MAX_DIR_CLUSTERS: u64 = 65_536;
const MAX_DEPTH: usize = 64;
const EOC: u32 = 0xFFFF_FFFF;

pub struct Exfat<'a> {
    disk: &'a Disk<'a>,
    end: u64,
    cs: u64,
    heap: u64,
    clusters: u64,
    root: u64,
    fat: Vec<u8>,
    bitmap: Vec<u8>,
    pub label: Option<String>,
    pub warnings: Vec<String>,
}

pub fn boot_checksum(region: &[u8], bps: usize) -> u32 {
    let mut c: u32 = 0;
    for (i, &b) in region[..11 * bps].iter().enumerate() {
        if matches!(i, 106 | 107 | 112) {
            continue;
        }
        c = (c.rotate_right(1)).wrapping_add(u32::from(b));
    }
    c
}

pub fn set_checksum(set: &[[u8; 32]]) -> u16 {
    let mut c: u16 = 0;
    for (k, e) in set.iter().enumerate() {
        for (i, &b) in e.iter().enumerate() {
            if k == 0 && (i == 2 || i == 3) {
                continue;
            }
            let b = if i == 0 { b | 0x80 } else { b };
            c = c.rotate_right(1).wrapping_add(u16::from(b));
        }
    }
    c
}

fn stamp(ts: u32, tenms: u8, tz: u8) -> (Option<i64>, bool) {
    let Some(t) = fat_time((ts >> 16) as u16, ts as u16, 0) else {
        return (None, true);
    };
    let t = t + i64::from(tenms.min(199) / 100);
    if tz & 0x80 == 0 {
        return (Some(t), true);
    }
    let q = i64::from(tz & 0x7F);
    let q = if q & 0x40 != 0 { q - 128 } else { q };
    (Some(t - q * 15 * 60), false)
}

struct Set {
    off: u64,
    in_use: bool,
    name: String,
    attr: u16,
    flags: u8,
    first: u64,
    size: u64,
    valid: u64,
    times: [(Option<i64>, bool); 3],
    checksum_ok: bool,
}

fn parse_set(entries: &[(u64, [u8; 32])], i: usize) -> Option<(Set, usize)> {
    let (off, e) = entries[i];
    let n = e[1] as usize;
    if !(2..=18).contains(&n) || i + n >= entries.len() {
        return None;
    }
    let in_use = e[0] & 0x80 != 0;
    let set: Vec<[u8; 32]> = entries[i..=i + n].iter().map(|x| x.1).collect();
    if set.iter().any(|x| (x[0] & 0x80 != 0) != in_use) {
        return None;
    }
    let s = &set[1];
    if s[0] & 0x7F != 0x40 {
        return None;
    }
    let name_len = s[3] as usize;
    let parts = name_len.div_ceil(15);
    if name_len == 0 || parts > n - 1 || set[2..2 + parts].iter().any(|x| x[0] & 0x7F != 0x41) {
        return None;
    }
    let mut units = Vec::with_capacity(parts * 15);
    for x in &set[2..2 + parts] {
        units.extend(
            x[2..32]
                .as_chunks::<2>()
                .0
                .iter()
                .map(|c| u16::from_le_bytes(*c)),
        );
    }
    units.truncate(name_len);
    let name = String::from_utf16_lossy(&units);
    if name.contains(['/', '\\', '\0']) {
        return None;
    }
    Some((
        Set {
            off,
            in_use,
            name,
            attr: u16le(&e, 4),
            flags: s[1],
            first: u64::from(u32le(s, 20)),
            size: u64le(s, 24),
            valid: u64le(s, 8),
            times: [
                stamp(u32le(&e, 8), e[20], e[22]),
                stamp(u32le(&e, 12), e[21], e[23]),
                stamp(u32le(&e, 16), 0, e[24]),
            ],
            checksum_ok: set_checksum(&set) == u16le(&e, 2),
        },
        n + 1,
    ))
}

fn known_type(t: u8) -> bool {
    matches!(
        t & 0x7F,
        0x00 | 0x01 | 0x02 | 0x03 | 0x05 | 0x40 | 0x41 | 0x60 | 0x61
    )
}

impl<'a> Exfat<'a> {
    pub fn open(disk: &'a Disk<'a>, p: &Partition) -> Result<Exfat<'a>> {
        let bad = |s: &str| Error::Io(format!("partition {}: {s}", p.index));
        let b = disk.read(p.start, 512)?;
        if &b[3..11] != b"EXFAT   " {
            return Err(bad("no exFAT boot sector"));
        }
        let bps_shift = u32::from(b[108]);
        let spc_shift = u32::from(b[109]);
        if !(9..=12).contains(&bps_shift) || bps_shift + spc_shift > 25 {
            return Err(bad("invalid exFAT boot sector"));
        }
        let bps = 1u64 << bps_shift;
        let cs = bps << spc_shift;
        let fat_off = u64::from(u32le(&b, 80));
        let fat_len = u64::from(u32le(&b, 84));
        let heap_off = u64::from(u32le(&b, 88));
        let clusters = u64::from(u32le(&b, 92));
        let root = u64::from(u32le(&b, 96));
        let vol_len = u64le(&b, 72);
        let fats = u64::from(b[110]);
        let active = u16le(&b, 106) & 1;
        let mut warnings = Vec::new();
        if let Ok(region) = disk.read(p.start, 12 * bps as usize) {
            let sum = boot_checksum(&region, bps as usize);
            let stored = &region[11 * bps as usize..12 * bps as usize];
            if stored
                .as_chunks::<4>()
                .0
                .iter()
                .any(|c| u32::from_le_bytes(*c) != sum)
            {
                warnings.push(
                    "the exFAT boot region checksum does not match; the boot sector may be damaged"
                        .into(),
                );
            }
        }
        if fat_len == 0 || clusters == 0 || !(1..=2).contains(&fats) {
            return Err(bad("invalid exFAT boot sector"));
        }
        let fat_bytes = (clusters + 2) * 4;
        if fat_bytes > MAX_TABLE || fat_bytes > fat_len * bps {
            return Err(bad("the FAT does not fit"));
        }
        let end = p.start + p.length.min(vol_len.saturating_mul(bps));
        let heap = p.start + heap_off * bps;
        if heap + clusters * cs > end {
            warnings.push("the cluster heap extends beyond the end of the partition or image; clusters there cannot be read".into());
        }
        let fat_at = p.start + (fat_off + if fats == 2 && active == 1 { fat_len } else { 0 }) * bps;
        let fat = disk.read(fat_at, fat_bytes as usize)?;
        let mut x = Exfat {
            disk,
            end,
            cs,
            heap,
            clusters,
            root,
            fat,
            bitmap: Vec::new(),
            label: None,
            warnings,
        };
        if !x.valid(root) {
            return Err(bad("the root folder cluster is invalid"));
        }
        let root_entries = x.entries(&x.chain(root, MAX_DIR_CLUSTERS))?;
        let mut bitmap = None;
        for (_, e) in root_entries.iter() {
            match e[0] {
                0x00 => break,
                0x81 if e[1] & 1 == active as u8 || bitmap.is_none() => {
                    bitmap = Some((u64::from(u32le(e, 20)), u64le(e, 24)));
                }
                0x83 => {
                    let n = (e[1] as usize).min(11);
                    let units: Vec<u16> = e[2..2 + 2 * n]
                        .as_chunks::<2>()
                        .0
                        .iter()
                        .map(|c| u16::from_le_bytes(*c))
                        .collect();
                    let s = String::from_utf16_lossy(&units);
                    x.label = (!s.is_empty()).then_some(s);
                }
                _ => {}
            }
        }
        let (bf, bl) = bitmap.ok_or_else(|| bad("the allocation bitmap entry is missing"))?;
        if bl < clusters.div_ceil(8) || bl > MAX_TABLE || !x.valid(bf) {
            return Err(bad("the allocation bitmap entry is invalid"));
        }
        let n = bl.div_ceil(cs);
        let chain = x.chain(bf, n);
        let cl: Vec<u64> = if chain.len() as u64 == n {
            chain
        } else {
            (bf..bf + n).collect()
        };
        let mut bm = Vec::with_capacity(bl as usize);
        for c in cl {
            bm.extend(x.disk.read(x.off(c), cs as usize)?);
        }
        bm.truncate(bl as usize);
        x.bitmap = bm;
        Ok(x)
    }

    fn valid(&self, c: u64) -> bool {
        c >= 2 && c < self.clusters + 2
    }

    fn next(&self, c: u64) -> u32 {
        u32le(&self.fat, c as usize * 4)
    }

    pub fn allocated(&self, c: u64) -> bool {
        !self.valid(c)
            || self
                .bitmap
                .get(((c - 2) / 8) as usize)
                .is_none_or(|b| b >> ((c - 2) % 8) & 1 == 1)
    }

    fn off(&self, c: u64) -> u64 {
        self.heap + (c - 2) * self.cs
    }

    fn chain(&self, first: u64, max: u64) -> Vec<u64> {
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        let mut c = first;
        while self.valid(c) && seen.insert(c) && (out.len() as u64) < max {
            out.push(c);
            let v = self.next(c);
            if v == EOC || v < 2 {
                break;
            }
            c = u64::from(v);
        }
        out
    }

    fn exact_chain(&self, first: u64, n: u64) -> Option<Vec<u64>> {
        let ch = self.chain(first, n);
        (ch.len() as u64 == n && self.next(*ch.last()?) == EOC).then_some(ch)
    }

    fn entries(&self, cl: &[u64]) -> Result<Vec<(u64, [u8; 32])>> {
        let mut out = Vec::new();
        for &c in cl {
            let off = self.off(c);
            if off + self.cs > self.end {
                break;
            }
            let b = self.disk.read(off, self.cs as usize)?;
            for (i, e) in b.as_chunks::<32>().0.iter().enumerate() {
                out.push((off + i as u64 * 32, *e));
            }
        }
        Ok(out)
    }

    fn data_clusters(&self, s: &Set) -> Option<Vec<u64>> {
        let n = s.size.div_ceil(self.cs).max(1);
        if s.flags & 2 != 0 || n == 1 {
            let cl: Vec<u64> = (s.first..s.first + n).collect();
            return cl.iter().all(|&c| self.valid(c)).then_some(cl);
        }
        self.exact_chain(s.first, n)
    }

    fn dir_clusters(&self, s: &Set, deleted: bool) -> Option<Vec<u64>> {
        let n = s.size.div_ceil(self.cs).clamp(1, MAX_DIR_CLUSTERS);
        if !deleted {
            return if s.flags & 2 != 0 {
                Some(
                    (s.first..s.first + n)
                        .take_while(|&c| self.valid(c))
                        .collect(),
                )
            } else {
                Some(self.chain(s.first, MAX_DIR_CLUSTERS))
            };
        }
        if !self.valid(s.first) || self.allocated(s.first) {
            return None;
        }
        let cl: Vec<u64> = if s.flags & 2 != 0 {
            (s.first..s.first + n)
                .take_while(|&c| self.valid(c) && !self.allocated(c))
                .collect()
        } else {
            self.exact_chain(s.first, n)
                .filter(|ch| ch.iter().all(|&c| !self.allocated(c)))
                .unwrap_or_else(|| vec![s.first])
        };
        let b = self.disk.read(self.off(s.first), 32).ok()?;
        (b[0] & 0x7F == 0x05 || b[0] == 0).then_some(cl)
    }

    fn make_entry(&self, partition: u32, s: &Set) -> Entry {
        let dir = s.attr & 0x10 != 0;
        let cs = self.cs;
        let mut notes = Vec::new();
        if !s.checksum_ok {
            notes.push(Note::ChecksumMismatch);
        }
        let mut layout = Layout::Empty;
        let mut runs = Vec::new();
        let mut recoverable = true;
        let mut chain_used = false;
        if !dir && s.size > 0 && s.flags & 1 != 0 {
            let n = s.size.div_ceil(cs);
            match self.data_clusters(s) {
                Some(cl) => {
                    layout = Layout::Runs;
                    chain_used = s.flags & 2 == 0 && n > 1;
                    if chain_used {
                        notes.push(Note::ChainFromFreedFat);
                    }
                    for (k, c) in cl.into_iter().enumerate() {
                        match runs.last_mut() {
                            Some(Run {
                                lcn: Some(l),
                                clusters,
                                ..
                            }) if *l + *clusters == c => *clusters += 1,
                            _ => runs.push(Run {
                                vcn: k as u64,
                                lcn: Some(c),
                                clusters: 1,
                            }),
                        }
                    }
                }
                None if s.flags & 2 == 0 && n > 1 => {
                    layout = Layout::ChainLost;
                    notes.push(Note::ChainLost);
                    recoverable = false;
                }
                None => {
                    layout = Layout::Unreadable;
                    notes.push(Note::OutsideVolume);
                }
            }
            if s.valid < s.size {
                notes.push(Note::BeyondValidLength);
            }
            if runs.iter().any(|r| {
                r.lcn
                    .is_some_and(|l| self.off(l) + r.clusters * cs > self.end)
            }) {
                notes.push(Note::OutsideVolume);
            }
        } else if !dir && s.size > 0 {
            layout = Layout::Unreadable;
            notes.push(Note::RecordDamaged);
        }
        let (clusters, allocated) = count_runs(&runs, |c| self.allocated(c));
        let local = s.times.iter().any(|t| t.0.is_some() && t.1);
        let mut x = Entry {
            id: s.off,
            partition,
            name: s.name.clone(),
            path: None,
            dir,
            size: if dir { 0 } else { s.size },
            created: s.times[0].0,
            modified: s.times[1].0,
            accessed: s.times[2].0,
            local_time: local,
            layout,
            runs,
            run_offset: self.heap.wrapping_sub(2 * cs),
            cluster_size: cs as u32,
            clusters,
            allocated,
            overwritten: Overwrite::None,
            confidence: Confidence::Low,
            recoverable,
            notes,
            resident: None,
            init_size: Some(s.valid.min(s.size)),
            live: false,
            integrity: None,
            inode: None,
        };
        x.finish(false);
        if chain_used && x.confidence == Confidence::High {
            x.confidence = Confidence::Medium;
        }
        x
    }

    fn free_clusters(&self) -> u64 {
        (2..self.clusters + 2)
            .filter(|&c| !self.allocated(c))
            .count() as u64
    }
}

struct Walk<'a, 'b> {
    x: &'b Exfat<'a>,
    partition: u32,
    out: Vec<Entry>,
    seen: HashSet<u64>,
    truncated: bool,
    dirs: u64,
    tick: &'b mut dyn FnMut(&FsProgress),
}

impl Walk<'_, '_> {
    fn dir(&mut self, cl: Vec<u64>, path: &str, in_deleted: bool, depth: usize) -> Result<()> {
        self.dirs += 1;
        (self.tick)(&FsProgress {
            stage: "folders".into(),
            partition: self.partition,
            done: self.dirs,
            total: 0,
            found: self.out.len(),
        });
        let entries = self.x.entries(&cl)?;
        let mut sub: Vec<(String, Set, bool)> = Vec::new();
        let mut i = 0;
        while i < entries.len() {
            let t = entries[i].1[0];
            if t == 0 {
                break;
            }
            if in_deleted && !known_type(t) {
                break;
            }
            if t & 0x7F != 0x05 {
                i += 1;
                continue;
            }
            let Some((s, n)) = parse_set(&entries, i) else {
                i += 1;
                continue;
            };
            i += n;
            let p = format!("{path}/{}", s.name);
            if s.in_use && !in_deleted {
                if s.attr & 0x10 != 0 {
                    sub.push((p, s, false));
                }
                continue;
            }
            if s.in_use {
                continue;
            }
            if self.out.len() >= MAX_ENTRIES {
                self.truncated = true;
                break;
            }
            let mut e = self.x.make_entry(self.partition, &s);
            e.path = Some(p.clone());
            if in_deleted {
                e.notes.push(Note::InDeletedFolder);
            }
            self.out.push(e);
            if s.attr & 0x10 != 0 {
                sub.push((p, s, true));
            }
        }
        if depth >= MAX_DEPTH {
            return Ok(());
        }
        for (p, s, deleted) in sub {
            if !self.seen.insert(s.first) {
                continue;
            }
            match self.x.dir_clusters(&s, deleted) {
                Some(cl) if !cl.is_empty() => self.dir(cl, &p, deleted || in_deleted, depth + 1)?,
                _ if deleted => {
                    if let Some(e) = self.out.iter_mut().rev().find(|e| e.id == s.off) {
                        e.notes.push(Note::FolderOverwritten);
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }
}

pub fn scan(disk: &Disk, p: &Partition, tick: &mut dyn FnMut(&FsProgress)) -> Result<Volume> {
    let x = Exfat::open(disk, p)?;
    let root = x.chain(x.root, MAX_DIR_CLUSTERS);
    let mut w = Walk {
        x: &x,
        partition: p.index,
        out: Vec::new(),
        seen: HashSet::from([x.root]),
        truncated: false,
        dirs: 0,
        tick,
    };
    w.dir(root, "", false, 0)?;
    let (out, truncated, dirs) = (w.out, w.truncated, w.dirs);
    Ok(Volume {
        partition: p.index,
        fs: FsType::Exfat,
        label: x.label.clone(),
        cluster_size: x.cs as u32,
        total_clusters: x.clusters,
        free_clusters: Some(x.free_clusters()),
        scanned_records: dirs,
        entries: out,
        truncated,
        error: None,
        warnings: x.warnings.clone(),
    })
}
