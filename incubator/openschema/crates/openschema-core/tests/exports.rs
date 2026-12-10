use openschema_core::analysis::analyze;
use openschema_core::model::*;
use openschema_core::render::{self, Item};
use openschema_core::sample::{demo, B};
use openschema_core::{csv, dxf, pdf, reports, service, store};
use serde_json::json;

#[test]
fn pdf_is_multi_page_vector_and_re_readable() {
    let p = demo();
    let (bytes, n) = service::pdf_bytes(&p, None, "en").unwrap();
    assert_eq!(n, 5);
    let r = pdf::inspect(&bytes).unwrap();
    assert_eq!(r.pages, 5);
    assert_eq!(r.objects, 4 + 2 * 5);
    assert!(r.lines > 300, "{}", r.lines);
    for t in [
        "-K1",
        "+F1-S1",
        "Control circuit",
        "/3.2",
        "Terminal strip =A1+C1-X1",
        "=A1-W1",
        "BN",
        "21-22 /3.4",
    ] {
        assert!(r.texts.iter().any(|x| x.contains(t)), "missing text {t}");
    }
    let (de, _) = service::pdf_bytes(&p, None, "de").unwrap();
    let r = pdf::inspect(&de).unwrap();
    assert!(r.texts.iter().any(|x| x == "Klemmenplan"));
    assert!(
        r.texts.iter().any(|x| x == "Übersichtsschaltplan"),
        "WinAnsi text survives the round trip"
    );
}

#[test]
fn pdf_selected_pages_and_text_escaping() {
    let mut p = demo();
    p.pages[2].title = "Steuerung (24 V) – Haupt\\teil".into();
    let id = p.pages[2].id.clone();
    let (bytes, n) = service::pdf_bytes(&p, Some(&[id]), "en").unwrap();
    assert_eq!(n, 1);
    let r = pdf::inspect(&bytes).unwrap();
    assert_eq!(r.pages, 1);
    assert!(
        r.texts
            .iter()
            .any(|t| t == "Steuerung (24 V) – Haupt\\teil"),
        "{:?}",
        r.texts
    );
    assert!(service::pdf_bytes(&p, Some(&["nope".into()]), "en").is_err());
}

#[test]
fn pdf_is_read_by_poppler_when_installed() {
    let Ok(out) = std::process::Command::new("pdftotext").arg("-v").output() else {
        eprintln!("pdftotext not installed: independent PDF check skipped");
        return;
    };
    let _ = out;
    let dir = tempfile::tempdir().unwrap();
    let f = dir.path().join("demo.pdf");
    std::fs::write(&f, service::pdf_bytes(&demo(), None, "en").unwrap().0).unwrap();
    let txt = std::process::Command::new("pdftotext")
        .arg("-layout")
        .arg(&f)
        .arg("-")
        .output()
        .unwrap();
    assert!(txt.status.success());
    let s = String::from_utf8_lossy(&txt.stdout);
    for t in [
        "Power circuit",
        "Control circuit",
        "-K1",
        "=A1+C1-X1",
        "Motor starter (sample)",
    ] {
        assert!(s.contains(t), "pdftotext output lacks {t}");
    }
    assert_eq!(
        s.matches('\u{c}').count(),
        5,
        "five form feeds = five pages"
    );
}

#[test]
fn dxf_r12_round_trip() {
    let p = demo();
    let ctx = analyze(&p);
    let items = render::page_items(&ctx, 1, "en");
    let bytes = dxf::write(&items, "Power");
    let r = dxf::inspect(&bytes).unwrap();
    assert_eq!(r.version, "AC1009");
    assert_eq!(r.sections, vec!["HEADER", "TABLES", "BLOCKS", "ENTITIES"]);
    for l in [
        "FRAME",
        "TITLEBLOCK",
        "SYMBOLS",
        "WIRES",
        "TEXT",
        "XREF",
        "CABLES",
    ] {
        assert!(r.layers.iter().any(|x| x == l), "{l}");
    }
    let count = |t: &str| r.entities.get(t).copied().unwrap_or(0);
    let lines = items
        .iter()
        .filter(|i| matches!(i, Item::Line { .. }))
        .count();
    let texts = items
        .iter()
        .filter(|i| matches!(i, Item::Text { .. }))
        .count();
    assert_eq!(count("LINE"), lines);
    assert_eq!(count("TEXT"), texts);
    assert!(count("CIRCLE") >= 4);
    assert!(r.texts.iter().any(|t| t == "-Q1"));
    assert!(r.bounds.0 >= 0.0 && r.bounds.2 <= 420.0 && r.bounds.1 >= 0.0 && r.bounds.3 <= 297.0);
}

#[test]
fn dxf_arc_angles_follow_the_y_up_convention() {
    let mut b = B::new("arc");
    let pg = b.page("1", PageType::Circuit, "");
    b.sym(pg, "socket", 100.0, 100.0, None, "");
    let ctx = analyze(&b.p);
    let items = render::page_items(&ctx, 0, "en");
    let bytes = dxf::write(&items, "arc");
    let s = String::from_utf8_lossy(&bytes);
    let i = s.find("\nARC\n").unwrap();
    let tail: Vec<&str> = s[i..].lines().collect();
    let val = |code: &str| {
        tail.windows(2)
            .find(|w| w[0].trim() == code)
            .map(|w| w[1].trim().parse::<f64>().unwrap())
            .unwrap()
    };
    assert_eq!((val("10"), val("20"), val("40")), (100.0, 197.0, 5.0));
    assert_eq!(
        (val("50"), val("51")),
        (0.0, 180.0),
        "upper half circle on screen is 0..180 counter-clockwise in DXF"
    );
}

#[test]
fn dxf_is_read_by_ezdxf_when_available() {
    let py = std::env::var("OPENSCHEMA_EZDXF_PYTHON").unwrap_or_else(|_| "python3".into());
    let ok = std::process::Command::new(&py)
        .args(["-c", "import ezdxf"])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    if !ok {
        eprintln!("ezdxf not available: independent DXF check skipped");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let f = dir.path().join("p.dxf");
    let p = demo();
    let ctx = analyze(&p);
    std::fs::write(
        &f,
        dxf::write(&render::page_items(&ctx, 2, "de"), "Steuerung"),
    )
    .unwrap();
    let script = "import sys, ezdxf\nfrom ezdxf import recover\ndoc, auditor = recover.readfile(sys.argv[1])\nmsp = doc.modelspace()\nprint(doc.dxfversion, len(auditor.errors), len(msp.query('LINE')), len(msp.query('TEXT')), len(msp.query('CIRCLE')), sorted(l.dxf.name for l in doc.layers))\nprint([t.dxf.text for t in msp.query('TEXT') if t.dxf.text.startswith('Stromlauf')])\n";
    let out = std::process::Command::new(&py)
        .args(["-c", script])
        .arg(&f)
        .output()
        .unwrap();
    let s = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let first: Vec<&str> = s.lines().next().unwrap().splitn(6, ' ').collect();
    assert_eq!(first[0], "AC1009");
    assert_eq!(first[1], "0", "ezdxf auditor errors: {s}");
    assert!(first[2].parse::<usize>().unwrap() > 50);
    assert!(s.contains("'Stromlaufplan'"), "{s}");
}

#[test]
fn csv_guards_formulas_and_round_trips() {
    assert_eq!(csv::cell("=A1+C1-Q1", false), "'=A1+C1-Q1");
    assert_eq!(csv::cell("=A1", true), "=A1");
    assert_eq!(csv::cell("a,b", false), "\"a,b\"");
    assert_eq!(csv::cell("say \"x\"", false), "\"say \"\"x\"\"\"");
    let p = demo();
    let ctx = analyze(&p);
    for k in reports::KINDS {
        let t = reports::table(&ctx, k, "en").unwrap();
        let back = csv::parse(&csv::write(&t, true));
        assert_eq!(back[0], t.columns, "{k}");
        assert_eq!(&back[1..], &t.rows[..], "{k}");
    }
    let t = reports::table(&ctx, "bom", "de").unwrap();
    assert!(t.rows.iter().any(|r| r[5].contains("generisches Beispiel")));
    assert!(reports::table(&ctx, "nope", "en").is_none());
}

#[test]
fn reports_contain_model_data() {
    let p = demo();
    let ctx = analyze(&p);
    let terms = reports::table(&ctx, "terminals", "en").unwrap();
    assert_eq!(terms.rows.len(), 3);
    assert_eq!(terms.rows[0][3], "=A1+C1-K1:2");
    assert_eq!(terms.rows[0][6], "=A1+F1-M1:U1");
    assert_eq!(terms.rows[0][8], "=A1-W1 BN");
    let cables = reports::table(&ctx, "cables", "en").unwrap();
    assert_eq!(cables.rows.len(), 4);
    assert_eq!(cables.rows[3][2], "GNYE");
    assert_eq!(cables.rows[3][7], "0", "spare core");
    let bom = reports::table(&ctx, "bom", "en").unwrap();
    let x = bom
        .rows
        .iter()
        .find(|r| r[4] == "gen-terminal-2.5")
        .unwrap();
    assert_eq!((x[1].as_str(), x[2].as_str()), ("3", "terminals"));
    assert!(bom.rows.iter().any(|r| r[2] == "m" && r[1] == "12"));
    assert_eq!(reports::natural("X10", "X9"), std::cmp::Ordering::Greater);
    assert_eq!(reports::natural("2", "10"), std::cmp::Ordering::Less);
}

#[test]
fn save_is_atomic_keeps_a_backup_and_round_trips() {
    let dir = tempfile::tempdir().unwrap();
    let f = dir.path().join("p.oschema");
    let mut p = demo();
    store::save(&f, &p).unwrap();
    assert!(!store::backup_path(&f).exists());
    let first = std::fs::read(&f).unwrap();
    p.name = "changed".into();
    let s = store::save(&f, &p).unwrap();
    assert_eq!(s.backup.as_deref(), Some(store::backup_path(&f).as_path()));
    assert_eq!(std::fs::read(store::backup_path(&f)).unwrap(), first);
    assert_eq!(store::load(&f).unwrap(), p);
    let names: Vec<String> = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
        .collect();
    assert_eq!(names.len(), 2, "no temporary files left: {names:?}");
}

#[test]
fn loading_rejects_foreign_and_newer_files() {
    let dir = tempfile::tempdir().unwrap();
    let f = dir.path().join("x.oschema");
    std::fs::write(&f, "{}").unwrap();
    assert_eq!(store::load(&f).unwrap_err().code, "wrong_format");
    std::fs::write(&f, r#"{"format":"openschema-project","version":99}"#).unwrap();
    assert_eq!(store::load(&f).unwrap_err().code, "newer_format");
    std::fs::write(&f, "not json").unwrap();
    assert_eq!(store::load(&f).unwrap_err().code, "not_json");
    std::fs::write(
        &f,
        r#"{"format":"openschema-project","version":1,"pages":[{"symbols":[{"id":1}]}]}"#,
    )
    .unwrap();
    assert_eq!(store::load(&f).unwrap_err().code, "invalid_project");
    assert_eq!(
        store::load(std::path::Path::new("relative.oschema"))
            .unwrap_err()
            .code,
        "not_absolute"
    );
    assert_eq!(store::load(dir.path()).unwrap_err().code, "not_a_file");
}

#[test]
fn service_commands() {
    let dir = tempfile::tempdir().unwrap();
    let p = serde_json::to_value(demo()).unwrap();
    assert_eq!(
        service::run("frobnicate", &json!({})).unwrap_err().code,
        "unknown_command"
    );
    let a = service::run(
        "analyze",
        &json!({ "project": p, "page": demo().pages[2].id, "nets": true }),
    )
    .unwrap();
    assert_eq!(a["stats"]["errors"], 0);
    assert!(a["items"]
        .as_array()
        .unwrap()
        .iter()
        .any(|i| i["s"] == "-K1"));
    assert!(
        a["items"]
            .as_array()
            .unwrap()
            .iter()
            .all(|i| i["layer"] != "symbols" && i["layer"] != "wires"),
        "decor only"
    );
    assert!(a["nets"].as_array().unwrap().len() > 10);
    let out = dir.path().join("a.pdf");
    let r = service::run("export_pdf", &json!({ "project": p, "path": out })).unwrap();
    assert_eq!(r["pages"], 5);
    let e = service::run("export_pdf", &json!({ "project": p, "path": out })).unwrap_err();
    assert_eq!(e.code, "exists");
    service::run(
        "export_pdf",
        &json!({ "project": p, "path": out, "overwrite": true }),
    )
    .unwrap();
    let r = service::run("export_dxf", &json!({ "project": p, "dir": dir.path() })).unwrap();
    assert_eq!(r["files"].as_array().unwrap().len(), 5);
    let c = dir.path().join("w.csv");
    let r = service::run(
        "export_csv",
        &json!({ "project": p, "kind": "wires", "path": c }),
    )
    .unwrap();
    assert_eq!(r["rows"], 35);
    assert!(std::fs::read_to_string(&c)
        .unwrap()
        .contains("'=A1+C1-Q1:1"));
    let n = service::run("number", &json!({ "project": p, "mode": "all", "numbering": { "scheme": "wire", "prefix": "", "start": 100 } })).unwrap();
    assert!(n["outcome"]["changed"].as_u64().unwrap() > 0);
    assert_eq!(n["project"]["numbering"]["scheme"], "wire");
    let cl = service::run("clear_numbers", &json!({ "project": n["project"] })).unwrap();
    assert_eq!(cl["cleared"], 29);
    let f = dir.path().join("s.oschema");
    let r = service::run("save", &json!({ "project": p, "path": f })).unwrap();
    assert!(r["backup"].is_null());
    let o = service::run("open", &json!({ "path": f })).unwrap();
    assert_eq!(o["project"], p);
    assert_eq!(
        service::run("open", &json!({ "path": "rel.oschema" }))
            .unwrap_err()
            .code,
        "not_absolute"
    );
    assert_eq!(
        service::run("analyze", &json!({})).unwrap_err().code,
        "required"
    );
    let lib = service::run("library", &json!({})).unwrap();
    assert!(lib["symbols"].as_array().unwrap().len() >= 20);
    let g = service::run("generate", &json!({ "pages": 2, "wires_per_page": 40 })).unwrap();
    assert_eq!(g["pages"].as_array().unwrap().len(), 2);
}
