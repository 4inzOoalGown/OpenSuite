use crate::{thumbs, Error, Result};
use image::{DynamicImage, GenericImageView};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use std::collections::HashSet;
use std::sync::{Mutex, OnceLock};

pub const VERSION: i64 = 1;
const CELLS: usize = 32;
const LOW: usize = 8;
const SIG: usize = 8;
const SIG_LEN: usize = SIG * SIG * 3;
const PLAIN_STD: f32 = 4.0;
const BIG_DECODE: u64 = 64 * 1024 * 1024;
const MAX_COLORS: usize = 5;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Swatch {
    pub hex: String,
    pub share: f64,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Print {
    pub phash: u64,
    pub sig: Vec<u8>,
    pub ratio: f64,
    pub plain: bool,
    pub colors: Vec<([u8; 3], f64)>,
}

pub type Outcome = std::result::Result<Print, String>;

fn cosines() -> &'static [[f32; CELLS]; LOW] {
    static T: OnceLock<[[f32; CELLS]; LOW]> = OnceLock::new();
    T.get_or_init(|| {
        let mut t = [[0.0; CELLS]; LOW];
        for (u, row) in t.iter_mut().enumerate() {
            let k = if u == 0 { 1.0 } else { 2.0 } / CELLS as f32;
            for (x, v) in row.iter_mut().enumerate() {
                *v = k.sqrt()
                    * (std::f32::consts::PI * (2 * x + 1) as f32 * u as f32 / (2 * CELLS) as f32)
                        .cos();
            }
        }
        t
    })
}

fn low_frequency_hash(luma: &[f32; CELLS * CELLS], norm: f32) -> u64 {
    let cos = cosines();
    let mut rows = [[0f32; LOW]; CELLS];
    for (y, row) in rows.iter_mut().enumerate() {
        for (u, v) in row.iter_mut().enumerate() {
            *v = (0..CELLS).map(|x| luma[y * CELLS + x] * cos[u][x]).sum();
        }
    }
    let dead = (norm * 0.03).max(8.0);
    let mut hash = 0u64;
    for i in 1..LOW * LOW {
        let (v, u) = (i / LOW, i % LOW);
        let c: f32 = (0..CELLS).map(|y| rows[y][u] * cos[v][y]).sum();
        if c > dead {
            hash |= 1 << ((i % 4) * 16 + i / 4);
        }
    }
    hash
}

fn redmean(a: [f32; 3], b: [f32; 3]) -> f32 {
    let r = (a[0] + b[0]) / 2.0;
    let d = [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    ((2.0 + r / 256.0) * d[0] * d[0]
        + 4.0 * d[1] * d[1]
        + (2.0 + (255.0 - r) / 256.0) * d[2] * d[2])
        .sqrt()
}

fn main_colors(samples: &[[u8; 3]]) -> Vec<([u8; 3], f64)> {
    if samples.is_empty() {
        return Vec::new();
    }
    let mut bins = vec![(0u32, [0u32; 3]); 4096];
    for s in samples {
        let b =
            &mut bins[(s[0] as usize >> 4) << 8 | (s[1] as usize >> 4) << 4 | s[2] as usize >> 4];
        b.0 += 1;
        for (t, v) in b.1.iter_mut().zip(s) {
            *t += *v as u32;
        }
    }
    bins.retain(|b| b.0 > 0);
    bins.sort_by_key(|b| std::cmp::Reverse((b.0, b.1)));
    let mean = |n: f32, s: [f32; 3]| [s[0] / n, s[1] / n, s[2] / n];
    let mut groups: Vec<([f32; 3], f32, [f32; 3])> = Vec::new();
    for (n, sum) in bins {
        let (n, sum) = (n as f32, sum.map(|v| v as f32));
        let m = mean(n, sum);
        let near = groups
            .iter()
            .enumerate()
            .map(|(i, g)| (i, redmean(g.0, m)))
            .min_by(|a, b| a.1.total_cmp(&b.1));
        match near {
            Some((i, d)) if d < 90.0 || groups.len() >= 24 => {
                let g = &mut groups[i];
                g.1 += n;
                for (t, v) in g.2.iter_mut().zip(sum) {
                    *t += v;
                }
            }
            _ => groups.push((m, n, sum)),
        }
    }
    groups.sort_by(|a, b| b.1.total_cmp(&a.1));
    let total = samples.len() as f64;
    groups
        .into_iter()
        .filter(|g| g.1 as f64 / total >= 0.04)
        .take(MAX_COLORS)
        .map(|g| (mean(g.1, g.2).map(|v| v.round() as u8), g.1 as f64 / total))
        .collect()
}

pub fn print(img: &DynamicImage) -> Outcome {
    let (w, h) = img.dimensions();
    if w == 0 || h == 0 {
        return Err("image has zero width or height".into());
    }
    let steps = |n: u32| (n as usize).div_ceil(CELLS).clamp(8, 32);
    let (kx, ky) = (steps(w), steps(h));
    let (nx, ny) = (kx * CELLS, ky * CELLS);
    let at = |i: usize, n: usize, len: u32| {
        ((((i * 2 + 1) as u64 * len as u64) / (2 * n as u64)) as u32).min(len - 1)
    };
    let mut cells = vec![[0f32; 3]; CELLS * CELLS];
    let mut samples = Vec::with_capacity(128 * 128);
    let (sx, sy) = (nx / 128, ny / 128);
    for j in 0..ny {
        let y = at(j, ny, h);
        for i in 0..nx {
            let p = img.get_pixel(at(i, nx, w), y).0;
            let a = p[3] as f32 / 255.0;
            let cell = &mut cells[j / ky * CELLS + i / kx];
            for (t, v) in cell.iter_mut().zip(&p[..3]) {
                *t += *v as f32 * a + 255.0 * (1.0 - a);
            }
            if p[3] >= 128 && i % sx == 0 && j % sy == 0 {
                samples.push([p[0], p[1], p[2]]);
            }
        }
    }
    let per = (kx * ky) as f32;
    let mut luma = [0f32; CELLS * CELLS];
    for (l, c) in luma.iter_mut().zip(cells.iter_mut()) {
        *c = c.map(|v| v / per);
        *l = 0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2];
    }
    let n = (CELLS * CELLS) as f32;
    let mean = luma.iter().sum::<f32>() / n;
    let std = (luma.iter().map(|l| (l - mean).powi(2)).sum::<f32>() / n).sqrt();
    let block = CELLS / SIG;
    let mut sig = vec![0u8; SIG_LEN];
    for (i, s) in sig.iter_mut().enumerate() {
        let (cell, ch) = (i / 3, i % 3);
        let (cy, cx) = (cell / SIG * block, cell % SIG * block);
        let sum: f32 = (0..block * block)
            .map(|k| cells[(cy + k / block) * CELLS + cx + k % block][ch])
            .sum();
        *s = (sum / (block * block) as f32).round() as u8;
    }
    Ok(Print {
        phash: low_frequency_hash(&luma, std * CELLS as f32),
        sig,
        ratio: w as f64 / h as f64,
        plain: std < PLAIN_STD,
        colors: main_colors(&samples),
    })
}

pub fn from_bytes(bytes: &[u8]) -> Outcome {
    static BIG: Mutex<()> = Mutex::new(());
    let r = std::panic::catch_unwind(|| {
        let _one = (thumbs::decoded_size(bytes)? > BIG_DECODE)
            .then(|| BIG.lock().unwrap_or_else(|e| e.into_inner()));
        print(&thumbs::decode_image(bytes)?)
    });
    r.unwrap_or_else(|_| Err("image decoder panicked".into()))
}

pub const COLORS: &[(&str, &[&str])] = &[
    ("red", &["rot"]),
    ("orange", &[]),
    ("brown", &["braun"]),
    ("yellow", &["gelb"]),
    ("green", &["grün", "gruen"]),
    ("cyan", &["türkis", "tuerkis", "turquoise"]),
    ("blue", &["blau"]),
    ("purple", &["violett", "lila", "violet"]),
    ("pink", &["rosa"]),
    ("black", &["schwarz"]),
    ("grey", &["gray", "grau"]),
    ("white", &["weiss", "weiß"]),
];

pub fn color_key(s: &str) -> Option<&'static str> {
    let s = s.to_lowercase();
    COLORS
        .iter()
        .find(|(k, more)| *k == s || more.contains(&s.as_str()))
        .map(|(k, _)| *k)
}

pub fn color_name(c: [u8; 3]) -> &'static str {
    let [r, g, b] = c.map(|v| v as f32);
    let max = r.max(g).max(b);
    let d = max - r.min(g).min(b);
    if max < 45.0 {
        return "black";
    }
    if d < 18.0 || d / max < 0.12 {
        return match max {
            m if m < 60.0 => "black",
            m if m >= 225.0 => "white",
            _ => "grey",
        };
    }
    let hue = 60.0
        * if max == r {
            ((g - b) / d).rem_euclid(6.0)
        } else if max == g {
            (b - r) / d + 2.0
        } else {
            (r - g) / d + 4.0
        };
    match hue {
        h if !(12.0..345.0).contains(&h) => {
            if max > 200.0 && d / max < 0.5 {
                "pink"
            } else {
                "red"
            }
        }
        h if h < 48.0 => {
            if max < 175.0 {
                "brown"
            } else {
                "orange"
            }
        }
        h if h < 68.0 => "yellow",
        h if h < 165.0 => "green",
        h if h < 198.0 => "cyan",
        h if h < 258.0 => "blue",
        h if h < 292.0 => "purple",
        _ => "pink",
    }
}

pub fn known(c: &Connection) -> Result<HashSet<String>> {
    let mut st = c.prepare("SELECT hash FROM image_prints WHERE ver=?1")?;
    let r = st
        .query_map([VERSION], |r| r.get(0))?
        .collect::<std::result::Result<_, _>>()?;
    Ok(r)
}

pub fn store(c: &Connection, hash: &str, p: &Outcome) -> Result<()> {
    c.execute("DELETE FROM image_colors WHERE hash=?1", [hash])?;
    match p {
        Ok(p) => {
            c.execute(
                "INSERT OR REPLACE INTO image_prints(hash, ver, phash, sig, ratio, plain, error) VALUES(?1, ?2, ?3, ?4, ?5, ?6, NULL)",
                params![hash, VERSION, p.phash as i64, p.sig, p.ratio, p.plain],
            )?;
            for (i, (rgb, share)) in p.colors.iter().enumerate() {
                let v = (rgb[0] as i64) << 16 | (rgb[1] as i64) << 8 | rgb[2] as i64;
                c.execute(
                    "INSERT INTO image_colors(hash, pos, rgb, share, name) VALUES(?1, ?2, ?3, ?4, ?5)",
                    params![hash, i as i64, v, share, color_name(*rgb)],
                )?;
            }
        }
        Err(e) => {
            c.execute(
                "INSERT OR REPLACE INTO image_prints(hash, ver, plain, error) VALUES(?1, ?2, 0, ?3)",
                params![hash, VERSION, e],
            )?;
        }
    }
    Ok(())
}

pub fn drop_unused(c: &Connection) -> Result<()> {
    c.execute_batch(
        "DELETE FROM image_prints WHERE hash NOT IN (SELECT hash FROM assets WHERE hash IS NOT NULL);
         DELETE FROM image_colors WHERE hash NOT IN (SELECT hash FROM image_prints);",
    )?;
    Ok(())
}

pub fn colors(c: &Connection, hash: &str) -> Result<Vec<Swatch>> {
    let mut st =
        c.prepare("SELECT rgb, share, name FROM image_colors WHERE hash=?1 ORDER BY pos")?;
    let r = st
        .query_map([hash], |r| {
            Ok(Swatch {
                hex: format!("#{:06X}", r.get::<_, i64>(0)? & 0xFF_FFFF),
                share: r.get(1)?,
                name: r.get(2)?,
            })
        })?
        .collect::<std::result::Result<_, _>>()?;
    Ok(r)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Level {
    pub bits: u32,
    pub ratio: f64,
    pub color: f32,
    pub shape: f32,
}

pub fn level(name: &str) -> Result<Level> {
    let (bits, ratio, color, shape) = match name {
        "strict" => (4, 1.03, 10.0, 0.985),
        "normal" => (8, 1.08, 22.0, 0.95),
        "loose" => (12, 1.25, 34.0, 0.88),
        _ => {
            return Err(Error::invalid(
                "level",
                "level must be strict, normal or loose",
            ))
        }
    };
    Ok(Level {
        bits,
        ratio,
        color,
        shape,
    })
}

#[derive(Debug, Clone)]
pub struct Item {
    pub hash: String,
    pub id: i64,
    pub phash: u64,
    pub ratio: f64,
    pub pixels: i64,
    pub path: String,
    sig: Vec<u8>,
    mean: [f32; 3],
    shape: [f32; SIG * SIG],
}

impl Item {
    pub fn new(
        hash: String,
        id: i64,
        phash: u64,
        ratio: f64,
        pixels: i64,
        path: String,
        sig: Vec<u8>,
    ) -> Option<Item> {
        if sig.len() != SIG_LEN || !ratio.is_finite() || ratio <= 0.0 {
            return None;
        }
        let mut mean = [0f32; 3];
        let mut shape = [0f32; SIG * SIG];
        for (c, s) in sig.as_chunks::<3>().0.iter().zip(shape.iter_mut()) {
            for (m, v) in mean.iter_mut().zip(c) {
                *m += *v as f32 / (SIG * SIG) as f32;
            }
            *s = 0.299 * c[0] as f32 + 0.587 * c[1] as f32 + 0.114 * c[2] as f32;
        }
        let avg = shape.iter().sum::<f32>() / shape.len() as f32;
        let norm = shape
            .iter()
            .map(|v| (v - avg).powi(2))
            .sum::<f32>()
            .sqrt()
            .max(1e-3);
        for v in shape.iter_mut() {
            *v = (*v - avg) / norm;
        }
        Some(Item {
            hash,
            id,
            phash,
            ratio,
            pixels,
            path,
            sig,
            mean,
            shape,
        })
    }

    fn distance(&self, o: &Item, l: &Level) -> Option<f32> {
        let bits = (self.phash ^ o.phash).count_ones();
        if bits > l.bits {
            return None;
        }
        let k = self.ratio / o.ratio;
        if k > l.ratio || k * l.ratio < 1.0 {
            return None;
        }
        let coarse: f32 = self
            .mean
            .iter()
            .zip(o.mean)
            .map(|(a, b)| (a - b).abs())
            .sum();
        if coarse / 3.0 > l.color {
            return None;
        }
        let shape: f32 = self.shape.iter().zip(&o.shape).map(|(a, b)| a * b).sum();
        if shape < l.shape {
            return None;
        }
        let color = self
            .sig
            .iter()
            .zip(&o.sig)
            .map(|(a, b)| a.abs_diff(*b) as u32)
            .sum::<u32>() as f32
            / SIG_LEN as f32;
        (color <= l.color).then_some(bits as f32 + color + (1.0 - shape) * 100.0)
    }
}

pub fn load(c: &Connection) -> Result<Vec<Item>> {
    let mut st = c.prepare(
        "SELECT p.hash, p.phash, p.sig, p.ratio, MAX(COALESCE(a.width * a.height, 0)), a.id, a.path
         FROM image_prints p JOIN assets a ON a.hash = p.hash AND a.status = 'ok' AND a.kind = 'image'
         WHERE p.ver = ?1 AND p.error IS NULL AND p.plain = 0 GROUP BY p.hash",
    )?;
    let mut out = Vec::new();
    for r in st.query_map([VERSION], |r| {
        Ok(Item::new(
            r.get(0)?,
            r.get(5)?,
            r.get::<_, i64>(1)? as u64,
            r.get(3)?,
            r.get(4)?,
            r.get(6)?,
            r.get(2)?,
        ))
    })? {
        out.extend(r?);
    }
    Ok(out)
}

pub fn item(c: &Connection, hash: &str) -> Result<Option<Item>> {
    Ok(c.query_row(
        "SELECT phash, sig, ratio FROM image_prints WHERE hash=?1 AND ver=?2 AND error IS NULL AND plain=0",
        params![hash, VERSION],
        |r| {
            Ok(Item::new(
                hash.to_string(),
                0,
                r.get::<_, i64>(0)? as u64,
                r.get(2)?,
                0,
                String::new(),
                r.get(1)?,
            ))
        },
    )
    .optional()?
    .flatten())
}

#[derive(Clone, Copy)]
struct Key {
    phash: u64,
    ratio: f32,
    mean: [u8; 3],
    index: u32,
}

struct Buckets {
    parts: Vec<(Vec<u32>, Vec<Key>)>,
    masks: Vec<u16>,
}

impl Buckets {
    fn new(items: &[Item], taken: &[bool], bits: u32) -> Buckets {
        let keys: Vec<Key> = items
            .iter()
            .enumerate()
            .filter(|(i, _)| !taken[*i])
            .map(|(i, it)| Key {
                phash: it.phash,
                ratio: it.ratio as f32,
                mean: it.mean.map(|v| v.round() as u8),
                index: i as u32,
            })
            .collect();
        let parts = (0..4)
            .map(|p| {
                let slot = |k: &Key| (k.phash >> (p * 16)) as u16;
                let mut sorted = keys.clone();
                sorted.sort_by_key(slot);
                let mut start = vec![0u32; 65537];
                for k in &sorted {
                    start[slot(k) as usize + 1] += 1;
                }
                for i in 0..65536 {
                    start[i + 1] += start[i];
                }
                (start, sorted)
            })
            .collect();
        let near = bits / 4;
        Buckets {
            parts,
            masks: (0..=u16::MAX).filter(|m| m.count_ones() <= near).collect(),
        }
    }

    fn near(&self, items: &[Item], lead: usize, taken: &[bool], l: &Level) -> Vec<(f32, usize)> {
        let own = &items[lead];
        let mean = own.mean.map(|v| v.round() as u8);
        let (low, high) = (
            own.ratio as f32 / l.ratio as f32,
            own.ratio as f32 * l.ratio as f32,
        );
        let mut found: Vec<(f32, usize)> = Vec::new();
        for (p, (start, keys)) in self.parts.iter().enumerate() {
            let slot = (own.phash >> (p * 16)) as u16;
            for m in &self.masks {
                let s = (slot ^ m) as usize;
                for k in &keys[start[s] as usize..start[s + 1] as usize] {
                    let coarse: u32 = mean
                        .iter()
                        .zip(k.mean)
                        .map(|(a, b)| a.abs_diff(b) as u32)
                        .sum();
                    if coarse as f32 <= (l.color + 1.0) * 3.0
                        && k.ratio >= low * 0.999
                        && k.ratio <= high * 1.001
                        && (own.phash ^ k.phash).count_ones() <= l.bits
                        && k.index as usize > lead
                        && !taken[k.index as usize]
                    {
                        if let Some(d) = own.distance(&items[k.index as usize], l) {
                            found.push((d, k.index as usize));
                        }
                    }
                }
            }
        }
        found.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        found.dedup_by_key(|f| f.1);
        found
    }
}

pub fn groups(items: &mut [Item], l: &Level) -> Vec<Vec<usize>> {
    items.sort_by(|a, b| b.pixels.cmp(&a.pixels).then_with(|| a.path.cmp(&b.path)));
    let items = &*items;
    let threads = std::thread::available_parallelism()
        .map_or(2, |n| n.get())
        .clamp(1, 4);
    let mut taken = vec![false; items.len()];
    let mut buckets = Buckets::new(items, &taken, l.bits);
    let mut gone = 0;
    let mut next = 0;
    let mut round = 32;
    let mut out = Vec::new();
    while next < items.len() {
        let mut leads = Vec::with_capacity(round);
        while next < items.len() && leads.len() < round {
            if !taken[next] {
                leads.push(next);
            }
            next += 1;
        }
        round = (round * 2).min(1024);
        let found: Vec<Vec<(f32, usize)>> = std::thread::scope(|s| {
            let (buckets, taken) = (&buckets, &taken);
            let work: Vec<_> = leads
                .chunks(leads.len().div_ceil(threads).max(1))
                .map(|c| {
                    s.spawn(move || {
                        c.iter()
                            .map(|i| buckets.near(items, *i, taken, l))
                            .collect::<Vec<_>>()
                    })
                })
                .collect();
            work.into_iter()
                .flat_map(|w| w.join().unwrap_or_default())
                .collect()
        });
        for (lead, found) in leads.into_iter().zip(found) {
            if taken[lead] {
                continue;
            }
            taken[lead] = true;
            gone += 1;
            let mut g = vec![lead];
            for (_, i) in found {
                if !taken[i] {
                    taken[i] = true;
                    gone += 1;
                    g.push(i);
                }
            }
            if g.len() > 1 {
                out.push(g);
            }
        }
        if gone * 4 > items.len() && next < items.len() {
            buckets = Buckets::new(items, &taken, l.bits);
            gone = 0;
        }
    }
    out.sort_by(|a, b| b.len().cmp(&a.len()).then(a[0].cmp(&b[0])));
    out
}

#[derive(Debug, Clone, PartialEq)]
pub enum Subject {
    Ready,
    Plain,
    Failed(String),
    Pending,
}

pub fn subject(c: &Connection, hash: Option<&str>) -> Result<Subject> {
    let row: Option<(bool, Option<String>)> = c
        .query_row(
            "SELECT plain, error FROM image_prints WHERE hash=?1 AND ver=?2",
            params![hash, VERSION],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    Ok(match row {
        None => Subject::Pending,
        Some((_, Some(e))) => Subject::Failed(e),
        Some((true, _)) => Subject::Plain,
        Some(_) => Subject::Ready,
    })
}

pub fn like(items: &[Item], own: &Item, l: &Level) -> Vec<i64> {
    let mut found: Vec<(f32, &Item)> = items
        .iter()
        .filter(|i| i.hash != own.hash)
        .filter_map(|i| own.distance(i, l).map(|d| (d, i)))
        .collect();
    found.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.path.cmp(&b.1.path)));
    found.into_iter().map(|(_, i)| i.id).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgb, RgbImage};

    #[test]
    fn plain_images_are_recognised_as_plain() {
        for c in [[0, 0, 0], [255, 255, 255], [200, 30, 30], [128, 128, 255]] {
            let p = print(&RgbImage::from_pixel(90, 60, Rgb(c)).into()).unwrap();
            assert!(p.plain);
            assert_eq!(p.phash, 0);
            assert_eq!(p.colors, vec![(c, 1.0)]);
        }
        let one = print(&RgbImage::from_pixel(1, 1, Rgb([9, 9, 9])).into()).unwrap();
        assert!(one.plain);
    }

    #[test]
    fn color_names() {
        for (c, n) in [
            ([220, 20, 30], "red"),
            ([250, 140, 20], "orange"),
            ([110, 70, 35], "brown"),
            ([240, 220, 40], "yellow"),
            ([40, 160, 60], "green"),
            ([30, 200, 200], "cyan"),
            ([40, 80, 220], "blue"),
            ([130, 50, 210], "purple"),
            ([250, 160, 180], "pink"),
            ([10, 10, 12], "black"),
            ([128, 130, 129], "grey"),
            ([250, 250, 250], "white"),
        ] {
            assert_eq!(color_name(c), n, "{c:?}");
            assert_eq!(color_key(n), Some(n));
        }
        assert_eq!(color_key("Blau"), Some("blue"));
        assert_eq!(color_key("nope"), None);
    }

    #[test]
    fn main_colors_follow_the_area() {
        let img = RgbImage::from_fn(200, 100, |x, _| {
            Rgb(if x < 120 {
                [20, 60, 200]
            } else {
                [240, 230, 40]
            })
        });
        let c = print(&img.into()).unwrap().colors;
        assert_eq!(c.len(), 2, "{c:?}");
        assert_eq!((c[0].0, c[1].0), ([20, 60, 200], [240, 230, 40]));
        assert!((c[0].1 - 0.6).abs() < 0.02);
    }

    fn noise(seed: &mut u64) -> u64 {
        *seed ^= *seed << 13;
        *seed ^= *seed >> 7;
        *seed ^= *seed << 17;
        *seed
    }

    #[test]
    fn fifty_thousand_images_are_grouped() {
        let mut s = 0x9E37_79B9_7F4A_7C15;
        let mut items = Vec::new();
        for i in 0..50_000i64 {
            let sig: Vec<u8> = (0..SIG_LEN).map(|_| noise(&mut s) as u8).collect();
            let phash = noise(&mut s) & noise(&mut s);
            items.push(
                Item::new(
                    format!("a{i}"),
                    i,
                    phash,
                    1.5,
                    1000,
                    format!("{i:06}"),
                    sig.clone(),
                )
                .unwrap(),
            );
            if i % 100 == 0 {
                let near = phash ^ 0b101;
                items.push(
                    Item::new(
                        format!("b{i}"),
                        100_000 + i,
                        near,
                        1.5,
                        10,
                        format!("z{i}"),
                        sig,
                    )
                    .unwrap(),
                );
            }
        }
        let t = std::time::Instant::now();
        let g = groups(&mut items, &level("normal").unwrap());
        println!("50500 images grouped in {:?}", t.elapsed());
        assert_eq!(g.len(), 500);
        assert!(g.iter().all(|g| g.len() == 2));
        assert!(g.iter().all(|g| items[g[1]].id == items[g[0]].id + 100_000));
    }
}
