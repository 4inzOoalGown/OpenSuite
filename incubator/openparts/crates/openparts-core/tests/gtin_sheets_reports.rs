mod common;

use common::*;
use openparts_core::sheets::{self, Item};
use openparts_core::{catalog, csvio, ean, labels, purchasing, reports, service};
use serde_json::json;
use std::fs;

#[test]
fn gtin_on_articles_validated_unique_and_scannable() {
    let mut f = fx();
    let e = catalog::save_article(
        &mut f.c,
        &json!({ "id": f.a, "number": "P-1001", "name": "Hex bolt", "gtin": "4006381333932" }),
    )
    .unwrap_err();
    assert_eq!(
        (e.code, e.params["expected"].as_i64()),
        ("gtin_check", Some(1))
    );
    assert!(
        catalog::get_article(&f.c, f.a).unwrap().gtin.is_none(),
        "not silently fixed"
    );
    let e = catalog::save_article(
        &mut f.c,
        &json!({ "number": "X", "name": "x", "gtin": "12345" }),
    )
    .unwrap_err();
    assert_eq!(e.code, "gtin_format");
    let a = catalog::save_article(
        &mut f.c,
        &json!({ "id": f.a, "number": "P-1001", "name": "Hex bolt", "gtin": "400-6381-333931" }),
    )
    .unwrap();
    assert_eq!(a.gtin.as_deref(), Some("4006381333931"));
    catalog::save_article(
        &mut f.c,
        &json!({ "id": f.b, "number": "C-2001", "name": "Brake cable", "gtin": "96385074" }),
    )
    .unwrap();
    let e = catalog::save_article(
        &mut f.c,
        &json!({ "number": "Z", "name": "z", "gtin": "4006381333931" }),
    )
    .unwrap_err();
    assert_eq!(
        (e.code, e.params["other"].as_str()),
        ("duplicate_gtin", Some("P-1001"))
    );
    assert_eq!(
        catalog::find_code(&f.c, "4006381333931")
            .unwrap()
            .unwrap()
            .id,
        f.a
    );
    assert_eq!(
        catalog::find_code(&f.c, "96385074").unwrap().unwrap().id,
        f.b
    );
    assert_eq!(
        catalog::find_code(&f.c, " 4006381333931\r")
            .unwrap()
            .unwrap()
            .id,
        f.a
    );
    assert_eq!(
        catalog::find_code(&f.c, "4006381333932").unwrap_err().code,
        "gtin_check"
    );
    assert!(catalog::find_code(&f.c, "9780306406157").unwrap().is_none());
    let v = service::run(&f.data(), "scan", &json!({ "code": "4006381333939" })).unwrap_err();
    assert_eq!(v.params["expected"], 1);
    assert_eq!(
        service::run(
            &f.data(),
            "ean_complete",
            &json!({ "body": "400638133393" })
        )
        .unwrap()["code"],
        "4006381333931"
    );
    let numeric = catalog::save_article(
        &mut f.c,
        &json!({ "number": "12345678", "name": "numeric number" }),
    )
    .unwrap();
    assert_eq!(
        catalog::find_code(&f.c, "12345678").unwrap().unwrap().id,
        numeric.id,
        "an article number wins over an invalid EAN"
    );
    assert_eq!(
        catalog::list_articles(
            &f.c,
            &catalog::Filter {
                q: "963850".into(),
                ..Default::default()
            }
        )
        .unwrap()
        .len(),
        1
    );
}

#[test]
fn csv_import_checks_gtin_check_digits() {
    let f = fx();
    let p = f.dir.path().join("g.csv");
    fs::write(&p, "number;name;gtin;barcode\nN-1;One;4006381333931;0087295110397\nN-2;Two;4006381333932;\nN-3;Three;4006381333931;\nN-4;Four;96385074;\n").unwrap();
    let pr = csvio::preview(&f.c, &p).unwrap();
    let errs: Vec<(u64, String)> = pr
        .rows
        .iter()
        .flat_map(|r| r.errors.iter().map(move |e| (r.line, e.code.to_string())))
        .collect();
    assert_eq!(
        errs,
        [
            (3, "gtin_check".to_string()),
            (4, "duplicate_in_file".to_string())
        ]
    );
    fs::write(&p, "number;name;ean\nP-1001;Hex bolt M8x40;9780306406157\n").unwrap();
    let mut c = f.conn();
    csvio::commit(&mut c, &p).unwrap();
    assert_eq!(
        catalog::find_code(&c, "9780306406157")
            .unwrap()
            .unwrap()
            .number,
        "P-1001"
    );
}

fn gray(png: &[u8]) -> (usize, usize, Vec<u8>) {
    let d = png::Decoder::new(std::io::Cursor::new(png));
    let mut r = d.read_info().unwrap();
    let mut buf = vec![0; r.output_buffer_size().unwrap()];
    let i = r.next_frame(&mut buf).unwrap();
    buf.truncate(i.buffer_size());
    (i.width as usize, i.height as usize, buf)
}

fn decode_ean(row: &[u8], px: usize) -> String {
    let bits: Vec<bool> = row.chunks(px).map(|c| c[0] < 128).collect();
    let start = bits.iter().position(|b| *b).unwrap();
    let end = bits.iter().rposition(|b| *b).unwrap() + 1;
    let m: String = bits[start..end]
        .iter()
        .map(|b| if *b { '1' } else { '0' })
        .collect();
    let (left_n, total) = if m.len() == 95 { (6, 95) } else { (4, 67) };
    assert_eq!(m.len(), total);
    assert!(m.starts_with("101") && m.ends_with("101"));
    let mid = 3 + 7 * left_n;
    assert_eq!(&m[mid..mid + 5], "01010");
    let mut parity = String::new();
    let mut digits = String::new();
    for k in 0..left_n {
        let s = &m[3 + 7 * k..10 + 7 * k];
        let d = (0..10u8)
            .find(|d| ean::L[*d as usize] == s)
            .map(|d| (d, 'L'))
            .or_else(|| (0..10u8).find(|d| ean::g_code(*d) == s).map(|d| (d, 'G')))
            .expect("left symbol");
        parity.push(d.1);
        digits.push((b'0' + d.0) as char);
    }
    for k in 0..left_n {
        let s = &m[mid + 5 + 7 * k..mid + 12 + 7 * k];
        let d = (0..10u8)
            .find(|d| ean::r_code(*d) == s)
            .expect("right symbol");
        digits.push((b'0' + d) as char);
    }
    if left_n == 6 {
        let first = ean::PARITY
            .iter()
            .position(|p| *p == parity)
            .expect("parity");
        digits.insert(0, (b'0' + first as u8) as char);
    }
    digits
}

#[test]
fn ean_png_decodes_back_with_quiet_zones() {
    for (code, px) in [
        ("4006381333931", 3),
        ("9780306406157", 2),
        ("96385074", 4),
        ("0000000000000", 1),
    ] {
        let e = ean::encode(code).unwrap();
        let png = labels::ean_png(&e, px).unwrap();
        let (w, _, buf) = gray(&png);
        assert_eq!(w, e.total_modules() * px);
        let row = &buf[..w];
        let (ql, qr) = e.kind.quiet();
        assert!(
            row[..ql * px].iter().all(|p| *p == 255)
                && row[w - qr * px..].iter().all(|p| *p == 255),
            "quiet zones"
        );
        assert_eq!(decode_ean(row, px), code);
    }
}

fn bars_x(svg: &str) -> Vec<f64> {
    let d = svg.split("d=\"").nth(1).unwrap().split('"').next().unwrap();
    d.split('M')
        .skip(1)
        .map(|p| p.split(' ').next().unwrap().parse().unwrap())
        .collect()
}

#[test]
fn label_templates_sheets_module_width_and_pdf() {
    let mut f = fx();
    catalog::save_article(&mut f.c, &json!({ "id": f.a, "number": "P-1001", "name": "Hex bolt M8x40", "gtin": "4006381333931", "location_id": f.shelf, "bin": "B-1" })).unwrap();
    let list = sheets::list(&f.c).unwrap();
    let a4 = list.iter().find(|t| t.code == "ean").unwrap().clone();
    assert_eq!((a4.cols, a4.rows, a4.per_page()), (3, 8, 24));
    let items = vec![
        Item {
            article: catalog::get_article(&f.c, f.a).unwrap(),
            copies: 30,
        },
        Item {
            article: catalog::get_article(&f.c, f.b).unwrap(),
            copies: 1,
        },
    ];
    let s = sheets::render(&a4, &items, 2, "de", false).unwrap();
    assert_eq!(
        (s.labels, s.pages.len()),
        (31, 2),
        "2 skipped + 31 labels over two sheets"
    );
    let b = s.bars.clone().unwrap();
    assert_eq!(
        (b.kind.as_str(), b.text.as_str(), b.modules, b.check),
        ("ean13", "4006381333931", 95, Some(1))
    );
    let dot = 25.4 / 300.0;
    assert!(
        (b.module_mm - b.dots as f64 * dot).abs() < 0.001 && !b.narrow,
        "{b:?}"
    );
    assert_eq!(s.problems.len(), 1);
    assert_eq!(
        (s.problems[0].number.as_str(), s.problems[0].code.as_str()),
        ("C-2001", "no_gtin")
    );
    assert!(s.pages[0].contains(r#"width="210mm" height="297mm""#));
    assert!(s.pages[0].contains("4006381") && s.pages[0].contains("Hex bolt M8x40"));
    let xs = bars_x(&s.pages[0]);
    assert!(
        xs.iter()
            .all(|x| ((x / dot) - (x / dot).round()).abs() < 1e-3),
        "bars on the 300 dpi grid"
    );

    let tiny = sheets::save(&f.c, &json!({ "name": "Tiny", "width": 20, "height": 12, "code": "ean", "fields": ["number"], "sheet": "single", "dpi": 203 })).unwrap();
    let t = sheets::render(&tiny, &items[..1], 0, "en", false).unwrap();
    let tb = t.bars.unwrap();
    assert!(tb.narrow && tb.module_mm < ean::MIN_MODULE_MM, "{tb:?}");
    let e = sheets::save(&f.c, &json!({ "name": "Too wide", "width": 80, "height": 30, "code": "qr", "sheet": "a4", "cols": 3, "rows": 2 })).unwrap_err();
    assert_eq!(
        (e.code, e.params["w"].as_f64()),
        ("template_too_big", Some(240.0))
    );
    assert_eq!(
        sheets::save(
            &f.c,
            &json!({ "name": "Tiny", "width": 30, "height": 12, "code": "qr", "sheet": "single" })
        )
        .unwrap_err()
        .code,
        "duplicate"
    );
    assert_eq!(
        sheets::save(
            &f.c,
            &json!({ "name": "Bad", "width": 5, "height": 12, "code": "qr", "sheet": "single" })
        )
        .unwrap_err()
        .code,
        "out_of_range"
    );
    let mut edited = serde_json::to_value(&tiny).unwrap();
    edited["width"] = json!(60);
    edited["code"] = json!("code128");
    let t2 = sheets::save(&f.c, &edited).unwrap();
    assert_eq!(
        (t2.id, t2.width, t2.code.as_str()),
        (tiny.id, 60.0, "code128")
    );
    let c128 = sheets::render(&t2, &items[..1], 0, "en", false)
        .unwrap()
        .bars
        .unwrap();
    assert_eq!((c128.kind.as_str(), c128.modules), ("code128b", 101));
    sheets::delete(&f.c, tiny.id).unwrap();

    let out = f.dir.path().join("out");
    fs::create_dir(&out).unwrap();
    let v = service::run(&f.data(), "export_labels", &json!({ "template_id": a4.id, "items": [{ "id": f.a, "copies": 3 }], "dir": out, "lang": "de" })).unwrap();
    let pdf = fs::read(v["path"].as_str().unwrap()).unwrap();
    assert!(pdf.starts_with(b"%PDF-") && v["labels"] == 3);
    let text = String::from_utf8_lossy(&pdf);
    assert!(
        text.contains("/MediaBox [0 0 595.2756 841.8898]") || text.contains("595.27"),
        "A4 page"
    );
    assert!(
        text.contains("(006381) Tj")
            && text.contains("(333931) Tj")
            && text.contains("(GTIN 4006381333931)"),
        "EAN digits in the PDF"
    );
    let png = labels::ean_png(&ean::encode("96385074").unwrap(), 1).unwrap();
    let data = format!(
        "data:image/png;base64,{}",
        base64::Engine::encode(&base64::engine::general_purpose::STANDARD, &png)
    );
    let w = service::run(
        &f.data(),
        "save_png",
        &json!({ "data": data, "dir": out, "stem": "sheet/../x" }),
    )
    .unwrap();
    assert!(w["path"].as_str().unwrap().ends_with("sheetx.png"));
    assert_eq!(
        service::run(
            &f.data(),
            "save_png",
            &json!({ "data": "data:image/png;base64,AAAA", "dir": out })
        )
        .unwrap_err()
        .code,
        "invalid"
    );
}

#[test]
fn reports_value_low_with_orders_movements_and_slow_movers() {
    let mut f = fx();
    let now = openparts_core::now_ms();
    f.mv(receipt(f.a, 4_000, f.shelf)).unwrap();
    f.mv(receipt(f.a, 2_000, f.van)).unwrap();
    f.mv(receipt(f.b, 3_000, f.van)).unwrap();
    f.mv(issue(f.b, 1_000, f.van)).unwrap();
    let nop = catalog::save_article(
        &mut f.c,
        &json!({ "number": "N-1", "name": "no price", "category": "Misc", "location_id": f.shelf }),
    )
    .unwrap();
    f.mv(receipt(nop.id, 1_000, f.shelf)).unwrap();
    let by_loc = reports::value_by(&f.c, true).unwrap();
    let flat: Vec<(String, Option<String>, f64, i64)> = by_loc
        .iter()
        .map(|r| (r.group.clone(), r.currency.clone(), r.value, r.unpriced))
        .collect();
    assert_eq!(
        flat,
        [
            ("SHELF-A".to_string(), Some("CHF".to_string()), 1.4, 0),
            ("SHELF-A".to_string(), None, 0.0, 1),
            ("VAN".to_string(), Some("CHF".to_string()), 0.7, 0),
            ("VAN".to_string(), Some("EUR".to_string()), 9.0, 0),
        ]
    );
    let by_cat = reports::value_by(&f.c, false).unwrap();
    assert_eq!(
        by_cat.iter().map(|r| r.group.as_str()).collect::<Vec<_>>(),
        ["", "", "Misc"]
    );

    let low = reports::low(&f.c).unwrap();
    assert_eq!(
        (
            low.len(),
            low[0].shortfall,
            low[0].after_orders,
            low[0].covered
        ),
        (1, 4.0, 4.0, false)
    );
    let sup = catalog::save_supplier(&f.c, &json!({ "name": "Bossard" })).unwrap();
    let o = purchasing::save_order(&mut f.c, &json!({ "supplier_id": sup })).unwrap();
    purchasing::save_line(
        &mut f.c,
        &json!({ "order_id": o.id, "article_id": f.a, "qty": 3 }),
    )
    .unwrap();
    let low = reports::low(&f.c).unwrap();
    assert_eq!(low[0].on_order, 0.0, "a draft does not count");
    purchasing::set_status(&mut f.c, o.id, "ordered", "").unwrap();
    let low = reports::low(&f.c).unwrap();
    assert_eq!(
        (low[0].on_order, low[0].after_orders, low[0].covered),
        (3.0, 1.0, false)
    );
    purchasing::save_order(&mut f.c, &json!({ "supplier_id": sup })).unwrap();

    let m = reports::movements(&f.c, now - 60_000, now + 3_600_000).unwrap();
    assert_eq!(m.count, 5);
    let a = m.rows.iter().find(|r| r.number == "C-2001").unwrap();
    assert_eq!((a.receipts, a.issues, a.net), (3.0, 1.0, 2.0));
    assert_eq!(
        reports::movements(&f.c, now + 3_600_000, now + 7_200_000)
            .unwrap()
            .count,
        0
    );
    assert_eq!(
        reports::movements(&f.c, now, now).unwrap_err().code,
        "period"
    );

    let slow = reports::slow(&f.c, 30, now + 60_000).unwrap();
    assert_eq!(
        slow.iter().map(|r| r.number.as_str()).collect::<Vec<_>>(),
        ["N-1", "P-1001"],
        "C-2001 had an issue"
    );
    let later = reports::slow(&f.c, 30, now + 40 * 86_400_000).unwrap();
    assert_eq!(later.len(), 3);
    assert_eq!(later[2].number, "C-2001");
    assert_eq!(
        reports::slow(&f.c, 0, now).unwrap_err().code,
        "out_of_range"
    );

    let out = f.dir.path().join("out");
    fs::create_dir(&out).unwrap();
    for kind in reports::KINDS {
        let v = service::run(&f.data(), "export_report", &json!({ "kind": kind, "format": "csv", "dir": out, "delimiter": ";", "from_ms": now - 60_000, "to_ms": now + 3_600_000 })).unwrap();
        let t = fs::read_to_string(v["path"].as_str().unwrap()).unwrap();
        assert!(t.starts_with('\u{feff}'), "{kind}");
        assert_eq!(
            t.lines().count() as u64,
            1 + v["rows"].as_u64().unwrap(),
            "{kind}"
        );
    }
    let low_csv = fs::read_dir(&out)
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| p.to_string_lossy().contains("report-low"))
        .unwrap();
    assert!(fs::read_to_string(low_csv)
        .unwrap()
        .contains("P-1001;Hex bolt M8x40;pcs;;6;10;3;4;1"));
    let v = service::run(&f.data(), "export_report", &json!({ "format": "pdf", "dir": out, "lang": "de", "from_ms": now - 60_000, "to_ms": now + 3_600_000 })).unwrap();
    let pdf = fs::read(v["path"].as_str().unwrap()).unwrap();
    let text = String::from_utf8_lossy(&pdf);
    assert!(
        pdf.starts_with(b"%PDF-")
            && text.contains("(Lagerbericht) Tj")
            && text.contains("<4C6164656E68FC746572> Tj"),
        "German PDF"
    );
    assert!(text.contains("CHF 9.00") || text.contains("EUR 9.00"));
}
