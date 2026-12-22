use openlearn_core::grade::swiss;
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

const LETTERS: [&str; 6] = ["alpha", "beta", "gamma", "delta", "epsilon", "zeta"];

struct Bank {
    dir: tempfile::TempDir,
    topic: Value,
}

impl Bank {
    fn new() -> Bank {
        let dir = tempfile::tempdir().unwrap();
        let s = call(dir.path(), "subject_save", json!({ "name": "S" }));
        let topic = call(
            dir.path(),
            "topic_save",
            json!({ "subject_id": s, "name": "T" }),
        );
        Bank { dir, topic }
    }

    fn d(&self) -> &Path {
        self.dir.path()
    }

    fn add(&self, prompt: &str, answer: Value, more: Value) -> Value {
        let mut q = json!({ "topic_id": self.topic, "prompt": prompt, "answer": answer });
        for (k, v) in more.as_object().unwrap() {
            q[k] = v.clone();
        }
        call(self.d(), "question_save", json!({ "question": q }))
    }

    fn standard(&self) {
        self.add(
            "single",
            json!({ "type": "single", "choices": LETTERS, "correct": 4 }),
            json!({}),
        );
        self.add(
            "multiple",
            json!({ "type": "multiple", "choices": LETTERS, "correct": [0, 3, 5] }),
            json!({ "points": 2 }),
        );
        self.add(
            "fixed",
            json!({ "type": "multiple", "choices": ["one", "two", "all of the above"], "correct": [0, 1, 2] }),
            json!({ "keep_order": true }),
        );
        self.add(
            "truth",
            json!({ "type": "true_false", "correct": true }),
            json!({ "keep_order": true }),
        );
    }
}

fn by<'a>(list: &'a Value, prompt: &str) -> &'a Value {
    list.as_array()
        .unwrap()
        .iter()
        .find(|q| q["prompt"] == prompt)
        .unwrap()
}

fn order(q: &Value) -> Vec<usize> {
    serde_json::from_value(q["order"].clone()).unwrap()
}

fn texts(q: &Value, idx: &[usize]) -> String {
    idx.iter()
        .map(|i| q["answer"]["choices"][*i].as_str().unwrap())
        .collect::<Vec<_>>()
        .join("; ")
}

#[test]
fn the_exam_order_is_fixed_at_the_start_and_answers_keep_the_choice_identity() {
    let b = Bank::new();
    let d = b.d();
    b.standard();
    let cfg = json!({ "config": { "count": 4, "seed": 3 } });
    let e = call(d, "exam_start", cfg.clone());
    let id = e["id"].clone();
    assert_eq!(e["config"]["shuffle"], true);
    let qs = &e["questions"];
    for p in ["single", "multiple"] {
        let o = order(by(qs, p));
        assert_ne!(o, (0..6).collect::<Vec<_>>(), "seed 3 changes the order");
        assert_eq!(o.iter().collect::<BTreeSet<_>>().len(), 6);
        assert_eq!(by(qs, p)["answer"]["choices"], json!(LETTERS));
    }
    assert!(by(qs, "fixed")["order"].is_null());
    assert!(by(qs, "truth")["order"].is_null());
    let same = call(d, "exam_start", cfg);
    assert_eq!(&same["questions"], qs, "same seed, same order");
    let orders: BTreeSet<Vec<usize>> = (0..12)
        .map(|s| {
            let x = call(
                d,
                "exam_start",
                json!({ "config": { "count": 4, "seed": s } }),
            );
            order(by(&x["questions"], "multiple"))
        })
        .collect();
    assert!(orders.len() > 6);

    let pos = |p: &str| by(qs, p)["pos"].clone();
    call(
        d,
        "exam_answer",
        json!({ "id": id, "pos": pos("single"), "response": 4 }),
    );
    call(
        d,
        "exam_answer",
        json!({ "id": id, "pos": pos("multiple"), "response": [0, 3, 5] }),
    );
    call(d, "settings_set", json!({ "shuffle_choices": false }));
    let m = by(&call(d, "questions", json!({})), "multiple").clone();
    call(
        d,
        "question_save",
        json!({ "question": { "id": m["id"], "topic_id": b.topic, "prompt": "multiple", "answer": { "type": "multiple", "choices": ["x", "y"], "correct": [1] }, "keep_order": true } }),
    );
    let r = call(d, "exam_resume", json!({ "id": id }));
    assert_eq!(&r["questions"], qs, "resuming keeps the order");
    assert_eq!(
        r["responses"][pos("multiple").to_string()],
        json!([0, 3, 5])
    );
    let res = call(d, "exam_submit", json!({ "id": id }));
    let items = &res["items"];
    for p in ["single", "multiple"] {
        let it = by(items, p);
        assert_eq!(it["correct"], true, "{p}");
        assert_eq!(it["order"], by(qs, p)["order"]);
    }
    let it = by(items, "multiple");
    assert_eq!(it["response"], json!([0, 3, 5]));
    assert_eq!(it["correct_choices"], json!([0, 3, 5]));
    let seen: Vec<usize> = order(it)
        .into_iter()
        .filter(|i| [0, 3, 5].contains(i))
        .collect();
    assert_eq!(it["correct_display"], texts(it, &seen));
    assert_eq!(it["response_display"], texts(it, &seen));
    assert_eq!(by(items, "single")["response_display"], "epsilon");
    assert_eq!(
        call(d, "exam_get", json!({ "id": id }))["items"],
        *items,
        "the history shows the same order"
    );
}

#[test]
fn shuffling_can_be_switched_off_for_everything_or_for_one_exam() {
    let b = Bank::new();
    let d = b.d();
    b.standard();
    let none = |v: &Value| v.as_array().unwrap().iter().all(|q| q["order"].is_null());
    let e = call(
        d,
        "exam_start",
        json!({ "config": { "count": 4, "shuffle": false } }),
    );
    assert!(none(&e["questions"]));
    assert_eq!(call(d, "settings_get", json!({}))["shuffle_choices"], true);
    assert!(fails(d, "settings_set", json!({ "shuffle_choices": "no" })).contains("true or false"));
    let s = call(d, "settings_set", json!({ "shuffle_choices": false }));
    assert_eq!(s["shuffle_choices"], false);
    let e = call(d, "exam_start", json!({ "config": { "count": 4 } }));
    assert!(none(&e["questions"]));
    assert_eq!(e["config"]["shuffle"], false);
    assert!(none(&call(d, "practice_queue", json!({}))["questions"]));
    call(d, "settings_set", json!({ "shuffle_choices": true }));
    assert!(!none(&call(d, "practice_queue", json!({}))["questions"]));
}

#[test]
fn practice_shuffles_every_showing_and_checks_the_original_choice() {
    let b = Bank::new();
    let d = b.d();
    b.standard();
    let mut seen = BTreeSet::new();
    let mut id = Value::Null;
    for _ in 0..12 {
        let q = call(d, "practice_queue", json!({ "today": "2026-12-15" }));
        let m = by(&q["questions"], "single");
        id = m["id"].clone();
        seen.insert(order(m));
        assert!(by(&q["questions"], "fixed")["order"].is_null());
        assert!(by(&q["questions"], "truth")["order"].is_null());
    }
    assert!(seen.len() > 6);
    let r = call(
        d,
        "practice_answer",
        json!({ "id": id, "response": 4, "today": "2026-12-15" }),
    );
    assert_eq!(r["correct"], true);
    let r = call(
        d,
        "practice_answer",
        json!({ "id": id, "response": 0, "today": "2026-12-15" }),
    );
    assert_eq!(r["correct"], false);
    let q = call(
        d,
        "practice_queue",
        json!({ "mode": "mistakes", "today": "2026-12-15" }),
    );
    assert_eq!(order(&q["questions"][0]).len(), 6);
}

#[test]
fn partial_points_are_an_exam_option_and_stay_out_of_accuracy_and_mistakes() {
    let b = Bank::new();
    let d = b.d();
    for i in 0..6 {
        b.add(
            &format!("m{i}"),
            json!({ "type": "multiple", "choices": ["a", "b", "c", "d", "e"], "correct": [0, 1, 2] }),
            json!({}),
        );
    }
    b.add(
        "one",
        json!({ "type": "single", "choices": ["a", "b"], "correct": 0 }),
        json!({}),
    );
    let answers = [
        ("m0", json!([0, 1, 2]), 1.0),
        ("m1", json!([0, 1]), 0.67),
        ("m2", json!([2]), 0.33),
        ("m3", json!([0, 1, 4]), 0.33),
        ("m4", json!([0, 3]), 0.0),
        ("m5", json!([]), 0.0),
        ("one", json!(1), 0.0),
    ];
    let run = |config: Value| {
        let e = call(d, "exam_start", json!({ "config": config }));
        for (p, r, _) in &answers {
            let pos = by(&e["questions"], p)["pos"].clone();
            call(
                d,
                "exam_answer",
                json!({ "id": e["id"], "pos": pos, "response": r }),
            );
        }
        assert_eq!(
            call(d, "exam_resume", json!({ "id": e["id"] }))["partial"],
            e["partial"]
        );
        (
            e.clone(),
            call(
                d,
                "exam_submit",
                json!({ "id": e["id"], "today": "2026-12-15" }),
            ),
        )
    };

    let (e, r) = run(json!({ "count": 7 }));
    assert_eq!(
        (&e["partial"], &r["partial"]),
        (&json!(false), &json!(false))
    );
    assert_eq!((&r["points"], &r["max"]), (&json!(1.0), &json!(7.0)));

    let topic = b.topic.to_string();
    let (e, r) = run(json!({ "count": 7, "partial": true, "step": 0.1 }));
    assert_eq!((&e["partial"], &r["partial"]), (&json!(true), &json!(true)));
    for (p, _, want) in &answers {
        let it = by(&r["items"], p);
        assert_eq!(it["awarded"], *want, "{p}");
        assert_eq!(it["correct"], *want == 1.0, "{p}");
    }
    let points = r["points"].as_f64().unwrap();
    assert!((points - 2.33).abs() < 1e-9);
    assert_eq!(
        r["grade"].as_f64().unwrap(),
        swiss(2.33, 7.0, 0.1).unwrap().grade
    );
    assert_eq!(r["topics"][0]["correct"], 1);
    let list = call(d, "exams", json!({}));
    assert_eq!(
        (&list[0]["partial"], &list[1]["partial"]),
        (&json!(true), &json!(false))
    );

    let (_, r) = run(json!({ "count": 7, "partial": true, "factors": { topic: 2.5 } }));
    assert_eq!(by(&r["items"], "m0")["awarded"], 2.5);
    assert_eq!(by(&r["items"], "m1")["awarded"], 1.67);
    assert_eq!(by(&r["items"], "m2")["awarded"], 0.83);
    assert_eq!(r["max"], 17.5);
    assert_eq!(r["weighted"], true);

    let s = call(d, "stats", json!({ "today": "2026-12-15" }));
    assert_eq!(s["topics"][0]["exam"], 21);
    assert_eq!(s["topics"][0]["exam_rate"], json!(3.0 / 21.0));
    let q = call(d, "practice_queue", json!({ "mode": "mistakes" }));
    assert_eq!(q["mistakes_total"], 6);
    assert!(q["questions"]
        .as_array()
        .unwrap()
        .iter()
        .all(|x| x["prompt"] != "m0" && x["mistake"]["wrong"] == 3));
}

#[test]
fn keep_order_survives_export_and_import_and_older_files_still_import() {
    let b = Bank::new();
    let d = b.d();
    b.standard();
    let orig = call(d, "questions", json!({}));
    assert_eq!(by(&orig, "fixed")["keep_order"], true);
    assert_eq!(by(&orig, "multiple")["keep_order"], false);
    assert_eq!(by(&orig, "truth")["keep_order"], false);
    for format in ["json", "csv"] {
        let out = call(d, "export", json!({ "format": format }));
        let t = tempfile::tempdir().unwrap();
        let p = call(
            t.path(),
            "import_preview",
            json!({ "format": format, "content": out["content"] }),
        );
        assert!(p["rows"]
            .as_array()
            .unwrap()
            .iter()
            .all(|r| r["warnings"] == json!([])));
        call(
            t.path(),
            "import_commit",
            json!({ "format": format, "content": out["content"] }),
        );
        let back = call(t.path(), "questions", json!({}));
        for q in orig.as_array().unwrap() {
            let p = q["prompt"].as_str().unwrap();
            assert_eq!(by(&back, p)["keep_order"], q["keep_order"], "{format} {p}");
            assert_eq!(by(&back, p)["answer"], q["answer"], "{format} {p}");
        }
    }
    let csv = "subject,topic,type,prompt,choices,correct\nS,T,single,old csv,a|b,1\n";
    call(
        d,
        "import_commit",
        json!({ "format": "csv", "content": csv }),
    );
    let item = |prompt: &str, keep: Value| json!({ "subject": "S", "topic": "T", "type": "single", "prompt": prompt, "choices": ["a", "b"], "correct": 1, "keep_order": keep });
    let mut old = item("old json", Value::Null);
    old.as_object_mut().unwrap().remove("keep_order");
    let content = json!([old, item("yes", json!(true)), item("text", json!("TRUE"))]).to_string();
    call(
        d,
        "import_commit",
        json!({ "format": "json", "content": content }),
    );
    let qs = call(d, "questions", json!({}));
    for (p, want) in [
        ("old csv", false),
        ("old json", false),
        ("yes", true),
        ("text", true),
    ] {
        assert_eq!(by(&qs, p)["keep_order"], want, "{p}");
    }
    let content = json!([item("bad", json!("perhaps")), item("list", json!([1]))]).to_string();
    let p = call(
        d,
        "import_preview",
        json!({ "format": "json", "content": content }),
    );
    assert_eq!(
        p["rows"][0]["errors"][0],
        "keep_order must be true or false, got \"perhaps\""
    );
    assert_eq!(p["invalid"], 2);
}
