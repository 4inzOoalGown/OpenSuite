use image::{imageops, DynamicImage, GrayImage, Luma, Rgb, RgbImage};
use imageproc::contrast::{otsu_level, threshold, ThresholdType};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PrepOptions {
    pub rotate: u32,
    pub auto_rotate: bool,
    pub deskew: bool,
    pub binarize: bool,
    pub despeckle: bool,
}

impl Default for PrepOptions {
    fn default() -> Self {
        PrepOptions {
            rotate: 0,
            auto_rotate: true,
            deskew: true,
            binarize: true,
            despeckle: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Affine(pub [f64; 6]);

impl Affine {
    pub const IDENTITY: Affine = Affine([1.0, 0.0, 0.0, 0.0, 1.0, 0.0]);
    pub fn apply(&self, x: f64, y: f64) -> (f64, f64) {
        let m = self.0;
        (m[0] * x + m[1] * y + m[2], m[3] * x + m[4] * y + m[5])
    }
    pub fn then(self, outer: Affine) -> Affine {
        let a = self.0;
        let b = outer.0;
        Affine([
            b[0] * a[0] + b[1] * a[3],
            b[0] * a[1] + b[1] * a[4],
            b[0] * a[2] + b[1] * a[5] + b[2],
            b[3] * a[0] + b[4] * a[3],
            b[3] * a[1] + b[4] * a[4],
            b[3] * a[2] + b[4] * a[5] + b[5],
        ])
    }
}

pub fn rotate_quarter(img: DynamicImage, q: u32) -> (DynamicImage, Affine) {
    let (w, h) = (img.width() as f64, img.height() as f64);
    match q % 4 {
        1 => (img.rotate90(), Affine([0.0, 1.0, 0.0, -1.0, 0.0, h])),
        2 => (img.rotate180(), Affine([-1.0, 0.0, w, 0.0, -1.0, h])),
        3 => (img.rotate270(), Affine([0.0, -1.0, w, 1.0, 0.0, 0.0])),
        _ => (img, Affine::IDENTITY),
    }
}

fn downscale(gray: &GrayImage, max: u32) -> (GrayImage, f64) {
    let (w, h) = gray.dimensions();
    let s = (max as f64 / w.max(h) as f64).min(1.0);
    if s >= 1.0 {
        return (gray.clone(), 1.0);
    }
    let nw = ((w as f64 * s).round() as u32).max(1);
    let nh = ((h as f64 * s).round() as u32).max(1);
    (
        imageops::resize(gray, nw, nh, imageops::FilterType::Triangle),
        s,
    )
}

fn sharpness(pts: &[(f32, f32)], t: f64, rows: usize) -> f64 {
    let tan = t.to_radians().tan() as f32;
    let mut hist = vec![0u32; rows * 3 + 8];
    let off = rows as f32 + 4.0;
    for &(x, y) in pts {
        let r = (y + x * tan + off) as isize;
        if r >= 0 && (r as usize) < hist.len() {
            hist[r as usize] += 1;
        }
    }
    hist.windows(2)
        .map(|w| (w[1] as f64 - w[0] as f64).powi(2))
        .sum()
}

pub fn measure_skew(gray: &GrayImage, max_deg: f64) -> Option<f64> {
    let (small, _) = downscale(gray, 1600);
    let level = otsu_level(&small);
    let pts: Vec<(f32, f32)> = small
        .enumerate_pixels()
        .filter(|(_, _, p)| p.0[0] <= level && p.0[0] < 200)
        .map(|(x, y, _)| (x as f32, y as f32))
        .collect();
    let total = (small.width() * small.height()) as usize;
    if pts.len() < 200 || pts.len() > total / 2 {
        return None;
    }
    let rows = small.height().max(small.width()) as usize;
    let best = |from: f64, to: f64, step: f64| {
        let mut b = (f64::MIN, 0.0);
        let mut t = from;
        while t <= to + 1e-9 {
            let s = sharpness(&pts, t, rows);
            if s > b.0 {
                b = (s, t);
            }
            t += step;
        }
        b
    };
    let (s0, coarse) = best(-max_deg, max_deg, 0.5);
    let (_, fine) = best(coarse - 0.5, coarse + 0.5, 0.05);
    let flat = sharpness(&pts, 0.0, rows);
    if s0 <= 0.0 || flat <= 0.0 {
        return None;
    }
    Some((fine * 100.0).round() / 100.0 + 0.0)
}

pub fn rotate_cw(img: &DynamicImage, deg: f64) -> (DynamicImage, Affine) {
    let (w, h) = (img.width() as f64, img.height() as f64);
    let (s, c) = deg.to_radians().sin_cos();
    let nw = (w * c.abs() + h * s.abs() - 1e-6).ceil().max(1.0);
    let nh = (w * s.abs() + h * c.abs() - 1e-6).ceil().max(1.0);
    let (cx, cy, ncx, ncy) = (w / 2.0, h / 2.0, nw / 2.0, nh / 2.0);
    let inv = Affine([c, s, cx - c * ncx - s * ncy, -s, c, cy + s * ncx - c * ncy]);
    let out = match img {
        DynamicImage::ImageLuma8(g) => {
            DynamicImage::ImageLuma8(warp_gray(g, nw as u32, nh as u32, inv))
        }
        other => DynamicImage::ImageRgb8(warp_rgb(&other.to_rgb8(), nw as u32, nh as u32, inv)),
    };
    (out, inv)
}

fn bilinear<const N: usize>(
    get: impl Fn(u32, u32) -> [u8; N],
    w: u32,
    h: u32,
    x: f64,
    y: f64,
) -> [u8; N] {
    let x = x - 0.5;
    let y = y - 0.5;
    if x < -1.0 || y < -1.0 || x > w as f64 || y > h as f64 {
        return [255; N];
    }
    let (x0, y0) = (x.floor(), y.floor());
    let (fx, fy) = (x - x0, y - y0);
    let px = |xi: f64, yi: f64| -> [u8; N] {
        if xi < 0.0 || yi < 0.0 || xi >= w as f64 || yi >= h as f64 {
            [255; N]
        } else {
            get(xi as u32, yi as u32)
        }
    };
    let (a, b, c, d) = (
        px(x0, y0),
        px(x0 + 1.0, y0),
        px(x0, y0 + 1.0),
        px(x0 + 1.0, y0 + 1.0),
    );
    let mut out = [0u8; N];
    for i in 0..N {
        let top = a[i] as f64 * (1.0 - fx) + b[i] as f64 * fx;
        let bot = c[i] as f64 * (1.0 - fx) + d[i] as f64 * fx;
        out[i] = (top * (1.0 - fy) + bot * fy).round().clamp(0.0, 255.0) as u8;
    }
    out
}

fn warp_gray(src: &GrayImage, w: u32, h: u32, inv: Affine) -> GrayImage {
    let (sw, sh) = src.dimensions();
    let raw = src.as_raw();
    GrayImage::from_fn(w, h, |u, v| {
        let (x, y) = inv.apply(u as f64 + 0.5, v as f64 + 0.5);
        Luma(bilinear(|a, b| [raw[(b * sw + a) as usize]], sw, sh, x, y))
    })
}

fn warp_rgb(src: &RgbImage, w: u32, h: u32, inv: Affine) -> RgbImage {
    let (sw, sh) = src.dimensions();
    RgbImage::from_fn(w, h, |u, v| {
        let (x, y) = inv.apply(u as f64 + 0.5, v as f64 + 0.5);
        Rgb(bilinear(|a, b| src.get_pixel(a, b).0, sw, sh, x, y))
    })
}

pub fn binarize(gray: &GrayImage) -> (GrayImage, u8) {
    let level = otsu_level(gray);
    (threshold(gray, level, ThresholdType::Binary), level)
}

pub fn despeckle_binary(img: &GrayImage, max_area: usize) -> (GrayImage, usize) {
    let (w, h) = img.dimensions();
    let mut out = img.clone();
    let mut seen = vec![false; (w * h) as usize];
    let mut removed = 0;
    let mut stack = Vec::new();
    let mut comp = Vec::new();
    for start in 0..(w * h) as usize {
        if seen[start] || img.as_raw()[start] != 0 {
            continue;
        }
        comp.clear();
        stack.push(start);
        seen[start] = true;
        while let Some(i) = stack.pop() {
            comp.push(i);
            let (x, y) = ((i as u32 % w) as i64, (i as u32 / w) as i64);
            for (dx, dy) in [
                (-1, 0),
                (1, 0),
                (0, -1),
                (0, 1),
                (-1, -1),
                (1, 1),
                (-1, 1),
                (1, -1),
            ] {
                let (nx, ny) = (x + dx, y + dy);
                if nx < 0 || ny < 0 || nx >= w as i64 || ny >= h as i64 {
                    continue;
                }
                let j = (ny as u32 * w + nx as u32) as usize;
                if !seen[j] && img.as_raw()[j] == 0 {
                    seen[j] = true;
                    stack.push(j);
                }
            }
        }
        if comp.len() <= max_area {
            for &i in &comp {
                out.as_mut()[i] = 255;
            }
            removed += 1;
        }
    }
    (out, removed)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct PrepReport {
    pub rotation: u32,
    pub osd_rotation: Option<u32>,
    pub osd_confidence: Option<f32>,
    pub osd_note: Option<String>,
    pub skew: Option<f64>,
    pub threshold: Option<u8>,
    pub specks_removed: Option<usize>,
    pub width: u32,
    pub height: u32,
    pub to_original: Option<Affine>,
}

pub struct Prepared {
    pub aligned: DynamicImage,
    pub ocr: GrayImage,
    pub report: PrepReport,
}

pub fn geometry(original: DynamicImage, quarter: u32, skew: Option<f64>) -> (DynamicImage, Affine) {
    let (img, q_inv) = rotate_quarter(original, quarter);
    let (img, d_inv) = match skew {
        Some(a) if a.abs() >= 0.05 => rotate_cw(&img, a),
        _ => (img, Affine::IDENTITY),
    };
    (img, d_inv.then(q_inv))
}

pub fn tonal(
    aligned: &DynamicImage,
    opts: &PrepOptions,
    dpi: f32,
    report: &mut PrepReport,
) -> GrayImage {
    let gray = aligned.to_luma8();
    if !opts.binarize {
        report.threshold = None;
        if opts.despeckle {
            return imageproc::filter::median_filter(&gray, 1, 1);
        }
        return gray;
    }
    let (bin, level) = binarize(&gray);
    report.threshold = Some(level);
    if opts.despeckle {
        let area = ((dpi / 300.0).powi(2) * 6.0).round().max(2.0) as usize;
        let (img, n) = despeckle_binary(&bin, area);
        report.specks_removed = Some(n);
        return img;
    }
    bin
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines_image(w: u32, h: u32) -> GrayImage {
        let mut g = GrayImage::from_pixel(w, h, Luma([255]));
        for row in 0..((h - 60) / 30) {
            let y0 = 40 + row * 30;
            for x in 40..(w - 40) {
                if (x / 9) % 5 == 4 {
                    continue;
                }
                for y in y0..y0 + 8 {
                    g.put_pixel(x, y, Luma([0]));
                }
            }
        }
        g
    }

    #[test]
    fn affine_composition_and_quarter_turns() {
        let img = DynamicImage::ImageLuma8(GrayImage::new(40, 10));
        let (r, inv) = rotate_quarter(img.clone(), 1);
        assert_eq!((r.width(), r.height()), (10, 40));
        assert_eq!(inv.apply(10.0, 0.0), (0.0, 0.0));
        assert_eq!(inv.apply(0.0, 40.0), (40.0, 10.0));
        let (_, inv3) = rotate_quarter(img.clone(), 3);
        assert_eq!(inv3.apply(0.0, 0.0), (40.0, 0.0));
        let (_, inv2) = rotate_quarter(img, 2);
        assert_eq!(inv2.apply(0.0, 0.0), (40.0, 10.0));
        let t = Affine([1.0, 0.0, 5.0, 0.0, 1.0, 0.0]);
        let s = Affine([2.0, 0.0, 0.0, 0.0, 2.0, 0.0]);
        assert_eq!(t.then(s).apply(1.0, 1.0), (12.0, 2.0));
    }

    #[test]
    fn skew_of_rotated_lines_is_measured() {
        let base = DynamicImage::ImageLuma8(lines_image(800, 480));
        assert!(measure_skew(&base.to_luma8(), 10.0).unwrap().abs() <= 0.1);
        for a in [3.0, -2.0, 6.5] {
            let (rot, _) = rotate_cw(&base, -a);
            let m = measure_skew(&rot.to_luma8(), 10.0).unwrap();
            assert!((m - a).abs() <= 0.15, "expected {a}, measured {m}");
            let (back, _) = rotate_cw(&rot, m);
            let again = measure_skew(&back.to_luma8(), 10.0).unwrap();
            assert!(again.abs() <= 0.15, "after deskew {again}");
        }
        assert_eq!(
            measure_skew(&GrayImage::from_pixel(300, 300, Luma([255])), 10.0),
            None
        );
    }

    #[test]
    fn rotation_expands_canvas_and_maps_back() {
        let img = DynamicImage::ImageLuma8(GrayImage::from_pixel(200, 100, Luma([0])));
        let (r, inv) = rotate_cw(&img, 90.0);
        assert_eq!((r.width(), r.height()), (100, 200));
        let (x, y) = inv.apply(50.0, 100.0);
        assert!((x - 100.0).abs() < 1e-6 && (y - 50.0).abs() < 1e-6);
        let (r, _) = rotate_cw(&img, 10.0);
        assert!(r.width() > 200 && r.height() > 100);
        assert_eq!(r.to_luma8().get_pixel(0, 0).0, [255]);
        assert_eq!(r.to_luma8().get_pixel(r.width() / 2, r.height() / 2).0, [0]);
    }

    #[test]
    fn otsu_and_despeckle() {
        let mut g = GrayImage::from_pixel(60, 40, Luma([230]));
        for x in 10..50 {
            for y in 10..20 {
                g.put_pixel(x, y, Luma([30]));
            }
        }
        g.put_pixel(5, 30, Luma([20]));
        g.put_pixel(55, 35, Luma([25]));
        g.put_pixel(56, 35, Luma([25]));
        let (b, level) = binarize(&g);
        assert!((30..230).contains(&level), "{level}");
        assert!(b.pixels().all(|p| p.0[0] == 0 || p.0[0] == 255));
        assert_eq!(b.get_pixel(20, 15).0, [0]);
        let (clean, n) = despeckle_binary(&b, 4);
        assert_eq!(n, 2);
        assert_eq!(clean.get_pixel(5, 30).0, [255]);
        assert_eq!(clean.get_pixel(20, 15).0, [0]);
    }

    #[test]
    fn original_is_not_modified() {
        let g = lines_image(300, 200);
        let before = g.clone();
        let img = DynamicImage::ImageLuma8(g);
        let (aligned, _) = geometry(img.clone(), 1, Some(2.0));
        let mut rep = PrepReport::default();
        let _ = tonal(
            &aligned,
            &PrepOptions {
                despeckle: true,
                ..Default::default()
            },
            300.0,
            &mut rep,
        );
        assert_eq!(img.to_luma8().as_raw(), before.as_raw());
        assert!(rep.threshold.is_some() && rep.specks_removed.is_some());
    }
}
