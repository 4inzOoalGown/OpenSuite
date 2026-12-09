#![allow(dead_code)]

pub fn put32(b: &mut [u8], o: usize, v: u32) {
    b[o..o + 4].copy_from_slice(&v.to_le_bytes());
}
pub fn put64(b: &mut [u8], o: usize, v: u64) {
    b[o..o + 8].copy_from_slice(&v.to_le_bytes());
}
pub fn put128(b: &mut [u8], o: usize, v: u128) {
    b[o..o + 16].copy_from_slice(&v.to_le_bytes());
}

pub fn device_descriptor(
    vendor: &str,
    product: &str,
    rev: &str,
    serial: &str,
    bus: u32,
    removable: bool,
) -> Vec<u8> {
    let mut b = vec![0u8; 40];
    let add = |b: &mut Vec<u8>, s: &str, at: usize| {
        if s.is_empty() {
            return;
        }
        let o = b.len() as u32;
        b.extend_from_slice(s.as_bytes());
        b.push(0);
        put32(b, at, o);
    };
    add(&mut b, vendor, 12);
    add(&mut b, product, 16);
    add(&mut b, rev, 20);
    add(&mut b, serial, 24);
    let n = b.len() as u32;
    put32(&mut b, 0, 40);
    put32(&mut b, 4, n);
    b[10] = removable as u8;
    put32(&mut b, 28, bus);
    b
}

pub struct Nvme {
    pub critical_warning: u8,
    pub kelvin: u16,
    pub spare: u8,
    pub spare_threshold: u8,
    pub used: u8,
    pub units_read: u128,
    pub units_written: u128,
    pub power_cycles: u128,
    pub power_on_hours: u128,
    pub unsafe_shutdowns: u128,
    pub media_errors: u128,
    pub error_entries: u128,
}

pub fn nvme_example() -> Nvme {
    Nvme {
        critical_warning: 0,
        kelvin: 311,
        spare: 100,
        spare_threshold: 10,
        used: 3,
        units_read: 25_000_000,
        units_written: 18_000_000,
        power_cycles: 1_234,
        power_on_hours: 5_678,
        unsafe_shutdowns: 42,
        media_errors: 0,
        error_entries: 7,
    }
}

pub fn nvme_log(n: &Nvme) -> Vec<u8> {
    let mut b = vec![0u8; 512];
    b[0] = n.critical_warning;
    b[1..3].copy_from_slice(&n.kelvin.to_le_bytes());
    b[3] = n.spare;
    b[4] = n.spare_threshold;
    b[5] = n.used;
    put128(&mut b, 32, n.units_read);
    put128(&mut b, 48, n.units_written);
    put128(&mut b, 112, n.power_cycles);
    put128(&mut b, 128, n.power_on_hours);
    put128(&mut b, 144, n.unsafe_shutdowns);
    put128(&mut b, 160, n.media_errors);
    put128(&mut b, 176, n.error_entries);
    b
}

pub fn protocol_response(data: &[u8]) -> Vec<u8> {
    let mut b = vec![0u8; 48];
    put32(&mut b, 0, 48);
    put32(&mut b, 4, 48);
    put32(&mut b, 8, 3);
    put32(&mut b, 12, 2);
    put32(&mut b, 16, 2);
    put32(&mut b, 24, 40);
    put32(&mut b, 28, data.len() as u32);
    b.extend_from_slice(data);
    b
}

fn seal(b: &mut [u8]) {
    let sum = b[..511].iter().fold(0u8, |a, &c| a.wrapping_add(c));
    b[511] = 0u8.wrapping_sub(sum);
}

pub type Attr = (u8, u16, u8, u8, u64);

pub fn smart_example() -> Vec<Attr> {
    vec![
        (1, 0x000F, 117, 99, 120_000_000),
        (5, 0x0033, 100, 100, 8),
        (9, 0x0032, 77, 77, 20_345),
        (12, 0x0032, 100, 100, 512),
        (194, 0x0022, 36, 45, 0x0014_0000_0024),
        (197, 0x0012, 100, 100, 0),
        (199, 0x003E, 200, 200, 0),
    ]
}

pub fn smart_data(attrs: &[Attr]) -> Vec<u8> {
    let mut b = vec![0u8; 512];
    b[0] = 0x10;
    for (i, &(id, flags, cur, worst, raw)) in attrs.iter().enumerate() {
        let o = 2 + i * 12;
        b[o] = id;
        b[o + 1..o + 3].copy_from_slice(&flags.to_le_bytes());
        b[o + 3] = cur;
        b[o + 4] = worst;
        b[o + 5..o + 11].copy_from_slice(&raw.to_le_bytes()[..6]);
    }
    seal(&mut b);
    b
}

pub fn smart_thresholds(t: &[(u8, u8)]) -> Vec<u8> {
    let mut b = vec![0u8; 512];
    b[0] = 0x10;
    for (i, &(id, v)) in t.iter().enumerate() {
        b[2 + i * 12] = id;
        b[3 + i * 12] = v;
    }
    seal(&mut b);
    b
}

pub const EFI: &str = "C12A7328-F81F-11D2-BA4B-00A0C93EC93B";
pub const BASIC: &str = "EBD0A0A2-B9E5-4433-87C0-68B6B72699C7";

pub fn guid_bytes(g: &str) -> [u8; 16] {
    let h: String = g.chars().filter(|c| *c != '-').collect();
    let x: Vec<u8> = (0..16)
        .map(|i| u8::from_str_radix(&h[i * 2..i * 2 + 2], 16).unwrap())
        .collect();
    let mut o = [0u8; 16];
    o[0..4].copy_from_slice(&[x[3], x[2], x[1], x[0]]);
    o[4..6].copy_from_slice(&[x[5], x[4]]);
    o[6..8].copy_from_slice(&[x[7], x[6]]);
    o[8..].copy_from_slice(&x[8..]);
    o
}

pub enum Entry<'a> {
    Gpt {
        number: u32,
        start: u64,
        len: u64,
        guid: &'a str,
        name: &'a str,
    },
    Mbr {
        number: u32,
        start: u64,
        len: u64,
        kind: u8,
    },
}

pub fn layout(style: u32, entries: &[Entry]) -> Vec<u8> {
    let mut b = vec![0u8; 48 + entries.len() * 144];
    put32(&mut b, 0, style);
    put32(&mut b, 4, entries.len() as u32);
    for (i, e) in entries.iter().enumerate() {
        let o = 48 + i * 144;
        match e {
            Entry::Gpt {
                number,
                start,
                len,
                guid,
                name,
            } => {
                put32(&mut b, o, 1);
                put64(&mut b, o + 8, *start);
                put64(&mut b, o + 16, *len);
                put32(&mut b, o + 24, *number);
                b[o + 32..o + 48].copy_from_slice(&guid_bytes(guid));
                for (k, u) in name.encode_utf16().enumerate() {
                    b[o + 72 + k * 2..o + 74 + k * 2].copy_from_slice(&u.to_le_bytes());
                }
            }
            Entry::Mbr {
                number,
                start,
                len,
                kind,
            } => {
                put32(&mut b, o, 0);
                put64(&mut b, o + 8, *start);
                put64(&mut b, o + 16, *len);
                put32(&mut b, o + 24, *number);
                b[o + 32] = *kind;
            }
        }
    }
    b
}

pub fn temperature_descriptor(critical: i16, warning: i16, current: &[i16]) -> Vec<u8> {
    let mut b = vec![0u8; 24 + current.len().max(1) * 16];
    put32(&mut b, 0, 24 + 16);
    let n = b.len() as u32;
    put32(&mut b, 4, n);
    b[8..10].copy_from_slice(&critical.to_le_bytes());
    b[10..12].copy_from_slice(&warning.to_le_bytes());
    b[12..14].copy_from_slice(&(current.len() as u16).to_le_bytes());
    for (i, t) in current.iter().enumerate() {
        b[24 + i * 16 + 2..24 + i * 16 + 4].copy_from_slice(&t.to_le_bytes());
    }
    b
}
