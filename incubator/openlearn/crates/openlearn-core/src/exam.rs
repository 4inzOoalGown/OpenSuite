use crate::draw::{choice_order, choice_rng, draw, valid_order, Pool};
use crate::grade::{award, formula, swiss, valid_step};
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
    #[serde(default)]
    pub topic_ids: Option<Vec<i64>>,
    #[serde(default)]
    pub factors: BTreeMap<String, f64>,
    #[serde(default)]
    pub shuffle: Option<bool>,
    #[serde(default)]
    pub partial: bool,
}

pub const HEARTBEAT_GAP_MS: i64 = 20_000;

pub fn plan(c: &Connection, cfg: &ExamConfig) -> Result<Vec<(Pool, String, f64)>, String> {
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
            if cfg
                .topic_ids
                .as_ref()
                .is_some_and(|ids| !ids.contains(&t.id))
            {
                continue;
            }
            let factor = cfg
                .factors
                .get(&t.id.to_string())
                .copied()
                .unwrap_or(t.factor);
            if !factor.is_finite() || !(0.1..=10.0).contains(&factor) {
                return Err(format!(
                    "the score factor of topic \"{}\" must be between 0.1 and 10",
                    t.name
                ));
            }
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
                factor,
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
    if cfg.topic_ids.as_ref().is_some_and(|t| t.is_empty()) {
        return Err("choose at least one topic".into());
    }
    let planned = plan(c, cfg)?;
    let factors: BTreeMap<i64, f64> = planned.iter().map(|p| (p.0.topic, p.2)).collect();
    let pools: Vec<Pool> = planned.into_iter().map(|p| p.0).collect();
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
    let mut stored = cfg.clone();
    stored.seed = Some(seed);
    let shuffle = match cfg.shuffle {
        Some(s) => s,
        None => crate::srs::shuffle_choices(c)?,
    };
    stored.shuffle = Some(shuffle);
    let mut rng = choice_rng(seed);
    let tx = c.transaction().map_err(err)?;
    tx.execute(
        "INSERT INTO exams(started, config, time_limit, step, requested, count, state, active_ms, last_seen, current_pos, partial)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'in_progress', 0, ?1, 0, ?7)",
        params![
            started,
            serde_json::to_string(&stored).map_err(err)?,
            cfg.time_limit_min.map(|m| m as i64 * 60),
            cfg.step,
            cfg.count as i64,
            ids.len() as i64,
            cfg.partial
        ],
    )
    .map_err(err)?;
    let exam = tx.last_insert_rowid();
    for (pos, id) in ids.iter().enumerate() {
        let q = by_id[id];
        let order = if shuffle {
            choice_order(q, &mut rng)
        } else {
            None
        };
        tx.execute(
            "INSERT INTO exam_items(exam_id, pos, question_id, topic_id, snapshot, factor, choice_order) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                exam,
                pos as i64,
                q.id,
                q.topic_id,
                serde_json::to_string(q).map_err(err)?,
                factors.get(&q.topic_id).copied().unwrap_or(1.0),
                order.map(|o| serde_json::to_string(&o)).transpose().map_err(err)?
            ],
        )
        .map_err(err)?;
    }
    tx.commit().map_err(err)?;
    let mut v = get(c, exam)?;
    v["available"] = json!(available);
    Ok(v)
}

struct Head {
    limit: Option<i64>,
    step: f64,
    state: String,
    active_ms: i64,
    last_seen: Option<i64>,
    current_pos: i64,
    partial: bool,
}

fn head(c: &Connection, exam: i64) -> Result<Head, String> {
    c.query_row(
        "SELECT time_limit, step, state, active_ms, last_seen, current_pos, partial FROM exams WHERE id = ?1",
        [exam],
        |r| {
            Ok(Head {
                limit: r.get(0)?,
                step: r.get(1)?,
                state: r.get(2)?,
                active_ms: r.get(3)?,
                last_seen: r.get(4)?,
                current_pos: r.get(5)?,
                partial: r.get(6)?,
            })
        },
    )
    .optional()
    .map_err(err)?
    .ok_or_else(|| format!("exam {exam} does not exist"))
}

fn touch(c: &Connection, exam: i64, h: &Head, t: i64, pos: Option<i64>) -> Result<i64, String> {
    let delta = match h.last_seen {
        Some(l) if t >= l && t - l <= HEARTBEAT_GAP_MS => t - l,
        _ => 0,
    };
    let active = h.active_ms + delta;
    if delta > 0 {
        c.execute(
            "UPDATE exam_items SET ms = COALESCE(ms, 0) + ?3 WHERE exam_id = ?1 AND pos = ?2",
            params![exam, h.current_pos, delta],
        )
        .map_err(err)?;
    }
    let pos = pos.unwrap_or(h.current_pos);
    c.execute(
        "UPDATE exams SET active_ms = ?2, last_seen = ?3, current_pos = ?4 WHERE id = ?1",
        params![exam, active, t, pos],
    )
    .map_err(err)?;
    Ok(active)
}

fn remaining(limit: Option<i64>, active: i64) -> Option<i64> {
    limit.map(|l| l * 1000 - active)
}

fn not_open(state: &str) -> String {
    match state {
        "submitted" => "this exam was already submitted".into(),
        "abandoned" => "this exam was abandoned".into(),
        s => format!("this exam is {s}"),
    }
}

fn immediate(c: &mut Connection) -> Result<rusqlite::Transaction<'_>, String> {
    c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(err)
}

pub fn answer(
    c: &mut Connection,
    exam: i64,
    pos: i64,
    response: &Value,
    view: Option<i64>,
) -> Result<Value, String> {
    let tx = immediate(c)?;
    let h = head(&tx, exam)?;
    if h.state != "in_progress" {
        return Err(not_open(&h.state));
    }
    let snap: Option<String> = tx
        .query_row(
            "SELECT snapshot FROM exam_items WHERE exam_id = ?1 AND pos = ?2",
            params![exam, pos],
            |r| r.get(0),
        )
        .optional()
        .map_err(err)?;
    let q: Question = serde_json::from_str(
        &snap.ok_or_else(|| format!("exam {exam} has no question at position {pos}"))?,
    )
    .map_err(err)?;
    let t = now();
    let active = touch(&tx, exam, &h, t, view)?;
    if h.limit.is_some_and(|l| active > l * 1000 + GRACE_MS) {
        return Err("the time limit of this exam is over; it can only be submitted".into());
    }
    if !response.is_null() {
        q.answer
            .check(response)
            .map_err(|e| format!("cannot store the answer: {e}"))?;
    }
    let stored = if answered(&Some(response.clone())) {
        Some(serde_json::to_string(response).map_err(err)?)
    } else {
        None
    };
    tx.execute(
        "UPDATE exam_items SET response = ?3, saved_at = ?4 WHERE exam_id = ?1 AND pos = ?2",
        params![exam, pos, stored, t],
    )
    .map_err(err)?;
    tx.execute(
        "UPDATE exams SET revision = revision + 1 WHERE id = ?1",
        [exam],
    )
    .map_err(err)?;
    let (revision, n): (i64, i64) = tx
        .query_row(
            "SELECT revision, (SELECT COUNT(*) FROM exam_items WHERE exam_id = ?1 AND response IS NOT NULL) FROM exams WHERE id = ?1",
            [exam],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(err)?;
    crate::fault::point("exam_answer_before_commit");
    tx.commit().map_err(err)?;
    crate::fault::point("exam_answer_committed");
    Ok(json!({
        "id": exam,
        "pos": pos,
        "saved": true,
        "saved_at": t,
        "response": if stored.is_some() { response.clone() } else { Value::Null },
        "revision": revision,
        "answered": n,
        "active_ms": active,
        "remaining_ms": remaining(h.limit, active),
    }))
}

pub fn tick(c: &mut Connection, exam: i64, view: Option<i64>) -> Result<Value, String> {
    let tx = immediate(c)?;
    let h = head(&tx, exam)?;
    if h.state != "in_progress" {
        return Ok(
            json!({ "id": exam, "state": h.state, "active_ms": h.active_ms, "remaining_ms": remaining(h.limit, h.active_ms) }),
        );
    }
    let active = touch(&tx, exam, &h, now(), view)?;
    tx.commit().map_err(err)?;
    Ok(
        json!({ "id": exam, "state": "in_progress", "active_ms": active, "remaining_ms": remaining(h.limit, active) }),
    )
}

pub fn resume(c: &mut Connection, exam: i64) -> Result<Value, String> {
    let tx = immediate(c)?;
    let h = head(&tx, exam)?;
    if h.state == "in_progress" {
        tx.execute(
            "UPDATE exams SET last_seen = ?2 WHERE id = ?1",
            params![exam, now()],
        )
        .map_err(err)?;
    }
    tx.commit().map_err(err)?;
    get(c, exam)
}

pub fn abandon(c: &mut Connection, exam: i64) -> Result<Value, String> {
    let tx = immediate(c)?;
    let h = head(&tx, exam)?;
    match h.state.as_str() {
        "in_progress" => {
            let active = touch(&tx, exam, &h, now(), None)?;
            tx.execute(
                "UPDATE exams SET state = 'abandoned', abandoned = ?2, active_ms = ?3 WHERE id = ?1 AND state = 'in_progress'",
                params![exam, now(), active],
            )
            .map_err(err)?;
            tx.commit().map_err(err)?;
        }
        "abandoned" => drop(tx),
        s => return Err(not_open(s)),
    }
    get(c, exam)
}

pub fn unfinished(c: &Connection) -> Result<Value, String> {
    let mut st = c
        .prepare(
            "SELECT e.id, e.started, e.count, e.time_limit, e.active_ms, e.last_seen, e.current_pos,
               (SELECT COUNT(*) FROM exam_items i WHERE i.exam_id = e.id AND i.response IS NOT NULL),
               (SELECT group_concat(DISTINCT json_extract(i.snapshot, '$.subject')) FROM exam_items i WHERE i.exam_id = e.id)
             FROM exams e WHERE e.state = 'in_progress' ORDER BY e.started DESC, e.id DESC",
        )
        .map_err(err)?;
    let rows = st
        .query_map([], |r| {
            let limit: Option<i64> = r.get(3)?;
            let active: i64 = r.get(4)?;
            Ok(json!({
                "id": r.get::<_, i64>(0)?,
                "started": r.get::<_, i64>(1)?,
                "count": r.get::<_, i64>(2)?,
                "time_limit_s": limit,
                "active_ms": active,
                "remaining_ms": remaining(limit, active),
                "last_seen": r.get::<_, Option<i64>>(5)?,
                "current_pos": r.get::<_, i64>(6)?,
                "answered": r.get::<_, i64>(7)?,
                "subjects": r.get::<_, Option<String>>(8)?.unwrap_or_default(),
            }))
        })
        .map_err(err)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(err)?;
    Ok(Value::Array(rows))
}

struct Item {
    pos: i64,
    q: Question,
    response: Option<Value>,
    correct: Option<bool>,
    awarded: Option<f64>,
    factor: f64,
    ms: Option<i64>,
    saved_at: Option<i64>,
    order: Option<Vec<usize>>,
}

fn items(c: &Connection, exam: i64) -> Result<Vec<Item>, String> {
    let mut st = c
        .prepare("SELECT pos, snapshot, response, correct, awarded, factor, ms, saved_at, choice_order FROM exam_items WHERE exam_id = ?1 ORDER BY pos")
        .map_err(err)?;
    let rows = st
        .query_map([exam], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, Option<String>>(2)?,
                r.get::<_, Option<bool>>(3)?,
                r.get::<_, Option<f64>>(4)?,
                r.get::<_, f64>(5)?,
                r.get::<_, Option<i64>>(6)?,
                r.get::<_, Option<i64>>(7)?,
                r.get::<_, Option<String>>(8)?,
            ))
        })
        .map_err(err)?;
    let mut out = vec![];
    for r in rows {
        let (pos, snap, resp, correct, awarded, factor, ms, saved_at, order) = r.map_err(err)?;
        let q: Question = serde_json::from_str(&snap).map_err(err)?;
        let n = q.answer.choices().map_or(0, |c| c.len());
        out.push(Item {
            pos,
            q,
            order: order
                .and_then(|s| serde_json::from_str::<Vec<usize>>(&s).ok())
                .filter(|o| valid_order(o, n)),
            response: resp.and_then(|s| serde_json::from_str(&s).ok()),
            correct,
            awarded,
            factor,
            ms,
            saved_at,
        });
    }
    Ok(out)
}

fn in_order(order: &Option<Vec<usize>>, list: &[usize]) -> Vec<usize> {
    match order {
        Some(o) => o.iter().copied().filter(|i| list.contains(i)).collect(),
        None => list.to_vec(),
    }
}

fn shown_answer(it: &Item) -> Answer {
    match &it.q.answer {
        Answer::Multiple { choices, correct } => Answer::Multiple {
            choices: choices.clone(),
            correct: in_order(&it.order, correct),
        },
        a => a.clone(),
    }
}

fn shown_response(it: &Item, r: &Value) -> Value {
    match (&it.q.answer, r) {
        (Answer::Multiple { .. }, Value::Array(a)) => {
            let ticks: Vec<usize> = a
                .iter()
                .filter_map(|v| v.as_u64().map(|n| n as usize))
                .collect();
            json!(in_order(&it.order, &ticks))
        }
        _ => r.clone(),
    }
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

pub fn submit(
    c: &mut Connection,
    exam: i64,
    responses: &Value,
    today: Option<i64>,
) -> Result<Value, String> {
    let empty = serde_json::Map::new();
    let resp = match responses {
        Value::Object(o) => o,
        Value::Null => &empty,
        _ => return Err("responses must be an object keyed by question position".into()),
    };
    let tx = immediate(c)?;
    let h = head(&tx, exam)?;
    match h.state.as_str() {
        "in_progress" => {}
        "submitted" => {
            drop(tx);
            let mut v = get(c, exam)?;
            v["already_submitted"] = json!(true);
            return Ok(v);
        }
        s => return Err(not_open(s)),
    }
    let t = now();
    let active = touch(&tx, exam, &h, t, None)?;
    let list = items(&tx, exam)?;
    let timed_out = h.limit.is_some_and(|l| active > l * 1000 + GRACE_MS);
    let (mut points, mut max) = (0.0, 0.0);
    for it in &list {
        let r = match resp.get(&it.pos.to_string()) {
            Some(v) if !timed_out => v.clone(),
            _ => it.response.clone().unwrap_or(Value::Null),
        };
        let given = answered(&Some(r.clone()));
        let ok = given && it.q.answer.check(&r).unwrap_or(false);
        let weight = it.q.points * it.factor;
        let awarded = if ok {
            weight
        } else if given && h.partial {
            award(weight, it.q.answer.share(&r).unwrap_or(0.0))
        } else {
            0.0
        };
        points += awarded;
        max += weight;
        tx.execute(
            "UPDATE exam_items SET response = ?1, correct = ?2, awarded = ?3 WHERE exam_id = ?4 AND pos = ?5",
            params![
                if answered(&Some(r.clone())) { Some(serde_json::to_string(&r).map_err(err)?) } else { None },
                ok,
                awarded,
                exam,
                it.pos
            ],
        )
        .map_err(err)?;
        let exists: bool = tx
            .query_row(
                "SELECT COUNT(*) FROM questions WHERE id = ?1",
                [it.q.id],
                |r| r.get::<_, i64>(0),
            )
            .map_err(err)?
            > 0;
        if exists {
            crate::study::record_mistake(&tx, it.q.id, ok, t)?;
        }
    }
    let g = swiss(points, max, h.step)?;
    let n = tx
        .execute(
            "UPDATE exams SET state = 'submitted', finished = ?1, points = ?2, max_points = ?3, raw = ?4, grade = ?5, passed = ?6, timed_out = ?7,
               day = ?9 WHERE id = ?8 AND state = 'in_progress'",
            params![t, points, max, g.raw, g.grade, g.passed, timed_out, exam, today.unwrap_or(t / 86_400_000)],
        )
        .map_err(err)?;
    if n != 1 {
        return Err("the exam changed while it was submitted; try again".into());
    }
    crate::fault::point("exam_submit_before_commit");
    tx.commit().map_err(err)?;
    crate::fault::point("exam_submit_committed");
    get(c, exam)
}

fn item_public(it: &Item) -> Value {
    let mut p = it.q.public();
    p["pos"] = json!(it.pos);
    p["factor"] = json!(it.factor);
    p["order"] = json!(it.order);
    p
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
        (String, i64, i64, i64, Option<i64>, bool),
    );
    let row: Option<Row> = c
        .query_row(
            "SELECT started, finished, config, time_limit, step, requested, count, points, max_points, raw, grade, passed, timed_out,
               state, active_ms, current_pos, revision, abandoned, partial FROM exams WHERE id = ?1",
            [exam],
            |r| {
                Ok((
                    r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?, r.get(9)?,
                    r.get(10)?, r.get(11)?, r.get(12)?,
                    (r.get(13)?, r.get(14)?, r.get(15)?, r.get(16)?, r.get(17)?, r.get(18)?),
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
        (state, active_ms, current_pos, revision, abandoned, partial),
    ) = row.ok_or_else(|| format!("exam {exam} does not exist"))?;
    let list = items(c, exam)?;
    let config: Value = serde_json::from_str(&config).unwrap_or(Value::Null);
    if state != "submitted" {
        let responses: serde_json::Map<String, Value> = list
            .iter()
            .filter_map(|it| it.response.clone().map(|r| (it.pos.to_string(), r)))
            .collect();
        let saved: serde_json::Map<String, Value> = list
            .iter()
            .filter_map(|it| it.saved_at.map(|s| (it.pos.to_string(), json!(s))))
            .collect();
        return Ok(json!({
            "id": exam,
            "status": if state == "in_progress" { "open" } else { state.as_str() },
            "state": state,
            "started": started,
            "abandoned": abandoned,
            "time_limit_s": limit,
            "step": step,
            "partial": partial,
            "requested": requested,
            "count": count,
            "config": config,
            "active_ms": active_ms,
            "remaining_ms": remaining(limit, active_ms),
            "current_pos": current_pos,
            "revision": revision,
            "answered": responses.len(),
            "responses": responses,
            "saved_at": saved,
            "server_now": now(),
            "questions": list.iter().map(item_public).collect::<Vec<_>>(),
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
            e.3 += it.q.points * it.factor;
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
                "order": it.order,
                "correct_choices": it.q.answer.correct_choices(),
                "response_display": response_display(&it.q.answer, &shown_response(it, &r)),
                "correct_display": shown_answer(it).display(),
                "correct": it.correct == Some(true),
                "awarded": it.awarded.unwrap_or(0.0),
                "points": it.q.points * it.factor,
                "base_points": it.q.points,
                "factor": it.factor,
                "ms": it.ms,
                "explanation": it.q.explanation,
                "source": it.q.source,
                "reference": it.q.reference,
                "images": it.q.images,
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
        "state": "submitted",
        "started": started,
        "finished": finished,
        "duration_ms": active_ms,
        "wall_ms": finished.map(|f| f - started),
        "time_limit_s": limit,
        "timed_out": timed_out,
        "step": step,
        "partial": partial,
        "requested": requested,
        "count": count,
        "config": config,
        "points": g.points,
        "max": g.max,
        "raw": g.raw,
        "grade": g.grade,
        "passed": g.passed,
        "formula": formula(&g),
        "weighted": list.iter().any(|it| (it.factor - 1.0).abs() > 1e-9),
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
               (SELECT group_concat(DISTINCT json_extract(i.snapshot, '$.subject')) FROM exam_items i WHERE i.exam_id = e.id),
               e.state, e.active_ms,
               (SELECT COUNT(*) FROM exam_items i WHERE i.exam_id = e.id AND i.response IS NOT NULL), e.partial
             FROM exams e ORDER BY e.started DESC, e.id DESC",
        )
        .map_err(err)?;
    let rows = st
        .query_map([], |r| {
            let state: String = r.get(14)?;
            Ok(json!({
                "id": r.get::<_, i64>(0)?,
                "started": r.get::<_, i64>(1)?,
                "finished": r.get::<_, Option<i64>>(2)?,
                "status": if state == "in_progress" { "open" } else { state.as_str() },
                "state": state,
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
                "active_ms": r.get::<_, i64>(15)?,
                "answered": r.get::<_, i64>(16)?,
                "partial": r.get::<_, bool>(17)?,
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
