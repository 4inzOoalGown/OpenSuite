use openphoto_core::export::{self, Settings};
use openphoto_core::service::Host;
use openphoto_core::{catalog, synth};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

struct T {
    _dir: tempfile::TempDir,
    root: PathBuf,
    out: PathBuf,
    host: Host,
}

fn setup() -> T {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("photos");
    synth::fixtures(&root).unwrap();
    let out = dir.path().join("out");
    let host = Host::new(dir.path().join("data"));
    T {
        root,
        out,
        host,
        _dir: dir,
    }
}

impl T {
    fn call(&self, cmd: &str, args: Value) -> Value {
        self.host
            .run(cmd, &args, &|_| {})
            .unwrap_or_else(|e| panic!("{cmd}: {}", e.to_json()))
    }
    fn err(&self, cmd: &str, args: Value) -> openphoto_core::Error {
        self.host.run(cmd, &args, &|_| {}).expect_err(cmd)
    }
    fn import(&self) -> Value {
        self.call("import", json!({ "path": self.root }))
    }
    fn id(&self, name: &str) -> i64 {
        let all = self.call("photos", json!({}));
        all.as_array()
            .unwrap()
            .iter()
            .find(|p| p["name"] == name && p["copy_name"].is_null())
            .unwrap()["id"]
            .as_i64()
            .unwrap()
    }
    fn names(&self, filter: Value) -> Vec<String> {
        let mut v: Vec<String> = self
            .call("photos", json!({ "filter": filter }))
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["name"].as_str().unwrap().to_string())
            .collect();
        v.sort();
        v
    }
}

fn snapshot(root: &Path) -> BTreeMap<String, (Vec<u8>, std::time::SystemTime)> {
    let mut m = BTreeMap::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(d).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().is_none_or(|x| x != "xmp") {
                let md = std::fs::metadata(&p).unwrap();
                m.insert(
                    p.display().to_string(),
                    (std::fs::read(&p).unwrap(), md.modified().unwrap()),
                );
            }
        }
    }
    m
}

#[test]
fn import_by_reference_reads_exif_makes_thumbnails_and_never_touches_originals() {
    let t = setup();
    let before = snapshot(&t.root);
    let r = t.import();
    let raw = cfg!(feature = "raw");
    assert_eq!(r["found"], if raw { 6 } else { 5 });
    assert_eq!(
        r["added"].as_array().unwrap().len(),
        if raw { 5 } else { 4 }
    );
    assert_eq!(r["unsupported"], if raw { 1 } else { 2 });
    assert_eq!(r["failed"].as_array().unwrap().len(), 1);
    assert_eq!(r["failed"][0]["code"], "decode_failed");
    assert!(r["failed"][0]["path"]
        .as_str()
        .unwrap()
        .ends_with("broken.jpg"));
    for id in r["added"].as_array().unwrap() {
        assert!(t
            .host
            .data
            .join("thumbs")
            .join(format!("{id}.jpg"))
            .is_file());
    }
    let again = t.import();
    assert_eq!(again["added"].as_array().unwrap().len(), 0);
    assert_eq!(again["known"], if raw { 5 } else { 4 });
    let g = t.call("photo", json!({ "id": t.id("gradient.jpg") }));
    let p = &g["photo"];
    assert_eq!(
        (p["width"].as_i64(), p["height"].as_i64()),
        (Some(96), Some(64))
    );
    assert_eq!(p["make"], "OpenPhoto");
    assert_eq!(p["captured"], "2026-05-17T10:30:00");
    assert!((p["gps_lat"].as_f64().unwrap() - synth::GPS.0).abs() < 1e-3);
    assert!(g["exif"]
        .as_array()
        .unwrap()
        .iter()
        .any(|f| f[0] == "Model" && f[1].as_str().unwrap().contains("Synthetic")));
    assert_eq!(
        g["edit"],
        serde_json::to_value(openphoto_core::edit::Edit::default()).unwrap()
    );
    let tif = t.call("photo", json!({ "id": t.id("warm-cast.tif") }));
    assert_eq!(tif["photo"]["bits"], 16);
    let lib = t.call("library", json!({}));
    assert_eq!(lib["folders"][0]["photos"], if raw { 5 } else { 4 });
    assert!(lib["folders"][0]["online"].as_bool().unwrap());
    let id = t.id("patches.png");
    t.call(
        "save_edit",
        json!({ "id": id, "edit": { "exposure": 1.0 }, "label": "exposure" }),
    );
    t.call(
        "set_meta",
        json!({ "ids": [id], "rating": 4, "caption": "Test" }),
    );
    t.call("write_xmp", json!({ "ids": [id] }));
    std::fs::create_dir_all(&t.out).unwrap();
    t.call(
        "export",
        json!({ "ids": [id], "settings": { "dir": t.out, "format": "jpeg" } }),
    );
    assert_eq!(snapshot(&t.root), before, "originals are unchanged");
    let thumb = t.call("thumbs", json!({ "ids": [id] }));
    assert!(thumb[id.to_string()]
        .as_str()
        .unwrap()
        .starts_with("data:image/jpeg;base64,"));
    let rel = t.err("import", json!({ "path": "relative/folder" }));
    assert_eq!(rel.code, "not_absolute");
    let missing = t.err("import", json!({ "path": t.root.join("nope") }));
    assert_eq!(missing.code, "not_a_folder");
}

#[test]
fn import_reports_progress_and_can_be_cancelled() {
    let t = setup();
    for i in 0..12 {
        synth::save(
            &t.root.join(format!("more/p{i:02}.png")),
            &synth::gradient(16, 8),
            export::Format::Png,
            8,
            None,
        )
        .unwrap();
    }
    let host = t.host.clone();
    let seen = std::sync::Mutex::new(Vec::new());
    let r = t
        .host
        .run("import", &json!({ "path": t.root, "job": "imp" }), &|p| {
            seen.lock().unwrap().push(p["done"].as_u64().unwrap());
            if p["done"].as_u64().unwrap() >= 1 {
                host.cancel("imp");
            }
        })
        .unwrap();
    assert_eq!(r["cancelled"], true);
    assert_eq!(
        r["added"].as_array().unwrap().len() + r["failed"].as_array().unwrap().len(),
        8
    );
    assert!(seen.lock().unwrap().len() >= 2);
    let first = r["added"].as_array().unwrap().len();
    let r = t.import();
    assert_eq!(r["cancelled"], false);
    assert_eq!(r["known"].as_u64().unwrap() as usize, first);
    assert_eq!(
        r["known"].as_u64().unwrap() as usize
            + r["added"].as_array().unwrap().len()
            + r["failed"].as_array().unwrap().len(),
        r["found"].as_u64().unwrap() as usize
    );
}

#[test]
fn ratings_labels_flags_keywords_filters_and_collections() {
    let t = setup();
    t.import();
    let (a, b, c) = (t.id("gradient.jpg"), t.id("patches.png"), t.id("noise.png"));
    t.call("set_meta", json!({ "ids": [a, b], "rating": 3 }));
    t.call(
        "set_meta",
        json!({ "ids": [b], "rating": 5, "label": "red", "flag": 1, "title": "Patches" }),
    );
    t.call("set_meta", json!({ "ids": [c], "flag": -1 }));
    assert_eq!(
        t.names(json!({ "min_rating": 3 })),
        ["gradient.jpg", "patches.png"]
    );
    assert_eq!(t.names(json!({ "min_rating": 5 })), ["patches.png"]);
    assert_eq!(t.names(json!({ "label": "red" })), ["patches.png"]);
    assert_eq!(t.names(json!({ "flag": -1 })), ["noise.png"]);
    assert_eq!(
        t.err("set_meta", json!({ "ids": [a], "rating": 7 })).code,
        "invalid"
    );
    assert_eq!(
        t.err("set_meta", json!({ "ids": [a], "label": "pink" }))
            .code,
        "invalid"
    );
    assert_eq!(
        t.err("set_meta", json!({ "ids": [999], "rating": 1 })).code,
        "not_found"
    );
    t.call(
        "keywords",
        json!({ "ids": [a, b], "add": ["Bern", "test chart"] }),
    );
    t.call(
        "keywords",
        json!({ "ids": [a], "add": ["bern"], "remove": ["test chart"] }),
    );
    assert_eq!(t.names(json!({ "keyword": "test chart" })), ["patches.png"]);
    assert_eq!(
        t.names(json!({ "q": "bern" })),
        ["gradient.jpg", "patches.png"]
    );
    let synthetic: &[&str] = if cfg!(feature = "raw") {
        &["gradient.jpg", "sensor.dng"]
    } else {
        &["gradient.jpg"]
    };
    assert_eq!(t.names(json!({ "q": "Synthetic" })), synthetic);
    assert_eq!(t.names(json!({ "q": "patch" })), ["patches.png"]);
    let kw = t.call("library", json!({}))["keywords"].clone();
    assert_eq!(
        kw,
        json!([{ "name": "Bern", "count": 2 }, { "name": "test chart", "count": 1 }])
    );
    let col = t.call(
        "create_collection",
        json!({ "name": "Portfolio", "ids": [a] }),
    )["id"]
        .as_i64()
        .unwrap();
    t.call("collection_add", json!({ "id": col, "ids": [b, c] }));
    t.call("collection_remove", json!({ "id": col, "ids": [c] }));
    assert_eq!(
        t.names(json!({ "collection": col })),
        ["gradient.jpg", "patches.png"]
    );
    assert_eq!(
        t.err("create_collection", json!({ "name": "Portfolio" }))
            .code,
        "duplicate_name"
    );
    assert_eq!(
        t.err("create_collection", json!({ "name": "  " })).code,
        "required"
    );
    t.call("rename_collection", json!({ "id": col, "name": "Best" }));
    assert_eq!(
        t.call("library", json!({}))["collections"][0]["name"],
        "Best"
    );
    t.call("delete_collection", json!({ "id": col }));
    assert_eq!(t.call("library", json!({}))["collections"], json!([]));
    t.call("save_edit", json!({ "id": a, "edit": { "exposure": 0.5 } }));
    assert_eq!(t.names(json!({ "edited": true })), ["gradient.jpg"]);
    if cfg!(feature = "raw") {
        assert_eq!(t.names(json!({ "raw": true })), ["sensor.dng"]);
    }
    let sorted: Vec<String> = t
        .call(
            "photos",
            json!({ "filter": { "sort": "rating", "desc": true } }),
        )
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["name"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(sorted[0], "patches.png");
    let counts = t.call("library", json!({}))["counts"].clone();
    assert_eq!(
        (
            counts["picks"].as_i64(),
            counts["rejects"].as_i64(),
            counts["edited"].as_i64()
        ),
        (Some(1), Some(1), Some(1))
    );
}

#[test]
fn edits_history_undo_redo_and_virtual_copies() {
    let t = setup();
    t.import();
    let id = t.id("patches.png");
    for (i, ev) in [0.5, 1.0, 1.5].iter().enumerate() {
        t.call(
            "save_edit",
            json!({ "id": id, "edit": { "exposure": ev }, "label": format!("step {i}") }),
        );
    }
    let d = t.call("undo", json!({ "id": id }));
    assert_eq!(d["edit"]["exposure"], 1.0);
    assert_eq!(d["pos"], 2);
    let d = t.call("redo", json!({ "id": id }));
    assert_eq!(d["edit"]["exposure"], 1.5);
    assert_eq!(t.err("redo", json!({ "id": id })).code, "no_step");
    let d = t.call("history_goto", json!({ "id": id, "seq": 0 }));
    assert_eq!(d["edit"]["exposure"], 0.0);
    assert_eq!(d["photo"]["edited"], false);
    t.call("history_goto", json!({ "id": id, "seq": 1 }));
    let d = t.call(
        "save_edit",
        json!({ "id": id, "edit": { "exposure": -1.0 }, "label": "branch" }),
    );
    let labels: Vec<&str> = d["history"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["label"].as_str().unwrap())
        .collect();
    assert_eq!(
        labels,
        ["step 0", "branch"],
        "redo steps are dropped after a new edit"
    );
    assert_eq!(
        t.err("save_edit", json!({ "id": id, "edit": { "exposure": 12 } }))
            .code,
        "out_of_range"
    );
    let copy = t.call("virtual_copy", json!({ "id": id }))["id"]
        .as_i64()
        .unwrap();
    let c = t.call("photo", json!({ "id": copy }));
    assert_eq!(c["photo"]["copy_name"], "Copy 1");
    assert_eq!(c["edit"]["exposure"], -1.0);
    assert_eq!(c["copies"].as_array().unwrap().len(), 2);
    t.call(
        "save_edit",
        json!({ "id": copy, "edit": { "exposure": 2.0, "saturation": -100 } }),
    );
    assert_eq!(
        t.call("photo", json!({ "id": id }))["edit"]["exposure"],
        -1.0,
        "master unchanged"
    );
    let r = t.call("render", json!({ "id": copy, "max": 64 }));
    assert_eq!((r["w"].as_i64(), r["h"].as_i64()), (Some(64), Some(43)));
    let h = &r["histogram"];
    let r_bins: u64 = h["r"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_u64().unwrap())
        .sum();
    assert_eq!(r_bins, 64 * 43);
    assert_eq!(h["r"], h["b"], "saturation -100 renders grey");
    let before = t.call("render", json!({ "id": copy, "max": 64, "before": true }));
    assert_ne!(before["url"], r["url"]);
    let live = t.call(
        "render",
        json!({ "id": copy, "max": 64, "edit": { "exposure": 2.0, "saturation": -100 } }),
    );
    assert_eq!(live["url"], r["url"]);
    t.call("remove_photos", json!({ "ids": [copy] }));
    assert_eq!(t.err("photo", json!({ "id": copy })).code, "not_found");
    assert!(Path::new(
        t.call("photo", json!({ "id": id }))["photo"]["path"]
            .as_str()
            .unwrap()
    )
    .is_file());
    assert_eq!(t.err("frobnicate", json!({})).code, "unknown_command");
}

#[test]
fn presets_copy_paste_auto_and_picker() {
    let t = setup();
    t.import();
    let (a, b) = (t.id("patches.png"), t.id("gradient.jpg"));
    let p = t.call("save_preset", json!({ "name": "Bright", "groups": ["exposure", "presence"], "edit": { "exposure": 1.25, "saturation": 20, "contrast": 50 } }))["id"].as_i64().unwrap();
    t.call("save_edit", json!({ "id": b, "edit": { "contrast": 10 } }));
    t.call("apply_preset", json!({ "id": p, "ids": [a, b] }));
    let e = t.call("photo", json!({ "id": b }));
    assert_eq!(
        (
            e["edit"]["exposure"].as_f64(),
            e["edit"]["saturation"].as_f64(),
            e["edit"]["contrast"].as_f64()
        ),
        (Some(1.25), Some(20.0), Some(10.0))
    );
    assert_eq!(
        e["history"].as_array().unwrap().last().unwrap()["label"],
        "preset:Bright"
    );
    std::fs::create_dir_all(&t.out).unwrap();
    let f = t.call("export_preset", json!({ "id": p, "dir": t.out }))["path"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(
        t.err("export_preset", json!({ "id": p, "dir": t.out }))
            .code,
        "exists"
    );
    assert_eq!(
        t.err("import_preset", json!({ "path": f })).code,
        "duplicate_name"
    );
    let i = t.call("import_preset", json!({ "path": f, "name": "Bright 2" }));
    let all = t.call("presets", json!({}));
    let imported = all
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["id"] == i["id"])
        .unwrap();
    assert_eq!(imported["edit"]["exposure"], 1.25);
    assert_eq!(
        imported["edit"]["contrast"], 0.0,
        "only the preset groups are stored"
    );
    std::fs::write(t.out.join("bad.json"), r#"{"format":"other"}"#).unwrap();
    assert_eq!(
        t.err("import_preset", json!({ "path": t.out.join("bad.json") }))
            .code,
        "wrong_format"
    );
    t.call("delete_preset", json!({ "id": p }));
    t.call("paste_settings", json!({ "ids": [a], "groups": ["white_balance"], "edit": { "temperature": 4000, "exposure": 3 } }));
    let e = t.call("photo", json!({ "id": a }));
    assert_eq!(
        (
            e["edit"]["temperature"].as_f64(),
            e["edit"]["exposure"].as_f64()
        ),
        (Some(4000.0), Some(1.25))
    );
    assert_eq!(
        t.err(
            "paste_settings",
            json!({ "ids": [a], "groups": ["magic"], "edit": {} })
        )
        .code,
        "invalid"
    );
    let cast = t.id("warm-cast.tif");
    let s = t.call("pick_wb", json!({ "id": cast, "x": 0.15, "y": 0.25 }));
    assert!(s["temperature"].as_f64().unwrap() < 6000.0, "{s}");
    let auto = t.call("auto", json!({ "id": cast }));
    assert!(
        auto["temperature"].as_f64().unwrap() < 6000.0 && auto["wb_found"] == true,
        "{auto}"
    );
}

#[test]
fn xmp_sidecar_only_on_request_and_never_overwritten_silently() {
    let t = setup();
    t.import();
    let id = t.id("gradient.jpg");
    let side = t.root.join("gradient.xmp");
    t.call(
        "set_meta",
        json!({ "ids": [id], "rating": 4, "label": "green", "caption": "Bern & <test>" }),
    );
    t.call("keywords", json!({ "ids": [id], "add": ["Aare"] }));
    assert!(
        !side.exists(),
        "nothing is written without an explicit request"
    );
    let r = t.call("write_xmp", json!({ "ids": [id] }));
    assert_eq!(r["written"][0], side.display().to_string());
    let x = std::fs::read_to_string(&side).unwrap();
    assert!(
        x.contains("xmp:Rating=\"4\"")
            && x.contains("xmp:Label=\"Green\"")
            && x.contains("<rdf:li>Aare</rdf:li>")
            && x.contains("Bern &amp; &lt;test&gt;"),
        "{x}"
    );
    t.call("set_meta", json!({ "ids": [id], "flag": -1 }));
    let e = t.err("write_xmp", json!({ "ids": [id] }));
    assert_eq!(e.code, "sidecars_exist");
    assert!(std::fs::read_to_string(&side)
        .unwrap()
        .contains("xmp:Rating=\"4\""));
    t.call("write_xmp", json!({ "ids": [id], "overwrite": true }));
    assert!(std::fs::read_to_string(&side)
        .unwrap()
        .contains("xmp:Rating=\"-1\""));
    let copy = t.call("virtual_copy", json!({ "id": t.id("patches.png") }))["id"]
        .as_i64()
        .unwrap();
    let r = t.call("write_xmp", json!({ "ids": [copy] }));
    assert_eq!(r["skipped_copies"], json!([copy]));
}

fn decode16(p: &Path) -> (u32, u32, Vec<u16>) {
    let i = image::open(p).unwrap().into_rgb16();
    (i.width(), i.height(), i.into_raw())
}

#[test]
fn export_round_trip_formats_metadata_templates_and_conflicts() {
    let t = setup();
    t.import();
    let (g, pt) = (t.id("gradient.jpg"), t.id("patches.png"));
    t.call("save_edit", json!({ "id": pt, "edit": { "exposure": 0.5, "crop": { "x": 0.0, "y": 0.0, "w": 0.5, "h": 1.0 } } }));
    let dir = t.out.display().to_string();
    let r = t.call("export", json!({ "ids": [pt], "settings": { "dir": dir, "format": "tiff", "bits": 16, "template": "{name}-16" } }));
    let w = &r["written"][0];
    assert_eq!(
        (w["width"].as_i64(), w["height"].as_i64()),
        (Some(45), Some(60))
    );
    let (ew, eh, px) = decode16(Path::new(w["path"].as_str().unwrap()));
    assert_eq!((ew, eh), (45, 60));
    let c = t.host.db().unwrap();
    let photo = catalog::photo(&c, pt).unwrap();
    let e = catalog::edit(&c, pt).unwrap();
    let s = Settings {
        dir: dir.clone(),
        format: export::Format::Tiff,
        bits: 16,
        ..Settings::default()
    };
    let img = export::render_full(&photo, &e, &s).unwrap();
    assert_eq!(
        px,
        openphoto_core::pipeline::to_rgb16(&img, openphoto_core::edit::OutSpace::Srgb),
        "16-bit TIFF holds the rendered values exactly"
    );
    let r = t.call("export", json!({ "ids": [pt], "settings": { "dir": dir, "format": "png", "bits": 16, "template": "{name}-png" } }));
    let (_, _, px2) = decode16(Path::new(r["written"][0]["path"].as_str().unwrap()));
    assert_eq!(px2, px, "16-bit PNG identical to TIFF");
    let r = t.call("export", json!({ "ids": [g], "settings": { "dir": dir, "template": "{date}_{seq:2}_{name}", "resize": "long_edge", "long_edge": 48, "sharpen": "standard" } }));
    let path = PathBuf::from(r["written"][0]["path"].as_str().unwrap());
    assert_eq!(path.file_name().unwrap(), "2026-05-17_01_gradient.jpg");
    let i = image::open(&path).unwrap();
    assert_eq!((i.width(), i.height()), (48, 32));
    let ex = openphoto_core::meta::read(&path).unwrap();
    assert_eq!(ex.make.as_deref(), Some("OpenPhoto"));
    assert_eq!(ex.gps_lat, None, "location is stripped by default");
    let r = t.call("export", json!({ "ids": [g], "settings": { "dir": dir, "template": "{name}-gps", "strip_location": false } }));
    let ex =
        openphoto_core::meta::read(Path::new(r["written"][0]["path"].as_str().unwrap())).unwrap();
    assert!(
        (ex.gps_lat.unwrap() - synth::GPS.0).abs() < 1e-3
            && (ex.gps_lon.unwrap() - synth::GPS.1).abs() < 1e-3
    );
    let r = t.call("export", json!({ "ids": [g], "settings": { "dir": dir, "template": "{name}-none", "metadata": "none" } }));
    assert!(
        openphoto_core::meta::read(Path::new(r["written"][0]["path"].as_str().unwrap())).is_none()
    );
    let r = t.call("export", json!({ "ids": [g], "settings": { "dir": dir, "template": "{name}-c", "metadata": "copyright" } }));
    let ex =
        openphoto_core::meta::read(Path::new(r["written"][0]["path"].as_str().unwrap())).unwrap();
    assert_eq!(
        (ex.make, ex.copyright.as_deref()),
        (None, Some("CC0 synthetic test image"))
    );
    let p3 = t.call("export", json!({ "ids": [g], "settings": { "dir": dir, "template": "{name}-p3", "space": "display_p3" } }));
    let bytes = std::fs::read(p3["written"][0]["path"].as_str().unwrap()).unwrap();
    assert!(
        bytes.windows(4).any(|w| w == b"ICC_"),
        "ICC profile embedded"
    );
    let settings = json!({ "dir": dir, "template": "same" });
    t.call("export", json!({ "ids": [g], "settings": settings }));
    let target = t.out.join("same.jpg");
    let first = std::fs::read(&target).unwrap();
    let plan = t.call(
        "export_plan",
        json!({ "ids": [g, pt], "settings": settings }),
    );
    assert_eq!(
        (plan[0]["conflict"].as_str(), plan[1]["conflict"].as_str()),
        (Some("exists"), Some("duplicate"))
    );
    let e = t.err("export", json!({ "ids": [g], "settings": settings }));
    assert_eq!(e.code, "conflicts");
    assert_eq!(std::fs::read(&target).unwrap(), first);
    let r = t.call(
        "export",
        json!({ "ids": [g], "settings": settings, "on_conflict": "skip" }),
    );
    assert_eq!(r["skipped"].as_array().unwrap().len(), 1);
    let r = t.call(
        "export",
        json!({ "ids": [g, pt], "settings": settings, "on_conflict": "rename" }),
    );
    let names: Vec<String> = r["written"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| {
            Path::new(w["path"].as_str().unwrap())
                .file_name()
                .unwrap()
                .to_string_lossy()
                .to_string()
        })
        .collect();
    assert_eq!(names, ["same (2).jpg", "same (3).jpg"]);
    t.call("save_edit", json!({ "id": g, "edit": { "exposure": -2 } }));
    t.call(
        "export",
        json!({ "ids": [g], "settings": settings, "on_conflict": "overwrite" }),
    );
    assert_ne!(std::fs::read(&target).unwrap(), first);
    assert_eq!(
        t.err(
            "export",
            json!({ "ids": [g], "settings": { "dir": dir, "bits": 16 } })
        )
        .code,
        "jpeg_16_bit"
    );
    assert_eq!(
        t.err(
            "export",
            json!({ "ids": [g], "settings": { "dir": dir, "template": "{nope}" } })
        )
        .code,
        "bad_token"
    );
    assert_eq!(
        t.err(
            "export",
            json!({ "ids": [g], "settings": { "dir": "out" } })
        )
        .code,
        "not_absolute"
    );
    let into_original = t.call(
        "export_plan",
        json!({ "ids": [g], "settings": { "dir": t.root, "template": "{name}" } }),
    );
    assert_eq!(into_original[0]["conflict"], "original");
    let r = t.call("export", json!({ "ids": [g], "settings": { "dir": t.root, "template": "{name}" }, "on_conflict": "overwrite" }));
    assert_eq!(r["written"], json!([]), "the original is never replaced");
    let before = std::fs::read(t.root.join("gradient.jpg")).unwrap();
    let via = t.root.join("day2").join("..").display().to_string();
    let other = json!({ "dir": via, "format": "jpeg", "template": "gradient" });
    let plan = t.call("export_plan", json!({ "ids": [pt], "settings": other }));
    assert_eq!(
        plan[0]["conflict"], "original",
        "another photo's original, reached through a different path"
    );
    let r = t.call(
        "export",
        json!({ "ids": [pt], "settings": other, "on_conflict": "overwrite" }),
    );
    assert_eq!(r["written"], json!([]));
    assert_eq!(std::fs::read(t.root.join("gradient.jpg")).unwrap(), before);
}

#[test]
fn batch_export_reports_progress_and_cancels() {
    let t = setup();
    t.import();
    let ids: Vec<i64> = t
        .call("photos", json!({}))
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["id"].as_i64().unwrap())
        .collect();
    let host = t.host.clone();
    let events = std::sync::Mutex::new(Vec::new());
    let r = t
        .host
        .run(
            "export",
            &json!({ "ids": ids, "job": "exp", "settings": { "dir": t.out, "template": "{seq}" } }),
            &|p| {
                events
                    .lock()
                    .unwrap()
                    .push((p["done"].as_u64().unwrap(), p["total"].as_u64().unwrap()));
                if p["done"] == 1 {
                    host.cancel("exp");
                }
            },
        )
        .unwrap();
    assert_eq!(r["cancelled"], true);
    assert_eq!(r["written"].as_array().unwrap().len(), 1);
    assert_eq!(events.lock().unwrap()[0], (0, ids.len() as u64));
    assert_eq!(std::fs::read_dir(&t.out).unwrap().count(), 1);
    assert_eq!(
        t.call("cancel", json!({ "job": "gone" }))["cancelled"],
        false
    );
}

#[test]
fn catalogue_from_a_newer_version_is_refused_and_folders_can_be_removed() {
    let t = setup();
    t.import();
    let lib = t.call("library", json!({}));
    let fid = lib["folders"][0]["id"].as_i64().unwrap();
    t.call("remove_folder", json!({ "id": fid }));
    assert_eq!(t.call("photos", json!({})), json!([]));
    assert!(t.root.join("gradient.jpg").is_file());
    let c = t.host.db().unwrap();
    c.pragma_update(None, "user_version", 99).unwrap();
    drop(c);
    assert_eq!(t.err("library", json!({})).code, "catalog_newer");
}
