use super::{u16le, u32le, u64le, utf16, Disk};
use crate::Result;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Scheme {
    Mbr,
    Gpt,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FsType {
    Fat12,
    Fat16,
    Fat32,
    Ntfs,
    Exfat,
    Ext,
    Bitlocker,
    Luks,
    Apfs,
    Hfs,
    Empty,
    Unknown,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Partition {
    pub index: u32,
    pub scheme: Scheme,
    pub start: u64,
    pub length: u64,
    pub type_id: String,
    pub type_name: String,
    pub name: Option<String>,
    pub fs: FsType,
    pub label: Option<String>,
    pub cluster_size: Option<u32>,
    pub supported: bool,
    pub note: Option<String>,
    pub deleted: Option<usize>,
    #[serde(default)]
    pub declared_length: u64,
    #[serde(default)]
    pub found_by: Found,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Found {
    #[default]
    Table,
    Signature,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Table {
    pub scheme: Scheme,
    pub sector_size: u32,
    pub disk_id: Option<String>,
    pub partitions: Vec<Partition>,
    pub warnings: Vec<String>,
}

fn guid(b: &[u8]) -> String {
    format!(
        "{:08X}-{:04X}-{:04X}-{:02X}{:02X}-{}",
        u32le(b, 0),
        u16le(b, 4),
        u16le(b, 6),
        b[8],
        b[9],
        b[10..16]
            .iter()
            .map(|x| format!("{x:02X}"))
            .collect::<String>()
    )
}

pub fn mbr_type_name(t: u8) -> &'static str {
    match t {
        0x01 => "FAT12",
        0x04 | 0x06 | 0x0E => "FAT16",
        0x05 | 0x0F | 0x85 => "Extended",
        0x07 => "NTFS / exFAT / HPFS",
        0x0B | 0x0C => "FAT32",
        0x11 | 0x14 | 0x16 | 0x1B | 0x1C | 0x1E => "Hidden FAT",
        0x17 => "Hidden NTFS",
        0x27 => "Windows recovery",
        0x82 => "Linux swap",
        0x83 => "Linux",
        0x8E => "Linux LVM",
        0xA5 | 0xA6 | 0xA9 => "BSD",
        0xAF => "Apple HFS+",
        0xEE => "GPT protective",
        0xEF => "EFI system",
        0xFD => "Linux RAID",
        _ => "Unknown",
    }
}

pub fn gpt_type_name(g: &str) -> &'static str {
    match g {
        "EBD0A0A2-B9E5-4433-87C0-68B6B72699C7" => "Microsoft basic data",
        "C12A7328-F81F-11D2-BA4B-00A0C93EC93B" => "EFI system",
        "E3C9E316-0B5C-4DB8-817D-F92DF00215AE" => "Microsoft reserved",
        "DE94BBA4-06D1-4D40-A16A-BFD50179D6AC" => "Windows recovery",
        "5808C8AA-7E8F-42E0-85D2-E1E90434CFB3" => "Windows LDM metadata",
        "AF9B60A0-1431-4F62-BC68-3311714A69AD" => "Windows LDM data",
        "0FC63DAF-8483-4772-8E79-3D69D8477DE4" => "Linux file system",
        "0657FD6D-A4AB-43C4-84E5-0933C84B4F4F" => "Linux swap",
        "E6D6D379-F507-44C2-A23C-238F2A3DF928" => "Linux LVM",
        "CA7D7CCB-63ED-4C53-861C-1742536059CC" => "Linux LUKS",
        "4F68BCE3-E8CD-4DB1-96E7-FBCAF984B709" => "Linux root (x86-64)",
        "933AC7E1-2EB4-4F13-B844-0E14E2AEF915" => "Linux home",
        "21686148-6449-6E6F-744E-656564454649" => "BIOS boot",
        "48465300-0000-11AA-AA11-00306543ECAC" => "Apple HFS+",
        "7C3457EF-0000-11AA-AA11-00306543ECAC" => "Apple APFS",
        _ => "Unknown",
    }
}

fn fat_bpb(b: &[u8]) -> Option<(u32, u64, u32)> {
    if b.len() < 512 || !(b[0] == 0xEB || b[0] == 0xE9) {
        return None;
    }
    let bps = u32::from(u16le(b, 11));
    let spc = u32::from(b[13]);
    let reserved = u64::from(u16le(b, 14));
    let fats = u64::from(b[16]);
    let root = u64::from(u16le(b, 17));
    let total = match u16le(b, 19) {
        0 => u64::from(u32le(b, 32)),
        t => u64::from(t),
    };
    let fatsz = match u16le(b, 22) {
        0 => u64::from(u32le(b, 36)),
        f => u64::from(f),
    };
    if !matches!(bps, 512 | 1024 | 2048 | 4096)
        || spc == 0
        || !spc.is_power_of_two()
        || reserved == 0
        || !(1..=2).contains(&fats)
        || fatsz == 0
        || total == 0
        || b[21] < 0xF0
    {
        return None;
    }
    let root_secs = (root * 32).div_ceil(u64::from(bps));
    let data = total.checked_sub(reserved + fats * fatsz + root_secs)?;
    let clusters = data / u64::from(spc);
    Some((bps * spc, clusters, bps))
}

fn label(b: &[u8]) -> Option<String> {
    let s = String::from_utf8_lossy(b).trim_end().to_string();
    (!s.is_empty() && s != "NO NAME").then_some(s)
}

pub fn probe(disk: &Disk, start: u64, length: u64) -> (FsType, Option<String>, Option<u32>) {
    let Ok(b) = disk.read(start, 512.min(length) as usize) else {
        return (FsType::Unknown, None, None);
    };
    if b.len() < 512 {
        return (FsType::Unknown, None, None);
    }
    if &b[3..11] == b"NTFS    " {
        let bps = u32::from(u16le(&b, 11));
        let spc = b[13];
        let cs = if spc > 0x80 {
            1u32.checked_shl(256 - u32::from(spc)).unwrap_or(0)
        } else {
            bps * u32::from(spc)
        };
        return (FsType::Ntfs, None, Some(cs));
    }
    if &b[3..11] == b"EXFAT   " {
        let cs = 1u32
            .checked_shl(u32::from(b[108]) + u32::from(b[109]))
            .unwrap_or(0);
        return (FsType::Exfat, None, Some(cs));
    }
    if &b[3..11] == b"-FVE-FS-" {
        return (FsType::Bitlocker, None, None);
    }
    if b.starts_with(b"LUKS\xBA\xBE") {
        return (FsType::Luks, None, None);
    }
    if &b[32..36] == b"NXSB" {
        return (FsType::Apfs, None, None);
    }
    if let Some((cs, clusters, _)) = fat_bpb(&b) {
        let (t, lab) = if clusters < 4085 {
            (FsType::Fat12, label(&b[43..54]))
        } else if clusters < 65525 {
            (FsType::Fat16, label(&b[43..54]))
        } else {
            (FsType::Fat32, label(&b[71..82]))
        };
        return (t, lab, Some(cs));
    }
    if length >= 2048 {
        if let Ok(s) = disk.read(start + 1024, 512) {
            if u16le(&s, 56) == 0xEF53 {
                let lab = label(s[120..136].split(|&c| c == 0).next().unwrap_or(&[]));
                return (FsType::Ext, lab, Some(1024u32 << u32le(&s, 24).min(6)));
            }
            if &s[0..2] == b"H+" || &s[0..2] == b"HX" {
                return (FsType::Hfs, None, None);
            }
        }
    }
    if b.iter().all(|&x| x == 0) {
        return (FsType::Empty, None, None);
    }
    (FsType::Unknown, None, None)
}

pub fn volume_size(disk: &Disk, start: u64, fs: FsType) -> Option<u64> {
    let b = disk.read(start, 512).ok()?;
    let v = match fs {
        FsType::Ntfs => u64le(&b, 0x28).checked_add(1)? * u64::from(u16le(&b, 11)),
        FsType::Exfat => u64le(&b, 72).checked_mul(1u64.checked_shl(u32::from(b[108]))?)?,
        FsType::Fat12 | FsType::Fat16 | FsType::Fat32 => {
            let t = match u16le(&b, 19) {
                0 => u64::from(u32le(&b, 32)),
                t => u64::from(t),
            };
            t * u64::from(u16le(&b, 11))
        }
        FsType::Ext => {
            let s = disk.read(start + 1024, 1024).ok()?;
            let lo = u64::from(u32le(&s, 4));
            let hi = if u32le(&s, 0x60) & 0x80 != 0 {
                u64::from(u32le(&s, 0x150))
            } else {
                0
            };
            (lo | hi << 32).checked_mul(1024u64 << u32le(&s, 24).min(6))?
        }
        _ => return None,
    };
    (v > 0).then_some(v)
}

fn support(fs: FsType) -> (bool, Option<String>) {
    let no = |s: &str| (false, Some(s.to_string()));
    match fs {
        FsType::Fat12
        | FsType::Fat16
        | FsType::Fat32
        | FsType::Ntfs
        | FsType::Exfat
        | FsType::Ext => (true, None),
        FsType::Bitlocker => no("BitLocker encrypted: OpenRecover does not decrypt. Unlock the volume and image the unlocked volume"),
        FsType::Luks => no("LUKS encrypted: OpenRecover does not decrypt. Open the volume and image the opened mapping"),
        FsType::Apfs => no("APFS: not supported (and usually encrypted with FileVault); use signature carving"),
        FsType::Hfs => no("HFS+: not supported; use signature carving"),
        FsType::Empty => no("contains only zeros at the start"),
        FsType::Unknown => no("unknown or damaged file system; use signature carving"),
    }
}

#[allow(clippy::too_many_arguments)]
fn make(
    disk: &Disk,
    index: u32,
    scheme: Scheme,
    start: u64,
    length: u64,
    type_id: String,
    type_name: String,
    name: Option<String>,
) -> Partition {
    let declared_length = length;
    let length = length.min(disk.size.saturating_sub(start));
    let (fs, label, cs) = if length > 0 {
        probe(disk, start, length)
    } else {
        (FsType::Unknown, None, None)
    };
    let (supported, note) = if length == 0 {
        (false, Some("lies outside the image".to_string()))
    } else {
        support(fs)
    };
    let note = if length > 0 && length < declared_length {
        let missing = format!(
            "extends {} bytes beyond the end of the image (truncated image?); data there is missing",
            declared_length - length
        );
        Some(match note {
            Some(n) => format!("{n}; {missing}"),
            None => missing,
        })
    } else {
        note
    };
    Partition {
        index,
        scheme,
        start,
        length,
        type_id,
        type_name,
        name,
        fs,
        label,
        cluster_size: cs,
        supported,
        note,
        deleted: None,
        declared_length,
        found_by: Found::Table,
    }
}

fn check_layout(parts: &[Partition], warnings: &mut Vec<String>) {
    for p in parts {
        if p.length == 0 {
            warnings.push(format!(
                "partition {} starts beyond the end of the image",
                p.index
            ));
        } else if p.length < p.declared_length {
            warnings.push(format!(
                "partition {} extends {} bytes beyond the end of the image",
                p.index,
                p.declared_length - p.length
            ));
        }
    }
    for (i, a) in parts.iter().enumerate() {
        for b in &parts[i + 1..] {
            if a.start < b.start + b.declared_length && b.start < a.start + a.declared_length {
                warnings.push(format!("partitions {} and {} overlap", a.index, b.index));
            }
        }
    }
}

const SEARCH_LIMIT: u64 = 1 << 20;

fn search(disk: &Disk, warnings: &mut Vec<String>) -> Vec<Partition> {
    let mut out = Vec::new();
    let mut cands: Vec<u64> = vec![63 * 512, 128 * 512];
    let step = 1u64 << 20;
    let mut at = step;
    while at < disk.size && cands.len() as u64 <= SEARCH_LIMIT {
        cands.push(at);
        at += step;
    }
    let mut next_free = 0u64;
    for start in cands {
        if start < next_free || start + 2048 > disk.size {
            continue;
        }
        let (fs, _, _) = probe(disk, start, disk.size - start);
        if matches!(fs, FsType::Unknown | FsType::Empty) {
            continue;
        }
        let len = volume_size(disk, start, fs).unwrap_or(disk.size - start);
        let mut p = make(
            disk,
            out.len() as u32 + 1,
            Scheme::None,
            start,
            len,
            String::new(),
            "Found by signature".into(),
            None,
        );
        p.found_by = Found::Signature;
        next_free = start + len.max(512);
        out.push(p);
    }
    if !out.is_empty() {
        warnings.push(format!(
            "no partition table; {} file system(s) found by searching for boot sectors at 1 MiB boundaries and sectors 63 and 128",
            out.len()
        ));
    }
    out
}

fn gpt(disk: &Disk, ss: u64, warnings: &mut Vec<String>) -> Option<Table> {
    let try_header = |lba: u64| -> Option<Vec<u8>> {
        let h = disk.read(lba * ss, ss as usize).ok()?;
        if &h[0..8] != b"EFI PART" {
            return None;
        }
        let hs = u32le(&h, 12) as usize;
        if !(92..=ss as usize).contains(&hs) {
            return None;
        }
        let mut c = h[..hs].to_vec();
        c[16..20].fill(0);
        (crc32fast::hash(&c) == u32le(&h, 16)).then_some(h)
    };
    let last = disk.size / ss - 1;
    let h = match try_header(1) {
        Some(h) => {
            let alt = u64le(&h, 32);
            if alt != last || try_header(alt).is_none() {
                if alt > last {
                    warnings.push(format!(
                        "the backup GPT header should be at sector {alt}, beyond the end of the image (sector {last}): the image is probably truncated"
                    ));
                } else if try_header(alt).is_none() {
                    warnings.push(format!(
                        "the backup GPT header at sector {alt} is missing or damaged"
                    ));
                }
            }
            h
        }
        None => {
            let h = try_header(last)?;
            warnings.push("the primary GPT header is damaged; the backup header at the end of the image was used".into());
            h
        }
    };
    let (first_usable, last_usable) = (u64le(&h, 40), u64le(&h, 48));
    let entries_lba = u64le(&h, 72);
    let count = u32le(&h, 80).min(1024) as usize;
    let esize = u32le(&h, 84) as usize;
    if !(128..=4096).contains(&esize) {
        return None;
    }
    let raw = disk.read(entries_lba * ss, count * esize).ok()?;
    if crc32fast::hash(&raw) != u32le(&h, 88) {
        warnings.push(
            "the GPT partition entry array has a CRC mismatch; entries are shown as found".into(),
        );
    }
    let mut parts = Vec::new();
    for (i, e) in raw.chunks_exact(esize).enumerate() {
        if e[0..16].iter().all(|&b| b == 0) {
            continue;
        }
        let t = guid(&e[0..16]);
        let first = u64le(e, 32);
        let lastlba = u64le(e, 40);
        if lastlba < first {
            warnings.push(format!(
                "GPT entry {} ends before it starts and is ignored",
                i + 1
            ));
            continue;
        }
        if first < first_usable || lastlba > last_usable {
            warnings.push(format!(
                "GPT entry {} lies outside the usable area of the disk (sectors {first_usable} to {last_usable})",
                i + 1
            ));
        }
        let name = utf16(&e[56..128]);
        parts.push(make(
            disk,
            i as u32 + 1,
            Scheme::Gpt,
            first * ss,
            (lastlba - first + 1) * ss,
            t.clone(),
            gpt_type_name(&t).into(),
            (!name.is_empty()).then_some(name),
        ));
    }
    check_layout(&parts, warnings);
    Some(Table {
        scheme: Scheme::Gpt,
        sector_size: ss as u32,
        disk_id: Some(guid(&h[56..72])),
        partitions: parts,
        warnings: std::mem::take(warnings),
    })
}

fn mbr_entries(b: &[u8]) -> Vec<(u8, u64, u64)> {
    (0..4)
        .map(|i| {
            let e = &b[446 + i * 16..462 + i * 16];
            (e[4], u64::from(u32le(e, 8)), u64::from(u32le(e, 12)))
        })
        .collect()
}

fn valid_mbr(b: &[u8], disk_sectors: u64) -> bool {
    let mut any = false;
    for i in 0..4 {
        let e = &b[446 + i * 16..462 + i * 16];
        if e[4] == 0 {
            continue;
        }
        if e[0] != 0 && e[0] != 0x80 {
            return false;
        }
        let start = u64::from(u32le(e, 8));
        if start == 0 || start >= disk_sectors.max(1) {
            return false;
        }
        any = true;
    }
    any
}

fn is_ext(t: u8) -> bool {
    matches!(t, 0x05 | 0x0F | 0x85)
}

pub fn read_table(disk: &Disk) -> Result<Table> {
    let mut warnings = Vec::new();
    let b0 = disk.read(0, 512.min(disk.size) as usize)?;
    let whole = |disk: &Disk, warnings: Vec<String>| {
        let p = make(
            disk,
            1,
            Scheme::None,
            0,
            disk.size,
            String::new(),
            "Whole image".into(),
            None,
        );
        Table {
            scheme: Scheme::None,
            sector_size: 512,
            disk_id: None,
            partitions: vec![p],
            warnings,
        }
    };
    if b0.len() < 512 {
        return Ok(whole(disk, warnings));
    }
    let (fs0, _, _) = probe(disk, 0, disk.size);
    if !matches!(fs0, FsType::Unknown | FsType::Empty) {
        return Ok(whole(disk, warnings));
    }
    let sig = b0[510] == 0x55 && b0[511] == 0xAA;
    if sig && mbr_entries(&b0).iter().any(|e| e.0 == 0xEE) {
        let others = mbr_entries(&b0)
            .iter()
            .filter(|e| e.0 != 0 && e.0 != 0xEE)
            .count();
        for ss in [512u64, 4096] {
            if let Some(mut t) = gpt(disk, ss, &mut warnings) {
                if others > 0 {
                    t.warnings.push(format!("hybrid MBR: besides the protective entry it has {others} more entr{}; the GPT entries are shown", if others == 1 { "y" } else { "ies" }));
                }
                return Ok(t);
            }
        }
        warnings
            .push("protective MBR found but no valid GPT header; the MBR entries are shown".into());
    }
    if !sig || !valid_mbr(&b0, disk.size / 512) {
        if sig {
            warnings.push("the MBR signature is present but its entries are not valid".into());
        } else {
            warnings.push("no partition table found".into());
        }
        let found = search(disk, &mut warnings);
        if !found.is_empty() {
            return Ok(Table {
                scheme: Scheme::None,
                sector_size: 512,
                disk_id: None,
                partitions: found,
                warnings,
            });
        }
        return Ok(whole(disk, warnings));
    }
    let mut parts = Vec::new();
    let mut ext_base = None;
    for (i, (t, start, len)) in mbr_entries(&b0).into_iter().enumerate() {
        if t == 0 || len == 0 {
            continue;
        }
        if is_ext(t) && ext_base.is_none() {
            ext_base = Some(start);
            continue;
        }
        parts.push(make(
            disk,
            i as u32 + 1,
            Scheme::Mbr,
            start * 512,
            len * 512,
            format!("0x{t:02X}"),
            mbr_type_name(t).into(),
            None,
        ));
    }
    if let Some(base) = ext_base {
        let mut ebr = base;
        let mut n = 5;
        let mut seen = std::collections::HashSet::new();
        for _ in 0..128 {
            if !seen.insert(ebr) {
                warnings.push(format!(
                    "the extended partition chain loops back to sector {ebr}"
                ));
                break;
            }
            let Ok(b) = disk.read(ebr * 512, 512) else {
                warnings.push(format!(
                    "extended partition table at sector {ebr} is outside the image"
                ));
                break;
            };
            if b[510] != 0x55 || b[511] != 0xAA {
                warnings.push(format!(
                    "extended partition table at sector {ebr} has no signature"
                ));
                break;
            }
            let es = mbr_entries(&b);
            let (t, rel, len) = es[0];
            if t != 0 && len != 0 {
                parts.push(make(
                    disk,
                    n,
                    Scheme::Mbr,
                    (ebr + rel) * 512,
                    len * 512,
                    format!("0x{t:02X}"),
                    mbr_type_name(t).into(),
                    None,
                ));
                n += 1;
            }
            let (t2, rel2, _) = es[1];
            if !is_ext(t2) || rel2 == 0 {
                break;
            }
            ebr = base + rel2;
        }
    }
    parts.sort_by_key(|p| p.index);
    check_layout(&parts, &mut warnings);
    Ok(Table {
        scheme: Scheme::Mbr,
        sector_size: 512,
        disk_id: Some(format!("{:08X}", u32le(&b0, 440))),
        partitions: parts,
        warnings,
    })
}
