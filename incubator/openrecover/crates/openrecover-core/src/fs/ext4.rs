use super::{
    count_runs, u16le, u32le, Confidence, Disk, Entry, FsProgress, FsType, Layout, Note, Overwrite,
    Partition, Run, Volume, MAX_ENTRIES, MAX_TABLE,
};
use crate::{Error, Result};
use std::collections::HashSet;

const ROOT: u64 = 2;
const MAX_DEPTH: usize = 64;
const MAX_DIR_BLOCKS: u64 = 65_536;
const MAX_EXTENTS: usize = 1 << 20;
const EXTENTS_FL: u32 = 0x8_0000;
const INLINE_FL: u32 = 0x1000_0000;
const ENCRYPT_FL: u32 = 0x800;
const INDEX_FL: u32 = 0x1000;

struct Group {
    inode_table: u64,
    flags: u16,
}

pub struct Ext<'a> {
    disk: &'a Disk<'a>,
    start: u64,
    end: u64,
    bs: u64,
    blocks: u64,
    first_data: u64,

    ipg: u64,
    isz: u64,
    inodes: u64,
    groups: Vec<Group>,
    bitmap: Vec<u8>,
    pub label: Option<String>,
    pub warnings: Vec<String>,
}

#[derive(Clone)]
struct Ino {
    mode: u16,
    size: u64,
    times: [Option<i64>; 3],
    dtime: u32,
    links: u16,
    flags: u32,
    block: [u8; 60],
}

impl Ino {
    fn parse(b: &[u8]) -> Ino {
        let t = |o: usize| {
            let v = u32le(b, o);
            (v != 0).then_some(i64::from(v))
        };
        let extra = if b.len() > 130 { u16le(b, 128) } else { 0 };
        let crtime = if b.len() >= 0x94 && extra >= 0x14 {
            t(0x90)
        } else {
            None
        };
        let mut block = [0u8; 60];
        block.copy_from_slice(&b[40..100]);
        Ino {
            mode: u16le(b, 0),
            size: u64::from(u32le(b, 4)) | u64::from(u32le(b, 108)) << 32,
            times: [crtime.or(t(12)), t(16), t(8)],
            dtime: u32le(b, 20),
            links: u16le(b, 26),
            flags: u32le(b, 32),
            block,
        }
    }
    fn is_dir(&self) -> bool {
        self.mode & 0xF000 == 0x4000
    }
    fn is_reg(&self) -> bool {
        self.mode & 0xF000 == 0x8000
    }
    fn in_use(&self) -> bool {
        self.links > 0 && self.dtime == 0
    }
    fn map_empty(&self) -> bool {
        if self.flags & EXTENTS_FL != 0 {
            u16le(&self.block, 2) == 0
        } else if self.flags & INLINE_FL != 0 {
            false
        } else {
            self.block.iter().all(|&b| b == 0)
        }
    }
}

struct Ext4Extent {
    lblk: u64,
    phys: Option<u64>,
    len: u64,
}

impl<'a> Ext<'a> {
    pub fn open(disk: &'a Disk<'a>, p: &Partition) -> Result<Ext<'a>> {
        let bad = |s: &str| Error::Io(format!("partition {}: {s}", p.index));
        let s = disk.read(p.start + 1024, 1024)?;
        if u16le(&s, 56) != 0xEF53 {
            return Err(bad("no ext2/3/4 superblock"));
        }
        let log = u32le(&s, 24);
        let bpg = u64::from(u32le(&s, 32));
        let ipg = u64::from(u32le(&s, 40));
        let inodes = u64::from(u32le(&s, 0));
        let incompat = u32le(&s, 96);
        let is64 = incompat & 0x80 != 0;
        let blocks = u64::from(u32le(&s, 4))
            | if is64 {
                u64::from(u32le(&s, 0x150)) << 32
            } else {
                0
            };
        let isz = if u32le(&s, 76) == 0 {
            128
        } else {
            u64::from(u16le(&s, 88))
        };
        if log > 6
            || bpg == 0
            || ipg == 0
            || inodes == 0
            || blocks == 0
            || !(128..=1024).contains(&isz)
            || !isz.is_power_of_two()
        {
            return Err(bad("invalid ext superblock"));
        }
        if incompat & 0x10 != 0 {
            return Err(bad("the meta_bg group descriptor layout is not supported"));
        }
        let bs = 1024u64 << log;
        let first_data = u64::from(u32le(&s, 20));
        let mut warnings = Vec::new();
        if incompat & 0x4 != 0 {
            warnings.push("the journal was not replayed (the file system was not unmounted cleanly); metadata may be out of date".into());
        }
        if incompat & 0x1_0000 != 0 {
            warnings.push(
                "the file system uses ext4 encryption; encrypted files cannot be read".into(),
            );
        }
        let desc = if is64 {
            u64::from(u16le(&s, 0xFE)).max(32)
        } else {
            32
        };
        let ngroups = (blocks - first_data).div_ceil(bpg);
        if ngroups * desc > MAX_TABLE || blocks.div_ceil(8) > MAX_TABLE {
            return Err(bad("the group descriptor table is too large"));
        }
        let gd = disk.read(p.start + (first_data + 1) * bs, (ngroups * desc) as usize)?;
        let mut groups = Vec::with_capacity(ngroups as usize);
        let hi = |d: &[u8], o: usize| {
            if is64 && desc >= 64 {
                u64::from(u32le(d, o)) << 32
            } else {
                0
            }
        };
        let mut bitmap = Vec::with_capacity((ngroups * bpg / 8) as usize);
        for d in gd.chunks_exact(desc as usize) {
            let bb = u64::from(u32le(d, 0)) | hi(d, 0x20);
            let it = u64::from(u32le(d, 8)) | hi(d, 0x28);
            let flags = u16le(d, 0x12);
            let n = (bpg / 8) as usize;
            if flags & 2 != 0 || bb == 0 || bb >= blocks {
                bitmap.extend(std::iter::repeat_n(0u8, n));
            } else {
                let b = disk.read(p.start + bb * bs, (bs as usize).min(n))?;
                bitmap.extend_from_slice(&b);
                bitmap.resize(bitmap.len() + n - b.len(), 0);
            }
            groups.push(Group {
                inode_table: it,
                flags,
            });
        }
        let name = s[120..136].split(|&c| c == 0).next().unwrap_or(&[]);
        let label = String::from_utf8_lossy(name).trim().to_string();
        Ok(Ext {
            disk,
            start: p.start,
            end: p.start + p.length.min(blocks.saturating_mul(bs)),
            bs,
            blocks,
            first_data,
            ipg,
            isz,
            inodes,
            groups,
            bitmap,
            label: (!label.is_empty()).then_some(label),
            warnings,
        })
    }

    pub fn allocated(&self, b: u64) -> bool {
        if b < self.first_data || b >= self.blocks {
            return true;
        }
        let i = b - self.first_data;
        self.bitmap
            .get((i / 8) as usize)
            .is_none_or(|x| x >> (i % 8) & 1 == 1)
    }

    fn inode_off(&self, n: u64) -> Option<u64> {
        if n == 0 || n > self.inodes {
            return None;
        }
        let g = self.groups.get(((n - 1) / self.ipg) as usize)?;
        if g.inode_table == 0 || g.inode_table >= self.blocks {
            return None;
        }
        Some(self.start + g.inode_table * self.bs + ((n - 1) % self.ipg) * self.isz)
    }

    fn inode(&self, n: u64) -> Result<Option<Ino>> {
        let Some(off) = self.inode_off(n) else {
            return Ok(None);
        };
        if off + self.isz > self.end {
            return Ok(None);
        }
        Ok(Some(Ino::parse(&self.disk.read(off, self.isz as usize)?)))
    }

    fn block(&self, b: u64) -> Result<Vec<u8>> {
        if b >= self.blocks || self.start + (b + 1) * self.bs > self.end {
            return Err(Error::Io(format!("block {b} lies outside the volume")));
        }
        self.disk.read(self.start + b * self.bs, self.bs as usize)
    }

    fn extent_node(&self, node: &[u8], depth: usize, out: &mut Vec<Ext4Extent>) -> Option<()> {
        if u16le(node, 0) != 0xF30A || depth > 5 || out.len() > MAX_EXTENTS {
            return None;
        }
        let n = u16le(node, 2) as usize;
        let d = u16le(node, 6);
        if 12 + n * 12 > node.len() {
            return None;
        }
        for i in 0..n {
            let e = &node[12 + i * 12..24 + i * 12];
            if d == 0 {
                let raw = u64::from(u16le(e, 4));
                let (len, uninit) = if raw > 32768 {
                    (raw - 32768, true)
                } else {
                    (raw, false)
                };
                let phys = u64::from(u16le(e, 6)) << 32 | u64::from(u32le(e, 8));
                out.push(Ext4Extent {
                    lblk: u64::from(u32le(e, 0)),
                    phys: (!uninit).then_some(phys),
                    len,
                });
            } else {
                let leaf = u64::from(u32le(e, 4)) | u64::from(u16le(e, 8)) << 32;
                let b = self.block(leaf).ok()?;
                self.extent_node(&b, depth + 1, out)?;
            }
        }
        Some(())
    }

    fn indirect(
        &self,
        b: u64,
        level: u32,
        lblk: &mut u64,
        out: &mut Vec<Ext4Extent>,
    ) -> Option<()> {
        let per = self.bs / 4;
        if b == 0 {
            *lblk += per.pow(level);
            return Some(());
        }
        let data = self.block(b).ok()?;
        for p in data.as_chunks::<4>().0 {
            let v = u64::from(u32::from_le_bytes(*p));
            if level == 1 {
                if v != 0 {
                    out.push(Ext4Extent {
                        lblk: *lblk,
                        phys: Some(v),
                        len: 1,
                    });
                }
                *lblk += 1;
            } else {
                self.indirect(v, level - 1, lblk, out)?;
            }
            if out.len() > MAX_EXTENTS {
                return None;
            }
        }
        Some(())
    }

    fn mapping(&self, ino: &Ino) -> Option<Vec<Ext4Extent>> {
        let mut out = Vec::new();
        if ino.flags & EXTENTS_FL != 0 {
            self.extent_node(&ino.block, 0, &mut out)?;
        } else {
            let ptr: Vec<u64> = ino
                .block
                .as_chunks::<4>()
                .0
                .iter()
                .map(|c| u64::from(u32::from_le_bytes(*c)))
                .collect();
            for (i, &v) in ptr[..12].iter().enumerate() {
                if v != 0 {
                    out.push(Ext4Extent {
                        lblk: i as u64,
                        phys: Some(v),
                        len: 1,
                    });
                }
            }
            let mut l = 12;
            for (k, &v) in ptr[12..15].iter().enumerate() {
                self.indirect(v, k as u32 + 1, &mut l, &mut out)?;
            }
        }
        out.sort_by_key(|e| e.lblk);
        Some(out)
    }

    fn runs(&self, ino: &Ino) -> std::result::Result<(Vec<Run>, Vec<Note>), Note> {
        let ext = self.mapping(ino).ok_or(Note::RecordDamaged)?;
        let need = ino.size.div_ceil(self.bs);
        let mut runs: Vec<Run> = Vec::new();
        let mut notes = Vec::new();
        let mut v = 0u64;
        for e in ext {
            if e.lblk < v || e.len == 0 {
                return Err(Note::RecordDamaged);
            }
            if v >= need {
                break;
            }
            if e.lblk > v {
                runs.push(Run {
                    vcn: v,
                    lcn: None,
                    clusters: e.lblk - v,
                });
                notes.push(Note::Sparse);
            }
            if e.phys.is_none() {
                notes.push(Note::Uninitialized);
            }
            if e.phys.is_some_and(|p| p + e.len > self.blocks) {
                return Err(Note::OutsideVolume);
            }
            match (runs.last_mut(), e.phys) {
                (
                    Some(Run {
                        lcn: Some(l),
                        clusters,
                        vcn,
                    }),
                    Some(p),
                ) if *vcn + *clusters == e.lblk && *l + *clusters == p => *clusters += e.len,
                _ => runs.push(Run {
                    vcn: e.lblk,
                    lcn: e.phys,
                    clusters: e.len,
                }),
            }
            v = e.lblk + e.len;
        }
        if v < need {
            runs.push(Run {
                vcn: v,
                lcn: None,
                clusters: need - v,
            });
            notes.push(Note::Sparse);
        }
        notes.dedup();
        Ok((runs, notes))
    }

    fn entry(&self, partition: u32, id: u64, n: u64, ino: &Ino, live: bool) -> Entry {
        let mut x = Entry {
            id,
            partition,
            name: String::new(),
            path: None,
            dir: ino.is_dir(),
            size: if ino.is_dir() { 0 } else { ino.size },
            created: ino.times[0],
            modified: ino.times[1],
            accessed: ino.times[2],
            local_time: false,
            layout: Layout::Empty,
            runs: vec![],
            run_offset: self.start,
            cluster_size: self.bs as u32,
            clusters: 0,
            allocated: 0,
            overwritten: Overwrite::None,
            confidence: Confidence::Low,
            recoverable: true,
            notes: vec![],
            live,
            integrity: None,
            inode: Some(n),
            resident: None,
            init_size: None,
        };
        if ino.flags & ENCRYPT_FL != 0 {
            x.notes.push(Note::Encrypted);
        }
        if x.dir || ino.size == 0 {
            if !x.dir && !live && ino.map_empty() {
                x.layout = Layout::Unreadable;
                x.notes.push(Note::ExtentsCleared);
                x.recoverable = false;
            }
            x.finish(false);
            return x;
        }
        if ino.flags & INLINE_FL != 0 {
            x.notes.push(Note::InlineData);
            if ino.size <= 60 {
                x.layout = Layout::Resident;
                x.resident = Some(ino.block[..ino.size as usize].to_vec());
            } else {
                x.layout = Layout::Unreadable;
            }
            x.finish(false);
            return x;
        }
        if !live && ino.map_empty() {
            x.layout = Layout::Unreadable;
            x.notes.push(Note::ExtentsCleared);
            x.recoverable = false;
            x.finish(false);
            return x;
        }
        match self.runs(ino) {
            Ok((runs, notes)) => {
                x.layout = Layout::Runs;
                x.notes.extend(notes);
                if !live {
                    let (t, u) = count_runs(&runs, |b| self.allocated(b));
                    x.clusters = t;
                    x.allocated = u;
                } else {
                    x.clusters = runs
                        .iter()
                        .filter(|r| r.lcn.is_some())
                        .map(|r| r.clusters)
                        .sum();
                }
                x.runs = runs;
            }
            Err(n) => {
                x.layout = Layout::Unreadable;
                x.notes.push(n);
            }
        }
        x.finish(false);
        x
    }

    fn dir_blocks(&self, ino: &Ino) -> Vec<(u64, Vec<u8>)> {
        let mut out = Vec::new();
        let Some(ext) = self.mapping(ino) else {
            return out;
        };
        for e in ext {
            let Some(p) = e.phys else { continue };
            for k in 0..e.len {
                if out.len() as u64 >= MAX_DIR_BLOCKS {
                    return out;
                }
                if let Ok(b) = self.block(p + k) {
                    out.push((self.start + (p + k) * self.bs, b));
                }
            }
        }
        out
    }

    fn free_blocks(&self) -> u64 {
        (self.first_data..self.blocks)
            .filter(|&b| !self.allocated(b))
            .count() as u64
    }
}

struct Name {
    off: u64,
    ino: u64,
    name: String,
    deleted: bool,
}

fn plausible(b: &[u8], q: usize, end: usize, inodes: u64) -> Option<(u64, usize, String)> {
    if q + 8 > end {
        return None;
    }
    let ino = u64::from(u32le(b, q));
    let rl = u16le(b, q + 4) as usize;
    let nl = b[q + 6] as usize;
    let ft = b[q + 7];
    if ino == 0
        || ino > inodes
        || nl == 0
        || rl < 8 + nl
        || !rl.is_multiple_of(4)
        || q + 8 + nl > end
        || ft > 7
    {
        return None;
    }
    let raw = &b[q + 8..q + 8 + nl];
    if raw.iter().any(|&c| c == 0 || c == b'/') {
        return None;
    }
    let name = std::str::from_utf8(raw).ok()?.to_string();
    (name != "." && name != "..").then_some((ino, (8 + nl + 3) & !3, name))
}

fn names(blocks: &[(u64, Vec<u8>)], indexed: bool, inodes: u64, all_deleted: bool) -> Vec<Name> {
    let mut out = Vec::new();
    for (k, (base, b)) in blocks.iter().enumerate() {
        let bs = b.len();
        if u32le(b, 0) == 0 && u16le(b, 4) as usize == bs.min(65535) {
            continue;
        }
        let mut p = 0;
        while p + 8 <= bs {
            let ino = u64::from(u32le(b, p));
            let rl = u16le(b, p + 4) as usize;
            let nl = b[p + 6] as usize;
            if rl < 8 || p + rl > bs || !rl.is_multiple_of(4) {
                break;
            }
            let mut used = 8;
            if ino != 0 && nl > 0 && 8 + nl <= rl {
                used = (8 + nl + 3) & !3;
                let raw = &b[p + 8..p + 8 + nl];
                let name = String::from_utf8_lossy(raw).to_string();
                if name != "." && name != ".." {
                    out.push(Name {
                        off: base + p as u64,
                        ino,
                        name: name.clone(),
                        deleted: all_deleted,
                    });
                } else if name == ".." && indexed && k == 0 {
                    break;
                }
            }
            let end = p + rl;
            let mut q = p + used;
            while q + 8 <= end {
                match plausible(b, q, end, inodes) {
                    Some((ino, len, name)) => {
                        out.push(Name {
                            off: base + q as u64,
                            ino,
                            name,
                            deleted: true,
                        });
                        q += len;
                    }
                    None => q += 4,
                }
            }
            p = end;
        }
    }
    out
}

struct Walk<'a, 'b> {
    x: &'b Ext<'a>,
    partition: u32,
    out: Vec<Entry>,
    seen_dirs: HashSet<u64>,
    named: HashSet<u64>,
    truncated: bool,
    dirs: u64,
    tick: &'b mut dyn FnMut(&FsProgress),
}

impl Walk<'_, '_> {
    fn push(&mut self, e: Entry) -> bool {
        if self.out.len() >= MAX_ENTRIES {
            self.truncated = true;
            return false;
        }
        self.out.push(e);
        true
    }

    fn dir(&mut self, ino: &Ino, path: &str, in_deleted: bool, depth: usize) -> Result<()> {
        self.dirs += 1;
        (self.tick)(&FsProgress {
            stage: "folders".into(),
            partition: self.partition,
            done: self.dirs,
            total: 0,
            found: self.out.len(),
        });
        let blocks = self.x.dir_blocks(ino);
        let list = names(
            &blocks,
            ino.flags & INDEX_FL != 0,
            self.x.inodes,
            in_deleted,
        );
        let mut sub = Vec::new();
        for nm in list {
            let Some(i) = self.x.inode(nm.ino)? else {
                continue;
            };
            let p = format!("{path}/{}", nm.name);
            let deleted = nm.deleted || in_deleted;
            if !deleted {
                if !(i.is_dir() || i.is_reg()) {
                    continue;
                }
                let mut e = self.x.entry(self.partition, nm.off, nm.ino, &i, true);
                e.name = nm.name.clone();
                e.path = Some(p.clone());
                self.named.insert(nm.ino);
                if !self.push(e) {
                    return Ok(());
                }
                if i.is_dir() {
                    sub.push((nm.ino, i, p, false));
                }
                continue;
            }
            let mut e = if i.in_use() {
                let mut e = self.x.entry(self.partition, nm.off, nm.ino, &i, false);
                e.notes.push(Note::InodeReused);
                e.recoverable = false;
                e.runs.clear();
                e.layout = Layout::Unreadable;
                e.clusters = 0;
                e.allocated = 0;
                e.size = 0;
                e.dir = false;
                e.finish(false);
                e
            } else {
                self.named.insert(nm.ino);
                self.x.entry(self.partition, nm.off, nm.ino, &i, false)
            };
            e.name = nm.name.clone();
            e.path = Some(p.clone());
            if in_deleted {
                e.notes.push(Note::InDeletedFolder);
            }
            if e.dir && !i.in_use() && !i.map_empty() {
                sub.push((nm.ino, i.clone(), p, true));
            }
            if !self.push(e) {
                return Ok(());
            }
        }
        if depth >= MAX_DEPTH {
            return Ok(());
        }
        for (n, i, p, deleted) in sub {
            if self.seen_dirs.insert(n) {
                self.dir(&i, &p, deleted || in_deleted, depth + 1)?;
            }
        }
        Ok(())
    }

    fn orphans(&mut self) -> Result<()> {
        let x = self.x;
        for (g, grp) in x.groups.iter().enumerate() {
            (self.tick)(&FsProgress {
                stage: "inodes".into(),
                partition: self.partition,
                done: g as u64 + 1,
                total: x.groups.len() as u64,
                found: self.out.len(),
            });
            if grp.flags & 1 != 0 || grp.inode_table == 0 || grp.inode_table >= x.blocks {
                continue;
            }
            let off = x.start + grp.inode_table * x.bs;
            let len = x.ipg * x.isz;
            if off + len > x.end || len > MAX_TABLE {
                continue;
            }
            let t = x.disk.read(off, len as usize)?;
            for (k, raw) in t.chunks_exact(x.isz as usize).enumerate() {
                let n = g as u64 * x.ipg + k as u64 + 1;
                if n < 11 || self.named.contains(&n) {
                    continue;
                }
                let i = Ino::parse(raw);
                if i.dtime == 0 || i.links != 0 || !i.is_reg() || i.size == 0 || i.map_empty() {
                    continue;
                }
                let mut e = x.entry(self.partition, off + k as u64 * x.isz, n, &i, false);
                e.name = format!("inode {n}");
                e.notes.push(Note::PathUnknown);
                if !self.push(e) {
                    return Ok(());
                }
            }
        }
        Ok(())
    }
}

pub fn scan(disk: &Disk, p: &Partition, tick: &mut dyn FnMut(&FsProgress)) -> Result<Volume> {
    let x = Ext::open(disk, p)?;
    let root = x.inode(ROOT)?.filter(|i| i.is_dir()).ok_or_else(|| {
        Error::Io(format!(
            "partition {}: the root folder inode is damaged",
            p.index
        ))
    })?;
    let mut w = Walk {
        x: &x,
        partition: p.index,
        out: Vec::new(),
        seen_dirs: HashSet::from([ROOT]),
        named: HashSet::new(),
        truncated: false,
        dirs: 0,
        tick,
    };
    w.dir(&root, "", false, 0)?;
    w.orphans()?;
    let (out, truncated, dirs) = (w.out, w.truncated, w.dirs);
    Ok(Volume {
        partition: p.index,
        fs: FsType::Ext,
        label: x.label.clone(),
        cluster_size: x.bs as u32,
        total_clusters: x.blocks,
        free_clusters: Some(x.free_blocks()),
        scanned_records: dirs,
        entries: out,
        truncated,
        error: None,
        warnings: x.warnings.clone(),
    })
}
