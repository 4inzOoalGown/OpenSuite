use crate::question::{parse_number, valid_date, Answer, Origin, Question, TextMatch};
use crate::store::{self, NewQuestion};
use crate::{err, schedule};
use rusqlite::Connection;
use serde::Serialize;
use serde_json::{json, Map, Value};
use std::collections::{BTreeSet, HashSet};

pub const FORMAT: &str = "openlearn-questions";
pub const MAX_ROWS: usize = 20_000;
pub const CSV_COLUMNS: [&str; 19] = [
    "subject",
    "topic",
    "type",
    "prompt",
    "choices",
    "correct",
    "value",
    "tolerance",
    "unit",
    "accepted",
    "match",
    "explanation",
    "source",
    "points",
    "origin",
    "origin_source",
    "ai_model",
    "ai_date",
    "keep_order",
];
const KNOWN: [&str; 20] = [
    "subject",
    "topic",
    "type",
    "prompt",
    "choices",
    "correct",
    "value",
    "tolerance",
    "unit",
    "accepted",
    "match",
    "explanation",
    "source",
    "points",
    "origin",
    "origin_source",
    "ai_model",
    "ai_date",
    "keep_order",
    "id",
];

#[derive(Debug, Clone)]
pub struct Item {
    pub subject: String,
    pub topic: String,
    pub prompt: String,
    pub answer: Answer,
    pub explanation: String,
    pub source: String,
    pub points: f64,
    pub origin: Origin,
    pub keep_order: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct RowReport {
    pub row: usize,
    pub status: &'static str,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
    pub subject: String,
    pub topic: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub prompt: String,
    pub origin: Option<Origin>,
    #[serde(skip)]
    pub item: Option<Item>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Preview {
    pub format: String,
    pub label: String,
    pub total: usize,
    pub valid: usize,
    pub invalid: usize,
    pub duplicates: usize,
    pub ai: usize,
    pub new_subjects: Vec<String>,
    pub new_topics: Vec<String>,
    pub rows: Vec<RowReport>,
}

fn s(o: &Map<String, Value>, k: &str) -> Option<String> {
    match o.get(k) {
        Some(Value::String(s)) => Some(s.clone()),
        Some(Value::Number(n)) => Some(n.to_string()),
        Some(Value::Bool(b)) => Some(b.to_string()),
        _ => None,
    }
}

fn text(o: &Map<String, Value>, k: &str) -> String {
    s(o, k).map(|v| v.trim().to_string()).unwrap_or_default()
}

fn num(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => parse_number(s, ""),
        _ => None,
    }
}

fn list(v: Option<&Value>) -> Option<Vec<String>> {
    match v? {
        Value::Array(a) => Some(
            a.iter()
                .map(|x| match x {
                    Value::String(s) => s.trim().to_string(),
                    other => other.to_string(),
                })
                .collect(),
        ),
        Value::String(s) if !s.trim().is_empty() => Some(split_pipe(s)),
        _ => None,
    }
}

fn index(v: &Value, n: usize, e: &mut Vec<String>) -> Option<usize> {
    match num(v) {
        Some(x) if x.fract() == 0.0 && x >= 1.0 && (x as usize) <= n => Some(x as usize - 1),
        Some(x) if x.fract() == 0.0 && x >= 1.0 => {
            e.push(format!(
                "correct choice {x} does not exist (there are {n} choices)"
            ));
            None
        }
        _ => {
            e.push(format!(
                "correct must be a choice number from 1 to {n}, got {}",
                short(v)
            ));
            None
        }
    }
}

fn short(v: &Value) -> String {
    let t = match v {
        Value::String(s) => format!("\"{s}\""),
        o => o.to_string(),
    };
    if t.chars().count() > 40 {
        format!("{}…", t.chars().take(40).collect::<String>())
    } else {
        t
    }
}

pub fn split_pipe(s: &str) -> Vec<String> {
    let mut out = vec![];
    let mut cur = String::new();
    let mut it = s.chars();
    while let Some(c) = it.next() {
        match c {
            '\\' => match it.next() {
                Some(n @ ('|' | '\\')) => cur.push(n),
                Some(n) => {
                    cur.push('\\');
                    cur.push(n);
                }
                None => cur.push('\\'),
            },
            '|' => out.push(std::mem::take(&mut cur).trim().to_string()),
            c => cur.push(c),
        }
    }
    out.push(cur.trim().to_string());
    out
}

pub fn join_pipe(items: &[String]) -> String {
    items
        .iter()
        .map(|i| i.replace('\\', "\\\\").replace('|', "\\|"))
        .collect::<Vec<_>>()
        .join("|")
}

pub fn parse_item(v: &Value, label: &str, warnings: &mut Vec<String>) -> Result<Item, Vec<String>> {
    let Some(o) = v.as_object() else {
        return Err(vec!["the entry is not an object".into()]);
    };
    let mut e: Vec<String> = vec![];
    for k in o.keys() {
        if !KNOWN.contains(&k.as_str()) {
            warnings.push(format!("unknown field \"{k}\" ignored"));
        }
    }
    let subject = text(o, "subject");
    let topic = text(o, "topic");
    if subject.is_empty() {
        e.push("subject is missing".into());
    }
    if topic.is_empty() {
        e.push("topic is missing".into());
    }
    let prompt = text(o, "prompt");
    if prompt.is_empty() {
        e.push("prompt is missing".into());
    }
    let kind = text(o, "type").to_lowercase().replace(['-', ' '], "_");
    let correct = o.get("correct").filter(|v| {
        !matches!(v, Value::Null) && !matches!(v, Value::String(s) if s.trim().is_empty())
    });
    let answer = match kind.as_str() {
        "single" | "multiple" => {
            let choices = list(o.get("choices")).unwrap_or_default();
            if choices.len() < 2 {
                e.push("choices: at least 2 are needed".into());
            }
            match (kind.as_str(), correct) {
                (_, None) => {
                    e.push("correct is missing".into());
                    None
                }
                ("single", Some(c)) => {
                    let c = match c {
                        Value::Array(a) if a.len() == 1 => &a[0],
                        c => c,
                    };
                    index(c, choices.len(), &mut e)
                        .map(|correct| Answer::Single { choices, correct })
                }
                (_, Some(c)) => {
                    let raw: Vec<Value> = match c {
                        Value::Array(a) => a.clone(),
                        Value::String(s) => split_pipe(s).into_iter().map(Value::String).collect(),
                        other => vec![other.clone()],
                    };
                    let idx: Vec<Option<usize>> = raw
                        .iter()
                        .map(|x| index(x, choices.len(), &mut e))
                        .collect();
                    idx.into_iter()
                        .collect::<Option<Vec<_>>>()
                        .map(|correct| Answer::Multiple { choices, correct })
                }
            }
        }
        "true_false" | "truefalse" | "boolean" => match correct {
            Some(Value::Bool(b)) => Some(Answer::TrueFalse { correct: *b }),
            Some(Value::String(x))
                if matches!(
                    x.trim().to_lowercase().as_str(),
                    "true" | "wahr" | "richtig" | "1"
                ) =>
            {
                Some(Answer::TrueFalse { correct: true })
            }
            Some(Value::String(x))
                if matches!(x.trim().to_lowercase().as_str(), "false" | "falsch" | "0") =>
            {
                Some(Answer::TrueFalse { correct: false })
            }
            Some(other) => {
                e.push(format!(
                    "correct must be true or false, got {}",
                    short(other)
                ));
                None
            }
            None => {
                e.push("correct is missing".into());
                None
            }
        },
        "numeric" | "number" => {
            let value = o
                .get("value")
                .filter(|v| !matches!(v, Value::String(s) if s.trim().is_empty()));
            let value = match value {
                None => {
                    e.push("value is missing".into());
                    None
                }
                Some(v) => {
                    let n = num(v);
                    if n.is_none() {
                        e.push(format!("value is not a number: {}", short(v)));
                    }
                    n
                }
            };
            let tolerance = match o.get("tolerance").filter(|v| {
                !matches!(v, Value::Null) && !matches!(v, Value::String(s) if s.trim().is_empty())
            }) {
                None => Some(0.0),
                Some(v) => match num(v) {
                    Some(t) if t >= 0.0 => Some(t),
                    _ => {
                        e.push(format!(
                            "tolerance must be a number of 0 or more, got {}",
                            short(v)
                        ));
                        None
                    }
                },
            };
            match (value, tolerance) {
                (Some(value), Some(tolerance)) => Some(Answer::Numeric {
                    value,
                    tolerance,
                    unit: text(o, "unit"),
                }),
                _ => None,
            }
        }
        "text" | "short_text" => {
            let accepted: Vec<String> = list(o.get("accepted"))
                .unwrap_or_default()
                .into_iter()
                .filter(|a| !a.is_empty())
                .collect();
            if accepted.is_empty() {
                e.push("accepted: at least one accepted answer is needed".into());
            }
            let mode = match text(o, "match").to_lowercase().as_str() {
                "" | "normalised" | "normalized" => Some(TextMatch::Normalised),
                "exact" => Some(TextMatch::Exact),
                other => {
                    e.push(format!(
                        "match must be exact or normalised, got \"{other}\""
                    ));
                    None
                }
            };
            mode.filter(|_| !accepted.is_empty())
                .map(|mode| Answer::Text { accepted, mode })
        }
        "" => {
            e.push("type is missing".into());
            None
        }
        other => {
            e.push(format!(
                "unknown type \"{other}\" (use single, multiple, true_false, numeric or text)"
            ));
            None
        }
    };
    let points = match o.get("points").filter(|v| {
        !matches!(v, Value::Null) && !matches!(v, Value::String(s) if s.trim().is_empty())
    }) {
        None => 1.0,
        Some(v) => match num(v) {
            Some(p) if p > 0.0 && p <= 1000.0 => p,
            _ => {
                e.push(format!(
                    "points must be a number greater than 0 and at most 1000, got {}",
                    short(v)
                ));
                1.0
            }
        },
    };
    let keep_order = match o.get("keep_order") {
        None | Some(Value::Null) => false,
        Some(v) => match text(o, "keep_order").to_lowercase().as_str() {
            "true" | "wahr" | "1" => true,
            "false" | "falsch" | "0" => false,
            "" if v.is_string() => false,
            _ => {
                e.push(format!(
                    "keep_order must be true or false, got {}",
                    short(v)
                ));
                false
            }
        },
    };
    let origin_obj = o.get("origin").and_then(|v| v.as_object());
    let get = |k: &str, flat: &str| -> String {
        origin_obj
            .and_then(|m| s(m, k))
            .or_else(|| s(o, flat))
            .map(|v| v.trim().to_string())
            .unwrap_or_default()
    };
    let okind = origin_obj
        .and_then(|m| s(m, "kind"))
        .or_else(|| s(o, "origin"))
        .unwrap_or_default()
        .trim()
        .to_lowercase();
    let origin = match okind.as_str() {
        "ai" | "ai_generated" | "ai-generated" => {
            let model = get("model", "ai_model");
            let date = get("date", "ai_date");
            if model.is_empty() {
                e.push("AI-generated questions need the model (ai_model)".into());
            }
            if !valid_date(&date) {
                e.push(format!("AI-generated questions need the generation date as YYYY-MM-DD (ai_date), got \"{date}\""));
            }
            Origin::Ai { model, date }
        }
        "imported" => {
            let src = get("source", "origin_source");
            Origin::Imported {
                source: if src.is_empty() {
                    label.to_string()
                } else {
                    src
                },
            }
        }
        "" | "user" | "authored" => Origin::Imported {
            source: label.to_string(),
        },
        other => {
            e.push(format!(
                "origin must be user, imported or ai, got \"{other}\""
            ));
            Origin::Imported {
                source: label.to_string(),
            }
        }
    };
    if let Some(a) = &answer {
        e.extend(
            store::validate_fields(&prompt, a, points)
                .into_iter()
                .filter(|x| !x.contains("text is empty")),
        );
    }
    if prompt.chars().count() > 4000 && !e.iter().any(|x| x.contains("4000")) {
        e.push("the question text is longer than 4000 characters".into());
    }
    for (what, v) in [("subject", &subject), ("topic", &topic)] {
        if v.chars().count() > 120 {
            e.push(format!("the {what} name is longer than 120 characters"));
        }
    }
    e.dedup();
    if !e.is_empty() {
        return Err(e);
    }
    Ok(Item {
        subject,
        topic,
        prompt,
        answer: answer.unwrap(),
        explanation: text(o, "explanation"),
        source: text(o, "source"),
        points,
        origin,
        keep_order,
    })
}

fn unescape_cell(v: &str) -> String {
    let mut c = v.chars();
    if c.next() == Some('\'') && matches!(c.next(), Some('=' | '+' | '-' | '@')) {
        v[1..].to_string()
    } else {
        v.to_string()
    }
}

fn escape_cell(v: &str) -> String {
    if v.starts_with(['=', '+', '-', '@']) {
        format!("'{v}")
    } else {
        v.to_string()
    }
}

pub fn read_rows(format: &str, content: &str) -> Result<Vec<(usize, Value)>, String> {
    let content = content.strip_prefix('\u{feff}').unwrap_or(content);
    match format {
        "json" => {
            let v: Value = serde_json::from_str(content)
                .map_err(|e| format!("the file is not valid JSON: {e}"))?;
            let arr = match &v {
                Value::Array(a) => a.clone(),
                Value::Object(o) => {
                    if let Some(f) = o.get("format").and_then(|f| f.as_str()) {
                        if f != FORMAT {
                            return Err(format!("unknown format \"{f}\" (expected {FORMAT})"));
                        }
                    }
                    if let Some(ver) = o.get("version").and_then(|v| v.as_i64()) {
                        if ver != 1 {
                            return Err(format!(
                                "unsupported version {ver} (this OpenLearn reads version 1)"
                            ));
                        }
                    }
                    o.get("questions")
                        .and_then(|q| q.as_array())
                        .cloned()
                        .ok_or("the JSON has no \"questions\" list")?
                }
                _ => {
                    return Err(
                        "the JSON must be a list of questions or an object with \"questions\""
                            .into(),
                    )
                }
            };
            if arr.len() > MAX_ROWS {
                return Err(format!(
                    "too many questions ({}; at most {MAX_ROWS} per file)",
                    arr.len()
                ));
            }
            Ok(arr
                .into_iter()
                .enumerate()
                .map(|(i, v)| (i + 1, v))
                .collect())
        }
        "csv" => {
            let first = content.lines().next().unwrap_or("");
            let delim = if first.contains(';') && !first.contains(',') {
                b';'
            } else {
                b','
            };
            let mut rd = csv::ReaderBuilder::new()
                .delimiter(delim)
                .flexible(true)
                .trim(csv::Trim::None)
                .from_reader(content.as_bytes());
            let headers: Vec<String> = rd
                .headers()
                .map_err(|e| format!("cannot read the CSV header: {e}"))?
                .iter()
                .map(|h| h.trim().to_lowercase())
                .collect();
            for need in ["subject", "topic", "type", "prompt"] {
                if !headers.iter().any(|h| h == need) {
                    return Err(format!("the CSV header has no \"{need}\" column (needed: subject, topic, type, prompt)"));
                }
            }
            let mut out = vec![];
            for rec in rd.records() {
                let rec = rec.map_err(|e| format!("CSV error: {e}"))?;
                let line = rec.position().map(|p| p.line() as usize).unwrap_or(0);
                if rec.iter().all(|c| c.trim().is_empty()) {
                    continue;
                }
                let mut o = Map::new();
                if rec.len() > headers.len() {
                    o.insert("__extra".into(), Value::from(rec.len() - headers.len()));
                }
                for (h, cell) in headers.iter().zip(rec.iter()) {
                    let cell = unescape_cell(cell);
                    let v = match h.as_str() {
                        "choices" | "accepted" if !cell.trim().is_empty() => {
                            Value::Array(split_pipe(&cell).into_iter().map(Value::String).collect())
                        }
                        _ => Value::String(cell),
                    };
                    if !h.is_empty() {
                        o.insert(h.clone(), v);
                    }
                }
                out.push((line, Value::Object(o)));
                if out.len() > MAX_ROWS {
                    return Err(format!("too many rows (at most {MAX_ROWS} per file)"));
                }
            }
            Ok(out)
        }
        other => Err(format!(
            "unknown import format \"{other}\" (use json or csv)"
        )),
    }
}

fn collapse(x: &str) -> String {
    x.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn key(subject: &str, topic: &str, prompt: &str) -> (String, String, String) {
    let n = |x: &str| collapse(x).to_lowercase();
    (n(subject), n(topic), n(prompt))
}

pub fn preview(
    c: &Connection,
    format: &str,
    content: &str,
    label: &str,
) -> Result<Preview, String> {
    let label = if label.trim().is_empty() {
        "import".to_string()
    } else {
        label.trim().to_string()
    };
    let rows = read_rows(format, content)?;
    let mut existing: HashSet<(String, String, String)> = HashSet::new();
    {
        let mut st = c
            .prepare("SELECT s.name, t.name, q.prompt FROM questions q JOIN topics t ON t.id = q.topic_id JOIN subjects s ON s.id = t.subject_id")
            .map_err(err)?;
        let it = st
            .query_map([], |r| {
                Ok(key(
                    &r.get::<_, String>(0)?,
                    &r.get::<_, String>(1)?,
                    &r.get::<_, String>(2)?,
                ))
            })
            .map_err(err)?;
        for k in it {
            existing.insert(k.map_err(err)?);
        }
    }
    let mut seen = HashSet::new();
    let mut new_subjects = BTreeSet::new();
    let mut new_topics = BTreeSet::new();
    let mut out = vec![];
    for (row, v) in rows {
        let mut warnings = vec![];
        if let Some(n) = v.get("__extra").and_then(|x| x.as_u64()) {
            warnings.push(format!("{n} cell(s) beyond the header ignored"));
        }
        let mut v = v;
        if let Some(o) = v.as_object_mut() {
            o.remove("__extra");
        }
        let o = v.as_object();
        let field = |k: &str| {
            o.and_then(|o| s(o, k))
                .unwrap_or_default()
                .trim()
                .to_string()
        };
        let mut r = RowReport {
            row,
            status: "ok",
            errors: vec![],
            warnings: vec![],
            subject: field("subject"),
            topic: field("topic"),
            kind: field("type"),
            prompt: field("prompt"),
            origin: None,
            item: None,
        };
        match parse_item(&v, &label, &mut warnings) {
            Ok(item) => {
                let k = key(&item.subject, &item.topic, &item.prompt);
                r.origin = Some(item.origin.clone());
                r.kind = item.answer.kind().into();
                if existing.contains(&k) {
                    r.status = "duplicate";
                    warnings.push(
                        "the same question already exists in this topic; it will be skipped".into(),
                    );
                } else if !seen.insert(k) {
                    r.status = "duplicate";
                    warnings.push(
                        "the same question appears earlier in this file; it will be skipped".into(),
                    );
                } else {
                    let sname = collapse(&item.subject);
                    let sid: Option<i64> = c
                        .query_row(
                            "SELECT id FROM subjects WHERE name = ?1 COLLATE NOCASE",
                            [&sname],
                            |r| r.get(0),
                        )
                        .ok();
                    if sid.is_none()
                        && !new_subjects
                            .iter()
                            .any(|n: &String| n.eq_ignore_ascii_case(&sname))
                    {
                        new_subjects.insert(sname.clone());
                    }
                    let tname = format!("{sname} / {}", collapse(&item.topic));
                    if store::find_topic(c, &item.subject, &item.topic)?.is_none()
                        && !new_topics
                            .iter()
                            .any(|n: &String| n.eq_ignore_ascii_case(&tname))
                    {
                        new_topics.insert(tname);
                    }
                    r.item = Some(item);
                }
            }
            Err(e) => {
                r.status = "error";
                r.errors = e;
            }
        }
        r.warnings = warnings;
        out.push(r);
    }
    let count = |st: &str| out.iter().filter(|r| r.status == st).count();
    Ok(Preview {
        format: format.into(),
        label,
        total: out.len(),
        valid: count("ok"),
        invalid: count("error"),
        duplicates: count("duplicate"),
        ai: out
            .iter()
            .filter(|r| r.status == "ok" && matches!(r.origin, Some(Origin::Ai { .. })))
            .count(),
        new_subjects: new_subjects.into_iter().collect(),
        new_topics: new_topics.into_iter().collect(),
        rows: out,
    })
}

pub fn commit(
    c: &mut Connection,
    format: &str,
    content: &str,
    label: &str,
    accept_partial: bool,
) -> Result<Value, String> {
    let p = preview(c, format, content, label)?;
    if p.invalid > 0 && !accept_partial {
        return Err(format!(
            "{} of {} rows have errors; nothing was imported",
            p.invalid, p.total
        ));
    }
    if p.valid == 0 {
        return Err("there is nothing to import".into());
    }
    let tx = c.transaction().map_err(err)?;
    let mut ids = vec![];
    for r in &p.rows {
        if let Some(it) = &r.item {
            let topic_id = store::ensure_topic(&tx, &it.subject, &it.topic)?;
            ids.push(store::insert_question(
                &tx,
                &NewQuestion {
                    topic_id,
                    prompt: it.prompt.clone(),
                    answer: it.answer.clone(),
                    explanation: it.explanation.clone(),
                    source: it.source.clone(),
                    points: it.points,
                    origin: it.origin.clone(),
                    images: vec![],
                    reference: None,
                    keep_order: it.keep_order,
                },
            )?);
        }
    }
    tx.commit().map_err(err)?;
    Ok(json!({
        "imported": ids.len(),
        "ids": ids,
        "skipped_invalid": p.invalid,
        "skipped_duplicates": p.duplicates,
        "ai": p.ai,
        "new_subjects": p.new_subjects,
        "new_topics": p.new_topics,
        "label": p.label,
    }))
}

fn correct_1(a: &Answer) -> Value {
    match a {
        Answer::Single { correct, .. } => json!(correct + 1),
        Answer::Multiple { correct, .. } => {
            json!(correct.iter().map(|c| c + 1).collect::<Vec<_>>())
        }
        Answer::TrueFalse { correct } => json!(correct),
        _ => Value::Null,
    }
}

pub fn to_json_item(q: &Question) -> Value {
    let mut o = Map::new();
    o.insert("subject".into(), json!(q.subject));
    o.insert("topic".into(), json!(q.topic));
    o.insert("type".into(), json!(q.answer.kind()));
    o.insert("prompt".into(), json!(q.prompt));
    match &q.answer {
        Answer::Single { choices, .. } | Answer::Multiple { choices, .. } => {
            o.insert("choices".into(), json!(choices));
            o.insert("correct".into(), correct_1(&q.answer));
            o.insert("keep_order".into(), json!(q.keep_order));
        }
        Answer::TrueFalse { .. } => {
            o.insert("correct".into(), correct_1(&q.answer));
        }
        Answer::Numeric {
            value,
            tolerance,
            unit,
        } => {
            o.insert("value".into(), json!(value));
            o.insert("tolerance".into(), json!(tolerance));
            o.insert("unit".into(), json!(unit));
        }
        Answer::Text { accepted, mode } => {
            o.insert("accepted".into(), json!(accepted));
            o.insert("match".into(), json!(mode));
        }
    }
    o.insert("explanation".into(), json!(q.explanation));
    o.insert("source".into(), json!(q.source));
    o.insert("points".into(), json!(q.points));
    o.insert("origin".into(), json!(q.origin));
    Value::Object(o)
}

pub fn export(questions: &[Question], format: &str, today: i64) -> Result<String, String> {
    match format {
        "json" => serde_json::to_string_pretty(&json!({
            "format": FORMAT,
            "version": 1,
            "exported": schedule::format_day(today),
            "questions": questions.iter().map(to_json_item).collect::<Vec<_>>(),
        }))
        .map_err(err),
        "csv" => {
            let mut w = csv::Writer::from_writer(vec![]);
            w.write_record(CSV_COLUMNS).map_err(err)?;
            for q in questions {
                let mut cells: Vec<String> = vec![String::new(); CSV_COLUMNS.len()];
                let mut set = |k: &str, v: String| {
                    let i = CSV_COLUMNS.iter().position(|c| *c == k).unwrap();
                    cells[i] = v;
                };
                set("subject", escape_cell(&q.subject));
                set("topic", escape_cell(&q.topic));
                set("type", q.answer.kind().into());
                set("prompt", escape_cell(&q.prompt));
                match &q.answer {
                    Answer::Single { choices, correct } => {
                        set("choices", escape_cell(&join_pipe(choices)));
                        set("correct", (correct + 1).to_string());
                    }
                    Answer::Multiple { choices, correct } => {
                        set("choices", escape_cell(&join_pipe(choices)));
                        set(
                            "correct",
                            correct
                                .iter()
                                .map(|c| (c + 1).to_string())
                                .collect::<Vec<_>>()
                                .join("|"),
                        );
                    }
                    Answer::TrueFalse { correct } => set("correct", correct.to_string()),
                    Answer::Numeric {
                        value,
                        tolerance,
                        unit,
                    } => {
                        set("value", value.to_string());
                        set("tolerance", tolerance.to_string());
                        set("unit", escape_cell(unit));
                    }
                    Answer::Text { accepted, mode } => {
                        set("accepted", escape_cell(&join_pipe(accepted)));
                        set(
                            "match",
                            if *mode == TextMatch::Exact {
                                "exact"
                            } else {
                                "normalised"
                            }
                            .into(),
                        );
                    }
                }
                if q.answer.choices().is_some() {
                    set("keep_order", q.keep_order.to_string());
                }
                set("explanation", escape_cell(&q.explanation));
                set("source", escape_cell(&q.source));
                set("points", q.points.to_string());
                set("origin", q.origin.kind().into());
                match &q.origin {
                    Origin::Imported { source } => set("origin_source", escape_cell(source)),
                    Origin::Ai { model, date } => {
                        set("ai_model", escape_cell(model));
                        set("ai_date", date.clone());
                    }
                    Origin::User => {}
                }
                w.write_record(&cells).map_err(err)?;
            }
            String::from_utf8(w.into_inner().map_err(err)?).map_err(err)
        }
        other => Err(format!(
            "unknown export format \"{other}\" (use json or csv)"
        )),
    }
}
