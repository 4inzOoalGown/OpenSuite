use crate::formats::{self, Kind, LOOKAHEAD};
use crate::fs::{self, Entry};
use crate::integrity::{self, Integrity};
use crate::output::{hex, Seg};
use crate::source::{self, Reader};
use crate::{Error, Result};
use base64::Engine;
use serde::Serialize;
use std::path::Path;
use std::sync::atomic::AtomicBool;

pub const HEX: usize = 256;
pub const TEXT_MAX: usize = 64 << 10;
pub const IMAGE_MAX: u64 = 16 << 20;
pub const PIXELS_MAX: u64 = 64_000_000;
pub const CHECK_MAX: u64 = 256 << 20;
const NAMES: usize = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Hint {
    Empty,
    Zeros,
    NoData,
    TooManyPixels,
    NotShown,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Facts {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pixels: Option<(u64, u64)>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub brand: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recorded: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sample_rate: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub channels: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub entries: Option<u64>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub names: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub encoding: Option<&'static str>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Preview {
    pub length: u64,
    pub hex: String,
    pub kind: Option<Kind>,
    pub image: Option<String>,
    pub text: Option<String>,
    // only the start is shown
    pub cut: bool,
    pub hint: Option<Hint>,
    pub facts: Facts,
    pub integrity: Option<Integrity>,
}

fn text(b: &[u8], whole: bool) -> Option<(String, &'static str)> {
    let wide = |le: bool| {
        let u: Vec<u16> = b[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| {
                if le {
                    u16::from_le_bytes(*c)
                } else {
                    u16::from_be_bytes(*c)
                }
            })
            .collect();
        String::from_utf16_lossy(&u)
    };
    let (s, enc) = if b.starts_with(&[0xFF, 0xFE]) {
        (wide(true), "UTF-16")
    } else if b.starts_with(&[0xFE, 0xFF]) {
        (wide(false), "UTF-16")
    } else {
        let b = b.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(b);
        match std::str::from_utf8(b) {
            Ok(s) => (s.to_string(), "UTF-8"),
            Err(e) if e.error_len().is_none() && !whole => (
                String::from_utf8_lossy(&b[..e.valid_up_to()]).into(),
                "UTF-8",
            ),
            Err(_) => {
                let high = b.iter().filter(|x| **x >= 0x80).count();
                if high * 4 > b.len() || b.iter().any(|x| (0x80..0xA0).contains(x)) {
                    return None;
                }
                (b.iter().map(|&x| x as char).collect(), "Latin-1")
            }
        }
    };
    let control = |c: char| c.is_control() && !matches!(c, '\t' | '\n' | '\r' | '\x0C');
    let odd = s.chars().filter(|c| *c == '\u{FFFD}').count();
    (!s.is_empty() && !s.chars().any(control) && odd * 50 <= s.chars().count()).then_some((s, enc))
}

fn mime(k: Kind) -> Option<&'static str> {
    match k {
        Kind::Jpeg => Some("image/jpeg"),
        Kind::Png => Some("image/png"),
        Kind::Gif => Some("image/gif"),
        Kind::Bmp => Some("image/bmp"),
        Kind::Wav => Some("image/webp"),
        _ => None,
    }
}

fn look(r: &mut Reader) -> Result<Preview> {
    let mut p = Preview {
        length: r.len,
        ..Preview::default()
    };
    let head = |r: &mut Reader, n: usize| -> Result<Vec<u8>> {
        let n = (n as u64).min(r.len) as usize;
        Ok(r.get(0, n)?.unwrap_or(&[]).to_vec())
    };
    let start = head(r, TEXT_MAX)?;
    p.hex = hex(&start[..start.len().min(HEX)]);
    if start.is_empty() {
        p.hint = Some(Hint::Empty);
        return Ok(p);
    }
    p.kind = match formats::identify(&start[..start.len().min(LOOKAHEAD)]) {
        Some(Kind::Mp4) => formats::brand_kind(r)?,
        k => k,
    };
    let Some(kind) = p.kind else {
        if start.iter().all(|b| *b == 0) {
            p.hint = Some(Hint::Zeros);
        } else if let Some((s, enc)) = text(&start, start.len() as u64 == r.len) {
            p.text = Some(s);
            p.facts.encoding = Some(enc);
            p.cut = start.len() as u64 != r.len;
        }
        return Ok(p);
    };
    p.facts.pixels = formats::image_size(kind, r)?;
    match (p.facts.pixels, mime(kind)) {
        (Some((w, h)), Some(_)) if w * h > PIXELS_MAX => p.hint = Some(Hint::TooManyPixels),
        (Some((w, h)), Some(mime)) if w * h > 0 => {
            let n = r.len.min(IMAGE_MAX);
            let mut b = Vec::with_capacity(n as usize);
            r.each(0, n, |s| b.extend_from_slice(s))?;
            p.cut = n < r.len;
            p.image = Some(format!(
                "data:{mime};base64,{}",
                base64::engine::general_purpose::STANDARD.encode(b)
            ));
        }
        _ if mime(kind).is_some() && kind != Kind::Wav || kind == Kind::Heic => {
            p.hint = Some(Hint::NotShown)
        }
        _ => {}
    }
    match kind {
        Kind::Pdf => p.facts.version = Some(String::from_utf8_lossy(&start[5..8]).into()),
        Kind::Mp4 | Kind::Heic => {
            let m = formats::movie(r)?;
            p.facts.brand = Some(m.brand);
            p.facts.duration_ms = m.duration_ms;
            p.facts.recorded = m.recorded;
        }
        Kind::Wav | Kind::Mp3 => {
            if let Some(s) = formats::sound(kind, r)? {
                p.facts.channels = Some(s.channels);
                p.facts.sample_rate = Some(s.rate);
                p.facts.duration_ms = s.duration_ms;
            }
        }
        _ if kind.family().contains(&Kind::Zip) => {
            if let Some((n, names)) = formats::zip_names(r, NAMES)? {
                p.facts.entries = Some(n);
                p.facts.names = names;
            }
        }
        _ => {}
    }
    Ok(p)
}

pub fn carved(path: &Path, offset: u64, length: u64, cancel: &AtomicBool) -> Result<Preview> {
    let (file, info) = source::open(path)?;
    if offset >= info.size {
        return Err(Error::Refused(
            "this position lies outside the image".into(),
        ));
    }
    let segs = [Seg::Disk {
        off: offset,
        len: length.min(info.size - offset),
    }];
    let mut p = look(&mut Reader::over(&file, &segs, cancel))?;
    p.length = length;
    Ok(p)
}

fn entry_preview(
    e: &Entry,
    segs: &[Seg],
    file: &std::fs::File,
    cancel: &AtomicBool,
) -> Result<Preview> {
    let mut r = Reader::over(file, segs, cancel);
    let mut p = look(&mut r)?;
    let check = if r.len <= CHECK_MAX {
        integrity::check(&mut r)?
    } else {
        None
    };
    if let Some(c) = &check {
        p.kind = Some(c.kind);
    }
    p.integrity = Some(integrity::fs_file(e, check.as_ref()));
    Ok(p)
}

pub fn entry(path: &Path, partition: u32, id: u64, cancel: &AtomicBool) -> Result<Preview> {
    let (file, info) = source::open(path)?;
    let (disk, part) = fs::open_partition(&file, &info, partition, cancel)?;
    let e = fs::find_entry(&disk, &part, id)?;
    if !e.recoverable || e.dir {
        return Ok(Preview {
            length: e.size,
            hint: Some(Hint::NoData),
            ..Preview::default()
        });
    }
    let segs = fs::segments(&e, part.start + part.length)?;
    entry_preview(&e, &segs, &file, cancel)
}
