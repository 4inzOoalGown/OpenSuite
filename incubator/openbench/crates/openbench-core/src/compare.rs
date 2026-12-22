use crate::run::RunResult;
use crate::stats::{percentile, summarize, Stats};
use crate::tests::TestId;
use serde::{Deserialize, Serialize};

pub const MIN_SAMPLES: usize = 3;
pub const MIN_EFFECT_PERCENT: f64 = 3.0;
pub const CONFIDENCE_PERCENT: f64 = 95.0;
pub const RULE_VERSION: u32 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    Better,
    Worse,
    Noise,
    Insufficient,
    Missing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Basis {
    Runs,
    Repetitions,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Row {
    pub id: TestId,
    pub unit: String,
    pub higher_is_better: bool,
    pub basis: Option<Basis>,
    pub base_runs: usize,
    pub other_runs: usize,
    pub base: Option<Stats>,
    pub other: Option<Stats>,
    pub base_iqr: Option<[f64; 2]>,
    pub other_iqr: Option<[f64; 2]>,
    pub delta_percent: Option<f64>,
    pub ci_percent: Option<[f64; 2]>,
    pub verdict: Verdict,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Warning {
    pub code: String,
    pub base: String,
    pub other: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Rule {
    pub version: u32,
    pub min_samples: usize,
    pub min_effect_percent: f64,
    pub confidence_percent: f64,
}

pub fn rule() -> Rule {
    Rule {
        version: RULE_VERSION,
        min_samples: MIN_SAMPLES,
        min_effect_percent: MIN_EFFECT_PERCENT,
        confidence_percent: CONFIDENCE_PERCENT,
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Comparison {
    pub base: Vec<String>,
    pub other: Vec<String>,
    pub rule: Rule,
    pub rows: Vec<Row>,
    pub warnings: Vec<Warning>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Assessment {
    pub base: Stats,
    pub other: Stats,
    pub base_iqr: [f64; 2],
    pub other_iqr: [f64; 2],
    pub delta_percent: Option<f64>,
    pub ci_percent: Option<[f64; 2]>,
    pub verdict: Verdict,
}

const T975: [f64; 30] = [
    12.706, 4.303, 3.182, 2.776, 2.571, 2.447, 2.365, 2.306, 2.262, 2.228, 2.201, 2.179, 2.160,
    2.145, 2.131, 2.120, 2.110, 2.101, 2.093, 2.086, 2.080, 2.074, 2.069, 2.064, 2.060, 2.056,
    2.052, 2.048, 2.045, 2.042,
];

pub fn t_975(df: f64) -> f64 {
    if !df.is_finite() {
        return 1.960;
    }
    let d = df.floor().max(1.0);
    if d <= 30.0 {
        return T975[d as usize - 1];
    }
    let pts = [(30.0, 2.042), (40.0, 2.021), (60.0, 2.000), (120.0, 1.980)];
    for w in pts.windows(2) {
        let ((d0, t0), (d1, t1)) = (w[0], w[1]);
        if d <= d1 {
            let f = (1.0 / d0 - 1.0 / d) / (1.0 / d0 - 1.0 / d1);
            return t0 + (t1 - t0) * f;
        }
    }
    let f = 1.0 - 120.0 / d;
    1.980 + (1.960 - 1.980) * f
}

fn iqr(xs: &[f64]) -> [f64; 2] {
    let mut s: Vec<f64> = xs.iter().copied().filter(|x| x.is_finite()).collect();
    s.sort_by(f64::total_cmp);
    [percentile(&s, 25.0), percentile(&s, 75.0)]
}

pub fn assess(base: &[f64], other: &[f64], higher_is_better: bool) -> Option<Assessment> {
    let (b, o) = (summarize(base)?, summarize(other)?);
    let (bq, oq) = (iqr(base), iqr(other));
    let mut a = Assessment {
        base_iqr: bq,
        other_iqr: oq,
        delta_percent: None,
        ci_percent: None,
        verdict: Verdict::Insufficient,
        base: b.clone(),
        other: o.clone(),
    };
    if b.mean == 0.0 {
        a.verdict = Verdict::Missing;
        return Some(a);
    }
    let delta = (o.mean - b.mean) / b.mean.abs() * 100.0;
    a.delta_percent = delta.is_finite().then_some(delta);
    if b.n < MIN_SAMPLES || o.n < MIN_SAMPLES {
        return Some(a);
    }
    let (vb, vo) = (b.stdev.powi(2) / b.n as f64, o.stdev.powi(2) / o.n as f64);
    let se = (vb + vo).sqrt();
    let df = if se > 0.0 {
        (vb + vo).powi(2) / (vb.powi(2) / (b.n - 1) as f64 + vo.powi(2) / (o.n - 1) as f64)
    } else {
        f64::INFINITY
    };
    let half = t_975(df) * se / b.mean.abs() * 100.0;
    let ci = [delta - half, delta + half];
    a.ci_percent = Some(ci);
    let up = ci[0] > MIN_EFFECT_PERCENT && oq[0] > bq[1];
    let down = ci[1] < -MIN_EFFECT_PERCENT && oq[1] < bq[0];
    a.verdict = if up == down {
        Verdict::Noise
    } else if up == higher_is_better {
        Verdict::Better
    } else {
        Verdict::Worse
    };
    Some(a)
}

fn stats_of<'a>(runs: &'a [&'a RunResult], id: TestId) -> Vec<&'a crate::run::TestResult> {
    runs.iter()
        .filter_map(|r| r.tests.iter().find(|t| t.id == id && t.stats.is_some()))
        .collect()
}

fn samples(tests: &[&crate::run::TestResult], basis: Basis) -> Vec<f64> {
    match basis {
        Basis::Runs => tests
            .iter()
            .filter_map(|t| t.stats.as_ref().map(|s| s.mean))
            .collect(),
        Basis::Repetitions => tests
            .iter()
            .flat_map(|t| t.samples.iter().map(|s| s.value))
            .filter(|v| v.is_finite())
            .collect(),
    }
}

fn row(base: &[&RunResult], other: &[&RunResult], id: TestId) -> Row {
    let (bt, ot) = (stats_of(base, id), stats_of(other, id));
    let mut r = Row {
        id,
        unit: id.unit().into(),
        higher_is_better: id.higher_is_better(),
        basis: None,
        base_runs: bt.len(),
        other_runs: ot.len(),
        base: None,
        other: None,
        base_iqr: None,
        other_iqr: None,
        delta_percent: None,
        ci_percent: None,
        verdict: Verdict::Missing,
    };
    if bt.is_empty() || ot.is_empty() {
        let single = |t: &[&crate::run::TestResult]| match t {
            [one] => one.stats.clone(),
            _ => summarize(&samples(t, Basis::Runs)),
        };
        r.base = single(&bt);
        r.other = single(&ot);
        return r;
    }
    let basis = if bt.len() >= MIN_SAMPLES && ot.len() >= MIN_SAMPLES {
        Basis::Runs
    } else {
        Basis::Repetitions
    };
    r.basis = Some(basis);
    if let Some(a) = assess(
        &samples(&bt, basis),
        &samples(&ot, basis),
        r.higher_is_better,
    ) {
        r.base = Some(a.base);
        r.other = Some(a.other);
        r.base_iqr = Some(a.base_iqr);
        r.other_iqr = Some(a.other_iqr);
        r.delta_percent = a.delta_percent;
        r.ci_percent = a.ci_percent;
        r.verdict = a.verdict;
    }
    r
}

fn distinct(runs: &[&RunResult], f: &dyn Fn(&RunResult) -> String) -> Vec<String> {
    let mut v: Vec<String> = runs.iter().map(|r| f(r)).collect();
    v.sort();
    v.dedup();
    v
}

pub fn methodology_family(version: &str) -> &str {
    match version {
        "1.0" | "1.1" => "1",
        other => other,
    }
}

pub fn compare(a: &RunResult, b: &RunResult) -> Comparison {
    compare_sets(&[a], &[b])
}

pub fn compare_sets(base: &[&RunResult], other: &[&RunResult]) -> Comparison {
    let mut ids: Vec<TestId> = base
        .iter()
        .chain(other.iter())
        .flat_map(|r| r.tests.iter().map(|t| t.id))
        .collect();
    ids.sort();
    ids.dedup();
    let rows = ids.into_iter().map(|id| row(base, other, id)).collect();
    let mut warnings = vec![];
    let versions = |x: &[&RunResult]| distinct(x, &|r| r.methodology_version.clone());
    let every = [base, other].concat();
    if distinct(&every, &|r| {
        methodology_family(&r.methodology_version).into()
    })
    .len()
        > 1
    {
        warnings.push(Warning {
            code: "methodology".into(),
            base: versions(base).join(", "),
            other: versions(other).join(", "),
        });
    }
    let mut w = |code: &str, f: &dyn Fn(&RunResult) -> String| {
        let (x, y) = (distinct(base, f), distinct(other, f));
        let mut all = [x.clone(), y.clone()].concat();
        all.sort();
        all.dedup();
        if all.len() > 1 {
            warnings.push(Warning {
                code: code.into(),
                base: x.join(", "),
                other: y.join(", "),
            })
        }
    };
    w("cpu", &|r| r.system.cpu_model.clone());
    w("threads", &|r| r.threads.to_string());
    w("build", &|r| r.build.clone());
    w("os", &|r| {
        format!("{} {}", r.system.os_name, r.system.os_version)
    });
    w("work", &|r| r.config.work_divisor.to_string());
    w("memory", &|r| r.config.memory_mib.to_string());
    let io = |r: &RunResult| {
        r.storage
            .as_ref()
            .and_then(|s| s.io.as_ref())
            .map(|i| format!("{:?}", i.mode).to_lowercase())
            .unwrap_or_default()
    };
    let with_io: Vec<&RunResult> = base
        .iter()
        .chain(other.iter())
        .copied()
        .filter(|r| !io(r).is_empty())
        .collect();
    if with_io.len() == base.len() + other.len() {
        w("io_mode", &io);
        let st = |r: &RunResult| {
            r.storage
                .as_ref()
                .map(|s| {
                    format!(
                        "{} MiB · {} s · {}",
                        s.file_mib,
                        s.random_seconds,
                        s.target
                            .as_ref()
                            .and_then(|t| t.mount_point.clone())
                            .unwrap_or_default()
                    )
                })
                .unwrap_or_default()
        };
        w("storage", &st);
    }
    let oc = |r: &RunResult| format!("{:?}", r.outcome).to_lowercase();
    if base
        .iter()
        .chain(other.iter())
        .any(|r| oc(r) != "completed")
    {
        warnings.push(Warning {
            code: "outcome".into(),
            base: distinct(base, &oc).join(", "),
            other: distinct(other, &oc).join(", "),
        });
    }
    Comparison {
        base: base.iter().map(|r| r.id.clone()).collect(),
        other: other.iter().map(|r| r.id.clone()).collect(),
        rule: rule(),
        rows,
        warnings,
    }
}

#[cfg(test)]
mod t {
    use super::*;

    fn v(a: &[f64], b: &[f64], hib: bool) -> Verdict {
        assess(a, b, hib).unwrap().verdict
    }

    #[test]
    fn clear_improvement_and_regression() {
        let base = [100.0, 101.0, 99.0, 100.5, 99.5];
        let faster = [120.0, 121.0, 119.0, 120.5, 119.5];
        assert_eq!(v(&base, &faster, true), Verdict::Better);
        assert_eq!(v(&base, &faster, false), Verdict::Worse);
        assert_eq!(v(&faster, &base, true), Verdict::Worse);
        assert_eq!(v(&faster, &base, false), Verdict::Better);
        let a = assess(&base, &faster, true).unwrap();
        assert!((a.delta_percent.unwrap() - 20.0).abs() < 1e-9);
        let [lo, hi] = a.ci_percent.unwrap();
        assert!(
            lo > 18.0 && lo < 20.0 && hi > 20.0 && hi < 22.0,
            "{lo} {hi}"
        );
        assert_eq!(a.base_iqr, [99.5, 100.5]);
    }

    #[test]
    fn noisy_overlap_is_within_noise() {
        let base = [100.0, 130.0, 85.0];
        let other = [125.0, 90.0, 140.0];
        let a = assess(&base, &other, true).unwrap();
        assert_eq!(a.verdict, Verdict::Noise);
        assert!(a.delta_percent.unwrap() > 5.0);
        let [lo, hi] = a.ci_percent.unwrap();
        assert!(lo < 0.0 && hi > 0.0);
        let tight = [100.0, 100.2, 99.8];
        let shifted = [101.0, 101.2, 100.8];
        assert_eq!(
            v(&tight, &shifted, true),
            Verdict::Noise,
            "below 3 % effect"
        );
    }

    #[test]
    fn overlapping_iqr_blocks_a_verdict() {
        let base = [
            100.0, 100.0, 100.0, 100.0, 100.0, 100.0, 120.0, 120.0, 120.0, 120.0, 120.0, 120.0,
        ];
        let other = [
            118.0, 118.0, 118.0, 118.0, 118.0, 118.0, 140.0, 140.0, 140.0, 140.0, 140.0, 140.0,
        ];
        let a = assess(&base, &other, true).unwrap();
        assert!(a.ci_percent.unwrap()[0] > MIN_EFFECT_PERCENT);
        assert!(a.other_iqr[0] <= a.base_iqr[1]);
        assert_eq!(a.verdict, Verdict::Noise);
    }

    #[test]
    fn too_few_samples() {
        let a = assess(&[100.0, 100.0], &[200.0, 201.0, 199.0], true).unwrap();
        assert_eq!(a.verdict, Verdict::Insufficient);
        assert!(a.ci_percent.is_none());
        assert!((a.delta_percent.unwrap() - 100.0).abs() < 1e-9);
        assert_eq!(v(&[1.0, 2.0, 3.0], &[50.0], true), Verdict::Insufficient);
        assert!(assess(&[], &[1.0, 2.0, 3.0], true).is_none());
    }

    #[test]
    fn identical_samples_without_spread() {
        assert_eq!(v(&[100.0; 3], &[100.0; 3], true), Verdict::Noise);
        assert_eq!(v(&[100.0; 3], &[110.0; 3], true), Verdict::Better);
        assert_eq!(v(&[100.0; 3], &[102.0; 3], true), Verdict::Noise);
    }

    #[test]
    fn t_quantiles() {
        assert_eq!(t_975(2.0), 4.303);
        assert_eq!(t_975(2.9), 4.303);
        assert_eq!(t_975(30.0), 2.042);
        assert!((t_975(40.0) - 2.021).abs() < 1e-9);
        assert!(t_975(50.0) < 2.021 && t_975(50.0) > 2.000);
        assert!((t_975(1e9) - 1.960).abs() < 1e-3);
        assert_eq!(t_975(f64::INFINITY), 1.960);
        assert_eq!(t_975(0.3), 12.706);
    }
}
