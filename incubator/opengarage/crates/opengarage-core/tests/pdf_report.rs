mod common;

use common::*;
use opengarage_core::pdf::winansi_decode;
use serde_json::json;
use std::path::Path;

fn pages_text(bytes: &[u8]) -> Vec<String> {
    let doc = lopdf::Document::load_mem(bytes).expect("the file parses as PDF");
    doc.get_pages()
        .values()
        .map(|id| {
            let content = lopdf::content::Content::decode(&doc.get_page_content(*id)).unwrap();
            content
                .operations
                .iter()
                .filter(|o| o.operator == "Tj")
                .filter_map(|o| match o.operands.first() {
                    Some(lopdf::Object::String(b, _)) => Some(winansi_decode(b)),
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join("\n")
        })
        .collect()
}

fn setup(d: &Path, files: &Path) -> i64 {
    let v = vehicle(
        d,
        json!({ "name": "Test car", "make": "VW", "model": "Golf", "plate": "ZH 1", "purchase_date": "2024-01-01", "purchase_km": 10_000 }),
    );
    save(
        d,
        "service",
        v,
        json!({ "date": "2024-05-01", "km": 15_000, "title": "Old service", "amount": 30_000 }),
    );
    fuel(d, v, "2024-12-01", 19_500, 30_000, 5_400, true, false);
    fuel(d, v, "2025-01-10", 20_000, 40_000, 7_200, true, false);
    fuel(d, v, "2025-02-10", 20_600, 45_000, 8_100, true, false);
    fuel(d, v, "2025-03-10", 21_200, 42_000, 7_560, true, false);
    save(
        d,
        "service",
        v,
        json!({ "date": "2025-03-15", "km": 21_300, "title": "Annual service", "workshop": "Garage Meier", "amount": 48_550 }),
    );
    save(
        d,
        "cost",
        v,
        json!({ "date": "2024-06-01", "category": "tax", "amount": 40_000 }),
    );
    save(
        d,
        "cost",
        v,
        json!({ "date": "2025-01-05", "category": "insurance", "amount": 112_040 }),
    );
    save(
        d,
        "cost",
        v,
        json!({ "date": "2025-06-12", "category": "toll", "amount": 4_850, "currency": "EUR" }),
    );
    save(
        d,
        "odometer",
        v,
        json!({ "date": "2026-01-01", "km": 30_000 }),
    );
    save(
        d,
        "item",
        v,
        json!({ "name": "MFK inspection", "interval_months": 12, "base_date": "2024-11-30" }),
    );
    std::fs::create_dir_all(files).unwrap();
    let f = files.join("vignette.pdf");
    std::fs::write(&f, b"%PDF-1.4 vignette\n%%EOF\n").unwrap();
    call(
        d,
        "add_document",
        json!({ "vehicle_id": v, "path": f, "name": "Vignette 2026", "category": "vignette", "expires": "2026-01-31", "today": "2025-12-01" }),
    );
    v
}

#[test]
fn german_pdf_for_a_period_has_the_computed_values_in_swiss_format() {
    let dir = tempfile::tempdir().unwrap();
    let d = &dir.path().join("data");
    let v = setup(d, &dir.path().join("files"));
    let out = dir.path().join("bericht.pdf");
    let r = call(
        d,
        "export",
        json!({ "vehicle_id": v, "kind": "pdf", "lang": "de", "from": "2025-01-01", "to": "2025-12-31", "today": "2026-01-10", "path": out }),
    );
    let bytes = std::fs::read(&out).unwrap();
    assert!(
        bytes.starts_with(b"%PDF-1.") && bytes.ends_with(b"%%EOF\n") || bytes.ends_with(b"%%EOF")
    );
    assert_eq!(r["bytes"], bytes.len());
    assert_eq!(r["sha256"], opengarage_core::sha256_bytes(&bytes));
    let pages = pages_text(&bytes);
    let all = pages.join("\n");
    for s in [
        "Fahrzeugbericht – Test car",
        "Zeitraum 01.01.2025 – 31.12.2025 · Erstellt am 10.01.2026",
        "VW Golf",
        "Versicherung",
        "CHF 1’120.40",
        "Treibstoff und Laden",
        "CHF 228.60",
        "CHF 1’834.50",
        "EUR 48.50",
        "10’113 km",
        "CHF 0.181",
        "Durchschnitt: 7.47 l/100 km · 3 Messstrecken · 1’700 km · 3 Tankungen",
        "8.00",
        "Annual service",
        "Garage Meier",
        "CHF 485.50",
        "MFK inspection",
        "Überfällig",
        "Vignette 2026 (läuft ab)",
        "Bald fällig",
        "Arbeit / Dokument\nFällig am\nFällig bei\nTermin\nStatus",
    ] {
        assert!(all.contains(s), "missing {s:?} in\n{all}");
    }
    for s in ["Old service", "CHF 400.00", "Verkehrssteuer"] {
        assert!(!all.contains(s), "{s:?} is outside the period");
    }
    let n = pages.len();
    assert!(pages[n - 1].contains(&format!("Seite {n} von {n}")));
    let doc = lopdf::Document::load_mem(&bytes).unwrap();
    let text = doc.extract_text(&[1]).unwrap();
    assert!(text.contains("Annual service") || n > 1, "{text}");
}

#[test]
fn long_reports_break_pages_and_repeat_table_headers() {
    let dir = tempfile::tempdir().unwrap();
    let d = &dir.path().join("data");
    let v = vehicle(d, json!({ "name": "Many fills" }));
    for i in 0..150 {
        let day = opengarage_core::Date::parse("2024-01-01")
            .unwrap()
            .add_days(i * 3);
        fuel(
            d,
            v,
            &day.to_string(),
            1_000 + i * 400,
            30_000,
            5_000,
            true,
            false,
        );
    }
    let r = call(
        d,
        "export",
        json!({ "vehicle_id": v, "kind": "pdf", "lang": "en", "today": "2025-06-01" }),
    );
    let path = r["path"].as_str().unwrap();
    assert!(path.ends_with(".pdf") && Path::new(path).starts_with(d.join("exports")));
    let bytes = std::fs::read(path).unwrap();
    let pages = pages_text(&bytes);
    assert!(pages.len() >= 3, "{} pages", pages.len());
    let n = pages.len();
    assert!(
        pages[0].contains("Vehicle report – Many fills") && pages[0].contains("Period all records")
    );
    assert!(pages[1].contains(&format!("Page 2 of {n}")));
    assert!(
        pages[1].contains("Quantity") && pages[1].contains("Consumption"),
        "table header repeated"
    );
    assert!(pages[0].contains("Average: 7.50 l/100 km · 149 measured segments"));
    assert!(
        pages[0].contains("Make and model\n–\nYear\n–"),
        "missing values are shown as a dash"
    );
    assert!(pages.iter().any(|p| p.contains("No open reminders.")));
}

#[test]
fn pdf_export_is_written_atomically_and_never_overwrites() {
    let dir = tempfile::tempdir().unwrap();
    let d = &dir.path().join("data");
    let v = vehicle(d, json!({}));
    let out = dir.path().join("out");
    std::fs::create_dir_all(&out).unwrap();
    let p = out.join("report.pdf");
    call(
        d,
        "export",
        json!({ "vehicle_id": v, "kind": "pdf", "path": p }),
    );
    let h = opengarage_core::sha256_file(&p).unwrap();
    assert_eq!(
        fail(
            d,
            "export",
            json!({ "vehicle_id": v, "kind": "pdf", "path": p })
        )
        .code,
        "exists"
    );
    assert_eq!(opengarage_core::sha256_file(&p).unwrap(), h);
    assert_eq!(
        fail(
            d,
            "export",
            json!({ "vehicle_id": v, "kind": "pdf", "path": out.join("missing").join("r.pdf") })
        )
        .code,
        "no_folder"
    );
    assert_eq!(
        fail(
            d,
            "export",
            json!({ "vehicle_id": v, "kind": "pdf", "from": "2025-02-01", "to": "2025-01-01" })
        )
        .code,
        "period_order"
    );
    let names: Vec<String> = std::fs::read_dir(&out)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        names,
        vec!["report.pdf".to_string()],
        "no temporary file is left"
    );
}
