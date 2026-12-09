use crate::draw::{draw, Pool};
use crate::grade::{formula, swiss, valid_step};
use crate::question::{Answer, Question};
use crate::store::{self, Filter};
use crate::{err, now};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub const DEFAULT_COUNT: usize = 25;
pub const MAX_COUNT: usize = 200;
pub const GRACE_MS: i64 = 30_000;

fn default_count() -> usize {
    DEFAULT_COUNT
}
fn default_step() -> f64 {
    0.5
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExamConfig {
    #[serde(default = "default_count")]
    pub count: usize,
    #[serde(default)]
    pub subject_id: Option<i64>,
    #[serde(default)]
    pub weights: BTreeMap<String, f64>,
    #[serde(default)]
    pub origin: Option<String>,
    #[serde(default)]
    pub time_limit_min: Option<u32>,
    #[serde(default = "default_step")]
    pub step: f64,
    #[serde(default)]
    pub seed: Option<u64>,
}

pub fn plan(c: &Connection, cfg: &ExamConfig) -> Result<Vec<(Pool, String)>, String> {
    let qs = store::questions(
        c,
        &Filter {
            subject_id: cfg.subject_id,
            origin: cfg.origin.clone(),
            ..Default::default()
        },
    )?;
    let tree = store::tree(c, 0)?;
    let mut pools = vec![];
    for s in &tree {
        if cfg.subject_id.is_some_and(|id| id != s.id) {
            continue;
        }
        for t in &s.topics {
            let weight = cfg
                .weights
                .get(&t.id.to_string())
                .copied()
                .unwrap_or(t.weight);
            if !weight.is_finite() || weight < 0.0 {
                return Err(format!(
                    "the weight of topic \"{}\" must be 0 or more",
                    t.name
                ));
            }
            let ids: Vec<i64> = qs
                .iter()
                .filter(|q| q.topic_id == t.id)
                .map(|q| q.id)
                .collect();
            pools.push((
                Pool {
                    topic: t.id,
                    weight,
                    ids,
                },
                format!("{} / {}", s.name, t.name),
            ));
        }
    }
    Ok(pools)
}

pub fn start(c: &mut Connection, cfg: &ExamConfig) -> Result<Value, String> {
    if cfg.count == 0 || cfg.count > MAX_COUNT {
        return Err(format!(
            "the number of questions must be between 1 and {MAX_COUNT}"
        ));
    }
    if !valid_step(cfg.step) {
        return Err("rounding must be 0.1, 0.25 or 0.5".into());
    }
    if let Some(m) = cfg.time_limit_min {
        if m == 0 || m > 600 {
            return Err("the time limit must be between 1 and 600 minutes".into());
        }
    }
    let pools: Vec<Pool> = plan(c, cfg)?.into_iter().map(|p| p.0).collect();
    let available: usize = pools
        .iter()
        .filter(|p| p.weight > 0.0)
        .map(|p| p.ids.len())
        .sum();
    let seed = cfg.seed.unwrap_or_else(rand::random);
    let ids = draw(cfg.count, &pools, seed);
    if ids.is_empty() {
        return Err("no questions match these settings (check the subject, the origin filter and the topic weights)".into());
    }
    let qs = store::questions(
        c,
        &Filter {
            ids: Some(ids.clone()),
            ..Default::default()
        },
    )?;
    let by_id: BTreeMap<i64, &Question> = qs.iter().map(|q| (q.id, q)).collect();
    let started = now();
    let tx = c.transaction().map_err(err)?;
    tx.execute(
        "INSERT INTO exams(started, config, time_limit, step, requested, count) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            started,
            serde_json::to_string(cfg).map_err(err)?,
            cfg.time_limit_min.map(|m| m as i64 * 60),
            cfg.step,
            cfg.count as i64,
            ids.len() as i64
        ],
    )
    .map_err(err)?;
    let exam = tx.last_insert_rowid();
    let mut out = vec![];
    for (pos, id) in ids.iter().enumerate() {
        let q = by_id[id];
        tx.execute(
            "INSERT INTO exam_items(exam_id, pos, question_id, topic_id, snapshot) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![exam, pos as i64, q.id, q.topic_id, serde_json::to_string(q).map_err(err)?],
        )
        .map_err(err)?;
        let mut p = q.public();
        p["pos"] = json!(pos);
        out.push(p);
    }
    tx.commit().map_err(err)?;
    Ok(json!({
        "id": exam,
        "status": "open",
        "started": started,
        "time_limit_s": cfg.time_limit_min.map(|m| m * 60),
        "step": cfg.step,
        "requested": cfg.count,
        "count": ids.len(),
        "available": available,
        "questions": out,
    }))
}

struct Item {
    pos: i64,
    q: Question,
    response: Option<Value>,
    correct: Option<bool>,
    awarded: Option<f64>,
}

fn items(c: &Connection, exam: i64) -> Result<Vec<Item>, String> {
    let mut st = c
        .prepare("SELECT pos, snapshot, response, correct, awarded FROM exam_items WHERE exam_id = ?1 ORDER BY pos")
        .map_err(err)?;
    let rows = st
        .query_map([exam], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, Option<String>>(2)?,
                r.get::<_, Option<bool>>(3)?,
                r.get::<_, Option<f64>>(4)?,
            ))
        })
        .map_err(err)?;
    let mut out = vec![];
    for r in rows {
        let (pos, snap, resp, correct, awarded) = r.map_err(err)?;
        out.push(Item {
            pos,
            q: serde_json::from_str(&snap).map_err(err)?,
            response: resp.and_then(|s| serde_json::from_str(&s).ok()),
            correct,
            awarded,
        });
    }
    Ok(out)
}

pub fn response_display(a: &Answer, r: &Value) -> String {
    match (a, r) {
        (_, Value::Null) => String::new(),
        (Answer::Single { choices, .. }, v) => v
            .as_u64()
            .and_then(|i| choices.get(i as usize).cloned())
            .unwrap_or_else(|| v.to_string()),
        (Answer::Multiple { choices, .. }, Value::Array(a)) => a
            .iter()
            .filter_map(|v| v.as_u64().and_then(|i| choices.get(i as usize).cloned()))
            .collect::<Vec<_>>()
            .join("; "),
        (Answer::TrueFalse { .. }, Value::Bool(b)) => b.to_string(),
        (_, Value::String(s)) => s.clone(),
        (_, v) => v.to_string(),
    }
}

fn answered(r: &Option<Value>) -> bool {
    match r {
        None | Some(Value::Null) => false,
        Some(Value::String(s)) => !s.trim().is_empty(),
        Some(Value::Array(a)) => !a.is_empty(),
        Some(_) => true,
    }
}

pub fn submit(c: &mut Connection, exam: i64, responses: &Value) -> Result<Value, String> {
    let row: Option<(i64, Option<i64>, Option<i64>, f64)> = c
        .query_row(
            "SELECT started, finished, time_limit, step FROM exams WHERE id = ?1",
            [exam],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()
        .map_err(err)?;
    let (started, finished, limit, step) =
        row.ok_or_else(|| format!("exam {exam} does not exist"))?;
    if finished.is_some() {
        return Err("this exam was already submitted".into());
    }
    let empty = serde_json::Map::new();
    let resp = match responses {
        Value::Object(o) => o,
        Value::Null => &empty,
        _ => return Err("responses must be an object keyed by question position".into()),
    };
    let list = items(c, exam)?;
    let t = now();
    let timed_out = limit.is_some_and(|l| t > started + l * 1000 + GRACE_MS);
    let tx = c.transaction().map_err(err)?;
    let (mut points, mut max) = (0.0, 0.0);
    for it in &list {
        let r = resp
            .get(&it.pos.to_string())
            .cloned()
            .unwrap_or(Value::Null);
        let ok = answered(&Some(r.clone())) && it.q.answer.check(&r).unwrap_or(false);
        let awarded = if ok { it.q.points } else { 0.0 };
        points += awarded;
        max += it.q.points;
        tx.execute(
            "UPDATE exam_items SET response = ?1, correct = ?2, awarded = ?3 WHERE exam_id = ?4 AND pos = ?5",
            params![serde_json::to_string(&r).map_err(err)?, ok, awarded, exam, it.pos],
        )
        .map_err(err)?;
    }
    let g = swiss(points, max, step)?;
    tx.execute(
        "UPDATE exams SET finished = ?1, points = ?2, max_points = ?3, raw = ?4, grade = ?5, passed = ?6, timed_out = ?7 WHERE id = ?8",
        params![t, points, max, g.raw, g.grade, g.passed, timed_out, exam],
    )
    .map_err(err)?;
    tx.commit().map_err(err)?;
    get(c, exam)
}

pub fn get(c: &Connection, exam: i64) -> Result<Value, String> {
    type Row = (
        i64,
        Option<i64>,
        String,
        Option<i64>,
        f64,
        i64,
        i64,
        Option<f64>,
        Option<f64>,
        Option<f64>,
        Option<f64>,
        Option<bool>,
        bool,
    );
    let row: Option<Row> = c
        .query_row(
            "SELECT started, finished, config, time_limit, step, requested, count, points, max_points, raw, grade, passed, timed_out FROM exams WHERE id = ?1",
            [exam],
            |r| {
                Ok((
                    r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?, r.get(9)?,
                    r.get(10)?, r.get(11)?, r.get(12)?,
                ))
            },
        )
        .optional()
        .map_err(err)?;
    let (
        started,
        finished,
        config,
        limit,
        step,
        requested,
        count,
        points,
        max,
        raw,
        grade,
        passed,
        timed_out,
    ) = row.ok_or_else(|| format!("exam {exam} does not exist"))?;
    let list = items(c, exam)?;
    let config: Value = serde_json::from_str(&config).unwrap_or(Value::Null);
    if finished.is_none() {
        return Ok(json!({
            "id": exam,
            "status": "open",
            "started": started,
            "time_limit_s": limit,
            "step": step,
            "requested": requested,
            "count": count,
            "config": config,
            "questions": list.iter().map(|it| { let mut p = it.q.public(); p["pos"] = json!(it.pos); p }).collect::<Vec<_>>(),
        }));
    }
    let mut topics: BTreeMap<(String, String), (u32, u32, f64, f64)> = BTreeMap::new();
    let out: Vec<Value> = list
        .iter()
        .map(|it| {
            let e = topics
                .entry((it.q.subject.clone(), it.q.topic.clone()))
                .or_default();
            e.0 += 1;
            e.1 += u32::from(it.correct == Some(true));
            e.2 += it.awarded.unwrap_or(0.0);
            e.3 += it.q.points;
            let r = it.response.clone().unwrap_or(Value::Null);
            json!({
                "pos": it.pos,
                "question_id": it.q.id,
                "subject": it.q.subject,
                "topic": it.q.topic,
                "prompt": it.q.prompt,
                "answer": it.q.answer.public(),
                "response": r,
                "answered": answered(&it.response),
                "response_display": response_display(&it.q.answer, &r),
                "correct_display": it.q.answer.display(),
                "correct": it.correct == Some(true),
                "awarded": it.awarded.unwrap_or(0.0),
                "points": it.q.points,
                "explanation": it.q.explanation,
                "source": it.q.source,
                "origin": it.q.origin,
            })
        })
        .collect();
    let g = crate::grade::Grade {
        points: points.unwrap_or(0.0),
        max: max.unwrap_or(0.0),
        step,
        raw: raw.unwrap_or(0.0),
        grade: grade.unwrap_or(1.0),
        passed: passed.unwrap_or(false),
    };
    Ok(json!({
        "id": exam,
        "status": "submitted",
        "started": started,
        "finished": finished,
        "duration_ms": finished.map(|f| f - started),
        "time_limit_s": limit,
        "timed_out": timed_out,
        "step": step,
        "requested": requested,
        "count": count,
        "config": config,
        "points": g.points,
        "max": g.max,
        "raw": g.raw,
        "grade": g.grade,
        "passed": g.passed,
        "formula": formula(&g),
        "ai_items": list.iter().filter(|it| matches!(it.q.origin, crate::question::Origin::Ai { .. })).count(),
        "items": out,
        "topics": topics.into_iter().map(|((s, t), (n, ok, p, m))| json!({ "subject": s, "topic": t, "count": n, "correct": ok, "points": p, "max": m })).collect::<Vec<_>>(),
    }))
}

pub fn list(c: &Connection) -> Result<Value, String> {
    let mut st = c
        .prepare(
            "SELECT e.id, e.started, e.finished, e.count, e.requested, e.points, e.max_points, e.grade, e.passed, e.timed_out, e.time_limit, e.step,
               (SELECT COUNT(*) FROM exam_items i WHERE i.exam_id = e.id AND json_extract(i.snapshot, '$.origin.kind') = 'ai'),
               (SELECT group_concat(DISTINCT json_extract(i.snapshot, '$.subject')) FROM exam_items i WHERE i.exam_id = e.id)
             FROM exams e ORDER BY e.started DESC, e.id DESC",
        )
        .map_err(err)?;
    let rows = st
        .query_map([], |r| {
            Ok(json!({
                "id": r.get::<_, i64>(0)?,
                "started": r.get::<_, i64>(1)?,
                "finished": r.get::<_, Option<i64>>(2)?,
                "status": if r.get::<_, Option<i64>>(2)?.is_some() { "submitted" } else { "open" },
                "count": r.get::<_, i64>(3)?,
                "requested": r.get::<_, i64>(4)?,
                "points": r.get::<_, Option<f64>>(5)?,
                "max": r.get::<_, Option<f64>>(6)?,
                "grade": r.get::<_, Option<f64>>(7)?,
                "passed": r.get::<_, Option<bool>>(8)?,
                "timed_out": r.get::<_, bool>(9)?,
                "time_limit_s": r.get::<_, Option<i64>>(10)?,
                "step": r.get::<_, f64>(11)?,
                "ai_items": r.get::<_, i64>(12)?,
                "subjects": r.get::<_, Option<String>>(13)?.unwrap_or_default(),
            }))
        })
        .map_err(err)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(err)?;
    Ok(Value::Array(rows))
}

pub fn delete(c: &Connection, exam: i64) -> Result<(), String> {
    let n = c
        .execute("DELETE FROM exams WHERE id = ?1", [exam])
        .map_err(err)?;
    if n == 0 {
        return Err(format!("exam {exam} does not exist"));
    }
    Ok(())
}
