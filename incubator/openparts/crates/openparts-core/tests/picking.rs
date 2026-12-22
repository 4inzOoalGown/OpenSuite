mod common;

use common::*;
use openparts_core::service::run;
use openparts_core::{backup, catalog, purchasing};
use serde_json::{json, Value};

fn setup() -> (Fx, i64) {
    let mut x = fx();
    x.mv(receipt(x.a, 10_000, x.shelf)).unwrap();
    x.mv(receipt(x.a, 5_000, x.van)).unwrap();
    x.mv(receipt(x.b, 2_500, x.van)).unwrap();
    let (a, b) = (x.a, x.b);
    let id = ok(
        &x,
        "save_pick_list",
        json!({ "list": { "name": "Job 7", "reference": "Boat" } }),
    )["id"]
        .as_i64()
        .unwrap();
    ok(
        &x,
        "add_pick_line",
        json!({ "list_id": id, "article_id": a, "qty": "12" }),
    );
    ok(
        &x,
        "add_pick_line",
        json!({ "list_id": id, "article_id": b, "qty": "4" }),
    );
    (x, id)
}

fn ok(x: &Fx, cmd: &str, v: Value) -> Value {
    run(&x.data(), cmd, &v).unwrap()
}

fn code(x: &Fx, cmd: &str, v: Value) -> &'static str {
    run(&x.data(), cmd, &v).unwrap_err().code
}

fn line<'a>(d: &'a Value, number: &str) -> &'a Value {
    d["lines"]
        .as_array()
        .unwrap()
        .iter()
        .find(|l| l["number"] == number)
        .unwrap()
}

#[test]
fn shows_stock_reservations_and_missing() {
    let (x, id) = setup();
    let d = ok(&x, "pick_list", json!({ "id": id }));
    assert_eq!(d["list"]["status"], "open");
    let l = line(&d, "P-1001");
    assert_eq!(
        (&l["stock"], &l["reserved"], &l["missing"]),
        (&json!(15.0), &json!(0.0), &json!(0.0))
    );
    assert_eq!(line(&d, "C-2001")["missing"], 1.5);
    let places: Vec<_> = d["places"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            (
                p["location"].as_str().unwrap(),
                p["number"].as_str().unwrap(),
                p["qty"].as_f64().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        places,
        [
            ("SHELF-A", "P-1001", 10.0),
            ("VAN", "C-2001", 2.5),
            ("VAN", "P-1001", 2.0)
        ]
    );

    let other = ok(&x, "copy_pick_list", json!({ "id": id, "name": "Job 8" }))["id"].clone();
    let d = ok(&x, "pick_list", json!({ "id": other }));
    let l = line(&d, "P-1001");
    assert_eq!(
        (&l["reserved"], &l["missing"], &l["to_order"]),
        (&json!(12.0), &json!(9.0), &json!(9.0))
    );
    assert_eq!(l["taken"], 0.0);
    ok(&x, "close_pick_list", json!({ "id": id }));
    let d = ok(&x, "pick_list", json!({ "id": other }));
    assert_eq!(
        line(&d, "P-1001")["reserved"],
        0.0,
        "a closed list reserves nothing"
    );
    assert_eq!(
        code(
            &x,
            "add_pick_line",
            json!({ "list_id": id, "article_id": x.a, "qty": 1 })
        ),
        "pick_state"
    );
}

#[test]
fn taking_is_one_transaction_and_partial_taking_stays_open() {
    let (x, id) = setup();
    let d = ok(&x, "pick_list", json!({ "id": id }));
    let (la, lb) = (
        line(&d, "P-1001")["id"].clone(),
        line(&d, "C-2001")["id"].clone(),
    );
    let before = x.snapshot();
    let e = run(
        &x.data(),
        "take_pick_list",
        &json!({ "id": id, "lines": [
            { "line_id": la, "location_id": x.shelf, "qty": "5" },
            { "line_id": lb, "location_id": x.van, "qty": "3" } ] }),
    )
    .unwrap_err();
    assert_eq!(e.code, "insufficient_stock");
    assert_eq!(x.snapshot(), before, "nothing booked");
    assert_eq!(
        ok(&x, "pick_list", json!({ "id": id }))["list"]["status"],
        "open"
    );
    assert_eq!(
        code(
            &x,
            "take_pick_list",
            json!({ "id": id, "lines": [
            { "line_id": la, "location_id": x.shelf, "qty": "7" }, { "line_id": la, "location_id": x.van, "qty": "5.001" }] })
        ),
        "over_pick"
    );
    assert_eq!(x.snapshot(), before);
    assert_eq!(
        code(&x, "take_pick_list", json!({ "id": id, "lines": [] })),
        "nothing_to_book"
    );

    let d = ok(
        &x,
        "take_pick_list",
        json!({ "id": id, "lines": [
        { "line_id": la, "location_id": x.shelf, "qty": "10" },
        { "line_id": la, "location_id": x.van, "qty": "2" },
        { "line_id": lb, "location_id": x.van, "qty": "2.5" } ] }),
    );
    assert_eq!(d["list"]["status"], "partial");
    assert_eq!(line(&d, "C-2001")["open"], 1.5);
    assert_eq!(d["movements"].as_array().unwrap().len(), 3);
    assert_eq!(
        d["movements"][0]["reference"],
        "PL-".to_string() + &d["list"]["number"].as_str().unwrap()[3..] + " · Job 7"
    );
    assert_eq!(
        (x.qty(x.a, x.shelf), x.qty(x.a, x.van), x.qty(x.b, x.van)),
        (0, 3_000, 0)
    );
    x.assert_journal_ok();
    assert_eq!(
        code(&x, "set_pick_line", json!({ "id": lb, "qty": "2" })),
        "pick_below_taken"
    );
    assert_eq!(
        code(&x, "delete_pick_line", json!({ "id": lb })),
        "pick_below_taken"
    );
    assert_eq!(
        code(&x, "delete_pick_list", json!({ "id": id })),
        "pick_has_movements"
    );
    let d = ok(&x, "set_pick_line", json!({ "id": lb, "qty": "2.5" }));
    assert_eq!(d["list"]["status"], "done");
}

#[test]
fn returns_have_their_own_movements() {
    let (x, id) = setup();
    let d = ok(&x, "pick_list", json!({ "id": id }));
    let la = line(&d, "P-1001")["id"].clone();
    ok(
        &x,
        "take_pick_list",
        json!({ "id": id, "lines": [
        { "line_id": la, "location_id": x.shelf, "qty": "10" }, { "line_id": la, "location_id": x.van, "qty": "2" }] }),
    );
    let d = ok(
        &x,
        "return_pick_list",
        json!({ "id": id, "lang": "de", "lines": [{ "line_id": la, "location_id": x.shelf, "qty": "4" }] }),
    );
    assert_eq!(
        (&line(&d, "P-1001")["returned"], &line(&d, "P-1001")["open"]),
        (&json!(4.0), &json!(0.0))
    );
    assert_eq!(
        (&d["movements"][0]["kind"], &d["movements"][0]["reason"]),
        (&json!("receipt"), &json!("Rückgabe"))
    );
    let back: Vec<_> = d["returns"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| (p["location"].clone(), p["qty"].clone()))
        .collect();
    assert_eq!(
        back,
        [(json!("SHELF-A"), json!(6.0)), (json!("VAN"), json!(2.0))]
    );
    assert_eq!(
        code(
            &x,
            "return_pick_list",
            json!({ "id": id, "lines": [{ "line_id": la, "location_id": x.shelf, "qty": "8.5" }] })
        ),
        "over_return"
    );
    let all: Vec<_> = d["returns"].as_array().unwrap().iter()
        .map(|p| json!({ "line_id": p["line_id"], "location_id": p["location_id"], "qty": p["qty"] })).collect();
    let d = ok(&x, "return_pick_list", json!({ "id": id, "lines": all }));
    assert!(d["returns"].as_array().unwrap().is_empty());
    assert_eq!((x.qty(x.a, x.shelf), x.qty(x.a, x.van)), (10_000, 5_000));
    x.assert_journal_ok();
}

#[test]
fn missing_goes_into_one_draft_per_supplier_once() {
    let mut x = fx();
    let s1 = catalog::save_supplier(&x.c, &json!({ "name": "Bolts" })).unwrap();
    let s2 = catalog::save_supplier(&x.c, &json!({ "name": "Cables" })).unwrap();
    let mk = |x: &mut Fx, n: &str, s: Option<i64>| {
        catalog::save_article(
            &mut x.c,
            &json!({ "number": n, "name": n, "supplier_id": s }),
        )
        .unwrap()
        .id
    };
    let arts = [
        mk(&mut x, "S1", Some(s1)),
        mk(&mut x, "S2", Some(s1)),
        mk(&mut x, "S3", Some(s2)),
        mk(&mut x, "S4", None),
    ];
    let sa = purchasing::supplier_articles(&x.c, Some(arts[0]), None).unwrap()[0].id;
    purchasing::save_supplier_article(&mut x.c, &json!({ "id": sa, "article_id": arts[0], "supplier_id": s1, "price": "0.25", "currency": "EUR", "price_date": "2026-12-01", "supplier_number": "B-9" })).unwrap();
    let id = ok(&x, "save_pick_list", json!({ "name": "Job" }))["id"].clone();
    for a in arts {
        ok(
            &x,
            "add_pick_line",
            json!({ "list_id": id, "article_id": a, "qty": 3 }),
        );
    }
    let r = ok(&x, "order_pick_list", json!({ "id": id }));
    assert_eq!(
        (
            r["orders"].as_array().unwrap().len(),
            &r["lines"],
            &r["without_supplier"]
        ),
        (2, &json!(3), &json!(["S4"]))
    );
    let o = &r["orders"][0];
    assert_eq!(
        (&o["status"], &o["currency"], &o["lines"], &o["unpriced"]),
        (&json!("draft"), &json!("EUR"), &json!(2), &json!(1))
    );
    let r = ok(&x, "order_pick_list", json!({ "id": id }));
    assert!(
        r["orders"].as_array().unwrap().is_empty(),
        "not ordered twice"
    );
    let copy = ok(&x, "copy_pick_list", json!({ "id": id, "name": "Second" }))["id"].clone();
    let d = ok(&x, "pick_list", json!({ "id": copy }));
    assert_eq!(
        line(&d, "S1")["to_order"],
        3.0,
        "demand of both lists minus the draft"
    );
}

#[test]
fn export_in_walking_order_delete_rules_and_backup() {
    let (mut x, id) = setup();
    let out = x.dir.path().join("out");
    std::fs::create_dir_all(&out).unwrap();
    for (n, bin) in [("W-1", "A-10"), ("W-2", "A-2")] {
        let a = catalog::save_article(
            &mut x.c,
            &json!({ "number": n, "name": "=1+1", "location_id": x.shelf, "bin": bin }),
        )
        .unwrap()
        .id;
        x.mv(receipt(a, 1_000, x.shelf)).unwrap();
        ok(
            &x,
            "add_pick_line",
            json!({ "list_id": id, "article_id": a, "qty": 1 }),
        );
        assert!(catalog::set_archived(&x.c, a, true).unwrap().archived);
        catalog::set_archived(&x.c, a, false).unwrap();
    }
    let p = ok(
        &x,
        "export_pick_list",
        json!({ "id": id, "dir": out, "delimiter": ";" }),
    );
    let csv = std::fs::read_to_string(p["path"].as_str().unwrap()).unwrap();
    assert!(csv.starts_with('\u{feff}'));
    let (i, j) = (
        csv.find("SHELF-A;A-2;W-2;'=1+1").unwrap(),
        csv.find("SHELF-A;A-10;W-1").unwrap(),
    );
    assert!(i < j, "{csv}");
    assert!(
        csv.contains("VAN;;C-2001;Brake cable;m;4;0;0;4;2.5;2.5;1.5"),
        "{csv}"
    );
    let p = ok(
        &x,
        "export_pick_list",
        json!({ "id": id, "dir": out, "format": "pdf", "lang": "de" }),
    );
    let pdf = std::fs::read(p["path"].as_str().unwrap()).unwrap();
    let text = String::from_utf8_lossy(&pdf);
    assert!(
        text.starts_with("%PDF-")
            && text
                .to_uppercase()
                .contains("456E746E61686D656C6973746520504C2D")
            && text.contains("(Fehlt) Tj")
            && text.contains("(A-10) Tj")
    );

    let la = line(&ok(&x, "pick_list", json!({ "id": id })), "P-1001")["id"].clone();
    ok(
        &x,
        "take_pick_list",
        json!({ "id": id, "lines": [{ "line_id": la, "location_id": x.shelf, "qty": 1 }] }),
    );
    let fresh = catalog::save_article(&mut x.c, &json!({ "number": "N", "name": "N" }))
        .unwrap()
        .id;
    ok(
        &x,
        "add_pick_line",
        json!({ "list_id": id, "article_id": fresh, "qty": 1 }),
    );
    assert_eq!(
        catalog::delete_article(&mut x.c, fresh).unwrap_err().code,
        "article_in_lists"
    );

    let want = ok(&x, "pick_list", json!({ "id": id }));
    let b = backup::backup(&x.c, &x.data(), &out).unwrap();
    let other = tempfile::tempdir().unwrap();
    backup::restore(&other.path().join("d"), b.path.as_ref()).unwrap();
    assert_eq!(
        run(&other.path().join("d"), "pick_list", &json!({ "id": id })).unwrap(),
        want
    );

    x.c.execute(
        "UPDATE pick_lines SET taken = 2000 WHERE article_id = ?1",
        [x.a],
    )
    .unwrap();
    assert_eq!(
        openparts_core::stock::verify(&x.c)
            .unwrap()
            .pick_differences,
        1
    );
    assert_eq!(code(&x, "bad_pick_li", json!({})), "unknown_command");
}
