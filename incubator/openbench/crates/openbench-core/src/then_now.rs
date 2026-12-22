use crate::compare::{self, Comparison, Row, Verdict, Warning};
use crate::history::{self, Summary};
use crate::run::{Outcome, RunResult, TestStatus};
use crate::storage::IoMode;
use crate::tests::{Category, TestId};
use serde::{Deserialize, Serialize};
use std::path::Path;

pub const TEMP_DELTA_C: f32 = 5.0;
pub const HIGH_LOAD_PERCENT: f32 = 20.0;
pub const DISK_DELTA_PERCENT: f64 = 5.0;
pub const RAM_DELTA_PERCENT: f64 = 5.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    NoReference,
    IsReference,
    Older,
    NotCompleted,
    NotComparable,
    Compared,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Change {
    Same,
    Faster,
    Slower,
    PartlyFaster,
    PartlySlower,
    Mixed,
    Insufficient,
    Missing,
    NotComparable,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Area {
    pub category: Option<Category>,
    pub change: Change,
    pub tests: usize,
    pub faster: usize,
    pub slower: usize,
    pub insufficient: usize,
    pub blocked: Vec<Warning>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FactState {
    Differs,
    Alike,
    NotRecorded,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum FactValue {
    Number(f64),
    Text(String),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Fact {
    pub code: String,
    pub state: FactState,
    pub reference: Option<FactValue>,
    pub run: Option<FactValue>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Point {
    pub run: String,
    pub started: u64,
    pub label: Option<String>,
    pub app_version: String,
    pub n: usize,
    pub mean: f64,
    pub min: f64,
    pub max: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Trend {
    pub id: TestId,
    pub unit: String,
    pub higher_is_better: bool,
    pub points: Vec<Point>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ThenNow {
    pub run: Summary,
    pub reference: Option<Summary>,
    pub status: Status,
    pub blocked: Vec<Warning>,
    pub overall: Option<Area>,
    pub areas: Vec<Area>,
    pub comparison: Option<Comparison>,
    pub facts: Vec<Fact>,
    pub trend: Vec<Trend>,
    pub trend_runs: usize,
    pub trend_skipped: usize,
}

type Key<'a> = (&'a str, &'a dyn Fn(&RunResult) -> String);

fn differing(a: &RunResult, b: &RunResult, keys: &[Key]) -> Vec<Warning> {
    keys.iter()
        .filter_map(|(code, f)| {
            let (x, y) = (f(a), f(b));
            (x != y).then(|| Warning {
                code: (*code).into(),
                base: x,
                other: y,
            })
        })
        .collect()
}

pub fn run_differences(a: &RunResult, b: &RunResult) -> Vec<Warning> {
    let mut v = differing(
        a,
        b,
        &[
            ("cpu", &|r| r.system.cpu_model.trim().to_string()),
            ("target", &|r| r.target.clone()),
            ("logical_threads", &|r| r.system.logical_threads.to_string()),
            ("profile", &|r| {
                format!("{:?}", r.config.profile).to_lowercase()
            }),
            ("threads", &|r| r.threads.to_string()),
            ("build", &|r| r.build.clone()),
            ("work", &|r| r.config.work_divisor.to_string()),
            ("memory", &|r| r.config.memory_mib.to_string()),
            ("warmup", &|r| r.config.warmup.to_string()),
        ],
    );
    let (x, y) = (&a.methodology_version, &b.methodology_version);
    if compare::methodology_family(x) != compare::methodology_family(y) {
        v.push(Warning {
            code: "methodology".into(),
            base: x.clone(),
            other: y.clone(),
        });
    }
    v
}

pub fn storage_differences(a: &RunResult, b: &RunResult) -> Vec<Warning> {
    if a.storage.is_none() || b.storage.is_none() {
        return vec![];
    }
    let st = |r: &RunResult| r.storage.clone();
    differing(
        a,
        b,
        &[
            ("io_mode", &|r| {
                match st(r).and_then(|s| s.io).map(|i| i.mode) {
                    Some(IoMode::Direct) => "direct",
                    Some(IoMode::Cached) => "cached",
                    None => "",
                }
                .into()
            }),
            ("storage", &|r| {
                st(r)
                    .map(|s| {
                        let mount = s.target.and_then(|t| t.mount_point).unwrap_or_default();
                        format!("{} MiB · {} s · {mount}", s.file_mib, s.random_seconds)
                    })
                    .unwrap_or_default()
            }),
        ],
    )
}

fn area(category: Option<Category>, rows: &[&Row], blocked: Vec<Warning>) -> Area {
    let count = |v: Verdict| rows.iter().filter(|r| r.verdict == v).count();
    let (faster, slower, insufficient) = (
        count(Verdict::Better),
        count(Verdict::Worse),
        count(Verdict::Insufficient),
    );
    let tests = rows.len() - count(Verdict::Missing);
    let change = if !blocked.is_empty() {
        Change::NotComparable
    } else if tests == 0 {
        Change::Missing
    } else if faster > 0 && slower > 0 {
        Change::Mixed
    } else if slower == tests {
        Change::Slower
    } else if faster == tests {
        Change::Faster
    } else if slower > 0 {
        Change::PartlySlower
    } else if faster > 0 {
        Change::PartlyFaster
    } else if insufficient > 0 {
        Change::Insufficient
    } else {
        Change::Same
    };
    Area {
        category,
        change,
        tests,
        faster,
        slower,
        insufficient,
        blocked,
    }
}

fn fact(
    code: &str,
    a: Option<FactValue>,
    b: Option<FactValue>,
    differs: impl Fn(&FactValue, &FactValue) -> bool,
) -> Fact {
    let state = match (&a, &b) {
        (Some(x), Some(y)) if differs(x, y) => FactState::Differs,
        (Some(_), Some(_)) => FactState::Alike,
        _ => FactState::NotRecorded,
    };
    Fact {
        code: code.into(),
        state,
        reference: a,
        run: b,
    }
}

fn numbers(f: impl Fn(f64, f64) -> bool) -> impl Fn(&FactValue, &FactValue) -> bool {
    move |a, b| match (a, b) {
        (FactValue::Number(x), FactValue::Number(y)) => f(*x, *y),
        _ => a != b,
    }
}

fn number(v: Option<f64>) -> Option<FactValue> {
    v.filter(|x| x.is_finite()).map(FactValue::Number)
}

fn text(v: Option<String>) -> Option<FactValue> {
    v.map(|s| s.trim().chars().take(120).collect::<String>())
        .filter(|s| !s.is_empty())
        .map(FactValue::Text)
}

pub fn facts(a: &RunResult, b: &RunResult) -> Vec<Fact> {
    let both = |f: &dyn Fn(&RunResult) -> Option<FactValue>| (f(a), f(b));
    let mut out = vec![];

    let (x, y) = both(&|r| {
        let f = r.facts.as_ref()?.power_source?;
        text(Some(format!("{f:?}").to_lowercase()))
    });
    out.push(fact("power_source", x, y, |a, b| a != b));

    let (x, y) = both(&|r| text(r.facts.as_ref()?.power_plan.clone()));
    out.push(fact("power_plan", x, y, |a, b| a != b));

    let (x, y) = both(&|r| number(r.facts.as_ref()?.cpu_load_percent.map(f64::from)));
    let high = f64::from(HIGH_LOAD_PERCENT);
    out.push(fact(
        "cpu_load",
        x,
        y,
        numbers(move |a, b| a >= high || b >= high),
    ));

    let (x, y) = both(&|r| number(r.thermal.max_c.map(f64::from)));
    let delta = f64::from(TEMP_DELTA_C);
    out.push(fact(
        "temperature",
        x,
        y,
        numbers(move |a, b| (a - b).abs() >= delta),
    ));

    let (x, y) = both(&|r| text(Some(r.app_version.clone())));
    out.push(fact("app_version", x, y, |a, b| a != b));

    let (x, y) = both(&|r| {
        text(Some(format!(
            "{} {}",
            r.system.os_name, r.system.os_version
        )))
    });
    out.push(fact("os", x, y, |a, b| a != b));

    let (x, y) = both(&|r| text(Some(r.system.kernel.clone())));
    out.push(fact("kernel", x, y, |a, b| a != b));

    let (x, y) = both(&|r| number(Some(r.system.ram_total as f64)));
    out.push(fact(
        "ram_total",
        x,
        y,
        numbers(|a, b| (a - b).abs() * 100.0 > a.max(b) * RAM_DELTA_PERCENT),
    ));

    if a.storage.is_some() && b.storage.is_some() {
        let disk = |r: &RunResult| r.system.storage.clone();
        let total = [a, b]
            .into_iter()
            .filter_map(|r| disk(r)?.total)
            .max()
            .unwrap_or(0) as f64;
        let (x, y) = both(&|r| number(disk(r)?.available.map(|v| v as f64)));
        out.push(fact(
            "free_disk",
            x,
            y,
            numbers(move |a, b| (a - b).abs() * 100.0 >= total.max(1.0) * DISK_DELTA_PERCENT),
        ));
        let (x, y) = both(&|r| {
            let s = disk(r)?;
            let v = [s.device, s.file_system];
            text(Some(
                v.into_iter().flatten().collect::<Vec<_>>().join(" · "),
            ))
        });
        out.push(fact("drive", x, y, |a, b| a != b));
    }
    out
}

pub fn pick<'a>(run: &RunResult, refs: &'a [RunResult]) -> Option<&'a RunResult> {
    refs.iter()
        .filter(|r| run_differences(r, run).is_empty())
        .max_by_key(|r| r.started)
        .or_else(|| refs.iter().max_by_key(|r| r.started))
}

fn trend(run: &RunResult, all: &[RunResult]) -> (Vec<Trend>, usize, usize) {
    let mut runs: Vec<&RunResult> = all
        .iter()
        .filter(|r| r.outcome == Outcome::Completed && run_differences(r, run).is_empty())
        .collect();
    runs.sort_by(|a, b| a.started.cmp(&b.started).then(a.id.cmp(&b.id)));
    let trends = TestId::ALL
        .into_iter()
        .filter_map(|id| {
            let points: Vec<Point> = runs
                .iter()
                .filter(|r| {
                    id.category() != Category::Storage || storage_differences(r, run).is_empty()
                })
                .filter_map(|r| {
                    let t = r
                        .tests
                        .iter()
                        .find(|t| t.id == id && t.status == TestStatus::Completed)?;
                    let s = t.stats.as_ref()?;
                    Some(Point {
                        run: r.id.clone(),
                        started: r.started,
                        label: r.label.clone(),
                        app_version: r.app_version.clone(),
                        n: s.n,
                        mean: s.mean,
                        min: s.min,
                        max: s.max,
                    })
                })
                .collect();
            (!points.is_empty()).then(|| Trend {
                id,
                unit: id.unit().into(),
                higher_is_better: id.higher_is_better(),
                points,
            })
        })
        .collect();
    (trends, runs.len(), all.len() - runs.len())
}

pub fn evaluate(run: &RunResult, refs: &[RunResult], all: &[RunResult]) -> ThenNow {
    let reference = pick(run, refs);
    let (trend, trend_runs, trend_skipped) = trend(run, all);
    let mut out = ThenNow {
        run: history::summary(run),
        reference: reference.map(history::summary),
        status: Status::NoReference,
        blocked: vec![],
        overall: None,
        areas: vec![],
        comparison: None,
        facts: vec![],
        trend,
        trend_runs,
        trend_skipped,
    };
    out.run.reference = refs.iter().any(|r| r.id == run.id);
    let Some(r) = reference else {
        return out;
    };
    if let Some(s) = out.reference.as_mut() {
        s.reference = true;
    }
    if out.run.reference {
        out.status = Status::IsReference;
        out.reference = Some(out.run.clone());
        return out;
    }
    out.blocked = run_differences(r, run);
    out.status = if run.outcome != Outcome::Completed || r.outcome != Outcome::Completed {
        Status::NotCompleted
    } else if !out.blocked.is_empty() {
        Status::NotComparable
    } else if run.started < r.started {
        Status::Older
    } else {
        Status::Compared
    };
    if out.status != Status::Compared {
        return out;
    }
    let cmp = compare::compare(r, run);
    let storage = storage_differences(r, run);
    let mut usable = vec![];
    for c in [Category::Cpu, Category::Memory, Category::Storage] {
        let rows: Vec<&Row> = cmp.rows.iter().filter(|r| r.id.category() == c).collect();
        let blocked = if c == Category::Storage {
            storage.clone()
        } else {
            vec![]
        };
        if blocked.is_empty() {
            usable.extend(rows.iter().copied());
        }
        out.areas.push(area(Some(c), &rows, blocked));
    }
    out.overall = Some(area(None, &usable, vec![]));
    out.facts = facts(r, run);
    out.comparison = Some(cmp);
    out
}

pub fn load(data: &Path, id: Option<&str>) -> Result<Option<ThenNow>, String> {
    let all = history::load_all(data)?;
    let ids = history::references(data);
    let refs: Vec<RunResult> = all
        .iter()
        .filter(|r| ids.contains(&r.id))
        .cloned()
        .collect();
    let run = match id {
        Some(id) => match all.iter().find(|r| r.id == id) {
            Some(r) => r.clone(),
            None => history::load(data, id)?,
        },
        None => match all.iter().find(|r| r.outcome == Outcome::Completed) {
            Some(r) => r.clone(),
            None => return Ok(None),
        },
    };
    Ok(Some(evaluate(&run, &refs, &all)))
}

pub fn set_reference(data: &Path, id: &str, on: bool) -> Result<(), String> {
    let mut ids = history::references(data);
    ids.retain(|x| x != id);
    if on {
        let run = history::load(data, id)?;
        if run.outcome != Outcome::Completed {
            return Err("only a completed run can be the reference".into());
        }
        ids.retain(|x| history::load(data, x).is_ok_and(|r| !run_differences(&r, &run).is_empty()));
        ids.push(id.to_string());
    }
    history::save_references(data, &ids)
}
