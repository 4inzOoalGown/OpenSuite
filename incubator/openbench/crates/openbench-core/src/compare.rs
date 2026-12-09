use crate::run::RunResult;
use crate::stats::Stats;
use crate::tests::TestId;
use serde::{Deserialize, Serialize};

pub const MIN_NOISE_PERCENT: f64 = 3.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    Better,
    Worse,
    Noise,
    Missing,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Row {
    pub id: TestId,
    pub unit: String,
    pub higher_is_better: bool,
    pub base: Option<Stats>,
    pub other: Option<Stats>,
    pub delta_percent: Option<f64>,
    pub threshold_percent: Option<f64>,
    pub verdict: Verdict,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Warning {
    pub code: String,
    pub base: String,
    pub other: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Comparison {
    pub base: String,
    pub other: String,
    pub rows: Vec<Row>,
    pub warnings: Vec<Warning>,
}

pub fn verdict(base: &Stats, other: &Stats, higher_is_better: bool) -> (f64, f64, Verdict) {
    let delta = (other.mean - base.mean) / base.mean * 100.0;
    let threshold = MIN_NOISE_PERCENT.max(2.0 * base.cv_percent.max(other.cv_percent));
    let v = if !delta.is_finite() || delta.abs() <= threshold {
        Verdict::Noise
    } else if (delta > 0.0) == higher_is_better {
        Verdict::Better
    } else {
        Verdict::Worse
    };
    (delta, threshold, v)
}

pub fn compare(a: &RunResult, b: &RunResult) -> Comparison {
    let mut ids: Vec<TestId> = a.tests.iter().chain(b.tests.iter()).map(|t| t.id).collect();
    ids.sort();
    ids.dedup();
    let find = |r: &RunResult, id: TestId| {
        r.tests
            .iter()
            .find(|t| t.id == id)
            .and_then(|t| t.stats.clone())
    };
    let rows = ids
        .into_iter()
        .map(|id| {
            let (x, y) = (find(a, id), find(b, id));
            let (d, th, v) = match (&x, &y) {
                (Some(x), Some(y)) if x.mean != 0.0 => {
                    let (d, th, v) = verdict(x, y, id.higher_is_better());
                    (Some(d), Some(th), v)
                }
                _ => (None, None, Verdict::Missing),
            };
            Row {
                id,
                unit: id.unit().into(),
                higher_is_better: id.higher_is_better(),
                base: x,
                other: y,
                delta_percent: d,
                threshold_percent: th,
                verdict: v,
            }
        })
        .collect();
    let mut warnings = vec![];
    let mut w = |code: &str, x: String, y: String| {
        if x != y {
            warnings.push(Warning {
                code: code.into(),
                base: x,
                other: y,
            })
        }
    };
    w(
        "methodology",
        a.methodology_version.clone(),
        b.methodology_version.clone(),
    );
    w(
        "cpu",
        a.system.cpu_model.clone(),
        b.system.cpu_model.clone(),
    );
    w("threads", a.threads.to_string(), b.threads.to_string());
    w("build", a.build.clone(), b.build.clone());
    w(
        "os",
        format!("{} {}", a.system.os_name, a.system.os_version),
        format!("{} {}", b.system.os_name, b.system.os_version),
    );
    w(
        "work",
        a.config.work_divisor.to_string(),
        b.config.work_divisor.to_string(),
    );
    w(
        "memory",
        a.config.memory_mib.to_string(),
        b.config.memory_mib.to_string(),
    );
    let io = |r: &RunResult| {
        r.storage
            .as_ref()
            .and_then(|s| s.io.as_ref())
            .map(|i| format!("{:?}", i.mode).to_lowercase())
            .unwrap_or_default()
    };
    if !io(a).is_empty() && !io(b).is_empty() {
        w("io_mode", io(a), io(b));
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
        w("storage", st(a), st(b));
    }
    let oc = |r: &RunResult| format!("{:?}", r.outcome).to_lowercase();
    if oc(a) != "completed" || oc(b) != "completed" {
        warnings.push(Warning {
            code: "outcome".into(),
            base: oc(a),
            other: oc(b),
        });
    }
    Comparison {
        base: a.id.clone(),
        other: b.id.clone(),
        rows,
        warnings,
    }
}

#[cfg(test)]
mod t {
    use super::*;
    use crate::stats::summarize;

    #[test]
    fn verdicts_respect_direction_and_noise() {
        let base = summarize(&[100.0, 101.0, 99.0]).unwrap();
        let faster = summarize(&[120.0, 121.0, 119.0]).unwrap();
        let same = summarize(&[101.0, 102.0, 100.0]).unwrap();
        assert_eq!(verdict(&base, &faster, true).2, Verdict::Better);
        assert_eq!(verdict(&base, &faster, false).2, Verdict::Worse);
        assert_eq!(verdict(&base, &same, true).2, Verdict::Noise);
        let (d, th, _) = verdict(&base, &faster, true);
        assert!((d - 20.0).abs() < 1e-9);
        assert_eq!(th, 3.0);
        let noisy = summarize(&[80.0, 120.0, 100.0]).unwrap();
        let (_, th, v) = verdict(&base, &noisy, true);
        assert!(th > 30.0);
        assert_eq!(v, Verdict::Noise);
    }
}
