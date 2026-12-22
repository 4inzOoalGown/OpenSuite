use base64::Engine;
use serde::Serialize;

pub const SCAN_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_IMAGE: usize = 512 * 1024;
pub const MAX_SIDE: u32 = 2048;
pub const MAX_BLOCKS: usize = 16;

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";

#[derive(Debug, Clone, PartialEq)]
pub struct Thumb {
    pub mime: &'static str,
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ThumbView {
    pub mime: String,
    pub width: u32,
    pub height: u32,
    pub data: String,
}

impl Thumb {
    pub fn view(&self) -> ThumbView {
        ThumbView {
            mime: self.mime.into(),
            width: self.width,
            height: self.height,
            data: base64::engine::general_purpose::STANDARD.encode(&self.data),
        }
    }
}

fn side_ok(w: u32, h: u32) -> bool {
    (1..=MAX_SIDE).contains(&w) && (1..=MAX_SIDE).contains(&h)
}

fn be32(d: &[u8], at: usize) -> Option<u32> {
    let b = d.get(at..at.checked_add(4)?)?;
    Some(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
}

fn png(d: &[u8]) -> Option<Thumb> {
    if !d.starts_with(PNG) {
        return None;
    }
    let mut out = PNG.to_vec();
    let mut size = None;
    let mut image = false;
    let mut at = PNG.len();
    loop {
        let len = be32(d, at)? as usize;
        let end = at.checked_add(12)?.checked_add(len)?;
        let chunk = d.get(at..end)?;
        let kind = &chunk[4..8];
        if size.is_none() {
            if kind != b"IHDR" || len != 13 {
                return None;
            }
            let (w, h) = (be32(chunk, 8)?, be32(chunk, 12)?);
            if !side_ok(w, h) {
                return None;
            }
            size = Some((w, h));
        } else if kind == b"IHDR" {
            return None;
        }
        if matches!(kind, b"IHDR" | b"PLTE" | b"tRNS" | b"IDAT" | b"IEND") {
            out.extend_from_slice(chunk);
        }
        image |= kind == b"IDAT";
        at = end;
        if kind == b"IEND" {
            break;
        }
    }
    let (width, height) = size.filter(|_| image)?;
    Some(Thumb {
        mime: "image/png",
        width,
        height,
        data: out,
    })
}

fn jpeg(d: &[u8]) -> Option<Thumb> {
    if !d.starts_with(&[0xff, 0xd8, 0xff]) || !d.ends_with(&[0xff, 0xd9]) {
        return None;
    }
    let mut size = None;
    let mut at = 2;
    loop {
        if *d.get(at)? != 0xff {
            return None;
        }
        let marker = *d.get(at + 1)?;
        if marker == 0xff {
            at += 1;
            continue;
        }
        let len = u16::from_be_bytes([*d.get(at + 2)?, *d.get(at + 3)?]) as usize;
        if len < 2 {
            return None;
        }
        let seg = d.get(at + 4..at + 2 + len)?;
        match marker {
            0xc0..=0xc2 => {
                if size.is_some() || seg.len() < 6 {
                    return None;
                }
                let h = u16::from_be_bytes([seg[1], seg[2]]) as u32;
                let w = u16::from_be_bytes([seg[3], seg[4]]) as u32;
                if !side_ok(w, h) {
                    return None;
                }
                size = Some((w, h));
            }
            0xda => break,
            0xc4 | 0xdb | 0xdd | 0xe0..=0xef | 0xfe => {}
            _ => return None,
        }
        at += 2 + len;
    }
    let (width, height) = size?;
    Some(Thumb {
        mime: "image/jpeg",
        width,
        height,
        data: d.to_vec(),
    })
}

pub fn decode(d: &[u8]) -> Option<Thumb> {
    if d.len() > MAX_IMAGE {
        return None;
    }
    png(d).or_else(|| jpeg(d))
}

pub fn extract(gcode: &[u8]) -> Option<Thumb> {
    const MAX_TEXT: usize = MAX_IMAGE.div_ceil(3) * 4;
    let head = &gcode[..gcode.len().min(SCAN_BYTES)];
    let mut best: Option<Thumb> = None;
    let mut block: Option<Vec<u8>> = None;
    let mut blocks = 0;
    for line in head.split(|b| *b == b'\n') {
        let Some(c) = line.trim_ascii().strip_prefix(b";") else {
            block = None;
            continue;
        };
        let c = c.trim_ascii();
        if c.starts_with(b"thumbnail") {
            let head = String::from_utf8_lossy(&c[..c.len().min(64)]).to_ascii_lowercase();
            let mut words = head.split_whitespace();
            let tag = words.next().unwrap_or("");
            match (tag, words.next()) {
                ("thumbnail" | "thumbnail_png" | "thumbnail_jpg", Some("begin")) => {
                    blocks += 1;
                    if blocks > MAX_BLOCKS {
                        break;
                    }
                    block = Some(Vec::new());
                }
                (_, Some("end")) => {
                    let t = block
                        .take()
                        .and_then(|b| base64::engine::general_purpose::STANDARD.decode(b).ok())
                        .and_then(|b| decode(&b));
                    if let Some(t) = t {
                        let area = |t: &Thumb| t.width as u64 * t.height as u64;
                        if best.as_ref().is_none_or(|b| area(&t) > area(b)) {
                            best = Some(t);
                        }
                    }
                }
                _ => block = None,
            }
            continue;
        }
        if let Some(b) = &mut block {
            if b.len() + c.len() > MAX_TEXT {
                block = None;
            } else {
                b.extend_from_slice(c);
            }
        }
    }
    best
}
