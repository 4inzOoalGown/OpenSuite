use std::process::Command;

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_openphoto"))
}

#[test]
fn ipc_import_list_export_and_errors() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    let photos = dir.path().join("photos");
    let out = bin().args(["synth"]).arg(&photos).output().unwrap();
    assert!(out.status.success());
    assert!(String::from_utf8_lossy(&out.stdout).contains("gradient.jpg"));
    let out = bin()
        .arg("--data")
        .arg(&data)
        .arg("import")
        .arg(&photos)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(String::from_utf8_lossy(&out.stdout).contains("failed 1"));
    let out = bin()
        .arg("--data")
        .arg(&data)
        .args(["ipc", "photos", "{\"filter\":{\"q\":\"gradient\"}}"])
        .output()
        .unwrap();
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let id = v["ok"][0]["id"].as_i64().unwrap();
    let out = bin()
        .arg("--data")
        .arg(&data)
        .args(["ipc", "photo", "{\"id\":99999}"])
        .output()
        .unwrap();
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let e: serde_json::Value = serde_json::from_str(v["err"].as_str().unwrap()).unwrap();
    assert_eq!(e["code"], "not_found");
    let side = photos.join("gradient.xmp");
    let run = |args: &[&str]| {
        let o = bin().arg("--data").arg(&data).args(args).output().unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        String::from_utf8_lossy(&o.stdout).to_string()
    };
    let key = id.to_string();
    run(&["xmp", &key]);
    assert!(run(&["read-xmp", &key]).contains("changes 0, unchanged 1"));
    let x = std::fs::read_to_string(&side).unwrap();
    std::fs::write(&side, x.replace("xmp:Rating=\"0\"", "xmp:Rating=\"3\"")).unwrap();
    assert!(run(&["read-xmp", &key]).contains("would change"));
    assert!(!run(&["list", "--rating", "3"]).contains("gradient.jpg"));
    run(&["read-xmp", &key, "--apply"]);
    assert!(run(&["list", "--rating", "3"]).contains("gradient.jpg"));
    let target = dir.path().join("out");
    let out = bin()
        .arg("--data")
        .arg(&data)
        .args(["export", &id.to_string(), "--long-edge", "32", "--dir"])
        .arg(&target)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(target.join("gradient.jpg").is_file());
    let out = bin()
        .arg("--data")
        .arg(&data)
        .args(["export", &id.to_string(), "--dir"])
        .arg(&target)
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("conflicts"));
    let out = bin()
        .arg("--data")
        .arg(&data)
        .args(["list"])
        .output()
        .unwrap();
    assert!(String::from_utf8_lossy(&out.stdout).contains("patches.png"));
}

#[test]
fn bench_runs_on_a_small_image() {
    let out = bin()
        .args(["bench", "--width", "64", "--height", "48", "--runs", "1"])
        .output()
        .unwrap();
    assert!(out.status.success());
    let s = String::from_utf8_lossy(&out.stdout);
    assert!(s.contains("full size, typical edit: output 64x48"), "{s}");
}
