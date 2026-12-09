use serde_json::Value;
use std::path::Path;
use std::process::{Command, Output};

fn run(data: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_openlearn"))
        .arg("--data")
        .arg(data)
        .args(args)
        .env_remove("RUST_BACKTRACE")
        .output()
        .unwrap()
}

fn text(o: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

#[test]
fn import_preview_then_commit_and_export() {
    let t = tempfile::tempdir().unwrap();
    let data = t.path().join("data");
    let csv = t.path().join("set.csv");
    std::fs::write(
        &csv,
        "subject,topic,type,prompt,choices,correct,points\nS,T,single,First?,a|b,1,1\nS,T,single,Second?,a|b,5,1\nS,T,true_false,Third?,,true,2\n",
    )
    .unwrap();
    let o = run(&data, &["import", csv.to_str().unwrap()]);
    assert_eq!(o.status.code(), Some(2), "{}", text(&o));
    let out = text(&o);
    assert!(
        out.contains("row    3  error    correct choice 5 does not exist (there are 2 choices)"),
        "{out}"
    );
    assert!(
        out.contains("3 rows: 2 valid (0 AI-generated), 1 with errors, 0 duplicates")
            && out.contains("nothing written"),
        "{out}"
    );
    let o = run(&data, &["import", csv.to_str().unwrap(), "--yes"]);
    assert!(!o.status.success());
    assert!(
        text(&o).contains("1 of 3 rows have errors; nothing was imported"),
        "{}",
        text(&o)
    );
    let o = run(&data, &["list"]);
    assert_eq!(String::from_utf8_lossy(&o.stdout), "");
    let o = run(
        &data,
        &["import", csv.to_str().unwrap(), "--yes", "--accept-partial"],
    );
    assert!(o.status.success(), "{}", text(&o));
    assert!(text(&o).contains("imported 2 questions"));
    let o = run(&data, &["list"]);
    let out = text(&o);
    assert!(
        out.contains("origin: imported (set.csv)") && !out.contains("[AI]"),
        "{out}"
    );
    let target = t.path().join("out.json");
    let o = run(
        &data,
        &[
            "export",
            "--format",
            "json",
            "--out",
            target.to_str().unwrap(),
        ],
    );
    assert!(o.status.success(), "{}", text(&o));
    let v: Value = serde_json::from_str(&std::fs::read_to_string(&target).unwrap()).unwrap();
    assert_eq!(v["format"], "openlearn-questions");
    assert_eq!(v["questions"].as_array().unwrap().len(), 2);
    let o = run(
        &data,
        &[
            "export",
            "--format",
            "csv",
            "--out",
            target.to_str().unwrap(),
        ],
    );
    assert!(!o.status.success());
    assert!(text(&o).contains("existing files are not overwritten"));
    assert_eq!(
        serde_json::from_str::<Value>(&std::fs::read_to_string(&target).unwrap()).unwrap(),
        v
    );
}

#[test]
fn example_grade_and_ipc() {
    let t = tempfile::tempdir().unwrap();
    let data = t.path();
    let o = run(data, &["example"]);
    assert!(
        text(&o).contains("loaded 34 example questions"),
        "{}",
        text(&o)
    );
    let o = run(data, &["list", "--origin", "ai"]);
    assert_eq!(
        String::from_utf8_lossy(&o.stdout).matches("[AI]").count(),
        34
    );
    assert!(text(&o).contains("origin: AI-generated (Claude Opus 5.5, 2026-12-09)"));
    let o = run(data, &["grade", "17", "25"]);
    assert_eq!(
        String::from_utf8_lossy(&o.stdout),
        "grade = 1 + 5 × 17 / 25 = 4.400 → rounded to the nearest 0.5 = 4.5\n4.0 or higher: passed\n"
    );
    let o = run(data, &["grade", "11", "20", "--step", "0.1"]);
    assert!(String::from_utf8_lossy(&o.stdout).contains("= 3.8\nbelow 4.0: not passed"));
    let o = run(
        data,
        &["ipc", "exam_start", r#"{"config":{"count":4,"seed":5}}"#],
    );
    let v: Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!(v["ok"]["count"], 4);
    let o = run(
        data,
        &[
            "ipc",
            "exam_submit",
            &format!(r#"{{"id":{},"responses":{{}}}}"#, v["ok"]["id"]),
        ],
    );
    let r: Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!(r["ok"]["grade"], 1.0);
    let o = run(data, &["ipc", "nope"]);
    let r: Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!(r["err"], "unknown command nope");
    let o = run(data, &["exams"]);
    assert!(text(&o).contains("grade 1    fail  0/"), "{}", text(&o));
    let o = run(data, &["stats"]);
    assert!(
        text(&o).contains("Example: Electrical basics / Ohm's law")
            && text(&o).contains("not enough data")
    );
}
