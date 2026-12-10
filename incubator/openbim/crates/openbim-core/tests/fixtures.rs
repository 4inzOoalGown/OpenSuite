use openbim_core::service::Host;
use openbim_core::{compare, ifc, step};
use serde_json::{json, Value};
use std::path::PathBuf;

fn fx(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn load(name: &str) -> ifc::Model {
    ifc::load(&std::fs::read(fx(name)).unwrap(), 24).unwrap()
}

fn call(h: &Host, cmd: &str, args: Value) -> Value {
    h.dispatch(cmd, &args)
        .unwrap_or_else(|e| panic!("{cmd}: {e}"))
}

fn err(h: &Host, cmd: &str, args: Value) -> Value {
    serde_json::from_str(&h.dispatch(cmd, &args).unwrap_err()).unwrap()
}

#[test]
fn architecture_ifc4_structure_units_and_geometry_report() {
    let m = load("architecture.ifc");
    assert_eq!(m.schema, "IFC4");
    assert_eq!(m.unit.scale, 1.0);
    let names: Vec<&str> = m.spatial.iter().map(|s| s.name.as_str()).collect();
    assert!(names.contains(&"EG") && names.contains(&"1.OG") && names.contains(&"House A"));
    let eg = m.spatial.iter().position(|s| s.name == "EG").unwrap();
    assert!(m.spatial[eg]
        .children
        .iter()
        .any(|c| m.spatial[*c].ty == "IFCSPACE"));
    assert_eq!(m.elements.len(), 12);
    let by = |n: &str| m.elements.iter().find(|e| e.name == n).unwrap();
    assert_eq!(by("Railing (advanced B-rep)").geom.kind, "none");
    assert_eq!(
        by("Railing (advanced B-rep)").geom.unsupported,
        vec!["IFCADVANCEDBREP"]
    );
    assert_eq!(by("Stair (revolved, box fallback)").geom.kind, "bbox");
    assert!(by("W-02 East")
        .geom
        .notes
        .contains(&"openings_not_subtracted".to_string()));
    assert_eq!(by("Table").geom.items, vec!["IFCTRIANGULATEDFACESET"]);
    assert_eq!(by("Ceiling panel").geom.items, vec!["IFCPOLYGONALFACESET"]);
    assert_eq!(by("F-01").geom.items, vec!["IFCFACETEDBREP"]);
    let door = by("T-01");
    assert!(door.host.is_some());
    assert_eq!(m.elements[door.host.unwrap() as usize].name, "W-01 South");
    let mc = m.crs.map_conversion.as_ref().unwrap();
    assert_eq!(
        (mc.eastings, mc.northings, mc.orthogonal_height),
        (2600000.0, 1200000.0, 400.0)
    );
    assert_eq!(m.crs.projected_crs.as_ref().unwrap().name, "EPSG:2056");
    assert!((m.crs.site_ref_latitude.unwrap() - (47.0 + 22.0 / 60.0)).abs() < 1e-9);
    let og = m.meshes[m
        .elements
        .iter()
        .position(|e| e.name == "D-OG Slab with shaft")
        .unwrap()]
    .aabb();
    assert!((og.min[2] - 2.75).abs() < 1e-9 && (og.max[2] - 3.0).abs() < 1e-9);
    let w1 = by("W-01 South");
    let props = ifc::element_props(&m, w1.id);
    assert!(props
        .iter()
        .any(|p| p.set == "Pset_WallCommon" && p.name == "FireRating" && p.value == "EI 30"));
    assert!(
        props
            .iter()
            .any(|p| p.name == "AcousticRating" && p.value == "R 45 dB"),
        "type properties"
    );
    assert!(props
        .iter()
        .any(|p| p.name == "NetVolume" && p.kind == "quantity_volume"));
    assert_eq!(ifc::materials(&m, w1.id), vec!["Brick 200"]);
    assert_eq!(w1.type_name.as_deref(), Some("Masonry 200"));
}

#[test]
fn structure_ifc2x3_millimetres_mapped_items_and_booleans() {
    let m = load("structure.ifc");
    assert_eq!(m.schema, "IFC2X3");
    assert_eq!(m.unit.scale, 0.001);
    assert!(m.crs.map_conversion.is_none());
    assert_eq!(m.crs.notes, vec!["ifc2x3_no_map_conversion"]);
    let i = m
        .elements
        .iter()
        .position(|e| e.name == "S-C1 HEA200")
        .unwrap();
    assert_eq!(
        m.elements[i].geom.items,
        vec!["IFCMAPPEDITEM", "IFCEXTRUDEDAREASOLID"]
    );
    assert!(m.elements[i]
        .geom
        .notes
        .contains(&"fillet_ignored".to_string()));
    let b = m.meshes[i].aabb();
    assert!(
        (b.min[0] - 4.9).abs() < 1e-9
            && (b.max[0] - 5.1).abs() < 1e-9
            && (b.max[2] - 2.25).abs() < 1e-9,
        "{b:?}"
    );
    let beam = m.meshes[m
        .elements
        .iter()
        .position(|e| e.name == "S-B1 300x500")
        .unwrap()]
    .aabb();
    assert!(
        (beam.min[1] - 0.6).abs() < 1e-9
            && (beam.max[1] - 7.4).abs() < 1e-9
            && (beam.min[2] - 2.25).abs() < 1e-9,
        "{beam:?}"
    );
    let post = m
        .elements
        .iter()
        .find(|e| e.name == "S-M1 Post (clipped)")
        .unwrap();
    assert!(post
        .geom
        .notes
        .contains(&"boolean_difference_ignored".to_string()));
    assert_eq!(ifc::materials(&m, m.elements[i].id), vec!["S235"]);
}

#[test]
fn mep_generic_flow_segment_is_classified_by_type() {
    let m = load("mep.ifc");
    let r = m
        .elements
        .iter()
        .find(|e| e.ty == "IFCFLOWSEGMENT")
        .unwrap();
    assert_eq!(r.category, "IFCPIPESEGMENT");
    assert_eq!(r.discipline, "mep_hvac");
    assert_eq!(r.geom.items, vec!["IFCSWEPTDISKSOLID"]);
    let light = m
        .elements
        .iter()
        .find(|e| e.ty == "IFCLIGHTFIXTURE")
        .unwrap();
    assert_eq!(light.discipline, "electrical");
    let v = m.elements.iter().find(|e| e.ty == "IFCVALVE").unwrap();
    assert_eq!(
        (v.geom.kind.as_str(), v.geom.unsupported.clone()),
        ("none", vec!["IFCREVOLVEDAREASOLID".to_string()])
    );
}

#[test]
fn revision_comparison_by_globalid() {
    let d = compare::diff(&load("architecture.ifc"), &load("architecture-rev2.ifc"));
    assert_eq!(
        d.added.iter().map(|x| x.name.as_str()).collect::<Vec<_>>(),
        vec!["W-05 Partition"]
    );
    assert_eq!(
        d.removed
            .iter()
            .map(|x| x.name.as_str())
            .collect::<Vec<_>>(),
        vec!["F-01"]
    );
    let ch = |n: &str| d.changed.iter().find(|c| c.name == n).unwrap();
    assert!(ch("W-03 North").geometry);
    assert!((ch("W-03 North").moved.unwrap() - 0.5).abs() < 1e-9);
    assert!(!ch("W-01 South").geometry);
    assert_eq!(
        ch("W-01 South").changes[0].field,
        "Pset_WallCommon.FireRating"
    );
    assert_eq!(ch("T-01a").changes[0].old, "T-01");
    assert_eq!(d.changed.len(), 3);
    assert_eq!(d.unchanged, 8);
}

#[test]
fn malformed_files_report_line_numbers() {
    let mut s = std::fs::read_to_string(fx("mep.ifc")).unwrap();
    s = s.replacen("IFCDUCTSEGMENT(", "IFCDUCTSEGMENT((", 1);
    let e = step::parse(s.as_bytes()).unwrap_err();
    assert!(e.line > 10, "{e}");
    let cut = &s.as_bytes()[..s.len() / 2];
    assert!(step::parse(cut).is_err());
}

fn project() -> (tempfile::TempDir, Host, String, String, String) {
    let dir = tempfile::tempdir().unwrap();
    let h = Host::new(dir.path().join("data"));
    let a = call(&h, "add_model", json!({ "path": fx("architecture.ifc") }))["entry"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let s = call(&h, "add_model", json!({ "path": fx("structure.ifc") }))["entry"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let m = call(
        &h,
        "add_model",
        json!({ "path": fx("mep.ifc"), "discipline": "mep_hvac" }),
    )["entry"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    (dir, h, a, s, m)
}

#[test]
fn federation_alignment_and_clash_detection() {
    let (_d, h, a, s, m) = project();
    assert_eq!(
        err(&h, "add_model", json!({ "path": fx("mep.ifc") }))["code"],
        "duplicate"
    );
    let p = call(&h, "project", json!({}));
    assert_eq!(p["models"].as_array().unwrap().len(), 3);
    assert_eq!(p["models"][1]["entry"]["discipline"], "structural");
    assert_eq!(
        err(&h, "align_georef", json!({ "id": m, "reference": s }))["code"],
        "no_georef"
    );
    let al = call(&h, "align_georef", json!({ "id": m, "reference": a }));
    assert_eq!(al["transform"]["tx"], 10.0);
    let t = call(
        &h,
        "save_clash_test",
        json!({ "test": { "id": "", "name": "MEP vs building", "a": { "models": [m] }, "b": { "models": [a, s] }, "tolerance": 0.001, "clearance": 0.0 } }),
    );
    let r = call(&h, "run_clash", json!({ "id": t["id"] }));
    let last = &r["last"];
    let rows = last["clashes"].as_array().unwrap();
    let pairs: Vec<String> = rows
        .iter()
        .map(|c| {
            format!(
                "{}|{}",
                c["a"]["name"].as_str().unwrap(),
                c["b"]["name"].as_str().unwrap()
            )
        })
        .collect();
    assert_eq!(rows.len(), 5, "{pairs:?}");
    for want in [
        "Supply duct 600x300|S-B1 300x500",
        "Supply duct 600x300|W-04 West",
        "Riser (generic flow segment)|D-EG Floor slab",
        "Heating pipe DN100|W-01 South",
        "Heating pipe DN100|W-03 North",
    ] {
        assert!(
            pairs.contains(&want.to_string()),
            "{want} missing in {pairs:?}"
        );
    }
    assert_eq!(last["suppressed_openings"], 1);
    let duct_beam = rows
        .iter()
        .find(|c| c["b"]["name"] == "S-B1 300x500")
        .unwrap();
    assert!((duct_beam["value"].as_f64().unwrap() - 0.3).abs() < 1e-6);
    assert!((duct_beam["point"][0].as_f64().unwrap() - 5.0).abs() < 1e-6);
    assert!(rows.iter().all(|c| c["status"] == "new"));
    let id = duct_beam["id"].as_str().unwrap().to_string();
    call(
        &h,
        "clash_status",
        json!({ "test": t["id"], "clashes": [id], "status": "approved" }),
    );
    let r2 = call(&h, "run_clash", json!({ "id": t["id"] }));
    let again = r2["last"]["clashes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == id.as_str())
        .unwrap()
        .clone();
    assert_eq!(again["status"], "approved");
    call(
        &h,
        "update_model",
        json!({ "id": m, "transform": { "tx": 10.0, "ty": 0.0, "tz": 5.0, "rz_deg": 0.0 } }),
    );
    let r3 = call(&h, "run_clash", json!({ "id": t["id"] }));
    let rows3 = r3["last"]["clashes"].as_array().unwrap();
    assert!(
        rows3.iter().all(|c| c["status"] == "resolved"),
        "moving MEP up 5 m resolves every clash"
    );
    let t2 = call(
        &h,
        "save_clash_test",
        json!({ "test": { "id": "", "name": "Clearance", "a": { "models": [m] }, "b": { "models": [a, s] }, "tolerance": 0.001, "clearance": 0.15 } }),
    );
    call(
        &h,
        "update_model",
        json!({ "id": m, "transform": al["transform"] }),
    );
    let c = call(&h, "run_clash", json!({ "id": t2["id"] }));
    let cl: Vec<f64> = c["last"]["clashes"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|x| x["kind"] == "clearance")
        .map(|x| (x["value"].as_f64().unwrap() * 1000.0).round())
        .collect();
    assert_eq!(cl, vec![120.0, 50.0]);
    let self_test = call(
        &h,
        "save_clash_test",
        json!({ "test": { "id": "", "name": "Arch", "a": { "models": [a], "categories": ["IFCDOOR", "IFCWINDOW"] }, "b": { "models": [a], "categories": ["IFCWALL"] }, "tolerance": 0.001, "clearance": 0.0 } }),
    );
    let sr = call(&h, "run_clash", json!({ "id": self_test["id"] }));
    assert_eq!(sr["last"]["skipped_hosted"], 2);
    assert_eq!(sr["last"]["clashes"].as_array().unwrap().len(), 0);
}

#[test]
fn issues_bcf_round_trip_and_report() {
    let (d, h, a, s, m) = project();
    call(&h, "align_georef", json!({ "id": m, "reference": a }));
    let t = call(
        &h,
        "save_clash_test",
        json!({ "test": { "id": "", "name": "MEP", "a": { "models": [m] }, "b": { "models": [a, s] }, "tolerance": 0.001, "clearance": 0.0 } }),
    );
    let r = call(&h, "run_clash", json!({ "id": t["id"] }));
    let cid = r["last"]["clashes"][0]["id"].as_str().unwrap().to_string();
    let issue = call(
        &h,
        "issue_from_clash",
        json!({ "test": t["id"], "clash": cid }),
    );
    assert_eq!(issue["topic_type"], "Clash");
    assert_eq!(
        issue["viewpoints"][0]["selection"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        err(
            &h,
            "issue_from_clash",
            json!({ "test": t["id"], "clash": cid })
        )["code"],
        "exists"
    );
    let png = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";
    let snap = call(&h, "save_snapshot", json!({ "png": png }));
    let manual = call(
        &h,
        "save_issue",
        json!({ "issue": { "guid": "", "title": "Check fire rating <W-01> & door", "description": "Ünïcödé text", "priority": "High", "labels": ["Fire"], "assigned_to": "arch@example.org", "creation_date": "", "creation_author": "", "viewpoints": [{ "guid": "", "camera": { "position": [1.0, 2.0, 3.0], "direction": [0.0, 1.0, 0.0], "up": [0.0, 0.0, 1.0], "fov": 60.0 }, "selection": ["abc"], "clipping": [{ "location": [0.0, 0.0, 1.5], "direction": [0.0, 0.0, -1.0] }], "snapshot": snap["snapshot"] }] } }),
    );
    call(
        &h,
        "add_comment",
        json!({ "guid": manual["guid"], "text": "Please check" }),
    );
    let mut edited = manual.clone();
    edited["status"] = json!("In Progress");
    let saved = call(&h, "save_issue", json!({ "issue": edited }));
    assert_eq!(
        saved["comments"].as_array().unwrap().len(),
        0,
        "save replaces the issue as sent"
    );
    call(
        &h,
        "add_comment",
        json!({ "guid": manual["guid"], "text": "Second" }),
    );
    for v in ["2.1", "3.0"] {
        let out = d.path().join(format!("x{v}.bcf"));
        let e = call(&h, "bcf_export", json!({ "path": out, "version": v }));
        assert_eq!(e["topics"], 2);
        let h2 = Host::new(d.path().join(format!("other{v}")));
        let imp = call(&h2, "bcf_import", json!({ "path": out }));
        assert_eq!(imp["added"], 2);
        assert_eq!(imp["report"]["version"], v);
        assert_eq!(imp["report"]["snapshots"], 1);
        assert!(
            imp["report"]["warnings"].as_array().unwrap().is_empty(),
            "{}",
            imp["report"]["warnings"]
        );
        let list = call(&h2, "issues", json!({}));
        let x = list
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["guid"] == manual["guid"])
            .unwrap();
        assert_eq!(x["title"], "Check fire rating <W-01> & door");
        assert_eq!(x["description"], "Ünïcödé text");
        assert_eq!(x["status"], "In Progress");
        assert_eq!(x["priority"], "High");
        assert_eq!(x["labels"], json!(["Fire"]));
        assert_eq!(x["comments"][0]["text"], "Second");
        assert_eq!(
            x["viewpoints"][0]["camera"]["position"],
            json!([1.0, 2.0, 3.0])
        );
        assert_eq!(
            x["viewpoints"][0]["clipping"][0]["location"],
            json!([0.0, 0.0, 1.5])
        );
        assert_eq!(x["viewpoints"][0]["selection"], json!(["abc"]));
        let again = call(&h2, "bcf_import", json!({ "path": out }));
        assert_eq!(
            (again["added"].as_i64(), again["updated"].as_i64()),
            (Some(0), Some(2))
        );
    }
    let rep = call(
        &h,
        "report",
        json!({ "dir": d.path().join("rep"), "lang": "de" }),
    );
    assert_eq!(rep["clashes"], 5);
    let md = std::fs::read_to_string(d.path().join("rep/coordination-report.md")).unwrap();
    assert!(
        md.contains("Koordinationsbericht")
            && md.contains("Luftkanal × Träger")
            && md.contains("Check fire rating")
    );
    let js: Value = serde_json::from_str(
        &std::fs::read_to_string(d.path().join("rep/coordination-report.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(js["models"].as_array().unwrap().len(), 3);
    let html = std::fs::read_to_string(d.path().join("rep/coordination-report.html")).unwrap();
    assert!(html.contains("&lt;W-01&gt; &amp; door"));
}

#[test]
fn transformed_copy_moves_root_placements_only_in_the_copy() {
    let (d, h, a, _s, m) = project();
    let before = std::fs::read(fx("mep.ifc")).unwrap();
    call(&h, "align_georef", json!({ "id": m, "reference": a }));
    call(
        &h,
        "update_model",
        json!({ "id": m, "transform": { "tx": 10.0, "ty": 2.0, "tz": 0.5, "rz_deg": 90.0 } }),
    );
    let out = d.path().join("moved.ifc");
    let r = call(&h, "export_copy", json!({ "id": m, "path": out }));
    assert_eq!(r["placements"], 1);
    assert_eq!(
        std::fs::read(fx("mep.ifc")).unwrap(),
        before,
        "source file unchanged"
    );
    assert_eq!(
        err(&h, "export_copy", json!({ "id": m, "path": fx("mep.ifc") }))["code"],
        "same_file"
    );
    let orig = load("mep.ifc");
    let moved = ifc::load(&std::fs::read(&out).unwrap(), 24).unwrap();
    let p = call(&h, "project", json!({}));
    let t: openbim_core::project::Transform =
        serde_json::from_value(p["models"][2]["entry"]["transform"].clone()).unwrap();
    let mx = t.matrix();
    for (a, b) in orig.meshes.iter().zip(moved.meshes.iter()) {
        for (p, q) in a.pos.iter().zip(b.pos.iter()) {
            let w = mx.apply(*p);
            assert!((0..3).all(|i| (w[i] - q[i]).abs() < 1e-6), "{w:?} vs {q:?}");
        }
    }
}

#[test]
fn crlf_line_endings_parse_the_same() {
    let raw = std::fs::read_to_string(fx("architecture.ifc"))
        .unwrap()
        .replace("\r\n", "\n");
    let a = ifc::load(raw.as_bytes(), 24).unwrap();
    let b = ifc::load(raw.replace('\n', "\r\n").as_bytes(), 24).unwrap();
    assert_eq!(a.elements.len(), b.elements.len());
    let tris = |m: &ifc::Model| m.meshes.iter().map(|x| x.idx.len()).sum::<usize>();
    assert_eq!(tris(&a), tris(&b));
    assert_eq!(compare::diff(&a, &b).changed.len(), 0);
}
