use crate::schedule::{self, Card};
use crate::store::{self, Filter};
use crate::{err, now};
use rusqlite::{params, Connection};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::BTreeMap;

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
}

pub fn queue(c: &Connection, a: &QueueArgs, today: i64) -> Result<Value, String> {
    let qs = store::questions(
        c,
        &Filter {
            subject_id: a.subject_id,
            topic_id: a.topic_id,
            origin: a.origin.clone(),
            ..Default::default()
        },
    )?;
    let mut due = vec![];
    let mut fresh = vec![];
    let mut later = 0usize;
    let mut next_due: Option<i64> = None;
    for q in qs {
        let k = store::card(c, q.id)?;
        if k.is_new() {
            fresh.push((q, k));
        } else if k.is_due(today) {
            due.push((q, k));
        } else {
            later += 1;
            next_due = Some(next_due.map_or(k.due, |d: i64| d.min(k.due)));
        }
    }
    due.sort_by_key(|(q, k)| (k.bx, k.due, q.id));
    let (due_total, new_total) = (due.len(), fresh.len());
    let limit = a.limit.clamp(1, 500);
    let mut list: Vec<Value> = vec![];
    for (q, k) in due.iter().take(limit) {
        let mut p = q.public();
        p["card"] = json!({ "box": k.bx, "due": schedule::format_day(k.due), "new": false });
        list.push(p);
    }
    for (q, _) in fresh
        .iter()
        .take(a.new_limit.min(limit.saturating_sub(list.len())))
    {
        let mut p = q.public();
        p["card"] = json!({ "box": 0, "due": null, "new": true });
        list.push(p);
    }
    Ok(json!({
        "algorithm": schedule::ALGORITHM,
        "intervals": schedule::INTERVALS,
        "today": schedule::format_day(today),
        "due_total": due_total,
        "new_total": new_total,
        "later": later,
        "next_due": next_due.map(schedule::format_day),
        "questions": list,
    }))
}

pub fn answer(c: &mut Connection, id: i64, response: &Value, today: i64) -> Result<Value, String> {
    let q = store::question(c, id)?;
    let ok = q
        .answer
        .check(response)
        .map_err(|e| format!("cannot check the answer: {e}"))?;
    let before = store::card(c, id)?;
    let after: Card = schedule::review(before, ok, today);
    let tx = c.transaction().map_err(err)?;
    store::put_card(&tx, id, &after)?;
    tx.execute(
        "INSERT INTO reviews(question_id, topic_id, at, day, correct, box_before, box_after) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![id, q.topic_id, now(), today, ok, before.bx, after.bx],
    )
    .map_err(err)?;
    tx.commit().map_err(err)?;
    Ok(json!({
        "id": id,
        "correct": ok,
        "expected": q.answer.display(),
        "answer": q.answer,
        "explanation": q.explanation,
        "source": q.source,
        "origin": q.origin,
        "box_before": before.bx,
        "box_after": after.bx,
        "due": schedule::format_day(after.due),
        "interval": schedule::interval(after.bx),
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
}

pub fn stats(c: &Connection, today: i64) -> Result<Value, String> {
    let tree = store::tree(c, today)?;
    let mut acc: BTreeMap<i64, Acc> = BTreeMap::new();
    {
        let mut st = c
            .prepare("SELECT topic_id, COUNT(*), COALESCE(SUM(correct), 0) FROM reviews WHERE topic_id IS NOT NULL GROUP BY topic_id")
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
            let (t, n, ok) = r.map_err(err)?;
            let a = acc.entry(t).or_default();
            a.practice = n;
            a.practice_ok = ok;
        }
        let mut st = c
            .prepare(
                "SELECT i.topic_id, COUNT(*), COALESCE(SUM(i.correct), 0) FROM exam_items i JOIN exams e ON e.id = i.exam_id
                 WHERE e.finished IS NOT NULL AND i.topic_id IS NOT NULL GROUP BY i.topic_id",
            )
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
            let (t, n, ok) = r.map_err(err)?;
            let a = acc.entry(t).or_default();
            a.exam = n;
            a.exam_ok = ok;
        }
    }
    let mut boxes: BTreeMap<i64, [i64; 6]> = BTreeMap::new();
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
    }
    let rate = |ok: i64, n: i64| {
        if n > 0 {
            json!(ok as f64 / n as f64)
        } else {
            Value::Null
        }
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
            let v = json!({
                "subject_id": s.id,
                "subject": s.name,
                "topic_id": t.id,
                "topic": t.name,
                "weight": t.weight,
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
            "SELECT COUNT(*), AVG(grade), COALESCE(SUM(passed), 0) FROM exams WHERE finished IS NOT NULL",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .map_err(err)?;
    Ok(json!({
        "today": schedule::format_day(today),
        "weak_below": WEAK_BELOW,
        "weak_min_answers": WEAK_MIN_ANSWERS,
        "questions": totals.0,
        "ai": totals.1,
        "reviews": totals.2,
        "due": topics.iter().map(|t| t["due"].as_i64().unwrap_or(0)).sum::<i64>(),
        "exams": exams.0,
        "exams_passed": exams.2,
        "average_grade": exams.1,
        "topics": topics,
        "weak": weak,
    }))
}
