use crate::source::Reader;
use crate::Result;
use serde::{Deserialize, Serialize};

const MIB: u64 = 1 << 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Jpeg,
    Png,
    Gif,
    Pdf,
    Zip,
    Bmp,
    Wav,
    Mp4,
    Heic,
    Docx,
    Xlsx,
    Pptx,
    Odt,
    Epub,
    Mp3,
}

impl Kind {
    pub const ALL: [Kind; 15] = [
        Kind::Jpeg,
        Kind::Png,
        Kind::Gif,
        Kind::Pdf,
        Kind::Zip,
        Kind::Bmp,
        Kind::Wav,
        Kind::Mp4,
        Kind::Heic,
        Kind::Docx,
        Kind::Xlsx,
        Kind::Pptx,
        Kind::Odt,
        Kind::Epub,
        Kind::Mp3,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Kind::Jpeg => "jpeg",
            Kind::Png => "png",
            Kind::Gif => "gif",
            Kind::Pdf => "pdf",
            Kind::Zip => "zip",
            Kind::Bmp => "bmp",
            Kind::Wav => "wav",
            Kind::Mp4 => "mp4",
            Kind::Heic => "heic",
            Kind::Docx => "docx",
            Kind::Xlsx => "xlsx",
            Kind::Pptx => "pptx",
            Kind::Odt => "odt",
            Kind::Epub => "epub",
            Kind::Mp3 => "mp3",
        }
    }

    pub fn family(self) -> &'static [Kind] {
        match self {
            Kind::Zip | Kind::Docx | Kind::Xlsx | Kind::Pptx | Kind::Odt | Kind::Epub => &[
                Kind::Zip,
                Kind::Docx,
                Kind::Xlsx,
                Kind::Pptx,
                Kind::Odt,
                Kind::Epub,
            ],
            Kind::Mp4 | Kind::Heic => &[Kind::Mp4, Kind::Heic],
            Kind::Jpeg => &[Kind::Jpeg],
            Kind::Png => &[Kind::Png],
            Kind::Gif => &[Kind::Gif],
            Kind::Pdf => &[Kind::Pdf],
            Kind::Bmp => &[Kind::Bmp],
            Kind::Wav => &[Kind::Wav],
            Kind::Mp3 => &[Kind::Mp3],
        }
    }

    pub fn parse(s: &str) -> Option<Kind> {
        let s = s.trim().to_ascii_lowercase();
        let s = match s.as_str() {
            "jpg" => "jpeg",
            "riff" => "wav",
            "mov" => "mp4",
            "heif" => "heic",
            x => x,
        };
        Kind::ALL.into_iter().find(|k| k.id() == s)
    }

    pub fn default_cap(self) -> u64 {
        MIB * match self {
            Kind::Jpeg | Kind::Png => 64,
            Kind::Gif => 32,
            Kind::Pdf | Kind::Bmp | Kind::Heic => 128,
            Kind::Zip | Kind::Docx | Kind::Xlsx | Kind::Pptx | Kind::Odt | Kind::Epub => 256,
            Kind::Mp3 => 256,
            Kind::Wav => 512,
            Kind::Mp4 => 4096,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum End {
    Footer,
    LengthField,
    MaxSize,
    EndOfImage,
    InvalidData,
    NextHeader,
}

impl End {
    pub fn id(self) -> &'static str {
        match self {
            End::Footer => "footer",
            End::LengthField => "length_field",
            End::MaxSize => "max_size",
            End::EndOfImage => "end_of_image",
            End::InvalidData => "invalid_data",
            End::NextHeader => "next_header",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub kind: Kind,
    pub len: u64,
    pub end: End,
    pub complete: bool,
    pub skip: bool,
    // reached the end of the data, format has no end mark
    pub open: bool,
    pub ext: &'static str,
}

type Tag = (Kind, &'static str);

// kind, position in the file, bytes
pub const SIGNATURES: &[(Kind, usize, &[u8])] = &[
    (Kind::Jpeg, 0, b"\xFF\xD8\xFF"),
    (Kind::Png, 0, b"\x89PNG\r\n\x1a\n"),
    (Kind::Gif, 0, b"GIF87a"),
    (Kind::Gif, 0, b"GIF89a"),
    (Kind::Pdf, 0, b"%PDF-"),
    (Kind::Zip, 0, b"PK\x03\x04"),
    (Kind::Bmp, 0, b"BM"),
    (Kind::Wav, 0, b"RIFF"),
    (Kind::Mp4, 4, b"ftyp"),
    (Kind::Mp3, 0, b"ID3"),
];

pub const LOOKAHEAD: usize = 64;

pub fn identify(head: &[u8]) -> Option<Kind> {
    SIGNATURES
        .iter()
        .find(|(k, at, sig)| {
            head.get(*at..).is_some_and(|h| h.starts_with(sig)) && plausible(*k, head)
        })
        .map(|(k, _, _)| *k)
}

fn le16(h: &[u8], i: usize) -> u64 {
    u16::from_le_bytes([h[i], h[i + 1]]) as u64
}
fn le32(h: &[u8], i: usize) -> u64 {
    u32::from_le_bytes(h[i..i + 4].try_into().unwrap()) as u64
}
fn be16(h: &[u8], i: usize) -> u64 {
    u16::from_be_bytes([h[i], h[i + 1]]) as u64
}
fn be32(h: &[u8], i: usize) -> u64 {
    u32::from_be_bytes(h[i..i + 4].try_into().unwrap()) as u64
}
fn le64(h: &[u8], i: usize) -> u64 {
    u64::from_le_bytes(h[i..i + 8].try_into().unwrap())
}
fn be64(h: &[u8], i: usize) -> u64 {
    u64::from_be_bytes(h[i..i + 8].try_into().unwrap())
}

fn jpeg_segment(m: u8) -> bool {
    matches!(m, 0xC0..=0xCF | 0xDA..=0xDF | 0xE0..=0xEF | 0xFE)
}

const ZIP_METHODS: &[u64] = &[0, 1, 2, 3, 4, 5, 6, 8, 9, 12, 14, 93, 95, 98, 99];
const BMP_DIB: &[u64] = &[12, 40, 52, 56, 64, 108, 124];
const BMP_BPP: &[u64] = &[1, 4, 8, 16, 24, 32];

fn bmp_fields(h: &[u8]) -> Option<(u64, u64, u64, u64)> {
    let dib = le32(h, 14);
    if dib == 12 {
        (le16(h, 22) == 1 && BMP_BPP.contains(&le16(h, 24)))
            .then(|| (le16(h, 18), le16(h, 20), le16(h, 24), 0))
    } else if h.len() >= 34 {
        let w = le32(h, 18) as u32 as i32;
        let ht = (le32(h, 22) as u32 as i32).unsigned_abs() as u64;
        let ok = le16(h, 26) == 1 && BMP_BPP.contains(&le16(h, 28)) && w > 0 && le32(h, 30) <= 6;
        ok.then(|| (w as u64, ht, le16(h, 28), le32(h, 30)))
    } else {
        None
    }
}

pub fn plausible(k: Kind, h: &[u8]) -> bool {
    match k {
        Kind::Jpeg => h.len() >= 6 && jpeg_segment(h[3]) && h[3] != 0xDA && be16(h, 4) >= 2,
        Kind::Png => h.len() >= 16 && h[8..16] == *b"\0\0\0\x0dIHDR",
        Kind::Gif => h.len() >= 13 && le16(h, 6) > 0 && le16(h, 8) > 0,
        Kind::Pdf => h.len() >= 8 && h[5].is_ascii_digit() && h[6] == b'.' && h[7].is_ascii_digit(),
        Kind::Zip => {
            h.len() >= 30
                && le16(h, 4) & 0xFF <= 63
                && ZIP_METHODS.contains(&le16(h, 8))
                && (1..=1024).contains(&le16(h, 26))
        }
        Kind::Bmp => {
            if h.len() < 30 {
                return false;
            }
            let (size, off, dib) = (le32(h, 2), le32(h, 10), le32(h, 14));
            size >= 26
                && le32(h, 6) == 0
                && BMP_DIB.contains(&dib)
                && off >= 14 + dib
                && off < size
                && bmp_fields(h)
                    .is_some_and(|(w, ht, _, _)| w > 0 && ht > 0 && w <= 65_535 && ht <= 65_535)
        }
        Kind::Wav => {
            h.len() >= 16
                && matches!(&h[8..12], b"WAVE" | b"AVI " | b"WEBP")
                && le32(h, 4) >= 12
                && h[12..16].iter().all(|b| (0x20..=0x7E).contains(b))
        }
        Kind::Mp4 | Kind::Heic => {
            h.len() >= 16
                && (16..=FTYP_MAX).contains(&be32(h, 0))
                && be32(h, 0).is_multiple_of(4)
                && h[8..12].iter().all(|b| (0x20..=0x7E).contains(b))
        }
        Kind::Mp3 => {
            h.len() >= 10
                && (2..=4).contains(&h[3])
                && h[4] != 0xFF
                && h[5] & 0x0F == 0
                && h[6..10].iter().all(|b| *b < 0x80)
        }
        Kind::Docx | Kind::Xlsx | Kind::Pptx | Kind::Odt | Kind::Epub => plausible(Kind::Zip, h),
    }
}

fn limit(r: &Reader, off: u64, cap: u64) -> u64 {
    off.saturating_add(cap).min(r.len)
}

fn cut(r: &Reader, off: u64, cap: u64, (kind, ext): Tag) -> Found {
    let (len, end) = if off.saturating_add(cap) >= r.len {
        (r.len - off, End::EndOfImage)
    } else {
        (cap, End::MaxSize)
    };
    Found {
        kind,
        len,
        end,
        complete: false,
        skip: false,
        open: false,
        ext,
    }
}

fn broken(off: u64, at: u64, (kind, ext): Tag) -> Found {
    Found {
        kind,
        len: at - off,
        end: End::InvalidData,
        complete: false,
        skip: true,
        open: false,
        ext,
    }
}

fn done(off: u64, end_at: u64, end: End, complete: bool, (kind, ext): Tag) -> Found {
    Found {
        kind,
        len: end_at - off,
        end,
        complete,
        skip: complete,
        open: false,
        ext,
    }
}

pub fn carve(k: Kind, r: &mut Reader, off: u64, cap: u64) -> Result<Option<Found>> {
    match k {
        Kind::Jpeg => jpeg(r, off, cap),
        Kind::Png => png(r, off, cap),
        Kind::Gif => gif(r, off, cap),
        Kind::Pdf => pdf(r, off, cap),
        Kind::Zip | Kind::Docx | Kind::Xlsx | Kind::Pptx | Kind::Odt | Kind::Epub => {
            zip(r, off, cap)
        }
        Kind::Bmp => bmp(r, off, cap),
        Kind::Wav => riff(r, off, cap),
        Kind::Mp4 | Kind::Heic => isobmff(r, off, cap),
        Kind::Mp3 => mp3(r, off, cap),
    }
}

fn jpeg(r: &mut Reader, off: u64, cap: u64) -> Result<Option<Found>> {
    const E: Tag = (Kind::Jpeg, "jpg");
    let lim = limit(r, off, cap);
    let fail = |segs: u32, at: u64| (segs >= 2).then(|| broken(off, at, E));
    let trunc = |r: &Reader, segs: u32| (segs >= 2).then(|| cut(r, off, cap, E));
    let mut p = off + 2;
    let mut segs = 0u32;
    let mut scan = false;
    loop {
        if p + 2 > lim {
            return Ok(trunc(r, segs));
        }
        let Some([ff, m]) = r.array::<2>(p)? else {
            return Ok(trunc(r, segs));
        };
        if ff != 0xFF {
            return Ok(fail(segs, p));
        }
        if m == 0xFF {
            p += 1;
            continue;
        }
        if m == 0xD9 {
            if segs < 2 {
                return Ok(None);
            }
            return Ok(Some(done(off, p + 2, End::Footer, scan, E)));
        }
        if !jpeg_segment(m) || (segs == 0 && m == 0xDA) {
            return Ok(fail(segs, p));
        }
        if p + 4 > lim {
            return Ok(trunc(r, segs));
        }
        let Some(l) = r.array::<2>(p + 2)?.map(|b| be16(&b, 0)) else {
            return Ok(trunc(r, segs));
        };
        if l < 2 {
            return Ok(fail(segs, p));
        }
        p += 2 + l;
        segs += 1;
        if m != 0xDA {
            continue;
        }
        scan = true;
        loop {
            let Some(q) = r.find(p, lim, &[0xFF])? else {
                return Ok(trunc(r, segs));
            };
            match r.byte(q + 1)? {
                None => return Ok(trunc(r, segs)),
                Some(0x00 | 0xD0..=0xD7) => p = q + 2,
                Some(0xFF) => p = q + 1,
                Some(_) => {
                    p = q;
                    break;
                }
            }
        }
    }
}

fn png(r: &mut Reader, off: u64, cap: u64) -> Result<Option<Found>> {
    const E: Tag = (Kind::Png, "png");
    let lim = limit(r, off, cap);
    let mut p = off + 8;
    let mut first = true;
    loop {
        if p + 8 > lim {
            return Ok((!first).then(|| cut(r, off, cap, E)));
        }
        let Some(h) = r.array::<8>(p)? else {
            return Ok((!first).then(|| cut(r, off, cap, E)));
        };
        let n = be32(&h, 0);
        let ty = [h[4], h[5], h[6], h[7]];
        if first && !(n == 13 && &ty == b"IHDR") {
            return Ok(None);
        }
        if n > 0x7FFF_FFFF || !ty.iter().all(u8::is_ascii_alphabetic) {
            return Ok(Some(broken(off, p, E)));
        }
        let data_end = p + 8 + n;
        if data_end + 4 > lim {
            return Ok((!first).then(|| cut(r, off, cap, E)));
        }
        let mut c = crc32fast::Hasher::new();
        r.each(p + 4, data_end, |s| c.update(s))?;
        let Some(stored) = r.array::<4>(data_end)?.map(|b| be32(&b, 0)) else {
            return Ok((!first).then(|| cut(r, off, cap, E)));
        };
        if c.finalize() as u64 != stored {
            return Ok((!first).then(|| broken(off, p, E)));
        }
        if &ty == b"IEND" {
            return Ok(Some(done(off, data_end + 4, End::Footer, true, E)));
        }
        p = data_end + 4;
        first = false;
    }
}

enum Sub {
    End(u64),
    Short,
}

fn sub_blocks(r: &mut Reader, mut p: u64, lim: u64) -> Result<Sub> {
    loop {
        if p >= lim {
            return Ok(Sub::Short);
        }
        let Some(n) = r.byte(p)? else {
            return Ok(Sub::Short);
        };
        p += 1 + n as u64;
        if n == 0 {
            return Ok(Sub::End(p));
        }
    }
}

fn gif(r: &mut Reader, off: u64, cap: u64) -> Result<Option<Found>> {
    const E: Tag = (Kind::Gif, "gif");
    let lim = limit(r, off, cap);
    let Some(h) = r.array::<13>(off)? else {
        return Ok(None);
    };
    let table = |packed: u8| {
        if packed & 0x80 != 0 {
            3u64 << ((packed & 7) + 1)
        } else {
            0
        }
    };
    let mut p = off + 13 + table(h[10]);
    let mut images = 0u32;
    let trunc = |r: &Reader, images: u32| (images > 0).then(|| cut(r, off, cap, E));
    loop {
        let b = if p < lim { r.byte(p)? } else { None };
        let Some(b) = b else {
            return Ok(trunc(r, images));
        };
        match b {
            0x3B if images > 0 => return Ok(Some(done(off, p + 1, End::Footer, true, E))),
            0x21 => {
                let Some(label) = r.byte(p + 1)? else {
                    return Ok(trunc(r, images));
                };
                if !matches!(label, 0x01 | 0xF9 | 0xFE | 0xFF) {
                    return Ok((images > 0).then(|| broken(off, p, E)));
                }
                match sub_blocks(r, p + 2, lim)? {
                    Sub::End(q) => p = q,
                    Sub::Short => return Ok(trunc(r, images)),
                }
            }
            0x2C => {
                let Some(d) = r.array::<10>(p)? else {
                    return Ok(trunc(r, images));
                };
                let q = p + 10 + table(d[9]);
                match r.byte(q)? {
                    Some(2..=8) => {}
                    Some(_) => return Ok((images > 0).then(|| broken(off, p, E))),
                    None => return Ok(trunc(r, images)),
                }
                images += 1;
                match sub_blocks(r, q + 1, lim)? {
                    Sub::End(e) => p = e,
                    Sub::Short => return Ok(trunc(r, images)),
                }
            }
            _ => return Ok((images > 0).then(|| broken(off, p, E))),
        }
    }
}

fn pdf(r: &mut Reader, off: u64, cap: u64) -> Result<Option<Found>> {
    const E: Tag = (Kind::Pdf, "pdf");
    let lim = limit(r, off, cap);
    let next = r.find(off + 5, lim, b"%PDF-")?;
    let stop = next.unwrap_or(lim);
    let mut last = None;
    let mut at = off + 5;
    while let Some(e) = r.find(at, stop, b"%%EOF")? {
        last = Some(e);
        at = e + 5;
    }
    let Some(e) = last else {
        return Ok(Some(match next {
            Some(n) => Found {
                kind: E.0,
                len: n - off,
                end: End::NextHeader,
                complete: false,
                skip: false,
                open: false,
                ext: E.1,
            },
            None => cut(r, off, cap, E),
        }));
    };
    let mut end = e + 5;
    for _ in 0..2 {
        match if end < stop { r.byte(end)? } else { None } {
            Some(b'\r' | b'\n') => end += 1,
            _ => break,
        }
    }
    let ok = startxref_ok(r, off, e)?;
    Ok(Some(done(off, end, End::Footer, ok, E)))
}

fn startxref_ok(r: &mut Reader, off: u64, eof: u64) -> Result<bool> {
    let from = eof.saturating_sub(1024).max(off);
    let mut found = None;
    let mut at = from;
    while let Some(s) = r.find(at, eof, b"startxref")? {
        found = Some(s);
        at = s + 9;
    }
    let Some(s) = found else {
        return Ok(false);
    };
    let Some(tail) = r.get(s + 9, (eof - s - 9) as usize)? else {
        return Ok(false);
    };
    let digits: String = tail
        .iter()
        .skip_while(|b| b.is_ascii_whitespace())
        .take_while(|b| b.is_ascii_digit())
        .map(|&b| b as char)
        .collect();
    let Ok(n) = digits.parse::<u64>() else {
        return Ok(false);
    };
    let x = off.saturating_add(n);
    if x >= eof {
        return Ok(false);
    }
    let Some(t) = r.get(x, (eof - x).min(40) as usize)? else {
        return Ok(false);
    };
    if t.starts_with(b"xref") {
        return Ok(true);
    }
    let s = String::from_utf8_lossy(t);
    let mut w = s.split_ascii_whitespace();
    let num =
        |x: Option<&str>| x.is_some_and(|v| !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit()));
    Ok(num(w.next()) && num(w.next()) && w.next().is_some_and(|v| v.starts_with("obj")))
}

#[derive(Default)]
struct Names {
    types: bool,
    word: bool,
    xl: bool,
    ppt: bool,
    macros: bool,
}

impl Names {
    fn add(&mut self, name: &[u8]) {
        let part = |dir: &[u8], stem: &[u8]| {
            name.starts_with(&[dir, stem].concat()) && name.ends_with(b".xml")
        };
        self.types |= name == b"[Content_Types].xml";
        self.word |= part(b"word/", b"document");
        self.xl |= part(b"xl/", b"workbook");
        self.ppt |= part(b"ppt/", b"presentation");
        self.macros |= name.ends_with(b"/vbaProject.bin");
    }

    fn tag(&self, r: &mut Reader, off: u64) -> Result<Tag> {
        if let Some(t) = mimetype(r, off)? {
            return Ok(t);
        }
        Ok(
            match (self.types, self.word, self.xl, self.ppt, self.macros) {
                (true, true, false, false, false) => (Kind::Docx, "docx"),
                (true, true, false, false, true) => (Kind::Docx, "docm"),
                (true, false, true, false, false) => (Kind::Xlsx, "xlsx"),
                (true, false, true, false, true) => (Kind::Xlsx, "xlsm"),
                (true, false, false, true, false) => (Kind::Pptx, "pptx"),
                (true, false, false, true, true) => (Kind::Pptx, "pptm"),
                _ => (Kind::Zip, "zip"),
            },
        )
    }
}

fn mimetype(r: &mut Reader, off: u64) -> Result<Option<Tag>> {
    let Some(h) = r.array::<30>(off)? else {
        return Ok(None);
    };
    let n = le32(&h, 18);
    if le16(&h, 8) != 0 || le16(&h, 26) != 8 || !(1..=64).contains(&n) {
        return Ok(None);
    }
    if r.get(off + 30, 8)? != Some(b"mimetype") {
        return Ok(None);
    }
    let body = r.get(off + 38 + le16(&h, 28), n as usize)?;
    Ok(match body {
        Some(b"application/epub+zip") => Some((Kind::Epub, "epub")),
        Some(b"application/vnd.oasis.opendocument.text") => Some((Kind::Odt, "odt")),
        _ => None,
    })
}

const NONE32: u64 = 0xFFFF_FFFF;

// entries, central directory start and end
fn zip64_end(r: &mut Reader, off: u64, eocd: u64) -> Result<Option<(u64, u64, u64)>> {
    let Some(l) = eocd.checked_sub(20).filter(|l| *l > off) else {
        return Ok(None);
    };
    let Some(h) = r.array::<20>(l)? else {
        return Ok(None);
    };
    if h[..4] != *b"PK\x06\x07" || le32(&h, 4) != 0 || le32(&h, 16) > 1 {
        return Ok(None);
    }
    let Some(z) = off.checked_add(le64(&h, 8)).filter(|z| *z < l) else {
        return Ok(None);
    };
    let Some(h) = r.array::<56>(z)? else {
        return Ok(None);
    };
    let ends_at_locator = z.checked_add(12).and_then(|x| x.checked_add(le64(&h, 4))) == Some(l);
    if h[..4] != *b"PK\x06\x06" || !ends_at_locator || le32(&h, 16) != 0 || le32(&h, 20) != 0 {
        return Ok(None);
    }
    let (n_disk, n, size, cd) = (le64(&h, 24), le64(&h, 32), le64(&h, 40), le64(&h, 48));
    let start = off.checked_add(cd);
    if n_disk != n || n == 0 || n > size / 46 || start.and_then(|s| s.checked_add(size)) != Some(z)
    {
        return Ok(None);
    }
    Ok(Some((n, off + cd, z)))
}

// 64-bit value number `skip` in the ZIP64 extra field
fn zip64_extra(extra: &[u8], skip: usize) -> Option<u64> {
    let mut x = extra;
    while x.len() >= 4 {
        let n = le16(x, 2) as usize;
        let body = x.get(4..4 + n)?;
        if le16(x, 0) == 1 {
            return body.get(skip * 8..skip * 8 + 8).map(|b| le64(b, 0));
        }
        x = &x[4 + n..];
    }
    None
}

fn zip(r: &mut Reader, off: u64, cap: u64) -> Result<Option<Found>> {
    let lim = limit(r, off, cap);
    let mut at = off + 30;
    while let Some(e) = r.find(at, lim, b"PK\x05\x06")? {
        at = e + 4;
        let Some(h) = r.array::<22>(e)? else {
            break;
        };
        let (disk, cd_disk, n_disk, n) = (le16(&h, 4), le16(&h, 6), le16(&h, 8), le16(&h, 10));
        let (cd_size, cd_off, clen) = (le32(&h, 12), le32(&h, 16), le16(&h, 20));
        if disk != 0 || cd_disk != 0 || n_disk != n || n == 0 {
            continue;
        }
        let plain = cd_off != NONE32 && cd_size != NONE32 && n != 0xFFFF;
        let (n, cd, cd_end) = if plain && off + cd_off + cd_size == e {
            (n, off + cd_off, e)
        } else {
            match zip64_end(r, off, e)? {
                Some(x) => x,
                None => continue,
            }
        };
        let mut names = Names::default();
        let ok = central_ok(r, off, cd, n, cd_end, &mut names)?;
        let tag = names.tag(r, off)?;
        let end = e + 22 + clen;
        if end > lim {
            return Ok(Some(cut(r, off, cap, tag)));
        }
        return Ok(Some(done(off, end, End::Footer, ok, tag)));
    }
    let mut p = off;
    let mut names = Names::default();
    let mut entries = 0u32;
    let stop = loop {
        let Some(h) = (p + 30 <= lim).then_some(()).and(r.array::<30>(p)?) else {
            break None;
        };
        if h[..4] != *b"PK\x03\x04" {
            break (entries > 0).then_some(p);
        }
        let (nlen, xlen) = (le16(&h, 26), le16(&h, 28));
        if let Some(n) = r.get(p + 30, nlen as usize)? {
            names.add(n);
        }
        if le16(&h, 6) & 8 != 0 {
            break None;
        }
        let mut size = le32(&h, 18);
        if size == NONE32 {
            let extra = r.get(p + 30 + nlen, xlen as usize)?;
            match extra.and_then(|x| zip64_extra(x, usize::from(le32(&h, 22) == NONE32))) {
                Some(n) => size = n,
                None => break None,
            }
        }
        match (p + 30 + nlen + xlen).checked_add(size) {
            Some(next) if next <= lim => p = next,
            _ => break None,
        }
        entries += 1;
    };
    let tag = names.tag(r, off)?;
    Ok(Some(match stop {
        Some(p) => broken(off, p, tag),
        None => cut(r, off, cap, tag),
    }))
}

fn central_ok(
    r: &mut Reader,
    off: u64,
    cd: u64,
    n: u64,
    cd_end: u64,
    names: &mut Names,
) -> Result<bool> {
    let mut q = cd;
    for _ in 0..n {
        if q + 46 > cd_end {
            return Ok(false);
        }
        let Some(h) = r.array::<46>(q)? else {
            return Ok(false);
        };
        if h[..4] != *b"PK\x01\x02" {
            return Ok(false);
        }
        let (nlen, xlen, clen) = (le16(&h, 28), le16(&h, 30), le16(&h, 32));
        let mut lho = le32(&h, 42);
        let Some(name) = r.get(q + 46, nlen as usize)?.map(<[u8]>::to_vec) else {
            return Ok(false);
        };
        names.add(&name);
        if lho == NONE32 {
            let before = [20, 24].iter().filter(|&&i| le32(&h, i) == NONE32).count();
            let extra = r.get(q + 46 + nlen, xlen as usize)?;
            match extra.and_then(|x| zip64_extra(x, before)) {
                Some(x) => lho = x,
                None => return Ok(false),
            }
        }
        let l = match off.checked_add(lho) {
            Some(l) if l < cd => l,
            _ => return Ok(false),
        };
        if l + 30 + nlen > cd {
            return Ok(false);
        }
        let Some(lh) = r.array::<30>(l)? else {
            return Ok(false);
        };
        if lh[..4] != *b"PK\x03\x04" || le16(&lh, 26) != nlen {
            return Ok(false);
        }
        if r.get(l + 30, nlen as usize)? != Some(name.as_slice()) {
            return Ok(false);
        }
        q += 46 + nlen + xlen + clen;
    }
    Ok(q == cd_end)
}

fn sized(r: &Reader, off: u64, cap: u64, size: u64, complete: bool, tag: Tag) -> Found {
    let (kind, ext) = tag;
    if off + size > r.len {
        Found {
            kind,
            len: r.len - off,
            end: End::EndOfImage,
            complete: false,
            skip: false,
            open: false,
            ext,
        }
    } else if size > cap {
        Found {
            kind,
            len: cap,
            end: End::MaxSize,
            complete: false,
            skip: false,
            open: false,
            ext,
        }
    } else {
        done(off, off + size, End::LengthField, complete, tag)
    }
}

fn bmp(r: &mut Reader, off: u64, cap: u64) -> Result<Option<Found>> {
    let h: Vec<u8> = match r.get(off, 34)? {
        Some(h) => h.to_vec(),
        None => match r.get(off, 30)? {
            Some(h) => h.to_vec(),
            None => return Ok(None),
        },
    };
    if !plausible(Kind::Bmp, &h) {
        return Ok(None);
    }
    let Some((w, ht, bpp, comp)) = bmp_fields(&h) else {
        return Ok(None);
    };
    let (size, pix) = (le32(&h, 2), le32(&h, 10));
    let mut complete = false;
    if matches!(comp, 0 | 3 | 6) {
        let expected = pix + (w * bpp).div_ceil(32) * 4 * ht;
        if size < expected {
            return Ok(None);
        }
        complete = size <= expected + 4;
    }
    Ok(Some(sized(r, off, cap, size, complete, (Kind::Bmp, "bmp"))))
}

fn riff(r: &mut Reader, off: u64, cap: u64) -> Result<Option<Found>> {
    let Some(h) = r.array::<16>(off)? else {
        return Ok(None);
    };
    if !plausible(Kind::Wav, &h) {
        return Ok(None);
    }
    let form = [h[8], h[9], h[10], h[11]];
    let ext = match &form {
        b"WAVE" => "wav",
        b"AVI " => "avi",
        _ => "webp",
    };
    let size = le32(&h, 4) + 8;
    let end = off + size;
    let lim = limit(r, off, cap);
    let mut p = off + 12;
    let mut ids: Vec<[u8; 4]> = vec![];
    let mut ok = true;
    while p < end {
        if p + 8 > end || p + 8 > lim {
            ok = false;
            break;
        }
        let Some(c) = r.array::<8>(p)? else {
            ok = false;
            break;
        };
        let id = [c[0], c[1], c[2], c[3]];
        if !id.iter().all(|b| (0x20..=0x7E).contains(b)) {
            ok = false;
            break;
        }
        let n = le32(&c, 4);
        if ids.is_empty() && p + 8 + n > end {
            return Ok(None);
        }
        ids.push(id);
        p += 8 + n + (n & 1);
        if p == end + 1 && n & 1 == 1 {
            p = end;
        }
    }
    ok &= p == end;
    let pos = |t: &[u8; 4]| ids.iter().position(|x| x == t);
    ok &= match &form {
        b"WAVE" => matches!((pos(b"fmt "), pos(b"data")), (Some(f), Some(d)) if f < d),
        b"AVI " => ids.first() == Some(b"LIST"),
        _ => ids.first().is_some_and(|x| x.starts_with(b"VP8")),
    };
    Ok(Some(sized(r, off, cap, size, ok, (Kind::Wav, ext))))
}

const FTYP_MAX: u64 = 1024;
const MAX_BOXES: u32 = 200_000;

const BOXES: &[&[u8; 4]] = &[
    b"moov", b"mdat", b"free", b"skip", b"wide", b"uuid", b"moof", b"mfra", b"sidx", b"ssix",
    b"styp", b"meta", b"pnot", b"PICT", b"udta", b"prft", b"emsg", b"mpvd",
];
const HEIF: &[&[u8; 4]] = &[
    b"heic", b"heix", b"heim", b"heis", b"hevc", b"hevx", b"hevm", b"hevs", b"mif1", b"msf1",
];
const VIDEO: &[&[u8; 4]] = &[
    b"isom", b"iso2", b"iso3", b"iso4", b"iso5", b"iso6", b"iso7", b"iso8", b"iso9", b"mp41",
    b"mp42", b"avc1", b"mp71", b"MSNV", b"dash", b"mmp4", b"XAVC", b"f4v ", b"F4V ",
];
const OTHER: &[&[u8; 4]] = &[
    b"avif", b"avis", b"crx ", b"jp2 ", b"jpx ", b"jpm ", b"jxl ", b"mjp2",
];

fn brand_tag(b: &[u8]) -> Option<Tag> {
    let list = |l: &[&[u8; 4]], x: &[u8]| l.iter().any(|y| *y == x);
    let major = &b[..4];
    let mut compat = b[8..].as_chunks::<4>().0.iter();
    if list(OTHER, major) {
        return None;
    }
    if list(HEIF, major) {
        return match major {
            b"mif1" | b"msf1" if compat.any(|c| list(OTHER, c)) => None,
            b"mif1" | b"msf1" => Some((Kind::Heic, "heif")),
            _ => Some((Kind::Heic, "heic")),
        };
    }
    let ext = match major {
        b"qt  " => "mov",
        b"M4A " | b"M4B " | b"M4P " => "m4a",
        _ if major.starts_with(b"M4V") => "m4v",
        _ if major.starts_with(b"3g2") => "3g2",
        _ if major.starts_with(b"3gp") || major.starts_with(b"3gr") => "3gp",
        _ if list(VIDEO, major) || compat.any(|c| list(VIDEO, c)) => "mp4",
        _ => return None,
    };
    Some((Kind::Mp4, ext))
}

pub fn brand_kind(r: &mut Reader) -> Result<Option<Kind>> {
    let n = r.array::<4>(0)?.map_or(0, |h| be32(&h, 0));
    if !(16..=FTYP_MAX).contains(&n) {
        return Ok(None);
    }
    let brands = r.get(8, n as usize - 8)?;
    Ok(brands.and_then(brand_tag).map(|t| t.0))
}

#[derive(Debug, Clone, Copy)]
struct Atom {
    ty: [u8; 4],
    body: u64,
    // None: up to the end of the file
    end: Option<u64>,
}

fn atom(r: &mut Reader, p: u64, lim: u64) -> Result<Option<Atom>> {
    if p.saturating_add(8) > lim {
        return Ok(None);
    }
    let Some(h) = r.array::<8>(p)? else {
        return Ok(None);
    };
    let ty = [h[4], h[5], h[6], h[7]];
    let (body, end) = match be32(&h, 0) {
        0 => (p + 8, None),
        1 => {
            let Some(l) = r.array::<8>(p + 8)?.map(|b| be64(&b, 0)) else {
                return Ok(None);
            };
            match p.checked_add(l) {
                Some(e) if l >= 16 => (p + 16, Some(e)),
                _ => return Ok(None),
            }
        }
        n if n >= 8 => (p + 8, Some(p + n)),
        _ => return Ok(None),
    };
    Ok(Some(Atom { ty, body, end }))
}

// calls f for every child; false when the children do not fill the box exactly
fn children(
    r: &mut Reader,
    from: u64,
    to: u64,
    f: &mut dyn FnMut(&mut Reader, &Atom, u64) -> Result<bool>,
) -> Result<bool> {
    let mut p = from;
    let mut n = 0;
    while p < to {
        n += 1;
        let Some(a) = atom(r, p, to)?.filter(|_| n <= MAX_BOXES) else {
            return Ok(false);
        };
        let Some(end) = a.end.filter(|e| *e <= to) else {
            return Ok(false);
        };
        if !f(r, &a, end)? {
            return Ok(false);
        }
        p = end;
    }
    Ok(true)
}

struct Media<'a> {
    off: u64,
    ranges: &'a [(u64, u64)],
}

impl Media<'_> {
    fn holds(&self, at: u64, len: u64) -> bool {
        let Some(a) = self.off.checked_add(at) else {
            return false;
        };
        let i = self.ranges.partition_point(|(s, _)| *s <= a);
        i > 0
            && a.checked_add(len)
                .is_some_and(|e| e <= self.ranges[i - 1].1)
    }
}

fn track_ok(r: &mut Reader, a: &Atom, end: u64, m: &Media, tables: &mut u32) -> Result<bool> {
    match &a.ty {
        b"trak" | b"mdia" | b"minf" | b"stbl" => {
            children(r, a.body, end, &mut |r, c, e| track_ok(r, c, e, m, tables))
        }
        b"stco" | b"co64" => {
            let w = if &a.ty == b"stco" { 4u64 } else { 8 };
            let Some(n) = r.array::<8>(a.body)?.map(|h| be32(&h, 4)) else {
                return Ok(false);
            };
            if a.body + 8 + n * w != end {
                return Ok(false);
            }
            *tables += 1;
            for i in 0..n {
                let at = a.body + 8 + i * w;
                let x = if w == 4 {
                    r.array::<4>(at)?.map(|b| be32(&b, 0))
                } else {
                    r.array::<8>(at)?.map(|b| be64(&b, 0))
                };
                if !x.is_some_and(|x| m.holds(x, 1)) {
                    return Ok(false);
                }
            }
            Ok(true)
        }
        _ => Ok(true),
    }
}

fn moov_ok(r: &mut Reader, (from, to): (u64, u64), m: &Media) -> Result<bool> {
    let (mut head, mut tracks, mut tables) = (0, 0, 0);
    let ok = children(r, from, to, &mut |r, a, e| {
        head += u32::from(&a.ty == b"mvhd");
        tracks += u32::from(&a.ty == b"trak");
        if &a.ty == b"trak" {
            track_ok(r, a, e, m, &mut tables)
        } else {
            Ok(true)
        }
    })?;
    Ok(ok && head == 1 && tracks > 0 && tables >= tracks)
}

fn iloc_ok(b: &[u8], m: &Media) -> Option<bool> {
    let mut p = 0usize;
    let mut num = |n: usize| -> Option<u64> {
        let v = b
            .get(p..p + n)?
            .iter()
            .fold(0u64, |a, x| a << 8 | *x as u64);
        p += n;
        Some(v)
    };
    let ver = num(4)? >> 24;
    let (sizes, more) = (num(1)?, num(1)?);
    let w = [
        sizes >> 4,
        sizes & 15,
        more >> 4,
        if ver > 0 { more & 15 } else { 0 },
    ]
    .map(|x| x as usize);
    if ver > 2 || w.iter().any(|x| !matches!(x, 0 | 4 | 8)) {
        return None;
    }
    let id = if ver == 2 { 4 } else { 2 };
    let items = num(id)?;
    let mut placed = 0;
    for _ in 0..items {
        num(id)?;
        let method = if ver > 0 { num(2)? & 15 } else { 0 };
        let external = num(2)? != 0;
        let base = num(w[2])?;
        for _ in 0..num(2)? {
            num(w[3])?;
            let (at, len) = (num(w[0])?, num(w[1])?);
            if method == 0 && !external {
                placed += 1;
                if !m.holds(base.checked_add(at)?, len.max(1)) {
                    return Some(false);
                }
            }
        }
    }
    Some(placed > 0)
}

fn meta_ok(r: &mut Reader, (from, to): (u64, u64), m: &Media) -> Result<bool> {
    let mut found = false;
    let ok = children(r, from + 4, to, &mut |r, a, e| {
        if &a.ty == b"iloc" {
            let b = r.get(a.body, (e - a.body).min(1 << 21) as usize)?;
            found = b.and_then(|b| iloc_ok(b, m)) == Some(true);
            return Ok(found);
        }
        Ok(true)
    })?;
    Ok(ok && found)
}

fn isobmff(r: &mut Reader, off: u64, cap: u64) -> Result<Option<Found>> {
    let lim = limit(r, off, cap);
    let Some(f) = atom(r, off, lim)? else {
        return Ok(None);
    };
    let Some(mut p) = f.end.filter(|e| *e <= lim && *e - off <= FTYP_MAX) else {
        return Ok(None);
    };
    if &f.ty != b"ftyp" || p < off + 16 {
        return Ok(None);
    }
    let Some(tag) = r.get(off + 8, (p - off - 8) as usize)?.and_then(brand_tag) else {
        return Ok(None);
    };
    let (mut moov, mut meta) = (vec![], vec![]);
    let mut media: Vec<(u64, u64)> = vec![];
    let mut boxes = 0;
    let mut tail = false;
    loop {
        boxes += 1;
        let a = atom(r, p, lim)?.filter(|a| BOXES.contains(&&a.ty) && boxes <= MAX_BOXES);
        let seen = !(moov.is_empty() && meta.is_empty() && media.is_empty());
        let Some(a) = a else {
            if !seen {
                return Ok(None);
            }
            if p + 8 > lim && lim < r.len {
                return Ok(Some(cut(r, off, cap, tag)));
            }
            break;
        };
        let core = matches!(&a.ty, b"moov" | b"meta" | b"mdat");
        let end = match a.end {
            Some(e) if e <= lim => e,
            Some(_) => return Ok((seen || core).then(|| cut(r, off, cap, tag))),
            None if &a.ty == b"mdat" => {
                tail = true;
                r.len
            }
            None => return Ok(seen.then(|| cut(r, off, cap, tag))),
        };
        match &a.ty {
            b"moov" => moov.push((a.body, end)),
            b"meta" => meta.push((a.body, end)),
            b"mdat" => media.push((a.body, end)),
            _ => {}
        }
        p = end;
        if tail {
            break;
        }
    }
    let m = Media {
        off,
        ranges: &media,
    };
    let mut ok = !media.is_empty() && moov.len() <= 1 && meta.len() <= 1;
    ok = ok
        && match (tag.0, moov.first(), meta.first()) {
            (Kind::Heic, _, Some(x)) => meta_ok(r, *x, &m)?,
            (_, Some(x), _) => moov_ok(r, *x, &m)?,
            _ => false,
        };
    if tail {
        return Ok(Some(Found {
            open: ok && r.len <= lim,
            ..cut(r, off, cap, tag)
        }));
    }
    if ok {
        return Ok(Some(done(off, p, End::LengthField, true, tag)));
    }
    Ok(Some(Found {
        skip: false,
        ..broken(off, p, tag)
    }))
}

struct Frame {
    len: u64,
    rate: u64,
    mpeg1: bool,
    mono: bool,
}

fn mp3_frame(h: &[u8; 4]) -> Option<Frame> {
    const V1: [u64; 15] = [
        0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320,
    ];
    const V2: [u64; 15] = [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160];
    let (ver, layer) = (h[1] >> 3 & 3, h[1] >> 1 & 3);
    let (br, sr) = ((h[2] >> 4) as usize, (h[2] >> 2 & 3) as usize);
    if h[0] != 0xFF || h[1] < 0xE0 || ver == 1 || layer != 1 || br == 0 || br == 15 || sr == 3 {
        return None;
    }
    if h[3] & 3 == 2 {
        return None;
    }
    let mpeg1 = ver == 3;
    let rate = [44_100, 48_000, 32_000][sr] / [4, 1, 2, 1][ver as usize];
    let (kbit, k) = if mpeg1 { (V1[br], 144) } else { (V2[br], 72) };
    Some(Frame {
        len: k * kbit * 1000 / rate + (h[2] >> 1 & 1) as u64,
        rate,
        mpeg1,
        mono: h[3] >> 6 == 3,
    })
}

fn mp3_frame_count(r: &mut Reader, p: u64, f: &Frame) -> Result<Option<u64>> {
    let side = match (f.mpeg1, f.mono) {
        (true, false) => 32,
        (true, true) | (false, false) => 17,
        (false, true) => 9,
    };
    if let Some(h) = r.array::<12>(p + 4 + side)? {
        if matches!(&h[..4], b"Xing" | b"Info") {
            return Ok((h[7] & 1 == 1).then(|| be32(&h, 8)));
        }
    }
    let v = r.array::<18>(p + 36)?;
    Ok(v.filter(|h| h[..4] == *b"VBRI").map(|h| be32(&h, 14)))
}

pub fn id3_len(h: &[u8]) -> u64 {
    let n = h[6..10].iter().fold(0u64, |a, b| a << 7 | *b as u64);
    10 + n + if h[5] & 0x10 != 0 { 10 } else { 0 }
}

fn mp3(r: &mut Reader, off: u64, cap: u64) -> Result<Option<Found>> {
    const E: Tag = (Kind::Mp3, "mp3");
    const MIN_FRAMES: u64 = 4;
    let lim = limit(r, off, cap);
    let Some(h) = r.array::<10>(off)?.filter(|h| plausible(Kind::Mp3, h)) else {
        return Ok(None);
    };
    let mut p = off + id3_len(&h);
    let start = p;
    let mut first: Option<Frame> = None;
    let mut n = 0u64;
    loop {
        let h = if p + 4 <= lim { r.array::<4>(p)? } else { None };
        let Some(f) = h.and_then(|h| mp3_frame(&h)) else {
            if p + 4 > lim && lim < r.len && n >= MIN_FRAMES {
                return Ok(Some(cut(r, off, cap, E)));
            }
            break;
        };
        if first
            .as_ref()
            .is_some_and(|x| x.rate != f.rate || x.mpeg1 != f.mpeg1)
        {
            break;
        }
        if p + f.len > lim {
            return Ok((n >= MIN_FRAMES).then(|| cut(r, off, cap, E)));
        }
        p += f.len;
        n += 1;
        first.get_or_insert(f);
    }
    let Some(f) = first.filter(|_| n >= MIN_FRAMES) else {
        return Ok(None);
    };
    let count = mp3_frame_count(r, start, &f)?;
    let mut trailer = false;
    if let Some(h) = r.array::<32>(p)? {
        let end = p + 32 + le32(&h, 12);
        if h[..8] == *b"APETAGEX" && end <= lim {
            p = end;
            trailer = true;
        }
    }
    if p + 128 <= lim && r.get(p, 3)? == Some(b"TAG") {
        p += 128;
        trailer = true;
    }
    Ok(Some(match count {
        Some(c) if c == n || c + 1 == n => {
            let end = if trailer {
                End::Footer
            } else {
                End::LengthField
            };
            done(off, p, end, true, E)
        }
        None if trailer => done(off, p, End::Footer, true, E),
        Some(_) => broken(off, p, E),
        None if p == r.len => Found {
            open: true,
            end: End::EndOfImage,
            ..broken(off, p, E)
        },
        None => broken(off, p, E),
    }))
}

pub fn image_size(k: Kind, r: &mut Reader) -> Result<Option<(u64, u64)>> {
    Ok(match k {
        Kind::Png => r.array::<24>(0)?.map(|h| (be32(&h, 16), be32(&h, 20))),
        Kind::Bmp => match r.get(0, 34)? {
            Some(h) => bmp_fields(h).map(|(w, h, _, _)| (w, h)),
            None => None,
        },
        Kind::Gif => {
            let Some(h) = r.array::<13>(0)? else {
                return Ok(None);
            };
            let (w, ht) = (le16(&h, 6), le16(&h, 8));
            let table = if h[10] & 0x80 != 0 {
                3u64 << ((h[10] & 7) + 1)
            } else {
                0
            };
            let mut p = 13 + table;
            while r.byte(p)? == Some(0x21) {
                match sub_blocks(r, p + 2, r.len)? {
                    Sub::End(q) => p = q,
                    Sub::Short => return Ok(None),
                }
            }
            r.array::<9>(p)?
                .filter(|d| d[0] == 0x2C)
                .map(|d| (w.max(le16(&d, 5)), ht.max(le16(&d, 7))))
        }
        Kind::Jpeg => {
            let mut p = 2u64;
            loop {
                let Some(h) = r.array::<9>(p)? else {
                    return Ok(None);
                };
                if h[0] != 0xFF {
                    return Ok(None);
                }
                match h[1] {
                    0xFF => p += 1,
                    0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF => {
                        return Ok(Some((be16(&h, 7), be16(&h, 5))));
                    }
                    m if jpeg_segment(m) && m != 0xDA && be16(&h, 2) >= 2 => p += 2 + be16(&h, 2),
                    _ => return Ok(None),
                }
            }
        }
        Kind::Wav => {
            let Some(h) = r.array::<30>(0)? else {
                return Ok(None);
            };
            if h[8..12] != *b"WEBP" {
                return Ok(None);
            }
            let le24 = |i: usize| le16(&h, i) | (h[i + 2] as u64) << 16;
            match &h[12..16] {
                b"VP8X" => Some((le24(24) + 1, le24(27) + 1)),
                b"VP8L" if h[20] == 0x2F => {
                    let b = le32(&h, 21);
                    Some(((b & 0x3FFF) + 1, (b >> 14 & 0x3FFF) + 1))
                }
                b"VP8 " if h[23..26] == [0x9D, 0x01, 0x2A] => {
                    Some((le16(&h, 26) & 0x3FFF, le16(&h, 28) & 0x3FFF))
                }
                _ => None,
            }
        }
        _ => None,
    })
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Movie {
    pub brand: String,
    pub duration_ms: Option<u64>,
    pub recorded: Option<i64>,
}

pub fn movie(r: &mut Reader) -> Result<Movie> {
    let mut m = Movie::default();
    if let Some(b) = r.array::<4>(8)? {
        m.brand = String::from_utf8_lossy(&b).trim().to_string();
    }
    let mut p = 0;
    for _ in 0..MAX_BOXES {
        let Some(a) = atom(r, p, r.len)? else {
            break;
        };
        if &a.ty == b"moov" {
            let end = a.end.unwrap_or(r.len).min(r.len);
            children(r, a.body, end, &mut |r, c, _| {
                if &c.ty != b"mvhd" {
                    return Ok(true);
                }
                if let Some(h) = r.array::<32>(c.body)? {
                    let (made, scale, dur) = if h[0] == 1 {
                        (be64(&h, 4), be32(&h, 20), be64(&h, 24))
                    } else {
                        (be32(&h, 4), be32(&h, 12), be32(&h, 16))
                    };
                    m.duration_ms = dur.checked_mul(1000).and_then(|d| d.checked_div(scale));
                    // seconds since 1904
                    m.recorded = i64::try_from(made)
                        .ok()
                        .map(|s| s - 2_082_844_800)
                        .filter(|s| (0..4_102_444_800).contains(s));
                }
                Ok(false)
            })?;
            break;
        }
        match a.end {
            Some(e) if e < r.len => p = e,
            _ => break,
        }
    }
    Ok(m)
}

// number of entries and the first names
pub fn zip_names(r: &mut Reader, max: usize) -> Result<Option<(u64, Vec<String>)>> {
    let mut at = r.len.saturating_sub(65_557);
    while let Some(e) = r.find(at, r.len, b"PK\x05\x06")? {
        at = e + 4;
        let Some(h) = r.array::<22>(e)? else {
            break;
        };
        let (n, size, cd) = (le16(&h, 10), le32(&h, 12), le32(&h, 16));
        let (n, mut q) = if cd + size == e {
            (n, cd)
        } else {
            match zip64_end(r, 0, e)? {
                Some((n, cd, _)) => (n, cd),
                None => continue,
            }
        };
        let mut names = vec![];
        for _ in 0..n.min(max as u64) {
            let Some(h) = r.array::<46>(q)?.filter(|h| h[..4] == *b"PK\x01\x02") else {
                break;
            };
            let len = le16(&h, 28);
            if let Some(b) = r.get(q + 46, len.min(200) as usize)? {
                names.push(
                    String::from_utf8_lossy(b)
                        .chars()
                        .map(|c| if c.is_control() { '_' } else { c })
                        .collect(),
                );
            }
            q += 46 + len + le16(&h, 30) + le16(&h, 32);
        }
        return Ok(Some((n, names)));
    }
    Ok(None)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sound {
    pub channels: u64,
    pub rate: u64,
    pub duration_ms: Option<u64>,
}

pub fn sound(k: Kind, r: &mut Reader) -> Result<Option<Sound>> {
    if k == Kind::Mp3 {
        let Some(h) = r.array::<10>(0)? else {
            return Ok(None);
        };
        let p = id3_len(&h);
        let Some(f) = r.array::<4>(p)?.and_then(|h| mp3_frame(&h)) else {
            return Ok(None);
        };
        let per = if f.mpeg1 { 1152 } else { 576 };
        return Ok(Some(Sound {
            channels: if f.mono { 1 } else { 2 },
            rate: f.rate,
            duration_ms: mp3_frame_count(r, p, &f)?.map(|n| n * per * 1000 / f.rate),
        }));
    }
    if r.get(8, 4)? != Some(b"WAVE") {
        return Ok(None);
    }
    let mut p = 12;
    let mut s: Option<(Sound, u64)> = None;
    for _ in 0..64 {
        let Some(h) = r.array::<8>(p)? else {
            break;
        };
        let n = le32(&h, 4);
        if h[..4] == *b"fmt " {
            if let Some(f) = r.array::<16>(p + 8)? {
                let sound = Sound {
                    channels: le16(&f, 2),
                    rate: le32(&f, 4),
                    duration_ms: None,
                };
                s = Some((sound, le32(&f, 8)));
            }
        }
        if h[..4] == *b"data" {
            if let Some((x, per_sec)) = &mut s {
                x.duration_ms = (n * 1000).checked_div(*per_sec);
            }
            break;
        }
        p += 8 + n + (n & 1);
    }
    Ok(s.map(|x| x.0))
}
