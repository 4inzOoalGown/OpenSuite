use crate::color::{
    decode_signed, encode_signed, hsl_to_rgb, luma, rgb_to_hsl, srgb_decode, srgb_encode,
    wb_multipliers, REC709_TO_P3,
};
use crate::edit::{Edit, OutSpace};
use crate::img::{blur_plane, Img, BAND};
use rayon::prelude::*;
use serde::Serialize;

pub fn frame_dims(sw: usize, sh: usize, e: &Edit) -> (usize, usize) {
    if e.rotate == 90 || e.rotate == 270 {
        (sh, sw)
    } else {
        (sw, sh)
    }
}

pub fn output_dims(sw: usize, sh: usize, e: &Edit) -> (usize, usize) {
    let (fw, fh) = frame_dims(sw, sh, e);
    (
        ((fw as f32 * e.crop.w).round() as usize).max(1),
        ((fh as f32 * e.crop.h).round() as usize).max(1),
    )
}

pub fn fit(w: usize, h: usize, max_w: usize, max_h: usize) -> (usize, usize) {
    if w <= max_w && h <= max_h {
        return (w, h);
    }
    let s = (max_w as f64 / w as f64).min(max_h as f64 / h as f64);
    (
        ((w as f64 * s).round() as usize).max(1),
        ((h as f64 * s).round() as usize).max(1),
    )
}

fn geometry_is_identity(e: &Edit) -> bool {
    e.crop == crate::edit::Crop::default()
        && e.angle == 0.0
        && e.rotate == 0
        && !e.flip
        && e.lens == crate::edit::Lens::default()
}

fn lens_k(e: &Edit) -> f32 {
    e.lens.distortion / 100.0 * 0.3
}

fn lens_fill(k: f32) -> f32 {
    if k <= 0.0 {
        return 1.0;
    }
    let mut s = 1.0f32;
    for _ in 0..30 {
        let f = s * (1.0 + k * s * s) - 1.0;
        let d = 1.0 + 3.0 * k * s * s;
        s -= f / d;
    }
    s
}

pub fn prepare_source(src: &Img, full: (usize, usize), e: &Edit, out: (usize, usize)) -> Img {
    let (ow, _) = output_dims(full.0, full.1, e);
    let per_out = (src.w as f32 / full.0 as f32) * (ow as f32 / out.0 as f32);
    let f = per_out.floor() as usize;
    if f >= 2 {
        src.box_down(f)
    } else {
        src.clone()
    }
}

pub fn geometry(src: &Img, full: (usize, usize), e: &Edit, out: (usize, usize)) -> Img {
    if geometry_is_identity(e) && out == (src.w, src.h) {
        return src.clone();
    }
    let (sw, sh) = (full.0 as f32, full.1 as f32);
    let (fw, fh) = frame_dims(full.0, full.1, e);
    let (fw, fh) = (fw as f32, fh as f32);
    let a = e.angle.to_radians();
    let aspect = fw.max(fh) / fw.min(fh);
    let zoom = a.cos() + aspect * a.abs().sin();
    let (sa, ca) = (a.sin(), a.cos());
    let k = lens_k(e);
    let fill = lens_fill(k);
    let half_diag = (sw * sw + sh * sh).sqrt() / 2.0;
    let cr = 1.0 + e.lens.ca_red / 100.0 * 0.005;
    let cb = 1.0 + e.lens.ca_blue / 100.0 * 0.005;
    let vig = e.lens.vignetting / 100.0;
    let (pw, ph) = (src.w as f32, src.h as f32);
    let (ow, oh) = (out.0 as f32, out.1 as f32);
    let c = e.crop;
    let rot = e.rotate;
    let flip = e.flip;
    Img::from_fn(out.0, out.1, |x, y| {
        let u = (x as f32 + 0.5) / ow;
        let v = (y as f32 + 0.5) / oh;
        let mut qx = (c.x + u * c.w - 0.5) * fw;
        let qy0 = (c.y + v * c.h - 0.5) * fh;
        if flip {
            qx = -qx;
        }
        let rx = (qx * ca + qy0 * sa) / zoom;
        let ry = (-qx * sa + qy0 * ca) / zoom;
        let (mut sx, mut sy) = match rot {
            90 => (ry, -rx),
            180 => (-rx, -ry),
            270 => (-ry, rx),
            _ => (rx, ry),
        };
        if k != 0.0 {
            sx *= fill;
            sy *= fill;
            let r2 = (sx * sx + sy * sy) / (half_diag * half_diag);
            let d = 1.0 + k * r2;
            sx *= d;
            sy *= d;
        }
        let to_px = |s: f32, full: f32, p: f32| (s / full + 0.5) * p - 0.5;
        let gx = to_px(sx, sw, pw);
        let gy = to_px(sy, sh, ph);
        let mut px = if cr != 1.0 || cb != 1.0 {
            [
                src.sample(to_px(sx * cr, sw, pw), to_px(sy * cr, sh, ph), 0),
                src.sample(gx, gy, 1),
                src.sample(to_px(sx * cb, sw, pw), to_px(sy * cb, sh, ph), 2),
            ]
        } else {
            [
                src.sample(gx, gy, 0),
                src.sample(gx, gy, 1),
                src.sample(gx, gy, 2),
            ]
        };
        if vig != 0.0 {
            let r2 = (sx * sx + sy * sy) / (half_diag * half_diag);
            let g = 1.0 + vig * r2;
            px.iter_mut().for_each(|p| *p *= g);
        }
        px
    })
}

pub struct Curve {
    xs: Vec<f32>,
    ys: Vec<f32>,
    ms: Vec<f32>,
}

impl Curve {
    pub fn new(points: &[[f32; 2]]) -> Curve {
        let xs: Vec<f32> = points.iter().map(|p| p[0]).collect();
        let ys: Vec<f32> = points.iter().map(|p| p[1]).collect();
        let n = xs.len();
        let d: Vec<f32> = (0..n - 1)
            .map(|i| (ys[i + 1] - ys[i]) / (xs[i + 1] - xs[i]))
            .collect();
        let mut ms = vec![0f32; n];
        ms[0] = d[0];
        ms[n - 1] = d[n - 2];
        for i in 1..n - 1 {
            ms[i] = if d[i - 1] * d[i] <= 0.0 {
                0.0
            } else {
                (d[i - 1] + d[i]) / 2.0
            };
        }
        for i in 0..n - 1 {
            if d[i] == 0.0 {
                ms[i] = 0.0;
                ms[i + 1] = 0.0;
                continue;
            }
            let a = ms[i] / d[i];
            let b = ms[i + 1] / d[i];
            let s = a * a + b * b;
            if s > 9.0 {
                let t = 3.0 / s.sqrt();
                ms[i] = t * a * d[i];
                ms[i + 1] = t * b * d[i];
            }
        }
        Curve { xs, ys, ms }
    }
    pub fn eval(&self, x: f32) -> f32 {
        let n = self.xs.len();
        if x <= self.xs[0] {
            return if x < 0.0 { self.ys[0] + x } else { self.ys[0] };
        }
        if x >= self.xs[n - 1] {
            return self.ys[n - 1] + (x - self.xs[n - 1]);
        }
        let mut i = 0;
        while i < n - 2 && x > self.xs[i + 1] {
            i += 1;
        }
        let h = self.xs[i + 1] - self.xs[i];
        let t = (x - self.xs[i]) / h;
        let (t2, t3) = (t * t, t * t * t);
        (2.0 * t3 - 3.0 * t2 + 1.0) * self.ys[i]
            + (t3 - 2.0 * t2 + t) * h * self.ms[i]
            + (-2.0 * t3 + 3.0 * t2) * self.ys[i + 1]
            + (t3 - t2) * h * self.ms[i + 1]
    }
}

const BAND_CENTRES: [f32; 8] = [0.0, 30.0, 60.0, 120.0, 180.0, 240.0, 270.0, 300.0];

pub fn band_weights(h: f32) -> [f32; 8] {
    let h = h.rem_euclid(360.0);
    let mut w = [0f32; 8];
    for i in 0..8 {
        let a = BAND_CENTRES[i];
        let b = if i == 7 { 360.0 } else { BAND_CENTRES[i + 1] };
        if h >= a && h < b {
            let t = (h - a) / (b - a);
            w[i] = 1.0 - t;
            w[(i + 1) % 8] += t;
            break;
        }
    }
    w
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn scale_luma(p: &mut [f32], l: f32, l2: f32) {
    if l > 1e-6 {
        let k = l2 / l;
        p.iter_mut().for_each(|c| *c *= k);
    } else {
        p.iter_mut().for_each(|c| *c += l2 - l);
    }
}

fn bilateral(plane: &[f32], w: usize, h: usize, sigma_s: f32, sigma_r: f32) -> Vec<f32> {
    let r = (sigma_s * 2.0).ceil().max(1.0) as isize;
    let mut spatial = Vec::new();
    for dy in -r..=r {
        for dx in -r..=r {
            let d2 = (dx * dx + dy * dy) as f32;
            spatial.push((dx, dy, (-d2 / (2.0 * sigma_s * sigma_s)).exp()));
        }
    }
    const LUT: usize = 1024;
    let max_d = sigma_r * 4.0;
    let lut: Vec<f32> = (0..=LUT)
        .map(|i| {
            let d = i as f32 / LUT as f32 * max_d;
            (-(d * d) / (2.0 * sigma_r * sigma_r)).exp()
        })
        .collect();
    let mut out = vec![0f32; w * h];
    out.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
        for (x, o) in row.iter_mut().enumerate() {
            let c = plane[y * w + x];
            let mut s = 0.0;
            let mut ws = 0.0;
            for &(dx, dy, sw) in &spatial {
                let xx = (x as isize + dx).clamp(0, w as isize - 1) as usize;
                let yy = (y as isize + dy).clamp(0, h as isize - 1) as usize;
                let v = plane[yy * w + xx];
                let d = (v - c).abs();
                if d >= max_d {
                    continue;
                }
                let wt = sw * lut[(d / max_d * LUT as f32) as usize];
                s += v * wt;
                ws += wt;
            }
            *o = if ws > 0.0 { s / ws } else { c };
        }
    });
    out
}

fn luma_plane(img: &Img) -> Vec<f32> {
    img.data
        .par_chunks(3 * 1024)
        .flat_map_iter(|c| {
            c.as_chunks::<3>()
                .0
                .iter()
                .map(|p| luma(p))
                .collect::<Vec<_>>()
        })
        .collect()
}

pub fn denoise(img: &mut Img, e: &Edit, scale: f32) {
    if e.denoise.luma > 0.0 {
        let l = luma_plane(img);
        let enc: Vec<f32> = l.par_iter().map(|v| srgb_encode(v.max(0.0))).collect();
        let sigma_s = (1.5 * scale).max(0.6);
        let sigma_r = e.denoise.luma / 100.0 * 0.12;
        let f = bilateral(&enc, img.w, img.h, sigma_s, sigma_r);
        img.data
            .par_chunks_mut(3)
            .enumerate()
            .for_each(|(i, p)| scale_luma(p, l[i], srgb_decode(f[i])));
    }
    if e.denoise.chroma > 0.0 {
        let sigma = (e.denoise.chroma / 100.0 * 4.0 * scale).max(0.5);
        let l = luma_plane(img);
        let cr: Vec<f32> = img
            .data
            .as_chunks::<3>()
            .0
            .iter()
            .zip(&l)
            .map(|(p, l)| p[0] - l)
            .collect();
        let cb: Vec<f32> = img
            .data
            .as_chunks::<3>()
            .0
            .iter()
            .zip(&l)
            .map(|(p, l)| p[2] - l)
            .collect();
        let cr = blur_plane(&cr, img.w, img.h, sigma);
        let cb = blur_plane(&cb, img.w, img.h, sigma);
        img.data.par_chunks_mut(3).enumerate().for_each(|(i, p)| {
            let r = l[i] + cr[i];
            let b = l[i] + cb[i];
            let g = (l[i] - 0.2126 * r - 0.0722 * b) / 0.7152;
            p.copy_from_slice(&[r, g, b]);
        });
    }
}

pub fn sharpen(img: &mut Img, amount: f32, radius: f32, threshold: f32, scale: f32) {
    if amount <= 0.0 {
        return;
    }
    let l = luma_plane(img);
    let enc: Vec<f32> = l.par_iter().map(|v| srgb_encode(v.max(0.0))).collect();
    let b = blur_plane(&enc, img.w, img.h, (radius * scale).max(0.5));
    let k = amount / 100.0;
    let th = threshold / 100.0 * 0.1;
    img.data.par_chunks_mut(3).enumerate().for_each(|(i, p)| {
        let d = enc[i] - b[i];
        let d = if d.abs() <= th {
            0.0
        } else {
            d - th * d.signum()
        };
        if d != 0.0 {
            let y = (enc[i] + k * d).max(0.0);
            scale_luma(p, l[i], srgb_decode(y));
        }
    });
}

pub fn develop(img: &mut Img, e: &Edit, scale: f32) {
    let wb = wb_multipliers(e.temperature, e.tint);
    let ev = 2f32.powf(e.exposure);
    let gain = [wb[0] * ev, wb[1] * ev, wb[2] * ev];
    let bp = -e.blacks / 100.0 * 0.03;
    let wp = 1.0 - e.whites / 100.0 * 0.4;
    let levels = e.blacks != 0.0 || e.whites != 0.0;
    if gain != [1.0, 1.0, 1.0] || levels {
        img.map_px(|p| {
            for c in 0..3 {
                p[c] *= gain[c];
                if levels {
                    p[c] = (p[c] - bp) / (wp - bp);
                }
            }
        });
    }
    denoise(img, e, scale);
    let hs = e.highlights != 0.0 || e.shadows != 0.0;
    let contrast = 1.0 + e.contrast / 100.0 * 0.5;
    let sat = 1.0 + e.saturation / 100.0;
    let vib = e.vibrance / 100.0;
    let hsl = e.hsl.iter().any(|b| *b != Default::default());
    let curve = (!e.curve_is_identity()).then(|| Curve::new(&e.curve));
    let vig = e.vignette.amount / 100.0;
    let inner = e.vignette.midpoint / 100.0;
    let outer = inner + (1.25 - inner) * (e.vignette.feather / 100.0).max(0.05);
    let (w, h) = (img.w, img.h);
    let tone =
        hs || contrast != 1.0 || sat != 1.0 || vib != 0.0 || hsl || curve.is_some() || vig != 0.0;
    if tone {
        img.data
            .par_chunks_mut(w * 3 * BAND)
            .enumerate()
            .for_each(|(band, rows)| {
                for (i, p) in rows.as_chunks_mut::<3>().0.iter_mut().enumerate() {
                    let idx = band * BAND * w + i;
                    let (x, y) = (idx % w, idx / w);
                    if hs {
                        let l = luma(p).max(1e-6);
                        let ev = (l / 0.18).log2();
                        let g = e.shadows / 100.0 * 1.5 * (1.0 - smoothstep(-6.0, 0.0, ev))
                            + e.highlights / 100.0 * 1.5 * smoothstep(-1.0, 2.5, ev);
                        let k = 2f32.powf(g);
                        p.iter_mut().for_each(|c| *c *= k);
                    }
                    if contrast != 1.0 {
                        let l = luma(p);
                        if l > 1e-6 {
                            let l2 = 0.18 * (l / 0.18).powf(contrast);
                            scale_luma(p, l, l2);
                        }
                    }
                    if sat != 1.0 || vib != 0.0 {
                        let l = luma(p);
                        let mut s = sat;
                        if vib != 0.0 {
                            let max = p[0].max(p[1]).max(p[2]);
                            let min = p[0].min(p[1]).min(p[2]);
                            let cur = if max > 1e-6 {
                                ((max - min) / max).clamp(0.0, 1.0)
                            } else {
                                0.0
                            };
                            s *= 1.0 + vib * (1.0 - cur);
                        }
                        p.iter_mut().for_each(|c| *c = l + (*c - l) * s);
                    }
                    if hsl {
                        let r = srgb_encode(p[0].clamp(0.0, 1.0));
                        let g = srgb_encode(p[1].clamp(0.0, 1.0));
                        let b = srgb_encode(p[2].clamp(0.0, 1.0));
                        let (hh, ss, ll) = rgb_to_hsl(r, g, b);
                        if ss > 0.0 {
                            let wts = band_weights(hh);
                            let (mut dh, mut ds, mut dl) = (0.0, 0.0, 0.0);
                            for (k, wt) in wts.iter().enumerate() {
                                if *wt > 0.0 {
                                    dh += wt * e.hsl[k].h;
                                    ds += wt * e.hsl[k].s;
                                    dl += wt * e.hsl[k].l;
                                }
                            }
                            let h2 = hh + dh / 100.0 * 30.0;
                            let s2 = (ss * (1.0 + ds / 100.0)).clamp(0.0, 1.0);
                            let l2 = (ll + dl / 100.0 * 0.3 * ss).clamp(0.0, 1.0);
                            let (r2, g2, b2) = hsl_to_rgb(h2, s2, l2);
                            p[0] = srgb_decode(r2.clamp(0.0, 1.0));
                            p[1] = srgb_decode(g2.clamp(0.0, 1.0));
                            p[2] = srgb_decode(b2.clamp(0.0, 1.0));
                        }
                    }
                    if let Some(cv) = &curve {
                        p.iter_mut()
                            .for_each(|c| *c = decode_signed(cv.eval(encode_signed(*c))));
                    }
                    if vig != 0.0 {
                        let dx = (x as f32 + 0.5) / w as f32 * 2.0 - 1.0;
                        let dy = (y as f32 + 0.5) / h as f32 * 2.0 - 1.0;
                        let d = ((dx * dx + dy * dy) / 2.0).sqrt();
                        let t = smoothstep(inner, outer, d);
                        let k = 2f32.powf(vig * 2.0 * t);
                        p.iter_mut().for_each(|c| *c *= k);
                    }
                }
            });
    }
    sharpen(
        img,
        e.sharpen.amount,
        e.sharpen.radius,
        e.sharpen.threshold,
        scale,
    );
}

pub fn render(src: &Img, full: (usize, usize), e: &Edit, out: (usize, usize)) -> Img {
    let source = prepare_source(src, full, e, out);
    let mut img = geometry(&source, full, e, out);
    let (ow, _) = output_dims(full.0, full.1, e);
    let scale = out.0 as f32 / ow as f32;
    develop(&mut img, e, scale);
    img
}

pub fn render_fit(src: &Img, full: (usize, usize), e: &Edit, max: usize) -> Img {
    let (ow, oh) = output_dims(full.0, full.1, e);
    render(src, full, e, fit(ow, oh, max, max))
}

fn out_px(p: &[f32], space: OutSpace) -> [f32; 3] {
    let v = match space {
        OutSpace::Srgb => [p[0], p[1], p[2]],
        OutSpace::DisplayP3 => {
            let m = REC709_TO_P3;
            [
                m[0][0] * p[0] + m[0][1] * p[1] + m[0][2] * p[2],
                m[1][0] * p[0] + m[1][1] * p[1] + m[1][2] * p[2],
                m[2][0] * p[0] + m[2][1] * p[1] + m[2][2] * p[2],
            ]
        }
    };
    v.map(|c| srgb_encode(c.clamp(0.0, 1.0)))
}

pub fn to_rgb8(img: &Img, space: OutSpace) -> Vec<u8> {
    img.data
        .par_chunks(3 * 1024)
        .flat_map_iter(|c| {
            c.as_chunks::<3>()
                .0
                .iter()
                .flat_map(|p| out_px(p, space).map(|v| (v * 255.0).round() as u8))
                .collect::<Vec<_>>()
        })
        .collect()
}

pub fn to_rgb16(img: &Img, space: OutSpace) -> Vec<u16> {
    img.data
        .par_chunks(3 * 1024)
        .flat_map_iter(|c| {
            c.as_chunks::<3>()
                .0
                .iter()
                .flat_map(|p| out_px(p, space).map(|v| (v * 65535.0).round() as u16))
                .collect::<Vec<_>>()
        })
        .collect()
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Histogram {
    pub r: Vec<u32>,
    pub g: Vec<u32>,
    pub b: Vec<u32>,
    pub l: Vec<u32>,
    pub clip_high: f64,
    pub clip_low: f64,
    pub pixels: u64,
}

pub fn histogram(rgb: &[u8]) -> Histogram {
    let mut h = Histogram {
        r: vec![0; 256],
        g: vec![0; 256],
        b: vec![0; 256],
        l: vec![0; 256],
        clip_high: 0.0,
        clip_low: 0.0,
        pixels: 0,
    };
    let (mut hi, mut lo) = (0u64, 0u64);
    for p in rgb.as_chunks::<3>().0.iter() {
        h.r[p[0] as usize] += 1;
        h.g[p[1] as usize] += 1;
        h.b[p[2] as usize] += 1;
        let l = 0.2126 * p[0] as f32 + 0.7152 * p[1] as f32 + 0.0722 * p[2] as f32;
        h.l[(l.round() as usize).min(255)] += 1;
        if p.contains(&255) {
            hi += 1;
        }
        if p.iter().all(|v| *v == 0) {
            lo += 1;
        }
        h.pixels += 1;
    }
    let n = h.pixels.max(1) as f64;
    h.clip_high = hi as f64 / n;
    h.clip_low = lo as f64 / n;
    h
}

pub fn sample_pre_wb(
    src: &Img,
    full: (usize, usize),
    e: &Edit,
    at: (f32, f32),
    max: usize,
) -> [f32; 3] {
    let (ow, oh) = output_dims(full.0, full.1, e);
    let out = fit(ow, oh, max, max);
    let source = prepare_source(src, full, e, out);
    let img = geometry(&source, full, e, out);
    let cx = (at.0.clamp(0.0, 1.0) * img.w as f32) as usize;
    let cy = (at.1.clamp(0.0, 1.0) * img.h as f32) as usize;
    let r = 2;
    img.mean(
        cx.saturating_sub(r),
        cy.saturating_sub(r),
        (cx + r + 1).min(img.w),
        (cy + r + 1).min(img.h),
    )
}
