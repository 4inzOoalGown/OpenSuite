use super::{
    count_runs, u16le, u32le, u64le, utf16, Confidence, Disk, Entry, FsProgress, Layout, Note,
    Overwrite, Partition, Run, Volume, MAX_ENTRIES, MAX_TABLE,
};
use crate::{Error, Result};
use std::collections::HashMap;

const ROOT: u64 = 5;
const CHUNK_RECORDS: u64 = 1024;

pub struct Ntfs<'a> {
    disk: &'a Disk<'a>,
    start: u64,
    end: u64,
    cs: u64,
    bps: usize,
    rec: usize,
    total_clusters: u64,
    mft: Vec<Run>,
    records: u64,
    bitmap: Vec<u8>,
}

#[derive(Debug, Clone, Default)]
pub struct Data {
    pub resident: Option<Vec<u8>>,
    pub start_vcn: u64,
    pub runs: Vec<Run>,
    pub real: u64,
    pub init: u64,
    pub flags: u16,
    pub ok: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Rec {
    pub seq: u16,
    pub in_use: bool,
    pub dir: bool,
    pub base: u64,
    pub base_seq: u16,
    pub name: Option<(String, u64, u16)>,
    pub times: [Option<i64>; 3],
    pub data: Vec<Data>,
    pub attr_list: Option<ListData>,
    pub streams: usize,
}

#[derive(Debug, Clone)]
pub enum ListData {
    Resident(Vec<u8>),
    Runs(Vec<Run>, u64),
    Damaged,
}

const MAX_LIST: u64 = 1 << 20;

fn filetime(v: u64) -> Option<i64> {
    (v != 0).then(|| (v / 10_000_000) as i64 - 11_644_473_600)
}

pub fn decode_runs(b: &[u8], start_vcn: u64) -> Option<Vec<Run>> {
    let mut out = Vec::new();
    let mut pos = 0;
    let mut lcn: i64 = 0;
    let mut vcn = start_vcn;
    while pos < b.len() {
        let h = b[pos];
        if h == 0 {
            return Some(out);
        }
        let (ls, os) = ((h & 0x0F) as usize, (h >> 4) as usize);
        if ls == 0 || ls > 8 || os > 8 || pos + 1 + ls + os > b.len() {
            return None;
        }
        let mut len = 0u64;
        for i in 0..ls {
            len |= u64::from(b[pos + 1 + i]) << (8 * i);
        }
        let run_lcn = if os == 0 {
            None
        } else {
            let mut off = 0i64;
            for i in 0..os {
                off |= i64::from(b[pos + 1 + ls + i]) << (8 * i);
            }
            if os < 8 && b[pos + ls + os] & 0x80 != 0 {
                off -= 1i64 << (8 * os);
            }
            lcn = lcn.checked_add(off)?;
            if lcn < 0 {
                return None;
            }
            Some(lcn as u64)
        };
        if len == 0 {
            return None;
        }
        out.push(Run {
            vcn,
            lcn: run_lcn,
            clusters: len,
        });
        vcn = vcn.checked_add(len)?;
        pos += 1 + ls + os;
    }
    None
}

pub fn fixup(r: &mut [u8], bps: usize) -> bool {
    let uo = u16le(r, 4) as usize;
    let uc = u16le(r, 6) as usize;
    if uc == 0 || uo + uc * 2 > r.len() {
        return false;
    }
    let usn = [r[uo], r[uo + 1]];
    for i in 1..uc {
        let p = i * bps - 2;
        if p + 2 > r.len() {
            break;
        }
        if r[p..p + 2] != usn {
            return false;
        }
        r[p] = r[uo + 2 * i];
        r[p + 1] = r[uo + 2 * i + 1];
    }
    true
}

pub fn parse(r: &[u8]) -> Option<Rec> {
    if &r[0..4] != b"FILE" {
        return None;
    }
    let flags = u16le(r, 0x16);
    let used = (u32le(r, 0x18) as usize).min(r.len());
    let base_ref = u64le(r, 0x20);
    let mut rec = Rec {
        seq: u16le(r, 0x10),
        in_use: flags & 1 != 0,
        dir: flags & 2 != 0,
        base: base_ref & 0xFFFF_FFFF_FFFF,
        base_seq: (base_ref >> 48) as u16,
        ..Rec::default()
    };
    let mut best_ns = u8::MAX;
    let mut off = u16le(r, 0x14) as usize;
    while off + 16 <= used {
        let t = u32le(r, off);
        let len = u32le(r, off + 4) as usize;
        if t == 0xFFFF_FFFF || len < 16 || off + len > used {
            break;
        }
        let a = &r[off..off + len];
        let nonres = a[8] != 0;
        let name_len = a[9] as usize;
        let aflags = u16le(a, 12);
        let value = (!nonres).then(|| {
            let vl = u32le(a, 16) as usize;
            let vo = u16le(a, 20) as usize;
            a.get(vo..vo + vl)
        });
        match t {
            0x10 => {
                if let Some(Some(v)) = value {
                    rec.times = [
                        filetime(u64le(v, 0)),
                        filetime(u64le(v, 8)),
                        filetime(u64le(v, 24)),
                    ];
                }
            }
            0x20 => {
                rec.attr_list = Some(match value {
                    Some(Some(v)) => ListData::Resident(v.to_vec()),
                    Some(None) => ListData::Damaged,
                    None if len >= 64 => {
                        let ro = u16le(a, 32) as usize;
                        match a.get(ro..).and_then(|b| decode_runs(b, 0)) {
                            Some(runs) => ListData::Runs(runs, u64le(a, 48)),
                            None => ListData::Damaged,
                        }
                    }
                    None => ListData::Damaged,
                })
            }
            0x30 => {
                if let Some(Some(v)) = value {
                    if v.len() >= 66 {
                        let ns = v[65];
                        let n = v[64] as usize;
                        let rank = match ns {
                            1 | 3 => 0,
                            0 => 1,
                            _ => 2,
                        };
                        if rank < best_ns && v.len() >= 66 + 2 * n {
                            best_ns = rank;
                            let p = u64le(v, 0);
                            rec.name = Some((
                                utf16(&v[66..66 + 2 * n]),
                                p & 0xFFFF_FFFF_FFFF,
                                (p >> 48) as u16,
                            ));
                        }
                    }
                }
            }
            0x80 if name_len > 0 => rec.streams += 1,
            0x80 => {
                let mut d = Data {
                    flags: aflags,
                    ok: true,
                    ..Data::default()
                };
                if nonres {
                    if len < 64 {
                        break;
                    }
                    d.start_vcn = u64le(a, 16);
                    let ro = u16le(a, 32) as usize;
                    d.real = u64le(a, 48);
                    d.init = u64le(a, 56);
                    match a.get(ro..).and_then(|b| decode_runs(b, d.start_vcn)) {
                        Some(runs) => d.runs = runs,
                        None => d.ok = false,
                    }
                } else if let Some(v) = value {
                    match v {
                        Some(v) => {
                            d.real = v.len() as u64;
                            d.init = d.real;
                            d.resident = Some(v.to_vec());
                        }
                        None => d.ok = false,
                    }
                }
                rec.data.push(d);
            }
            _ => {}
        }
        off += len;
    }
    Some(rec)
}

impl<'a> Ntfs<'a> {
    pub fn open(disk: &'a Disk<'a>, p: &Partition) -> Result<Ntfs<'a>> {
        let bad = |s: &str| Error::Io(format!("partition {}: {s}", p.index));
        let b = disk.read(p.start, 512)?;
        let bps = u64::from(u16le(&b, 11));
        let spc = b[13];
        let cs = if spc > 0x80 {
            1u64.checked_shl(256 - u32::from(spc)).unwrap_or(0)
        } else {
            bps * u64::from(spc)
        };
        if !matches!(bps, 512 | 1024 | 2048 | 4096) || cs == 0 || cs > (2 << 20) {
            return Err(bad("invalid NTFS boot sector"));
        }
        let total_sectors = u64le(&b, 0x28);
        let total_clusters = (total_sectors * bps / cs).min(p.length / cs);
        let cpr = b[0x40] as i8;
        let rec = if cpr < 0 {
            1usize
                .checked_shl(u32::from(cpr.unsigned_abs()))
                .unwrap_or(0)
        } else {
            cpr as usize * cs as usize
        };
        if !(256..=65536).contains(&rec) || rec % bps as usize != 0 {
            return Err(bad("invalid MFT record size"));
        }
        let mft_lcn = u64le(&b, 0x30);
        if mft_lcn >= total_clusters {
            return Err(bad("the MFT lies outside the volume"));
        }
        let mut n = Ntfs {
            disk,
            start: p.start,
            end: p.start + p.length.min(total_sectors * bps + bps),
            cs,
            bps: bps as usize,
            rec,
            total_clusters,
            mft: vec![Run {
                vcn: 0,
                lcn: Some(mft_lcn),
                clusters: (rec as u64).div_ceil(cs),
            }],
            records: 1,
            bitmap: Vec::new(),
        };
        let r0 = n
            .record(0)?
            .and_then(|r| parse(&r))
            .ok_or_else(|| bad("MFT record 0 ($MFT) is damaged"))?;
        let d = r0
            .data
            .into_iter()
            .find(|d| d.start_vcn == 0 && d.resident.is_none() && d.ok)
            .ok_or_else(|| bad("$MFT has no data runs"))?;
        n.records = d.real / rec as u64;
        n.mft = d.runs;
        let bm = n
            .record(6)?
            .and_then(|r| parse(&r))
            .and_then(|r| r.data.into_iter().find(|d| d.start_vcn == 0 && d.ok))
            .ok_or_else(|| bad("$Bitmap is damaged"))?;
        let need = total_clusters.div_ceil(8).min(bm.real);
        if need > MAX_TABLE {
            return Err(bad("the cluster bitmap is larger than 512 MiB"));
        }
        n.bitmap = match bm.resident {
            Some(v) => v,
            None => n.read_virtual(&bm.runs, 0, need as usize)?,
        };
        Ok(n)
    }

    fn read_virtual(&self, runs: &[Run], voff: u64, len: usize) -> Result<Vec<u8>> {
        let mut out = vec![0u8; len];
        let mut done = 0usize;
        while done < len {
            let v = voff + done as u64;
            let vcn = v / self.cs;
            let r = runs
                .iter()
                .find(|r| vcn >= r.vcn && vcn < r.vcn + r.clusters)
                .ok_or_else(|| Error::Io(format!("virtual offset {v} is not mapped")))?;
            let run_end = (r.vcn + r.clusters) * self.cs;
            let n = ((run_end - v) as usize).min(len - done);
            if let Some(l) = r.lcn {
                let off = self.start + l * self.cs + (v - r.vcn * self.cs);
                if off + n as u64 > self.end {
                    return Err(Error::Io("a run lies outside the volume".into()));
                }
                let b = self.disk.read(off, n)?;
                out[done..done + n].copy_from_slice(&b);
            }
            done += n;
        }
        Ok(out)
    }

    pub fn record(&self, i: u64) -> Result<Option<Vec<u8>>> {
        let mut r = self.read_virtual(&self.mft, i * self.rec as u64, self.rec)?;
        if &r[0..4] != b"FILE" || !fixup(&mut r, self.bps) {
            return Ok(None);
        }
        Ok(Some(r))
    }

    fn list_bytes(&self, l: &ListData) -> Option<Vec<u8>> {
        match l {
            ListData::Resident(v) => Some(v.clone()),
            ListData::Runs(runs, size) if *size <= MAX_LIST => {
                if runs.iter().any(|r| {
                    r.lcn
                        .is_some_and(|c| (c..c + r.clusters).any(|c| self.allocated(c)))
                }) {
                    return None;
                }
                self.read_virtual(runs, 0, *size as usize).ok()
            }
            _ => None,
        }
    }

    pub fn list_extents(&self, id: u64, rec: &Rec) -> Option<Vec<Data>> {
        let b = self.list_bytes(rec.attr_list.as_ref()?)?;
        let mut out = Vec::new();
        let mut o = 0;
        while o + 26 <= b.len() {
            let t = u32le(&b, o);
            let len = u16le(&b, o + 4) as usize;
            if len < 26 || o + len > b.len() {
                return None;
            }
            let name_len = b[o + 6];
            let vcn = u64le(&b, o + 8);
            let mref = u64le(&b, o + 16);
            let (n, seq) = (mref & 0xFFFF_FFFF_FFFF, (mref >> 48) as u16);
            if t == 0x80 && name_len == 0 && n != id {
                let r = self.record(n).ok()??;
                let x = parse(&r)?;
                if x.base != id || !seq_follows(seq, x.seq) {
                    return None;
                }
                let d = x.data.into_iter().find(|d| d.start_vcn == vcn)?;
                out.push(d);
            }
            o += len;
        }
        Some(out)
    }

    pub fn label(&self) -> Option<String> {
        let r = self.record(3).ok()??;
        let used = (u32le(&r, 0x18) as usize).min(r.len());
        let mut off = u16le(&r, 0x14) as usize;
        while off + 24 <= used {
            let t = u32le(&r, off);
            let len = u32le(&r, off + 4) as usize;
            if t == 0xFFFF_FFFF || len < 24 || off + len > used {
                break;
            }
            if t == 0x60 && r[off + 8] == 0 {
                let vl = u32le(&r, off + 16) as usize;
                let vo = off + u16le(&r, off + 20) as usize;
                let s = utf16(r.get(vo..vo + vl)?);
                return (!s.is_empty()).then_some(s);
            }
            off += len;
        }
        None
    }

    pub fn allocated(&self, c: u64) -> bool {
        self.bitmap
            .get((c / 8) as usize)
            .is_none_or(|b| b >> (c % 8) & 1 == 1)
    }

    fn free_clusters(&self) -> u64 {
        (0..self.total_clusters)
            .filter(|&c| !self.allocated(c))
            .count() as u64
    }

    pub fn entry(&self, partition: u32, id: u64, r: &Rec, ext: &[Data]) -> Entry {
        let (name, _, _) = r.name.clone().unwrap_or_default();
        let mut notes = Vec::new();
        let mut pieces: Vec<Data> = r.data.iter().chain(ext.iter()).cloned().collect();
        pieces.sort_by_key(|d| d.start_vcn);
        pieces.dedup_by_key(|d| d.start_vcn);
        let first = pieces.iter().find(|d| d.start_vcn == 0).cloned();
        if r.streams > 0 {
            notes.push(Note::NamedStreams);
        }
        let cs = self.cs;
        let mut x = Entry {
            id,
            partition,
            name,
            path: None,
            dir: r.dir,
            size: 0,
            created: r.times[0],
            modified: r.times[1],
            accessed: r.times[2],
            local_time: false,
            layout: Layout::Empty,
            runs: vec![],
            run_offset: self.start,
            cluster_size: cs as u32,
            clusters: 0,
            allocated: 0,
            overwritten: Overwrite::None,
            confidence: Confidence::Low,
            recoverable: true,
            notes,
            resident: None,
            init_size: None,
            live: false,
            integrity: None,
            inode: None,
        };
        if let Some(d) = first.filter(|_| !r.dir) {
            x.size = d.real;
            if d.flags & 0x0001 != 0 {
                x.notes.push(Note::Compressed);
            }
            if d.flags & 0x4000 != 0 {
                x.notes.push(Note::Encrypted);
            }
            if !d.ok {
                x.notes.push(Note::RecordDamaged);
                x.layout = Layout::Unreadable;
            } else if let Some(v) = d.resident {
                x.layout = Layout::Resident;
                x.resident = Some(v);
            } else if d.real > 0 {
                x.layout = Layout::Runs;
                x.init_size = Some(d.init);
                if d.init < d.real {
                    x.notes.push(Note::BeyondValidLength);
                }
                let need = d.real.div_ceil(cs);
                let mut runs: Vec<Run> = pieces
                    .iter()
                    .filter(|p| p.ok && p.resident.is_none())
                    .flat_map(|p| p.runs.clone())
                    .collect();
                runs.sort_by_key(|r| r.vcn);
                let mut v = 0;
                let mut out = Vec::new();
                for mut r in runs {
                    if v >= need || r.vcn != v {
                        break;
                    }
                    r.clusters = r.clusters.min(need - v);
                    v += r.clusters;
                    out.push(r);
                }
                if v < need {
                    x.notes.push(Note::RunsIncomplete);
                    x.recoverable = false;
                }
                if out.iter().any(|r| r.lcn.is_none()) {
                    x.notes.push(Note::Sparse);
                }
                if out
                    .iter()
                    .any(|r| r.lcn.is_some_and(|l| l + r.clusters > self.total_clusters))
                {
                    x.notes.push(Note::OutsideVolume);
                } else {
                    let (t, u) = count_runs(&out, |c| self.allocated(c));
                    x.clusters = t;
                    x.allocated = u;
                }
                x.runs = out;
            }
        }
        x.finish(false);
        x
    }
}

fn covers(rec: &Rec, extra: &[Data], cs: u64) -> bool {
    let Some(first) = rec.data.iter().find(|d| d.start_vcn == 0) else {
        return true;
    };
    let need = first.real.div_ceil(cs);
    let mut runs: Vec<&Run> = rec
        .data
        .iter()
        .chain(extra)
        .filter(|d| d.ok && d.resident.is_none())
        .flat_map(|d| d.runs.iter())
        .collect();
    runs.sort_by_key(|r| r.vcn);
    let mut v = 0;
    for r in runs {
        if r.vcn == v {
            v += r.clusters;
        }
    }
    first.resident.is_some() || v >= need
}

fn seq_follows(old: u16, new: u16) -> bool {
    new == old || new == old.wrapping_add(1) || (old == u16::MAX && new == 1)
}

struct Dir {
    seq: u16,
    in_use: bool,
    name: String,
    parent: u64,
    parent_seq: u16,
}

fn dir_path(dirs: &HashMap<u64, Dir>, n: u64, seq: u16, depth: usize) -> Option<(String, bool)> {
    if n == ROOT {
        return Some((String::new(), false));
    }
    let d = dirs.get(&n)?;
    if depth > 255 || !(d.seq == seq || (!d.in_use && seq_follows(seq, d.seq))) {
        return None;
    }
    let (p, del) = dir_path(dirs, d.parent, d.parent_seq, depth + 1)?;
    Some((format!("{p}/{}", d.name), del || !d.in_use))
}

pub fn scan(disk: &Disk, p: &Partition, tick: &mut dyn FnMut(&FsProgress)) -> Result<Volume> {
    let ntfs = Ntfs::open(disk, p)?;
    let mut dirs: HashMap<u64, Dir> = HashMap::new();
    let mut deleted: Vec<(u64, Rec)> = Vec::new();
    let mut ext: HashMap<u64, Vec<(u16, Vec<Data>)>> = HashMap::new();
    let mut truncated = false;
    let mut i = 0u64;
    while i < ntfs.records {
        let n = CHUNK_RECORDS.min(ntfs.records - i);
        let chunk = ntfs.read_virtual(&ntfs.mft, i * ntfs.rec as u64, n as usize * ntfs.rec)?;
        for (k, raw) in chunk.chunks_exact(ntfs.rec).enumerate() {
            let id = i + k as u64;
            let mut r = raw.to_vec();
            if &r[0..4] != b"FILE" || !fixup(&mut r, ntfs.bps) {
                continue;
            }
            let Some(rec) = parse(&r) else { continue };
            if rec.base != 0 {
                if !rec.in_use && !rec.data.is_empty() {
                    ext.entry(rec.base)
                        .or_default()
                        .push((rec.base_seq, rec.data));
                }
                continue;
            }
            if rec.dir {
                if let Some((name, parent, pseq)) = &rec.name {
                    dirs.insert(
                        id,
                        Dir {
                            seq: rec.seq,
                            in_use: rec.in_use,
                            name: name.clone(),
                            parent: *parent,
                            parent_seq: *pseq,
                        },
                    );
                }
            }
            let nameless_data = rec.name.is_none()
                && !rec.dir
                && rec.data.iter().any(|d| d.start_vcn == 0 && d.real > 0);
            if !rec.in_use && id >= 16 && (rec.name.is_some() || nameless_data) {
                if deleted.len() >= MAX_ENTRIES {
                    truncated = true;
                } else {
                    deleted.push((id, rec));
                }
            }
        }
        i += n;
        tick(&FsProgress {
            stage: "mft".into(),
            partition: p.index,
            done: i,
            total: ntfs.records,
            found: deleted.len(),
        });
    }
    let mut entries = Vec::with_capacity(deleted.len());
    for (id, rec) in deleted {
        let listed = rec
            .attr_list
            .as_ref()
            .and_then(|_| ntfs.list_extents(id, &rec));
        let scanned: Vec<Data> = if rec.attr_list.is_some() {
            ext.get(&id)
                .map(|v| {
                    v.iter()
                        .filter(|(s, _)| seq_follows(*s, rec.seq))
                        .flat_map(|(_, d)| d.clone())
                        .collect()
                })
                .unwrap_or_default()
        } else {
            vec![]
        };
        let mut extra = listed.clone().unwrap_or_default();
        let list_ok = listed.is_some() && covers(&rec, &extra, ntfs.cs);
        if !list_ok {
            extra.extend(scanned);
        }
        let mut x = ntfs.entry(p.index, id, &rec, &extra);
        if rec.attr_list.is_some() {
            x.notes.push(if list_ok {
                Note::AttributeList
            } else {
                Note::AttributeListUnreadable
            });
        }
        if let Some((name, parent, pseq)) = &rec.name {
            match dir_path(&dirs, *parent, *pseq, 0) {
                Some((pp, del)) => {
                    x.path = Some(format!("{pp}/{name}"));
                    if del {
                        x.notes.push(Note::InDeletedFolder);
                    }
                }
                None => x.notes.push(Note::PathUnknown),
            }
        } else {
            x.name = format!("record {id}");
            x.notes.push(Note::PathUnknown);
        }
        entries.push(x);
    }
    Ok(Volume {
        partition: p.index,
        fs: p.fs,
        label: ntfs.label(),
        cluster_size: ntfs.cs as u32,
        total_clusters: ntfs.total_clusters,
        free_clusters: Some(ntfs.free_clusters()),
        scanned_records: ntfs.records,
        entries,
        truncated,
        error: None,
        warnings: vec![],
    })
}

pub fn entry_at(disk: &Disk, p: &Partition, id: u64) -> Result<Entry> {
    let ntfs = Ntfs::open(disk, p)?;
    if id >= ntfs.records {
        return Err(Error::Refused(format!("record {id} is outside the MFT")));
    }
    let rec = ntfs
        .record(id)?
        .and_then(|r| parse(&r))
        .ok_or_else(|| Error::Refused(format!("MFT record {id} is damaged")))?;
    let extra = ntfs.list_extents(id, &rec).unwrap_or_default();
    Ok(ntfs.entry(p.index, id, &rec, &extra))
}
