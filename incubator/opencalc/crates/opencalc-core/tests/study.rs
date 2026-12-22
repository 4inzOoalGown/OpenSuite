use opencalc_core::project::{ComparisonInput, EntryInput, Store};
use opencalc_core::service::dispatch;
use opencalc_core::study::Variant;
use serde_json::{json, Map, Value};
use std::fs;
use std::path::Path;

fn map(v: Value) -> Map<String, Value> {
    v.as_object().unwrap().clone()
}

fn call(cmd: &str, args: Value) -> Value {
    dispatch(Path::new("."), cmd, &args).unwrap()
}

fn ohm(u: &str, r: &str) -> Value {
    json!({ "U": { "value": u, "unit": "V" }, "R": { "value": r, "unit": "Ω" } })
}

fn close(v: &Value, b: f64) {
    let a = v.as_f64().unwrap();
    assert!((a - b).abs() <= 1e-9 * b.abs().max(1e-12), "{a} != {b}");
}

#[test]
fn sweep_marks_the_current_value_and_uses_one_unit_per_column() {
    let s = call(
        "sweep",
        json!({ "calc": "ohm", "mode": "I", "inputs": ohm("230", "100"), "vary": "U", "from": "100", "to": "400", "points": 4 }),
    );
    let rows = s["rows"].as_array().unwrap();
    let xs: Vec<f64> = rows.iter().map(|r| r["x"].as_f64().unwrap()).collect();
    assert_eq!(xs, [100.0, 200.0, 230.0, 300.0, 400.0]);
    assert_eq!(rows.iter().filter(|r| r["current"] == true).count(), 1);
    assert_eq!(rows[2]["current"], true);
    assert_eq!(s["columns"].as_array().unwrap().len(), 1);
    assert_eq!(s["columns"][0]["unit"], "A");
    close(&rows[0]["cells"][0]["value"], 1.0);
    close(&rows[2]["cells"][0]["value"], 2.3);
    assert_eq!(rows[4]["cells"][0]["text"], "4.000");
    assert_eq!(s["current"], "230 V");
    assert_eq!(s["current_in_range"], true);
}

#[test]
fn every_sweep_point_equals_the_single_calculation() {
    let inputs = json!({ "system": "three", "l": { "value": "50", "unit": "m" }, "I": { "value": "20", "unit": "A" }, "Rp": { "value": "1.83", "unit": "Ω/km" }, "Xp": { "value": "0.08", "unit": "Ω/km" }, "cosphi": { "value": "0.9", "unit": "" }, "Un": { "value": "400", "unit": "V" } });
    let s = call(
        "sweep",
        json!({ "calc": "vdrop", "inputs": inputs, "vary": "l", "from": "10", "to": "110", "points": 11 }),
    );
    for r in s["rows"].as_array().unwrap() {
        let mut one = inputs.clone();
        one["l"]["value"] = json!(r["x"].as_f64().unwrap().to_string());
        let o = call("calculate", json!({ "calc": "vdrop", "inputs": one }));
        let du = o["results"]
            .as_array()
            .unwrap()
            .iter()
            .find(|x| x["key"] == "du")
            .unwrap();
        close(&r["cells"][1]["value"], du["value"].as_f64().unwrap());
    }
}

#[test]
fn invalid_points_are_gaps_with_a_reason() {
    let s = call(
        "sweep",
        json!({ "calc": "led", "lang": "de", "vary": "n", "from": "1", "to": "8", "points": 8,
            "inputs": { "Us": { "value": "12", "unit": "V" }, "Uf": { "value": "2", "unit": "V" }, "n": { "value": "3", "unit": "" }, "If": { "value": "20", "unit": "mA" }, "series": "E24" } }),
    );
    let rows = s["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 8);
    for (i, r) in rows.iter().enumerate() {
        let ok = i < 5;
        assert_eq!(r["ok"], ok, "{r}");
        assert_eq!(
            r["reason"].as_str().unwrap().contains("Speisespannung"),
            !ok
        );
        assert_eq!(r["cells"][0].is_null(), !ok);
    }
    let s = call(
        "sweep",
        json!({ "calc": "ohm", "mode": "I", "inputs": ohm("230", "100"), "vary": "R", "from": "-10", "to": "10", "points": 5 }),
    );
    let ok: Vec<bool> = s["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["ok"].as_bool().unwrap())
        .collect();
    assert_eq!(ok, [false, false, false, true, true]);
    assert_eq!(s["current_in_range"], false);
}

#[test]
fn sweep_over_list_values_and_default_ranges() {
    let list = json!({ "R": [{ "value": "100", "unit": "Ω" }, { "value": "0,1", "unit": "kΩ" }] });
    let s = call(
        "sweep",
        json!({ "calc": "resistors", "mode": "series", "lang": "de", "inputs": list, "vary": "R.1", "points": 3 }),
    );
    assert_eq!(
        (s["from_text"].as_str(), s["to_text"].as_str()),
        (Some("0.05"), Some("0.15"))
    );
    assert_eq!(s["input"]["sym"], "R_2");
    assert_eq!(s["input"]["unit"], "kΩ");
    let v: Vec<f64> = s["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["cells"][0]["value"].as_f64().unwrap())
        .collect();
    assert_eq!(v, [150.0, 200.0, 250.0]);
    let cat = call("catalog", json!({}));
    for c in cat["groups"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|g| g["calcs"].as_array().unwrap())
    {
        for m in c["modes"].as_array().unwrap() {
            let mut inputs = Map::new();
            for i in c["inputs"].as_array().unwrap() {
                let v = json!({ "value": i["example"], "unit": i["default_unit"] });
                match i["kind"].as_str().unwrap() {
                    "number" => inputs.insert(i["key"].as_str().unwrap().into(), v),
                    "list" => inputs.insert(i["key"].as_str().unwrap().into(), json!([v, v])),
                    _ => None,
                };
            }
            for i in c["inputs"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|i| i["kind"] == "number")
            {
                if !i["modes"].as_array().unwrap().is_empty()
                    && !i["modes"].as_array().unwrap().contains(&m["id"])
                    || !i["when"].is_null()
                {
                    continue;
                }
                let s = call(
                    "sweep",
                    json!({ "calc": c["id"], "mode": m["id"], "inputs": inputs, "vary": i["key"] }),
                );
                assert_eq!(s["errors"], json!([]), "{} {}", c["id"], i["key"]);
                let rows = s["rows"].as_array().unwrap();
                let ok = rows.iter().filter(|r| r["ok"] == true).count();
                assert!(
                    ok * 2 >= rows.len(),
                    "{} {}: {ok} of {}",
                    c["id"],
                    i["key"],
                    rows.len()
                );
                assert!(
                    rows.iter().any(|r| r["current"] == true),
                    "{} {}",
                    c["id"],
                    i["key"]
                );
            }
        }
    }
}

#[test]
fn sweep_checks_the_range_and_the_input() {
    let base = |from: &str, to: &str, points: u64| {
        call(
            "sweep",
            json!({ "calc": "ohm", "inputs": ohm("230", "100"), "vary": "U", "from": from, "to": to, "points": points }),
        )
    };
    for (s, key) in [
        (base("abc", "10", 5), "from"),
        (base("10", "10", 5), "to"),
        (base("20", "10", 5), "to"),
        (base("1", "10", 1), "points"),
        (base("1", "10", 100_000), "points"),
        (base("-1e308", "1e308", 5), "to"),
    ] {
        assert_eq!(s["errors"][0]["key"], key);
        assert_eq!(s["rows"], json!([]));
    }
    for vary in ["nope", "U.1", "R.x", "R.0", ""] {
        let e = dispatch(
            Path::new("."),
            "sweep",
            &json!({ "calc": "ohm", "vary": vary, "inputs": {} }),
        );
        assert!(e.unwrap_err().contains("unknown input"), "{vary}");
    }
    let e = dispatch(
        Path::new("."),
        "sweep",
        &json!({ "calc": "resistors", "vary": "R.7", "inputs": { "R": [] } }),
    );
    assert!(e.unwrap_err().contains("unknown input"));
}

#[test]
fn csv_is_written_once_and_never_overwrites() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("a.csv");
    let args = json!({ "calc": "ohm", "mode": "I", "lang": "de", "inputs": ohm("5", "3"), "vary": "R", "from": "-3", "to": "3", "points": 3, "path": out });
    let r = dispatch(dir.path(), "export_csv", &args).unwrap();
    assert_eq!(r["rows"], 3);
    let text = fs::read_to_string(&out).unwrap();
    let lines: Vec<&str> = text.trim_start_matches('\u{feff}').split("\r\n").collect();
    assert_eq!(lines[0], "Widerstand R [Ω];Strom I [A];Hinweis");
    assert_eq!(lines[1], "-3;;Widerstand muss grösser als 0 sein.");
    assert_eq!(lines[3], "3;1.66666666667;aktueller Wert");
    fs::write(&out, "mine").unwrap();
    let e = dispatch(dir.path(), "export_csv", &args).unwrap_err();
    assert!(e.starts_with("exists:"), "{e}");
    let mut forced = args.clone();
    forced["overwrite"] = json!(true);
    assert!(dispatch(dir.path(), "export_csv", &forced).is_err());
    assert_eq!(fs::read_to_string(&out).unwrap(), "mine");
    for bad in ["a.txt", "missing/a.csv"] {
        let mut a = args.clone();
        a["path"] = json!(dir.path().join(bad));
        assert!(dispatch(dir.path(), "export_csv", &a).is_err());
    }
    let mut a = args;
    a["from"] = json!("9");
    a["path"] = json!(dir.path().join("b.csv"));
    assert!(dispatch(dir.path(), "export_csv", &a).is_err());
    assert!(!dir.path().join("b.csv").exists());
}

#[test]
fn compare_highlights_inputs_and_shows_differences() {
    let c = call(
        "compare",
        json!({ "calc": "ohm", "mode": "I", "variants": [
            { "name": "A", "inputs": ohm("230", "100") },
            { "name": "B", "inputs": { "U": { "value": "0.23", "unit": "kV" }, "R": { "value": "50", "unit": "Ω" } } },
            { "name": "C", "inputs": ohm("230", "0") } ] }),
    );
    let input = |k: &str| {
        c["inputs"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["key"] == k)
            .unwrap()
            .clone()
    };
    assert_eq!(input("U")["differs"], false);
    let r = input("R");
    assert_eq!(r["differs"], true);
    assert_eq!(r["cells"][1]["differs"], true);
    assert!(r["cells"][2].is_null());
    let i = &c["results"][0];
    assert_eq!(i["cells"][0]["text"], "2.300 A");
    assert_eq!(i["cells"][1]["text"], "4.600 A");
    assert_eq!(i["cells"][1]["diff"], "+2.300 A");
    assert_eq!(i["cells"][1]["percent"], "+100 %");
    assert!(i["cells"][2].is_null());
    assert_eq!(c["variants"][2]["ok"], false);
    assert!(c["variants"][2]["errors"][0]["message"]
        .as_str()
        .unwrap()
        .contains("greater than 0"));
}

#[test]
fn compare_handles_choices_currencies_and_percent() {
    let cost = |t: &str, u: &str| json!({ "E": { "value": "100", "unit": "kWh" }, "tariff": { "value": t, "unit": u } });
    let c = call(
        "compare",
        json!({ "calc": "cost", "variants": [
            { "name": "A", "inputs": cost("30", "Rp./kWh") },
            { "name": "B", "inputs": cost("0.25", "CHF/kWh") },
            { "name": "C", "inputs": cost("30", "ct/kWh") } ] }),
    );
    let k = &c["results"][0]["cells"];
    assert_eq!(
        (k[1]["diff"].as_str(), k[1]["percent"].as_str()),
        (Some("−5.00 CHF"), Some("−16.7 %"))
    );
    assert_eq!(k[2]["text"], "30.00 EUR");
    assert_eq!(k[2]["differs"], true);
    assert!(k[2]["diff"].is_null());
    let wire = |m: &str, a: &str| json!({ "material": m, "l": { "value": "100", "unit": "m" }, "A": { "value": a, "unit": "mm²" }, "theta": { "value": "20", "unit": "°C" } });
    let c = call(
        "compare",
        json!({ "calc": "conductor", "lang": "de", "variants": [
            { "name": "Cu", "inputs": wire("cu", "10") }, { "name": "Al", "inputs": wire("al", "16") } ] }),
    );
    let rows = c["inputs"].as_array().unwrap();
    assert_eq!(rows[0]["key"], "material");
    assert_eq!(rows[0]["cells"][1]["text"], "Aluminium (Al)");
    let differing: Vec<&str> = rows
        .iter()
        .filter(|r| r["differs"] == true)
        .map(|r| r["key"].as_str().unwrap())
        .collect();
    assert_eq!(differing, ["material", "A", "rho", "alpha"]);
    let vd = |l: &str| json!({ "system": "single", "l": { "value": l, "unit": "m" }, "I": { "value": "10", "unit": "A" }, "Rp": { "value": "10", "unit": "Ω/km" }, "Xp": { "value": "0", "unit": "Ω/km" }, "cosphi": { "value": "1", "unit": "" }, "Un": { "value": "200", "unit": "V" } });
    let c = call(
        "compare",
        json!({ "calc": "vdrop", "lang": "de", "variants": [{ "name": "a", "inputs": vd("10") }, { "name": "b", "inputs": vd("20") }] }),
    );
    let du = c["results"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["key"] == "du")
        .unwrap()
        .clone();
    assert_eq!(du["cells"][1]["diff"], "+1.000 %-Punkte");
    assert!(du["cells"][1]["percent"].is_null());
    for n in [0usize, 1, 7] {
        let v = vec![json!({ "name": "x", "inputs": {} }); n];
        assert!(dispatch(
            Path::new("."),
            "compare",
            &json!({ "calc": "ohm", "variants": v })
        )
        .is_err());
    }
}

fn comparison(names: &[&str]) -> ComparisonInput {
    ComparisonInput {
        id: None,
        name: "Heizung klein oder gross".into(),
        calc: "ohm".into(),
        mode: "I".into(),
        notes: "Vergleichsnotiz".into(),
        variants: names
            .iter()
            .enumerate()
            .map(|(i, n)| Variant {
                name: (*n).into(),
                inputs: map(ohm("230", &((i + 1) * 23).to_string())),
            })
            .collect(),
    }
}

#[test]
fn comparisons_are_saved_updated_copied_and_deleted() {
    let dir = tempfile::tempdir().unwrap();
    let s = Store::new(dir.path());
    let p = s.create("P").unwrap();
    let raw = |id: &str| -> Value {
        serde_json::from_slice(&fs::read(s.dir().join(format!("{id}.json"))).unwrap()).unwrap()
    };
    assert_eq!(raw(&p.id)["format"], 1);
    assert!(raw(&p.id).get("comparisons").is_none());
    let (saved, id) = s.save_comparison(&p.id, comparison(&["A", " B "])).unwrap();
    assert_eq!(saved.comparisons[0].variants[1].name, "B");
    assert_eq!(raw(&p.id)["format"], 2);
    assert_eq!(s.get(&p.id).unwrap(), saved);
    let mut upd = comparison(&["A", "B", "C"]);
    upd.id = Some(id.clone());
    let (saved, same) = s.save_comparison(&p.id, upd).unwrap();
    assert_eq!((same, saved.comparisons.len()), (id.clone(), 1));
    assert_eq!(saved.comparisons[0].variants.len(), 3);
    let copy = s.duplicate(&p.id, None).unwrap();
    assert_ne!(copy.comparisons[0].id, id);
    assert_eq!(copy.comparisons[0].variants, saved.comparisons[0].variants);
    assert_eq!(raw(&copy.id)["format"], 2);
    s.delete_comparison(&p.id, &id).unwrap();
    assert_eq!(raw(&p.id)["format"], 1);
    assert!(s.delete_comparison(&p.id, &id).is_err());
    for bad in [
        comparison(&["A"]),
        comparison(&["a"; 7]),
        comparison(&["A", " "]),
    ] {
        assert!(s.save_comparison(&p.id, bad).is_err());
    }
    let mut big = comparison(&["A", "B"]);
    big.variants[0]
        .inputs
        .insert("x".into(), json!("y".repeat(70_000)));
    assert!(s
        .save_comparison(&p.id, big)
        .unwrap_err()
        .contains("too large"));
    let mut unknown = comparison(&["A", "B"]);
    unknown.calc = "cable_sizing".into();
    assert!(s.save_comparison(&p.id, unknown).is_err());
}

fn pdf_text(path: &Path) -> String {
    let doc = lopdf::Document::load(path).unwrap();
    let pages: Vec<u32> = doc.get_pages().keys().copied().collect();
    let t = doc.extract_text(&pages).unwrap();
    t.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[test]
fn comparisons_are_part_of_the_pdf() {
    let dir = tempfile::tempdir().unwrap();
    let s = Store::new(dir.path());
    let p = s.create("Halle").unwrap();
    s.save_entry(
        &p.id,
        EntryInput {
            name: "Einzeln".into(),
            calc: "ohm".into(),
            inputs: map(ohm("10", "10")),
            ..Default::default()
        },
    )
    .unwrap();
    let mut c = comparison(&["V1", "V2", "V3", "V4", "V5", "V6"]);
    c.variants[5].inputs = map(ohm("230", "0"));
    let (_, id) = s.save_comparison(&p.id, c).unwrap();
    let all = dir.path().join("all.pdf");
    dispatch(
        dir.path(),
        "export_pdf",
        &json!({ "project": p.id, "path": all, "lang": "de" }),
    )
    .unwrap();
    let t = pdf_text(&all);
    for needle in [
        "Einzeln",
        "Vergleich: Ohmsches Gesetz",
        "V1 (Bezug)",
        "V5",
        "10.00 A",
        "5.000 A",
        "−5.000 A (−50.0 %)",
        "Fett gedruckte Werte",
        "V6: kein Ergebnis",
        "I = U / R",
        "Vergleichsnotiz",
        "nicht zertifiziert",
    ] {
        assert!(t.contains(needle), "missing {needle:?} in\n{t}");
    }
    let one = dir.path().join("one.pdf");
    dispatch(
        dir.path(),
        "export_pdf",
        &json!({ "project": p.id, "comparison": id, "path": one, "lang": "en" }),
    )
    .unwrap();
    let t = pdf_text(&one);
    assert!(
        t.contains("V1 (reference)") && !t.contains("Einzeln"),
        "{t}"
    );
    let e = dispatch(
        dir.path(),
        "export_pdf",
        &json!({ "project": p.id, "comparison": "c-x", "path": dir.path().join("n.pdf") }),
    );
    assert!(e.unwrap_err().contains("not found"));
}

#[test]
fn a_hand_edited_comparison_does_not_break_the_export() {
    let dir = tempfile::tempdir().unwrap();
    let s = Store::new(dir.path());
    let p = s.create("P").unwrap();
    let (mut p, _) = s.save_comparison(&p.id, comparison(&["A", "B"])).unwrap();
    let mut none = p.comparisons[0].clone();
    none.variants.clear();
    let mut many = p.comparisons[0].clone();
    many.variants = vec![many.variants[0].clone(); 500];
    let mut gone = p.comparisons[0].clone();
    gone.calc = "gone".into();
    let mut odd = p.comparisons[0].clone();
    odd.variants[1].inputs = map(json!({ "U": [1, 2], "R": "x" }));
    p.comparisons.extend([none, many, gone, odd]);
    s.save(&p).unwrap();
    let out = dir.path().join("x.pdf");
    dispatch(
        dir.path(),
        "export_pdf",
        &json!({ "project": p.id, "path": out }),
    )
    .unwrap();
    assert!(pdf_text(&out).contains("unknown calculation gone"));
}

#[test]
fn projects_written_before_comparisons_existed_still_open() {
    let id = "p18f398f0bc9df9c6-32f40";
    let old = include_bytes!("data/p18f398f0bc9df9c6-32f40.json");
    let dir = tempfile::tempdir().unwrap();
    let s = Store::new(dir.path());
    fs::create_dir_all(s.dir()).unwrap();
    let file = s.dir().join(format!("{id}.json"));
    fs::write(&file, old).unwrap();
    let (list, broken) = s.list().unwrap();
    assert!(broken.is_empty());
    assert_eq!(
        (list[0].name.as_str(), list[0].entries),
        ("Werkstatt alt", 6)
    );
    let p = s.get(id).unwrap();
    s.save(&p).unwrap();
    let before: Value = serde_json::from_slice(old).unwrap();
    let after: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    assert_eq!(before, after);
    let out = dir.path().join("old.pdf");
    let r = dispatch(
        dir.path(),
        "export_pdf",
        &json!({ "project": id, "path": out, "lang": "de" }),
    )
    .unwrap();
    assert_eq!(r["pages"], 9);
    let t = pdf_text(&out);
    for needle in ["48.94 mA", "56.90 Ω", "18.68 A", "80.00 EUR", "2.913 V"] {
        assert!(t.contains(needle), "missing {needle}");
    }
    s.save_comparison(id, comparison(&["A", "B"])).unwrap();
    let p2 = s.get(id).unwrap();
    assert_eq!(p2.entries, p.entries);
}
