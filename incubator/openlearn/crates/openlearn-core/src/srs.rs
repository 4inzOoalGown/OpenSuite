use crate::err;
use fsrs::{FSRSItem, FSRSReview, MemoryState, FSRS, FSRS6_DEFAULT_PARAMETERS};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use serde_json::{json, Value};

pub const FSRS_NAME: &str = "FSRS-6 (fsrs crate 7.0.0, default parameters)";
pub const DEFAULT_RETENTION: f32 = 0.9;
pub const MAX_INTERVAL: i64 = 36_500;
pub const DEFAULT_REPEAT_TARGET: i64 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Scheduler {
    Fsrs,
    Leitner,
}

impl Scheduler {
    pub fn name(self) -> &'static str {
        match self {
            Scheduler::Fsrs => "fsrs",
            Scheduler::Leitner => "leitner",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct FsrsState {
    pub stability: f32,
    pub difficulty: f32,
    pub last: i64,
    pub due: i64,
}

pub fn setting(c: &Connection, key: &str) -> Result<Option<String>, String> {
    c.query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| {
        r.get(0)
    })
    .optional()
    .map_err(err)
}

pub fn put_setting(c: &Connection, key: &str, value: &str) -> Result<(), String> {
    c.execute(
        "INSERT INTO settings(key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = ?2",
        params![key, value],
    )
    .map_err(err)?;
    Ok(())
}

pub fn scheduler(c: &Connection) -> Result<Scheduler, String> {
    Ok(match setting(c, "scheduler")?.as_deref() {
        Some("leitner") => Scheduler::Leitner,
        _ => Scheduler::Fsrs,
    })
}

pub fn retention(c: &Connection) -> Result<f32, String> {
    Ok(setting(c, "retention")?
        .and_then(|v| v.parse::<f32>().ok())
        .filter(|r| (0.7..=0.97).contains(r))
        .unwrap_or(DEFAULT_RETENTION))
}

pub fn repeat_target(c: &Connection) -> Result<i64, String> {
    Ok(setting(c, "repeat_target")?
        .and_then(|v| v.parse::<i64>().ok())
        .filter(|n| (1..=10).contains(n))
        .unwrap_or(DEFAULT_REPEAT_TARGET))
}

pub fn shuffle_choices(c: &Connection) -> Result<bool, String> {
    Ok(setting(c, "shuffle_choices")?.as_deref() != Some("false"))
}

pub fn settings(c: &Connection) -> Result<Value, String> {
    Ok(json!({
        "scheduler": scheduler(c)?,
        "retention": retention(c)?,
        "repeat_target": repeat_target(c)?,
        "shuffle_choices": shuffle_choices(c)?,
        "fsrs": FSRS_NAME,
        "migrated_from": setting(c, "migrated_from")?.and_then(|v| v.parse::<i64>().ok()),
    }))
}

pub fn set_settings(c: &Connection, args: &Value) -> Result<Value, String> {
    if let Some(s) = args.get("scheduler").and_then(|v| v.as_str()) {
        if s != "fsrs" && s != "leitner" {
            return Err(format!("unknown scheduler \"{s}\" (use fsrs or leitner)"));
        }
        put_setting(c, "scheduler", s)?;
    }
    if let Some(r) = args.get("retention").filter(|v| !v.is_null()) {
        let r = r
            .as_f64()
            .filter(|r| (0.7..=0.97).contains(r))
            .ok_or("the desired retention must be between 0.7 and 0.97")?;
        put_setting(c, "retention", &r.to_string())?;
    }
    if let Some(n) = args.get("repeat_target").filter(|v| !v.is_null()) {
        let n = n
            .as_i64()
            .filter(|n| (1..=10).contains(n))
            .ok_or("the number of correct repetitions must be between 1 and 10")?;
        put_setting(c, "repeat_target", &n.to_string())?;
    }
    if let Some(b) = args.get("shuffle_choices").filter(|v| !v.is_null()) {
        let b = b.as_bool().ok_or("shuffle_choices must be true or false")?;
        put_setting(c, "shuffle_choices", &b.to_string())?;
    }
    settings(c)
}

pub fn model() -> FSRS {
    FSRS::new(&FSRS6_DEFAULT_PARAMETERS).expect("FSRS-6 default parameters")
}

fn rating(correct: bool) -> u32 {
    if correct {
        3
    } else {
        1
    }
}

fn due_after(today: i64, interval: f32) -> i64 {
    let days = if interval.is_finite() {
        interval.round() as i64
    } else {
        1
    };
    today + days.clamp(1, MAX_INTERVAL)
}

pub fn review(prev: Option<FsrsState>, correct: bool, today: i64, retention: f32) -> FsrsState {
    let m = model();
    let (memory, elapsed) = match prev {
        Some(p) => (
            Some(MemoryState {
                stability: p.stability,
                difficulty: p.difficulty,
                stability_fast: p.stability,
            }),
            (today - p.last).max(0) as u32,
        ),
        None => (None, 0),
    };
    let next = m
        .next_states(memory, retention, elapsed)
        .or_else(|_| m.next_states(None, retention, 0))
        .expect("FSRS next states");
    let s = if correct { next.good } else { next.again };
    FsrsState {
        stability: s.memory.stability,
        difficulty: s.memory.difficulty,
        last: today,
        due: due_after(today, s.interval),
    }
}

pub fn retrievability(st: &FsrsState, today: i64) -> f32 {
    model().current_retrievability(
        MemoryState {
            stability: st.stability,
            difficulty: st.difficulty,
            stability_fast: st.stability,
        },
        (today - st.last).max(0) as f32,
    )
}

pub fn from_history(days: &[(i64, bool)], retention: f32) -> Option<FsrsState> {
    let (last, _) = *days.last()?;
    let mut prev = days[0].0;
    let reviews: Vec<FSRSReview> = days
        .iter()
        .map(|(d, ok)| {
            let r = FSRSReview {
                rating: rating(*ok),
                delta_t: (d - prev).max(0) as f32,
            };
            prev = *d;
            r
        })
        .collect();
    let m = model();
    let st = m.memory_state(FSRSItem { reviews }, None).ok()?;
    if !st.stability.is_finite() || !st.difficulty.is_finite() {
        return None;
    }
    Some(FsrsState {
        stability: st.stability,
        difficulty: st.difficulty,
        last,
        due: due_after(last, m.next_interval_for_state(st, retention)),
    })
}

pub fn state(c: &Connection, id: i64) -> Result<Option<FsrsState>, String> {
    Ok(c.query_row(
        "SELECT fsrs_s, fsrs_d, fsrs_last, fsrs_due FROM cards WHERE question_id = ?1",
        [id],
        |r| {
            Ok(
                match (
                    r.get::<_, Option<f64>>(0)?,
                    r.get::<_, Option<f64>>(1)?,
                    r.get::<_, Option<i64>>(2)?,
                    r.get::<_, Option<i64>>(3)?,
                ) {
                    (Some(s), Some(d), Some(l), Some(due)) => Some(FsrsState {
                        stability: s as f32,
                        difficulty: d as f32,
                        last: l,
                        due,
                    }),
                    _ => None,
                },
            )
        },
    )
    .optional()
    .map_err(err)?
    .flatten())
}

pub fn put_state(c: &Connection, id: i64, st: &FsrsState) -> Result<(), String> {
    c.execute(
        "UPDATE cards SET fsrs_s = ?2, fsrs_d = ?3, fsrs_last = ?4, fsrs_due = ?5 WHERE question_id = ?1",
        params![id, st.stability as f64, st.difficulty as f64, st.last, st.due],
    )
    .map_err(err)?;
    Ok(())
}

pub fn due_condition(c: &Connection) -> Result<&'static str, String> {
    Ok(match scheduler(c)? {
        Scheduler::Fsrs => "(c.box > 0 AND COALESCE(c.fsrs_due, c.due) <= ?1)",
        Scheduler::Leitner => "(c.box > 0 AND c.due <= ?1)",
    })
}

pub fn due_day(c: &Connection, sched: Scheduler, id: i64, leitner_due: i64) -> Result<i64, String> {
    Ok(match sched {
        Scheduler::Leitner => leitner_due,
        Scheduler::Fsrs => state(c, id)?.map(|s| s.due).unwrap_or(leitner_due),
    })
}

pub fn migrate_cards(c: &Connection) -> Result<usize, String> {
    let ret = retention(c)?;
    let ids: Vec<(i64, i64, i64)> = c
        .prepare("SELECT question_id, box, due FROM cards WHERE box > 0")
        .map_err(err)?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .map_err(err)?
        .collect::<Result<_, _>>()
        .map_err(err)?;
    let mut st = c
        .prepare("SELECT day, correct FROM reviews WHERE question_id = ?1 ORDER BY at, id")
        .map_err(err)?;
    let mut n = 0;
    for (id, bx, due) in ids {
        let days: Vec<(i64, bool)> = st
            .query_map([id], |r| Ok((r.get(0)?, r.get(1)?)))
            .map_err(err)?
            .collect::<Result<_, _>>()
            .map_err(err)?;
        let s = from_history(&days, ret).unwrap_or_else(|| {
            let interval = crate::schedule::interval(bx.clamp(1, 5) as u8);
            let last = due - interval;
            let m = model();
            let mem = m
                .memory_state_from_sm2(2.5, interval as f32, ret)
                .unwrap_or(MemoryState {
                    stability: interval as f32,
                    difficulty: 5.0,
                    stability_fast: interval as f32,
                });
            FsrsState {
                stability: mem.stability,
                difficulty: mem.difficulty,
                last,
                due,
            }
        });
        put_state(c, id, &s)?;
        n += 1;
    }
    Ok(n)
}
