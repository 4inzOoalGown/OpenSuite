use opencable_core::service::Host;
use opencable_core::xlsx;
use serde_json::{json, Value};

fn host() -> (tempfile::TempDir, Host) {
    let d = tempfile::tempdir().unwrap();
    let h = Host::new(d.path().join("data"));
    (d, h)
}

fn ok(h: &Host, cmd: &str, args: Value) -> Value {
    h.run(cmd, &args).unwrap_or_else(|e| panic!("{cmd}: {e:?}"))
}

fn code(h: &Host, cmd: &str, args: Value) -> String {
    h.run(cmd, &args).unwrap_err().code.to_string()
}

#[test]
fn edit_route_undo_redo_and_save_with_backup() {
    let (d, h) = host();
    let s = ok(&h, "new", json!({ "sample": true }));
    assert_eq!(s["analysis"]["totals"]["cables"], 48);
    assert_eq!(s["dirty"], false);
    let r = ok(
        &h,
        "upsert_cable",
        json!({ "cable": { "type_id": "T2", "from": "E1", "to": "E3", "system": "P" } }),
    );
    let id = r["result"]["id"].as_str().unwrap().to_string();
    assert_eq!(r["result"]["tag"], "WP-018");
    let s = ok(&h, "snapshot", json!({}));
    assert_eq!(s["dirty"], true);
    assert_eq!(s["undo"], "cable");
    let i = s["project"]["cables"]
        .as_array()
        .unwrap()
        .iter()
        .position(|c| c["id"] == id.as_str())
        .unwrap();
    assert_eq!(s["analysis"]["routes"][i]["state"], "routed");
    assert_eq!(
        s["analysis"]["routes"][i]["nodes"],
        json!(["C0", "C1", "C2", "B2"])
    );
    let r = ok(
        &h,
        "upsert_segment",
        json!({ "segment": { "id": "S8", "from": "B1", "to": "B2", "kind": "tray", "width_mm": 200, "height_mm": 60, "compartments": [{ "name": "A", "width_mm": 120 }, { "name": "B", "width_mm": 80 }] } }),
    );
    assert_eq!(r["affected"], json!([]));
    ok(&h, "delete_segment", json!({ "id": "S2" }));
    let s = ok(&h, "snapshot", json!({}));
    assert!(
        s["affected"]
            .as_array()
            .unwrap()
            .iter()
            .any(|a| a == id.as_str()),
        "{}",
        s["affected"]
    );
    assert_eq!(
        s["analysis"]["routes"][i]["nodes"],
        json!(["C0", "C1", "B1", "B2"])
    );
    ok(&h, "undo", json!({}));
    let s = ok(&h, "snapshot", json!({}));
    assert_eq!(
        s["analysis"]["routes"][i]["nodes"],
        json!(["C0", "C1", "C2", "B2"])
    );
    assert_eq!(s["redo"], "delete segment");
    ok(&h, "redo", json!({}));
    assert_eq!(
        ok(&h, "snapshot", json!({}))["analysis"]["routes"][i]["nodes"],
        json!(["C0", "C1", "B1", "B2"])
    );
    assert_eq!(code(&h, "redo", json!({})), "nothing_to_undo");
    let f = d.path().join("p.ocable.json");
    let r = ok(&h, "save", json!({ "path": f }));
    assert_eq!(r["backup"], Value::Null);
    ok(&h, "set_name", json!({ "name": "Renamed" }));
    let r = ok(&h, "save", json!({}));
    assert!(r["backup"].as_str().unwrap().ends_with("p.ocable.json.bak"));
    ok(&h, "new", json!({}));
    let s = ok(&h, "open", json!({ "path": f }));
    assert_eq!(s["project"]["name"], "Renamed");
    assert_eq!(s["dirty"], false);
    let info = ok(&h, "info", json!({}));
    assert!(info["recent"][0]
        .as_str()
        .unwrap()
        .ends_with("p.ocable.json"));
}

#[test]
fn unsaved_changes_need_force() {
    let (_d, h) = host();
    ok(&h, "new", json!({ "sample": true }));
    ok(&h, "set_name", json!({ "name": "X" }));
    assert_eq!(code(&h, "new", json!({})), "unsaved_changes");
    assert_eq!(
        code(&h, "open", json!({ "path": "nope.json" })),
        "unsaved_changes"
    );
    ok(&h, "new", json!({ "force": true, "name": "Empty" }));
    let s = ok(&h, "snapshot", json!({}));
    assert_eq!(s["project"]["name"], "Empty");
    assert_eq!(s["project"]["cable_types"].as_array().unwrap().len(), 8);
    assert_eq!(s["project"]["cable_types"][0]["sample"], true);
}

#[test]
fn validation_and_references_are_enforced() {
    let (_d, h) = host();
    ok(&h, "new", json!({ "sample": true }));
    assert_eq!(code(&h, "delete_type", json!({ "id": "T2" })), "in_use");
    assert_eq!(
        code(&h, "delete_equipment", json!({ "id": "E1" })),
        "in_use"
    );
    assert_eq!(code(&h, "delete_node", json!({ "id": "C0" })), "in_use");
    assert_eq!(
        code(
            &h,
            "upsert_cable",
            json!({ "cable": { "tag": "wp-001", "type_id": "T2", "from": "E1", "to": "E3" } })
        ),
        "duplicate_tag"
    );
    assert_eq!(
        code(
            &h,
            "upsert_cable",
            json!({ "cable": { "type_id": "T2", "from": "E1", "to": "E1" } })
        ),
        "same_equipment"
    );
    assert_eq!(
        code(
            &h,
            "upsert_cable",
            json!({ "cable": { "type_id": "nope", "from": "E1", "to": "E2" } })
        ),
        "not_found"
    );
    assert_eq!(
        code(
            &h,
            "upsert_segment",
            json!({ "segment": { "from": "C0", "to": "C0", "kind": "tray", "width_mm": 100, "height_mm": 60 } })
        ),
        "same_node"
    );
    assert_eq!(
        code(
            &h,
            "upsert_segment",
            json!({ "segment": { "from": "C0", "to": "B1", "kind": "tray", "width_mm": 100, "height_mm": 60, "compartments": [{ "name": "A", "width_mm": 80 }, { "name": "B", "width_mm": 40 }] } })
        ),
        "compartments_too_wide"
    );
    assert_eq!(
        code(
            &h,
            "upsert_type",
            json!({ "type": { "name": "X", "outer_diameter_mm": 0, "category": "power" } })
        ),
        "not_positive"
    );
    assert_eq!(
        code(
            &h,
            "upsert_type",
            json!({ "type": { "name": "X", "outer_diameter_mm": 5, "category": "steam" } })
        ),
        "not_found"
    );
    assert_eq!(
        code(
            &h,
            "set_settings",
            json!({ "settings": { "max_fill_percent": 40, "warn_fill_percent": 50 } })
        ),
        "warn_above_max"
    );
    assert_eq!(
        code(
            &h,
            "set_settings",
            json!({ "settings": { "numbering": { "pattern": "W-", "start": 1 } } })
        ),
        "pattern_needs_n"
    );
    assert_eq!(
        code(
            &h,
            "set_categories",
            json!({ "categories": [{ "id": "power", "name": "P" }], "rules": [] })
        ),
        "in_use"
    );
    assert_eq!(
        code(
            &h,
            "set_categories",
            json!({ "categories": [{ "id": "a", "name": "A" }], "rules": [{ "a": "a", "b": "a", "kind": "separate_segment" }] })
        ),
        "rule_same_category"
    );
    assert_eq!(code(&h, "frobnicate", json!({})), "unknown_command");
    assert_eq!(
        ok(&h, "snapshot", json!({}))["undo"],
        Value::Null,
        "failed edits leave no undo step"
    );
    let r = ok(&h, "delete_node", json!({ "id": "K1", "cascade": true }));
    assert_eq!(r["result"], 1);
    let e = ok(&h, "snapshot", json!({}));
    assert!(e["project"]["equipment"]
        .as_array()
        .unwrap()
        .iter()
        .all(|x| x["node"] != "K1"));
}

#[test]
fn bulk_status_renumber_and_duplicate() {
    let (_d, h) = host();
    let s = ok(&h, "new", json!({ "sample": true }));
    let ids: Vec<String> = s["project"]["cables"]
        .as_array()
        .unwrap()
        .iter()
        .take(3)
        .map(|c| c["id"].as_str().unwrap().to_string())
        .collect();
    let r = ok(
        &h,
        "set_cable_field",
        json!({ "ids": ids, "field": "status", "value": "pulled" }),
    );
    assert_eq!(r["result"], 3);
    let s = ok(&h, "snapshot", json!({}));
    assert_eq!(s["analysis"]["totals"]["locked"], 3);
    ok(
        &h,
        "set_cable_field",
        json!({ "ids": [ids[0]], "field": "drum", "value": "D-01" }),
    );
    let pl = ok(&h, "pulling", json!({}));
    assert_eq!(pl[0]["drum"], "D-01");
    let r = ok(&h, "duplicate_cable", json!({ "id": ids[0] }));
    assert_eq!(r["result"]["tag"], "WP-018");
    ok(
        &h,
        "set_settings",
        json!({ "settings": { "numbering": { "pattern": "K{n:04}", "start": 10 } } }),
    );
    let r = ok(&h, "renumber", json!({}));
    let changes = r["result"].as_array().unwrap();
    assert_eq!(changes.len(), 46, "planned cables only");
    let s = ok(&h, "snapshot", json!({}));
    let tags: Vec<&str> = s["project"]["cables"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["tag"].as_str().unwrap())
        .collect();
    assert!(tags.contains(&"K0010"));
    assert!(tags.contains(&"WP-001"), "pulled cables keep their tag");
    assert_eq!(
        ok(
            &h,
            "preview_tag",
            json!({ "pattern": "{from}>{to}-{n:02}" })
        ),
        json!("=HV01>=UV01-10")
    );
    let m = ok(&h, "materials", json!({}));
    assert!(m["trays"].as_array().unwrap().len() >= 4);
}

#[test]
fn exports_write_files_and_ifc_import_is_undoable() {
    let (d, h) = host();
    ok(&h, "new", json!({ "sample": true }));
    for (kind, name) in [
        ("csv_cables", "c.csv"),
        ("csv_pulling", "p.csv"),
        ("csv_segments", "s.csv"),
        ("csv_materials", "m.csv"),
        ("csv_issues", "i.csv"),
        ("xlsx", "x.xlsx"),
        ("html", "r.html"),
        ("md", "r.md"),
        ("ifc", "r.ifc"),
    ] {
        let f = d.path().join("out").join(name);
        let r = ok(
            &h,
            "export",
            json!({ "kind": kind, "path": f, "lang": "de", "delimiter": ";" }),
        );
        assert_eq!(
            r["bytes"].as_u64().unwrap() as usize,
            std::fs::metadata(&f).unwrap().len() as usize,
            "{kind}"
        );
    }
    let c = std::fs::read_to_string(d.path().join("out/c.csv")).unwrap();
    assert!(c.starts_with("\u{feff}Kennzeichen;Kabeltyp;"));
    let x = xlsx::read(&std::fs::read(d.path().join("out/x.xlsx")).unwrap()).unwrap();
    assert_eq!(x.len(), 5);
    assert_eq!(
        code(
            &h,
            "export",
            json!({ "kind": "pdf", "path": d.path().join("x.pdf") })
        ),
        "invalid"
    );
    assert_eq!(
        code(
            &h,
            "export",
            json!({ "kind": "md", "path": d.path().join("x.md"), "delimiter": "|" })
        ),
        "invalid"
    );
    let fx = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/sample-mm.ifc");
    let pv = ok(&h, "ifc_preview", json!({ "path": fx }));
    assert_eq!(pv["segments"].as_array().unwrap().len(), 3);
    let before = ok(&h, "snapshot", json!({}))["project"]["segments"]
        .as_array()
        .unwrap()
        .len();
    let r = ok(&h, "ifc_import", json!({ "path": fx, "tolerance": 0.05 }));
    assert_eq!(r["result"]["segments_added"], 3);
    let after = ok(&h, "snapshot", json!({}))["project"]["segments"]
        .as_array()
        .unwrap()
        .len();
    assert_eq!(after, before + 4);
    ok(&h, "undo", json!({}));
    assert_eq!(
        ok(&h, "snapshot", json!({}))["project"]["segments"]
            .as_array()
            .unwrap()
            .len(),
        before
    );
    assert_eq!(
        code(
            &h,
            "ifc_preview",
            json!({ "path": d.path().join("missing.ifc") })
        ),
        "io"
    );
    std::fs::write(d.path().join("bad.ifc"), "hello").unwrap();
    assert_eq!(
        code(
            &h,
            "ifc_preview",
            json!({ "path": d.path().join("bad.ifc") })
        ),
        "not_ifc"
    );
    let f = d.path().join("p.json");
    ok(&h, "save", json!({ "path": f }));
    assert_eq!(
        code(&h, "export", json!({ "kind": "md", "path": f })),
        "would_overwrite_project"
    );
}
