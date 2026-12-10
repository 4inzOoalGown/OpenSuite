use crate::color::{srgb_encode, XYZ_TO_RGB};
use crate::edit::OutSpace;
use crate::export::{encode, Format};
use crate::img::Img;
use crate::meta::{build_exif, ExifOut};
use crate::{Error, Result};
use std::path::Path;

pub const PATCHES: [[f32; 3]; 6] = [
    [0.18, 0.18, 0.18],
    [0.50, 0.40, 0.30],
    [0.40, 0.05, 0.05],
    [0.05, 0.30, 0.05],
    [0.05, 0.05, 0.40],
    [0.80, 0.80, 0.80],
];

pub fn gradient(w: usize, h: usize) -> Img {
    Img::from_fn(w, h, |x, y| {
        let t = x as f32 / (w.max(2) - 1) as f32;
        let v = y as f32 / (h.max(2) - 1) as f32;
        [t, t * (1.0 - 0.5 * v), t * (0.5 + 0.5 * v)]
    })
}

pub fn patches(w: usize, h: usize) -> Img {
    Img::from_fn(w, h, |x, y| {
        let col = x * 3 / w;
        let row = y * 2 / h;
        PATCHES[row * 3 + col]
    })
}

pub fn cast(w: usize, h: usize, m: [f32; 3]) -> Img {
    let p = patches(w, h);
    Img::from_fn(w, h, |x, y| {
        let v = p.px(x, y);
        [v[0] * m[0], v[1] * m[1], v[2] * m[2]]
    })
}

pub fn noisy(w: usize, h: usize, sigma: f32, seed: u64) -> Img {
    let mut s = seed.max(1);
    let mut rnd = move || {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        (s >> 11) as f32 / (1u64 << 53) as f32
    };
    let mut img = Img::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let base = if x < w / 2 { 0.1 } else { 0.4 };
            let n = (rnd() + rnd() + rnd() - 1.5) * 2.0 * sigma;
            img.set(x, y, [base + n, base + n, base + n]);
        }
    }
    img
}

pub fn save(path: &Path, img: &Img, f: Format, bits: u8, exif: Option<&ExifOut>) -> Result<()> {
    let bytes = encode(img, f, bits, OutSpace::Srgb, 95, exif.and_then(build_exif))?;
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d).map_err(|e| Error::io(d, &e))?;
    }
    std::fs::write(path, bytes).map_err(|e| Error::io(path, &e))
}

struct Tiff {
    entries: Vec<(u16, u16, u32, Vec<u8>)>,
}

impl Tiff {
    fn add(&mut self, tag: u16, typ: u16, count: u32, data: Vec<u8>) {
        self.entries.push((tag, typ, count, data));
    }
    fn short(&mut self, tag: u16, v: &[u16]) {
        self.add(
            tag,
            3,
            v.len() as u32,
            v.iter().flat_map(|x| x.to_le_bytes()).collect(),
        );
    }
    fn long(&mut self, tag: u16, v: &[u32]) {
        self.add(
            tag,
            4,
            v.len() as u32,
            v.iter().flat_map(|x| x.to_le_bytes()).collect(),
        );
    }
    fn ascii(&mut self, tag: u16, s: &str) {
        let mut b = s.as_bytes().to_vec();
        b.push(0);
        self.add(tag, 2, b.len() as u32, b);
    }
    fn rational(&mut self, tag: u16, signed: bool, v: &[f64]) {
        let mut b = Vec::new();
        for x in v {
            let d = 10000i32;
            let n = (x * d as f64).round() as i32;
            b.extend_from_slice(&n.to_le_bytes());
            b.extend_from_slice(&d.to_le_bytes());
        }
        self.add(tag, if signed { 10 } else { 5 }, v.len() as u32, b);
    }
    fn build(mut self, image: &[u8]) -> Vec<u8> {
        self.entries.sort_by_key(|e| e.0);
        let n = self.entries.len();
        let ifd_size = 2 + n * 12 + 4;
        let mut extra_off = 8 + ifd_size;
        let extra_len: usize = self
            .entries
            .iter()
            .filter(|e| e.3.len() > 4)
            .map(|e| e.3.len().div_ceil(2) * 2)
            .sum();
        let image_off = (extra_off + extra_len) as u32;
        let mut out = b"II*\0".to_vec();
        out.extend_from_slice(&8u32.to_le_bytes());
        out.extend_from_slice(&(n as u16).to_le_bytes());
        let mut extra = Vec::new();
        for (tag, typ, count, data) in &self.entries {
            out.extend_from_slice(&tag.to_le_bytes());
            out.extend_from_slice(&typ.to_le_bytes());
            out.extend_from_slice(&count.to_le_bytes());
            let data = if *tag == 273 {
                image_off.to_le_bytes().to_vec()
            } else {
                data.clone()
            };
            if data.len() <= 4 {
                let mut d = data.clone();
                d.resize(4, 0);
                out.extend_from_slice(&d);
            } else {
                out.extend_from_slice(&(extra_off as u32).to_le_bytes());
                let mut d = data.clone();
                if d.len() % 2 == 1 {
                    d.push(0);
                }
                extra_off += d.len();
                extra.extend_from_slice(&d);
            }
        }
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&extra);
        out.extend_from_slice(image);
        out
    }
}

pub fn dng(path: &Path, scene: &Img, illuminant: [f32; 3]) -> Result<()> {
    let (w, h) = (scene.w, scene.h);
    let black = 512.0f32;
    let white = 16383.0f32;
    let mut raw = Vec::with_capacity(w * h * 2);
    for y in 0..h {
        for x in 0..w {
            let c = match (y % 2, x % 2) {
                (0, 0) => 0,
                (1, 1) => 2,
                _ => 1,
            };
            let v = (scene.px(x, y)[c] * illuminant[c]).clamp(0.0, 1.0);
            let d = (black + v * (white - black)).round() as u16;
            raw.extend_from_slice(&d.to_le_bytes());
        }
    }
    let mut t = Tiff {
        entries: Vec::new(),
    };
    t.long(254, &[0]);
    t.long(256, &[w as u32]);
    t.long(257, &[h as u32]);
    t.short(258, &[16]);
    t.short(259, &[1]);
    t.short(262, &[32803]);
    t.ascii(271, "OpenPhoto");
    t.ascii(272, "Synthetic Sensor");
    t.long(273, &[0]);
    t.short(274, &[1]);
    t.short(277, &[1]);
    t.long(278, &[h as u32]);
    t.long(279, &[(w * h * 2) as u32]);
    t.short(284, &[1]);
    t.short(33421, &[2, 2]);
    t.add(33422, 1, 4, vec![0, 1, 1, 2]);
    t.add(50706, 1, 4, vec![1, 4, 0, 0]);
    t.ascii(50708, "OpenPhoto Synthetic Sensor");
    t.short(50714, &[black as u16]);
    t.long(50717, &[white as u32]);
    t.rational(50721, true, &XYZ_TO_RGB.concat());
    let g = illuminant[1] as f64;
    t.rational(50728, false, &illuminant.map(|v| v as f64 / g));
    t.short(50778, &[21]);
    let bytes = t.build(&raw);
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d).map_err(|e| Error::io(d, &e))?;
    }
    std::fs::write(path, bytes).map_err(|e| Error::io(path, &e))
}

pub const GPS: (f64, f64) = (46.9480, 7.4474);

pub fn fixtures(dir: &Path) -> Result<Vec<String>> {
    fixtures_scaled(dir, 1)
}

pub fn fixtures_scaled(dir: &Path, k: u32) -> Result<Vec<String>> {
    let k = k.clamp(1, 64) as usize;
    let exif = ExifOut {
        make: Some("OpenPhoto"),
        model: Some("Synthetic"),
        lens: Some("Synthetic 35 mm"),
        captured: Some("2026-05-17T10:30:00"),
        artist: Some("Test Artist"),
        copyright: Some("CC0 synthetic test image"),
        description: None,
        gps: Some(GPS),
        software: "OpenPhoto synth",
    };
    let mut out = Vec::new();
    let mut put = |name: &str, img: Img, f: Format, bits: u8, ex: Option<&ExifOut>| -> Result<()> {
        save(&dir.join(name), &img, f, bits, ex)?;
        out.push(name.to_string());
        Ok(())
    };
    put(
        "gradient.jpg",
        gradient(96 * k, 64 * k),
        Format::Jpeg,
        8,
        Some(&exif),
    )?;
    put("patches.png", patches(90 * k, 60 * k), Format::Png, 8, None)?;
    put(
        "warm-cast.tif",
        cast(90 * k, 60 * k, [1.0, 0.8, 0.55]),
        Format::Tiff,
        16,
        None,
    )?;
    put(
        "day2/noise.png",
        noisy(64 * k, 48 * k, 0.03, 7),
        Format::Png,
        16,
        None,
    )?;
    dng(
        &dir.join("sensor.dng"),
        &patches(96 * k, 64 * k),
        [1.0, 0.8, 0.5],
    )?;
    out.push("sensor.dng".into());
    std::fs::write(dir.join("notes.txt"), "not an image").map_err(|e| Error::io(dir, &e))?;
    std::fs::write(dir.join("broken.jpg"), b"\xff\xd8\xff\xe0 truncated")
        .map_err(|e| Error::io(dir, &e))?;
    Ok(out)
}

pub fn srgb8(v: f32) -> u8 {
    (srgb_encode(v.clamp(0.0, 1.0)) * 255.0).round() as u8
}
