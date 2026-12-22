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
        "fsrs": crate::srs::FSRS_NAME,
        "schema": store::SCHEMA_VERSION,
        "max_image_bytes": crate::media::MAX_IMAGE_BYTES,
        "max_images": store::MAX_IMAGES,
        "max_pdf_bytes": crate::docs::MAX_PDF_BYTES,
        "heartbeat_gap_ms": exam::HEARTBEAT_GAP_MS,
        "grace_ms": exam::GRACE_MS,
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
            opt(args, "factor")?,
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
            let sched = crate::srs::scheduler(&c)?;
            let day = match args.get("today") {
                Some(Value::String(_)) => Some(today(args)?),
                _ => None,
            };
            type Row = (i64, i64, Option<f32>, Option<f32>, Option<i64>, Option<i64>);
            let mut cards: HashMap<i64, Row> = HashMap::new();
            {
                let mut st = c
                    .prepare("SELECT question_id, box, due, fsrs_s, fsrs_d, fsrs_last, fsrs_due FROM cards")
                    .map_err(err)?;
                let rows = st
                    .query_map([], |r| {
                        Ok((
                            r.get::<_, i64>(0)?,
                            (
                                r.get(1)?,
                                r.get(2)?,
                                r.get(3)?,
                                r.get(4)?,
                                r.get(5)?,
                                r.get(6)?,
                            ),
                        ))
                    })
                    .map_err(err)?;
                for r in rows {
                    let (id, v) = r.map_err(err)?;
                    cards.insert(id, v);
                }
            }
            Ok(Value::Array(
                qs.into_iter()
                    .map(|q| {
                        let card = cards.get(&q.id).map(|(b, d, s, df, last, fdue)| {
                            let fsrs = match (s, df, last, fdue) {
                                (Some(s), Some(df), Some(last), Some(fdue)) => {
                                    Some(crate::srs::FsrsState {
                                        stability: *s,
                                        difficulty: *df,
                                        last: *last,
                                        due: *fdue,
                                    })
                                }
                                _ => None,
                            };
                            let due = match (sched, &fsrs) {
                                (crate::srs::Scheduler::Fsrs, Some(f)) if *b > 0 => f.due,
                                _ => *d,
                            };
                            json!({
                                "box": b,
                                "due": if *b > 0 { Some(schedule::format_day(due)) } else { None },
                                "stability": fsrs.as_ref().map(|f| f.stability),
                                "retrievability": match (&fsrs, day) {
                                    (Some(f), Some(t)) => Some(crate::srs::retrievability(f, t)),
                                    _ => None,
                                },
                            })
                        });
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
            let images: Vec<String> = opt(q, "images")?.unwrap_or_default();
            let reference: Option<crate::question::SourceRef> = opt(q, "reference")?;
            let keep_order: bool = opt(q, "keep_order")?.unwrap_or(false);
            if let Some(r) = &reference {
                if r.title.trim().is_empty() || !crate::media::valid_hash(&r.sha256) || r.page < 1 {
                    return Err("the source reference needs a document title, its SHA-256 and a page number".into());
                }
                if r.excerpt.chars().count() > 4000 {
                    return Err("the source excerpt is longer than 4000 characters".into());
                }
            }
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
                images,
                reference,
                keep_order,
            };
            let tx = c.transaction().map_err(err)?;
            let id = match id {
                Some(id) => {
                    store::update_question(&tx, id, &q)?;
                    id
                }
                None => store::insert_question(&tx, &q)?,
            };
            tx.commit().map_err(err)?;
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
            opt(args, "ms")?,
            &opt::<String>(args, "mode")?.unwrap_or_else(|| "practice".into()),
        ),
        "practice_reset" => Ok(json!(study::reset(&c, &arg::<Vec<i64>>(args, "ids")?)?)),
        "exam_plan" => {
            let cfg: ExamConfig = arg(args, "config")?;
            let pools = exam::plan(&c, &cfg)?;
            let caps: Vec<(i64, f64, usize)> = pools
                .iter()
                .map(|(p, _, _)| (p.topic, p.weight, p.ids.len()))
                .collect();
            let alloc = crate::draw::allocate(cfg.count.min(exam::MAX_COUNT), &caps);
            Ok(json!({
                "count": cfg.count,
                "drawn": alloc.values().sum::<usize>(),
                "topics": pools.iter().map(|(p, name, f)| json!({ "topic_id": p.topic, "name": name, "weight": p.weight, "factor": f, "available": p.ids.len(), "drawn": alloc[&p.topic] })).collect::<Vec<_>>(),
            }))
        }
        "exam_start" => exam::start(&mut c, &arg(args, "config")?),
        "exam_submit" => exam::submit(
            &mut c,
            arg(args, "id")?,
            args.get("responses").unwrap_or(&Value::Null),
            match args.get("today") {
                Some(Value::String(_)) => Some(today(args)?),
                _ => None,
            },
        ),
        "exam_answer" => exam::answer(
            &mut c,
            arg(args, "id")?,
            arg(args, "pos")?,
            args.get("response").unwrap_or(&Value::Null),
            opt(args, "view")?,
        ),
        "exam_tick" => exam::tick(&mut c, arg(args, "id")?, opt(args, "view")?),
        "exam_resume" => exam::resume(&mut c, arg(args, "id")?),
        "exam_abandon" => exam::abandon(&mut c, arg(args, "id")?),
        "exams_unfinished" => exam::unfinished(&c),
        "settings_get" => crate::srs::settings(&c),
        "settings_set" => crate::srs::set_settings(&c, args),
        "attachment_add" => crate::media::add(
            &c,
            data,
            &opt::<String>(args, "name")?.unwrap_or_default(),
            &arg::<String>(args, "data")?,
        ),
        "attachment_get" => crate::media::get(&c, data, &arg::<String>(args, "sha256")?),
        "document_import" => crate::docs::import(
            &mut c,
            &opt::<String>(args, "name")?.unwrap_or_else(|| "document.pdf".into()),
            &arg::<String>(args, "data")?,
            opt::<String>(args, "title")?.as_deref(),
        ),
        "documents" => crate::docs::list(&c),
        "document_page" => crate::docs::page(&c, arg(args, "id")?, arg(args, "page")?),
        "document_delete" => crate::docs::delete(&c, arg(args, "id")?).map(|_| Value::Null),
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
