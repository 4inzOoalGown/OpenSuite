use serde_json::Value;
use std::path::Path;
use std::process::{Command, Output};

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_openindex")
}

fn run(data: &Path, args: &[&str]) -> Output {
    Command::new(bin())
        .arg("--data")
        .arg(data)
        .args(args)
        .output()
        .unwrap()
}

fn ok(data: &Path, args: &[&str]) -> String {
    let o = run(data, args);
    assert!(
        o.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&o.stderr)
    );
    String::from_utf8(o.stdout).unwrap().replace("\r\n", "\n")
}

fn put(p: &Path, s: &str) {
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, s).unwrap();
}

#[test]
fn add_index_search_ask_and_problems() {
    let d = tempfile::tempdir().unwrap();
    let docs = d.path().join("docs");
    put(
        &docs.join("plan.md"),
        "# Plan\n\nThe roof repair is scheduled for March.\n",
    );
    put(&docs.join("old.xls"), "legacy");
    let data = d.path().join("data");
    assert!(ok(&data, &["add", docs.to_str().unwrap()]).contains("added folder 1"));
    let out = ok(&data, &["index"]);
    assert!(out.contains("finished: 1 added"), "{out}");
    let out = ok(&data, &["search", "roof repairs", "--mode", "keyword"]);
    assert!(
        out.contains("plan.md") && out.contains("[roof] [repair]") && out.contains("line 1"),
        "{out}"
    );
    let out = ok(&data, &["ask", "When is the roof repaired?"]);
    assert!(
        out.contains("not generated")
            && out.contains("scheduled for March. [1]")
            && out.contains("[1] "),
        "{out}"
    );
    let out = ok(&data, &["problems"]);
    assert!(
        out.contains("unsupported") && out.contains("old.xls"),
        "{out}"
    );
    let o = run(&data, &["ask", "roof?", "--generate"]);
    assert!(!o.status.success());
    assert!(String::from_utf8_lossy(&o.stderr).contains("generated answers are off"));
    let j: Value = serde_json::from_str(&ok(&data, &["search", "roof", "--json"])).unwrap();
    assert_eq!(j["results"][0]["passages"][0]["cite"]["unit"], "line");
    assert!(ok(&data, &["info"]).contains("not a neural model"));
    let out = ok(&data, &["remove", "1"]);
    assert!(out.contains("2 documents"), "{out}");
}

#[test]
fn ipc_returns_ok_or_structured_errors() {
    let d = tempfile::tempdir().unwrap();
    let v: Value = serde_json::from_str(&ok(d.path(), &["ipc", "frobnicate"])).unwrap();
    let e: Value = serde_json::from_str(v["err"].as_str().unwrap()).unwrap();
    assert_eq!(e["code"], "unknown_command");
    let v: Value = serde_json::from_str(&ok(d.path(), &["ipc", "info"])).unwrap();
    assert_eq!(v["ok"]["embedding"]["neural"], false);
    assert_eq!(v["ok"]["generation"]["enabled"], false);
}

#[test]
fn killed_indexing_is_detected_and_resumed_without_duplicates() {
    let d = tempfile::tempdir().unwrap();
    let docs = d.path().join("docs");
    for i in 0..3000 {
        put(
            &docs.join(format!("{:02}/f{i:04}.txt", i % 50)),
            &format!(
                "File {i} token{i}. {}\n",
                "alpha beta gamma delta ".repeat(60)
            ),
        );
    }
    let data = d.path().join("data");
    ok(&data, &["add", docs.to_str().unwrap()]);
    let mut child = Command::new(bin())
        .arg("--data")
        .arg(&data)
        .args(["index", "--quiet"])
        .spawn()
        .unwrap();
    let db = data.join("index.sqlite");
    let end = std::time::Instant::now() + std::time::Duration::from_secs(60);
    let mut seen = 0i64;
    while seen == 0 && std::time::Instant::now() < end {
        std::thread::sleep(std::time::Duration::from_millis(10));
        if let Ok(c) =
            rusqlite::Connection::open_with_flags(&db, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
        {
            seen = c
                .query_row("SELECT COUNT(*) FROM docs", [], |r| r.get(0))
                .unwrap_or(0);
        }
    }
    child.kill().unwrap();
    let st = child.wait().unwrap();
    assert!(!st.success(), "the run was killed before it finished");
    assert!(seen > 0 && seen < 3000, "{seen}");
    let out = ok(&data, &["status"]);
    assert!(
        out.contains("interrupted") && out.contains("resume"),
        "{out}"
    );
    let out = ok(&data, &["index"]);
    assert!(out.starts_with("finished:"), "{out}");
    let c = rusqlite::Connection::open(&db).unwrap();
    let docs_n: i64 = c
        .query_row("SELECT COUNT(*) FROM docs WHERE status='ok'", [], |r| {
            r.get(0)
        })
        .unwrap();
    let chunks: i64 = c
        .query_row("SELECT COUNT(*) FROM chunks", [], |r| r.get(0))
        .unwrap();
    let fts: i64 = c
        .query_row("SELECT COUNT(*) FROM chunks_fts", [], |r| r.get(0))
        .unwrap();
    assert_eq!(docs_n, 3000);
    assert_eq!(chunks, fts);
    let out = ok(&data, &["search", "token2999", "--mode", "keyword"]);
    assert!(out.contains("f2999.txt"), "{out}");
}

#[cfg(target_os = "linux")]
#[test]
fn no_network_sockets_without_an_endpoint() {
    if Command::new("strace").arg("-V").output().is_err() {
        eprintln!("skipped: strace is not installed");
        return;
    }
    let d = tempfile::tempdir().unwrap();
    let docs = d.path().join("docs");
    put(
        &docs.join("a.txt"),
        "Heat pump compressor service every two years.",
    );
    let data = d.path().join("data");
    let log = d.path().join("trace.log");
    let steps: &[&[&str]] = &[
        &["add", docs.to_str().unwrap()],
        &["index"],
        &["search", "compressor"],
        &["ask", "How often is the compressor serviced?"],
        &["ask", "compressor?", "--generate"],
        &["info"],
    ];
    for (i, step) in steps.iter().enumerate() {
        let l = log.with_extension(i.to_string());
        let o = Command::new("strace")
            .args(["-f", "-qq", "-e", "trace=socket,connect", "-o"])
            .arg(&l)
            .arg(bin())
            .arg("--data")
            .arg(&data)
            .args(*step)
            .output()
            .unwrap();
        if i < 4 {
            assert!(
                o.status.success(),
                "{step:?}: {}",
                String::from_utf8_lossy(&o.stderr)
            );
        }
        let t = std::fs::read_to_string(&l).unwrap();
        assert!(
            !t.contains("AF_INET"),
            "{step:?} opened an internet socket:\n{t}"
        );
    }
}
