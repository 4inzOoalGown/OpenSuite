use base64::Engine;
use openlearn_core::service::dispatch;
use openlearn_core::srs;
use rusqlite::Connection;
use serde_json::{json, Value};
use std::path::Path;

fn call(d: &Path, cmd: &str, args: Value) -> Value {
    dispatch(d, cmd, &args).unwrap_or_else(|e| panic!("{cmd}: {e}"))
}

fn fails(d: &Path, cmd: &str, args: Value) -> String {
    dispatch(d, cmd, &args).expect_err(cmd)
}

pub fn pdf(pages: &[&str]) -> Vec<u8> {
    let n = pages.len();
    let mut objs: Vec<String> = vec![];
    let kids: Vec<String> = (0..n).map(|i| format!("{} 0 R", 4 + i * 2)).collect();
    objs.push("<< /Type /Catalog /Pages 2 0 R >>".into());
    objs.push(format!(
        "<< /Type /Pages /Kids [{}] /Count {n} >>",
        kids.join(" ")
    ));
    objs.push(
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".into(),
    );
    for (i, text) in pages.iter().enumerate() {
        objs.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Resources << /Font << /F1 3 0 R >> >> /Contents {} 0 R >>",
            5 + i * 2
        ));
        let mut content = String::from("BT /F1 12 Tf 72 770 Td 14 TL\n");
        for line in text.lines() {
            content.push_str(&format!(
                "({}) Tj T*\n",
                line.replace('\\', "\\\\")
                    .replace('(', "\\(")
                    .replace(')', "\\)")
            ));
        }
        content.push_str("ET");
        objs.push(format!(
            "<< /Length {} >>\nstream\n{content}\nendstream",
            content.len()
        ));
    }
    let mut out = b"%PDF-1.4\n".to_vec();
    let mut offsets = vec![];
    for (i, o) in objs.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{o}\nendobj\n", i + 1).as_bytes());
    }
    let xref = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).as_bytes());
    for o in offsets {
        out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            objs.len() + 1
        )
        .as_bytes(),
    );
    out
}

#[test]
fn pdf_pages_are_extracted_and_questions_keep_their_source_reference() {
    let t = tempfile::tempdir().unwrap();
    let d = t.path();
    let bytes = pdf(&[
        "Chapter 1: Ohm's law\nThe current through a conductor is proportional to the voltage.",
        "Chapter 2: Power\nElectrical power is voltage times current.",
    ]);
    let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
    let doc = call(
        d,
        "document_import",
        json!({ "name": "physics-notes.pdf", "data": b64 }),
    );
    assert_eq!(doc["pages"], 2);
    assert_eq!(doc["title"], "physics-notes");
    assert_eq!(doc["sha256"], openlearn_core::media::sha256_hex(&bytes));
    assert_eq!(doc["existing"], false);
    let again = call(
        d,
        "document_import",
        json!({ "name": "copy.pdf", "data": b64 }),
    );
    assert_eq!(
        (again["existing"].clone(), again["id"].clone()),
        (json!(true), doc["id"].clone())
    );
    let p2 = call(d, "document_page", json!({ "id": doc["id"], "page": 2 }));
    let text = p2["text"].as_str().unwrap();
    assert!(
        text.contains("Electrical power is voltage times current."),
        "{text}"
    );
    assert!(!text.contains("Ohm"), "page 2 holds only page 2");
    assert!(
        fails(d, "document_page", json!({ "id": doc["id"], "page": 3 })).contains("does not exist")
    );
    assert!(fails(d, "document_import", json!({ "name": "x.pdf", "data": base64::engine::general_purpose::STANDARD.encode(b"not a pdf") }))
        .contains("not a PDF"));
    let sid = call(d, "subject_save", json!({ "name": "Physics" }));
    let tid = call(
        d,
        "topic_save",
        json!({ "subject_id": sid, "name": "Power" }),
    );
    let q = call(
        d,
        "question_save",
        json!({ "question": { "topic_id": tid, "prompt": "Electrical power is …", "answer": { "type": "text", "accepted": ["voltage times current"], "match": "normalised" },
          "reference": { "title": doc["title"], "sha256": doc["sha256"], "page": 2, "excerpt": "Electrical power is voltage times current." } } }),
    );
    assert_eq!(q["reference"]["page"], 2);
    assert_eq!(q["reference"]["sha256"], doc["sha256"]);
    assert_eq!(q["origin"]["kind"], "user");
    assert_eq!(call(d, "documents", json!({}))[0]["questions"], 1);
    call(d, "document_delete", json!({ "id": doc["id"] }));
    let q = call(d, "question_get", json!({ "id": q["id"] }));
    assert_eq!(
        q["reference"]["title"], "physics-notes",
        "the reference stays when the document is removed"
    );
    assert!(fails(
        d,
        "question_save",
        json!({ "question": { "topic_id": tid, "prompt": "x", "answer": { "type": "true_false", "correct": true }, "reference": { "title": "t", "sha256": "abc", "page": 1 } } })
    )
    .contains("SHA-256"));
}

const PNG: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 0x0d, 0x49, 0x48, 0x44, 0x52, 0, 0, 0,
    1, 0, 0, 0, 1, 8, 6, 0, 0, 0, 0x1f, 0x15, 0xc4, 0x89, 0, 0, 0, 0x0d, 0x49, 0x44, 0x41, 0x54,
    0x78, 0x9c, 0x63, 0xf8, 0xcf, 0xc0, 0xf0, 0x1f, 0, 0x05, 0x00, 0x01, 0xff, 0x89, 0x99, 0x3d,
    0x1d, 0, 0, 0, 0, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
];

#[test]
fn images_are_stored_by_hash_with_a_size_limit_and_shown_with_the_question() {
    let t = tempfile::tempdir().unwrap();
    let d = t.path();
    let b64 = base64::engine::general_purpose::STANDARD.encode(PNG);
    let a = call(
        d,
        "attachment_add",
        json!({ "name": "dot.png", "data": format!("data:image/png;base64,{b64}") }),
    );
    let sha = openlearn_core::media::sha256_hex(PNG);
    assert_eq!(a["sha256"], sha);
    assert_eq!(a["mime"], "image/png");
    let file = d
        .join("attachments")
        .join(&sha[..2])
        .join(format!("{sha}.png"));
    assert_eq!(std::fs::read(&file).unwrap(), PNG);
    assert_eq!(
        call(
            d,
            "attachment_add",
            json!({ "name": "again.png", "data": b64 })
        )["sha256"],
        sha,
        "same content, same file"
    );
    let g = call(d, "attachment_get", json!({ "sha256": sha }));
    assert_eq!(g["data_url"], format!("data:image/png;base64,{b64}"));
    let big = base64::engine::general_purpose::STANDARD.encode(vec![
        0u8;
        openlearn_core::media::MAX_IMAGE_BYTES
            + 1
    ]);
    assert!(fails(
        d,
        "attachment_add",
        json!({ "name": "big.png", "data": big })
    )
    .contains("larger than 5 MB"));
    let svg = base64::engine::general_purpose::STANDARD
        .encode(b"<svg xmlns='http://www.w3.org/2000/svg'><script>alert(1)</script></svg>");
    assert!(
        fails(d, "attachment_add", json!({ "name": "x.svg", "data": svg }))
            .contains("unsupported image format")
    );
    assert!(fails(
        d,
        "attachment_get",
        json!({ "sha256": "../../openlearn.sqlite" })
    )
    .contains("invalid"));
    let sid = call(d, "subject_save", json!({ "name": "Maths" }));
    let tid = call(
        d,
        "topic_save",
        json!({ "subject_id": sid, "name": "Shapes" }),
    );
    let q = call(
        d,
        "question_save",
        json!({ "question": { "topic_id": tid, "prompt": "What colour is the dot? $x^2$", "images": [sha], "answer": { "type": "text", "accepted": ["red"], "match": "normalised" } } }),
    );
    assert_eq!(q["images"], json!([sha]));
    let e = call(d, "exam_start", json!({ "config": { "count": 1 } }));
    assert_eq!(
        e["questions"][0]["images"],
        json!([sha]),
        "images are part of the exam snapshot"
    );
    let r = call(d, "practice_queue", json!({}));
    assert_eq!(r["questions"][0]["images"], json!([sha]));
    assert!(fails(
        d,
        "question_save",
        json!({ "question": { "topic_id": tid, "prompt": "x", "images": ["0".repeat(64)], "answer": { "type": "true_false", "correct": true } } })
    )
    .contains("not in the attachment store"));
    std::fs::write(&file, b"tampered").unwrap();
    assert!(fails(d, "attachment_get", json!({ "sha256": sha })).contains("damaged"));
}

fn fixture(d: &Path) {
    std::fs::copy(
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/schema-v1.sqlite"
        ),
        d.join("openlearn.sqlite"),
    )
    .unwrap();
}

#[test]
fn a_database_from_version_0_1_0_is_upgraded_without_losing_anything() {
    let t = tempfile::tempdir().unwrap();
    let d = t.path();
    fixture(d);
    type CardRow = (i64, i64, i64, i64, i64, Option<i64>);
    type Snapshot = (Vec<CardRow>, (i64, i64, i64, i64), (f64, f64, f64));
    let (before_cards, counts, exam1): Snapshot = {
        let c = Connection::open(d.join("openlearn.sqlite")).unwrap();
        assert_eq!(
            c.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            1
        );
        let cards = c
            .prepare(
                "SELECT question_id, box, due, reps, lapses, last FROM cards ORDER BY question_id",
            )
            .unwrap()
            .query_map([], |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                ))
            })
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        let counts = c
            .query_row(
                "SELECT (SELECT COUNT(*) FROM questions), (SELECT COUNT(*) FROM reviews), (SELECT COUNT(*) FROM exams), (SELECT COUNT(*) FROM exam_items)",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .unwrap();
        let exam1 = c
            .query_row(
                "SELECT points, max_points, grade FROM exams WHERE id = 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        (cards, counts, exam1)
    };
    assert_eq!(before_cards.len(), 12);
    let tree = call(d, "tree", json!({ "today": "2026-12-10" }));
    assert_eq!(tree.as_array().unwrap().len(), 3);
    let backup = d.join("openlearn.sqlite.v1.bak");
    assert!(backup.exists(), "a copy of the old database is kept");
    let b = Connection::open(&backup).unwrap();
    assert_eq!(
        b.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        1
    );
    let c = Connection::open(d.join("openlearn.sqlite")).unwrap();
    assert_eq!(
        c.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        openlearn_core::store::SCHEMA_VERSION
    );
    let after_cards: Vec<CardRow> = c
        .prepare("SELECT question_id, box, due, reps, lapses, last FROM cards ORDER BY question_id")
        .unwrap()
        .query_map([], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
            ))
        })
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(after_cards, before_cards, "the Leitner state is unchanged");
    let counts_after: (i64, i64, i64, i64) = c
        .query_row(
            "SELECT (SELECT COUNT(*) FROM questions), (SELECT COUNT(*) FROM reviews), (SELECT COUNT(*) FROM exams), (SELECT COUNT(*) FROM exam_items)",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .unwrap();
    assert_eq!(counts_after, counts);
    let missing: i64 = c
        .query_row(
            "SELECT COUNT(*) FROM cards WHERE box > 0 AND (fsrs_s IS NULL OR fsrs_due IS NULL)",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(missing, 0, "every reviewed card has an FSRS state");
    let qid = before_cards[0].0;
    let hist: Vec<(i64, bool)> = c
        .prepare("SELECT day, correct FROM reviews WHERE question_id = ?1 ORDER BY at, id")
        .unwrap()
        .query_map([qid], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(hist.len(), 4);
    let want = srs::from_history(&hist, 0.9).unwrap();
    let got = srs::state(&c, qid).unwrap().unwrap();
    assert_eq!((got.last, got.due), (want.last, want.due));
    assert!((got.stability - want.stability).abs() < 1e-4);
    drop(c);

    let s = call(d, "settings_get", json!({}));
    assert_eq!(s["scheduler"], "fsrs");
    assert_eq!(s["migrated_from"], 1);
    let ex = call(d, "exam_get", json!({ "id": 1 }));
    assert_eq!(ex["state"], "submitted");
    assert_eq!(
        (
            ex["points"].as_f64().unwrap(),
            ex["max"].as_f64().unwrap(),
            ex["grade"].as_f64().unwrap()
        ),
        exam1
    );
    let open = call(d, "exams_unfinished", json!({}));
    assert_eq!(open.as_array().unwrap().len(), 1);
    assert_eq!(open[0]["id"], 2);
    assert_eq!(open[0]["answered"], 0);
    let r = call(d, "exam_resume", json!({ "id": 2 }));
    assert_eq!(r["questions"].as_array().unwrap().len(), 5);
    assert_eq!(r["time_limit_s"], 1200);
    call(
        d,
        "exam_answer",
        json!({ "id": 2, "pos": 0, "response": null }),
    );
    let sub = call(d, "exam_submit", json!({ "id": 2 }));
    assert_eq!(sub["state"], "submitted");
    assert_eq!(sub["grade"], 1.0);
    let mistakes: i64 = Connection::open(d.join("openlearn.sqlite"))
        .unwrap()
        .query_row("SELECT COUNT(*) FROM mistakes WHERE streak < 2", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert!(
        mistakes > 0,
        "wrong answers from the old history are in the repetition set"
    );
    let q = call(
        d,
        "practice_queue",
        json!({ "mode": "mistakes", "today": "2026-12-10" }),
    );
    assert_eq!(
        q["mistakes_total"].as_i64().unwrap(),
        q["questions"].as_array().unwrap().len() as i64
    );
    call(d, "settings_set", json!({ "scheduler": "leitner" }));
    let q = call(
        d,
        "practice_queue",
        json!({ "today": "2026-12-10", "new_limit": 0 }),
    );
    let leitner_due = before_cards
        .iter()
        .filter(|c| c.1 > 0 && c.2 <= openlearn_core::schedule::parse_day("2026-12-10").unwrap())
        .count();
    assert_eq!(
        q["due_total"].as_u64().unwrap() as usize,
        leitner_due,
        "switching back to Leitner uses the old boxes"
    );
    let st = call(d, "stats", json!({ "today": "2026-12-10" }));
    assert_eq!(st["reviews"], counts.1);
    assert_eq!(st["exams"], 2);
    let v2 = call(d, "tree", json!({}));
    assert_eq!(
        v2.as_array().unwrap().len(),
        3,
        "opening again changes nothing"
    );
}

fn kept(before: &Value, after: &Value, at: &str) {
    match before {
        Value::Object(o) => {
            for (k, v) in o {
                let new = after.get(k).unwrap_or_else(|| panic!("{at}.{k} is gone"));
                kept(v, new, &format!("{at}.{k}"));
            }
        }
        Value::Array(a) => {
            assert_eq!(a.len(), after.as_array().unwrap().len(), "{at}");
            for (i, v) in a.iter().enumerate() {
                kept(v, &after[i], &format!("{at}[{i}]"));
            }
        }
        Value::Number(n) => {
            let (a, b) = (n.as_f64().unwrap(), after.as_f64().unwrap());
            assert!((a - b).abs() <= 1e-12 * a.abs().max(1.0), "{at}: {a} {b}");
        }
        v => assert_eq!(v, after, "{at}"),
    }
}

#[test]
fn a_schema_3_database_keeps_its_exams_and_its_choice_order() {
    let t = tempfile::tempdir().unwrap();
    let d = t.path();
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    std::fs::copy(dir.join("schema-v3.sqlite"), d.join("openlearn.sqlite")).unwrap();
    let want: Value = serde_json::from_str(
        &std::fs::read_to_string(dir.join("schema-v3-expected.json")).unwrap(),
    )
    .unwrap();
    let today = json!("2026-12-15");

    let list = call(d, "exams", json!({}));
    assert!(d.join("openlearn.sqlite.v3.bak").exists());
    kept(&want["list"], &list, "list");
    kept(
        &want["stats"],
        &call(d, "stats", json!({ "today": today })),
        "stats",
    );
    let qs = call(d, "questions", json!({ "today": today }));
    kept(&want["questions"], &qs, "questions");
    assert!(qs
        .as_array()
        .unwrap()
        .iter()
        .all(|q| q["keep_order"] == false));
    let mistakes = call(
        d,
        "practice_queue",
        json!({ "mode": "mistakes", "today": today }),
    );
    kept(&want["mistakes"], &mistakes, "mistakes");
    let s = call(d, "settings_get", json!({}));
    assert_eq!(
        (s["shuffle_choices"].clone(), s["migrated_from"].clone()),
        (json!(true), json!(3))
    );

    let grades = |file: &str| {
        type Exam = (i64, Option<f64>, Option<f64>, Option<f64>, Option<f64>);
        type Item = (i64, i64, String, Option<String>, Option<bool>, Option<f64>);
        let c = Connection::open(d.join(file)).unwrap();
        let exams: Vec<Exam> = c
            .prepare("SELECT id, points, max_points, raw, grade FROM exams ORDER BY id")
            .unwrap()
            .query_map([], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
            })
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        let items: Vec<Item> = c
            .prepare("SELECT exam_id, pos, snapshot, response, correct, awarded FROM exam_items ORDER BY exam_id, pos")
            .unwrap()
            .query_map([], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?))
            })
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        (exams, items)
    };
    let old = grades("openlearn.sqlite.v3.bak");
    assert_eq!((old.0.len(), old.1.len()), (3, 74));
    assert_eq!(old, grades("openlearn.sqlite"));

    let exams = want["exams"].as_array().unwrap();
    for e in exams {
        let got = call(d, "exam_get", json!({ "id": e["id"] }));
        kept(e, &got, &format!("exam {}", e["id"]));
        assert_eq!(got["partial"], false);
        let items = got.get("items").unwrap_or(&got["questions"]);
        assert!(items
            .as_array()
            .unwrap()
            .iter()
            .all(|q| q["order"].is_null()));
    }

    let open = &exams[2];
    assert_eq!(open["state"], "in_progress");
    let r = call(
        d,
        "exam_submit",
        json!({ "id": open["id"], "today": today }),
    );
    assert_eq!(r["partial"], false);
    let items = r["items"].as_array().unwrap();
    for (i, x) in items.iter().enumerate() {
        assert_eq!(x["correct"], i < 20, "{i}");
        assert_eq!(
            x["awarded"],
            if i < 20 {
                x["points"].clone()
            } else {
                json!(0.0)
            }
        );
    }
    assert_eq!(
        call(d, "exam_start", json!({ "config": { "count": 35 } }))["count"],
        35
    );
}

#[test]
fn a_newer_database_is_refused() {
    let t = tempfile::tempdir().unwrap();
    let d = t.path();
    call(d, "tree", json!({}));
    Connection::open(d.join("openlearn.sqlite"))
        .unwrap()
        .execute_batch("PRAGMA user_version=99")
        .unwrap();
    assert!(fails(d, "tree", json!({})).contains("newer OpenLearn"));
}
