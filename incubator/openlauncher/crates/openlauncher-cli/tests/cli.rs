use serde_json::Value;
use std::path::Path;
use std::process::Command;

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_openlauncher"))
}

fn run(data: &Path, root: &Path, args: &[&str]) -> (bool, String, String) {
    let o = bin()
        .env("OPENLAUNCHER_DATA", data)
        .env("OPENLAUNCHER_SCAN_ROOT", root)
        .args(args)
        .output()
        .unwrap();
    (
        o.status.success(),
        String::from_utf8_lossy(&o.stdout).into_owned(),
        String::from_utf8_lossy(&o.stderr).into_owned(),
    )
}

#[test]
fn cli_lists_stores_adds_and_exports() {
    let d = tempfile::tempdir().unwrap();
    let data = d.path().join("data");
    let root = d.path().join("root");
    let steam = if cfg!(windows) {
        root.join("Program Files (x86)").join("Steam")
    } else if cfg!(target_os = "macos") {
        root.join("home/Library/Application Support/Steam")
    } else {
        root.join("home/.local/share/Steam")
    };
    std::fs::create_dir_all(steam.join("steamapps")).unwrap();
    std::fs::write(
        steam.join("steamapps/libraryfolders.vdf"),
        "\"libraryfolders\" { }",
    )
    .unwrap();
    std::fs::write(
        steam.join("steamapps/appmanifest_620.acf"),
        "// SYNTHETIC FIXTURE\n\"AppState\" { \"appid\" \"620\" \"name\" \"Portal 2\" \"installdir\" \"Portal 2\" \"SizeOnDisk\" \"1500000000\" \"StateFlags\" \"4\" }",
    )
    .unwrap();
    let (ok, out, err) = run(&data, &root, &["stores"]);
    assert!(ok, "{err}");
    assert!(out.contains("steam: found, 1 game"), "{out}");
    assert!(!out.contains("1 games"), "{out}");
    assert!(
        out.contains("epic: not found") || out.contains("epic: found"),
        "{out}"
    );
    assert!(out.contains("missing"), "{out}");
    let (ok, out, _) = run(
        &data,
        &root,
        &[
            "add",
            "My Game",
            "/opt/mygame/run",
            "--args",
            "-x -y",
            "--tag",
            "Retro",
        ],
    );
    assert!(ok, "{out}");
    let key = out.trim().strip_prefix("added ").unwrap().to_string();
    let (ok, out, _) = run(&data, &root, &["list"]);
    assert!(ok);
    assert!(
        out.contains("steam:620") && out.contains("Portal 2") && out.contains("1.4 GiB"),
        "{out}"
    );
    assert!(out.contains(&key) && out.contains("My Game"), "{out}");
    let (ok, _, err) = run(&data, &root, &["launch", &key]);
    assert!(!ok);
    assert!(err.contains("--yes"), "{err}");
    let (ok, out, _) = run(
        &data,
        &root,
        &["ipc", "launch_plan", &format!("{{\"key\":\"{key}\"}}")],
    );
    assert!(ok);
    let v: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["ok"]["plan"]["args"], serde_json::json!(["-x", "-y"]));
    let (ok, out, _) = run(&data, &root, &["ipc", "nope", "{}"]);
    assert!(ok);
    assert!(out.contains("unknown_command"), "{out}");
    let out_dir = d.path().join("out");
    std::fs::create_dir(&out_dir).unwrap();
    let (ok, out, err) = run(
        &data,
        &root,
        &["export", "--dir", out_dir.to_str().unwrap()],
    );
    assert!(ok, "{err}");
    assert!(out.contains("1 entries"), "{out}");
    let file = std::fs::read_dir(&out_dir)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let data2 = d.path().join("data2");
    let (ok, out, _) = run(&data2, &root, &["import", file.to_str().unwrap()]);
    assert!(
        ok && out.contains("1 new entries") && out.contains("nothing written"),
        "{out}"
    );
    let (ok, out, _) = run(
        &data2,
        &root,
        &["import", file.to_str().unwrap(), "--commit"],
    );
    assert!(ok && out.contains("imported"), "{out}");
    let (ok, out, _) = run(&data2, &root, &["list", "--store", "manual"]);
    assert!(
        ok && out.contains("My Game") && !out.contains("Portal 2"),
        "{out}"
    );
}

#[test]
fn cli_start_closes_stale_sessions_but_ipc_does_not() {
    let d = tempfile::tempdir().unwrap();
    let data = d.path().join("data");
    let root = d.path().join("root");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(
        data.join("plays.jsonl"),
        "{\"t\":\"start\",\"session\":\"s-1\",\"key\":\"manual:x\",\"at\":1000,\"tracked\":true,\"command\":\"x\"}\n",
    )
    .unwrap();
    let (ok, out, _) = run(&data, &root, &["ipc", "sessions", "{}"]);
    assert!(ok);
    let v: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["ok"][0]["end"], Value::Null);
    let (ok, _, err) = run(&data, &root, &["list", "--json"]);
    assert!(ok, "{err}");
    let (_, out, _) = run(&data, &root, &["ipc", "sessions", "{}"]);
    let v: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["ok"][0]["end"], 1000);
    assert_eq!(v["ok"][0]["end_reason"], "estimated");
}
