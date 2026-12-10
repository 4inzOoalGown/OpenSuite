mod common;

use common::*;
use openparts_core::catalog::{self, Filter};
use openparts_core::csvio::{self, ExportKind};
use openparts_core::stock;
use std::fs;

const GOOD: &str = "number;name;category;manufacturer;supplier;unit;location;bin;min_stock;price;currency;barcode;notes;stock;colour\n\
B-10;Spark plug NGK BR8ES;Ignition;NGK;Moto Parts AG;pcs;SHELF-A;A-03;4;8,90;CHF;0087295110397;;12;red\n\
B-11;Chain lube 400 ml;Chemicals;Motul;Moto Parts AG;pcs;Cabinet 2;C-1;2;1’234.50;EUR;;\"multi\nline note\";3;\n\
P-1001;Hex bolt M8x40 (renamed);Fasteners;;;pcs;SHELF-A;A-01;20;0.40;CHF;;;;\n";

#[test]
fn preview_writes_nothing_and_commit_imports_everything() {
    let mut f = fx();
    let path = f.dir.path().join("parts.csv");
    fs::write(&path, format!("\u{feff}{GOOD}")).unwrap();
    let before = f.snapshot();
    let p = csvio::preview(&f.c, &path).unwrap();
    assert_eq!(f.snapshot(), before, "preview must not write");
    assert!(
        p.ok(),
        "{:?}",
        p.rows.iter().map(|r| &r.errors).collect::<Vec<_>>()
    );
    assert_eq!(p.delimiter, ";");
    assert_eq!((p.create, p.update, p.opening_stock), (2, 1, 2));
    assert_eq!(p.ignored_columns, ["colour"]);
    assert_eq!(p.new_locations, ["Cabinet 2"]);
    assert_eq!(p.new_suppliers, ["Moto Parts AG"]);
    assert_eq!(p.rows.iter().map(|r| r.line).collect::<Vec<_>>(), [2, 3, 5]);

    let r = csvio::commit(&mut f.c, &path).unwrap();
    assert_eq!(
        (
            r.created,
            r.updated,
            r.opening_stock,
            r.locations,
            r.suppliers
        ),
        (2, 1, 2, 1, 1)
    );
    let b10 = catalog::find_by_number(&f.c, "B-10").unwrap().unwrap();
    assert_eq!(
        (b10.stock, b10.price, b10.min_stock, b10.bin.as_str()),
        (12.0, Some(8.9), 4.0, "A-03")
    );
    assert_eq!(b10.supplier.as_deref(), Some("Moto Parts AG"));
    let b11 = catalog::find_by_number(&f.c, "B-11").unwrap().unwrap();
    assert_eq!(
        (b11.price, b11.currency.as_str(), b11.location.as_deref()),
        (Some(1234.5), "EUR", Some("Cabinet 2"))
    );
    assert_eq!(b11.notes, "multi\nline note");
    let p1 = catalog::get_article(&f.c, f.a).unwrap();
    assert_eq!(
        (p1.name.as_str(), p1.min_stock, p1.price),
        ("Hex bolt M8x40 (renamed)", 20.0, Some(0.4))
    );
    let h = stock::history(&f.c, b10.id, 10).unwrap();
    assert_eq!(
        (h.len(), h[0].reason.as_str(), h[0].reference.as_str()),
        (1, "CSV import", "parts.csv")
    );
    f.assert_journal_ok();
}

#[test]
fn bad_rows_are_reported_per_row_and_nothing_is_written() {
    let mut f = fx();
    let csv = "number,name,unit,location,min_stock,price,currency,barcode,stock\n\
        N-1,Good row,pcs,SHELF-A,1,2.50,CHF,,5\n\
        ,No number,pcs,,,,,,\n\
        N-3,,pcs,,,,,,\n\
        N-4,Bad price,pcs,,,12.345,CHF,,\n\
        N-5,Bad currency,pcs,,,1,USD,,\n\
        N-1,Duplicate number,pcs,,,,,,\n\
        N-7,Negative minimum,pcs,,-3,,,,\n\
        N-8,Stock without location,pcs,,,,,,4\n\
        P-1001,Stock for an existing article,pcs,SHELF-A,,,,,4\n\
        N-10,Too few fields\n\
        N-11,Bad stock,pcs,SHELF-A,,,,,lots\n\
        N-12,Barcode taken,pcs,,,,,111,\n\
        N-13,Barcode taken again,pcs,,,,,111,\n";
    let path = f.dir.path().join("bad.csv");
    fs::write(&path, csv).unwrap();
    let before = f.snapshot();
    let p = csvio::preview(&f.c, &path).unwrap();
    let codes: Vec<(u64, Vec<(&str, &str)>)> = p
        .rows
        .iter()
        .filter(|r| !r.errors.is_empty())
        .map(|r| {
            (
                r.line,
                r.errors
                    .iter()
                    .map(|e| (e.field.as_str(), e.code.as_str()))
                    .collect(),
            )
        })
        .collect();
    assert_eq!(
        codes,
        vec![
            (3, vec![("number", "required")]),
            (4, vec![("name", "required")]),
            (5, vec![("price", "invalid_number")]),
            (6, vec![("currency", "currency")]),
            (7, vec![("number", "duplicate_in_file")]),
            (8, vec![("min_stock", "negative")]),
            (9, vec![("location", "location_required")]),
            (10, vec![("stock", "stock_existing")]),
            (11, vec![("", "columns")]),
            (12, vec![("stock", "invalid_number")]),
            (14, vec![("barcode", "duplicate_in_file")]),
        ]
    );
    assert_eq!(p.error_rows, 11);
    assert!(!p.ok());
    let e = csvio::commit(&mut f.c, &path).unwrap_err();
    assert_eq!(e.code, "import_errors");
    assert_eq!(e.params["rows"], 11);
    assert_eq!(f.snapshot(), before, "a refused import writes nothing");
}

#[test]
fn a_failure_in_the_middle_of_the_import_rolls_everything_back() {
    let mut f = fx();
    let path = f.dir.path().join("parts.csv");
    fs::write(&path, GOOD).unwrap();
    f.c.execute_batch(
        "CREATE TEMP TRIGGER fail_b11 BEFORE INSERT ON main.articles WHEN NEW.number = 'B-11'
         BEGIN SELECT RAISE(ABORT, 'simulated disk failure'); END;",
    )
    .unwrap();
    let before = f.snapshot();
    let e = csvio::commit(&mut f.c, &path).unwrap_err();
    assert!(e.message.contains("simulated disk failure"), "{e}");
    assert_eq!(
        f.snapshot(),
        before,
        "B-10, its stock, the new supplier and location were rolled back"
    );
    f.c.execute_batch("DROP TRIGGER temp.fail_b11").unwrap();
    csvio::commit(&mut f.c, &path).unwrap();
    assert_eq!(
        catalog::list_articles(&f.c, &Filter::default())
            .unwrap()
            .len(),
        4
    );
}

#[test]
fn file_level_errors() {
    let f = fx();
    let cases: [(&str, &[u8], &str); 4] = [
        ("missing.csv", b"name;unit\nx;pcs\n", "missing_column"),
        ("empty.csv", b"number,name\n", "empty"),
        (
            "dupcol.csv",
            b"number,name,Bezeichnung\n1,a,b\n",
            "duplicate_column",
        ),
        ("latin1.csv", b"number;name\nX-1;Schl\xfcssel\n", ""),
    ];
    for (name, bytes, code) in cases {
        let path = f.dir.path().join(name);
        fs::write(&path, bytes).unwrap();
        match csvio::preview(&f.c, &path) {
            Ok(p) => assert_eq!(
                p.file_errors.first().map(|e| e.code.as_str()),
                Some(code),
                "{name}"
            ),
            Err(e) => assert_eq!((name, e.code), ("latin1.csv", "encoding")),
        }
    }
    assert_eq!(
        csvio::preview(&f.c, f.dir.path()).unwrap_err().code,
        "not_a_file"
    );
}

#[test]
fn export_round_trips_and_guards_formulas() {
    let mut f = fx();
    f.mv(receipt(f.a, 12_500, f.shelf)).unwrap();
    catalog::save_article(&mut f.c, &serde_json::json!({ "id": f.a, "number": "P-1001", "name": "Hex bolt M8x40", "min_stock": 10, "price": "0.35", "location_id": f.shelf, "gtin": "4006381333931" })).unwrap();
    catalog::save_article(&mut f.c, &serde_json::json!({ "number": "=X1", "name": "+cmd|' /C calc'!A0", "notes": "line1\nline2" })).unwrap();
    let (text, n) = csvio::export_text(&f.c, ExportKind::Articles, b',').unwrap();
    assert_eq!(n, 3);
    assert!(text.contains("'=X1,'+cmd|"), "{text}");
    assert!(
        text.contains("P-1001,Hex bolt M8x40,,,,,,pcs,SHELF-A,,10,0.35,CHF,,4006381333931,,,12.5"),
        "{text}"
    );

    let other = fx();
    let path = other.dir.path().join("export.csv");
    fs::write(&path, &text).unwrap();
    let p = csvio::preview(&other.c, &path).unwrap();
    assert!(
        p.ok(),
        "{:?}",
        p.rows.iter().map(|r| &r.errors).collect::<Vec<_>>()
    );
    assert_eq!(p.ignored_columns, ["archived", "stock_total"]);
    let mut oc = other.conn();
    csvio::commit(&mut oc, &path).unwrap();
    let x = catalog::find_by_number(&oc, "=X1").unwrap().unwrap();
    assert_eq!(
        (x.name.as_str(), x.notes.as_str()),
        ("+cmd|' /C calc'!A0", "line1\nline2")
    );
    let g = catalog::find_by_number(&oc, "P-1001").unwrap().unwrap();
    assert_eq!(g.gtin.as_deref(), Some("4006381333931"));

    let out = f.dir.path().join("out");
    fs::create_dir(&out).unwrap();
    let (p1, _) = csvio::export(&f.c, ExportKind::Movements, &out, b';').unwrap();
    let (p2, _) = csvio::export(&f.c, ExportKind::Movements, &out, b';').unwrap();
    assert_ne!(p1, p2, "a second export never overwrites the first");
    let m = fs::read_to_string(&p1).unwrap();
    assert!(m.starts_with("\u{feff}id;time_utc;kind;number"), "{m}");
    assert!(
        m.contains(";receipt;P-1001;Hex bolt M8x40;;SHELF-A;12.5;pcs;"),
        "{m}"
    );
    let (s, n) = csvio::export_text(&f.c, ExportKind::Stock, b',').unwrap();
    assert_eq!(
        (n, s.lines().nth(1)),
        (1, Some("P-1001,Hex bolt M8x40,SHELF-A,Shelf A,12.5,pcs"))
    );
    assert_eq!(
        csvio::export(&f.c, ExportKind::Stock, &f.dir.path().join("nope"), b',')
            .unwrap_err()
            .code,
        "folder"
    );
}
