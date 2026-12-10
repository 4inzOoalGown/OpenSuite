use crate::{Error, Result};
use image::{DynamicImage, GrayImage, ImageFormat, Luma, Rgb, RgbImage};
use lopdf::{Dictionary, Document, Object, ObjectId};
use serde::Serialize;
use std::io::Cursor;
use std::path::Path;

pub const MAX_FILE_BYTES: u64 = 512 * 1024 * 1024;
pub const MAX_PIXELS: u64 = 120_000_000;
const MAX_STREAM: usize = 512 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Png,
    Jpeg,
    Tiff,
    Pdf,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Png => "png",
            Kind::Jpeg => "jpeg",
            Kind::Tiff => "tiff",
            Kind::Pdf => "pdf",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PageInfo {
    pub width: u32,
    pub height: u32,
    pub dpi: Option<f32>,
    pub unsupported: Option<String>,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SourceInfo {
    pub kind: Kind,
    pub pages: Vec<PageInfo>,
}

pub struct Page {
    pub image: DynamicImage,
    pub dpi: Option<f32>,
}

pub fn sniff(b: &[u8]) -> Option<Kind> {
    if b.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some(Kind::Png)
    } else if b.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some(Kind::Jpeg)
    } else if b.starts_with(b"II*\0") || b.starts_with(b"MM\0*") {
        Some(Kind::Tiff)
    } else if b.len() >= 5 && b[..b.len().min(1024)].windows(5).any(|w| w == b"%PDF-") {
        Some(Kind::Pdf)
    } else {
        None
    }
}

pub fn read_source(path: &Path) -> Result<(Kind, Vec<u8>)> {
    let meta = std::fs::metadata(path).map_err(|e| Error::io(path, &e))?;
    if !meta.is_file() {
        return Err(
            Error::new("not_a_file", format!("not a file: {}", path.display()))
                .with("path", path.display().to_string()),
        );
    }
    if meta.len() > MAX_FILE_BYTES {
        return Err(Error::new(
            "too_large",
            format!(
                "{} is larger than {} MiB",
                path.display(),
                MAX_FILE_BYTES >> 20
            ),
        )
        .with("path", path.display().to_string())
        .with("max", MAX_FILE_BYTES >> 20));
    }
    let bytes = std::fs::read(path).map_err(|e| Error::io(path, &e))?;
    let kind = sniff(&bytes).ok_or_else(|| {
        Error::new(
            "unsupported_format",
            format!("{}: not a PNG, JPEG, TIFF or PDF file", path.display()),
        )
        .with("path", path.display().to_string())
    })?;
    Ok((kind, bytes))
}

fn bad(kind: &str, e: impl std::fmt::Display) -> Error {
    Error::new("decode_failed", format!("{kind}: {e}")).with("detail", e.to_string())
}

fn check_pixels(w: u32, h: u32) -> Result<()> {
    if w == 0 || h == 0 || u64::from(w) * u64::from(h) > MAX_PIXELS {
        return Err(Error::new(
            "image_too_large",
            format!("page of {w}×{h} pixels is empty or larger than {MAX_PIXELS} pixels"),
        )
        .with("width", w)
        .with("height", h));
    }
    Ok(())
}

pub fn png_dpi(b: &[u8]) -> Option<f32> {
    let mut i = 8;
    while i + 8 <= b.len() {
        let len = u32::from_be_bytes(b[i..i + 4].try_into().ok()?) as usize;
        let ty = &b[i + 4..i + 8];
        if ty == b"pHYs" && i + 8 + 9 <= b.len() {
            let d = &b[i + 8..i + 17];
            let x = u32::from_be_bytes(d[0..4].try_into().ok()?);
            return (d[8] == 1 && x > 0).then_some(x as f32 * 0.0254);
        }
        if ty == b"IDAT" || ty == b"IEND" {
            return None;
        }
        i += 12 + len;
    }
    None
}

pub fn jpeg_dpi(b: &[u8]) -> Option<f32> {
    let i = b.windows(5).take(64).position(|w| w == b"JFIF\0")?;
    let d = b.get(i + 5..i + 12)?;
    let x = u16::from_be_bytes([d[3], d[4]]) as f32;
    match d[2] {
        1 if x > 1.0 => Some(x),
        2 if x > 1.0 => Some(x * 2.54),
        _ => None,
    }
}

fn plausible(d: Option<f32>) -> Option<f32> {
    d.filter(|d| (50.0..=2400.0).contains(d))
        .map(|d| (d * 10.0).round() / 10.0)
}

fn decode_raster(b: &[u8], fmt: ImageFormat) -> Result<DynamicImage> {
    let mut r = image::ImageReader::with_format(Cursor::new(b), fmt);
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(MAX_PIXELS * 4 + 64 * 1024 * 1024);
    r.limits(limits);
    let (w, h) = r.into_dimensions().map_err(|e| bad(fmt_name(fmt), e))?;
    check_pixels(w, h)?;
    let mut r = image::ImageReader::with_format(Cursor::new(b), fmt);
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(MAX_PIXELS * 4 + 64 * 1024 * 1024);
    r.limits(limits);
    r.decode().map_err(|e| bad(fmt_name(fmt), e))
}

fn fmt_name(f: ImageFormat) -> &'static str {
    match f {
        ImageFormat::Png => "PNG",
        ImageFormat::Jpeg => "JPEG",
        _ => "image",
    }
}

pub fn probe(kind: Kind, b: &[u8]) -> Result<SourceInfo> {
    let pages = match kind {
        Kind::Png | Kind::Jpeg => {
            let fmt = if kind == Kind::Png {
                ImageFormat::Png
            } else {
                ImageFormat::Jpeg
            };
            let (w, h) = image::ImageReader::with_format(Cursor::new(b), fmt)
                .into_dimensions()
                .map_err(|e| bad(fmt_name(fmt), e))?;
            check_pixels(w, h)?;
            let dpi = plausible(if kind == Kind::Png {
                png_dpi(b)
            } else {
                jpeg_dpi(b)
            });
            vec![PageInfo {
                width: w,
                height: h,
                dpi,
                unsupported: None,
                notes: vec![],
            }]
        }
        Kind::Tiff => tiff_probe(b)?,
        Kind::Pdf => pdf_probe(b)?,
    };
    if pages.is_empty() {
        return Err(Error::new("no_pages", "the file has no pages"));
    }
    Ok(SourceInfo { kind, pages })
}

pub fn load(kind: Kind, b: &[u8], index: usize) -> Result<Page> {
    match kind {
        Kind::Png | Kind::Jpeg => {
            if index != 0 {
                return Err(Error::not_found("page", index + 1));
            }
            let fmt = if kind == Kind::Png {
                ImageFormat::Png
            } else {
                ImageFormat::Jpeg
            };
            let dpi = plausible(if kind == Kind::Png {
                png_dpi(b)
            } else {
                jpeg_dpi(b)
            });
            Ok(Page {
                image: decode_raster(b, fmt)?,
                dpi,
            })
        }
        Kind::Tiff => tiff_load(b, index),
        Kind::Pdf => pdf_load(b, index),
    }
}

fn tiff_decoder(b: &[u8]) -> Result<tiff::decoder::Decoder<Cursor<&[u8]>>> {
    let mut limits = tiff::decoder::Limits::default();
    limits.decoding_buffer_size = (MAX_PIXELS * 4) as usize;
    limits.intermediate_buffer_size = (MAX_PIXELS * 4) as usize;
    tiff::decoder::Decoder::new(Cursor::new(b))
        .map(|d| d.with_limits(limits))
        .map_err(|e| bad("TIFF", e))
}

fn tiff_dpi(d: &mut tiff::decoder::Decoder<Cursor<&[u8]>>) -> Option<f32> {
    use tiff::decoder::ifd::Value;
    use tiff::tags::Tag;
    let x = match d.get_tag(Tag::XResolution).ok()? {
        Value::Rational(n, q) if q != 0 => n as f64 / q as f64,
        Value::SRational(n, q) if q != 0 => n as f64 / q as f64,
        v => v.into_f64().ok()?,
    };
    let unit = d.get_tag_u32(Tag::ResolutionUnit).unwrap_or(2);
    plausible(match unit {
        2 => Some(x as f32),
        3 => Some(x as f32 * 2.54),
        _ => None,
    })
}

fn tiff_probe(b: &[u8]) -> Result<Vec<PageInfo>> {
    let mut d = tiff_decoder(b)?;
    let mut out = Vec::new();
    loop {
        let (w, h) = d.dimensions().map_err(|e| bad("TIFF", e))?;
        let dpi = tiff_dpi(&mut d);
        let unsupported = match d.colortype() {
            Ok(c) if tiff_color_ok(c) => None,
            Ok(c) => Some(format!("TIFF colour type {c:?} is not supported")),
            Err(e) => Some(e.to_string()),
        };
        out.push(PageInfo {
            width: w,
            height: h,
            dpi,
            unsupported,
            notes: vec![],
        });
        if !d.more_images() || out.len() >= 2000 {
            break;
        }
        d.next_image().map_err(|e| bad("TIFF", e))?;
    }
    Ok(out)
}

fn tiff_color_ok(c: tiff::ColorType) -> bool {
    use tiff::ColorType::*;
    matches!(
        c,
        Gray(1) | Gray(8) | Gray(16) | RGB(8) | RGB(16) | RGBA(8) | RGBA(16) | GrayA(8) | CMYK(8)
    )
}

fn tiff_load(b: &[u8], index: usize) -> Result<Page> {
    let mut d = tiff_decoder(b)?;
    for _ in 0..index {
        if !d.more_images() {
            return Err(Error::not_found("page", index + 1));
        }
        d.next_image().map_err(|e| bad("TIFF", e))?;
    }
    let (w, h) = d.dimensions().map_err(|e| bad("TIFF", e))?;
    check_pixels(w, h)?;
    let dpi = tiff_dpi(&mut d);
    let ct = d.colortype().map_err(|e| bad("TIFF", e))?;
    let res = d.read_image().map_err(|e| bad("TIFF", e))?;
    Ok(Page {
        image: tiff_to_image(w, h, ct, res)?,
        dpi,
    })
}

fn tiff_to_image(
    w: u32,
    h: u32,
    ct: tiff::ColorType,
    res: tiff::decoder::DecodingResult,
) -> Result<DynamicImage> {
    use tiff::decoder::DecodingResult as R;
    use tiff::ColorType::*;
    let n = (w * h) as usize;
    let short = || Error::new("decode_failed", "TIFF: not enough image data");
    let img = match (ct, res) {
        (Gray(1), R::U8(v)) => DynamicImage::ImageLuma8(unpack_bits(&v, w, h).ok_or_else(short)?),
        (Gray(8), R::U8(v)) if v.len() >= n => {
            DynamicImage::ImageLuma8(GrayImage::from_raw(w, h, v[..n].to_vec()).ok_or_else(short)?)
        }
        (Gray(16), R::U16(v)) if v.len() >= n => DynamicImage::ImageLuma8(
            GrayImage::from_raw(w, h, v[..n].iter().map(|x| (x >> 8) as u8).collect())
                .ok_or_else(short)?,
        ),
        (GrayA(8), R::U8(v)) if v.len() >= 2 * n => DynamicImage::ImageLuma8(
            GrayImage::from_raw(
                w,
                h,
                v.chunks(2).take(n).map(|p| flatten(p[0], p[1])).collect(),
            )
            .ok_or_else(short)?,
        ),
        (RGB(8), R::U8(v)) if v.len() >= 3 * n => DynamicImage::ImageRgb8(
            RgbImage::from_raw(w, h, v[..3 * n].to_vec()).ok_or_else(short)?,
        ),
        (RGB(16), R::U16(v)) if v.len() >= 3 * n => DynamicImage::ImageRgb8(
            RgbImage::from_raw(w, h, v[..3 * n].iter().map(|x| (x >> 8) as u8).collect())
                .ok_or_else(short)?,
        ),
        (RGBA(8), R::U8(v)) if v.len() >= 4 * n => DynamicImage::ImageRgb8(
            RgbImage::from_raw(
                w,
                h,
                v.chunks(4)
                    .take(n)
                    .flat_map(|p| {
                        [
                            flatten(p[0], p[3]),
                            flatten(p[1], p[3]),
                            flatten(p[2], p[3]),
                        ]
                    })
                    .collect(),
            )
            .ok_or_else(short)?,
        ),
        (RGBA(16), R::U16(v)) if v.len() >= 4 * n => DynamicImage::ImageRgb8(
            RgbImage::from_raw(
                w,
                h,
                v.chunks(4)
                    .take(n)
                    .flat_map(|p| {
                        let a = (p[3] >> 8) as u8;
                        [
                            flatten((p[0] >> 8) as u8, a),
                            flatten((p[1] >> 8) as u8, a),
                            flatten((p[2] >> 8) as u8, a),
                        ]
                    })
                    .collect(),
            )
            .ok_or_else(short)?,
        ),
        (CMYK(8), R::U8(v)) if v.len() >= 4 * n => DynamicImage::ImageRgb8(
            RgbImage::from_raw(w, h, cmyk_to_rgb(&v[..4 * n])).ok_or_else(short)?,
        ),
        (c, _) => {
            return Err(Error::new(
                "unsupported_page",
                format!("TIFF colour type {c:?} is not supported"),
            )
            .with("detail", format!("{c:?}")))
        }
    };
    Ok(img)
}

fn flatten(v: u8, a: u8) -> u8 {
    ((v as u32 * a as u32 + 255 * (255 - a as u32)) / 255) as u8
}

fn cmyk_to_rgb(v: &[u8]) -> Vec<u8> {
    v.chunks(4)
        .flat_map(|p| {
            let k = 255 - p[3] as u32;
            [p[0], p[1], p[2]].map(|c| ((255 - c as u32) * k / 255) as u8)
        })
        .collect()
}

fn unpack_bits(v: &[u8], w: u32, h: u32) -> Option<GrayImage> {
    let stride = w.div_ceil(8) as usize;
    if v.len() < stride * h as usize {
        return None;
    }
    let mut img = GrayImage::new(w, h);
    for y in 0..h as usize {
        let row = &v[y * stride..(y + 1) * stride];
        for x in 0..w as usize {
            let bit = (row[x / 8] >> (7 - (x % 8))) & 1;
            img.put_pixel(x as u32, y as u32, Luma([if bit == 1 { 255 } else { 0 }]));
        }
    }
    Some(img)
}

fn load_pdf(b: &[u8]) -> Result<Document> {
    let mut doc = Document::load_mem(b).map_err(|e| bad("PDF", e))?;
    if doc.is_encrypted() && doc.decrypt("").is_err() {
        return Err(Error::new("pdf_encrypted", "the PDF is password protected"));
    }
    Ok(doc)
}

fn inherited<'a>(doc: &'a Document, page: ObjectId, key: &[u8]) -> Option<&'a Object> {
    let mut id = page;
    for _ in 0..32 {
        let d = doc.get_dictionary(id).ok()?;
        if let Ok(v) = d.get(key) {
            return doc.dereference(v).ok().map(|(_, o)| o);
        }
        id = d.get(b"Parent").ok()?.as_reference().ok()?;
    }
    None
}

fn num(o: &Object) -> Option<f32> {
    match o {
        Object::Integer(i) => Some(*i as f32),
        Object::Real(r) => Some(*r as f32),
        _ => None,
    }
}

struct PdfImage<'a> {
    stream: &'a lopdf::Stream,
    w: u32,
    h: u32,
}

fn page_images<'a>(doc: &'a Document, page: ObjectId) -> (Vec<PdfImage<'a>>, bool) {
    let mut out = Vec::new();
    let mut has_text = false;
    let mut stack: Vec<&Dictionary> = Vec::new();
    if let Ok((own, ids)) = doc.get_page_resources(page) {
        if let Some(d) = own {
            stack.push(d);
        }
        for id in ids {
            if let Ok(d) = doc.get_dictionary(id) {
                stack.push(d);
            }
        }
    }
    let mut depth = 0;
    while let Some(res) = stack.pop() {
        depth += 1;
        if depth > 64 {
            break;
        }
        if res.get(b"Font").is_ok() {
            has_text = true;
        }
        let Some(xo) = res
            .get(b"XObject")
            .ok()
            .and_then(|o| doc.dereference(o).ok())
            .and_then(|(_, o)| o.as_dict().ok())
        else {
            continue;
        };
        for (_, v) in xo.iter() {
            let Ok((_, Object::Stream(s))) = doc.dereference(v) else {
                continue;
            };
            match s.dict.get(b"Subtype").and_then(Object::as_name) {
                Ok(b"Image") => {
                    let g = |k: &[u8]| {
                        s.dict
                            .get(k)
                            .ok()
                            .and_then(|o| doc.dereference(o).ok())
                            .and_then(|(_, o)| num(o))
                    };
                    if let (Some(w), Some(h)) = (g(b"Width"), g(b"Height")) {
                        out.push(PdfImage {
                            stream: s,
                            w: w as u32,
                            h: h as u32,
                        });
                    }
                }
                Ok(b"Form") => {
                    if let Some(r) = s
                        .dict
                        .get(b"Resources")
                        .ok()
                        .and_then(|o| doc.dereference(o).ok())
                        .and_then(|(_, o)| o.as_dict().ok())
                    {
                        stack.push(r);
                    }
                }
                _ => {}
            }
        }
    }
    (out, has_text)
}

fn page_box(doc: &Document, page: ObjectId) -> Option<(f32, f32)> {
    let a = inherited(doc, page, b"MediaBox")?.as_array().ok()?;
    let v: Vec<f32> = a
        .iter()
        .filter_map(|o| doc.dereference(o).ok().and_then(|(_, o)| num(o)))
        .collect();
    (v.len() == 4).then(|| ((v[2] - v[0]).abs(), (v[3] - v[1]).abs()))
}

fn page_rotate(doc: &Document, page: ObjectId) -> u32 {
    inherited(doc, page, b"Rotate")
        .and_then(num)
        .map(|r| ((r as i32).rem_euclid(360) / 90) as u32)
        .unwrap_or(0)
}

fn pdf_page_info(doc: &Document, page: ObjectId) -> (PageInfo, Option<usize>) {
    let (imgs, has_text) = page_images(doc, page);
    let mut notes = Vec::new();
    if has_text {
        notes.push("pdf_has_text".to_string());
    }
    let Some((best, img)) = imgs
        .iter()
        .enumerate()
        .max_by_key(|(_, i)| u64::from(i.w) * u64::from(i.h))
    else {
        return (
            PageInfo {
                width: 0,
                height: 0,
                dpi: None,
                unsupported: Some("pdf_no_image".into()),
                notes,
            },
            None,
        );
    };
    if imgs.len() > 1 {
        notes.push(format!("pdf_many_images:{}", imgs.len()));
    }
    let rot = page_rotate(doc, page);
    let (w, h) = if rot % 2 == 1 {
        (img.h, img.w)
    } else {
        (img.w, img.h)
    };
    let dpi = page_box(doc, page).and_then(|(pw, ph)| {
        let (pw, ph) = if rot % 2 == 1 { (ph, pw) } else { (pw, ph) };
        plausible(Some(
            (w as f32 / (pw / 72.0) + h as f32 / (ph / 72.0)) / 2.0,
        ))
    });
    let unsupported = image_support(doc, img.stream).err();
    (
        PageInfo {
            width: w,
            height: h,
            dpi,
            unsupported,
            notes,
        },
        Some(best),
    )
}

fn filters(s: &lopdf::Stream) -> Vec<String> {
    s.filters()
        .map(|v| {
            v.iter()
                .map(|f| String::from_utf8_lossy(f).into_owned())
                .collect()
        })
        .unwrap_or_default()
}

fn image_support(doc: &Document, s: &lopdf::Stream) -> std::result::Result<(), String> {
    let f = filters(s);
    let last = f.last().map(String::as_str).unwrap_or("");
    match last {
        "JBIG2Decode" => return Err("pdf_filter:JBIG2Decode".into()),
        "JPXDecode" => return Err("pdf_filter:JPXDecode".into()),
        "CCITTFaxDecode" => {
            let k = decode_parm(doc, s, b"K").unwrap_or(0.0);
            if k >= 0.0 {
                return Err("pdf_filter:CCITTFaxDecode (Group 3)".into());
            }
        }
        "" | "FlateDecode" | "LZWDecode" | "DCTDecode" | "RunLengthDecode" => {}
        other => return Err(format!("pdf_filter:{other}")),
    }
    Ok(())
}

fn decode_parm(doc: &Document, s: &lopdf::Stream, key: &[u8]) -> Option<f32> {
    let p = s
        .dict
        .get(b"DecodeParms")
        .ok()
        .and_then(|o| doc.dereference(o).ok())?
        .1;
    let d = match p {
        Object::Dictionary(d) => d,
        Object::Array(a) => a
            .iter()
            .rev()
            .find_map(|o| doc.dereference(o).ok().and_then(|(_, o)| o.as_dict().ok()))?,
        _ => return None,
    };
    match d.get(key).ok()? {
        Object::Boolean(b) => Some(if *b { 1.0 } else { 0.0 }),
        o => num(o),
    }
}

fn pdf_probe(b: &[u8]) -> Result<Vec<PageInfo>> {
    let doc = load_pdf(b)?;
    Ok(doc
        .get_pages()
        .values()
        .map(|&id| pdf_page_info(&doc, id).0)
        .collect())
}

fn pdf_load(b: &[u8], index: usize) -> Result<Page> {
    let doc = load_pdf(b)?;
    let id = *doc
        .get_pages()
        .values()
        .nth(index)
        .ok_or_else(|| Error::not_found("page", index + 1))?;
    let (info, best) = pdf_page_info(&doc, id);
    if let Some(u) = info.unsupported {
        return Err(
            Error::new("unsupported_page", format!("page {}: {u}", index + 1))
                .with("detail", u)
                .with("page", index + 1),
        );
    }
    let (imgs, _) = page_images(&doc, id);
    let img = &imgs[best.unwrap_or(0)];
    check_pixels(img.w, img.h)?;
    let mut image = decode_pdf_image(&doc, img).map_err(|e| e.with("page", index + 1))?;
    image = match page_rotate(&doc, id) {
        1 => image.rotate90(),
        2 => image.rotate180(),
        3 => image.rotate270(),
        _ => image,
    };
    Ok(Page {
        image,
        dpi: info.dpi,
    })
}

fn color_space(
    doc: &Document,
    s: &lopdf::Stream,
) -> (String, usize, Option<Vec<u8>>, Option<String>) {
    let Some((_, cs)) = s
        .dict
        .get(b"ColorSpace")
        .ok()
        .and_then(|o| doc.dereference(o).ok())
    else {
        return ("DeviceGray".into(), 1, None, None);
    };
    fn base(doc: &Document, o: &Object) -> (String, usize) {
        match o {
            Object::Name(n) => {
                let n = String::from_utf8_lossy(n).into_owned();
                let c = match n.as_str() {
                    "DeviceRGB" | "CalRGB" => 3,
                    "DeviceCMYK" => 4,
                    _ => 1,
                };
                (n, c)
            }
            Object::Array(a) => {
                let kind = a
                    .first()
                    .and_then(|o| o.as_name().ok())
                    .map(|n| String::from_utf8_lossy(n).into_owned())
                    .unwrap_or_default();
                match kind.as_str() {
                    "ICCBased" => {
                        let n = a
                            .get(1)
                            .and_then(|o| doc.dereference(o).ok())
                            .and_then(|(_, o)| o.as_stream().ok())
                            .and_then(|s| s.dict.get(b"N").ok().and_then(num))
                            .unwrap_or(3.0) as usize;
                        (
                            match n {
                                1 => "DeviceGray",
                                4 => "DeviceCMYK",
                                _ => "DeviceRGB",
                            }
                            .into(),
                            n,
                        )
                    }
                    "CalRGB" | "Lab" => ("DeviceRGB".into(), 3),
                    "CalGray" => ("DeviceGray".into(), 1),
                    other => (other.to_string(), 0),
                }
            }
            _ => ("?".into(), 0),
        }
    }
    if let Object::Array(a) = cs {
        if a.first().and_then(|o| o.as_name().ok()) == Some(b"Indexed".as_slice()) {
            let (bn, bc) = a
                .get(1)
                .and_then(|o| doc.dereference(o).ok())
                .map(|(_, o)| base(doc, o))
                .unwrap_or(("?".into(), 0));
            let lut = a
                .get(3)
                .and_then(|o| doc.dereference(o).ok())
                .and_then(|(_, o)| match o {
                    Object::String(s, _) => Some(s.clone()),
                    Object::Stream(s) => s.decompressed_content_with_limit(1 << 20).ok(),
                    _ => None,
                });
            return ("Indexed".into(), 1, lut, Some(format!("{bn}:{bc}")));
        }
    }
    let (n, c) = base(doc, cs);
    (n, c, None, None)
}

fn decode_pdf_image(doc: &Document, img: &PdfImage) -> Result<DynamicImage> {
    let s = img.stream;
    let f = filters(s);
    let fail = |m: String| Error::new("unsupported_page", m.clone()).with("detail", m);
    let (w, h) = (img.w, img.h);
    let decode_inverted = s
        .dict
        .get(b"Decode")
        .ok()
        .and_then(|o| o.as_array().ok())
        .and_then(|a| a.first().and_then(num))
        .map(|v| v >= 1.0)
        .unwrap_or(false);
    let mask = matches!(s.dict.get(b"ImageMask"), Ok(Object::Boolean(true)));
    match f.last().map(String::as_str) {
        Some("DCTDecode") => {
            let data = if f.len() == 1 {
                s.content.clone()
            } else {
                let mut inner = s.clone();
                inner.dict.set(
                    "Filter",
                    Object::Array(
                        f[..f.len() - 1]
                            .iter()
                            .map(|x| Object::Name(x.as_bytes().to_vec()))
                            .collect(),
                    ),
                );
                inner
                    .decompressed_content_with_limit(MAX_STREAM)
                    .map_err(|e| bad("PDF", e))?
            };
            let im = decode_raster(&data, ImageFormat::Jpeg)?;
            let (_, comps, _, _) = color_space(doc, s);
            return Ok(if comps == 4 || decode_inverted {
                invert(im)
            } else {
                im
            });
        }
        Some("CCITTFaxDecode") => {
            let cols = decode_parm(doc, s, b"Columns")
                .map(|c| c as u32)
                .unwrap_or(1728);
            let rows = decode_parm(doc, s, b"Rows")
                .map(|r| r as u32)
                .filter(|r| *r > 0)
                .unwrap_or(h);
            let black1 = decode_parm(doc, s, b"BlackIs1").unwrap_or(0.0) >= 1.0;
            let tif = g4_tiff(&s.content, cols, rows);
            let page = tiff_load(&tif, 0)?;
            let inv = black1 != decode_inverted;
            return Ok(if inv { invert(page.image) } else { page.image });
        }
        _ => {}
    }
    let raw = if f.is_empty() {
        s.content.clone()
    } else {
        s.decompressed_content_with_limit(MAX_STREAM)
            .map_err(|e| bad("PDF", e))?
    };
    let bpc = if mask {
        1
    } else {
        s.dict
            .get(b"BitsPerComponent")
            .ok()
            .and_then(num)
            .unwrap_or(8.0) as u32
    };
    let (cs, comps, lut, base) = if mask {
        ("DeviceGray".to_string(), 1, None, None)
    } else {
        color_space(doc, s)
    };
    if comps == 0 || !matches!(bpc, 1 | 2 | 4 | 8 | 16) {
        return Err(fail(format!("pdf_colorspace:{cs}/{bpc}")));
    }
    let stride = ((w as usize) * comps * bpc as usize).div_ceil(8);
    if raw.len() < stride * h as usize {
        return Err(
            Error::new("decode_failed", "PDF: image data is shorter than its size")
                .with("detail", "short data"),
        );
    }
    let sample = |row: &[u8], i: usize| -> u32 {
        match bpc {
            8 => row[i] as u32,
            16 => row[2 * i] as u32,
            b => {
                let bit = i * b as usize;
                let byte = row[bit / 8] as u32;
                let shift = 8 - b - (bit % 8) as u32;
                let v = (byte >> shift) & ((1 << b) - 1);
                if cs == "Indexed" {
                    v
                } else {
                    v * 255 / ((1 << b) - 1)
                }
            }
        }
    };
    let n = (w * h) as usize;
    if cs == "Indexed" {
        let lut = lut.ok_or_else(|| fail("pdf_colorspace:Indexed without palette".into()))?;
        let bc: usize = base
            .as_deref()
            .and_then(|b| b.rsplit(':').next())
            .and_then(|c| c.parse().ok())
            .unwrap_or(3);
        if bc != 1 && bc != 3 {
            return Err(fail(format!(
                "pdf_colorspace:Indexed/{}",
                base.unwrap_or_default()
            )));
        }
        let mut out = RgbImage::new(w, h);
        for y in 0..h as usize {
            let row = &raw[y * stride..(y + 1) * stride];
            for x in 0..w as usize {
                let i = sample(row, x) as usize * bc;
                let px = if bc == 1 {
                    let g = *lut.get(i).unwrap_or(&0);
                    [g, g, g]
                } else {
                    [
                        *lut.get(i).unwrap_or(&0),
                        *lut.get(i + 1).unwrap_or(&0),
                        *lut.get(i + 2).unwrap_or(&0),
                    ]
                };
                out.put_pixel(x as u32, y as u32, Rgb(px));
            }
        }
        return Ok(DynamicImage::ImageRgb8(out));
    }
    let mut buf = Vec::with_capacity(n * comps.min(3));
    for y in 0..h as usize {
        let row = &raw[y * stride..(y + 1) * stride];
        for x in 0..w as usize {
            let px: Vec<u8> = (0..comps)
                .map(|c| sample(row, x * comps + c) as u8)
                .collect();
            match comps {
                1 => buf.push(px[0]),
                3 => buf.extend_from_slice(&px),
                _ => buf.extend(cmyk_to_rgb(&[px[0], px[1], px[2], px[3]])),
            }
        }
    }
    let im = if comps == 1 {
        DynamicImage::ImageLuma8(GrayImage::from_raw(w, h, buf).ok_or_else(|| fail("size".into()))?)
    } else {
        DynamicImage::ImageRgb8(RgbImage::from_raw(w, h, buf).ok_or_else(|| fail("size".into()))?)
    };
    Ok(if decode_inverted { invert(im) } else { im })
}

fn invert(mut im: DynamicImage) -> DynamicImage {
    im.invert();
    im
}

fn g4_tiff(data: &[u8], w: u32, h: u32) -> Vec<u8> {
    let entries: [(u16, u16, u32); 9] = [
        (256, 4, w),
        (257, 4, h),
        (258, 3, 1),
        (259, 3, 4),
        (262, 3, 0),
        (273, 4, 0),
        (277, 3, 1),
        (278, 4, h),
        (279, 4, data.len() as u32),
    ];
    let ifd_len = 2 + entries.len() * 12 + 4;
    let data_off = 8 + ifd_len as u32;
    let mut t = Vec::with_capacity(data_off as usize + data.len());
    t.extend_from_slice(b"II*\0");
    t.extend_from_slice(&8u32.to_le_bytes());
    t.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    for (tag, ty, v) in entries {
        t.extend_from_slice(&tag.to_le_bytes());
        t.extend_from_slice(&ty.to_le_bytes());
        t.extend_from_slice(&1u32.to_le_bytes());
        let v = if tag == 273 { data_off } else { v };
        if ty == 3 {
            t.extend_from_slice(&(v as u16).to_le_bytes());
            t.extend_from_slice(&[0, 0]);
        } else {
            t.extend_from_slice(&v.to_le_bytes());
        }
    }
    t.extend_from_slice(&0u32.to_le_bytes());
    t.extend_from_slice(data);
    t
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sniffs_formats() {
        assert_eq!(sniff(b"\x89PNG\r\n\x1a\n...."), Some(Kind::Png));
        assert_eq!(sniff(&[0xFF, 0xD8, 0xFF, 0xE0]), Some(Kind::Jpeg));
        assert_eq!(sniff(b"II*\0...."), Some(Kind::Tiff));
        assert_eq!(sniff(b"MM\0*...."), Some(Kind::Tiff));
        assert_eq!(sniff(b"%PDF-1.7\n"), Some(Kind::Pdf));
        assert_eq!(sniff(b"GIF89a"), None);
        assert_eq!(sniff(b""), None);
    }

    #[test]
    fn png_and_jpeg_resolution() {
        let mut img = Vec::new();
        DynamicImage::ImageLuma8(GrayImage::new(4, 4))
            .write_to(&mut Cursor::new(&mut img), ImageFormat::Png)
            .unwrap();
        assert_eq!(png_dpi(&img), None);
        let mut with = img[..33].to_vec();
        let phys: [u8; 9] = [0, 0, 0x2e, 0x23, 0, 0, 0x2e, 0x23, 1];
        with.extend_from_slice(&9u32.to_be_bytes());
        with.extend_from_slice(b"pHYs");
        with.extend_from_slice(&phys);
        with.extend_from_slice(&[0, 0, 0, 0]);
        with.extend_from_slice(&img[33..]);
        assert_eq!(plausible(png_dpi(&with)), Some(300.0));
        let jfif = [
            0xFF, 0xD8, 0xFF, 0xE0, 0, 16, b'J', b'F', b'I', b'F', 0, 1, 1, 1, 0, 200, 0, 200, 0, 0,
        ];
        assert_eq!(jpeg_dpi(&jfif), Some(200.0));
    }

    #[test]
    fn multi_page_tiff_and_bilevel() {
        use tiff::encoder::{colortype, TiffEncoder};
        let mut buf = Cursor::new(Vec::new());
        {
            let mut enc = TiffEncoder::new(&mut buf).unwrap();
            let a: Vec<u8> = (0..64 * 32).map(|i| (i % 251) as u8).collect();
            enc.write_image::<colortype::Gray8>(64, 32, &a).unwrap();
            let b: Vec<u8> = vec![200; 16 * 8 * 3];
            enc.write_image::<colortype::RGB8>(16, 8, &b).unwrap();
        }
        let bytes = buf.into_inner();
        let info = probe(Kind::Tiff, &bytes).unwrap();
        assert_eq!(info.pages.len(), 2);
        assert_eq!((info.pages[1].width, info.pages[1].height), (16, 8));
        let p = load(Kind::Tiff, &bytes, 1).unwrap();
        assert_eq!(p.image.to_rgb8().get_pixel(3, 3).0, [200, 200, 200]);
        assert_eq!(
            load(Kind::Tiff, &bytes, 0)
                .unwrap()
                .image
                .to_luma8()
                .get_pixel(5, 0)
                .0,
            [5]
        );
        assert_eq!(load(Kind::Tiff, &bytes, 2).err().unwrap().code, "not_found");
        let g = unpack_bits(&[0b1010_0000, 0b0100_0000], 3, 2).unwrap();
        assert_eq!(g.as_raw(), &[255, 0, 255, 0, 255, 0]);
    }

    #[test]
    fn rejects_unknown_and_huge() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("x.gif");
        std::fs::write(&p, b"GIF89a....").unwrap();
        assert_eq!(read_source(&p).unwrap_err().code, "unsupported_format");
        assert_eq!(
            check_pixels(20000, 20000).unwrap_err().code,
            "image_too_large"
        );
        assert_eq!(read_source(dir.path()).unwrap_err().code, "not_a_file");
    }
}
