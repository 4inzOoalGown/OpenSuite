use crate::color::{luma, neutralise, wb_multipliers, REF_TEMP};
use crate::edit::Edit;
use crate::img::Img;
use crate::pipeline::{fit, geometry, output_dims, prepare_source};
use serde::Serialize;

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Suggestion {
    pub temperature: f32,
    pub tint: f32,
    pub exposure: f32,
    pub grey_world: [f32; 3],
    pub median: f32,
    pub p995: f32,
    pub used: usize,
    pub wb_found: bool,
}

fn percentile(v: &mut [f32], q: f32) -> f32 {
    if v.is_empty() {
        return 0.0;
    }
    let i = ((v.len() - 1) as f32 * q).round() as usize;
    let (_, x, _) = v.select_nth_unstable_by(i, |a, b| a.total_cmp(b));
    *x
}

pub fn suggest(src: &Img, full: (usize, usize), e: &Edit) -> Suggestion {
    let (ow, oh) = output_dims(full.0, full.1, e);
    let out = fit(ow, oh, 400, 400);
    let img = geometry(&prepare_source(src, full, e, out), full, e, out);
    let mut lum: Vec<f32> = img
        .data
        .as_chunks::<3>()
        .0
        .iter()
        .map(|p| luma(p))
        .collect();
    let lo = percentile(&mut lum.clone(), 0.05);
    let hi = percentile(&mut lum, 0.95);
    let mut s = [0f64; 3];
    let mut used = 0usize;
    for p in img.data.as_chunks::<3>().0.iter() {
        let l = luma(p);
        if l >= lo && l <= hi && p.iter().all(|c| *c < 0.98 && *c > 0.0005) {
            for c in 0..3 {
                s[c] += p[c] as f64;
            }
            used += 1;
        }
    }
    let n = used.max(1) as f64;
    let grey = [(s[0] / n) as f32, (s[1] / n) as f32, (s[2] / n) as f32];
    let wb = if used > 0 { neutralise(grey) } else { None };
    let (temperature, tint) = wb
        .map(|(t, ti)| {
            (
                t.clamp(2000.0, 25000.0).round(),
                ti.clamp(-150.0, 150.0).round(),
            )
        })
        .unwrap_or((REF_TEMP, 0.0));
    let m = wb_multipliers(temperature, tint);
    let mut lum: Vec<f32> = img
        .data
        .as_chunks::<3>()
        .0
        .iter()
        .map(|p| luma(&[p[0] * m[0], p[1] * m[1], p[2] * m[2]]))
        .collect();
    let median = percentile(&mut lum.clone(), 0.5);
    let p995 = percentile(&mut lum, 0.995);
    let mut ev = if median > 1e-5 {
        (0.18 / median).log2()
    } else {
        0.0
    };
    if ev > 0.0 && p995 > 1e-5 {
        ev = ev.min((1.0 / p995).log2().max(0.0));
    }
    let ev = (ev.clamp(-3.0, 3.0) * 20.0).round() / 20.0;
    Suggestion {
        temperature,
        tint,
        exposure: ev,
        grey_world: grey,
        median,
        p995,
        used,
        wb_found: wb.is_some(),
    }
}
