#![cfg(feature = "fault-injection")]
mod support;

use openlearn_core::grade::swiss;
use serde_json::{json, Value};
use std::path::Path;
use support::{correct, wrong, Backend};

struct Setup {
    id: i64,
    answers: Vec<Value>,
    points: Vec<f64>,
}

fn setup(d: &Path) -> Setup {
    let mut b = Backend::start(d, &[]);
    b.call("example_load", json!({}));
    let all = b.call("questions", json!({}));
    let e = b.call(
        "exam_start",
        json!({ "config": { "count": 4, "seed": 21 } }),
    );
    let id = e["id"].as_i64().unwrap();
    let mut answers = vec![];
    let mut points = vec![];
    for q in e["questions"].as_array().unwrap() {
        let f = all
            .as_array()
            .unwrap()
            .iter()
            .find(|x| x["id"] == q["id"])
            .unwrap();
        answers.push(f["answer"].clone());
        points.push(f["points"].as_f64().unwrap());
    }
    b.call(
        "exam_answer",
        json!({ "id": id, "pos": 0, "response": correct(&answers[0]) }),
    );
    b.call(
        "exam_answer",
        json!({ "id": id, "pos": 1, "response": wrong(&answers[1]) }),
    );
    b.close();
    Setup {
        id,
        answers,
        points,
    }
}

fn crash_at(d: &Path, point: &str, cmd: &str, args: Value) {
    let mut b = Backend::start(d, &[("OPENLEARN_FAULT", point)]);
    b.send(cmd, args);
    b.wait_stderr(&format!("OPENLEARN_FAULT reached {point}"));
    assert!(b.no_reply_yet(), "the caller never got a confirmation");
    b.kill();
}

#[test]
fn kill_before_the_answer_commit_keeps_the_previous_answer() {
    let t = tempfile::tempdir().unwrap();
    let s = setup(t.path());
    crash_at(
        t.path(),
        "exam_answer_before_commit",
        "exam_answer",
        json!({ "id": s.id, "pos": 0, "response": wrong(&s.answers[0]) }),
    );
    let mut b = Backend::start(t.path(), &[]);
    let r = b.call("exam_resume", json!({ "id": s.id }));
    assert_eq!(r["responses"]["0"], correct(&s.answers[0]));
    assert_eq!(r["responses"]["1"], wrong(&s.answers[1]));
    let res = b.call("exam_submit", json!({ "id": s.id }));
    let max: f64 = s.points.iter().sum();
    assert_eq!(res["points"].as_f64().unwrap(), s.points[0]);
    assert_eq!(
        res["grade"].as_f64().unwrap(),
        swiss(s.points[0], max, 0.5).unwrap().grade
    );
    b.close();
}

#[test]
fn kill_between_answer_commit_and_reply_keeps_the_new_answer() {
    let t = tempfile::tempdir().unwrap();
    let s = setup(t.path());
    crash_at(
        t.path(),
        "exam_answer_committed",
        "exam_answer",
        json!({ "id": s.id, "pos": 2, "response": correct(&s.answers[2]) }),
    );
    let mut b = Backend::start(t.path(), &[]);
    let r = b.call("exam_resume", json!({ "id": s.id }));
    assert_eq!(r["responses"]["0"], correct(&s.answers[0]));
    assert_eq!(r["responses"]["1"], wrong(&s.answers[1]));
    assert_eq!(r["responses"]["2"], correct(&s.answers[2]));
    let res = b.call("exam_submit", json!({ "id": s.id }));
    assert_eq!(res["points"].as_f64().unwrap(), s.points[0] + s.points[2]);
    b.close();
}

#[test]
fn kill_during_submit_leaves_the_exam_in_progress_with_its_answers() {
    let t = tempfile::tempdir().unwrap();
    let s = setup(t.path());
    crash_at(
        t.path(),
        "exam_submit_before_commit",
        "exam_submit",
        json!({ "id": s.id }),
    );
    let mut b = Backend::start(t.path(), &[]);
    let open = b.call("exams_unfinished", json!({}));
    assert_eq!(open[0]["id"], s.id);
    assert_eq!(open[0]["answered"], 2);
    let r = b.call("exam_resume", json!({ "id": s.id }));
    assert_eq!(r["state"], "in_progress");
    assert_eq!(r["responses"]["0"], correct(&s.answers[0]));
    let res = b.call("exam_submit", json!({ "id": s.id }));
    assert_eq!(res["state"], "submitted");
    assert_eq!(res["points"].as_f64().unwrap(), s.points[0]);
    assert!(res.get("already_submitted").is_none());
    b.close();
}

#[test]
fn kill_after_the_submit_commit_returns_the_stored_result_on_the_next_submit() {
    let t = tempfile::tempdir().unwrap();
    let s = setup(t.path());
    crash_at(
        t.path(),
        "exam_submit_committed",
        "exam_submit",
        json!({ "id": s.id }),
    );
    let mut b = Backend::start(t.path(), &[]);
    assert_eq!(b.call("exams_unfinished", json!({})), json!([]));
    let res = b.call("exam_submit", json!({ "id": s.id }));
    assert_eq!(res["already_submitted"], true);
    assert_eq!(res["points"].as_f64().unwrap(), s.points[0]);
    let max: f64 = s.points.iter().sum();
    assert_eq!(
        res["grade"].as_f64().unwrap(),
        swiss(s.points[0], max, 0.5).unwrap().grade
    );
    let h = b.call("exams", json!({}));
    assert_eq!(h.as_array().unwrap().len(), 1, "no second exam record");
    b.close();
}
