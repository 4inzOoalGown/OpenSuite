use openlearn_core::draw::{allocate, draw, Pool};
use openlearn_core::grade::{formula, round_to, swiss};
use openlearn_core::schedule::{self, review, Card, INTERVALS};
use openlearn_core::service::dispatch;
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::path::Path;

fn call(d: &Path, cmd: &str, args: Value) -> Value {
    dispatch(d, cmd, &args).unwrap_or_else(|e| panic!("{cmd}: {e}"))
}

fn fails(d: &Path, cmd: &str, args: Value) -> String {
    dispatch(d, cmd, &args).expect_err(cmd)
}

#[test]
fn grade_formula_and_rounding_edges() {
    let g = swiss(17.0, 25.0, 0.5).unwrap();
    assert_eq!((g.raw, g.grade, g.passed), (4.4, 4.5, true));
    assert_eq!(
        formula(&g),
        "grade = 1 + 5 × 17 / 25 = 4.400 → rounded to the nearest 0.5 = 4.5"
    );
    let cases = [
        (0.0, 30.0, 0.5, 1.0),
        (30.0, 30.0, 0.5, 6.0),
        (18.0, 30.0, 0.5, 4.0),
        (16.5, 30.0, 0.5, 4.0),
        (16.4, 30.0, 0.5, 3.5),
        (16.5, 30.0, 0.25, 3.75),
        (16.5, 30.0, 0.1, 3.8),
        (17.7, 30.0, 0.1, 4.0),
        (17.69, 30.0, 0.1, 3.9),
        (29.7, 30.0, 0.5, 6.0),
        (28.5, 30.0, 0.5, 6.0),
        (28.49, 30.0, 0.5, 5.5),
        (1.0, 3.0, 0.5, 2.5),
        (2.0, 3.0, 0.25, 4.25),
        (0.3, 1.0, 0.5, 2.5),
    ];
    for (p, m, s, want) in cases {
        assert_eq!(swiss(p, m, s).unwrap().grade, want, "{p}/{m} step {s}");
    }
    assert!(swiss(16.5, 30.0, 0.5).unwrap().passed);
    assert!(!swiss(16.5, 30.0, 0.25).unwrap().passed);
    assert!(!swiss(17.69, 30.0, 0.1).unwrap().passed);
    assert_eq!(round_to(5.75, 0.5), 6.0);
    assert_eq!(round_to(1.24, 0.5), 1.0);
    assert!(swiss(1.0, 0.0, 0.5).is_err());
    assert!(swiss(31.0, 30.0, 0.5).is_err());
    assert!(swiss(-1.0, 30.0, 0.5).is_err());
    assert!(swiss(10.0, 30.0, 0.2).is_err());
    assert!(swiss(f64::NAN, 30.0, 0.5).is_err());
    let r = call(
        Path::new("/nonexistent-openlearn"),
        "grade",
        json!({ "points": 11, "max": 20, "step": 0.25 }),
    );
    assert_eq!(r["grade"]["grade"], 3.75);
    assert_eq!(r["grade"]["passed"], false);
}

#[test]
fn leitner_scheduling() {
    let today = schedule::parse_day("2026-12-09").unwrap();
    let c = review(Card::new_card(), true, today);
    assert_eq!((c.bx, c.due - today, c.reps, c.lapses), (2, 2, 1, 0));
    let c = review(Card::new_card(), false, today);
    assert_eq!((c.bx, c.due - today, c.lapses), (1, 1, 0));
    let mut c = Card::new_card();
    let mut boxes = vec![];
    let mut day = today;
    for _ in 0..6 {
        c = review(c, true, day);
        boxes.push((c.bx, c.due - day));
        day = c.due;
    }
    assert_eq!(
        boxes,
        vec![(2, 2), (3, 4), (4, 8), (5, 16), (5, 16), (5, 16)]
    );
    let lapsed = review(c, false, day);
    assert_eq!(
        (lapsed.bx, lapsed.due - day, lapsed.lapses, lapsed.reps),
        (1, 1, 1, 7)
    );
    assert_eq!(INTERVALS, [1, 2, 4, 8, 16]);
    assert!(lapsed.is_due(day + 1) && !lapsed.is_due(day));
    assert!(!Card::new_card().is_due(today));
}

#[test]
fn weighted_draw() {
    let a = allocate(24, &[(1, 2.0, 30), (2, 1.0, 30)]);
    assert_eq!((a[&1], a[&2]), (16, 8));
    let a = allocate(20, &[(1, 10.0, 3), (2, 1.0, 30), (3, 1.0, 30)]);
    assert_eq!((a[&1], a[&2], a[&3]), (3, 9, 8));
    let a = allocate(10, &[(1, 0.0, 30), (2, 1.0, 30)]);
    assert_eq!((a[&1], a[&2]), (0, 10));
    let a = allocate(50, &[(1, 1.0, 4), (2, 1.0, 5)]);
    assert_eq!((a[&1], a[&2]), (4, 5));
    let a = allocate(1, &[(1, 1.0, 5), (2, 1.0, 5), (3, 1.0, 5)]);
    assert_eq!(a.values().sum::<usize>(), 1);
    assert_eq!(a[&1], 1);
    let pools = vec![
        Pool {
            topic: 1,
            weight: 3.0,
            ids: (100..140).collect(),
        },
        Pool {
            topic: 2,
            weight: 1.0,
            ids: (200..240).collect(),
        },
    ];
    let d = draw(20, &pools, 7);
    assert_eq!(d.len(), 20);
    assert_eq!(d.iter().collect::<BTreeSet<_>>().len(), 20, "no repeats");
    assert_eq!(d.iter().filter(|i| **i < 200).count(), 15);
    assert_eq!(d, draw(20, &pools, 7), "same seed, same draw");
    assert_ne!(d, draw(20, &pools, 8));
}

fn example(dir: &Path) {
    let r = call(dir, "example_load", json!({}));
    assert_eq!(r["imported"], 34);
}

#[test]
fn example_set_is_labelled_and_loaded_once() {
    let t = tempfile::tempdir().unwrap();
    let d = t.path();
    example(d);
    assert_eq!(
        fails(d, "example_load", json!({})),
        "the example set is already loaded"
    );
    let qs = call(d, "questions", json!({}));
    let qs = qs.as_array().unwrap();
    assert_eq!(qs.len(), 34);
    for q in qs {
        assert_eq!(q["origin"]["kind"], "ai");
        assert_eq!(
            q["source"],
            "Authored for the OpenLearn example set; not official exam material"
        );
        assert!(q["subject"].as_str().unwrap().starts_with("Example: "));
    }
    let kinds: BTreeSet<&str> = qs
        .iter()
        .map(|q| q["answer"]["type"].as_str().unwrap())
        .collect();
    assert_eq!(kinds.len(), 5);
    let tree = call(d, "tree", json!({}));
    assert_eq!(tree.as_array().unwrap().len(), 2);
    assert_eq!(tree[0]["topics"].as_array().unwrap().len(), 3);
    assert_eq!(
        call(d, "questions", json!({ "origin": "not_ai" }))
            .as_array()
            .unwrap()
            .len(),
        0
    );
    assert!(
        call(d, "questions", json!({ "search": "ohm" }))
            .as_array()
            .unwrap()
            .len()
            >= 3
    );
}

#[test]
fn authoring_editing_and_origin() {
    let t = tempfile::tempdir().unwrap();
    let d = t.path();
    let s = call(d, "subject_save", json!({ "name": "  Physics  " }));
    assert_eq!(
        fails(d, "subject_save", json!({ "name": "physics" })),
        "a subject named \"physics\" already exists"
    );
    let topic = call(
        d,
        "topic_save",
        json!({ "subject_id": s, "name": "Optics", "weight": 2 }),
    );
    let q = call(
        d,
        "question_save",
        json!({ "question": { "topic_id": topic, "prompt": "Speed of light in km/s (approx.)?", "answer": { "type": "numeric", "value": 300000, "tolerance": 1000, "unit": "km/s" }, "points": 2 } }),
    );
    assert_eq!(q["origin"], json!({ "kind": "user" }));
    assert_eq!(q["subject"], "Physics");
    let e = fails(
        d,
        "question_save",
        json!({ "question": { "topic_id": topic, "prompt": " ", "answer": { "type": "single", "choices": ["a"], "correct": 3 } } }),
    );
    assert!(
        e.contains("question text is empty")
            && e.contains("at least 2 choices")
            && e.contains("does not exist"),
        "{e}"
    );
    example(d);
    let ai = call(d, "questions", json!({ "origin": "ai" }))[0].clone();
    let edited = call(
        d,
        "question_save",
        json!({ "question": { "id": ai["id"], "topic_id": ai["topic_id"], "prompt": "Edited prompt", "answer": ai["answer"], "points": 1 } }),
    );
    assert_eq!(edited["origin"]["kind"], "ai", "editing keeps the AI mark");
    assert_eq!(call(d, "question_delete", json!({ "ids": [q["id"]] })), 1);
    assert_eq!(
        call(d, "questions", json!({ "origin": "user" }))
            .as_array()
            .unwrap()
            .len(),
        0
    );
    call(d, "topic_delete", json!({ "id": topic }));
    call(d, "subject_delete", json!({ "id": s }));
    assert_eq!(call(d, "tree", json!({})).as_array().unwrap().len(), 2);
}

#[test]
fn practice_follows_the_boxes() {
    let t = tempfile::tempdir().unwrap();
    let d = t.path();
    example(d);
    let topic = call(d, "questions", json!({ "search": "12 V source" }))[0].clone();
    let id = topic["id"].as_i64().unwrap();
    let q = call(
        d,
        "practice_queue",
        json!({ "topic_id": topic["topic_id"], "new_limit": 3, "today": "2026-12-09" }),
    );
    assert_eq!(q["new_total"], 8);
    assert_eq!(q["due_total"], 0);
    assert_eq!(q["questions"].as_array().unwrap().len(), 3);
    assert!(
        q["questions"][0]["answer"].get("value").is_none(),
        "no answer is sent before checking"
    );
    let r = call(
        d,
        "practice_answer",
        json!({ "id": id, "response": "2,0 A", "today": "2026-12-09" }),
    );
    assert_eq!(
        (
            r["correct"].clone(),
            r["box_after"].clone(),
            r["due"].clone()
        ),
        (json!(true), json!(2), json!("2026-12-11"))
    );
    assert_eq!(r["expected"], "2 A ± 0.01 A");
    let r = call(
        d,
        "practice_answer",
        json!({ "id": id, "response": "3", "today": "2026-12-11" }),
    );
    assert_eq!(
        (
            r["correct"].clone(),
            r["box_after"].clone(),
            r["due"].clone()
        ),
        (json!(false), json!(1), json!("2026-12-12"))
    );
    let q = call(
        d,
        "practice_queue",
        json!({ "topic_id": topic["topic_id"], "today": "2026-12-11" }),
    );
    assert_eq!(
        (
            q["due_total"].clone(),
            q["later"].clone(),
            q["next_due"].clone()
        ),
        (json!(0), json!(1), json!("2026-12-12"))
    );
    let q = call(
        d,
        "practice_queue",
        json!({ "topic_id": topic["topic_id"], "today": "2026-12-12", "new_limit": 0 }),
    );
    assert_eq!(q["due_total"], 1);
    assert_eq!(q["questions"][0]["id"], id);
    assert_eq!(q["questions"][0]["card"]["box"], 1);
    assert!(fails(
        d,
        "practice_answer",
        json!({ "id": id, "response": [1], "today": "2026-12-12" })
    )
    .contains("expected a number"));
    assert_eq!(call(d, "practice_reset", json!({ "ids": [id] })), 1);
    assert_eq!(
        call(
            d,
            "practice_queue",
            json!({ "topic_id": topic["topic_id"], "today": "2026-12-12" })
        )["due_total"],
        0
    );
    assert!(fails(d, "practice_queue", json!({ "today": "12.12.2026" })).contains("YYYY-MM-DD"));
}

#[test]
fn exam_draw_submit_and_history() {
    let t = tempfile::tempdir().unwrap();
    let d = t.path();
    example(d);
    let tree = call(d, "tree", json!({}));
    let elec = &tree[0];
    assert_eq!(elec["name"], "Example: Electrical basics");
    let ohm = elec["topics"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == "Ohm's law")
        .unwrap()["id"]
        .clone();
    let mut weights = serde_json::Map::new();
    for t in elec["topics"].as_array().unwrap() {
        weights.insert(
            t["id"].to_string(),
            json!(if t["id"] == ohm { 0 } else { 1 }),
        );
    }
    let cfg = json!({ "count": 10, "subject_id": elec["id"], "weights": weights, "step": 0.25, "time_limit_min": 20, "seed": 42 });
    let plan = call(d, "exam_plan", json!({ "config": cfg }));
    assert_eq!(plan["drawn"], 10);
    let e = call(d, "exam_start", json!({ "config": cfg }));
    assert_eq!(e["count"], 10);
    assert_eq!(e["available"], 14);
    assert_eq!(e["time_limit_s"], 1200);
    let qs = e["questions"].as_array().unwrap();
    assert!(qs
        .iter()
        .all(|q| q["topic"] != "Ohm's law" && q["subject"] == "Example: Electrical basics"));
    assert!(
        qs.iter()
            .all(|q| q["answer"].get("correct").is_none() && q["answer"].get("value").is_none()),
        "no answers before submit"
    );
    let all = call(d, "questions", json!({}));
    let full = |id: &Value| {
        all.as_array()
            .unwrap()
            .iter()
            .find(|q| q["id"] == *id)
            .unwrap()
            .clone()
    };
    let mut responses = serde_json::Map::new();
    let mut want = 0.0;
    let mut max = 0.0;
    for (i, q) in qs.iter().enumerate() {
        let f = full(&q["id"]);
        let p = f["points"].as_f64().unwrap();
        max += p;
        if i % 2 == 0 {
            want += p;
            let a = &f["answer"];
            let r = match a["type"].as_str().unwrap() {
                "single" => a["correct"].clone(),
                "multiple" => a["correct"].clone(),
                "true_false" => a["correct"].clone(),
                "numeric" => json!(a["value"].to_string()),
                _ => a["accepted"][0].clone(),
            };
            responses.insert(q["pos"].to_string(), r);
        }
    }
    let first = full(&qs[0]["id"]);
    call(
        d,
        "question_save",
        json!({ "question": { "id": first["id"], "topic_id": first["topic_id"], "prompt": "changed after the exam", "answer": first["answer"], "points": 9 } }),
    );
    let r = call(
        d,
        "exam_submit",
        json!({ "id": e["id"], "responses": responses }),
    );
    assert_eq!(r["status"], "submitted");
    assert_eq!(r["points"].as_f64().unwrap(), want);
    assert_eq!(
        r["max"].as_f64().unwrap(),
        max,
        "points come from the snapshot taken at the start"
    );
    assert_eq!(r["items"][0]["prompt"], first["prompt"]);
    let g = swiss(want, max, 0.25).unwrap();
    assert_eq!(r["grade"].as_f64().unwrap(), g.grade);
    assert_eq!(r["formula"], formula(&g));
    assert_eq!(r["timed_out"], false);
    assert_eq!(r["ai_items"], 10);
    assert_eq!(
        r["items"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|i| i["correct"] == true)
            .count(),
        5
    );
    assert_eq!(r["items"][1]["answered"], false);
    assert!(r["topics"]
        .as_array()
        .unwrap()
        .iter()
        .all(|t| t["topic"] != "Ohm's law"));
    let again = call(d, "exam_submit", json!({ "id": e["id"], "responses": {} }));
    assert_eq!(
        again["already_submitted"], true,
        "a second submit returns the stored result"
    );
    assert_eq!(
        (again["points"].clone(), again["grade"].clone()),
        (r["points"].clone(), r["grade"].clone())
    );
    let open = call(
        d,
        "exam_start",
        json!({ "config": { "count": 3, "seed": 1 } }),
    );
    let h = call(d, "exams", json!({}));
    assert_eq!(h.as_array().unwrap().len(), 2);
    assert_eq!(h[0]["status"], "open");
    assert_eq!(h[1]["grade"].as_f64().unwrap(), g.grade);
    assert_eq!(
        call(d, "exam_get", json!({ "id": open["id"] }))["questions"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    call(d, "exam_delete", json!({ "id": open["id"] }));
    assert_eq!(call(d, "exams", json!({})).as_array().unwrap().len(), 1);
    let r = call(
        d,
        "exam_start",
        json!({ "config": { "count": 200, "origin": "ai" } }),
    );
    assert_eq!(r["count"], 34);
    assert!(
        fails(d, "exam_start", json!({ "config": { "origin": "not_ai" } }))
            .contains("no questions match")
    );
    assert!(
        fails(d, "exam_start", json!({ "config": { "count": 0 } })).contains("between 1 and 200")
    );
    assert!(
        fails(d, "exam_start", json!({ "config": { "step": 0.3 } })).contains("0.1, 0.25 or 0.5")
    );
    assert!(fails(
        d,
        "exam_start",
        json!({ "config": { "time_limit_min": 0 } })
    )
    .contains("time limit"));
    let def = call(d, "exam_start", json!({ "config": {} }));
    assert_eq!(
        (
            def["count"].clone(),
            def["step"].clone(),
            def["time_limit_s"].clone()
        ),
        (json!(25), json!(0.5), Value::Null)
    );
}

#[test]
fn exam_past_the_time_limit_is_marked() {
    let t = tempfile::tempdir().unwrap();
    let d = t.path();
    example(d);
    let e = call(
        d,
        "exam_start",
        json!({ "config": { "count": 2, "time_limit_min": 1, "seed": 3 } }),
    );
    let c = rusqlite::Connection::open(d.join("openlearn.sqlite")).unwrap();
    c.execute(
        "UPDATE exams SET active_ms = 100000 WHERE id = ?1",
        [e["id"].as_i64().unwrap()],
    )
    .unwrap();
    let all = call(d, "questions", json!({}));
    let mut responses = serde_json::Map::new();
    for q in e["questions"].as_array().unwrap() {
        let f = all
            .as_array()
            .unwrap()
            .iter()
            .find(|x| x["id"] == q["id"])
            .unwrap();
        let a = &f["answer"];
        let r = match a["type"].as_str().unwrap() {
            "single" | "multiple" | "true_false" => a["correct"].clone(),
            "numeric" => json!(a["value"].to_string()),
            _ => a["accepted"][0].clone(),
        };
        responses.insert(q["pos"].to_string(), r);
    }
    let r = call(
        d,
        "exam_submit",
        json!({ "id": e["id"], "responses": responses }),
    );
    assert_eq!(r["timed_out"], true);
    assert_eq!(r["grade"], 1.0);
}

const CSV_OK: &str = "subject,topic,type,prompt,choices,correct,value,tolerance,unit,accepted,match,explanation,source,points,origin,origin_source,ai_model,ai_date
Maths,Fractions,single,What is 1/2 + 1/4?,1/4|3/4|2/6,2,,,,,,Common denominator 4,,1,,,,
Maths,Fractions,numeric,0.75 as percent?,,,75,0,%,,,,,2,ai,,TestModel 1,2026-11-30
Maths,Fractions,text,Name for the bottom number of a fraction?,,,,,,denominator|Nenner,normalised,,,1,,,,
Maths,Fractions,true_false,'=1+1 is a formula,,true,,,,,,,,1,,,,
";

#[test]
fn import_validation_reports_every_row_and_writes_nothing() {
    let t = tempfile::tempdir().unwrap();
    let d = t.path();
    let bad =
        "subject;topic;type;prompt;choices;correct;value;points;origin;ai_model;ai_date;colour
Maths;Fractions;single;Pick one;a|b;3;;1;;;;blue
Maths;;multiple;Pick two;a|b|c;1|1;;1;;;;
Maths;Fractions;numeric;How much?;;;12,5 kg;1;;;;
Maths;Fractions;wrong;Which?;;;;1;;;;
Maths;Fractions;true_false;Is it?;;maybe;;0;;;;
Maths;Fractions;text;Say it;;;;1;ai;;2026-02-30;
;;;;;;;;;;;
Maths;Fractions;single;Valid one;x|y;2;;1;;;;
";
    let p = call(
        d,
        "import_preview",
        json!({ "format": "csv", "content": bad, "label": "bad.csv" }),
    );
    assert_eq!(
        (p["total"].clone(), p["valid"].clone(), p["invalid"].clone()),
        (json!(7), json!(1), json!(6))
    );
    let rows = p["rows"].as_array().unwrap();
    let errs = |i: usize| {
        rows[i]["errors"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e.as_str().unwrap().to_string())
            .collect::<Vec<_>>()
            .join(" | ")
    };
    assert_eq!(rows[0]["row"], 2);
    assert!(
        errs(0).contains("correct choice 3 does not exist (there are 2 choices)"),
        "{}",
        errs(0)
    );
    assert!(rows[0]["warnings"][0]
        .as_str()
        .unwrap()
        .contains("unknown field \"colour\""));
    assert!(
        errs(1).contains("topic is missing") && errs(1).contains("listed twice"),
        "{}",
        errs(1)
    );
    assert!(errs(2).contains("value is not a number"), "{}", errs(2));
    assert!(errs(3).contains("unknown type \"wrong\""), "{}", errs(3));
    assert!(
        errs(4).contains("correct must be true or false") && errs(4).contains("points must be"),
        "{}",
        errs(4)
    );
    assert!(
        errs(5).contains("need the model")
            && errs(5).contains("2026-02-30")
            && errs(5).contains("accepted"),
        "{}",
        errs(5)
    );
    assert_eq!(rows[6]["row"], 9);
    assert_eq!(rows[6]["status"], "ok");
    assert_eq!(p["new_subjects"], json!(["Maths"]));
    assert_eq!(p["new_topics"], json!(["Maths / Fractions"]));
    let e = fails(
        d,
        "import_commit",
        json!({ "format": "csv", "content": bad, "label": "bad.csv" }),
    );
    assert_eq!(e, "6 of 7 rows have errors; nothing was imported");
    assert_eq!(
        call(d, "tree", json!({})).as_array().unwrap().len(),
        0,
        "nothing written by preview or refused commit"
    );
    let r = call(
        d,
        "import_commit",
        json!({ "format": "csv", "content": bad, "label": "bad.csv", "accept_partial": true }),
    );
    assert_eq!(r["imported"], 1);
    let q = &call(d, "questions", json!({}))[0];
    assert_eq!(
        q["origin"],
        json!({ "kind": "imported", "source": "bad.csv" })
    );
    for (content, want) in [
        ("{", "not valid JSON"),
        ("{\"format\":\"other\",\"questions\":[]}", "unknown format"),
        (
            "{\"format\":\"openlearn-questions\",\"version\":2,\"questions\":[]}",
            "unsupported version 2",
        ),
        ("{\"x\":1}", "no \"questions\" list"),
        ("42", "must be a list"),
    ] {
        assert!(
            fails(
                d,
                "import_preview",
                json!({ "format": "json", "content": content })
            )
            .contains(want),
            "{want}"
        );
    }
    assert!(fails(
        d,
        "import_preview",
        json!({ "format": "csv", "content": "a,b\n1,2\n" })
    )
    .contains("no \"subject\" column"));
    assert!(fails(
        d,
        "import_preview",
        json!({ "format": "xml", "content": "" })
    )
    .contains("unknown import format"));
    let p = call(
        d,
        "import_preview",
        json!({ "format": "json", "content": "[{\"subject\":\"S\",\"topic\":\"T\",\"type\":\"single\",\"prompt\":\"Q\",\"choices\":[\"a\",\"b\"],\"correct\":0}, 5]" }),
    );
    assert!(p["rows"][0]["errors"][0]
        .as_str()
        .unwrap()
        .contains("from 1 to 2, got 0"));
    assert_eq!(p["rows"][1]["errors"][0], "the entry is not an object");
}

#[test]
fn csv_and_json_round_trip_with_origins() {
    let t = tempfile::tempdir().unwrap();
    let d = t.path();
    let p = call(
        d,
        "import_preview",
        json!({ "format": "csv", "content": CSV_OK, "label": "maths.csv" }),
    );
    assert_eq!(
        (p["valid"].clone(), p["invalid"].clone(), p["ai"].clone()),
        (json!(4), json!(0), json!(1)),
        "{p}"
    );
    call(
        d,
        "import_commit",
        json!({ "format": "csv", "content": CSV_OK, "label": "maths.csv" }),
    );
    let dup = call(
        d,
        "import_preview",
        json!({ "format": "csv", "content": CSV_OK, "label": "maths.csv" }),
    );
    assert_eq!(
        (dup["valid"].clone(), dup["duplicates"].clone()),
        (json!(0), json!(4))
    );
    let qs = call(d, "questions", json!({}));
    let by = |s: &str| {
        qs.as_array()
            .unwrap()
            .iter()
            .find(|q| q["prompt"].as_str().unwrap().contains(s))
            .unwrap()
            .clone()
    };
    assert_eq!(
        by("0.75")["origin"],
        json!({ "kind": "ai", "model": "TestModel 1", "date": "2026-11-30" })
    );
    assert_eq!(
        by("1/2")["origin"],
        json!({ "kind": "imported", "source": "maths.csv" })
    );
    assert_eq!(by("1/2")["answer"]["correct"], 1);
    assert_eq!(by("formula")["prompt"], "=1+1 is a formula");
    assert_eq!(
        by("bottom")["answer"]["accepted"],
        json!(["denominator", "Nenner"])
    );
    let s = call(d, "subject_save", json!({ "name": "Mine" }));
    let tp = call(d, "topic_save", json!({ "subject_id": s, "name": "Pipes" }));
    call(
        d,
        "question_save",
        json!({ "question": { "topic_id": tp, "prompt": "Pick a|b", "answer": { "type": "multiple", "choices": ["-e", "a|b", "c\\d"], "correct": [0, 1] } } }),
    );
    for format in ["csv", "json"] {
        let out = call(
            d,
            "export",
            json!({ "format": format, "today": "2026-12-09" }),
        );
        assert_eq!(out["count"], 5);
        assert_eq!(
            out["filename"],
            format!("openlearn-questions-2026-12-09.{format}")
        );
        let content = out["content"].as_str().unwrap();
        if format == "csv" {
            assert!(
                content.contains("'=1+1 is a formula") && content.contains("'-e"),
                "formula cells are escaped"
            );
        }
        let t2 = tempfile::tempdir().unwrap();
        let r = call(
            t2.path(),
            "import_commit",
            json!({ "format": format, "content": content, "label": format!("export.{format}") }),
        );
        assert_eq!(r["imported"], 5);
        let back = call(t2.path(), "questions", json!({}));
        let orig = call(d, "questions", json!({}));
        for q in orig.as_array().unwrap() {
            let m = back
                .as_array()
                .unwrap()
                .iter()
                .find(|x| x["prompt"] == q["prompt"])
                .unwrap();
            assert_eq!(m["answer"], q["answer"], "{format}: {}", q["prompt"]);
            assert_eq!(
                (
                    m["points"].clone(),
                    m["subject"].clone(),
                    m["topic"].clone()
                ),
                (
                    q["points"].clone(),
                    q["subject"].clone(),
                    q["topic"].clone()
                )
            );
            match q["origin"]["kind"].as_str().unwrap() {
                "ai" => assert_eq!(m["origin"], q["origin"]),
                "imported" => assert_eq!(m["origin"], q["origin"]),
                _ => assert_eq!(
                    m["origin"],
                    json!({ "kind": "imported", "source": format!("export.{format}") })
                ),
            }
        }
    }
    let only_ai = call(d, "export", json!({ "format": "json", "origin": "ai" }));
    assert_eq!(only_ai["count"], 1);
    assert!(fails(
        d,
        "export",
        json!({ "format": "json", "origin": "user", "search": "zzz" })
    )
    .contains("no questions"));
}

#[test]
fn statistics_and_weak_topics() {
    let t = tempfile::tempdir().unwrap();
    let d = t.path();
    example(d);
    let qs = call(d, "questions", json!({}));
    let geo: Vec<&Value> = qs
        .as_array()
        .unwrap()
        .iter()
        .filter(|q| q["topic"] == "Geography")
        .collect();
    let sci: Vec<&Value> = qs
        .as_array()
        .unwrap()
        .iter()
        .filter(|q| q["topic"] == "Science")
        .collect();
    for q in &geo {
        call(
            d,
            "practice_answer",
            json!({ "id": q["id"], "response": null, "today": "2026-12-09" }),
        );
    }
    for q in sci.iter().take(3) {
        call(
            d,
            "practice_answer",
            json!({ "id": q["id"], "response": null, "today": "2026-12-09" }),
        );
    }
    let s = call(d, "stats", json!({ "today": "2026-12-10" }));
    let topic = |n: &str| {
        s["topics"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["topic"] == n)
            .unwrap()
            .clone()
    };
    assert_eq!(topic("Geography")["answers"], 6);
    assert_eq!(topic("Geography")["accuracy"], 0.0);
    assert_eq!(topic("Geography")["weak"], true);
    assert_eq!(topic("Geography")["due"], 6);
    assert_eq!(topic("Geography")["boxes"], json!([6, 0, 0, 0, 0]));
    assert_eq!(topic("Science")["enough_data"], false);
    assert_eq!(topic("Science")["weak"], false);
    assert_eq!(topic("Ohm's law")["accuracy"], Value::Null);
    assert_eq!(s["weak"].as_array().unwrap().len(), 1);
    assert_eq!(s["weak"][0]["topic"], "Geography");
    assert_eq!(
        (
            s["questions"].clone(),
            s["ai"].clone(),
            s["reviews"].clone()
        ),
        (json!(34), json!(34), json!(9))
    );
}
