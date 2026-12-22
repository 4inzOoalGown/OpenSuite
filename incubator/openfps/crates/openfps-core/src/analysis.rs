use crate::stats::{self, median, Delta};
use crate::store::{Session, Summary};
use crate::telemetry::{Sample, SystemInfo};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const GPU_HIGH: f64 = 95.0;
pub const GPU_ROOM: f64 = 85.0;
pub const CORE_HIGH: f64 = 90.0;
pub const CORE_ROOM: f64 = 80.0;
pub const STEADY_BAND: f64 = 0.10;
pub const STEADY_SHARE: f64 = 90.0;
pub const MIN_LOAD_SAMPLES: usize = 5;
pub const LENGTH_FACTOR: f64 = 2.0;
pub const SPREAD_FACTOR: f64 = 2.0;
pub const SPREAD_MIN_RUNS: usize = 3;

pub fn is_mangohud(source: &str) -> bool {
    source.starts_with("mangohud")
}

pub fn stutters_unavailable(source: &str) -> Option<String> {
    is_mangohud(source).then(|| "mangohud_rows".to_string())
}

pub fn deltas(a: &Session, b: &Session) -> Vec<Delta> {
    let known = a.stutters_unavailable.is_none() && b.stutters_unavailable.is_none();
    let any = a.stats.stutters > 0 && b.stats.stutters > 0;
    stats::deltas(&a.stats, &b.stats)
        .into_iter()
        .filter(|d| known || !d.key.starts_with("stutter"))
        .filter(|d| any || d.key != "stutter_max_ms")
        .collect()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Bottleneck {
    pub verdict: String,
    pub reason: String,
    pub samples: usize,
    pub gpu: Option<f64>,
    pub core: Option<f64>,
    pub steady: Option<f64>,
}

pub fn bottleneck(source: &str, ft: &[f32], samples: &[Sample]) -> Bottleneck {
    let mut pairs: Vec<(f64, f64)> = samples
        .iter()
        .filter_map(|s| {
            let core = s.cores.iter().copied().reduce(f32::max)? as f64;
            Some((s.gpu_util? as f64, core))
        })
        .filter(|(g, c)| g.is_finite() && c.is_finite())
        .collect();
    let n = pairs.len();
    let mut out = Bottleneck {
        verdict: "unclear".into(),
        reason: "missing".into(),
        samples: n,
        gpu: None,
        core: None,
        steady: None,
    };
    if n == 0 {
        return out;
    }
    let mut cores: Vec<f64> = pairs.iter().map(|p| p.1).collect();
    let mut gpus: Vec<f64> = pairs.drain(..).map(|p| p.0).collect();
    let (gpu, core) = (median(&mut gpus), median(&mut cores));
    out.gpu = Some(gpu);
    out.core = Some(core);
    if !is_mangohud(source) && !ft.is_empty() {
        let mid = median(&mut ft.iter().map(|&x| x as f64).collect::<Vec<_>>());
        let near = ft
            .iter()
            .filter(|&&x| (x as f64 - mid).abs() <= STEADY_BAND * mid)
            .count();
        out.steady = Some(near as f64 * 100.0 / ft.len() as f64);
    }
    let (verdict, reason) = if n < MIN_LOAD_SAMPLES || n * 2 < samples.len() {
        ("unclear", "few")
    } else if gpu >= GPU_HIGH {
        ("gpu", "gpu")
    } else if gpu < GPU_ROOM && core >= CORE_HIGH {
        ("cpu", "cpu")
    } else if gpu < GPU_ROOM && core < CORE_ROOM && out.steady.is_some_and(|s| s >= STEADY_SHARE) {
        ("limit", "limit")
    } else {
        ("unclear", "between")
    };
    out.verdict = verdict.into();
    out.reason = reason.into();
    out
}

#[derive(Debug, Clone, PartialEq)]
pub struct Run {
    pub summary: Summary,
    pub system: Option<SystemInfo>,
}

pub fn run_of(s: &Session) -> Run {
    Run {
        summary: s.summary.clone(),
        system: s.system.clone(),
    }
}

pub fn game_key(app: &str) -> String {
    app.trim().to_lowercase()
}

fn differs(a: &str, b: &str) -> bool {
    let (a, b) = (a.trim(), b.trim());
    !a.is_empty() && !b.is_empty() && !a.eq_ignore_ascii_case(b)
}

pub fn hints(a: &Run, b: &Run) -> Vec<String> {
    let mut out = Vec::new();
    let family = |r: &Run| r.summary.source.split('_').next().map(str::to_string);
    if game_key(&a.summary.app) != game_key(&b.summary.app) {
        out.push("game".to_string());
    }
    if family(a) != family(b) {
        out.push("source".to_string());
    }
    let (x, y) = (a.summary.duration_ms, b.summary.duration_ms);
    if x.max(y) >= LENGTH_FACTOR * x.min(y) {
        out.push("length".to_string());
    }
    if let (Some(x), Some(y)) = (&a.system, &b.system) {
        if differs(
            x.driver.as_deref().unwrap_or(""),
            y.driver.as_deref().unwrap_or(""),
        ) {
            out.push("driver".to_string());
        }
        if differs(&x.cpu, &y.cpu) || differs(&x.gpus.join(", "), &y.gpus.join(", ")) {
            out.push("hardware".to_string());
        }
    }
    out
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Spread {
    pub runs: usize,
    pub mean: f64,
    pub sd: f64,
    pub cv: Option<f64>,
    pub diff: Option<f64>,
    pub limit: Option<f64>,
    pub within: Option<bool>,
}

fn mean_sd(v: &[f64]) -> (f64, f64) {
    let n = v.len() as f64;
    let mean = v.iter().sum::<f64>() / n;
    let var = v.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / (n - 1.0);
    (mean, var.sqrt())
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Spreads {
    pub avg_fps: Spread,
    pub low1_fps: Spread,
}

fn spread(all: &[f64], earlier: &[f64], pair: Option<(f64, f64)>) -> Spread {
    let (mean, sd) = mean_sd(all);
    let diff = pair.map(|(a, b)| b - a);
    let limit = diff.map(|_| SPREAD_FACTOR * mean_sd(earlier).1);
    Spread {
        runs: all.len(),
        mean,
        sd,
        cv: (mean > 0.0).then(|| sd / mean * 100.0),
        diff,
        limit,
        within: diff.zip(limit).map(|(d, l)| d.abs() <= l),
    }
}

fn spreads(later: &Run, other: Option<&Run>, runs: &[&Run]) -> Option<Spreads> {
    let set: Vec<&Run> = runs
        .iter()
        .copied()
        .filter(|r| hints(r, later).is_empty())
        .collect();
    if set.len() < SPREAD_MIN_RUNS {
        return None;
    }
    let pair = other.filter(|o| set.iter().any(|r| r.summary.id == o.summary.id));
    let of = |f: fn(&Summary) -> f64| {
        let all: Vec<f64> = set.iter().map(|r| f(&r.summary)).collect();
        let earlier: Vec<f64> = set
            .iter()
            .filter(|r| r.summary.id != later.summary.id)
            .map(|r| f(&r.summary))
            .collect();
        spread(
            &all,
            &earlier,
            pair.map(|p| (f(&p.summary), f(&later.summary))),
        )
    };
    Some(Spreads {
        avg_fps: of(|s| s.avg_fps),
        low1_fps: of(|s| s.low1_fps),
    })
}

pub fn pair_spread(a: i64, b: i64, runs: &[Run]) -> Option<Spreads> {
    let find = |id: i64| runs.iter().position(|r| r.summary.id == id);
    let (i, j) = (find(a)?, find(b)?);
    if i == j {
        return None;
    }
    let (first, later) = (&runs[i.min(j)], &runs[i.max(j)]);
    let all: Vec<&Run> = runs.iter().collect();
    spreads(later, Some(first), &all).filter(|s| s.avg_fps.diff.is_some())
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct GameRun {
    pub id: i64,
    pub name: String,
    pub source: String,
    pub started_ms: i64,
    pub duration_ms: f64,
    pub avg_fps: f64,
    pub low1_fps: f64,
    pub sampled: bool,
    pub synthetic: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Game {
    pub key: String,
    pub app: String,
    pub name: Option<String>,
    pub best_avg: f64,
    pub latest_avg: f64,
    pub best_low1: f64,
    pub latest_low1: f64,
    pub runs: Vec<GameRun>,
    pub hints: Vec<String>,
    pub spread: Option<Spreads>,
}

pub fn games(runs: &[Run], names: &BTreeMap<String, String>) -> Vec<Game> {
    let mut groups: BTreeMap<String, Vec<&Run>> = BTreeMap::new();
    for r in runs {
        groups.entry(game_key(&r.summary.app)).or_default().push(r);
    }
    let mut out: Vec<Game> = groups
        .into_iter()
        .filter_map(|(key, list)| {
            let last = *list.last()?;
            let prev = list.len().checked_sub(2).map(|i| list[i]);
            let best =
                |f: fn(&Summary) -> f64| list.iter().map(|r| f(&r.summary)).fold(0.0, f64::max);
            Some(Game {
                name: names.get(&key).cloned(),
                app: last.summary.app.trim().to_string(),
                best_avg: best(|s| s.avg_fps),
                latest_avg: last.summary.avg_fps,
                best_low1: best(|s| s.low1_fps),
                latest_low1: last.summary.low1_fps,
                hints: prev.map(|p| hints(p, last)).unwrap_or_default(),
                spread: spreads(last, prev, &list),
                runs: list
                    .iter()
                    .map(|r| GameRun {
                        id: r.summary.id,
                        name: r.summary.name.clone(),
                        source: r.summary.source.clone(),
                        started_ms: r.summary.started_ms,
                        duration_ms: r.summary.duration_ms,
                        avg_fps: r.summary.avg_fps,
                        low1_fps: r.summary.low1_fps,
                        sampled: r.summary.sampled,
                        synthetic: r.summary.synthetic,
                    })
                    .collect(),
                key,
            })
        })
        .collect();
    out.sort_by_key(|g| std::cmp::Reverse(g.runs.last().map(|r| r.started_ms)));
    out
}
