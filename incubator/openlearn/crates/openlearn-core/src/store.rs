use crate::question::{Answer, Origin, Question};
use crate::schedule::Card;
use crate::{err, now};
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::Serialize;
use std::path::Path;

pub const DB_FILE: &str = "openlearn.sqlite";

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS subjects(id INTEGER PRIMARY KEY, name TEXT NOT NULL UNIQUE);
CREATE TABLE IF NOT EXISTS topics(id INTEGER PRIMARY KEY, subject_id INTEGER NOT NULL REFERENCES subjects(id) ON DELETE CASCADE,
  name TEXT NOT NULL, weight REAL NOT NULL DEFAULT 1, UNIQUE(subject_id, name));
CREATE TABLE IF NOT EXISTS questions(id INTEGER PRIMARY KEY, topic_id INTEGER NOT NULL REFERENCES topics(id) ON DELETE CASCADE,
  kind TEXT NOT NULL, prompt TEXT NOT NULL, answer TEXT NOT NULL, explanation TEXT NOT NULL DEFAULT '', source TEXT NOT NULL DEFAULT '',
  points REAL NOT NULL DEFAULT 1, origin TEXT NOT NULL CHECK(origin IN ('user','imported','ai')), origin_source TEXT, ai_model TEXT, ai_date TEXT,
  created INTEGER NOT NULL, updated INTEGER NOT NULL);
CREATE INDEX IF NOT EXISTS questions_topic ON questions(topic_id);
CREATE TABLE IF NOT EXISTS cards(question_id INTEGER PRIMARY KEY REFERENCES questions(id) ON DELETE CASCADE,
  box INTEGER NOT NULL, due INTEGER NOT NULL, reps INTEGER NOT NULL, lapses INTEGER NOT NULL, last INTEGER);
CREATE TABLE IF NOT EXISTS reviews(id INTEGER PRIMARY KEY, question_id INTEGER REFERENCES questions(id) ON DELETE SET NULL, topic_id INTEGER,
  at INTEGER NOT NULL, day INTEGER NOT NULL, correct INTEGER NOT NULL, box_before INTEGER NOT NULL, box_after INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS exams(id INTEGER PRIMARY KEY, started INTEGER NOT NULL, finished INTEGER, config TEXT NOT NULL, time_limit INTEGER,
  step REAL NOT NULL, requested INTEGER NOT NULL, count INTEGER NOT NULL, points REAL, max_points REAL, raw REAL, grade REAL, passed INTEGER,
  timed_out INTEGER NOT NULL DEFAULT 0);
CREATE TABLE IF NOT EXISTS exam_items(exam_id INTEGER NOT NULL REFERENCES exams(id) ON DELETE CASCADE, pos INTEGER NOT NULL,
  question_id INTEGER, topic_id INTEGER, snapshot TEXT NOT NULL, response TEXT, correct INTEGER, awarded REAL, PRIMARY KEY(exam_id, pos));
";

pub fn open(data: &Path) -> Result<Connection, String> {
    std::fs::create_dir_all(data)
        .map_err(|e| format!("cannot create data folder {}: {e}", data.display()))?;
    let c = Connection::open(data.join(DB_FILE)).map_err(err)?;
    c.busy_timeout(std::time::Duration::from_secs(5))
        .map_err(err)?;
    c.execute_batch("PRAGMA foreign_keys=ON; PRAGMA journal_mode=WAL;")
        .map_err(err)?;
    let v: i64 = c
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .map_err(err)?;
    if v > 1 {
        return Err(format!(
            "the database was written by a newer OpenLearn (schema {v})"
        ));
    }
    c.execute_batch(SCHEMA).map_err(err)?;
    c.execute_batch("PRAGMA user_version=1").map_err(err)?;
    Ok(c)
}

#[derive(Debug, Clone, Serialize)]
pub struct Topic {
    pub id: i64,
    pub subject_id: i64,
    pub name: String,
    pub weight: f64,
    pub questions: i64,
    pub ai: i64,
    pub due: i64,
    pub new: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Subject {
    pub id: i64,
    pub name: String,
    pub topics: Vec<Topic>,
}

pub fn tree(c: &Connection, today: i64) -> Result<Vec<Subject>, String> {
    let mut subjects: Vec<Subject> = c
        .prepare("SELECT id, name FROM subjects ORDER BY name COLLATE NOCASE")
        .map_err(err)?
        .query_map([], |r| {
            Ok(Subject {
                id: r.get(0)?,
                name: r.get(1)?,
                topics: vec![],
            })
        })
        .map_err(err)?
        .collect::<Result<_, _>>()
        .map_err(err)?;
    let mut st = c
        .prepare(
            "SELECT t.id, t.subject_id, t.name, t.weight, COUNT(q.id),
               COALESCE(SUM(q.origin = 'ai'), 0),
               COALESCE(SUM(c.box > 0 AND c.due <= ?1), 0),
               COALESCE(SUM(q.id IS NOT NULL AND (c.box IS NULL OR c.box = 0)), 0)
             FROM topics t LEFT JOIN questions q ON q.topic_id = t.id LEFT JOIN cards c ON c.question_id = q.id
             GROUP BY t.id ORDER BY t.name COLLATE NOCASE",
        )
        .map_err(err)?;
    let topics = st
        .query_map([today], |r| {
            Ok(Topic {
                id: r.get(0)?,
                subject_id: r.get(1)?,
                name: r.get(2)?,
                weight: r.get(3)?,
                questions: r.get(4)?,
                ai: r.get(5)?,
                due: r.get(6)?,
                new: r.get(7)?,
            })
        })
        .map_err(err)?;
    for t in topics {
        let t = t.map_err(err)?;
        if let Some(s) = subjects.iter_mut().find(|s| s.id == t.subject_id) {
            s.topics.push(t);
        }
    }
    Ok(subjects)
}

pub fn clean_name(name: &str, what: &str) -> Result<String, String> {
    let n = name.split_whitespace().collect::<Vec<_>>().join(" ");
    if n.is_empty() {
        return Err(format!("the {what} name is empty"));
    }
    if n.chars().count() > 120 {
        return Err(format!("the {what} name is longer than 120 characters"));
    }
    Ok(n)
}

pub fn save_subject(c: &Connection, id: Option<i64>, name: &str) -> Result<i64, String> {
    let name = clean_name(name, "subject")?;
    let clash: Option<i64> = c
        .query_row(
            "SELECT id FROM subjects WHERE name = ?1 COLLATE NOCASE",
            [&name],
            |r| r.get(0),
        )
        .optional()
        .map_err(err)?;
    if clash.is_some() && clash != id {
        return Err(format!("a subject named \"{name}\" already exists"));
    }
    match id {
        Some(id) => {
            let n = c
                .execute(
                    "UPDATE subjects SET name = ?1 WHERE id = ?2",
                    params![name, id],
                )
                .map_err(err)?;
            if n == 0 {
                return Err(format!("subject {id} does not exist"));
            }
            Ok(id)
        }
        None => {
            c.execute("INSERT INTO subjects(name) VALUES (?1)", [&name])
                .map_err(err)?;
            Ok(c.last_insert_rowid())
        }
    }
}

pub fn save_topic(
    c: &Connection,
    id: Option<i64>,
    subject_id: i64,
    name: &str,
    weight: f64,
) -> Result<i64, String> {
    let name = clean_name(name, "topic")?;
    if !weight.is_finite() || !(0.0..=100.0).contains(&weight) {
        return Err("the topic weight must be between 0 and 100".into());
    }
    let exists: Option<i64> = c
        .query_row("SELECT id FROM subjects WHERE id = ?1", [subject_id], |r| {
            r.get(0)
        })
        .optional()
        .map_err(err)?;
    if exists.is_none() {
        return Err(format!("subject {subject_id} does not exist"));
    }
    let clash: Option<i64> = c
        .query_row(
            "SELECT id FROM topics WHERE subject_id = ?1 AND name = ?2 COLLATE NOCASE",
            params![subject_id, name],
            |r| r.get(0),
        )
        .optional()
        .map_err(err)?;
    if clash.is_some() && clash != id {
        return Err(format!(
            "a topic named \"{name}\" already exists in this subject"
        ));
    }
    match id {
        Some(id) => {
            let n = c
                .execute(
                    "UPDATE topics SET subject_id = ?1, name = ?2, weight = ?3 WHERE id = ?4",
                    params![subject_id, name, weight, id],
                )
                .map_err(err)?;
            if n == 0 {
                return Err(format!("topic {id} does not exist"));
            }
            Ok(id)
        }
        None => {
            c.execute(
                "INSERT INTO topics(subject_id, name, weight) VALUES (?1, ?2, ?3)",
                params![subject_id, name, weight],
            )
            .map_err(err)?;
            Ok(c.last_insert_rowid())
        }
    }
}

pub fn ensure_topic(c: &Connection, subject: &str, topic: &str) -> Result<i64, String> {
    let subject = clean_name(subject, "subject")?;
    let topic = clean_name(topic, "topic")?;
    let sid: Option<i64> = c
        .query_row(
            "SELECT id FROM subjects WHERE name = ?1 COLLATE NOCASE",
            [&subject],
            |r| r.get(0),
        )
        .optional()
        .map_err(err)?;
    let sid = match sid {
        Some(s) => s,
        None => save_subject(c, None, &subject)?,
    };
    let tid: Option<i64> = c
        .query_row(
            "SELECT id FROM topics WHERE subject_id = ?1 AND name = ?2 COLLATE NOCASE",
            params![sid, topic],
            |r| r.get(0),
        )
        .optional()
        .map_err(err)?;
    match tid {
        Some(t) => Ok(t),
        None => save_topic(c, None, sid, &topic, 1.0),
    }
}

pub fn find_topic(c: &Connection, subject: &str, topic: &str) -> Result<Option<i64>, String> {
    c.query_row(
        "SELECT t.id FROM topics t JOIN subjects s ON s.id = t.subject_id
         WHERE s.name = ?1 COLLATE NOCASE AND t.name = ?2 COLLATE NOCASE",
        params![
            subject.split_whitespace().collect::<Vec<_>>().join(" "),
            topic.split_whitespace().collect::<Vec<_>>().join(" ")
        ],
        |r| r.get(0),
    )
    .optional()
    .map_err(err)
}

const Q_COLS: &str =
    "q.id, q.topic_id, s.name, t.name, q.prompt, q.answer, q.explanation, q.source, q.points,
  q.origin, q.origin_source, q.ai_model, q.ai_date, q.created, q.updated";

fn q_row(r: &Row) -> rusqlite::Result<Question> {
    let answer: String = r.get(5)?;
    let answer: Answer = serde_json::from_str(&answer).map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(5, rusqlite::types::Type::Text, Box::new(e))
    })?;
    let kind: String = r.get(9)?;
    let origin = match kind.as_str() {
        "ai" => Origin::Ai {
            model: r.get::<_, Option<String>>(11)?.unwrap_or_default(),
            date: r.get::<_, Option<String>>(12)?.unwrap_or_default(),
        },
        "imported" => Origin::Imported {
            source: r.get::<_, Option<String>>(10)?.unwrap_or_default(),
        },
        _ => Origin::User,
    };
    Ok(Question {
        id: r.get(0)?,
        topic_id: r.get(1)?,
        subject: r.get(2)?,
        topic: r.get(3)?,
        prompt: r.get(4)?,
        answer,
        explanation: r.get(6)?,
        source: r.get(7)?,
        points: r.get(8)?,
        origin,
        created: r.get(13)?,
        updated: r.get(14)?,
    })
}

#[derive(Debug, Clone, Default, serde::Deserialize)]
pub struct Filter {
    pub subject_id: Option<i64>,
    pub topic_id: Option<i64>,
    pub origin: Option<String>,
    pub kind: Option<String>,
    pub search: Option<String>,
    pub ids: Option<Vec<i64>>,
}

pub fn questions(c: &Connection, f: &Filter) -> Result<Vec<Question>, String> {
    let mut sql = format!(
        "SELECT {Q_COLS} FROM questions q JOIN topics t ON t.id = q.topic_id JOIN subjects s ON s.id = t.subject_id WHERE 1=1"
    );
    let mut args: Vec<rusqlite::types::Value> = vec![];
    if let Some(s) = f.subject_id {
        sql += " AND s.id = ?";
        args.push(s.into());
    }
    if let Some(t) = f.topic_id {
        sql += " AND t.id = ?";
        args.push(t.into());
    }
    match f.origin.as_deref() {
        None | Some("") | Some("all") => {}
        Some("not_ai") => sql += " AND q.origin <> 'ai'",
        Some(o @ ("user" | "imported" | "ai")) => {
            sql += " AND q.origin = ?";
            args.push(o.to_string().into());
        }
        Some(o) => return Err(format!("unknown origin filter {o}")),
    }
    if let Some(k) = f.kind.as_deref().filter(|k| !k.is_empty() && *k != "all") {
        sql += " AND q.kind = ?";
        args.push(k.to_string().into());
    }
    if let Some(s) = f.search.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        sql += " AND (q.prompt LIKE ? ESCAPE '\\' OR q.explanation LIKE ? ESCAPE '\\' OR q.source LIKE ? ESCAPE '\\')";
        let pat = format!(
            "%{}%",
            s.replace('\\', "\\\\")
                .replace('%', "\\%")
                .replace('_', "\\_")
        );
        for _ in 0..3 {
            args.push(pat.clone().into());
        }
    }
    if let Some(ids) = &f.ids {
        sql += &format!(
            " AND q.id IN ({})",
            ids.iter()
                .map(|i| i.to_string())
                .collect::<Vec<_>>()
                .join(",")
        );
        if ids.is_empty() {
            return Ok(vec![]);
        }
    }
    sql += " ORDER BY s.name COLLATE NOCASE, t.name COLLATE NOCASE, q.id";
    let mut st = c.prepare(&sql).map_err(err)?;
    let rows = st
        .query_map(rusqlite::params_from_iter(args), q_row)
        .map_err(err)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(err)?;
    Ok(rows)
}

pub fn question(c: &Connection, id: i64) -> Result<Question, String> {
    questions(
        c,
        &Filter {
            ids: Some(vec![id]),
            ..Default::default()
        },
    )?
    .pop()
    .ok_or_else(|| format!("question {id} does not exist"))
}

pub struct NewQuestion {
    pub topic_id: i64,
    pub prompt: String,
    pub answer: Answer,
    pub explanation: String,
    pub source: String,
    pub points: f64,
    pub origin: Origin,
}

pub fn validate_fields(prompt: &str, answer: &Answer, points: f64) -> Vec<String> {
    let mut e = vec![];
    if prompt.trim().is_empty() {
        e.push("the question text is empty".into());
    }
    if prompt.chars().count() > 4000 {
        e.push("the question text is longer than 4000 characters".into());
    }
    if !points.is_finite() || points <= 0.0 || points > 1000.0 {
        e.push("points must be greater than 0 and at most 1000".into());
    }
    e.extend(answer.validate());
    e
}

pub fn insert_question(c: &Connection, q: &NewQuestion) -> Result<i64, String> {
    let e = validate_fields(&q.prompt, &q.answer, q.points);
    if !e.is_empty() {
        return Err(e.join("; "));
    }
    let (src, model, date) = match &q.origin {
        Origin::User => (None, None, None),
        Origin::Imported { source } => (Some(source.clone()), None, None),
        Origin::Ai { model, date } => (None, Some(model.clone()), Some(date.clone())),
    };
    let t = now();
    c.execute(
        "INSERT INTO questions(topic_id, kind, prompt, answer, explanation, source, points, origin, origin_source, ai_model, ai_date, created, updated)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?12)",
        params![
            q.topic_id,
            q.answer.kind(),
            q.prompt.trim(),
            serde_json::to_string(&q.answer).map_err(err)?,
            q.explanation.trim(),
            q.source.trim(),
            q.points,
            q.origin.kind(),
            src,
            model,
            date,
            t
        ],
    )
    .map_err(err)?;
    Ok(c.last_insert_rowid())
}

pub fn update_question(c: &Connection, id: i64, q: &NewQuestion) -> Result<(), String> {
    let e = validate_fields(&q.prompt, &q.answer, q.points);
    if !e.is_empty() {
        return Err(e.join("; "));
    }
    let n = c
        .execute(
            "UPDATE questions SET topic_id = ?1, kind = ?2, prompt = ?3, answer = ?4, explanation = ?5, source = ?6, points = ?7, updated = ?8
             WHERE id = ?9",
            params![
                q.topic_id,
                q.answer.kind(),
                q.prompt.trim(),
                serde_json::to_string(&q.answer).map_err(err)?,
                q.explanation.trim(),
                q.source.trim(),
                q.points,
                now(),
                id
            ],
        )
        .map_err(err)?;
    if n == 0 {
        return Err(format!("question {id} does not exist"));
    }
    Ok(())
}

pub fn card(c: &Connection, id: i64) -> Result<Card, String> {
    Ok(c.query_row(
        "SELECT box, due, reps, lapses, last FROM cards WHERE question_id = ?1",
        [id],
        |r| {
            Ok(Card {
                bx: r.get(0)?,
                due: r.get(1)?,
                reps: r.get(2)?,
                lapses: r.get(3)?,
                last: r.get(4)?,
            })
        },
    )
    .optional()
    .map_err(err)?
    .unwrap_or_else(Card::new_card))
}

pub fn put_card(c: &Connection, id: i64, k: &Card) -> Result<(), String> {
    c.execute(
        "INSERT INTO cards(question_id, box, due, reps, lapses, last) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT(question_id) DO UPDATE SET box = ?2, due = ?3, reps = ?4, lapses = ?5, last = ?6",
        params![id, k.bx, k.due, k.reps, k.lapses, k.last],
    )
    .map_err(err)?;
    Ok(())
}
