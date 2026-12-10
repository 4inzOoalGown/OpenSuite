use opencalc_core::project::{write_atomic, EntryInput, Store};
use opencalc_core::service::dispatch;
use serde_json::{json, Map, Value};
use std::fs;
use std::path::Path;

fn inputs(v: Value) -> Map<String, Value> {
    v.as_object().unwrap().clone()
}

fn ohm_entry(name: &str) -> EntryInput {
    EntryInput {
        id: None,
        name: name.into(),
        calc: "ohm".into(),
        mode: "I".into(),
        inputs: inputs(
            json!({ "U": { "value": "230", "unit": "V" }, "R": { "value": "4.7", "unit": "kΩ" } }),
        ),
        notes: "Lamp circuit\nsecond line".into(),
    }
}

pub fn pdf_text(path: &Path) -> (usize, String) {
    let doc = lopdf::Document::load(path).expect("pdf parses");
    let pages: Vec<u32> = doc.get_pages().keys().copied().collect();
    let text = doc.extract_text(&pages).expect("text");
    (
        pages.len(),
        text.split_whitespace().collect::<Vec<_>>().join(" "),
    )
}

#[test]
fn create_list_get_rename_and_delete() {
    let dir = tempfile::tempdir().unwrap();
    let s = Store::new(dir.path());
    assert!(s.list().unwrap().0.is_empty());
    let a = s.create("  Werkstatt Halle 2 ").unwrap();
    assert_eq!(a.name, "Werkstatt Halle 2");
    let b = s.create("anlage").unwrap();
    let (list, broken) = s.list().unwrap();
    assert!(broken.is_empty());
    assert_eq!(
        list.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(),
        ["anlage", "Werkstatt Halle 2"]
    );
    let r = s.update(&a.id, Some("Halle 3"), Some("Notiz")).unwrap();
    assert_eq!((r.name.as_str(), r.notes.as_str()), ("Halle 3", "Notiz"));
    assert_eq!(s.get(&a.id).unwrap(), r);
    s.delete(&b.id).unwrap();
    assert_eq!(s.list().unwrap().0.len(), 1);
    assert!(s.create("   ").is_err());
    assert!(s.create(&"x".repeat(201)).is_err());
}

#[test]
fn entries_save_update_duplicate_delete_and_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let s = Store::new(dir.path());
    let p = s.create("P").unwrap();
    let (_, e1) = s.save_entry(&p.id, ohm_entry("Lamp")).unwrap();
    let mut upd = ohm_entry("Lamp 2");
    upd.id = Some(e1.clone());
    upd.inputs = inputs(
        json!({ "U": { "value": "400", "unit": "V" }, "R": { "value": "4.7", "unit": "kΩ" } }),
    );
    let (p2, same) = s.save_entry(&p.id, upd).unwrap();
    assert_eq!(same, e1);
    assert_eq!(p2.entries.len(), 1);
    assert_eq!(p2.entries[0].name, "Lamp 2");
    assert_eq!(p2.entries[0].inputs["U"]["value"], "400");
    let (p3, copy) = s.duplicate_entry(&p.id, &e1, Some("Lamp copy")).unwrap();
    assert_eq!(p3.entries.len(), 2);
    assert_ne!(copy, e1);
    assert_eq!(p3.entries[1].inputs, p3.entries[0].inputs);
    assert_eq!(p3.entries[1].name, "Lamp copy");
    let reopened = Store::new(dir.path()).get(&p.id).unwrap();
    assert_eq!(reopened, p3);
    let p4 = s.delete_entry(&p.id, &e1).unwrap();
    assert_eq!(
        p4.entries.iter().map(|e| e.id.clone()).collect::<Vec<_>>(),
        [copy]
    );
    let mut bad = ohm_entry("x");
    bad.calc = "cable_sizing".into();
    assert!(s
        .save_entry(&p.id, bad)
        .unwrap_err()
        .contains("unknown calculation"));
    let mut missing = ohm_entry("x");
    missing.id = Some("e-does-not-exist".into());
    assert!(s.save_entry(&p.id, missing).is_err());
}

#[test]
fn duplicate_project_copies_entries_with_new_ids() {
    let dir = tempfile::tempdir().unwrap();
    let s = Store::new(dir.path());
    let p = s.create("Original").unwrap();
    s.update(&p.id, None, Some("notes")).unwrap();
    s.save_entry(&p.id, ohm_entry("a")).unwrap();
    s.save_entry(&p.id, ohm_entry("b")).unwrap();
    let src = s.get(&p.id).unwrap();
    let d = s.duplicate(&p.id, None).unwrap();
    assert_eq!(d.name, "Original (2)");
    assert_ne!(d.id, p.id);
    assert_eq!(d.notes, "notes");
    assert_eq!(d.entries.len(), 2);
    for (a, b) in src.entries.iter().zip(&d.entries) {
        assert_ne!(a.id, b.id);
        assert_eq!((&a.name, &a.inputs), (&b.name, &b.inputs));
    }
    assert_eq!(s.list().unwrap().0.len(), 2);
}

#[test]
fn damaged_and_foreign_files_are_reported_not_fatal() {
    let dir = tempfile::tempdir().unwrap();
    let s = Store::new(dir.path());
    let p = s.create("ok").unwrap();
    fs::write(s.dir().join("p-broken.json"), b"{ not json").unwrap();
    fs::write(s.dir().join("README.txt"), b"x").unwrap();
    fs::write(s.dir().join(".p-x.json.tmp-1-2"), b"partial").unwrap();
    let mut newer: Value =
        serde_json::from_slice(&fs::read(s.dir().join(format!("{}.json", p.id))).unwrap()).unwrap();
    newer["format"] = json!(99);
    newer["id"] = json!("p-newer");
    fs::write(
        s.dir().join("p-newer.json"),
        serde_json::to_vec(&newer).unwrap(),
    )
    .unwrap();
    let (ok, broken) = s.list().unwrap();
    assert_eq!(ok.len(), 1);
    assert_eq!(
        broken.iter().map(|b| b.file.as_str()).collect::<Vec<_>>(),
        ["p-broken.json", "p-newer.json"]
    );
    assert!(broken[0].error.contains("damaged"));
    assert!(broken[1].error.contains("newer version"));
}

#[test]
fn ids_cannot_escape_the_project_folder() {
    let dir = tempfile::tempdir().unwrap();
    let s = Store::new(dir.path());
    for id in ["../x", "..", "a/b", "A", "p.json", "", "x\\y"] {
        assert!(
            s.get(id).unwrap_err().contains("invalid project id"),
            "{id}"
        );
        assert!(s.delete(id).is_err());
    }
}

#[test]
fn atomic_write_keeps_the_old_file_when_the_rename_fails() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("a.json");
    write_atomic(&target, b"one").unwrap();
    write_atomic(&target, b"two").unwrap();
    assert_eq!(fs::read(&target).unwrap(), b"two");
    let blocked = dir.path().join("blocked.json");
    fs::create_dir(&blocked).unwrap();
    fs::write(blocked.join("keep"), b"x").unwrap();
    assert!(write_atomic(&blocked, b"three").is_err());
    assert!(blocked.join("keep").exists());
    let names: Vec<String> = fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
        .collect();
    assert!(names.iter().all(|n| !n.contains(".tmp-")), "{names:?}");
}

#[test]
fn dispatch_round_trip_through_json() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    let p = dispatch(d, "project_create", &json!({ "name": "Hall" })).unwrap();
    let id = p["id"].as_str().unwrap();
    let r = dispatch(d, "entry_save", &json!({ "project": id, "entry": { "name": "Feed", "calc": "ac3", "mode": "UI", "inputs": { "U": { "value": "400", "unit": "V" } } } })).unwrap();
    assert_eq!(r["project"]["entries"][0]["name"], "Feed");
    let list = dispatch(d, "projects", &json!({})).unwrap();
    assert_eq!(list["projects"][0]["entries"], 1);
    let dup = dispatch(
        d,
        "project_duplicate",
        &json!({ "id": id, "name": "Hall B" }),
    )
    .unwrap();
    assert_eq!(dup["name"], "Hall B");
    assert_eq!(
        dispatch(d, "project_delete", &json!({ "id": dup["id"] })).unwrap(),
        Value::Null
    );
    assert!(dispatch(d, "nope", &json!({}))
        .unwrap_err()
        .contains("unknown command"));
    assert!(dispatch(d, "project_get", &json!({}))
        .unwrap_err()
        .contains("id: missing"));
    let c = dispatch(d, "catalog", &json!({ "lang": "de" })).unwrap();
    assert_eq!(c["groups"][0]["label"], "Grundlagen");
    assert_eq!(
        c["groups"]
            .as_array()
            .unwrap()
            .iter()
            .map(|g| g["calcs"].as_array().unwrap().len())
            .sum::<usize>(),
        14
    );
    let o = dispatch(d, "calculate", &json!({ "calc": "ohm", "mode": "I", "lang": "de", "digits": 3, "inputs": { "U": { "value": "230", "unit": "V" }, "R": { "value": "4,7", "unit": "kOhm" } } })).unwrap();
    assert_eq!(o["ok"], true);
    assert_eq!(o["results"][0]["text"], "48.9 mA");
    assert_eq!(o["labels"]["sec.steps"], "Rechenweg");
}

#[test]
fn pdf_export_of_a_project_contains_every_step_and_value() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    let s = Store::new(d);
    let p = s.create("Halle Nord").unwrap();
    s.update(&p.id, None, Some("Projektnotiz für die Prüfung"))
        .unwrap();
    s.save_entry(&p.id, ohm_entry("Lampe")).unwrap();
    s.save_entry(
        &p.id,
        EntryInput {
            id: None,
            name: "Zuleitung".into(),
            calc: "vdrop".into(),
            mode: "dU".into(),
            inputs: inputs(json!({ "system": "three", "l": { "value": "50", "unit": "m" }, "I": { "value": "20", "unit": "A" }, "Rp": { "value": "1.83", "unit": "Ω/km" }, "Xp": { "value": "0.08", "unit": "Ω/km" }, "cosphi": { "value": "0.9", "unit": "" }, "Un": { "value": "400", "unit": "V" } })),
            notes: String::new(),
        },
    )
    .unwrap();
    s.save_entry(
        &p.id,
        EntryInput {
            name: "Unfertig".into(),
            inputs: inputs(json!({})),
            ..ohm_entry("")
        },
    )
    .unwrap();
    let out = d.join("export.pdf");
    let r = dispatch(
        d,
        "export_pdf",
        &json!({ "project": p.id, "path": out, "lang": "de" }),
    )
    .unwrap();
    assert!(r["pages"].as_u64().unwrap() >= 4);
    let bytes = fs::read(&out).unwrap();
    assert!(bytes.starts_with(b"%PDF-"));
    assert_eq!(r["bytes"].as_u64().unwrap() as usize, bytes.len());
    assert!(bytes.len() < 200_000, "{} bytes", bytes.len());
    let (pages, text) = pdf_text(&out);
    assert_eq!(pages as u64, r["pages"].as_u64().unwrap());
    for needle in [
        "Projekt: Halle Nord",
        "Projektnotiz für die Prüfung",
        "Ohmsches Gesetz",
        "Gegebene Werte",
        "Einheitenumrechnung",
        "4.7 kΩ = 4’700 Ω",
        "230 V / 4’700 Ω",
        "48.94 mA",
        "gerundet auf 4 signifikante Stellen",
        "Annahmen",
        "Lamp circuit",
        "second line",
        "Spannungsfall",
        "√3",
        "2.913 V",
        "0.7283 %",
        "Unfertig",
        "ungültiger Eingaben",
        "NIN (SN 411000)",
        "nicht zertifiziert",
    ] {
        assert!(text.contains(needle), "missing {needle:?} in\n{text}");
    }
    assert!(text.contains(&format!("Seite 1 von {pages}")));
    assert!(text.contains(&format!("Seite {pages} von {pages}")));
}

#[test]
fn pdf_export_of_one_calculation_in_english() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    let s = Store::new(d);
    let p = s.create("Hall").unwrap();
    let (_, e) = s.save_entry(&p.id, ohm_entry("Lamp")).unwrap();
    s.save_entry(&p.id, ohm_entry("Other")).unwrap();
    let out = d.join("one.PDF");
    let r = dispatch(
        d,
        "export_pdf",
        &json!({ "project": p.id, "entry": e, "path": out, "lang": "en", "digits": 6 }),
    )
    .unwrap();
    assert_eq!(r["pages"], 1);
    let (_, text) = pdf_text(&out);
    assert!(text.contains("48.9362 mA"), "{text}");
    assert!(text.contains("4,700 Ω"));
    assert!(
        text.contains("Calculation steps")
            && text.contains("Formula")
            && text.contains("Substituted")
    );
    assert!(text.contains("Page 1 of 1"));
    assert!(!text.contains("Other"));
    assert!(text.contains("not certified"));
}

#[test]
fn pdf_export_refuses_to_overwrite_and_checks_the_path() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    let s = Store::new(d);
    let p = s.create("Hall").unwrap();
    s.save_entry(&p.id, ohm_entry("Lamp")).unwrap();
    let out = d.join("x.pdf");
    fs::write(&out, b"keep me").unwrap();
    let e = dispatch(d, "export_pdf", &json!({ "project": p.id, "path": out })).unwrap_err();
    assert!(e.starts_with("exists:"), "{e}");
    assert_eq!(fs::read(&out).unwrap(), b"keep me");
    dispatch(
        d,
        "export_pdf",
        &json!({ "project": p.id, "path": out, "overwrite": true }),
    )
    .unwrap();
    assert!(fs::read(&out).unwrap().starts_with(b"%PDF-"));
    assert!(dispatch(
        d,
        "export_pdf",
        &json!({ "project": p.id, "path": d.join("x.txt") })
    )
    .unwrap_err()
    .contains(".pdf"));
    assert!(dispatch(
        d,
        "export_pdf",
        &json!({ "project": p.id, "path": d.join("missing/x.pdf") })
    )
    .unwrap_err()
    .contains("does not exist"));
    assert!(dispatch(
        d,
        "export_pdf",
        &json!({ "project": p.id, "entry": "e-nope", "path": d.join("y.pdf") })
    )
    .unwrap_err()
    .contains("not found"));
    assert!(!d.join("y.pdf").exists());
}

#[test]
fn long_projects_break_across_pages() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    let s = Store::new(d);
    let p = s.create("Many").unwrap();
    let list: Vec<Value> = (1..=20)
        .map(|i| json!({ "value": (i * 10).to_string(), "unit": "Ω" }))
        .collect();
    for i in 0..3 {
        s.save_entry(
            &p.id,
            EntryInput {
                id: None,
                name: format!("Bank {i}"),
                calc: "resistors".into(),
                mode: "parallel".into(),
                inputs: inputs(json!({ "R": list })),
                notes: "Lorem ipsum dolor sit amet. ".repeat(80),
            },
        )
        .unwrap();
    }
    let out = d.join("many.pdf");
    let r = dispatch(d, "export_pdf", &json!({ "project": p.id, "path": out })).unwrap();
    let (pages, text) = pdf_text(&out);
    assert!(pages >= 7, "{pages}");
    assert_eq!(r["pages"].as_u64().unwrap() as usize, pages);
    assert!(text.contains("R 20"), "list symbols");
}

fn page_texts(path: &Path) -> Vec<String> {
    let doc = lopdf::Document::load(path).expect("pdf parses");
    doc.get_pages()
        .keys()
        .map(|n| {
            doc.extract_text(&[*n])
                .expect("text")
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect()
}

#[test]
fn continued_calculations_repeat_their_heading() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    let s = Store::new(d);
    let p = s.create("Long").unwrap();
    let list: Vec<Value> = (1..=20)
        .map(|i| json!({ "value": (i * 10).to_string(), "unit": "Ω" }))
        .collect();
    let mut ids = vec![];
    for name in ["Bank A", "Bank B"] {
        let (_, id) = s
            .save_entry(
                &p.id,
                EntryInput {
                    id: None,
                    name: name.into(),
                    calc: "resistors".into(),
                    mode: "parallel".into(),
                    inputs: inputs(json!({ "R": list })),
                    notes: "Lorem ipsum dolor sit amet. ".repeat(80),
                },
            )
            .unwrap();
        ids.push(id);
    }
    for (lang, word, disclaimer) in [
        ("en", "(continued)", "standards"),
        ("de", "(Fortsetzung)", "Normen"),
    ] {
        let out = d.join(format!("long-{lang}.pdf"));
        dispatch(
            d,
            "export_pdf",
            &json!({ "project": p.id, "path": out, "lang": lang }),
        )
        .unwrap();
        let pages = page_texts(&out);
        assert!(pages.len() >= 5, "{lang}: {} pages", pages.len());
        let mut cont = 0;
        let mut current: Option<&str> = None;
        for (i, t) in pages.iter().enumerate() {
            assert!(t.contains(disclaimer), "{lang} page {}: disclaimer", i + 1);
            for name in ["Bank A", "Bank B"] {
                if t.starts_with(&format!("{name} {word}")) {
                    assert_eq!(current, Some(name), "{lang} page {}", i + 1);
                    cont += 1;
                } else if t.starts_with(name) {
                    assert!(!t.contains(word), "{lang} first page of {name}");
                    current = Some(name);
                }
            }
            if i > 0 && current.is_some() {
                assert!(
                    t.starts_with("Bank A") || t.starts_with("Bank B"),
                    "{lang} page {} has no heading: {}",
                    i + 1,
                    &t[..t.len().min(120)]
                );
            }
        }
        assert!(cont >= 2, "{lang}: {cont} continuation pages");
        let count = |n: &str| {
            pages
                .iter()
                .filter(|t| t.starts_with(&format!("{n} {word}")))
                .count()
        };
        assert!(count("Bank A") >= 1 && count("Bank B") >= 1, "{lang}");
    }

    let single = d.join("single.pdf");
    let entry = ids[1].clone();
    dispatch(
        d,
        "export_pdf",
        &json!({ "project": p.id, "entry": entry, "path": single }),
    )
    .unwrap();
    let pages = page_texts(&single);
    assert!(pages.len() >= 2);
    assert!(pages[0].starts_with("Bank B") && !pages[0].contains("(continued)"));
    for t in &pages[1..] {
        assert!(
            t.starts_with("Bank B (continued)"),
            "{}",
            &t[..t.len().min(120)]
        );
    }
}
