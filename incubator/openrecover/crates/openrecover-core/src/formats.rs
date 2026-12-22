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
}

impl Kind {
    pub const ALL: [Kind; 7] = [
        Kind::Jpeg,
        Kind::Png,
        Kind::Gif,
        Kind::Pdf,
        Kind::Zip,
        Kind::Bmp,
        Kind::Wav,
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
        }
    }

    pub fn parse(s: &str) -> Option<Kind> {
        let s = s.trim().to_ascii_lowercase();
        let s = match s.as_str() {
            "jpg" => "jpeg",
            "riff" => "wav",
            x => x,
        };
        Kind::ALL.into_iter().find(|k| k.id() == s)
    }

    pub fn default_cap(self) -> u64 {
        MIB * match self {
            Kind::Jpeg | Kind::Png => 64,
            Kind::Gif => 32,
            Kind::Pdf | Kind::Bmp => 128,
            Kind::Zip => 256,
            Kind::Wav => 512,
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
    pub len: u64,
    pub end: End,
    pub complete: bool,
    pub skip: bool,
    pub ext: &'static str,
}

pub const SIGNATURES: &[(Kind, &[u8])] = &[
    (Kind::Jpeg, b"\xFF\xD8\xFF"),
    (Kind::Png, b"\x89PNG\r\n\x1a\n"),
    (Kind::Gif, b"GIF87a"),
    (Kind::Gif, b"GIF89a"),
    (Kind::Pdf, b"%PDF-"),
    (Kind::Zip, b"PK\x03\x04"),
    (Kind::Bmp, b"BM"),
    (Kind::Wav, b"RIFF"),
];

pub const LOOKAHEAD: usize = 64;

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
    }
}

fn limit(r: &Reader, off: u64, cap: u64) -> u64 {
    off.saturating_add(cap).min(r.len)
}

fn cut(r: &Reader, off: u64, cap: u64, ext: &'static str) -> Found {
    let (len, end) = if off.saturating_add(cap) >= r.len {
        (r.len - off, End::EndOfImage)
    } else {
        (cap, End::MaxSize)
    };
    Found {
        len,
        end,
        complete: false,
        skip: false,
        ext,
    }
}

fn broken(off: u64, at: u64, ext: &'static str) -> Found {
    Found {
        len: at - off,
        end: End::InvalidData,
        complete: false,
        skip: true,
        ext,
    }
}

fn done(off: u64, end_at: u64, end: End, complete: bool, ext: &'static str) -> Found {
    Found {
        len: end_at - off,
        end,
        complete,
        skip: complete,
        ext,
    }
}

pub fn carve(k: Kind, r: &mut Reader, off: u64, cap: u64) -> Result<Option<Found>> {
    match k {
        Kind::Jpeg => jpeg(r, off, cap),
        Kind::Png => png(r, off, cap),
        Kind::Gif => gif(r, off, cap),
        Kind::Pdf => pdf(r, off, cap),
        Kind::Zip => zip(r, off, cap),
        Kind::Bmp => bmp(r, off, cap),
        Kind::Wav => riff(r, off, cap),
    }
}

fn jpeg(r: &mut Reader, off: u64, cap: u64) -> Result<Option<Found>> {
    const E: &str = "jpg";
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
    const E: &str = "png";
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
    const E: &str = "gif";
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
    const E: &str = "pdf";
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
                len: n - off,
                end: End::NextHeader,
                complete: false,
                skip: false,
                ext: E,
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

fn zip(r: &mut Reader, off: u64, cap: u64) -> Result<Option<Found>> {
    const E: &str = "zip";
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
        if cd_off == 0xFFFF_FFFF || cd_size == 0xFFFF_FFFF || n == 0xFFFF {
            continue;
        }
        if off + cd_off + cd_size != e {
            continue;
        }
        let end = e + 22 + clen;
        if end > lim {
            return Ok(Some(cut(r, off, cap, E)));
        }
        let ok = central_ok(r, off, off + cd_off, n, e)?;
        return Ok(Some(done(off, end, End::Footer, ok, E)));
    }
    let mut p = off;
    let mut entries = 0u32;
    loop {
        let Some(h) = (p + 30 <= lim).then_some(()).and(r.array::<30>(p)?) else {
            return Ok(Some(cut(r, off, cap, E)));
        };
        if h[..4] != *b"PK\x03\x04" {
            return Ok(Some(if entries == 0 {
                cut(r, off, cap, E)
            } else {
                broken(off, p, E)
            }));
        }
        if le16(&h, 6) & 8 != 0 {
            return Ok(Some(cut(r, off, cap, E)));
        }
        let next = p + 30 + le16(&h, 26) + le16(&h, 28) + le32(&h, 18);
        if next > lim {
            return Ok(Some(cut(r, off, cap, E)));
        }
        p = next;
        entries += 1;
    }
}

fn central_ok(r: &mut Reader, off: u64, cd: u64, n: u64, eocd: u64) -> Result<bool> {
    let mut q = cd;
    for _ in 0..n {
        if q + 46 > eocd {
            return Ok(false);
        }
        let Some(h) = r.array::<46>(q)? else {
            return Ok(false);
        };
        if h[..4] != *b"PK\x01\x02" {
            return Ok(false);
        }
        let (nlen, xlen, clen, lho) = (le16(&h, 28), le16(&h, 30), le16(&h, 32), le32(&h, 42));
        let Some(name) = r.get(q + 46, nlen as usize)?.map(<[u8]>::to_vec) else {
            return Ok(false);
        };
        let l = off + lho;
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
    Ok(q == eocd)
}

fn sized(r: &Reader, off: u64, cap: u64, size: u64, complete: bool, ext: &'static str) -> Found {
    if off + size > r.len {
        Found {
            len: r.len - off,
            end: End::EndOfImage,
            complete: false,
            skip: false,
            ext,
        }
    } else if size > cap {
        Found {
            len: cap,
            end: End::MaxSize,
            complete: false,
            skip: false,
            ext,
        }
    } else {
        done(off, off + size, End::LengthField, complete, ext)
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
    Ok(Some(sized(r, off, cap, size, complete, "bmp")))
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
    Ok(Some(sized(r, off, cap, size, ok, ext)))
}
