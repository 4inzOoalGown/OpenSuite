use openlearn_core::grade::swiss;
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

fn db(d: &Path) -> Connection {
    Connection::open(d.join("openlearn.sqlite")).unwrap()
}

fn right(a: &Value) -> Value {
    match a["type"].as_str().unwrap() {
        "single" | "multiple" | "true_false" => a["correct"].clone(),
        "numeric" => json!(a["value"].to_string()),
        _ => a["accepted"][0].clone(),
    }
}

#[test]
fn exam_time_counts_only_while_the_app_is_open() {
    let t = tempfile::tempdir().unwrap();
    let d = t.path();
    call(d, "example_load", json!({}));
    let e = call(
        d,
        "exam_start",
        json!({ "config": { "count": 3, "time_limit_min": 1, "seed": 4 } }),
    );
    let id = e["id"].as_i64().unwrap();
    assert_eq!(e["active_ms"], 0);
    assert_eq!(e["remaining_ms"], 60_000);
    let now = openlearn_core::now();
    db(d)
        .execute(
            "UPDATE exams SET last_seen = ?2 WHERE id = ?1",
            [id, now - 3_600_000],
        )
        .unwrap();
    let r = call(d, "exam_resume", json!({ "id": id }));
    assert!(
        r["active_ms"].as_i64().unwrap() < 1_000,
        "an hour with the app closed is not counted"
    );
    db(d)
        .execute(
            "UPDATE exams SET last_seen = last_seen - 5000 WHERE id = ?1",
            [id],
        )
        .unwrap();
    let k = call(d, "exam_tick", json!({ "id": id, "view": 2 }));
    let a = k["active_ms"].as_i64().unwrap();
    assert!(
        (5_000..15_000).contains(&a),
        "5 s between two heartbeats are counted: {a}"
    );
    let item0: i64 = db(d)
        .query_row(
            "SELECT ms FROM exam_items WHERE exam_id = ?1 AND pos = 0",
            [id],
            |r| r.get(0),
        )
        .unwrap();
    assert!(item0 >= 5_000, "the time goes to the question on screen");
    let v: i64 = db(d)
        .query_row("SELECT current_pos FROM exams WHERE id = ?1", [id], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(v, 2);
    db(d)
        .execute("UPDATE exams SET active_ms = 95000 WHERE id = ?1", [id])
        .unwrap();
    assert!(fails(
        d,
        "exam_answer",
        json!({ "id": id, "pos": 0, "response": true })
    )
    .contains("time limit"));
    assert!(fails(
        d,
        "exam_answer",
        json!({ "id": id, "pos": 9, "response": true })
    )
    .contains("no question at position 9"));
    let s = call(d, "exam_submit", json!({ "id": id }));
    assert_eq!(s["timed_out"], true);
    assert!(s["duration_ms"].as_i64().unwrap() >= 95_000);
}

#[test]
fn exam_answers_are_checked_for_their_type_but_not_graded_before_submit() {
    let t = tempfile::tempdir().unwrap();
    let d = t.path();
    call(d, "example_load", json!({}));
    let e = call(
        d,
        "exam_start",
        json!({ "config": { "count": 34, "seed": 8 } }),
    );
    let id = e["id"].as_i64().unwrap();
    let single = e["questions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|q| q["answer"]["type"] == "single")
        .unwrap();
    assert!(fails(
        d,
        "exam_answer",
        json!({ "id": id, "pos": single["pos"], "response": "x" })
    )
    .contains("expected the number of a choice"));
    let s = call(
        d,
        "exam_answer",
        json!({ "id": id, "pos": single["pos"], "response": 0 }),
    );
    assert!(s.get("correct").is_none());
    let s = call(
        d,
        "exam_answer",
        json!({ "id": id, "pos": single["pos"], "response": null }),
    );
    assert_eq!(s["answered"], 0, "clearing an answer");
    let g = call(d, "exam_get", json!({ "id": id }));
    assert!(g["questions"]
        .as_array()
        .unwrap()
        .iter()
        .all(|q| q["answer"].get("correct").is_none()));
}

#[test]
fn fsrs_is_the_default_scheduler_and_leitner_stays_available() {
    let t = tempfile::tempdir().unwrap();
    let d = t.path();
    call(d, "example_load", json!({}));
    assert_eq!(call(d, "settings_get", json!({}))["scheduler"], "fsrs");
    let q = call(d, "questions", json!({ "search": "12 V source" }))[0].clone();
    let id = q["id"].clone();
    let mut day = openlearn_core::schedule::parse_day("2026-12-01").unwrap();
    let mut gaps = vec![];
    for _ in 0..4 {
        let r = call(
            d,
            "practice_answer",
            json!({ "id": id, "response": right(&q["answer"]), "today": openlearn_core::schedule::format_day(day) }),
        );
        assert_eq!(r["scheduler"], "fsrs");
        let due = openlearn_core::schedule::parse_day(r["due"].as_str().unwrap()).unwrap();
        gaps.push(due - day);
        day = due;
    }
    assert!(
        gaps.windows(2).all(|w| w[1] > w[0]),
        "intervals grow with each correct answer: {gaps:?}"
    );
    let wrong = call(
        d,
        "practice_answer",
        json!({ "id": id, "response": "999", "today": openlearn_core::schedule::format_day(day) }),
    );
    assert!(
        wrong["interval"].as_i64().unwrap() < *gaps.last().unwrap(),
        "a lapse shortens the interval"
    );
    assert_eq!(
        wrong["box_after"], 1,
        "the Leitner box is kept up to date as well"
    );
    let listed = call(
        d,
        "questions",
        json!({ "filter": { "search": "12 V source" }, "today": openlearn_core::schedule::format_day(day) }),
    )[0]["card"]
        .clone();
    assert_eq!(
        listed["due"], wrong["due"],
        "the question list shows the FSRS due date"
    );
    assert!(listed["stability"].as_f64().unwrap() > 0.0);
    let r = listed["retrievability"].as_f64().unwrap();
    assert!(
        (0.9..=1.0).contains(&r),
        "recall chance on the review day: {r}"
    );
    let st = srs::state(&db(d), id.as_i64().unwrap()).unwrap().unwrap();
    let mut s = None;
    for (i, ok) in [true, true, true, true, false].iter().enumerate() {
        s = Some(srs::review(s, *ok, day - 100 + i as i64 * 10, 0.9));
    }
    assert!(st.stability > 0.0 && st.difficulty >= 1.0 && st.difficulty <= 10.0);
    assert!(s.unwrap().stability > 0.0);
    assert!(fails(d, "settings_set", json!({ "scheduler": "sm2" })).contains("unknown scheduler"));
    assert!(fails(d, "settings_set", json!({ "retention": 0.99 })).contains("between 0.7 and 0.97"));
    call(
        d,
        "settings_set",
        json!({ "scheduler": "leitner", "retention": 0.85, "repeat_target": 3 }),
    );
    let s = call(d, "settings_get", json!({}));
    assert_eq!(
        (s["scheduler"].clone(), s["repeat_target"].clone()),
        (json!("leitner"), json!(3))
    );
    let r = call(
        d,
        "practice_answer",
        json!({ "id": id, "response": right(&q["answer"]), "today": openlearn_core::schedule::format_day(day + 1) }),
    );
    assert_eq!(
        (
            r["scheduler"].clone(),
            r["box_after"].clone(),
            r["interval"].clone()
        ),
        (json!("leitner"), json!(2), json!(2))
    );
}

#[test]
fn wrong_answers_are_repeated_until_answered_correctly_n_times() {
    let t = tempfile::tempdir().unwrap();
    let d = t.path();
    call(d, "example_load", json!({}));
    call(d, "settings_set", json!({ "repeat_target": 2 }));
    let qs = call(d, "questions", json!({}));
    let a = &qs[0];
    let b = &qs[1];
    call(
        d,
        "practice_answer",
        json!({ "id": a["id"], "response": null, "today": "2026-12-01", "ms": 4200 }),
    );
    call(
        d,
        "practice_answer",
        json!({ "id": a["id"], "response": null, "today": "2026-12-01" }),
    );
    let s = call(d, "stats", json!({ "today": "2026-12-01" }));
    let topic = s["topics"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["topic_id"] == a["topic_id"])
        .unwrap()
        .clone();
    assert_eq!(
        (
            topic["avg_ms"].clone(),
            topic["timed_answers"].clone(),
            topic["practice"].clone()
        ),
        (json!(4200), json!(1), json!(2)),
        "only timed answers count for the average time"
    );
    let e = call(
        d,
        "exam_start",
        json!({ "config": { "count": 34, "seed": 3 } }),
    );
    let posb = e["questions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|q| q["id"] == b["id"])
        .unwrap()["pos"]
        .clone();
    let r = call(
        d,
        "exam_submit",
        json!({ "id": e["id"], "today": "2026-12-02" }),
    );
    assert_eq!(
        r["items"][posb.as_u64().unwrap() as usize]["correct"],
        false
    );
    let q = call(
        d,
        "practice_queue",
        json!({ "mode": "mistakes", "today": "2026-12-03" }),
    );
    assert_eq!(
        q["mistakes_total"], 34,
        "the exam made every question a mistake"
    );
    let ids: Vec<Value> = q["questions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x["id"].clone())
        .collect();
    assert_eq!(
        ids[0], a["id"],
        "the question answered wrongly most often comes first"
    );
    let card_before: (i64, i64) = db(d)
        .query_row(
            "SELECT box, due FROM cards WHERE question_id = ?1",
            [a["id"].as_i64().unwrap()],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    let r1 = call(
        d,
        "practice_answer",
        json!({ "id": a["id"], "response": right(&a["answer"]), "today": "2026-12-03", "mode": "mistakes" }),
    );
    assert_eq!(
        (
            r1["mistake"]["streak"].clone(),
            r1["mistake"]["cleared"].clone(),
            r1["scheduled"].clone()
        ),
        (json!(1), json!(false), json!(false))
    );
    let card_after: (i64, i64) = db(d)
        .query_row(
            "SELECT box, due FROM cards WHERE question_id = ?1",
            [a["id"].as_i64().unwrap()],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(
        card_before, card_after,
        "repetition of mistakes does not change the schedule"
    );
    let r2 = call(
        d,
        "practice_answer",
        json!({ "id": a["id"], "response": right(&a["answer"]), "today": "2026-12-03", "mode": "mistakes" }),
    );
    assert_eq!(r2["mistake"]["cleared"], true);
    let q = call(
        d,
        "practice_queue",
        json!({ "mode": "mistakes", "today": "2026-12-03" }),
    );
    assert_eq!(q["mistakes_total"], 33);
    call(
        d,
        "practice_answer",
        json!({ "id": a["id"], "response": null, "today": "2026-12-04", "mode": "mistakes" }),
    );
    assert_eq!(
        call(d, "practice_queue", json!({ "mode": "mistakes" }))["mistakes_total"],
        34,
        "a new mistake reopens it"
    );
    let s = call(d, "stats", json!({ "today": "2026-12-04" }));
    let topic = s["topics"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["topic_id"] == a["topic_id"])
        .unwrap()
        .clone();
    assert!(topic["mistakes"].as_i64().unwrap() >= 1);
    let weeks = s["weeks"].as_array().unwrap();
    assert_eq!(weeks.len(), 12);
    assert_eq!(weeks[11]["start"], "2026-11-30");
    assert_eq!(weeks[11]["answers"], 2 + 34 + 3);
    assert!(fails(
        d,
        "practice_answer",
        json!({ "id": a["id"], "response": null, "mode": "cram" })
    )
    .contains("unknown practice mode"));
}

#[test]
fn exams_from_chosen_topics_with_score_factors() {
    let t = tempfile::tempdir().unwrap();
    let d = t.path();
    call(d, "example_load", json!({}));
    let tree = call(d, "tree", json!({}));
    let topics: Vec<Value> = tree
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|s| s["topics"].as_array().unwrap().clone())
        .collect();
    let (a, b) = (&topics[0], &topics[1]);
    let only = json!([a["id"], b["id"]]);
    let plan = call(
        d,
        "exam_plan",
        json!({ "config": { "count": 25, "topic_ids": only } }),
    );
    assert_eq!(plan["topics"].as_array().unwrap().len(), 2);
    let avail = a["questions"].as_i64().unwrap() + b["questions"].as_i64().unwrap();
    assert_eq!(plan["drawn"].as_i64().unwrap(), avail.min(25));
    assert!(
        fails(d, "exam_start", json!({ "config": { "topic_ids": [] } }))
            .contains("at least one topic")
    );
    call(
        d,
        "topic_save",
        json!({ "id": a["id"], "subject_id": a["subject_id"], "name": a["name"], "weight": 1, "factor": 2 }),
    );
    assert!(fails(d, "topic_save", json!({ "id": a["id"], "subject_id": a["subject_id"], "name": a["name"], "weight": 1, "factor": 0 })).contains("score factor"));
    let e = call(
        d,
        "exam_start",
        json!({ "config": { "count": 50, "topic_ids": only, "factors": { b["id"].to_string(): 0.5 } } }),
    );
    let qs = e["questions"].as_array().unwrap();
    assert!(qs
        .iter()
        .all(|q| q["topic_id"] == a["id"] || q["topic_id"] == b["id"]));
    assert_eq!(qs.len() as i64, avail);
    let all = call(d, "questions", json!({}));
    let mut want = (0.0, 0.0);
    let mut responses = serde_json::Map::new();
    for q in qs {
        let f = all
            .as_array()
            .unwrap()
            .iter()
            .find(|x| x["id"] == q["id"])
            .unwrap();
        let factor = if q["topic_id"] == a["id"] { 2.0 } else { 0.5 };
        assert_eq!(q["factor"], factor);
        let p = f["points"].as_f64().unwrap() * factor;
        want.1 += p;
        if q["topic_id"] == a["id"] {
            want.0 += p;
            responses.insert(q["pos"].to_string(), right(&f["answer"]));
        }
    }
    let r = call(
        d,
        "exam_submit",
        json!({ "id": e["id"], "responses": responses }),
    );
    assert_eq!(
        (r["points"].as_f64().unwrap(), r["max"].as_f64().unwrap()),
        want
    );
    assert_eq!(
        r["grade"].as_f64().unwrap(),
        swiss(want.0, want.1, 0.5).unwrap().grade
    );
    assert_eq!(r["weighted"], true);
}
