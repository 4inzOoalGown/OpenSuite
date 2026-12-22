use std::path::Path;
use std::process::Command;

fn run(data: &Path, args: &[&str]) -> (bool, String) {
    let o = Command::new(env!("CARGO_BIN_EXE_openasset"))
        .arg("--data")
        .arg(data)
        .args(args)
        .output()
        .unwrap();
    (
        o.status.success(),
        format!(
            "{}{}",
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        ),
    )
}

#[test]
fn add_scan_search_tag_and_ipc() {
    let d = tempfile::tempdir().unwrap();
    let lib = d.path().join("lib");
    std::fs::create_dir_all(lib.join("m")).unwrap();
    let stl = "solid t\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\nendloop\nendfacet\nendsolid t\n";
    std::fs::write(lib.join("m/tri.stl"), stl).unwrap();
    std::fs::write(lib.join("m/tri copy.stl"), stl).unwrap();
    std::fs::write(lib.join("m/broken.obj"), "v 1 2\n").unwrap();
    let data = d.path().join("data");
    let (ok, out) = run(&data, &["add", lib.to_str().unwrap()]);
    assert!(ok, "{out}");
    let (ok, out) = run(&data, &["scan"]);
    assert!(ok && out.contains("done: 3 files, 3 new"), "{out}");
    let (ok, out) = run(&data, &["search", "tri"]);
    assert!(
        ok && out.contains("tri.stl") && out.contains("1 tris") && out.contains("2 of 2 shown"),
        "{out}"
    );
    let (_, out) = run(&data, &["issues"]);
    assert!(
        out.contains("parse_error") && out.contains("broken.obj"),
        "{out}"
    );
    let (_, out) = run(&data, &["duplicates"]);
    assert!(out.contains("2 copies"), "{out}");
    let (ok, out) = run(&data, &["ipc", "search", r#"{"query":{"q":"copy"}}"#]);
    assert!(ok, "{out}");
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    let id = v["ok"]["items"][0]["id"].as_i64().unwrap();
    let (ok, out) = run(&data, &["tag", &id.to_string(), "hero", "prop"]);
    assert!(ok && out.contains("hero"), "{out}");
    let (_, out) = run(&data, &["search", "tag:hero"]);
    assert!(
        out.contains("tri copy.stl") && out.contains("1 of 1 shown"),
        "{out}"
    );
    let png = d.path().join("t.png");
    let (ok, out) = run(&data, &["thumb", &id.to_string(), png.to_str().unwrap()]);
    assert!(ok && out.contains("written"), "{out}");
    assert!(std::fs::read(&png).unwrap().starts_with(b"\x89PNG"));
    let (ok, out) = run(&data, &["ipc", "nope", "{}"]);
    assert!(ok && out.contains("unknown_command"), "{out}");
    let (ok, out) = run(&data, &["add", "relative"]);
    assert!(!ok && out.contains("not an absolute path"), "{out}");
    assert_eq!(std::fs::read_to_string(lib.join("m/tri.stl")).unwrap(), stl);
}

#[test]
fn moved_and_similar() {
    let d = tempfile::tempdir().unwrap();
    let lib = d.path().join("lib");
    std::fs::create_dir_all(lib.join("new")).unwrap();
    let stl = |x: u8| {
        format!("solid t\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex {x} 0 0\nvertex 0 1 0\nendloop\nendfacet\nendsolid t\n")
    };
    std::fs::write(lib.join("one.stl"), stl(1)).unwrap();
    std::fs::write(lib.join("two.stl"), stl(2)).unwrap();
    std::fs::write(lib.join("keep.stl"), stl(2)).unwrap();
    let data = d.path().join("data");
    run(&data, &["add", lib.to_str().unwrap()]);
    run(&data, &["scan"]);
    std::fs::rename(lib.join("one.stl"), lib.join("new/uno.stl")).unwrap();
    std::fs::remove_file(lib.join("two.stl")).unwrap();
    let (ok, out) = run(&data, &["scan"]);
    assert!(
        ok && out.contains("0 new")
            && out.contains("1 missing")
            && out.contains("1 moved files recognised again"),
        "{out}"
    );
    let (ok, out) = run(&data, &["moved"]);
    assert!(
        ok && out.contains("1 to decide")
            && out.contains("missing (known)")
            && out.contains("uno.stl"),
        "{out}"
    );
    let id = |name: &str| {
        let q = format!(r#"{{"query":{{"status":"all","q":"{name}"}}}}"#);
        let v: serde_json::Value =
            serde_json::from_str(&run(&data, &["ipc", "search", &q]).1).unwrap();
        v["ok"]["items"][0]["id"].to_string()
    };
    let (ok, out) = run(&data, &["same", &id("two"), &id("keep")]);
    assert!(ok && out.contains("keep.stl"), "{out}");
    let (ok, out) = run(&data, &["similar", "--level", "strict"]);
    assert!(ok && out.contains("0 of 0 groups shown"), "{out}");
    let (ok, out) = run(&data, &["similar", "--level", "odd"]);
    assert!(!ok && out.contains("strict, normal or loose"), "{out}");
}
