mod common;

use common::*;
use openasset_core::service::{Host, Wait};
use serde_json::{json, Value};
use std::path::Path;

fn call(h: &Host, cmd: &str, args: Value) -> Value {
    h.run(cmd, &args).unwrap_or_else(|e| panic!("{cmd}: {e:?}"))
}

fn err(h: &Host, cmd: &str, args: Value) -> openasset_core::Error {
    h.run(cmd, &args).expect_err(cmd)
}

fn setup() -> (tempfile::TempDir, Host, Lib, i64) {
    let d = tempfile::tempdir().unwrap();
    let lib = make_library(&d.path().join("lib"));
    let h = Host::new(d.path().join("data"), Wait::Foreground);
    let r = call(
        &h,
        "add_library",
        json!({ "path": lib.root.display().to_string() }),
    );
    let id = r["id"].as_i64().unwrap();
    let s = call(&h, "scan_start", json!({}));
    assert_eq!(s["progress"]["state"], "done", "{s}");
    (d, h, lib, id)
}

fn find(h: &Host, q: Value) -> Vec<Value> {
    call(h, "search", json!({ "query": q }))["items"]
        .as_array()
        .unwrap()
        .clone()
}

fn by_rel(h: &Host, rel: &str) -> Value {
    find(h, json!({ "status": "all", "limit": 1000 }))
        .into_iter()
        .find(|a| a["rel"] == rel)
        .unwrap_or_else(|| panic!("no {rel}"))
}

#[test]
fn indexes_every_supported_file_with_metadata_and_status() {
    let (_d, h, _lib, _) = setup();
    let all = find(&h, json!({ "status": "all", "limit": 1000 }));
    assert_eq!(
        all.len(),
        23,
        "{:?}",
        all.iter().map(|a| a["rel"].clone()).collect::<Vec<_>>()
    );
    assert!(all.iter().all(|a| a["rel"] != "notes/readme.txt"));
    let png = by_rel(&h, "images/photo.png");
    assert_eq!(
        (
            png["status"].as_str(),
            png["width"].as_i64(),
            png["kind"].as_str()
        ),
        (Some("ok"), Some(64), Some("image"))
    );
    assert_eq!(png["hash"].as_str().unwrap().len(), 64);
    let mp3 = by_rel(&h, "audio/tone.mp3");
    assert_eq!(mp3["sample_rate"], 8000);
    let glb = by_rel(&h, "models/crate.glb");
    assert_eq!(
        (glb["vertices"].as_i64(), glb["triangles"].as_i64()),
        (Some(8), Some(12))
    );
    for f in [
        "broken/garbage.png",
        "broken/bad.obj",
        "broken/cut.stl",
        "broken/bad.glb",
        "broken/noise.wav",
        "broken/empty.mp3",
    ] {
        let a = by_rel(&h, f);
        assert_eq!(a["status"], "error", "{f}");
        assert!(!a["error"].as_str().unwrap().is_empty());
    }
    let issues = call(&h, "issues", json!({}));
    assert_eq!(
        issues
            .as_array()
            .unwrap()
            .iter()
            .filter(|i| i["code"] == "parse_error")
            .count(),
        6
    );
    let s = call(&h, "summary", json!({}));
    assert_eq!(
        (
            &s["assets"],
            &s["missing"],
            &s["problems"],
            &s["images"],
            &s["audio"],
            &s["models"]
        ),
        (
            &json!(23),
            &json!(0),
            &json!(6),
            &json!(10),
            &json!(5),
            &json!(8)
        ),
        "{s}"
    );
    assert_eq!(
        (
            &s["textures"],
            &s["duplicate_groups"],
            &s["duplicate_files"]
        ),
        (&json!(3), &json!(1), &json!(2)),
        "{s}"
    );
    let st = call(&h, "scan_status", json!({}));
    let last = &st["last"][0];
    assert_eq!(
        (
            last["state"].as_str(),
            last["files"].as_i64(),
            last["new"].as_i64()
        ),
        (Some("done"), Some(23), Some(23))
    );
    assert_eq!(last["errors"], 6);
    let libs = call(&h, "libraries", json!({}));
    assert_eq!(libs[0]["assets"], 23);
    assert_eq!(libs[0]["errors"], 6);
}

#[test]
fn originals_are_never_modified() {
    let d = tempfile::tempdir().unwrap();
    let lib = make_library(&d.path().join("lib"));
    let before = snapshot(&lib.root);
    let h = Host::new(d.path().join("data"), Wait::Foreground);
    let id = call(
        &h,
        "add_library",
        json!({ "path": lib.root.display().to_string() }),
    )["id"]
        .as_i64()
        .unwrap();
    call(&h, "scan_start", json!({}));
    let all = find(&h, json!({ "status": "all", "limit": 1000 }));
    let ids: Vec<i64> = all.iter().map(|a| a["id"].as_i64().unwrap()).collect();
    for c in ids.chunks(200) {
        call(&h, "thumbs", json!({ "ids": c }));
    }
    for a in &all {
        let _ = h.run("preview", &json!({ "id": a["id"] }));
    }
    call(&h, "set_tags", json!({ "ids": ids, "add": ["x"] }));
    call(&h, "remove_library", json!({ "id": id }));
    assert_eq!(snapshot(&lib.root), before);
    assert!(!d.path().join("data/thumbs").starts_with(&lib.root));
}

#[test]
fn incremental_rescan_uses_size_mtime_then_hash() {
    let (_d, h, lib, _) = setup();
    let s = call(&h, "scan_start", json!({}));
    let last = &s["last"][0];
    assert_eq!(
        (
            last["unchanged"].as_i64(),
            last["new"].as_i64(),
            last["changed"].as_i64()
        ),
        (Some(23), Some(0), Some(0))
    );
    assert_eq!(last["hashed_bytes"], 0);
    assert_eq!(
        last["errors"], 6,
        "unchanged broken files are still problems: {last}"
    );
    assert_eq!(call(&h, "summary", json!({}))["issues"], 6);

    let p = lib.p("images/web.webp");
    let f = std::fs::File::options().write(true).open(&p).unwrap();
    f.set_modified(std::time::SystemTime::now() + std::time::Duration::from_secs(5))
        .unwrap();
    drop(f);
    std::fs::write(
        lib.p("images/photo.png"),
        encode(&gradient(10, 10, 42), image::ImageFormat::Png),
    )
    .unwrap();
    let s = call(&h, "scan_start", json!({}));
    let last = &s["last"][0];
    assert_eq!(last["changed"], 1, "{last}");
    assert_eq!(last["unchanged"], 22, "{last}");
    assert!(last["hashed_bytes"].as_i64().unwrap() > 0);
    assert_eq!(by_rel(&h, "images/photo.png")["width"], 10);
}

#[test]
fn missing_files_are_kept_until_removed_and_return() {
    let (d, h, lib, _) = setup();
    let keep = d.path().join("moved.wav");
    std::fs::rename(lib.p("audio/beep.wav"), &keep).unwrap();
    let wav = by_rel(&h, "audio/beep.wav");
    call(
        &h,
        "set_tags",
        json!({ "ids": [wav["id"]], "add": ["keeper"] }),
    );
    let s = call(&h, "scan_start", json!({}));
    assert_eq!(s["last"][0]["missing"], 1);
    let m = by_rel(&h, "audio/beep.wav");
    assert_eq!(m["status"], "missing");
    assert_eq!(m["tags"], json!(["keeper"]));
    assert!(find(&h, json!({}))
        .iter()
        .all(|a| a["rel"] != "audio/beep.wav"));
    assert_eq!(find(&h, json!({ "status": "missing" })).len(), 1);
    let e = err(&h, "preview", json!({ "id": m["id"] }));
    assert_eq!(e.code, "missing");
    std::fs::rename(&keep, lib.p("audio/beep.wav")).unwrap();
    call(&h, "scan_start", json!({}));
    let back = by_rel(&h, "audio/beep.wav");
    assert_eq!(
        (back["status"].as_str(), back["id"].clone()),
        (Some("ok"), wav["id"].clone())
    );
    assert_eq!(back["tags"], json!(["keeper"]));
    std::fs::remove_file(lib.p("audio/beep.wav")).unwrap();
    call(&h, "scan_start", json!({}));
    let r = call(&h, "remove_missing", json!({}));
    assert_eq!(r["removed"], 1);
    assert!(find(&h, json!({ "status": "all", "limit": 1000 }))
        .iter()
        .all(|a| a["rel"] != "audio/beep.wav"));
}

#[test]
fn unavailable_library_does_not_mark_everything_missing() {
    let (d, h, lib, _) = setup();
    let away = d.path().join("unplugged");
    std::fs::rename(&lib.root, &away).unwrap();
    let s = call(&h, "scan_start", json!({}));
    assert_eq!(s["progress"]["state"], "failed");
    assert_eq!(find(&h, json!({ "status": "missing" })).len(), 0);
    let i = call(&h, "issues", json!({}));
    assert_eq!(i[0]["code"], "library_unavailable");
    assert_eq!(call(&h, "libraries", json!({}))[0]["available"], false);
}

#[cfg(unix)]
#[test]
fn permission_denied_is_reported_per_file() {
    use std::os::unix::fs::PermissionsExt;
    let d = tempfile::tempdir().unwrap();
    let lib = make_library(&d.path().join("lib"));
    let locked = lib.p("images/locked.png");
    write(
        &locked,
        &encode(&gradient(8, 8, 1), image::ImageFormat::Png),
    );
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
    let locked_dir = lib.p("private");
    write(
        &locked_dir.join("inside.png"),
        &encode(&gradient(8, 8, 2), image::ImageFormat::Png),
    );
    std::fs::set_permissions(&locked_dir, std::fs::Permissions::from_mode(0o000)).unwrap();
    if !root_cannot_bypass(&locked) {
        std::fs::set_permissions(&locked_dir, std::fs::Permissions::from_mode(0o755)).unwrap();
        eprintln!(
            "SKIPPED: permission bits are not enforced for this user (root); run as a normal user"
        );
        return;
    }
    let h = Host::new(d.path().join("data"), Wait::Foreground);
    call(
        &h,
        "add_library",
        json!({ "path": lib.root.display().to_string() }),
    );
    let s = call(&h, "scan_start", json!({}));
    assert_eq!(s["progress"]["state"], "done");
    let a = by_rel(&h, "images/locked.png");
    assert_eq!(a["status"], "unreadable");
    assert!(
        a["error"].as_str().unwrap().contains("ermission denied"),
        "{a}"
    );
    let issues = call(&h, "issues", json!({}));
    let codes: Vec<(String, String)> = issues
        .as_array()
        .unwrap()
        .iter()
        .map(|i| {
            (
                i["code"].as_str().unwrap().to_string(),
                i["path"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    assert!(
        codes
            .iter()
            .any(|(c, p)| c == "unreadable" && p.ends_with("locked.png")),
        "{codes:?}"
    );
    assert!(
        codes
            .iter()
            .any(|(c, p)| c == "unreadable_dir" && p.ends_with("private")),
        "{codes:?}"
    );
    assert_eq!(by_rel(&h, "images/photo.png")["status"], "ok");
    let t = call(&h, "thumbs", json!({ "ids": [a["id"]] }));
    assert!(t[a["id"].to_string()]["error"]
        .as_str()
        .unwrap()
        .contains("ermission denied"));
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o644)).unwrap();
    std::fs::set_permissions(&locked_dir, std::fs::Permissions::from_mode(0o755)).unwrap();
    call(&h, "scan_start", json!({}));
    assert_eq!(by_rel(&h, "images/locked.png")["status"], "ok");
    assert_eq!(by_rel(&h, "private/inside.png")["status"], "ok");
}

#[test]
fn duplicates_by_verified_full_content_hash() {
    let (d, h, lib, _) = setup();
    let groups = call(&h, "duplicates", json!({}));
    let g = groups.as_array().unwrap();
    assert_eq!(g.len(), 1, "{groups}");
    assert_eq!(g[0]["count"], 2);
    let hash = g[0]["hash"].as_str().unwrap().to_string();
    let v = call(&h, "verify_duplicates", json!({ "hash": hash }));
    assert_eq!(v["verified"], true);
    assert_eq!(v["files"].as_array().unwrap().len(), 2);
    assert_eq!(by_rel(&h, "images/photo.png")["duplicates"], 1);
    assert_eq!(find(&h, json!({ "duplicates": true })).len(), 2);

    let mut same_size = std::fs::read(lib.p("images/photo.png")).unwrap();
    let n = same_size.len();
    same_size[n - 20] ^= 0xFF;
    write(&lib.p("other/photo.png"), &same_size);
    call(&h, "scan_start", json!({}));
    let g = call(&h, "duplicates", json!({}));
    assert_eq!(
        g.as_array().unwrap().len(),
        1,
        "same name and size but different bytes must not be a duplicate"
    );
    assert_eq!(g[0]["count"], 2);

    std::fs::write(lib.p("backup/photo copy.png"), b"changed after indexing").unwrap();
    let v = call(&h, "verify_duplicates", json!({ "hash": hash }));
    assert_eq!(v["verified"], false);
    let _ = d;
}

#[test]
fn search_filters_tags_and_fts() {
    let (_d, h, _lib, lib_id) = setup();
    let names = |q: Value| -> Vec<String> {
        let mut v: Vec<String> = find(&h, q)
            .iter()
            .map(|a| a["name"].as_str().unwrap().to_string())
            .collect();
        v.sort();
        v
    };
    assert_eq!(
        names(json!({ "q": "crate" })),
        vec!["crate.glb", "crate.gltf"]
    );
    assert_eq!(names(json!({ "q": "Fixture Cam" })), vec!["shot.jpg"]);
    assert_eq!(
        names(json!({ "q": "synthetic tone" })),
        vec!["tone.flac", "tone.mp3"]
    );
    assert_eq!(
        names(json!({ "q": "Painted" })),
        vec!["crate.glb", "crate.gltf", "cube.obj"]
    );
    assert_eq!(
        names(json!({ "kind": "audio", "status": "ok" })),
        vec!["beep.wav", "tone.flac", "tone.mp3"]
    );
    assert_eq!(
        names(json!({ "q": "type:model ext:stl" })),
        vec!["block.stl", "cut.stl", "tetra.stl"]
    );
    assert_eq!(
        names(json!({ "kind": "image", "min_width": 40, "min_height": 30 })),
        vec!["photo copy.png", "photo.png", "shot.jpg", "truncated.png"]
    );
    assert_eq!(
        names(json!({ "kind": "image", "max_width": 16 })),
        vec!["paint_albedo.png", "rubber_normal.png"]
    );
    let big = find(&h, json!({ "min_size": 10000 }));
    assert!(big.iter().all(|a| a["size"].as_i64().unwrap() >= 10000));
    assert!(!big.is_empty());
    assert_eq!(
        names(json!({ "library_id": lib_id, "folder": "models/ext" })),
        vec!["crate.gltf"]
    );
    assert_eq!(
        names(json!({ "texture": true })),
        vec![
            "brick_roughness.png",
            "paint_albedo.png",
            "rubber_normal.png"
        ]
    );
    let photo = by_rel(&h, "images/photo.png");
    call(
        &h,
        "set_tags",
        json!({ "ids": [photo["id"]], "add": ["Hero Shot", "sky"] }),
    );
    assert_eq!(names(json!({ "q": "hero" })), vec!["photo.png"]);
    assert_eq!(names(json!({ "q": "tag:sky" })), vec!["photo.png"]);
    assert_eq!(names(json!({ "tag": "SKY" })), vec!["photo.png"]);
    call(
        &h,
        "set_tags",
        json!({ "ids": [photo["id"]], "remove": ["sky"] }),
    );
    assert!(names(json!({ "q": "tag:sky" })).is_empty());
    assert_eq!(
        call(&h, "tags", json!({})),
        json!([{ "name": "Hero Shot", "count": 1 }])
    );
    let e = err(
        &h,
        "set_tags",
        json!({ "ids": [photo["id"]], "add": ["bad\u{7}tag"] }),
    );
    assert_eq!(e.code, "control_chars");
    assert!(names(json!({ "q": "\"unterminated OR (" })).is_empty());
    let p = call(
        &h,
        "search",
        json!({ "query": { "sort": "size", "desc": true, "limit": 3, "offset": 1 } }),
    );
    assert_eq!(p["total"], 23);
    assert_eq!(p["items"].as_array().unwrap().len(), 3);
    let f = call(&h, "folders", json!({ "library_id": lib_id }));
    let models = f["children"]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["name"] == "models")
        .unwrap()
        .clone();
    assert_eq!(models["count"], 7);
    assert!(models["children"]
        .as_array()
        .unwrap()
        .iter()
        .any(|x| x["path"] == "models/ext" && x["count"] == 1));
}

#[test]
fn edits_persist_across_restart() {
    let d = tempfile::tempdir().unwrap();
    let lib = make_library(&d.path().join("lib"));
    let data = d.path().join("data");
    let (pid, cid, aid);
    {
        let h = Host::new(data.clone(), Wait::Background);
        call(
            &h,
            "add_library",
            json!({ "path": lib.root.display().to_string() }),
        );
        call(&h, "scan_start", json!({}));
        h.wait_idle();
        assert_eq!(h.progress().state, "done");
        assert!(!h.progress().running);
        let a = by_rel(&h, "models/cube.obj");
        aid = a["id"].as_i64().unwrap();
        call(
            &h,
            "set_tags",
            json!({ "ids": [aid], "add": ["props", "low poly"] }),
        );
        call(&h, "set_rating", json!({ "ids": [aid], "rating": 4 }));
        call(
            &h,
            "set_licence",
            json!({ "id": aid, "licence": "CC-BY-4.0", "source_url": "https://example.org/cube", "attribution": "Cube by Test Author\nmodified" }),
        );
        cid = call(
            &h,
            "create_group",
            json!({ "kind": "collection", "name": "Kitbash", "ids": [aid] }),
        )["id"]
            .as_i64()
            .unwrap();
        pid = call(
            &h,
            "create_group",
            json!({ "kind": "project", "name": "Game Jam 2026" }),
        )["id"]
            .as_i64()
            .unwrap();
        call(
            &h,
            "link",
            json!({ "kind": "project", "id": pid, "ids": [aid] }),
        );
        let tex = by_rel(&h, "images/photo.png");
        call(
            &h,
            "set_texture",
            json!({ "ids": [tex["id"]], "value": true }),
        );
        assert_eq!(
            err(&h, "set_rating", json!({ "ids": [aid], "rating": 6 })).code,
            "invalid"
        );
        assert_eq!(
            err(
                &h,
                "set_licence",
                json!({ "id": aid, "source_url": "javascript:alert(1)" })
            )
            .code,
            "bad_url"
        );
        assert_eq!(
            err(
                &h,
                "create_group",
                json!({ "kind": "collection", "name": "kitbash" })
            )
            .code,
            "duplicate_name"
        );
    }
    let h = Host::new(data, Wait::Foreground);
    let d2 = call(&h, "asset", json!({ "id": aid }));
    assert_eq!(d2["asset"]["tags"], json!(["low poly", "props"]));
    assert_eq!(d2["asset"]["rating"], 4);
    assert_eq!(d2["licence"], "CC-BY-4.0");
    assert_eq!(d2["source_url"], "https://example.org/cube");
    assert_eq!(d2["attribution"], "Cube by Test Author\nmodified");
    assert_eq!(d2["collections"][0]["name"], "Kitbash");
    assert_eq!(d2["projects"][0]["name"], "Game Jam 2026");
    assert_eq!(d2["meta"]["materials"], json!(["Painted", "Rubber"]));
    assert_eq!(find(&h, json!({ "q": "low poly" })).len(), 1);
    assert_eq!(find(&h, json!({ "collection_id": cid })).len(), 1);
    assert_eq!(
        find(&h, json!({ "project_id": pid, "min_rating": 4 })).len(),
        1
    );
    assert_eq!(by_rel(&h, "images/photo.png")["texture"], true);
    call(&h, "scan_start", json!({}));
    let again = call(&h, "asset", json!({ "id": aid }));
    assert_eq!(again["asset"]["tags"], json!(["low poly", "props"]));
    assert_eq!(again["licence"], "CC-BY-4.0");
    call(
        &h,
        "rename_group",
        json!({ "kind": "project", "id": pid, "name": "Jam" }),
    );
    call(
        &h,
        "link",
        json!({ "kind": "project", "id": pid, "ids": [aid], "add": false }),
    );
    assert_eq!(
        call(&h, "groups", json!({ "kind": "project" }))[0],
        json!({ "id": pid, "name": "Jam", "created_at": call(&h, "groups", json!({ "kind": "project" }))[0]["created_at"], "count": 0 })
    );
    call(
        &h,
        "delete_group",
        json!({ "kind": "collection", "id": cid }),
    );
    assert_eq!(
        call(&h, "asset", json!({ "id": aid }))["collections"],
        json!([])
    );
}

#[test]
fn texture_rules_follow_settings() {
    let (_d, h, _lib, _) = setup();
    assert_eq!(by_rel(&h, "images/brick_roughness.png")["texture"], true);
    let mut s = call(&h, "settings", json!({}));
    s["texture_suffixes"] = json!(["albedo"]);
    s["texture_folders"] = json!([]);
    call(&h, "save_settings", json!({ "settings": s }));
    assert_eq!(by_rel(&h, "images/brick_roughness.png")["texture"], false);
    assert_eq!(
        by_rel(&h, "models/textures/paint_albedo.png")["texture"],
        true
    );
    assert_eq!(
        by_rel(&h, "models/textures/rubber_normal.png")["texture"],
        false
    );
    s["cache_mb"] = json!(1);
    assert_eq!(
        err(&h, "save_settings", json!({ "settings": s })).code,
        "invalid"
    );
}

#[test]
fn library_validation() {
    let (d, h, lib, _) = setup();
    assert_eq!(
        err(&h, "add_library", json!({ "path": "relative/path" })).code,
        "not_absolute"
    );
    assert_eq!(
        err(
            &h,
            "add_library",
            json!({ "path": d.path().join("nope").display().to_string() })
        )
        .code,
        "not_a_folder"
    );
    assert_eq!(
        err(
            &h,
            "add_library",
            json!({ "path": lib.root.display().to_string() })
        )
        .code,
        "already_added"
    );
    assert_eq!(
        err(
            &h,
            "add_library",
            json!({ "path": lib.p("images").display().to_string() })
        )
        .code,
        "overlap"
    );
    assert_eq!(
        err(
            &h,
            "add_library",
            json!({ "path": d.path().join("data").display().to_string() })
        )
        .code,
        "overlap"
    );
    assert_eq!(err(&h, "nope", json!({})).code, "unknown_command");
    let other = d.path().join("second");
    write(&other.join("x.stl"), TETRA_STL.as_bytes());
    let id2 = call(
        &h,
        "add_library",
        json!({ "path": other.display().to_string() }),
    )["id"]
        .as_i64()
        .unwrap();
    let s = call(&h, "scan_start", json!({ "library_id": id2 }));
    assert_eq!(s["last"][0]["files"], 1);
    assert_eq!(
        call(&h, "libraries", json!({})).as_array().unwrap().len(),
        2
    );
    call(&h, "remove_library", json!({ "id": id2 }));
    assert!(other.join("x.stl").exists());
    assert!(find(&h, json!({ "q": "x" })).is_empty());
}

#[test]
fn background_scan_reports_progress_and_can_be_cancelled() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path().join("many");
    for i in 0..400 {
        write(
            &root.join(format!("d{}/m{i}.stl", i % 7)),
            &binary_stl(&cube_tris()[..(i % 12) + 1]),
        );
    }
    let h = Host::new(d.path().join("data"), Wait::Background);
    call(
        &h,
        "add_library",
        json!({ "path": root.display().to_string() }),
    );
    call(&h, "scan_start", json!({}));
    assert_eq!(err(&h, "scan_start", json!({})).code, "scan_running");
    call(&h, "scan_cancel", json!({}));
    h.wait_idle();
    let p = h.progress();
    assert!(!p.running);
    assert_eq!(p.state, "cancelled");
    assert!(
        find(&h, json!({ "status": "missing" })).is_empty(),
        "cancelled scan must not mark files missing"
    );
    call(&h, "scan_start", json!({}));
    let mut seen_progress = false;
    loop {
        let p = h.progress();
        if p.running && p.files_total == 400 {
            seen_progress = true;
        }
        if !p.running {
            break;
        }
        std::thread::yield_now();
    }
    h.wait_idle();
    let p = h.progress();
    assert_eq!(p.state, "done");
    assert_eq!(p.files_done, 400);
    assert_eq!(p.files_total, 400);
    assert_eq!(p.libraries_done, 1);
    let _ = seen_progress;
    assert_eq!(call(&h, "search", json!({ "query": {} }))["total"], 400);
}

#[test]
fn newer_catalogue_is_refused() {
    let d = tempfile::tempdir().unwrap();
    let data = d.path().join("data");
    let h = Host::new(data.clone(), Wait::Foreground);
    call(&h, "libraries", json!({}));
    drop(h);
    let c = rusqlite::Connection::open(data.join("openasset.db")).unwrap();
    c.execute_batch("PRAGMA user_version=99").unwrap();
    drop(c);
    let h = Host::new(data, Wait::Foreground);
    assert_eq!(err(&h, "libraries", json!({})).code, "db_newer");
    let _ = Path::new("");
}
