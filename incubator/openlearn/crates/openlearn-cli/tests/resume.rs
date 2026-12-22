mod support;

use openlearn_core::grade::swiss;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use support::{correct, wrong, Backend};

fn full(b: &mut Backend) -> BTreeMap<i64, Value> {
    b.call("questions", json!({}))
        .as_array()
        .unwrap()
        .iter()
        .map(|q| (q["id"].as_i64().unwrap(), q.clone()))
        .collect()
}

#[test]
fn answers_survive_a_killed_backend_and_the_resumed_exam_scores_correctly() {
    let t = tempfile::tempdir().unwrap();
    let d = t.path();
    let mut b = Backend::start(d, &[]);
    b.call("example_load", json!({}));
    let all = full(&mut b);
    let e = b.call(
        "exam_start",
        json!({ "config": { "count": 8, "seed": 99, "time_limit_min": 30, "step": 0.25 } }),
    );
    let id = e["id"].as_i64().unwrap();
    let order: Vec<Value> = e["questions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|q| q["id"].clone())
        .collect();
    assert_eq!(order.len(), 8);
    let mut sent: BTreeMap<i64, Value> = BTreeMap::new();
    for pos in 0..5i64 {
        let q = &all[&order[pos as usize].as_i64().unwrap()];
        let r = if pos % 2 == 0 {
            correct(&q["answer"])
        } else {
            wrong(&q["answer"])
        };
        let s = b.call(
            "exam_answer",
            json!({ "id": id, "pos": pos, "response": r, "view": pos }),
        );
        assert_eq!(s["saved"], true);
        assert_eq!(s["answered"], pos + 1);
        sent.insert(pos, r);
    }
    let q1 = &all[&order[1].as_i64().unwrap()];
    let fixed = correct(&q1["answer"]);
    let s = b.call(
        "exam_answer",
        json!({ "id": id, "pos": 1, "response": fixed }),
    );
    assert_eq!(s["answered"], 5, "changing an answer does not add one");
    sent.insert(1, fixed);
    b.kill();

    let mut b = Backend::start(d, &[]);
    let open = b.call("exams_unfinished", json!({}));
    assert_eq!(open.as_array().unwrap().len(), 1);
    assert_eq!(open[0]["id"], id);
    assert_eq!(open[0]["answered"], 5);
    let r = b.call("exam_resume", json!({ "id": id }));
    assert_eq!(r["state"], "in_progress");
    let again: Vec<Value> = r["questions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|q| q["id"].clone())
        .collect();
    assert_eq!(again, order, "the drawn questions and their order are kept");
    assert_eq!(r["questions"], e["questions"], "the choice order is kept");
    assert!(e["questions"]
        .as_array()
        .unwrap()
        .iter()
        .any(|q| q["order"].is_array()));
    for (pos, v) in &sent {
        assert_eq!(
            &r["responses"][pos.to_string()],
            v,
            "answer at position {pos}"
        );
    }
    assert_eq!(r["responses"].as_object().unwrap().len(), 5);
    assert!(r["remaining_ms"].as_i64().unwrap() <= 30 * 60 * 1000);

    let q6 = &all[&order[6].as_i64().unwrap()];
    b.call(
        "exam_answer",
        json!({ "id": id, "pos": 6, "response": correct(&q6["answer"]) }),
    );
    let res = b.call("exam_submit", json!({ "id": id }));
    assert_eq!(res["state"], "submitted");
    let (mut want, mut max) = (0.0, 0.0);
    for (pos, qid) in order.iter().enumerate() {
        let p = all[&qid.as_i64().unwrap()]["points"].as_f64().unwrap();
        max += p;
        if [0usize, 1, 2, 4, 6].contains(&pos) {
            want += p;
        }
    }
    assert_eq!(res["points"].as_f64().unwrap(), want);
    assert_eq!(res["max"].as_f64().unwrap(), max);
    assert_eq!(
        res["grade"].as_f64().unwrap(),
        swiss(want, max, 0.25).unwrap().grade
    );
    let items = res["items"].as_array().unwrap();
    for (pos, v) in &sent {
        assert_eq!(&items[*pos as usize]["response"], v);
    }
    assert_eq!(items[3]["correct"], false);
    assert_eq!(items[7]["answered"], false);
    let second = b.call("exam_submit", json!({ "id": id }));
    assert_eq!(second["already_submitted"], true);
    assert_eq!(second["grade"], res["grade"]);
    assert!(b
        .fails(
            "exam_answer",
            json!({ "id": id, "pos": 7, "response": true })
        )
        .contains("already submitted"));
    assert_eq!(b.call("exams_unfinished", json!({})), json!([]));
    b.close();
}

#[test]
fn an_answer_sent_just_before_a_kill_is_either_stored_whole_or_not_at_all() {
    let t = tempfile::tempdir().unwrap();
    let d = t.path();
    let mut b = Backend::start(d, &[]);
    b.call("example_load", json!({}));
    let all = full(&mut b);
    let e = b.call("exam_start", json!({ "config": { "count": 4, "seed": 5 } }));
    let id = e["id"].as_i64().unwrap();
    let q0 = &all[&e["questions"][0]["id"].as_i64().unwrap()];
    let first = correct(&q0["answer"]);
    b.call(
        "exam_answer",
        json!({ "id": id, "pos": 0, "response": first }),
    );
    let second = wrong(&q0["answer"]);
    b.send(
        "exam_answer",
        json!({ "id": id, "pos": 0, "response": second }),
    );
    b.kill();
    let mut b = Backend::start(d, &[]);
    let r = b.call("exam_resume", json!({ "id": id }));
    let got = &r["responses"]["0"];
    assert!(got == &first || got == &second, "{got}");
    assert_eq!(r["state"], "in_progress");
    b.close();
}

#[test]
fn an_abandoned_exam_cannot_be_submitted_and_is_not_listed_as_unfinished() {
    let t = tempfile::tempdir().unwrap();
    let d = t.path();
    let mut b = Backend::start(d, &[]);
    b.call("example_load", json!({}));
    let e = b.call("exam_start", json!({ "config": { "count": 3, "seed": 1 } }));
    let id = e["id"].as_i64().unwrap();
    b.call(
        "exam_answer",
        json!({ "id": id, "pos": 0, "response": null }),
    );
    let a = b.call("exam_abandon", json!({ "id": id }));
    assert_eq!(a["state"], "abandoned");
    assert_eq!(
        b.call("exam_abandon", json!({ "id": id }))["state"],
        "abandoned"
    );
    assert_eq!(
        b.fails("exam_submit", json!({ "id": id })),
        "this exam was abandoned"
    );
    assert_eq!(b.call("exams_unfinished", json!({})), json!([]));
    let h = b.call("exams", json!({}));
    assert_eq!(h[0]["state"], "abandoned");
    let s = b.call("stats", json!({}));
    assert_eq!(s["exams"], 0);
    b.close();
}
