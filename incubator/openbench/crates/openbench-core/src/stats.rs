use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Stats {
    pub n: usize,
    pub mean: f64,
    pub min: f64,
    pub max: f64,
    pub median: f64,
    pub stdev: f64,
    pub cv_percent: f64,
}

pub fn summarize(xs: &[f64]) -> Option<Stats> {
    let xs: Vec<f64> = xs.iter().copied().filter(|x| x.is_finite()).collect();
    if xs.is_empty() {
        return None;
    }
    let n = xs.len();
    let mean = xs.iter().sum::<f64>() / n as f64;
    let var = if n > 1 {
        xs.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / (n - 1) as f64
    } else {
        0.0
    };
    let stdev = var.sqrt();
    let mut sorted = xs.clone();
    sorted.sort_by(f64::total_cmp);
    Some(Stats {
        n,
        mean,
        min: sorted[0],
        max: sorted[n - 1],
        median: percentile(&sorted, 50.0),
        stdev,
        cv_percent: if mean != 0.0 {
            stdev / mean.abs() * 100.0
        } else {
            0.0
        },
    })
}

pub fn percentile(sorted: &[f64], p: f64) -> f64 {
    match sorted.len() {
        0 => f64::NAN,
        1 => sorted[0],
        n => {
            let rank = (p / 100.0).clamp(0.0, 1.0) * (n - 1) as f64;
            let lo = rank.floor() as usize;
            let hi = rank.ceil() as usize;
            sorted[lo] + (sorted[hi] - sorted[lo]) * (rank - lo as f64)
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Bucket {
    pub le_us: f64,
    pub count: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Latency {
    pub count: u64,
    pub mean_us: f64,
    pub min_us: f64,
    pub max_us: f64,
    pub p50_us: f64,
    pub p95_us: f64,
    pub p99_us: f64,
    pub histogram: Vec<Bucket>,
}

pub fn bucket_edges() -> Vec<f64> {
    let mut v = vec![];
    let mut base = 1.0;
    while base <= 1_000_000.0 {
        for m in [1.0, 2.0, 5.0] {
            v.push(base * m);
        }
        base *= 10.0;
    }
    v.retain(|x| *x <= 1_000_000.0);
    v.push(f64::INFINITY);
    v
}

pub fn latency(ns: &mut [u64]) -> Option<Latency> {
    if ns.is_empty() {
        return None;
    }
    ns.sort_unstable();
    let us: Vec<f64> = ns.iter().map(|n| *n as f64 / 1000.0).collect();
    let edges = bucket_edges();
    let mut hist: Vec<Bucket> = edges
        .iter()
        .map(|e| Bucket {
            le_us: *e,
            count: 0,
        })
        .collect();
    let mut i = 0;
    for x in &us {
        while *x > edges[i] {
            i += 1;
        }
        hist[i].count += 1;
    }
    let first = hist.iter().position(|b| b.count > 0).unwrap_or(0);
    let last = hist.iter().rposition(|b| b.count > 0).unwrap_or(0);
    let hist = hist[first.saturating_sub(1)..=last].to_vec();
    Some(Latency {
        count: us.len() as u64,
        mean_us: us.iter().sum::<f64>() / us.len() as f64,
        min_us: us[0],
        max_us: us[us.len() - 1],
        p50_us: percentile(&us, 50.0),
        p95_us: percentile(&us, 95.0),
        p99_us: percentile(&us, 99.0),
        histogram: hist
            .into_iter()
            .map(|b| Bucket {
                le_us: if b.le_us.is_finite() { b.le_us } else { -1.0 },
                count: b.count,
            })
            .collect(),
    })
}

#[cfg(test)]
mod t {
    use super::*;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9 * b.abs().max(1.0)
    }

    #[test]
    fn summary_of_known_values() {
        let s = summarize(&[2.0, 4.0, 4.0, 4.0, 5.0, 5.0, 7.0, 9.0]).unwrap();
        assert_eq!(s.n, 8);
        assert!(close(s.mean, 5.0));
        assert!(close(s.stdev, (32.0f64 / 7.0).sqrt()));
        assert!(close(s.cv_percent, (32.0f64 / 7.0).sqrt() / 5.0 * 100.0));
        assert_eq!((s.min, s.max), (2.0, 9.0));
        assert!(close(s.median, 4.5));
    }

    #[test]
    fn single_value_and_empty() {
        let s = summarize(&[3.5]).unwrap();
        assert_eq!((s.n, s.mean, s.stdev, s.cv_percent), (1, 3.5, 0.0, 0.0));
        assert!(summarize(&[]).is_none());
        assert!(summarize(&[f64::NAN]).is_none());
        assert_eq!(summarize(&[1.0, f64::INFINITY, 3.0]).unwrap().n, 2);
    }

    #[test]
    fn percentiles_interpolate() {
        let v: Vec<f64> = (1..=100).map(|x| x as f64).collect();
        assert!(close(percentile(&v, 50.0), 50.5));
        assert!(close(percentile(&v, 99.0), 99.01));
        assert!(close(percentile(&v, 0.0), 1.0));
        assert!(close(percentile(&v, 100.0), 100.0));
        assert!(close(percentile(&[7.0], 95.0), 7.0));
    }

    #[test]
    fn latency_histogram_counts_every_sample() {
        let mut ns: Vec<u64> = (0..1000).map(|i| 1000 + i * 37).collect();
        ns.push(3_000_000_000);
        let l = latency(&mut ns).unwrap();
        assert_eq!(l.count, 1001);
        assert_eq!(l.histogram.iter().map(|b| b.count).sum::<u64>(), 1001);
        assert_eq!(l.histogram.last().unwrap().le_us, -1.0);
        assert!(l.p50_us > 10.0 && l.p50_us < 30.0, "{}", l.p50_us);
        assert!(l.min_us == 1.0 && l.max_us == 3_000_000.0);
        let edges = bucket_edges();
        assert_eq!(&edges[..4], &[1.0, 2.0, 5.0, 10.0]);
        assert!(latency(&mut []).is_none());
    }
}
