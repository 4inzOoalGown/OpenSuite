use crate::{Avail, SmartAttribute};
use std::collections::HashMap;
use std::fmt;

#[derive(Debug, Clone, PartialEq)]
pub enum ParseError {
    Short { need: usize, got: usize },
    Invalid(String),
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ParseError::Short { need, got } => {
                write!(f, "response too short ({got} of {need} bytes)")
            }
            ParseError::Invalid(s) => f.write_str(s),
        }
    }
}

type R<T> = Result<T, ParseError>;

fn need(b: &[u8], n: usize) -> R<()> {
    if b.len() < n {
        Err(ParseError::Short {
            need: n,
            got: b.len(),
        })
    } else {
        Ok(())
    }
}

fn invalid<T>(s: &str) -> R<T> {
    Err(ParseError::Invalid(s.into()))
}

pub fn u16le(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([b[o], b[o + 1]])
}
pub fn u32le(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}
pub fn u64le(b: &[u8], o: usize) -> u64 {
    u64::from_le_bytes(b[o..o + 8].try_into().unwrap())
}
fn i16le(b: &[u8], o: usize) -> i16 {
    i16::from_le_bytes([b[o], b[o + 1]])
}
fn i64le(b: &[u8], o: usize) -> i64 {
    i64::from_le_bytes(b[o..o + 8].try_into().unwrap())
}
fn u128le(b: &[u8], o: usize) -> u128 {
    u128::from_le_bytes(b[o..o + 16].try_into().unwrap())
}
fn sat(v: u128) -> u64 {
    u64::try_from(v).unwrap_or(u64::MAX)
}

fn cstr(b: &[u8]) -> Option<String> {
    let end = b.iter().position(|&c| c == 0).unwrap_or(b.len());
    let s: String = String::from_utf8_lossy(&b[..end])
        .chars()
        .filter(|c| !c.is_control())
        .collect();
    let s = s.trim().to_string();
    (!s.is_empty()).then_some(s)
}

pub const DESCRIPTOR_FIXED: usize = 36;

#[derive(Debug, Clone, PartialEq)]
pub struct DeviceDescriptor {
    pub device_type: u8,
    pub removable: bool,
    pub vendor: Option<String>,
    pub product: Option<String>,
    pub revision: Option<String>,
    pub serial: Option<String>,
    pub bus: u32,
}

pub fn device_descriptor(b: &[u8]) -> R<DeviceDescriptor> {
    need(b, DESCRIPTOR_FIXED)?;
    let size = u32le(b, 4) as usize;
    if size < DESCRIPTOR_FIXED {
        return invalid("device descriptor reports an impossible size");
    }
    let end = size.min(b.len());
    let s = |at: usize| {
        let o = u32le(b, at) as usize;
        if o < DESCRIPTOR_FIXED || o >= end {
            None
        } else {
            cstr(&b[o..end])
        }
    };
    Ok(DeviceDescriptor {
        device_type: b[8],
        removable: b[10] != 0,
        vendor: s(12),
        product: s(16),
        revision: s(20),
        serial: s(24),
        bus: u32le(b, 28),
    })
}

pub fn bus_name(bus: u32) -> Option<&'static str> {
    Some(match bus {
        1 => "scsi",
        2 => "atapi",
        3 => "ata",
        4 => "1394",
        5 => "ssa",
        6 => "fibre",
        7 => "usb",
        8 => "raid",
        9 => "iscsi",
        10 => "sas",
        11 => "sata",
        12 => "sd",
        13 => "mmc",
        14 => "virtual",
        15 => "file-backed-virtual",
        16 => "spaces",
        17 => "nvme",
        18 => "scm",
        19 => "ufs",
        _ => return None,
    })
}

pub fn geometry_ex(b: &[u8]) -> R<(u64, u32)> {
    need(b, 32)?;
    let size = i64le(b, 24);
    if size <= 0 {
        return invalid("drive geometry reports no size");
    }
    Ok((size as u64, u32le(b, 20)))
}

pub fn seek_penalty(b: &[u8]) -> R<bool> {
    need(b, 9)?;
    if (u32le(b, 4) as usize) < 9 {
        return invalid("seek penalty descriptor reports an impossible size");
    }
    Ok(b[8] != 0)
}

#[derive(Debug, Clone, PartialEq)]
pub struct Temperatures {
    pub current: Option<f64>,
    pub warning: Option<f64>,
    pub critical: Option<f64>,
}

const TEMP_NOT_REPORTED: i16 = i16::MIN;

pub fn temperature(b: &[u8]) -> R<Temperatures> {
    need(b, 24)?;
    let count = u16le(b, 12) as usize;
    if count == 0 {
        return invalid("no temperature sensor reported");
    }
    need(b, 24 + 16)?;
    let t = |v: i16| (v != TEMP_NOT_REPORTED && v > 0).then_some(v as f64);
    let cur = i16le(b, 24 + 2);
    Ok(Temperatures {
        current: (cur != TEMP_NOT_REPORTED).then_some(cur as f64),
        warning: t(i16le(b, 10)),
        critical: t(i16le(b, 8)),
    })
}

pub const PROTOCOL_SPECIFIC_LEN: usize = 40;
pub const PROPERTY_QUERY_HEADER: usize = 8;
pub const PROTOCOL_DESCRIPTOR_LEN: usize = 8 + PROTOCOL_SPECIFIC_LEN;
pub const NVME_LOG_LEN: usize = 512;
pub const NVME_LOG_HEALTH: u32 = 2;
const STORAGE_DEVICE_PROTOCOL_SPECIFIC_PROPERTY: u32 = 50;
const PROTOCOL_TYPE_NVME: u32 = 3;
const NVME_DATA_TYPE_LOG_PAGE: u32 = 2;

pub fn nvme_log_query(page: u32) -> Vec<u8> {
    let mut b = vec![0u8; PROPERTY_QUERY_HEADER + PROTOCOL_SPECIFIC_LEN + NVME_LOG_LEN];
    let mut put = |o: usize, v: u32| b[o..o + 4].copy_from_slice(&v.to_le_bytes());
    put(0, STORAGE_DEVICE_PROTOCOL_SPECIFIC_PROPERTY);
    put(4, 0);
    let p = PROPERTY_QUERY_HEADER;
    put(p, PROTOCOL_TYPE_NVME);
    put(p + 4, NVME_DATA_TYPE_LOG_PAGE);
    put(p + 8, page);
    put(p + 16, PROTOCOL_SPECIFIC_LEN as u32);
    put(p + 20, NVME_LOG_LEN as u32);
    b
}

pub fn protocol_data(b: &[u8], want: usize) -> R<&[u8]> {
    need(b, PROTOCOL_DESCRIPTOR_LEN)?;
    if u32le(b, 0) as usize != PROTOCOL_DESCRIPTOR_LEN
        || u32le(b, 4) as usize != PROTOCOL_DESCRIPTOR_LEN
    {
        return invalid("unexpected protocol data descriptor version");
    }
    let off = u32le(b, 8 + 16) as usize;
    let len = u32le(b, 8 + 20) as usize;
    if off < PROTOCOL_SPECIFIC_LEN || len < want {
        return invalid("the driver returned less data than requested");
    }
    let start = 8 + off;
    need(b, start + want)?;
    Ok(&b[start..start + want])
}

#[derive(Debug, Clone, PartialEq)]
pub struct NvmeLog {
    pub critical_warning: u8,
    pub temperature_c: Option<f64>,
    pub available_spare: Option<u8>,
    pub available_spare_threshold: Option<u8>,
    pub percentage_used: u8,
    pub data_read_bytes: u64,
    pub data_written_bytes: u64,
    pub power_cycles: u64,
    pub power_on_hours: u64,
    pub unsafe_shutdowns: u64,
    pub media_errors: u64,
    pub error_log_entries: u64,
    pub warning_temp_minutes: u64,
    pub critical_temp_minutes: u64,
    pub sensors: Vec<(u8, f64)>,
}

pub fn kelvin_to_c(k: u16) -> f64 {
    ((k as f64 - 273.15) * 10.0).round() / 10.0
}

pub fn nvme_health_log(b: &[u8]) -> R<NvmeLog> {
    need(b, NVME_LOG_LEN)?;
    let b = &b[..NVME_LOG_LEN];
    if b.iter().all(|&c| c == 0xFF) || b.iter().all(|&c| c == 0) {
        return invalid("the device returned an empty health log");
    }
    let kelvin = u16le(b, 1);
    let pct = |v: u8| (v <= 100).then_some(v);
    let units = |o: usize| sat(u128le(b, o).saturating_mul(512_000));
    Ok(NvmeLog {
        critical_warning: b[0],
        temperature_c: (kelvin > 0).then(|| kelvin_to_c(kelvin)),
        available_spare: pct(b[3]),
        available_spare_threshold: pct(b[4]),
        percentage_used: b[5],
        data_read_bytes: units(32),
        data_written_bytes: units(48),
        power_cycles: sat(u128le(b, 112)),
        power_on_hours: sat(u128le(b, 128)),
        unsafe_shutdowns: sat(u128le(b, 144)),
        media_errors: sat(u128le(b, 160)),
        error_log_entries: sat(u128le(b, 176)),
        warning_temp_minutes: u32le(b, 192) as u64,
        critical_temp_minutes: u32le(b, 196) as u64,
        sensors: (0..8u8)
            .filter_map(|i| {
                let k = u16le(b, 200 + 2 * i as usize);
                (k > 0).then(|| (i + 1, kelvin_to_c(k)))
            })
            .collect(),
    })
}

pub const SMART_LEN: usize = 512;
const SMART_ENTRIES: usize = 30;
const SMART_ENTRY: usize = 12;

fn checksum_ok(b: &[u8]) -> bool {
    b[..SMART_LEN].iter().fold(0u8, |a, &c| a.wrapping_add(c)) == 0
}

pub fn smart_name(id: u8) -> &'static str {
    match id {
        1 => "Raw read error rate",
        2 => "Throughput performance",
        3 => "Spin-up time",
        4 => "Start/stop count",
        5 => "Reallocated sectors count",
        7 => "Seek error rate",
        8 => "Seek time performance",
        9 => "Power-on hours",
        10 => "Spin retry count",
        11 => "Calibration retry count",
        12 => "Power cycle count",
        170 => "Available reserved space",
        171 => "Program fail count",
        172 => "Erase fail count",
        173 => "Wear leveling count",
        174 => "Unexpected power loss count",
        177 => "Wear range delta",
        179 => "Used reserved block count",
        180 => "Unused reserved block count",
        181 => "Program fail count total",
        182 => "Erase fail count total",
        183 => "Runtime bad block",
        184 => "End-to-end error",
        187 => "Reported uncorrectable errors",
        188 => "Command timeout",
        189 => "High fly writes",
        190 => "Airflow temperature",
        191 => "G-sense error rate",
        192 => "Power-off retract count",
        193 => "Load cycle count",
        194 => "Temperature",
        195 => "Hardware ECC recovered",
        196 => "Reallocation event count",
        197 => "Current pending sector count",
        198 => "Offline uncorrectable sector count",
        199 => "UltraDMA CRC error count",
        200 => "Multi-zone error rate",
        231 => "SSD life left",
        232 => "Endurance remaining",
        233 => "Media wearout indicator",
        235 => "Power fail backup health",
        240 => "Head flying hours",
        241 => "Total LBAs written",
        242 => "Total LBAs read",
        _ => "Vendor specific",
    }
}

pub fn ata_smart(data: &[u8], thresholds: Option<&[u8]>) -> R<Vec<SmartAttribute>> {
    need(data, SMART_LEN)?;
    if !checksum_ok(data) {
        return invalid("SMART data checksum does not match");
    }
    let thr: Result<HashMap<u8, u8>, String> = match thresholds {
        None => Err("SMART thresholds were not read".into()),
        Some(t) if t.len() < SMART_LEN => Err(format!(
            "SMART thresholds response too short ({} of {SMART_LEN} bytes)",
            t.len()
        )),
        Some(t) if !checksum_ok(t) => Err("SMART thresholds checksum does not match".into()),
        Some(t) => Ok((0..SMART_ENTRIES)
            .map(|i| 2 + i * SMART_ENTRY)
            .filter(|&o| t[o] != 0)
            .map(|o| (t[o], t[o + 1]))
            .collect()),
    };
    let mut out = vec![];
    for i in 0..SMART_ENTRIES {
        let o = 2 + i * SMART_ENTRY;
        let id = data[o];
        if id == 0 {
            continue;
        }
        let flags = u16le(data, o + 1);
        let mut raw = [0u8; 8];
        raw[..6].copy_from_slice(&data[o + 5..o + 11]);
        out.push(SmartAttribute {
            id,
            name: smart_name(id).into(),
            flags,
            prefailure: flags & 1 == 1,
            current: data[o + 3],
            worst: data[o + 4],
            threshold: match &thr {
                Ok(m) => m.get(&id).map(|&v| Avail::ok(v)).unwrap_or_else(|| {
                    Avail::coded("not_reported", "no threshold for this attribute")
                }),
                Err(e) => Avail::coded("invalid_data", e.clone()),
            },
            raw: u64::from_le_bytes(raw),
        });
    }
    if out.is_empty() {
        return invalid("the SMART table lists no attributes");
    }
    Ok(out)
}

pub fn smart_raw(attrs: &[SmartAttribute], id: u8) -> Option<u64> {
    attrs.iter().find(|a| a.id == id).map(|a| a.raw)
}

#[derive(Debug, Clone, PartialEq)]
pub struct LayoutEntry {
    pub number: u32,
    pub start: u64,
    pub length: u64,
    pub type_id: String,
    pub name: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Layout {
    pub style: &'static str,
    pub entries: Vec<LayoutEntry>,
}

pub const LAYOUT_HEADER: usize = 48;
pub const PARTITION_ENTRY: usize = 144;
const PARTITION_UNION: usize = 32;

pub fn guid(b: &[u8]) -> String {
    format!(
        "{:08X}-{:04X}-{:04X}-{:02X}{:02X}-{:02X}{:02X}{:02X}{:02X}{:02X}{:02X}",
        u32le(b, 0),
        u16le(b, 4),
        u16le(b, 6),
        b[8],
        b[9],
        b[10],
        b[11],
        b[12],
        b[13],
        b[14],
        b[15]
    )
}

pub fn drive_layout(b: &[u8]) -> R<Layout> {
    need(b, LAYOUT_HEADER)?;
    let style = match u32le(b, 0) {
        0 => "mbr",
        1 => "gpt",
        2 => "raw",
        _ => return invalid("unknown partition style"),
    };
    let count = u32le(b, 4) as usize;
    if count > 1024 {
        return invalid("implausible partition count");
    }
    need(b, LAYOUT_HEADER + count * PARTITION_ENTRY)?;
    let mut entries = vec![];
    if style == "raw" {
        return Ok(Layout { style, entries });
    }
    for i in 0..count {
        let e = &b[LAYOUT_HEADER + i * PARTITION_ENTRY..][..PARTITION_ENTRY];
        let (start, length) = (i64le(e, 8), i64le(e, 16));
        if length <= 0 || start < 0 {
            continue;
        }
        let u = &e[PARTITION_UNION..];
        let (type_id, name) = match u32le(e, 0) {
            0 if u[0] == 0 => continue,
            0 => (format!("0x{:02X}", u[0]), None),
            1 => {
                let units: Vec<u16> = (0..36).map(|k| u16le(u, 40 + k * 2)).collect();
                let end = units.iter().position(|&c| c == 0).unwrap_or(units.len());
                let n = String::from_utf16_lossy(&units[..end]).trim().to_string();
                (guid(&u[..16]), (!n.is_empty()).then_some(n))
            }
            _ => continue,
        };
        entries.push(LayoutEntry {
            number: u32le(e, 24),
            start: start as u64,
            length: length as u64,
            type_id,
            name,
        });
    }
    entries.sort_by_key(|e| e.start);
    Ok(Layout { style, entries })
}

pub fn volume_extents(b: &[u8]) -> R<Vec<(u32, u64, u64)>> {
    need(b, 8)?;
    let n = u32le(b, 0) as usize;
    if n == 0 || n > 64 {
        return invalid("implausible extent count");
    }
    need(b, 8 + n * 24)?;
    Ok((0..n)
        .map(|i| {
            let o = 8 + i * 24;
            (
                u32le(b, o),
                i64le(b, o + 8).max(0) as u64,
                i64le(b, o + 16).max(0) as u64,
            )
        })
        .collect())
}

pub fn partition_kind(type_id: &str) -> Option<&'static str> {
    let t = type_id.trim().to_ascii_uppercase();
    if let Some(hex) = t.strip_prefix("0X") {
        let v = u8::from_str_radix(hex, 16).ok()?;
        return Some(match v {
            0x01 => "fat12",
            0x04 | 0x06 | 0x0E => "fat16",
            0x05 | 0x0F | 0x85 => "extended",
            0x07 => "ntfs-exfat",
            0x0B | 0x0C => "fat32",
            0x27 => "recovery",
            0x82 => "linux-swap",
            0x83 => "linux",
            0x8E => "linux-lvm",
            0xEE => "gpt-protective",
            0xEF => "efi",
            0xFD => "linux-raid",
            _ => "other",
        });
    }
    Some(match t.as_str() {
        "C12A7328-F81F-11D2-BA4B-00A0C93EC93B" => "efi",
        "E3C9E316-0B5C-4DB8-817D-F92DF00215AE" => "msr",
        "EBD0A0A2-B9E5-4433-87C0-68B6B72699C7" => "basic",
        "DE94BBA4-06D1-4D40-A16A-BFD50179D6AC" => "recovery",
        "5808C8AA-7E8F-42E0-85D2-E1E90434CFB3" => "ldm-metadata",
        "AF9B60A0-1431-4F62-BC68-3311714A69AD" => "ldm-data",
        "E75CAF8F-F680-4CEE-AFA3-B001E56EFC2D" => "spaces",
        "0FC63DAF-8483-4772-8E79-3D69D8477DE4" => "linux",
        "0657FD6D-A4AB-43C4-84E5-0933C84B4F4F" => "linux-swap",
        "E6D6D379-F507-44C2-A23C-238F2A3DF928" => "linux-lvm",
        "A19D880F-05FC-4D3B-A006-743F0F84911E" => "linux-raid",
        "4F68BCE3-E8CD-4DB1-96E7-FBCAF984B709" | "44479540-F297-41B2-9AF7-D131D5F0458A" => {
            "linux-root"
        }
        "933AC7E1-2EB4-4F13-B844-0E14E2AEF915" => "linux-home",
        "21686148-6449-6E6F-744E-656564454649" => "bios-boot",
        "7C3457EF-0000-11AA-AA11-00306543ECAC" => "apfs",
        "48465300-0000-11AA-AA11-00306543ECAC" => "hfs",
        _ if t.len() == 36 && t.chars().filter(|&c| c == '-').count() == 4 => "other",
        _ => return None,
    })
}

pub fn ata_power_on_hours(attrs: &[SmartAttribute]) -> Option<u64> {
    smart_raw(attrs, 9).map(|r| r & 0xFFFF_FFFF)
}

pub fn ata_power_cycles(attrs: &[SmartAttribute]) -> Option<u64> {
    smart_raw(attrs, 12).map(|r| r & 0xFFFF_FFFF)
}

pub fn ata_temperature(attrs: &[SmartAttribute]) -> Option<f64> {
    smart_raw(attrs, 194)
        .or_else(|| smart_raw(attrs, 190))
        .map(|r| (r & 0xFF) as f64)
        .filter(|&t| t > 0.0 && t < 128.0)
}
