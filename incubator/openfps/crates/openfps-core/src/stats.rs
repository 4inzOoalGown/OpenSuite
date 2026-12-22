use serde::{Deserialize, Serialize};

pub const STUTTER_FACTOR: f64 = 2.0;
pub const STUTTER_MIN_EXTRA_MS: f64 = 8.0;
pub const STUTTER_WINDOW: usize = 30;
pub const STUTTER_MIN_HISTORY: usize = 5;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Stats {
    pub frames: u64,
    pub duration_ms: f64,
    pub avg_fps: f64,
    pub low1_fps: f64,
    pub low01_fps: f64,
    pub ft_avg: f64,
    pub ft_min: f64,
    pub ft_max: f64,
    pub ft_p50: f64,
    pub ft_p90: f64,
    pub ft_p95: f64,
    pub ft_p99: f64,
    pub ft_p999: f64,
    pub ft_stddev: f64,
    pub stutters: u64,
    pub stutter_ms: f64,
    pub stutters_per_min: f64,
    pub stutter_max_ms: f64,
    pub stutter_share: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Stutter {
    pub frame: u64,
    pub t_ms: f64,
    pub ms: f64,
    pub median_ms: f64,
}

pub fn percentile(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let n = sorted.len();
    let rank = (p * n as f64 / 100.0 - 1e-9).ceil().max(0.0) as usize;
    sorted[rank.clamp(1, n) - 1]
}

pub(crate) fn median(v: &mut [f64]) -> f64 {
    v.sort_by(f64::total_cmp);
    let n = v.len();
    if n % 2 == 1 {
        v[n / 2]
    } else {
        (v[n / 2 - 1] + v[n / 2]) / 2.0
    }
}

pub fn stutter_list(ft: &[f32]) -> Vec<Stutter> {
    let mut out = Vec::new();
    let mut win: Vec<f64> = Vec::with_capacity(STUTTER_WINDOW);
    let mut t = 0.0f64;
    for (i, &x) in ft.iter().enumerate() {
        let x = x as f64;
        if i >= STUTTER_MIN_HISTORY {
            win.clear();
            win.extend(
                ft[i.saturating_sub(STUTTER_WINDOW)..i]
                    .iter()
                    .map(|&x| x as f64),
            );
            let m = median(&mut win);
            if x > STUTTER_FACTOR * m && x - m >= STUTTER_MIN_EXTRA_MS {
                out.push(Stutter {
                    frame: i as u64 + 1,
                    t_ms: t,
                    ms: x,
                    median_ms: m,
                });
            }
        }
        t += x;
    }
    out
}

pub fn stutter_flags(ft: &[f32]) -> Vec<bool> {
    let mut out = vec![false; ft.len()];
    for s in stutter_list(ft) {
        out[s.frame as usize - 1] = true;
    }
    out
}

pub fn compute(ft: &[f32]) -> Stats {
    if ft.is_empty() {
        return Stats::default();
    }
    let n = ft.len();
    let mut sorted: Vec<f64> = ft.iter().map(|&x| x as f64).collect();
    let sum: f64 = sorted.iter().sum();
    sorted.sort_by(f64::total_cmp);
    let mean = sum / n as f64;
    let var = sorted.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / n as f64;
    let stutters = stutter_list(ft);
    let stutter_ms: f64 = stutters.iter().map(|s| s.ms).sum();
    let ratio = |x: f64| if sum > 0.0 { x / sum } else { 0.0 };
    let p99 = percentile(&sorted, 99.0);
    let p999 = percentile(&sorted, 99.9);
    Stats {
        frames: n as u64,
        duration_ms: sum,
        avg_fps: if sum > 0.0 {
            n as f64 * 1000.0 / sum
        } else {
            0.0
        },
        low1_fps: if p99 > 0.0 { 1000.0 / p99 } else { 0.0 },
        low01_fps: if p999 > 0.0 { 1000.0 / p999 } else { 0.0 },
        ft_avg: mean,
        ft_min: sorted[0],
        ft_max: sorted[n - 1],
        ft_p50: percentile(&sorted, 50.0),
        ft_p90: percentile(&sorted, 90.0),
        ft_p95: percentile(&sorted, 95.0),
        ft_p99: p99,
        ft_p999: p999,
        ft_stddev: var.sqrt(),
        stutters: stutters.len() as u64,
        stutter_ms,
        stutters_per_min: ratio(stutters.len() as f64 * 60_000.0),
        stutter_max_ms: stutters.iter().map(|s| s.ms).fold(0.0, f64::max),
        stutter_share: ratio(stutter_ms * 100.0),
    }
}

pub const CURVE_POINTS: [f64; 16] = [
    0.0, 10.0, 25.0, 50.0, 75.0, 90.0, 95.0, 97.0, 98.0, 99.0, 99.5, 99.7, 99.8, 99.9, 99.95, 100.0,
];

pub fn percentile_curve(ft: &[f32]) -> Vec<(f64, f64)> {
    let mut sorted: Vec<f64> = ft.iter().map(|&x| x as f64).collect();
    sorted.sort_by(f64::total_cmp);
    CURVE_POINTS
        .iter()
        .map(|&p| {
            (
                p,
                if sorted.is_empty() {
                    0.0
                } else {
                    percentile(&sorted, p.max(0.0001))
                },
            )
        })
        .collect()
}

pub fn fps_per_second(ft: &[f32]) -> Vec<f64> {
    let mut out = Vec::new();
    let mut t = 0.0f64;
    let mut count = 0u64;
    let mut bin_end = 1000.0;
    for &x in ft {
        t += x as f64;
        while t > bin_end {
            out.push(count as f64);
            count = 0;
            bin_end += 1000.0;
        }
        count += 1;
    }
    let rest = t - (bin_end - 1000.0);
    if count > 0 && rest > 0.0 {
        out.push(count as f64 * 1000.0 / rest);
    }
    out
}

pub fn decimate(ft: &[f32], buckets: usize) -> Vec<(f32, f32)> {
    if ft.is_empty() || buckets == 0 {
        return Vec::new();
    }
    let b = buckets.min(ft.len());
    (0..b)
        .map(|i| {
            let s = i * ft.len() / b;
            let e = ((i + 1) * ft.len() / b).max(s + 1);
            ft[s..e]
                .iter()
                .fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), &x| {
                    (lo.min(x), hi.max(x))
                })
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Delta {
    pub key: String,
    pub a: f64,
    pub b: f64,
    pub diff: f64,
    pub pct: Option<f64>,
    pub better: Option<String>,
}

pub fn deltas(a: &Stats, b: &Stats) -> Vec<Delta> {
    let rows: [(&str, f64, f64, i8); 13] = [
        ("avg_fps", a.avg_fps, b.avg_fps, 1),
        ("low1_fps", a.low1_fps, b.low1_fps, 1),
        ("low01_fps", a.low01_fps, b.low01_fps, 1),
        ("ft_avg", a.ft_avg, b.ft_avg, -1),
        ("ft_p50", a.ft_p50, b.ft_p50, -1),
        ("ft_p99", a.ft_p99, b.ft_p99, -1),
        ("ft_max", a.ft_max, b.ft_max, -1),
        ("ft_stddev", a.ft_stddev, b.ft_stddev, -1),
        ("stutters", a.stutters as f64, b.stutters as f64, -1),
        (
            "stutters_per_min",
            a.stutters_per_min,
            b.stutters_per_min,
            -1,
        ),
        ("stutter_max_ms", a.stutter_max_ms, b.stutter_max_ms, -1),
        ("stutter_share", a.stutter_share, b.stutter_share, -1),
        ("frames", a.frames as f64, b.frames as f64, 0),
    ];
    rows.iter()
        .map(|&(k, x, y, dir)| {
            let diff = y - x;
            Delta {
                key: k.into(),
                a: x,
                b: y,
                diff,
                pct: if x != 0.0 {
                    Some(diff / x * 100.0)
                } else {
                    None
                },
                better: if dir == 0 || diff.abs() < 1e-9 {
                    None
                } else if (diff > 0.0) == (dir > 0) {
                    Some("b".into())
                } else {
                    Some("a".into())
                },
            }
        })
        .collect()
}
