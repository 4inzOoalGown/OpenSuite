use crate::question::{Answer, Origin, Question, SourceRef};
use crate::schedule::Card;
use crate::{err, now};
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::Serialize;
use std::path::Path;

pub const DB_FILE: &str = "openlearn.sqlite";
pub const SCHEMA_VERSION: i64 = 4;

const SCHEMA_V1: &str = "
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

const MIGRATE_V2: &str = "
ALTER TABLE exams ADD COLUMN state TEXT NOT NULL DEFAULT 'in_progress' CHECK(state IN ('in_progress','submitted','abandoned'));
ALTER TABLE exams ADD COLUMN active_ms INTEGER NOT NULL DEFAULT 0;
ALTER TABLE exams ADD COLUMN last_seen INTEGER;
ALTER TABLE exams ADD COLUMN current_pos INTEGER NOT NULL DEFAULT 0;
ALTER TABLE exams ADD COLUMN revision INTEGER NOT NULL DEFAULT 0;
ALTER TABLE exams ADD COLUMN abandoned INTEGER;
UPDATE exams SET state = 'submitted', active_ms = MAX(0, finished - started) WHERE finished IS NOT NULL;
ALTER TABLE exams ADD COLUMN day INTEGER;
UPDATE exams SET day = finished / 86400000 WHERE finished IS NOT NULL;
ALTER TABLE exam_items ADD COLUMN saved_at INTEGER;
ALTER TABLE exam_items ADD COLUMN ms INTEGER;
CREATE INDEX IF NOT EXISTS exams_state ON exams(state);
";

const MIGRATE_V3: &str = "
CREATE TABLE settings(key TEXT PRIMARY KEY, value TEXT NOT NULL);
ALTER TABLE cards ADD COLUMN fsrs_s REAL;
ALTER TABLE cards ADD COLUMN fsrs_d REAL;
ALTER TABLE cards ADD COLUMN fsrs_last INTEGER;
ALTER TABLE cards ADD COLUMN fsrs_due INTEGER;
ALTER TABLE reviews ADD COLUMN ms INTEGER;
ALTER TABLE reviews ADD COLUMN mode TEXT NOT NULL DEFAULT 'practice';
ALTER TABLE reviews ADD COLUMN scheduler TEXT;
CREATE INDEX reviews_question ON reviews(question_id);
CREATE INDEX reviews_topic_day ON reviews(topic_id, day);
CREATE TABLE mistakes(question_id INTEGER PRIMARY KEY REFERENCES questions(id) ON DELETE CASCADE,
  wrong INTEGER NOT NULL, streak INTEGER NOT NULL, first_at INTEGER NOT NULL, last_at INTEGER NOT NULL);
ALTER TABLE topics ADD COLUMN factor REAL NOT NULL DEFAULT 1;
ALTER TABLE exam_items ADD COLUMN factor REAL NOT NULL DEFAULT 1;
CREATE TABLE attachments(sha256 TEXT PRIMARY KEY, mime TEXT NOT NULL, size INTEGER NOT NULL, name TEXT NOT NULL, created INTEGER NOT NULL);
CREATE TABLE question_images(question_id INTEGER NOT NULL REFERENCES questions(id) ON DELETE CASCADE, pos INTEGER NOT NULL,
  sha256 TEXT NOT NULL REFERENCES attachments(sha256), PRIMARY KEY(question_id, pos));
CREATE TABLE documents(id INTEGER PRIMARY KEY, sha256 TEXT NOT NULL UNIQUE, title TEXT NOT NULL, file_name TEXT NOT NULL,
  pages INTEGER NOT NULL, size INTEGER NOT NULL, imported INTEGER NOT NULL);
CREATE TABLE document_pages(document_id INTEGER NOT NULL REFERENCES documents(id) ON DELETE CASCADE, page INTEGER NOT NULL,
  text TEXT NOT NULL, PRIMARY KEY(document_id, page));
ALTER TABLE questions ADD COLUMN ref_title TEXT;
ALTER TABLE questions ADD COLUMN ref_sha256 TEXT;
ALTER TABLE questions ADD COLUMN ref_page INTEGER;
ALTER TABLE questions ADD COLUMN ref_excerpt TEXT;
";

const MIGRATE_V4: &str = "
ALTER TABLE questions ADD COLUMN keep_order INTEGER NOT NULL DEFAULT 0;
ALTER TABLE exams ADD COLUMN partial INTEGER NOT NULL DEFAULT 0;
ALTER TABLE exam_items ADD COLUMN choice_order TEXT;
";

pub fn open(data: &Path) -> Result<Connection, String> {
    static SETUP: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _setup = SETUP.lock().unwrap_or_else(|e| e.into_inner());
    let mut tries = 0;
    loop {
        match open_unlocked(data) {
            Err(e) if tries < 50 && format!("{e:?}").contains("database is locked") => {
                tries += 1;
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            r => return r,
        }
    }
}

fn open_unlocked(data: &Path) -> Result<Connection, String> {
    std::fs::create_dir_all(data)
        .map_err(|e| format!("cannot create data folder {}: {e}", data.display()))?;
    let path = data.join(DB_FILE);
    let mut c = Connection::open(&path).map_err(err)?;
    c.busy_timeout(std::time::Duration::from_secs(10))
        .map_err(err)?;
    c.execute_batch("PRAGMA foreign_keys=ON; PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL;")
        .map_err(err)?;
    let v = user_version(&c)?;
    if v > SCHEMA_VERSION {
        return Err(format!(
            "the database was written by a newer OpenLearn (schema {v})"
        ));
    }
    if v < SCHEMA_VERSION {
        if v >= 1 {
            let backup = data.join(format!("{DB_FILE}.v{v}.bak"));
            if !backup.exists() {
                c.execute("VACUUM INTO ?1", [backup.display().to_string()])
                    .map_err(|e| format!("cannot back up the database before the upgrade: {e}"))?;
            }
        }
        migrate(&mut c)?;
    }
    Ok(c)
}

pub fn user_version(c: &Connection) -> Result<i64, String> {
    c.query_row("PRAGMA user_version", [], |r| r.get(0))
        .map_err(err)
}

fn migrate(c: &mut Connection) -> Result<(), String> {
    let tx = c
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(err)?;
    let v = user_version(&tx)?;
    let fresh = v == 0;
    if fresh {
        tx.execute_batch(SCHEMA_V1).map_err(err)?;
    }
    if v < 2 {
        tx.execute_batch(MIGRATE_V2)
            .map_err(|e| format!("database upgrade to schema 2 failed: {e}"))?;
    }
    if v < 3 {
        tx.execute_batch(MIGRATE_V3)
            .map_err(|e| format!("database upgrade to schema 3 failed: {e}"))?;
        crate::srs::migrate_cards(&tx)?;
        crate::study::seed_mistakes(&tx)?;
        tx.execute(
            "INSERT OR IGNORE INTO settings(key, value) VALUES ('migrated_from', ?1)",
            [v.to_string()],
        )
        .map_err(err)?;
    }
    if v < 4 {
        tx.execute_batch(MIGRATE_V4)
            .map_err(|e| format!("database upgrade to schema 4 failed: {e}"))?;
        if v == 3 {
            crate::srs::put_setting(&tx, "migrated_from", "3")?;
        }
    }
    tx.execute_batch(&format!("PRAGMA user_version={SCHEMA_VERSION}"))
        .map_err(err)?;
    tx.commit().map_err(err)
}

#[derive(Debug, Clone, Serialize)]
pub struct Topic {
    pub id: i64,
    pub subject_id: i64,
    pub name: String,
    pub weight: f64,
    pub factor: f64,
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
    let due = crate::srs::due_condition(c)?;
    let mut st = c
        .prepare(&format!(
            "SELECT t.id, t.subject_id, t.name, t.weight, t.factor, COUNT(q.id),
               COALESCE(SUM(q.origin = 'ai'), 0),
               COALESCE(SUM({due}), 0),
               COALESCE(SUM(q.id IS NOT NULL AND (c.box IS NULL OR c.box = 0)), 0)
             FROM topics t LEFT JOIN questions q ON q.topic_id = t.id LEFT JOIN cards c ON c.question_id = q.id
             GROUP BY t.id ORDER BY t.name COLLATE NOCASE"
        ))
        .map_err(err)?;
    let topics = st
        .query_map([today], |r| {
            Ok(Topic {
                id: r.get(0)?,
                subject_id: r.get(1)?,
                name: r.get(2)?,
                weight: r.get(3)?,
                factor: r.get(4)?,
                questions: r.get(5)?,
                ai: r.get(6)?,
                due: r.get(7)?,
                new: r.get(8)?,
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
    factor: Option<f64>,
) -> Result<i64, String> {
    let name = clean_name(name, "topic")?;
    if !weight.is_finite() || !(0.0..=100.0).contains(&weight) {
        return Err("the topic weight must be between 0 and 100".into());
    }
    if factor.is_some_and(|f| !f.is_finite() || !(0.1..=10.0).contains(&f)) {
        return Err("the score factor must be between 0.1 and 10".into());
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
                    "UPDATE topics SET subject_id = ?1, name = ?2, weight = ?3, factor = COALESCE(?5, factor) WHERE id = ?4",
                    params![subject_id, name, weight, id, factor],
                )
                .map_err(err)?;
            if n == 0 {
                return Err(format!("topic {id} does not exist"));
            }
            Ok(id)
        }
        None => {
            c.execute(
                "INSERT INTO topics(subject_id, name, weight, factor) VALUES (?1, ?2, ?3, ?4)",
                params![subject_id, name, weight, factor.unwrap_or(1.0)],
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
        None => save_topic(c, None, sid, &topic, 1.0, None),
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
  q.origin, q.origin_source, q.ai_model, q.ai_date, q.created, q.updated, q.ref_title, q.ref_sha256, q.ref_page, q.ref_excerpt, q.keep_order";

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
        images: vec![],
        reference: match (
            r.get::<_, Option<String>>(15)?,
            r.get::<_, Option<String>>(16)?,
        ) {
            (Some(title), Some(sha256)) => Some(SourceRef {
                title,
                sha256,
                page: r.get::<_, Option<i64>>(17)?.unwrap_or(0),
                excerpt: r.get::<_, Option<String>>(18)?.unwrap_or_default(),
            }),
            _ => None,
        },
        keep_order: r.get(19)?,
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
    let mut rows = st
        .query_map(rusqlite::params_from_iter(args), q_row)
        .map_err(err)?
        .collect::<Result<Vec<Question>, _>>()
        .map_err(err)?;
    if !rows.is_empty() {
        let mut images: std::collections::HashMap<i64, Vec<String>> = Default::default();
        let mut st = c
            .prepare("SELECT question_id, sha256 FROM question_images ORDER BY question_id, pos")
            .map_err(err)?;
        let it = st
            .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))
            .map_err(err)?;
        for r in it {
            let (q, h) = r.map_err(err)?;
            images.entry(q).or_default().push(h);
        }
        for q in &mut rows {
            if let Some(v) = images.remove(&q.id) {
                q.images = v;
            }
        }
    }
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
    pub images: Vec<String>,
    pub reference: Option<SourceRef>,
    pub keep_order: bool,
}

pub const MAX_IMAGES: usize = 4;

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
    let rf = q.reference.as_ref();
    c.execute(
        "INSERT INTO questions(topic_id, kind, prompt, answer, explanation, source, points, origin, origin_source, ai_model, ai_date, created, updated,
           ref_title, ref_sha256, ref_page, ref_excerpt, keep_order)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?12, ?13, ?14, ?15, ?16, ?17)",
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
            t,
            rf.map(|r| r.title.clone()),
            rf.map(|r| r.sha256.clone()),
            rf.map(|r| r.page),
            rf.map(|r| r.excerpt.clone()),
            q.keep_order && q.answer.choices().is_some()
        ],
    )
    .map_err(err)?;
    let id = c.last_insert_rowid();
    set_images(c, id, &q.images)?;
    Ok(id)
}

pub fn set_images(c: &Connection, id: i64, images: &[String]) -> Result<(), String> {
    if images.len() > MAX_IMAGES {
        return Err(format!("a question can have at most {MAX_IMAGES} images"));
    }
    c.execute("DELETE FROM question_images WHERE question_id = ?1", [id])
        .map_err(err)?;
    for (i, h) in images.iter().enumerate() {
        let known: bool = c
            .query_row(
                "SELECT COUNT(*) FROM attachments WHERE sha256 = ?1",
                [h],
                |r| r.get::<_, i64>(0),
            )
            .map_err(err)?
            > 0;
        if !known {
            return Err(format!("image {h} is not in the attachment store"));
        }
        c.execute(
            "INSERT INTO question_images(question_id, pos, sha256) VALUES (?1, ?2, ?3)",
            params![id, i as i64, h],
        )
        .map_err(err)?;
    }
    Ok(())
}

pub fn update_question(c: &Connection, id: i64, q: &NewQuestion) -> Result<(), String> {
    let e = validate_fields(&q.prompt, &q.answer, q.points);
    if !e.is_empty() {
        return Err(e.join("; "));
    }
    let rf = q.reference.as_ref();
    let n = c
        .execute(
            "UPDATE questions SET topic_id = ?1, kind = ?2, prompt = ?3, answer = ?4, explanation = ?5, source = ?6, points = ?7, updated = ?8,
               ref_title = ?10, ref_sha256 = ?11, ref_page = ?12, ref_excerpt = ?13, keep_order = ?14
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
                id,
                rf.map(|r| r.title.clone()),
                rf.map(|r| r.sha256.clone()),
                rf.map(|r| r.page),
                rf.map(|r| r.excerpt.clone()),
                q.keep_order && q.answer.choices().is_some()
            ],
        )
        .map_err(err)?;
    if n == 0 {
        return Err(format!("question {id} does not exist"));
    }
    set_images(c, id, &q.images)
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
