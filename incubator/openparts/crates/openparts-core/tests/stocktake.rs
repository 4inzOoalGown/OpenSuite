mod common;

use common::*;
use openparts_core::service::run;
use openparts_core::stock::{Amount, Kind, MoveInput};
use openparts_core::{backup, catalog};
use serde_json::{json, Value};

fn ok(x: &Fx, cmd: &str, v: Value) -> Value {
    run(&x.data(), cmd, &v).unwrap()
}

fn code(x: &Fx, cmd: &str, v: Value) -> &'static str {
    run(&x.data(), cmd, &v).unwrap_err().code
}

fn setup() -> (Fx, Value) {
    let mut x = fx();
    x.mv(receipt(x.a, 10_000, x.shelf)).unwrap();
    x.mv(receipt(x.b, 5_000, x.shelf)).unwrap();
    x.mv(receipt(x.a, 3_000, x.van)).unwrap();
    let d = ok(
        &x,
        "new_stocktake",
        json!({ "name": "Year end", "location_id": x.shelf, "blind": true }),
    );
    assert_eq!(d["lines"].as_array().unwrap().len(), 2, "only the shelf");
    (x, d["stocktake"]["id"].clone())
}

fn count(x: &Fx, id: &Value, a: i64, q: &str, add: bool) -> Value {
    ok(
        x,
        "count_stocktake",
        json!({ "id": id, "article_id": a, "location_id": x.shelf, "qty": q, "add": add }),
    )
}

fn state(x: &Fx, id: &Value, a: i64) -> String {
    ok(x, "stocktake", json!({ "id": id }))["lines"]
        .as_array()
        .unwrap()
        .iter()
        .find(|l| l["article_id"] == a)
        .unwrap()["state"]
        .as_str()
        .unwrap()
        .to_string()
}

fn confirm(x: &Fx, id: &Value, l: &Value) -> Value {
    ok(
        x,
        "confirm_stocktake",
        json!({ "id": id, "lines": [l["line_id"]], "confirmed": true }),
    )
}

#[test]
fn only_confirmed_differences_are_booked_in_one_step() {
    let (x, id) = setup();
    assert_eq!(
        code(&x, "book_stocktake", json!({ "id": id })),
        "stocktake_empty"
    );
    for _ in 0..3 {
        count(&x, &id, x.a, "1", true);
    }
    assert_eq!(
        count(&x, &id, x.a, "5", true)["counted"],
        8.0,
        "scans add up"
    );
    let a = count(&x, &id, x.a, "8", false);
    assert_eq!(
        (&a["difference"], &a["value"], &a["state"]),
        (&json!(-2.0), &json!(-0.7), &json!("difference"))
    );
    let b = count(&x, &id, x.b, "6", false);
    assert_eq!(
        code(&x, "book_stocktake", json!({ "id": id })),
        "nothing_confirmed"
    );
    confirm(&x, &id, &a);
    let n = x.count("movements");
    let d = ok(&x, "book_stocktake", json!({ "id": id, "lang": "de" }));
    assert_eq!(d["stocktake"]["status"], "booked");
    assert_eq!(
        (x.qty(x.a, x.shelf), x.qty(x.b, x.shelf), x.qty(x.a, x.van)),
        (8_000, 5_000, 3_000)
    );
    assert_eq!(x.count("movements"), n + 1);
    let m = &ok(&x, "movements", json!({ "limit": 1 }))[0];
    assert_eq!(
        (&m["kind"], &m["reason"]),
        (&json!("adjustment"), &json!("Inventur"))
    );
    assert!(
        m["reference"].as_str().unwrap().starts_with("ST-")
            && m["reference"].as_str().unwrap().ends_with("Year end")
    );
    assert_eq!(
        (state(&x, &id, x.a), state(&x, &id, x.b)),
        ("booked".into(), "skipped".into())
    );
    assert_eq!(
        code(
            &x,
            "recount_stocktake",
            json!({ "line_id": b["line_id"], "recount": true })
        ),
        "stocktake_state"
    );
    assert_eq!(
        code(&x, "delete_stocktake", json!({ "id": id })),
        "stocktake_state"
    );
    x.assert_journal_ok();
}

#[test]
fn movements_during_counting_do_not_change_the_difference() {
    let (mut x, id) = setup();
    let a = count(&x, &id, x.a, "8", false);
    x.mv(issue(x.a, 3_000, x.shelf)).unwrap();
    x.mv(receipt(x.a, 1_000, x.shelf)).unwrap();
    let d = confirm(&x, &id, &a);
    let l = d["lines"]
        .as_array()
        .unwrap()
        .iter()
        .find(|l| l["article_id"] == x.a)
        .unwrap()
        .clone();
    assert_eq!(
        (&l["expected"], &l["difference"], &l["moved"], &l["state"]),
        (&json!(10.0), &json!(-2.0), &json!(-2.0), &json!("moved"))
    );
    ok(&x, "book_stocktake", json!({ "id": id }));
    assert_eq!(x.qty(x.a, x.shelf), 6_000, "8 counted - 3 out + 1 in");
    x.assert_journal_ok();
}

#[test]
fn movement_before_the_count_is_part_of_expected() {
    let (mut x, id) = setup();
    x.mv(issue(x.a, 3_000, x.shelf)).unwrap();
    let a = count(&x, &id, x.a, "7", false);
    assert_eq!((&a["expected"], &a["state"]), (&json!(7.0), &json!("same")));
    let fresh = catalog::save_article(&mut x.c, &json!({ "number": "NEW", "name": "New" }))
        .unwrap()
        .id;
    x.mv(receipt(fresh, 1_000, x.shelf)).unwrap();
    assert_eq!(
        state(&x, &id, fresh),
        "uncounted",
        "new stock appears in the list"
    );
}

#[test]
fn adding_after_a_movement_needs_a_new_count() {
    let (mut x, id) = setup();
    count(&x, &id, x.a, "4", true);
    x.mv(issue(x.a, 1_000, x.shelf)).unwrap();
    assert_eq!(
        code(
            &x,
            "count_stocktake",
            json!({ "id": id, "article_id": x.a, "location_id": x.shelf, "qty": 1, "add": true })
        ),
        "count_moved"
    );
    assert_eq!(count(&x, &id, x.a, "9", false)["state"], "same");
}

#[test]
fn an_adjustment_or_too_little_stock_forces_a_recount() {
    let (mut x, id) = setup();
    let second = ok(&x, "new_stocktake", json!({ "category": "" }))["stocktake"]["id"].clone();
    let a = count(&x, &id, x.a, "8", false);
    let a2 = count(&x, &second, x.a, "8", false);
    let b = count(&x, &id, x.b, "0", false);
    confirm(&x, &id, &a);
    confirm(&x, &second, &a2);
    ok(&x, "book_stocktake", json!({ "id": second }));
    assert_eq!(x.qty(x.a, x.shelf), 8_000);
    assert_eq!(state(&x, &id, x.a), "conflict");
    let before = x.snapshot();
    assert_eq!(
        code(&x, "book_stocktake", json!({ "id": id })),
        "stocktake_recount"
    );
    assert_eq!(x.snapshot(), before, "nothing booked twice");
    x.mv(issue(x.b, 1_000, x.shelf)).unwrap();
    assert_eq!(
        state(&x, &id, x.b),
        "conflict",
        "5 - 1 - 5 would be below zero"
    );
    assert_eq!(
        code(
            &x,
            "confirm_stocktake",
            json!({ "id": id, "lines": [b["line_id"]], "confirmed": true })
        ),
        "stocktake_recount"
    );
    count(&x, &id, x.a, "8", false);
    let b = count(&x, &id, x.b, "0", false);
    confirm(&x, &id, &b);
    ok(&x, "book_stocktake", json!({ "id": id }));
    assert_eq!((x.qty(x.a, x.shelf), x.qty(x.b, x.shelf)), (8_000, 0));
    let mut m = MoveInput::new(Kind::Adjustment, x.a, 0)
        .from(x.shelf)
        .reason("x");
    m.amount = Amount::Counted(9_000);
    x.mv(m).unwrap();
    x.assert_journal_ok();
}

#[test]
fn one_failing_line_rolls_everything_back() {
    let (x, id) = setup();
    let a = count(&x, &id, x.a, "8", false);
    let b = count(&x, &id, x.b, "6", false);
    confirm(&x, &id, &a);
    confirm(&x, &id, &b);
    x.c.execute_batch(&format!(
        "CREATE TRIGGER t BEFORE UPDATE ON stock WHEN NEW.article_id = {} BEGIN SELECT RAISE(ABORT, 'x'); END",
        x.a
    ))
    .unwrap();
    let before = x.snapshot();
    assert_eq!(code(&x, "book_stocktake", json!({ "id": id })), "db");
    assert_eq!(x.snapshot(), before);
    assert_eq!(
        ok(&x, "stocktake", json!({ "id": id }))["stocktake"]["status"],
        "counting"
    );
}

#[test]
fn recount_scope_report_and_backup() {
    let (mut x, id) = setup();
    assert_eq!(
        code(&x, "new_stocktake", json!({ "name": "x" })),
        "stocktake_scope_required"
    );
    assert_eq!(
        code(
            &x,
            "count_stocktake",
            json!({ "id": id, "article_id": x.a, "location_id": x.van, "qty": 1 })
        ),
        "stocktake_scope"
    );
    assert_eq!(
        code(
            &x,
            "count_stocktake",
            json!({ "id": id, "article_id": x.a, "location_id": x.shelf, "qty": "-1" })
        ),
        "negative"
    );
    let a = count(&x, &id, x.a, "8", false);
    confirm(&x, &id, &a);
    ok(
        &x,
        "recount_stocktake",
        json!({ "line_id": a["line_id"], "recount": true }),
    );
    assert_eq!(state(&x, &id, x.a), "recount");
    assert_eq!(
        code(
            &x,
            "confirm_stocktake",
            json!({ "id": id, "lines": [a["line_id"]], "confirmed": true })
        ),
        "stocktake_recount"
    );
    assert_eq!(
        count(&x, &id, x.a, "1", true)["counted"],
        1.0,
        "a recount starts at zero"
    );
    ok(
        &x,
        "clear_stocktake_count",
        json!({ "line_id": a["line_id"] }),
    );
    assert_eq!(state(&x, &id, x.a), "uncounted");
    count(&x, &id, x.a, "12.5", false);

    let out = x.dir.path().join("out");
    std::fs::create_dir_all(&out).unwrap();
    let p = ok(&x, "export_stocktake", json!({ "id": id, "dir": out }));
    let csv = std::fs::read_to_string(p["path"].as_str().unwrap()).unwrap();
    assert!(
        csv.contains("SHELF-A,,P-1001,Hex bolt M8x40,pcs,10,12.5,2.5,0.88,CHF,difference,"),
        "{csv}"
    );
    let p = ok(
        &x,
        "export_stocktake",
        json!({ "id": id, "dir": out, "format": "pdf", "lang": "de" }),
    );
    let text =
        String::from_utf8_lossy(&std::fs::read(p["path"].as_str().unwrap()).unwrap()).to_string();
    assert!(
        text.to_uppercase().contains("496E76656E7475722053542D")
            && text.contains("(12.5) Tj")
            && text.contains("(Soll) Tj")
    );

    let want = ok(&x, "stocktake", json!({ "id": id }));
    let b = backup::backup(&x.c, &x.data(), &out).unwrap();
    let other = tempfile::tempdir().unwrap();
    let data = other.path().join("d");
    backup::restore(&data, b.path.as_ref()).unwrap();
    assert_eq!(run(&data, "stocktake", &json!({ "id": id })).unwrap(), want);
    let e = catalog::save_location(&x.c, &json!({ "code": "EMPTY" })).unwrap();
    let t = ok(&x, "new_stocktake", json!({ "location_id": e }))["stocktake"]["id"].clone();
    assert_eq!(
        catalog::delete_location(&mut x.c, e).unwrap_err().code,
        "location_in_stocktake"
    );
    ok(&x, "delete_stocktake", json!({ "id": t }));
    catalog::delete_location(&mut x.c, e).unwrap();
}
