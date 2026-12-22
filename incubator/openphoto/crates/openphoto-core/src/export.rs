use crate::catalog::Photo;
use crate::color::icc_profile;
use crate::decode;
use crate::edit::{Edit, OutSpace};
use crate::img::Img;
use crate::import::Failed;
use crate::meta::{build_exif, ExifOut};
use crate::pipeline::{fit, output_dims, render, sharpen, to_rgb16, to_rgb8};
use crate::{xmp, Error, Result};
use image::{ExtendedColorType, ImageEncoder};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum Format {
    #[default]
    Jpeg,
    Png,
    Tiff,
}

impl Format {
    pub fn ext(self) -> &'static str {
        match self {
            Format::Jpeg => "jpg",
            Format::Png => "png",
            Format::Tiff => "tif",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Settings {
    pub dir: String,
    pub format: Format,
    pub quality: u8,
    pub bits: u8,
    pub space: OutSpace,
    pub resize: String,
    pub long_edge: u32,
    pub max_w: u32,
    pub max_h: u32,
    pub sharpen: String,
    pub metadata: String,
    pub strip_location: bool,
    pub template: String,
    pub start: u32,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            dir: String::new(),
            format: Format::Jpeg,
            quality: 90,
            bits: 8,
            space: OutSpace::Srgb,
            resize: "none".into(),
            long_edge: 2048,
            max_w: 1920,
            max_h: 1080,
            sharpen: "none".into(),
            metadata: "all".into(),
            strip_location: true,
            template: "{name}".into(),
            start: 1,
        }
    }
}

impl Settings {
    pub fn validate(&self) -> Result<()> {
        if !(1..=100).contains(&self.quality) {
            return Err(Error::invalid("quality", "quality must be 1 to 100"));
        }
        if self.bits != 8 && self.bits != 16 {
            return Err(Error::invalid("bits", "bits must be 8 or 16"));
        }
        if self.bits == 16 && self.format == Format::Jpeg {
            return Err(
                Error::new("jpeg_16_bit", "JPEG supports 8 bits per channel only")
                    .with("field", "bits"),
            );
        }
        if !["none", "long_edge", "fit"].contains(&self.resize.as_str()) {
            return Err(Error::invalid("resize", "unknown resize mode"));
        }
        if self.resize == "long_edge" && !(16..=65000).contains(&self.long_edge) {
            return Err(Error::invalid(
                "long_edge",
                "long edge must be 16 to 65000 pixels",
            ));
        }
        if self.resize == "fit"
            && (!(16..=65000).contains(&self.max_w) || !(16..=65000).contains(&self.max_h))
        {
            return Err(Error::invalid(
                "max_w",
                "width and height must be 16 to 65000 pixels",
            ));
        }
        if !["none", "low", "standard", "high"].contains(&self.sharpen.as_str()) {
            return Err(Error::invalid("sharpen", "unknown output sharpening"));
        }
        if !["all", "copyright", "none"].contains(&self.metadata.as_str()) {
            return Err(Error::invalid("metadata", "unknown metadata option"));
        }
        check_template(&self.template)?;
        Ok(())
    }
    pub fn target_dims(&self, w: usize, h: usize) -> (usize, usize) {
        match self.resize.as_str() {
            "long_edge" => fit(w, h, self.long_edge as usize, self.long_edge as usize),
            "fit" => fit(w, h, self.max_w as usize, self.max_h as usize),
            _ => (w, h),
        }
    }
}

const TOKENS: [&str; 7] = ["name", "seq", "date", "rating", "copy", "id", "label"];

pub fn check_template(t: &str) -> Result<()> {
    if t.trim().is_empty() {
        return Err(Error::required("template"));
    }
    let mut rest = t;
    while let Some(i) = rest.find('{') {
        let Some(j) = rest[i..].find('}') else {
            return Err(Error::invalid(
                "template",
                "unclosed { in file name template",
            ));
        };
        let tok = &rest[i + 1..i + j];
        let (name, pad) = tok.split_once(':').unwrap_or((tok, ""));
        if !TOKENS.contains(&name)
            || (!pad.is_empty() && (name != "seq" || pad.parse::<u8>().map_or(true, |p| p > 9)))
        {
            return Err(
                Error::new("bad_token", format!("unknown token {{{tok}}}")).with("token", tok)
            );
        }
        rest = &rest[i + j + 1..];
    }
    Ok(())
}

fn sanitize(s: &str) -> String {
    let s: String = s
        .chars()
        .map(|c| {
            if c.is_control() || "<>:\"/\\|?*".contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    let s = s.trim().trim_end_matches('.').trim().to_string();
    let s: String = s.chars().take(180).collect();
    let upper = s.to_ascii_uppercase();
    let stem = upper.split('.').next().unwrap_or("");
    if [
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "LPT1", "LPT2",
    ]
    .contains(&stem)
    {
        return format!("_{s}");
    }
    s
}

pub fn file_name(template: &str, p: &Photo, seq: u32) -> String {
    let stem = Path::new(&p.name)
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| p.name.clone());
    let mut out = String::new();
    let mut rest = template;
    while let Some(i) = rest.find('{') {
        out.push_str(&rest[..i]);
        let j = rest[i..].find('}').unwrap_or(rest.len() - i);
        let tok = &rest[i + 1..i + j];
        let (name, pad) = tok.split_once(':').unwrap_or((tok, "3"));
        let v = match name {
            "name" => stem.clone(),
            "seq" => format!("{:0w$}", seq, w = pad.parse::<usize>().unwrap_or(3)),
            "date" => p
                .captured
                .as_deref()
                .map(|c| c.chars().take(10).collect())
                .unwrap_or_else(|| "undated".into()),
            "rating" => p.rating.to_string(),
            "copy" => p.copy_name.clone().unwrap_or_default(),
            "id" => p.id.to_string(),
            "label" => p.label.clone(),
            _ => String::new(),
        };
        out.push_str(&v);
        rest = &rest[(i + j + 1).min(rest.len())..];
    }
    out.push_str(rest);
    let s = sanitize(&out);
    if s.is_empty() {
        sanitize(&stem)
    } else {
        s
    }
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Target {
    pub id: i64,
    pub path: String,
    pub conflict: Option<String>,
}

fn identity(p: &Path) -> PathBuf {
    std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf())
}

pub fn plan(photos: &[Photo], s: &Settings, protected: &[String]) -> Result<Vec<Target>> {
    let originals: HashSet<PathBuf> = protected
        .iter()
        .map(String::as_str)
        .chain(photos.iter().map(|p| p.path.as_str()))
        .map(|p| identity(Path::new(p)))
        .collect();
    s.validate()?;
    let dir = PathBuf::from(s.dir.trim());
    if s.dir.trim().is_empty() {
        return Err(Error::required("dir"));
    }
    if !dir.is_absolute() {
        return Err(Error::new(
            "not_absolute",
            format!("{} is not an absolute path", dir.display()),
        )
        .with("path", dir.display().to_string()));
    }
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for (i, p) in photos.iter().enumerate() {
        let name = format!(
            "{}.{}",
            file_name(&s.template, p, s.start + i as u32),
            s.format.ext()
        );
        let path = dir.join(&name);
        let key = name.to_lowercase();
        let conflict = if Path::new(&p.path) == path
            || (path.exists() && originals.contains(&identity(&path)))
        {
            Some("original".to_string())
        } else if !seen.insert(key) {
            Some("duplicate".to_string())
        } else if path.exists() {
            Some("exists".to_string())
        } else {
            None
        };
        out.push(Target {
            id: p.id,
            path: path.display().to_string(),
            conflict,
        });
    }
    Ok(out)
}

pub fn jpeg_bytes(img: &Img, space: OutSpace, quality: u8) -> Vec<u8> {
    encode(img, Format::Jpeg, 8, space, quality, None).unwrap_or_default()
}

pub fn encode(
    img: &Img,
    f: Format,
    bits: u8,
    space: OutSpace,
    quality: u8,
    exif: Option<Vec<u8>>,
) -> Result<Vec<u8>> {
    let mut buf = std::io::Cursor::new(Vec::new());
    let (w, h) = (img.w as u32, img.h as u32);
    let icc = icc_profile(space);
    let err = |e: image::ImageError| Error::new("encode_failed", e.to_string());
    match f {
        Format::Jpeg => {
            let mut e = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, quality);
            let _ = e.set_icc_profile(icc);
            if let Some(x) = exif {
                let _ = e.set_exif_metadata(x);
            }
            e.write_image(&to_rgb8(img, space), w, h, ExtendedColorType::Rgb8)
                .map_err(err)?;
        }
        Format::Png => {
            let mut e = image::codecs::png::PngEncoder::new(&mut buf);
            let _ = e.set_icc_profile(icc);
            if let Some(x) = exif {
                let _ = e.set_exif_metadata(x);
            }
            if bits == 16 {
                let d = to_rgb16(img, space);
                let bytes: Vec<u8> = d.iter().flat_map(|v| v.to_ne_bytes()).collect();
                e.write_image(&bytes, w, h, ExtendedColorType::Rgb16)
                    .map_err(err)?;
            } else {
                e.write_image(&to_rgb8(img, space), w, h, ExtendedColorType::Rgb8)
                    .map_err(err)?;
            }
        }
        Format::Tiff => {
            let mut e = image::codecs::tiff::TiffEncoder::new(&mut buf);
            let _ = e.set_icc_profile(icc);
            if bits == 16 {
                let d = to_rgb16(img, space);
                let bytes: Vec<u8> = d.iter().flat_map(|v| v.to_ne_bytes()).collect();
                e.write_image(&bytes, w, h, ExtendedColorType::Rgb16)
                    .map_err(err)?;
            } else {
                e.write_image(&to_rgb8(img, space), w, h, ExtendedColorType::Rgb8)
                    .map_err(err)?;
            }
        }
    }
    Ok(buf.into_inner())
}

pub fn exif_for(p: &Photo, s: &Settings) -> Option<Vec<u8>> {
    if s.metadata == "none" || s.format == Format::Tiff {
        return None;
    }
    let all = s.metadata == "all";
    let pick = |v: &Option<String>| if all { v.clone() } else { None };
    let (make, model, lens, captured) = (
        pick(&p.make),
        pick(&p.model),
        pick(&p.lens),
        pick(&p.captured),
    );
    let caption = (all && !p.caption.is_empty()).then(|| p.caption.clone());
    let gps = match (all && !s.strip_location, p.gps_lat, p.gps_lon) {
        (true, Some(a), Some(b)) => Some((a, b)),
        _ => None,
    };
    build_exif(&ExifOut {
        make: make.as_deref(),
        model: model.as_deref(),
        lens: lens.as_deref(),
        captured: captured.as_deref(),
        artist: p.artist.as_deref(),
        copyright: p.copyright.as_deref(),
        description: caption.as_deref(),
        gps,
        software: concat!("OpenPhoto ", env!("CARGO_PKG_VERSION")),
    })
}

fn with_xmp(bytes: Vec<u8>, p: &Photo, s: &Settings) -> (Vec<u8>, Option<Error>) {
    if s.metadata != "all" {
        return (bytes, None);
    }
    match s.format {
        Format::Jpeg => match xmp::embed_jpeg(&bytes, &xmp::packet(p)) {
            Ok(b) => (b, None),
            Err(e) => (bytes, Some(e)),
        },
        Format::Png => (xmp::embed_png(&bytes, &xmp::packet(p)), None),
        Format::Tiff => (bytes, None),
    }
}

pub fn render_full(p: &Photo, e: &Edit, s: &Settings) -> Result<Img> {
    let d = decode::decode(Path::new(&p.path))?;
    let full = (d.img.w, d.img.h);
    let (ow, oh) = output_dims(full.0, full.1, e);
    let out = s.target_dims(ow, oh);
    let mut img = render(&d.img, full, e, out);
    let amount = match s.sharpen.as_str() {
        "low" => 25.0,
        "standard" => 50.0,
        "high" => 90.0,
        _ => 0.0,
    };
    sharpen(&mut img, amount, 0.7, 0.0, 1.0);
    Ok(img)
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct Written {
    pub id: i64,
    pub path: String,
    pub width: usize,
    pub height: usize,
    pub bytes: usize,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct Report {
    pub written: Vec<Written>,
    pub skipped: Vec<Target>,
    pub failed: Vec<Failed>,
    pub warnings: Vec<Failed>,
    pub cancelled: bool,
}

fn renamed(path: &Path, taken: &HashSet<PathBuf>) -> PathBuf {
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    let ext = path
        .extension()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    let dir = path.parent().unwrap_or(Path::new("."));
    for n in 2.. {
        let p = dir.join(format!("{stem} ({n}).{ext}"));
        if !p.exists() && !taken.contains(&p) {
            return p;
        }
    }
    unreachable!()
}

pub fn run(
    items: &[(Photo, Edit)],
    s: &Settings,
    protected: &[String],
    on_conflict: &str,
    progress: &dyn Fn(usize, usize, &str),
    cancel: &AtomicBool,
) -> Result<Report> {
    let photos: Vec<Photo> = items.iter().map(|x| x.0.clone()).collect();
    let targets = plan(&photos, s, protected)?;
    if !["ask", "skip", "overwrite", "rename"].contains(&on_conflict) {
        return Err(Error::invalid("on_conflict", "unknown conflict handling"));
    }
    let conflicts: Vec<&Target> = targets.iter().filter(|t| t.conflict.is_some()).collect();
    if on_conflict == "ask" && !conflicts.is_empty() {
        return Err(Error::new(
            "conflicts",
            format!("{} target files already exist", conflicts.len()),
        )
        .with("count", conflicts.len())
        .with(
            "paths",
            conflicts.iter().map(|t| t.path.clone()).collect::<Vec<_>>(),
        ));
    }
    let dir = PathBuf::from(s.dir.trim());
    std::fs::create_dir_all(&dir).map_err(|e| Error::io(&dir, &e))?;
    let mut rep = Report::default();
    let mut taken = HashSet::new();
    let total = items.len();
    progress(0, total, "");
    for (i, ((p, e), t)) in items.iter().zip(&targets).enumerate() {
        if cancel.load(Ordering::Relaxed) {
            rep.cancelled = true;
            break;
        }
        let mut path = PathBuf::from(&t.path);
        let mut overwrite = false;
        match t.conflict.as_deref() {
            Some("original") => {
                rep.skipped.push(t.clone());
                progress(i + 1, total, &t.path);
                continue;
            }
            Some(_) if on_conflict == "skip" => {
                rep.skipped.push(t.clone());
                progress(i + 1, total, &t.path);
                continue;
            }
            Some("duplicate") => path = renamed(&path, &taken),
            Some(_) if on_conflict == "rename" => path = renamed(&path, &taken),
            Some(_) => overwrite = true,
            None => {}
        }
        let r = render_full(p, e, s).and_then(|img| {
            let bytes = encode(&img, s.format, s.bits, s.space, s.quality, exif_for(p, s))?;
            let (bytes, warning) = with_xmp(bytes, p, s);
            if overwrite {
                crate::write_atomic(&path, &bytes)?;
            } else {
                crate::write_new(&path, &bytes)?;
            }
            rep.warnings.extend(warning.map(|e| Failed::new(&path, e)));
            Ok((img.w, img.h, bytes.len()))
        });
        match r {
            Ok((w, h, n)) => rep.written.push(Written {
                id: p.id,
                path: path.display().to_string(),
                width: w,
                height: h,
                bytes: n,
            }),
            Err(e) => rep.failed.push(Failed::new(&path, e)),
        }
        taken.insert(path.clone());
        progress(i + 1, total, &path.display().to_string());
    }
    Ok(rep)
}
