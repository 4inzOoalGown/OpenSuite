use crate::question::Question;
use crate::schedule::{self, Card};
use crate::srs::{self, Scheduler};
use crate::store::{self, Filter};
use crate::{err, now};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};

pub const WEAK_BELOW: f64 = 0.7;
pub const WEAK_MIN_ANSWERS: i64 = 5;

fn default_new() -> usize {
    10
}
fn default_limit() -> usize {
    50
}

#[derive(Debug, Clone, Deserialize)]
pub struct QueueArgs {
    #[serde(default)]
    pub subject_id: Option<i64>,
    #[serde(default)]
    pub topic_id: Option<i64>,
    #[serde(default)]
    pub origin: Option<String>,
    #[serde(default = "default_new")]
    pub new_limit: usize,
    #[serde(default = "default_limit")]
    pub limit: usize,
    #[serde(default)]
    pub mode: Option<String>,
}

fn card_json(
    c: &Connection,
    sched: Scheduler,
    q: &Question,
    k: &Card,
    today: i64,
) -> Result<Value, String> {
    if k.is_new() {
        return Ok(json!({ "box": 0, "due": null, "new": true }));
    }
    let f = srs::state(c, q.id)?;
    let due = match (sched, f) {
        (Scheduler::Fsrs, Some(f)) => f.due,
        _ => k.due,
    };
    Ok(json!({
        "box": k.bx,
        "due": schedule::format_day(due),
        "new": false,
        "stability": f.map(|f| f.stability),
        "retrievability": f.map(|f| srs::retrievability(&f, today)),
    }))
}

pub fn queue(c: &Connection, a: &QueueArgs, today: i64) -> Result<Value, String> {
    let sched = srs::scheduler(c)?;
    let qs = store::questions(
        c,
        &Filter {
            subject_id: a.subject_id,
            topic_id: a.topic_id,
            origin: a.origin.clone(),
            ..Default::default()
        },
    )?;
    let limit = a.limit.clamp(1, 500);
    let target = srs::repeat_target(c)?;
    let shuffle = srs::shuffle_choices(c)?;
    let mut rng = rand::rng();
    let mut shown = |q: &Question| {
        let mut p = q.public();
        p["order"] = json!(shuffle
            .then(|| crate::draw::choice_order(q, &mut rng))
            .flatten());
        p
    };
    let open_mistakes = mistake_map(c)?;
    let mistakes_total = qs
        .iter()
        .filter(|q| open_mistakes.get(&q.id).is_some_and(|m| m.1 < target))
        .count();
    if a.mode.as_deref() == Some("mistakes") {
        let mut list: Vec<(&Question, (i64, i64, i64))> = qs
            .iter()
            .filter_map(|q| {
                open_mistakes
                    .get(&q.id)
                    .filter(|m| m.1 < target)
                    .map(|m| (q, *m))
            })
            .collect();
        list.sort_by_key(|(q, m)| (-(m.0 - m.1), -m.2, q.id));
        let mut out = vec![];
        for (q, m) in list.into_iter().take(limit) {
            let k = store::card(c, q.id)?;
            let mut p = shown(q);
            p["card"] = card_json(c, sched, q, &k, today)?;
            p["mistake"] = json!({ "wrong": m.0, "streak": m.1, "target": target });
            out.push(p);
        }
        return Ok(json!({
            "mode": "mistakes",
            "algorithm": algorithm_name(sched),
            "scheduler": sched,
            "intervals": schedule::INTERVALS,
            "today": schedule::format_day(today),
            "due_total": 0,
            "new_total": 0,
            "later": 0,
            "next_due": null,
            "mistakes_total": mistakes_total,
            "repeat_target": target,
            "questions": out,
        }));
    }
    let mut due = vec![];
    let mut fresh = vec![];
    let mut later = 0usize;
    let mut next_due: Option<i64> = None;
    for q in &qs {
        let k = store::card(c, q.id)?;
        if k.is_new() {
            fresh.push((q, k));
            continue;
        }
        let d = srs::due_day(c, sched, q.id, k.due)?;
        if d <= today {
            due.push((q, k, d));
        } else {
            later += 1;
            next_due = Some(next_due.map_or(d, |x: i64| x.min(d)));
        }
    }
    match sched {
        Scheduler::Leitner => due.sort_by_key(|(q, k, d)| (k.bx, *d, q.id)),
        Scheduler::Fsrs => due.sort_by_key(|(q, _, d)| (*d, q.id)),
    }
    let (due_total, new_total) = (due.len(), fresh.len());
    let mut list: Vec<Value> = vec![];
    for (q, k, _) in due.iter().take(limit) {
        let mut p = shown(q);
        p["card"] = card_json(c, sched, q, k, today)?;
        list.push(p);
    }
    for (q, _) in fresh
        .iter()
        .take(a.new_limit.min(limit.saturating_sub(list.len())))
    {
        let mut p = shown(q);
        p["card"] = json!({ "box": 0, "due": null, "new": true });
        list.push(p);
    }
    Ok(json!({
        "mode": "due",
        "algorithm": algorithm_name(sched),
        "scheduler": sched,
        "intervals": schedule::INTERVALS,
        "today": schedule::format_day(today),
        "due_total": due_total,
        "new_total": new_total,
        "later": later,
        "next_due": next_due.map(schedule::format_day),
        "mistakes_total": mistakes_total,
        "repeat_target": target,
        "questions": list,
    }))
}

pub fn algorithm_name(s: Scheduler) -> &'static str {
    match s {
        Scheduler::Fsrs => srs::FSRS_NAME,
        Scheduler::Leitner => schedule::ALGORITHM,
    }
}

fn mistake_map(c: &Connection) -> Result<HashMap<i64, (i64, i64, i64)>, String> {
    let mut st = c
        .prepare("SELECT question_id, wrong, streak, last_at FROM mistakes")
        .map_err(err)?;
    let rows = st
        .query_map([], |r| {
            Ok((r.get::<_, i64>(0)?, (r.get(1)?, r.get(2)?, r.get(3)?)))
        })
        .map_err(err)?;
    let mut m = HashMap::new();
    for r in rows {
        let (id, v) = r.map_err(err)?;
        m.insert(id, v);
    }
    Ok(m)
}

pub fn record_mistake(
    c: &Connection,
    id: i64,
    correct: bool,
    at: i64,
) -> Result<Option<(i64, i64)>, String> {
    if correct {
        c.execute(
            "UPDATE mistakes SET streak = streak + 1, last_at = ?2 WHERE question_id = ?1",
            params![id, at],
        )
        .map_err(err)?;
    } else {
        c.execute(
            "INSERT INTO mistakes(question_id, wrong, streak, first_at, last_at) VALUES (?1, 1, 0, ?2, ?2)
             ON CONFLICT(question_id) DO UPDATE SET wrong = wrong + 1, streak = 0, last_at = ?2",
            params![id, at],
        )
        .map_err(err)?;
    }
    c.query_row(
        "SELECT wrong, streak FROM mistakes WHERE question_id = ?1",
        [id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )
    .optional()
    .map_err(err)
}

pub fn seed_mistakes(c: &Connection) -> Result<(), String> {
    let mut events: Vec<(i64, i64, i64, bool)> = vec![];
    {
        let mut st = c
            .prepare(
                "SELECT question_id, at, id, correct FROM reviews WHERE question_id IS NOT NULL",
            )
            .map_err(err)?;
        let rows = st
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
            .map_err(err)?;
        for r in rows {
            events.push(r.map_err(err)?);
        }
        let mut st = c
            .prepare(
                "SELECT i.question_id, e.finished, i.pos, COALESCE(i.correct, 0) FROM exam_items i JOIN exams e ON e.id = i.exam_id
                 JOIN questions q ON q.id = i.question_id WHERE e.finished IS NOT NULL",
            )
            .map_err(err)?;
        let rows = st
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
            .map_err(err)?;
        for r in rows {
            events.push(r.map_err(err)?);
        }
    }
    events.sort_by_key(|e| (e.1, e.2));
    for (id, at, _, ok) in events {
        record_mistake(c, id, ok, at)?;
    }
    Ok(())
}

pub fn answer(
    c: &mut Connection,
    id: i64,
    response: &Value,
    today: i64,
    ms: Option<i64>,
    mode: &str,
) -> Result<Value, String> {
    if mode != "practice" && mode != "mistakes" {
        return Err(format!("unknown practice mode {mode}"));
    }
    let q = store::question(c, id)?;
    let ok = q
        .answer
        .check(response)
        .map_err(|e| format!("cannot check the answer: {e}"))?;
    let sched = srs::scheduler(c)?;
    let ret = srs::retention(c)?;
    let target = srs::repeat_target(c)?;
    let before = store::card(c, id)?;
    let fsrs_before = srs::state(c, id)?;
    let drill = mode == "mistakes";
    let after: Card = if drill {
        before
    } else {
        schedule::review(before, ok, today)
    };
    let fsrs_after = if drill {
        fsrs_before
    } else {
        Some(srs::review(fsrs_before, ok, today, ret))
    };
    let ms = ms.filter(|m| *m >= 0).map(|m| m.min(86_400_000));
    let tx = c.transaction().map_err(err)?;
    if !drill {
        store::put_card(&tx, id, &after)?;
        if let Some(f) = &fsrs_after {
            srs::put_state(&tx, id, f)?;
        }
    }
    let at = now();
    tx.execute(
        "INSERT INTO reviews(question_id, topic_id, at, day, correct, box_before, box_after, ms, mode, scheduler) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![id, q.topic_id, at, today, ok, before.bx, after.bx, ms, mode, sched.name()],
    )
    .map_err(err)?;
    let m = record_mistake(&tx, id, ok, at)?;
    tx.commit().map_err(err)?;
    let (due, interval) = match (sched, fsrs_after) {
        (Scheduler::Fsrs, Some(f)) if !drill => (Some(f.due), Some(f.due - today)),
        _ if drill => (None, None),
        _ => (Some(after.due), Some(schedule::interval(after.bx))),
    };
    Ok(json!({
        "id": id,
        "mode": mode,
        "correct": ok,
        "expected": q.answer.display(),
        "answer": q.answer,
        "explanation": q.explanation,
        "source": q.source,
        "reference": q.reference,
        "images": q.images,
        "origin": q.origin,
        "scheduler": sched,
        "scheduled": !drill,
        "box_before": before.bx,
        "box_after": after.bx,
        "due": due.map(schedule::format_day),
        "interval": interval,
        "leitner_due": if drill { Value::Null } else { json!(schedule::format_day(after.due)) },
        "fsrs": fsrs_after.filter(|_| !drill).map(|f| json!({ "stability": f.stability, "difficulty": f.difficulty, "due": schedule::format_day(f.due) })),
        "mistake": m.map(|(w, s)| json!({ "wrong": w, "streak": s, "target": target, "cleared": s >= target })),
    }))
}

pub fn reset(c: &Connection, ids: &[i64]) -> Result<usize, String> {
    let mut n = 0;
    for id in ids {
        n += c
            .execute("DELETE FROM cards WHERE question_id = ?1", [id])
            .map_err(err)?;
    }
    Ok(n)
}

#[derive(Default, Clone)]
struct Acc {
    practice: i64,
    practice_ok: i64,
    exam: i64,
    exam_ok: i64,
    ms_sum: i64,
    ms_n: i64,
}

pub const WEEKS: i64 = 12;

pub fn week_start(day: i64) -> i64 {
    day - (day + 3).rem_euclid(7)
}

pub fn stats(c: &Connection, today: i64) -> Result<Value, String> {
    let sched = srs::scheduler(c)?;
    let target = srs::repeat_target(c)?;
    let tree = store::tree(c, today)?;
    let mut acc: BTreeMap<i64, Acc> = BTreeMap::new();
    let first_week = week_start(today) - (WEEKS - 1) * 7;
    let mut weeks: BTreeMap<i64, [[i64; 2]; WEEKS as usize]> = BTreeMap::new();
    let mut overall = [[0i64; 2]; WEEKS as usize];
    let mut bucket = |t: i64, day: i64, n: i64, ok: i64| {
        let w = (week_start(day) - first_week) / 7;
        if (0..WEEKS).contains(&w) {
            let e = weeks.entry(t).or_insert([[0; 2]; WEEKS as usize]);
            e[w as usize][0] += n;
            e[w as usize][1] += ok;
            overall[w as usize][0] += n;
            overall[w as usize][1] += ok;
        }
    };
    {
        let mut st = c
            .prepare(
                "SELECT topic_id, COUNT(*), COALESCE(SUM(correct), 0), COALESCE(SUM(ms), 0), COUNT(ms) FROM reviews
                 WHERE topic_id IS NOT NULL GROUP BY topic_id",
            )
            .map_err(err)?;
        let rows = st
            .query_map([], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, i64>(3)?,
                    r.get::<_, i64>(4)?,
                ))
            })
            .map_err(err)?;
        for r in rows {
            let (t, n, ok, ms, msn) = r.map_err(err)?;
            let a = acc.entry(t).or_default();
            a.practice = n;
            a.practice_ok = ok;
            a.ms_sum += ms;
            a.ms_n += msn;
        }
        let mut st = c
            .prepare(
                "SELECT i.topic_id, COUNT(*), COALESCE(SUM(i.correct), 0), COALESCE(SUM(i.ms), 0), COUNT(i.ms) FROM exam_items i JOIN exams e ON e.id = i.exam_id
                 WHERE e.state = 'submitted' AND i.topic_id IS NOT NULL GROUP BY i.topic_id",
            )
            .map_err(err)?;
        let rows = st
            .query_map([], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, i64>(3)?,
                    r.get::<_, i64>(4)?,
                ))
            })
            .map_err(err)?;
        for r in rows {
            let (t, n, ok, ms, msn) = r.map_err(err)?;
            let a = acc.entry(t).or_default();
            a.exam = n;
            a.exam_ok = ok;
            a.ms_sum += ms;
            a.ms_n += msn;
        }
        let mut st = c
            .prepare(
                "SELECT topic_id, day, COUNT(*), COALESCE(SUM(correct), 0) FROM reviews WHERE topic_id IS NOT NULL AND day >= ?1 GROUP BY 1, 2",
            )
            .map_err(err)?;
        let rows = st
            .query_map([first_week], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, i64>(3)?,
                ))
            })
            .map_err(err)?;
        for r in rows {
            let (t, d, n, ok) = r.map_err(err)?;
            bucket(t, d, n, ok);
        }
        let mut st = c
            .prepare(
                "SELECT i.topic_id, COALESCE(e.day, e.finished / 86400000), COUNT(*), COALESCE(SUM(i.correct), 0) FROM exam_items i JOIN exams e ON e.id = i.exam_id
                 WHERE e.state = 'submitted' AND i.topic_id IS NOT NULL AND COALESCE(e.day, e.finished / 86400000) >= ?1 GROUP BY 1, 2",
            )
            .map_err(err)?;
        let rows = st
            .query_map([first_week], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, i64>(3)?,
                ))
            })
            .map_err(err)?;
        for r in rows {
            let (t, d, n, ok) = r.map_err(err)?;
            bucket(t, d, n, ok);
        }
    }
    let mut boxes: BTreeMap<i64, [i64; 6]> = BTreeMap::new();
    let mut recall: BTreeMap<i64, (f64, i64)> = BTreeMap::new();
    let mut open_mistakes: BTreeMap<i64, i64> = BTreeMap::new();
    {
        let mut st = c
            .prepare("SELECT q.topic_id, COALESCE(c.box, 0), COUNT(*) FROM questions q LEFT JOIN cards c ON c.question_id = q.id GROUP BY 1, 2")
            .map_err(err)?;
        let rows = st
            .query_map([], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, i64>(2)?,
                ))
            })
            .map_err(err)?;
        for r in rows {
            let (t, b, n) = r.map_err(err)?;
            boxes.entry(t).or_default()[b.clamp(0, 5) as usize] += n;
        }
        let mut st = c
            .prepare(
                "SELECT q.topic_id, c.fsrs_s, c.fsrs_d, c.fsrs_last, c.fsrs_due FROM questions q JOIN cards c ON c.question_id = q.id
                 WHERE c.fsrs_s IS NOT NULL AND c.fsrs_last IS NOT NULL",
            )
            .map_err(err)?;
        let rows = st
            .query_map([], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    srs::FsrsState {
                        stability: r.get::<_, f64>(1)? as f32,
                        difficulty: r.get::<_, f64>(2)? as f32,
                        last: r.get(3)?,
                        due: r.get(4)?,
                    },
                ))
            })
            .map_err(err)?;
        for r in rows {
            let (t, f) = r.map_err(err)?;
            let e = recall.entry(t).or_default();
            e.0 += srs::retrievability(&f, today) as f64;
            e.1 += 1;
        }
        let mut st = c
            .prepare("SELECT q.topic_id, COUNT(*) FROM mistakes m JOIN questions q ON q.id = m.question_id WHERE m.streak < ?1 GROUP BY 1")
            .map_err(err)?;
        let rows = st
            .query_map([target], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))
            .map_err(err)?;
        for r in rows {
            let (t, n) = r.map_err(err)?;
            open_mistakes.insert(t, n);
        }
    }
    let rate = |ok: i64, n: i64| {
        if n > 0 {
            json!(ok as f64 / n as f64)
        } else {
            Value::Null
        }
    };
    let week_json = |w: &[[i64; 2]; WEEKS as usize]| {
        w.iter()
            .enumerate()
            .map(|(i, [n, ok])| json!({ "start": schedule::format_day(first_week + i as i64 * 7), "answers": n, "correct": ok, "rate": rate(*ok, *n) }))
            .collect::<Vec<_>>()
    };
    let mut topics = vec![];
    let mut weak = vec![];
    for s in &tree {
        for t in &s.topics {
            let a = acc.get(&t.id).cloned().unwrap_or_default();
            let b = boxes.get(&t.id).copied().unwrap_or_default();
            let n = a.practice + a.exam;
            let ok = a.practice_ok + a.exam_ok;
            let enough = n >= WEAK_MIN_ANSWERS;
            let accuracy = if n > 0 {
                Some(ok as f64 / n as f64)
            } else {
                None
            };
            let is_weak = enough && accuracy.is_some_and(|x| x < WEAK_BELOW);
            let r = recall.get(&t.id).copied();
            let v = json!({
                "subject_id": s.id,
                "subject": s.name,
                "topic_id": t.id,
                "topic": t.name,
                "weight": t.weight,
                "factor": t.factor,
                "questions": t.questions,
                "ai": t.ai,
                "new": t.new,
                "due": t.due,
                "boxes": &b[1..],
                "mastered": b[5],
                "practice": a.practice,
                "practice_rate": rate(a.practice_ok, a.practice),
                "exam": a.exam,
                "exam_rate": rate(a.exam_ok, a.exam),
                "answers": n,
                "accuracy": accuracy,
                "enough_data": enough,
                "weak": is_weak,
                "avg_ms": if a.ms_n > 0 { json!(a.ms_sum / a.ms_n) } else { Value::Null },
                "timed_answers": a.ms_n,
                "recall": r.filter(|r| r.1 > 0).map(|(sum, k)| sum / k as f64),
                "mistakes": open_mistakes.get(&t.id).copied().unwrap_or(0),
                "weeks": week_json(weeks.get(&t.id).unwrap_or(&[[0; 2]; WEEKS as usize])),
            });
            if is_weak {
                weak.push(v.clone());
            }
            topics.push(v);
        }
    }
    weak.sort_by(|a, b| {
        a["accuracy"]
            .as_f64()
            .partial_cmp(&b["accuracy"].as_f64())
            .unwrap()
            .then(b["answers"].as_i64().cmp(&a["answers"].as_i64()))
    });
    let totals: (i64, i64, i64) = c
        .query_row(
            "SELECT (SELECT COUNT(*) FROM questions), (SELECT COUNT(*) FROM questions WHERE origin = 'ai'), (SELECT COUNT(*) FROM reviews)",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .map_err(err)?;
    let exams: (i64, Option<f64>, i64) = c
        .query_row(
            "SELECT COUNT(*), AVG(grade), COALESCE(SUM(passed), 0) FROM exams WHERE state = 'submitted'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .map_err(err)?;
    let (ms_sum, ms_n) = acc
        .values()
        .fold((0, 0), |a, x| (a.0 + x.ms_sum, a.1 + x.ms_n));
    Ok(json!({
        "today": schedule::format_day(today),
        "scheduler": sched,
        "algorithm": algorithm_name(sched),
        "weak_below": WEAK_BELOW,
        "weak_min_answers": WEAK_MIN_ANSWERS,
        "repeat_target": target,
        "questions": totals.0,
        "ai": totals.1,
        "reviews": totals.2,
        "due": topics.iter().map(|t| t["due"].as_i64().unwrap_or(0)).sum::<i64>(),
        "mistakes": topics.iter().map(|t| t["mistakes"].as_i64().unwrap_or(0)).sum::<i64>(),
        "exams": exams.0,
        "exams_passed": exams.2,
        "average_grade": exams.1,
        "avg_ms": if ms_n > 0 { json!(ms_sum / ms_n) } else { Value::Null },
        "weeks": week_json(&overall),
        "topics": topics,
        "weak": weak,
    }))
}
