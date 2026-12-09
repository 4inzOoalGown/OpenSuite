use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};

fn run(data: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_opensearch"))
        .arg("--data")
        .arg(data)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

fn ok(o: &Output) -> String {
    assert!(
        o.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&o.stderr)
    );
    String::from_utf8_lossy(&o.stdout).into_owned()
}

#[test]
fn add_index_search_through_the_binary() {
    let t = tempfile::tempdir().unwrap();
    let tree = t.path().join("tree");
    std::fs::create_dir_all(tree.join("a/b")).unwrap();
    std::fs::write(tree.join("a/b/Budget 2027.xlsx"), b"1234").unwrap();
    std::fs::write(tree.join("a/readme.md"), b"x").unwrap();
    let data = t.path().join("data");
    ok(&run(&data, &["roots", "add", tree.to_str().unwrap()]));
    let out = ok(&run(&data, &["index"]));
    assert!(out.contains("4 entries, +4 ~0 -0, 0 errors"), "{out}");
    let out = ok(&run(&data, &["search", "budget"]));
    assert!(out.trim().ends_with("Budget 2027.xlsx"), "{out}");
    let js: serde_json::Value = serde_json::from_str(&ok(&run(
        &data,
        &[
            "search", "--ext", "xlsx,md", "--sort", "size", "--desc", "--json",
        ],
    )))
    .unwrap();
    assert_eq!(js["total"], 2);
    assert_eq!(js["hits"][0]["name"], "Budget 2027.xlsx");
    ok(&run(&data, &["exclude", "add", "*.md"]));
    let js: serde_json::Value =
        serde_json::from_str(&ok(&run(&data, &["search", "--json"]))).unwrap();
    assert_eq!(js["total"], 3);
    let o = run(&data, &["roots", "add", tree.join("a").to_str().unwrap()]);
    assert!(!o.status.success());
    assert!(String::from_utf8_lossy(&o.stderr).contains("overlaps"));
}

#[test]
fn ipc_runs_the_shared_service_and_cancels_on_stdin() {
    let t = tempfile::tempdir().unwrap();
    let tree = t.path().join("tree");
    for d in 0..40 {
        let dir = tree.join(format!("d{d}"));
        std::fs::create_dir_all(&dir).unwrap();
        for f in 0..250 {
            std::fs::write(dir.join(format!("f{f}.txt")), b"").unwrap();
        }
    }
    let data = t.path().join("data");
    let arg = serde_json::json!({"path": tree}).to_string();
    let st: serde_json::Value =
        serde_json::from_str(&ok(&run(&data, &["ipc", "add_root", &arg]))).unwrap();
    assert_eq!(st["ok"]["roots"][0]["files"], 0);

    let mut c = Command::new(env!("CARGO_BIN_EXE_opensearch"))
        .arg("--data")
        .arg(&data)
        .args(["ipc", "index"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    c.stdin.as_mut().unwrap().write_all(b"cancel\n").unwrap();
    let o = c.wait_with_output().unwrap();
    let r: serde_json::Value = serde_json::from_str(&ok(&o)).unwrap();
    assert_eq!(r["ok"][0]["cancelled"], true, "{r}");
    assert!(r["ok"][0]["seen"].as_u64().unwrap() < 10040);

    let r: serde_json::Value = serde_json::from_str(&ok(&run(&data, &["ipc", "index"]))).unwrap();
    assert_eq!(r["ok"][0]["cancelled"], false);
    assert_eq!(r["ok"][0]["seen"], 10040);
    let q = serde_json::json!({"query": {"text": "f249", "limit": 5}}).to_string();
    let r: serde_json::Value =
        serde_json::from_str(&ok(&run(&data, &["ipc", "search", &q]))).unwrap();
    assert_eq!(r["ok"]["total"], 40);
    assert_eq!(r["ok"]["hits"].as_array().unwrap().len(), 5);
    let r: serde_json::Value =
        serde_json::from_str(&ok(&run(&data, &["ipc", "remove_root", "{\"id\": 99}"]))).unwrap();
    assert!(r["err"].as_str().unwrap().contains("not found"));
}
