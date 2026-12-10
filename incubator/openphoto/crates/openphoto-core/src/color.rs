pub const LUMA: [f32; 3] = [0.2126, 0.7152, 0.0722];
pub const REF_TEMP: f32 = 6504.0;
pub const TINT_SCALE: f64 = 1e-4;

pub const RGB_TO_XYZ: [[f64; 3]; 3] = [
    [0.4124564, 0.3575761, 0.1804375],
    [0.2126729, 0.7151522, 0.0721750],
    [0.0193339, 0.1191920, 0.9503041],
];
pub const XYZ_TO_RGB: [[f64; 3]; 3] = [
    [3.2404542, -1.5371385, -0.4985314],
    [-0.9692660, 1.8760108, 0.0415560],
    [0.0556434, -0.2040259, 1.0572252],
];
pub const REC709_TO_P3: [[f32; 3]; 3] = [
    [0.822_462_1, 0.177_538, 0.0],
    [0.033_194_2, 0.966_805_8, 0.0],
    [0.017_082_7, 0.072_397_4, 0.910_519_9],
];

#[inline]
pub fn luma(p: &[f32]) -> f32 {
    LUMA[0] * p[0] + LUMA[1] * p[1] + LUMA[2] * p[2]
}

#[inline]
pub fn srgb_encode(x: f32) -> f32 {
    if x <= 0.003_130_8 {
        x * 12.92
    } else {
        1.055 * x.powf(1.0 / 2.4) - 0.055
    }
}

#[inline]
pub fn srgb_decode(v: f32) -> f32 {
    if v <= 0.040_45 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

pub fn encode_signed(x: f32) -> f32 {
    if x < 0.0 {
        -srgb_encode(-x)
    } else {
        srgb_encode(x)
    }
}

pub fn decode_signed(v: f32) -> f32 {
    if v < 0.0 {
        -srgb_decode(-v)
    } else {
        srgb_decode(v)
    }
}

pub fn mul3(m: &[[f64; 3]; 3], v: [f64; 3]) -> [f64; 3] {
    [
        m[0][0] * v[0] + m[0][1] * v[1] + m[0][2] * v[2],
        m[1][0] * v[0] + m[1][1] * v[1] + m[1][2] * v[2],
        m[2][0] * v[0] + m[2][1] * v[1] + m[2][2] * v[2],
    ]
}

pub fn cct_to_xy(t: f64) -> (f64, f64) {
    let t = t.clamp(1667.0, 25000.0);
    let (t2, t3) = (t * t, t * t * t);
    let x = if t <= 4000.0 {
        -0.2661239e9 / t3 - 0.2343589e6 / t2 + 0.8776956e3 / t + 0.179910
    } else {
        -3.0258469e9 / t3 + 2.1070379e6 / t2 + 0.2226347e3 / t + 0.240390
    };
    let (x2, x3) = (x * x, x * x * x);
    let y = if t <= 2222.0 {
        -1.1063814 * x3 - 1.34811020 * x2 + 2.18555832 * x - 0.20219683
    } else if t <= 4000.0 {
        -0.9549476 * x3 - 1.37418593 * x2 + 2.09137015 * x - 0.16748867
    } else {
        3.0817580 * x3 - 5.87338670 * x2 + 3.75112997 * x - 0.37001483
    };
    (x, y)
}

pub fn xy_to_uv(x: f64, y: f64) -> (f64, f64) {
    let d = -2.0 * x + 12.0 * y + 3.0;
    (4.0 * x / d, 6.0 * y / d)
}

pub fn uv_to_xy(u: f64, v: f64) -> (f64, f64) {
    let d = 2.0 * u - 8.0 * v + 4.0;
    (3.0 * u / d, 2.0 * v / d)
}

fn locus_uv(t: f64) -> (f64, f64) {
    let (x, y) = cct_to_xy(t);
    xy_to_uv(x, y)
}

fn normal_at(t: f64) -> (f64, f64) {
    let (u0, v0) = locus_uv(t * 0.99);
    let (u1, v1) = locus_uv(t * 1.01);
    let (du, dv) = (u1 - u0, v1 - v0);
    let l = (du * du + dv * dv).sqrt().max(1e-12);
    let (nu, nv) = (-dv / l, du / l);
    if nv < 0.0 {
        (-nu, -nv)
    } else {
        (nu, nv)
    }
}

pub fn illuminant_uv(temp: f64, tint: f64) -> (f64, f64) {
    let (u, v) = locus_uv(temp);
    let (nu, nv) = normal_at(temp);
    let d = tint * TINT_SCALE;
    (u + nu * d, v + nv * d)
}

pub fn white_rgb_uv(u: f64, v: f64) -> [f64; 3] {
    let (x, y) = uv_to_xy(u, v);
    mul3(&XYZ_TO_RGB, [x / y, 1.0, (1.0 - x - y) / y])
}

pub fn wb_multipliers(temp: f32, tint: f32) -> [f32; 3] {
    if (temp - REF_TEMP).abs() < 1e-3 && tint.abs() < 1e-6 {
        return [1.0, 1.0, 1.0];
    }
    let (ru, rv) = illuminant_uv(REF_TEMP as f64, 0.0);
    let r = white_rgb_uv(ru, rv);
    let (u, v) = illuminant_uv(temp as f64, tint as f64);
    let w = white_rgb_uv(u, v);
    let mut m = [r[0] / w[0], r[1] / w[1], r[2] / w[2]];
    let l = |a: [f64; 3]| 0.2126 * a[0] + 0.7152 * a[1] + 0.0722 * a[2];
    let k = l(r) / l([m[0] * r[0], m[1] * r[1], m[2] * r[2]]);
    m.iter_mut().for_each(|c| *c *= k);
    [m[0] as f32, m[1] as f32, m[2] as f32]
}

pub fn neutralise(px: [f32; 3]) -> Option<(f32, f32)> {
    if px.iter().any(|c| !c.is_finite() || *c <= 1e-6) {
        return None;
    }
    let (ru, rv) = illuminant_uv(REF_TEMP as f64, 0.0);
    let r = white_rgb_uv(ru, rv);
    let ill = [
        px[0] as f64 * r[0],
        px[1] as f64 * r[1],
        px[2] as f64 * r[2],
    ];
    let xyz = mul3(&RGB_TO_XYZ, ill);
    let s = xyz[0] + xyz[1] + xyz[2];
    if s <= 0.0 {
        return None;
    }
    let (u, v) = xy_to_uv(xyz[0] / s, xyz[1] / s);
    let dist = |t: f64| {
        let (lu, lv) = locus_uv(t);
        (lu - u).powi(2) + (lv - v).powi(2)
    };
    let (mut lo, mut hi) = (1e6 / 25000.0, 1e6 / 1667.0);
    let mut best = 1e6 / REF_TEMP as f64;
    let mut bd = f64::MAX;
    let steps = 400;
    for i in 0..=steps {
        let m = lo + (hi - lo) * i as f64 / steps as f64;
        let d = dist(1e6 / m);
        if d < bd {
            bd = d;
            best = m;
        }
    }
    lo = (best - (hi - lo) / steps as f64).max(lo);
    hi = (best + (hi - lo) / steps as f64).min(hi);
    for _ in 0..60 {
        let a = lo + (hi - lo) / 3.0;
        let b = hi - (hi - lo) / 3.0;
        if dist(1e6 / a) < dist(1e6 / b) {
            hi = b;
        } else {
            lo = a;
        }
    }
    let t = 1e6 / ((lo + hi) / 2.0);
    let (lu, lv) = locus_uv(t);
    let (nu, nv) = normal_at(t);
    let duv = (u - lu) * nu + (v - lv) * nv;
    Some((t as f32, (duv / TINT_SCALE) as f32))
}

pub fn rgb_to_hsl(r: f32, g: f32, b: f32) -> (f32, f32, f32) {
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) / 2.0;
    let d = max - min;
    if d <= 1e-7 {
        return (0.0, 0.0, l);
    }
    let s = if l > 0.5 {
        d / (2.0 - max - min).max(1e-7)
    } else {
        d / (max + min).max(1e-7)
    };
    let h = if max == r {
        ((g - b) / d).rem_euclid(6.0)
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    } * 60.0;
    (h, s.clamp(0.0, 1.0), l)
}

pub fn hsl_to_rgb(h: f32, s: f32, l: f32) -> (f32, f32, f32) {
    if s <= 0.0 {
        return (l, l, l);
    }
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let hp = h.rem_euclid(360.0) / 60.0;
    let x = c * (1.0 - (hp % 2.0 - 1.0).abs());
    let (r, g, b) = match hp as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = l - c / 2.0;
    (r + m, g + m, b + m)
}

pub fn icc_profile(space: crate::edit::OutSpace) -> Vec<u8> {
    let p = match space {
        crate::edit::OutSpace::Srgb => moxcms::ColorProfile::new_srgb(),
        crate::edit::OutSpace::DisplayP3 => moxcms::ColorProfile::new_display_p3(),
    };
    let mut icc = p.encode().unwrap_or_default();
    if let Some(date) = icc.get_mut(24..36) {
        date.copy_from_slice(&[0x07, 0xEA, 0, 1, 0, 1, 0, 0, 0, 0, 0, 0]);
    }
    icc
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icc_profile_is_deterministic() {
        for space in [
            crate::edit::OutSpace::Srgb,
            crate::edit::OutSpace::DisplayP3,
        ] {
            let a = icc_profile(space);
            assert!(a.len() > 128);
            assert_eq!(&a[24..36], &[0x07, 0xEA, 0, 1, 0, 1, 0, 0, 0, 0, 0, 0]);
            assert_eq!(a, icc_profile(space));
        }
    }

    #[test]
    fn transfer_round_trip() {
        for i in 0..=100 {
            let x = i as f32 / 100.0;
            assert!((srgb_decode(srgb_encode(x)) - x).abs() < 1e-6);
        }
        assert!((srgb_encode(0.5) * 255.0 - 187.5).abs() < 0.6);
    }

    #[test]
    fn reference_white_is_identity() {
        assert_eq!(wb_multipliers(REF_TEMP, 0.0), [1.0, 1.0, 1.0]);
        let m = wb_multipliers(REF_TEMP + 0.5, 0.0);
        assert!(m.iter().all(|c| (c - 1.0).abs() < 1e-3), "{m:?}");
    }

    #[test]
    fn lower_temperature_makes_image_bluer() {
        let m = wb_multipliers(3000.0, 0.0);
        assert!(m[2] > m[0], "{m:?}");
        let m = wb_multipliers(10000.0, 0.0);
        assert!(m[0] > m[2], "{m:?}");
        let m = wb_multipliers(REF_TEMP, 50.0);
        assert!(
            m[1] < m[0] && m[1] < m[2],
            "positive tint adds magenta {m:?}"
        );
    }

    #[test]
    fn neutralise_inverts_multipliers() {
        for (t, tint) in [(3200.0, 0.0), (5000.0, 20.0), (9000.0, -30.0)] {
            let m = wb_multipliers(t, tint);
            let px = [0.4 / m[0], 0.4 / m[1], 0.4 / m[2]];
            let (t2, tint2) = neutralise(px).unwrap();
            assert!((t2 - t).abs() / t < 0.01, "{t} {t2}");
            assert!((tint2 - tint).abs() < 1.0, "{tint} {tint2}");
        }
    }

    #[test]
    fn hsl_round_trip() {
        for p in [(0.9, 0.2, 0.1), (0.1, 0.5, 0.7), (0.3, 0.3, 0.3)] {
            let (h, s, l) = rgb_to_hsl(p.0, p.1, p.2);
            let q = hsl_to_rgb(h, s, l);
            assert!(
                (q.0 - p.0).abs() < 1e-5 && (q.1 - p.1).abs() < 1e-5 && (q.2 - p.2).abs() < 1e-5
            );
        }
    }

    #[test]
    fn p3_matrix_maps_srgb_red() {
        let r = REC709_TO_P3;
        let p = [r[0][0], r[1][0], r[2][0]].map(srgb_encode);
        assert!(
            (p[0] - 0.9175).abs() < 0.001
                && (p[1] - 0.2003).abs() < 0.001
                && (p[2] - 0.1386).abs() < 0.001,
            "{p:?}"
        );
    }
}
