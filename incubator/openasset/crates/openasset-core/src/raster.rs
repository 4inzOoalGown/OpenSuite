use crate::meta::mesh::Tri;
use image::{Rgba, RgbaImage};

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn norm(a: [f32; 3]) -> Option<[f32; 3]> {
    let l = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt();
    (l > 0.0 && l.is_finite()).then(|| [a[0] / l, a[1] / l, a[2] / l])
}

pub fn render_mesh(tris: &[Tri], size: u32, z_up: bool) -> RgbaImage {
    const SS: u32 = 2;
    let w = size * SS;
    let h = size * SS;
    let mut lo = [f32::INFINITY; 3];
    let mut hi = [f32::NEG_INFINITY; 3];
    for t in tris {
        for p in t {
            for i in 0..3 {
                lo[i] = lo[i].min(p[i]);
                hi[i] = hi[i].max(p[i]);
            }
        }
    }
    let c = [
        (lo[0] + hi[0]) / 2.0,
        (lo[1] + hi[1]) / 2.0,
        (lo[2] + hi[2]) / 2.0,
    ];
    let radius = {
        let d = sub(hi, lo);
        (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt() / 2.0
    };
    let scale = if radius > 0.0 {
        (w as f32 * 0.46) / radius
    } else {
        1.0
    };
    let (sy, cy) = (35f32.to_radians().sin(), 35f32.to_radians().cos());
    let (sp, cp) = (25f32.to_radians().sin(), 25f32.to_radians().cos());
    let view = |p: [f32; 3]| -> [f32; 3] {
        let q = sub(p, c);
        let q = if z_up { [q[0], q[2], -q[1]] } else { q };
        let x = q[0] * cy + q[2] * sy;
        let z = -q[0] * sy + q[2] * cy;
        let y = q[1] * cp - z * sp;
        let z = q[1] * sp + z * cp;
        [x, y, z]
    };
    let light = norm([0.35, 0.6, 0.72]).unwrap_or([0.0, 0.0, 1.0]);
    let mut depth = vec![f32::NEG_INFINITY; (w * h) as usize];
    let mut color = vec![[0u8; 4]; (w * h) as usize];
    for t in tris {
        let v = [view(t[0]), view(t[1]), view(t[2])];
        let Some(n) = norm(cross(sub(v[1], v[0]), sub(v[2], v[0]))) else {
            continue;
        };
        let lit = (n[0] * light[0] + n[1] * light[1] + n[2] * light[2]).abs();
        let k = 0.22 + 0.78 * lit;
        let rgb = [
            (150.0 * k + 20.0).min(255.0) as u8,
            (166.0 * k + 22.0).min(255.0) as u8,
            (190.0 * k + 26.0).min(255.0) as u8,
        ];
        let s: Vec<[f32; 3]> = v
            .iter()
            .map(|p| {
                [
                    w as f32 / 2.0 + p[0] * scale,
                    h as f32 / 2.0 - p[1] * scale,
                    p[2],
                ]
            })
            .collect();
        let area =
            (s[1][0] - s[0][0]) * (s[2][1] - s[0][1]) - (s[1][1] - s[0][1]) * (s[2][0] - s[0][0]);
        if area.abs() < 1e-9 {
            continue;
        }
        let minx = s
            .iter()
            .map(|p| p[0])
            .fold(f32::INFINITY, f32::min)
            .floor()
            .max(0.0) as u32;
        let maxx = s
            .iter()
            .map(|p| p[0])
            .fold(f32::NEG_INFINITY, f32::max)
            .ceil()
            .min(w as f32 - 1.0);
        let miny = s
            .iter()
            .map(|p| p[1])
            .fold(f32::INFINITY, f32::min)
            .floor()
            .max(0.0) as u32;
        let maxy = s
            .iter()
            .map(|p| p[1])
            .fold(f32::NEG_INFINITY, f32::max)
            .ceil()
            .min(h as f32 - 1.0);
        if maxx < 0.0 || maxy < 0.0 {
            continue;
        }
        for y in miny..=maxy as u32 {
            for x in minx..=maxx as u32 {
                let px = x as f32 + 0.5;
                let py = y as f32 + 0.5;
                let e = |a: [f32; 3], b: [f32; 3]| {
                    (b[0] - a[0]) * (py - a[1]) - (b[1] - a[1]) * (px - a[0])
                };
                let w0 = e(s[1], s[2]) / area;
                let w1 = e(s[2], s[0]) / area;
                let w2 = e(s[0], s[1]) / area;
                if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 {
                    continue;
                }
                let z = w0 * s[0][2] + w1 * s[1][2] + w2 * s[2][2];
                let i = (y * w + x) as usize;
                if z > depth[i] {
                    depth[i] = z;
                    color[i] = [rgb[0], rgb[1], rgb[2], 255];
                }
            }
        }
    }
    let mut out = RgbaImage::new(size, size);
    for y in 0..size {
        for x in 0..size {
            let mut acc = [0u32; 4];
            for dy in 0..SS {
                for dx in 0..SS {
                    let p = color[((y * SS + dy) * w + x * SS + dx) as usize];
                    for k in 0..3 {
                        acc[k] += p[k] as u32 * p[3] as u32 / 255;
                    }
                    acc[3] += p[3] as u32;
                }
            }
            let n = SS * SS;
            let a = acc[3] / n;
            let px = if a == 0 {
                [0, 0, 0, 0]
            } else {
                [
                    (acc[0] * 255 / acc[3]).min(255) as u8,
                    (acc[1] * 255 / acc[3]).min(255) as u8,
                    (acc[2] * 255 / acc[3]).min(255) as u8,
                    a as u8,
                ]
            };
            out.put_pixel(x, y, Rgba(px));
        }
    }
    out
}

pub fn render_wave(peaks: &[(f32, f32)], w: u32, h: u32) -> RgbaImage {
    let mut img = RgbaImage::new(w, h);
    let mid = h as f32 / 2.0;
    for x in 0..w {
        img.put_pixel(x, h / 2, Rgba([128, 134, 145, 160]));
    }
    let n = peaks.len().max(1);
    for x in 0..w {
        let (lo, hi) = peaks[(x as usize * n / w as usize).min(n - 1)];
        let (lo, hi) = (lo.clamp(-1.0, 1.0), hi.clamp(-1.0, 1.0));
        let y0 = (mid - hi * (mid - 2.0)).floor().max(0.0) as u32;
        let y1 = (mid - lo * (mid - 2.0)).ceil().min(h as f32 - 1.0) as u32;
        for y in y0..=y1.max(y0) {
            img.put_pixel(x, y, Rgba([61, 111, 214, 255]));
        }
    }
    img
}

pub fn render_error(size: u32) -> RgbaImage {
    let mut img = RgbaImage::from_pixel(size, size, Rgba([138, 143, 152, 48]));
    let m = size / 3;
    for i in 0..(size - 2 * m) {
        for d in 0..3u32 {
            let a = (m + i).saturating_sub(1) + d;
            if a < size {
                img.put_pixel(a, m + i, Rgba([200, 60, 60, 255]));
                img.put_pixel(a, size - 1 - m - i, Rgba([200, 60, 60, 255]));
            }
        }
    }
    img
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_a_triangle_with_coverage() {
        let t = [[[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]]];
        let img = render_mesh(&t, 64, false);
        let covered = img.pixels().filter(|p| p[3] > 0).count();
        assert!(covered > 200 && covered < 64 * 64, "{covered}");
    }

    #[test]
    fn waveform_draws_bars() {
        let p: Vec<(f32, f32)> = (0..100)
            .map(|i| (-(i as f32) / 100.0, i as f32 / 100.0))
            .collect();
        let img = render_wave(&p, 100, 40);
        let blue = img.pixels().filter(|p| p[2] == 214).count();
        assert!(blue > 100);
    }
}
