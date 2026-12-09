use crate::err;
use crate::exam::{self, ExamConfig};
use crate::grade;
use crate::question::{Answer, Origin};
use crate::schedule;
use crate::store::{self, Filter, NewQuestion};
use crate::study::{self, QueueArgs};
use crate::transfer;
use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::Path;

pub const EXAMPLE_SET: &str = include_str!("../data/example-set.json");
pub const EXAMPLE_LABEL: &str = "OpenLearn example set";

fn arg<T: DeserializeOwned>(args: &Value, k: &str) -> Result<T, String> {
    serde_json::from_value(args.get(k).cloned().unwrap_or(Value::Null))
        .map_err(|e| format!("argument {k}: {e}"))
}

fn opt<T: DeserializeOwned>(args: &Value, k: &str) -> Result<Option<T>, String> {
    match args.get(k) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => serde_json::from_value(v.clone())
            .map(Some)
            .map_err(|e| format!("argument {k}: {e}")),
    }
}

fn today(args: &Value) -> Result<i64, String> {
    match args.get("today").and_then(|t| t.as_str()) {
        Some(t) => {
            schedule::parse_day(t).ok_or_else(|| format!("today must be YYYY-MM-DD, got {t}"))
        }
        None => Ok(schedule::today_utc()),
    }
}

fn filter(args: &Value) -> Result<Filter, String> {
    let f = args.get("filter").cloned().unwrap_or_else(|| args.clone());
    serde_json::from_value(f).map_err(|e| format!("filter: {e}"))
}

pub fn info(data: &Path) -> Value {
    json!({
        "version": env!("CARGO_PKG_VERSION"),
        "data": data.display().to_string(),
        "db": data.join(store::DB_FILE).display().to_string(),
        "algorithm": schedule::ALGORITHM,
        "intervals": schedule::INTERVALS,
        "steps": grade::STEPS,
        "pass": grade::PASS,
        "default_count": exam::DEFAULT_COUNT,
        "max_count": exam::MAX_COUNT,
        "weak_below": study::WEAK_BELOW,
        "weak_min_answers": study::WEAK_MIN_ANSWERS,
    })
}

pub fn dispatch(data: &Path, cmd: &str, args: &Value) -> Result<Value, String> {
    if cmd == "info" {
        return Ok(info(data));
    }
    if cmd == "grade" {
        let g = grade::swiss(
            arg(args, "points")?,
            arg(args, "max")?,
            opt(args, "step")?.unwrap_or(0.5),
        )?;
        return Ok(json!({ "grade": g, "formula": grade::formula(&g) }));
    }
    let mut c = store::open(data)?;
    match cmd {
        "tree" => Ok(json!(store::tree(&c, today(args)?)?)),
        "subject_save" => Ok(json!(store::save_subject(
            &c,
            opt(args, "id")?,
            &arg::<String>(args, "name")?
        )?)),
        "subject_delete" => {
            let id: i64 = arg(args, "id")?;
            let n = c
                .execute("DELETE FROM subjects WHERE id = ?1", [id])
                .map_err(err)?;
            if n == 0 {
                return Err(format!("subject {id} does not exist"));
            }
            Ok(Value::Null)
        }
        "topic_save" => Ok(json!(store::save_topic(
            &c,
            opt(args, "id")?,
            arg(args, "subject_id")?,
            &arg::<String>(args, "name")?,
            opt(args, "weight")?.unwrap_or(1.0),
        )?)),
        "topic_delete" => {
            let id: i64 = arg(args, "id")?;
            let n = c
                .execute("DELETE FROM topics WHERE id = ?1", [id])
                .map_err(err)?;
            if n == 0 {
                return Err(format!("topic {id} does not exist"));
            }
            Ok(Value::Null)
        }
        "questions" => {
            let qs = store::questions(&c, &filter(args)?)?;
            let mut cards: HashMap<i64, (i64, i64)> = HashMap::new();
            {
                let mut st = c
                    .prepare("SELECT question_id, box, due FROM cards")
                    .map_err(err)?;
                let rows = st
                    .query_map([], |r| Ok((r.get::<_, i64>(0)?, (r.get(1)?, r.get(2)?))))
                    .map_err(err)?;
                for r in rows {
                    let (id, v) = r.map_err(err)?;
                    cards.insert(id, v);
                }
            }
            Ok(Value::Array(
                qs.into_iter()
                    .map(|q| {
                        let card = cards
                            .get(&q.id)
                            .map(|(b, d)| json!({ "box": b, "due": schedule::format_day(*d) }));
                        let mut v = json!(q);
                        v["card"] = card.unwrap_or(json!({ "box": 0, "due": null }));
                        v
                    })
                    .collect(),
            ))
        }
        "question_get" => Ok(json!(store::question(&c, arg(args, "id")?)?)),
        "question_save" => {
            let q = args.get("question").unwrap_or(args);
            let id: Option<i64> = opt(q, "id")?;
            let topic_id: i64 = arg(q, "topic_id")?;
            let answer: Answer = arg(q, "answer")?;
            let prompt: String = arg(q, "prompt")?;
            let explanation: String = opt(q, "explanation")?.unwrap_or_default();
            let source: String = opt(q, "source")?.unwrap_or_default();
            let points: f64 = opt(q, "points")?.unwrap_or(1.0);
            let exists: bool = c
                .query_row(
                    "SELECT COUNT(*) FROM topics WHERE id = ?1",
                    [topic_id],
                    |r| r.get::<_, i64>(0),
                )
                .map_err(err)?
                > 0;
            if !exists {
                return Err(format!("topic {topic_id} does not exist"));
            }
            let q = NewQuestion {
                topic_id,
                prompt,
                answer,
                explanation,
                source,
                points,
                origin: Origin::User,
            };
            let id = match id {
                Some(id) => {
                    store::update_question(&c, id, &q)?;
                    id
                }
                None => store::insert_question(&c, &q)?,
            };
            Ok(json!(store::question(&c, id)?))
        }
        "question_delete" => {
            let ids: Vec<i64> = arg(args, "ids")?;
            let tx = c.transaction().map_err(err)?;
            let mut n = 0;
            for id in &ids {
                n += tx
                    .execute("DELETE FROM questions WHERE id = ?1", [id])
                    .map_err(err)?;
            }
            tx.commit().map_err(err)?;
            Ok(json!(n))
        }
        "practice_queue" => {
            let a: QueueArgs = serde_json::from_value(args.clone())
                .map_err(|e| format!("practice settings: {e}"))?;
            study::queue(&c, &a, today(args)?)
        }
        "practice_answer" => study::answer(
            &mut c,
            arg(args, "id")?,
            args.get("response").unwrap_or(&Value::Null),
            today(args)?,
        ),
        "practice_reset" => Ok(json!(study::reset(&c, &arg::<Vec<i64>>(args, "ids")?)?)),
        "exam_plan" => {
            let cfg: ExamConfig = arg(args, "config")?;
            let pools = exam::plan(&c, &cfg)?;
            let caps: Vec<(i64, f64, usize)> = pools
                .iter()
                .map(|(p, _)| (p.topic, p.weight, p.ids.len()))
                .collect();
            let alloc = crate::draw::allocate(cfg.count.min(exam::MAX_COUNT), &caps);
            Ok(json!({
                "count": cfg.count,
                "drawn": alloc.values().sum::<usize>(),
                "topics": pools.iter().map(|(p, name)| json!({ "topic_id": p.topic, "name": name, "weight": p.weight, "available": p.ids.len(), "drawn": alloc[&p.topic] })).collect::<Vec<_>>(),
            }))
        }
        "exam_start" => exam::start(&mut c, &arg(args, "config")?),
        "exam_submit" => exam::submit(
            &mut c,
            arg(args, "id")?,
            args.get("responses").unwrap_or(&Value::Null),
        ),
        "exam_get" => exam::get(&c, arg(args, "id")?),
        "exams" => exam::list(&c),
        "exam_delete" => exam::delete(&c, arg(args, "id")?).map(|_| Value::Null),
        "stats" => study::stats(&c, today(args)?),
        "import_preview" => Ok(json!(transfer::preview(
            &c,
            &arg::<String>(args, "format")?,
            &arg::<String>(args, "content")?,
            &opt::<String>(args, "label")?.unwrap_or_default(),
        )?)),
        "import_commit" => transfer::commit(
            &mut c,
            &arg::<String>(args, "format")?,
            &arg::<String>(args, "content")?,
            &opt::<String>(args, "label")?.unwrap_or_default(),
            opt(args, "accept_partial")?.unwrap_or(false),
        ),
        "export" => {
            let format: String = arg(args, "format")?;
            let qs = store::questions(&c, &filter(args)?)?;
            if qs.is_empty() {
                return Err("there are no questions to export".into());
            }
            let t = today(args)?;
            Ok(json!({
                "content": transfer::export(&qs, &format, t)?,
                "count": qs.len(),
                "filename": format!("openlearn-questions-{}.{}", schedule::format_day(t), if format == "csv" { "csv" } else { "json" }),
            }))
        }
        "example_load" => transfer::commit(&mut c, "json", EXAMPLE_SET, EXAMPLE_LABEL, false)
            .map_err(|e| {
                if e.contains("nothing to import") {
                    "the example set is already loaded".to_string()
                } else {
                    e
                }
            }),
        other => Err(format!("unknown command {other}")),
    }
}
