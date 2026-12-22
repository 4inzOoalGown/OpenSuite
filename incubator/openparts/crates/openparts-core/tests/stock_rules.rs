mod common;

use common::*;
use openparts_core::catalog::{self, Filter};
use openparts_core::stock::{self, Amount, Kind, MoveInput};
use openparts_core::{db, service};
use serde_json::json;
use std::sync::{Arc, Barrier};

#[test]
fn issue_beyond_stock_is_refused_and_changes_nothing() {
    let mut f = fx();
    f.mv(receipt(f.a, 25_000, f.shelf)).unwrap();
    f.mv(issue(f.a, 20_000, f.shelf)).unwrap();
    let before = f.snapshot();
    let e = f.mv(issue(f.a, 10_000, f.shelf)).unwrap_err();
    assert_eq!(e.code, "insufficient_stock", "{e}");
    assert_eq!(e.params["available"], json!(5.0));
    assert_eq!(e.params["requested"], json!(10.0));
    assert_eq!(e.params["location"], json!("SHELF-A"));
    assert_eq!(f.snapshot(), before);
    let e = f.mv(issue(f.a, 1_000, f.van)).unwrap_err();
    assert_eq!(e.code, "insufficient_stock");
    assert_eq!(e.params["available"], json!(0.0));
    f.mv(issue(f.a, 5_000, f.shelf)).unwrap();
    assert_eq!(f.qty(f.a, f.shelf), 0);
    assert_eq!(
        f.mv(issue(f.a, 1, f.shelf)).unwrap_err().code,
        "insufficient_stock"
    );
    assert_eq!(f.count("movements"), 3);
    f.assert_journal_ok();
}

#[test]
fn quantities_must_be_positive() {
    let mut f = fx();
    for q in [0, -5_000] {
        assert_eq!(
            f.mv(receipt(f.a, q, f.shelf)).unwrap_err().code,
            "not_positive"
        );
        assert_eq!(
            f.mv(issue(f.a, q, f.shelf)).unwrap_err().code,
            "not_positive"
        );
    }
    assert_eq!(
        f.mv(receipt(f.a, 1_000, 999)).unwrap_err().code,
        "not_found"
    );
    assert_eq!(
        f.mv(receipt(999, 1_000, f.shelf)).unwrap_err().code,
        "not_found"
    );
    assert_eq!(
        f.mv(MoveInput::new(Kind::Receipt, f.a, 1_000))
            .unwrap_err()
            .code,
        "required"
    );
    assert_eq!(f.count("movements"), 0);
}

#[test]
fn concurrent_issues_from_two_connections_only_one_succeeds() {
    let f = fx();
    let mut c = f.conn();
    for round in 0..25 {
        stock::record(&mut c, &receipt(f.a, 7_000, f.shelf)).unwrap();
        let barrier = Arc::new(Barrier::new(2));
        let handles: Vec<_> = (0..2)
            .map(|_| {
                let data = f.data();
                let barrier = barrier.clone();
                let a = f.a;
                let shelf = f.shelf;
                std::thread::spawn(move || {
                    let mut own = db::open(&data).unwrap();
                    barrier.wait();
                    stock::record(&mut own, &issue(a, 7_000, shelf))
                })
            })
            .collect();
        let results: Vec<_> = handles.into_iter().map(|h| h.join().unwrap()).collect();
        let ok = results.iter().filter(|r| r.is_ok()).count();
        assert_eq!(ok, 1, "round {round}: {results:?}");
        let err = results.iter().find_map(|r| r.as_ref().err()).unwrap();
        assert_eq!(err.code, "insufficient_stock", "round {round}: {err}");
        assert_eq!(
            stock::stock_at(&c, f.a, f.shelf).unwrap(),
            0,
            "round {round}"
        );
    }
    let issues: i64 = c
        .query_row(
            "SELECT count(*) FROM movements WHERE kind = 'issue'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(issues, 25);
    assert!(stock::verify(&c).unwrap().ok);
}

#[test]
fn concurrent_transfer_and_issue_never_go_negative() {
    let f = fx();
    let mut c = f.conn();
    for _ in 0..15 {
        stock::record(&mut c, &receipt(f.a, 4_000, f.shelf)).unwrap();
        let barrier = Arc::new(Barrier::new(3));
        let jobs: Vec<MoveInput> = vec![
            issue(f.a, 3_000, f.shelf),
            MoveInput::new(Kind::Transfer, f.a, 3_000)
                .from(f.shelf)
                .to(f.van),
            MoveInput::new(Kind::Adjustment, f.a, 0)
                .from(f.shelf)
                .reason("count"),
        ];
        let handles: Vec<_> = jobs
            .into_iter()
            .map(|mut m| {
                if m.kind == Kind::Adjustment {
                    m.amount = Amount::Delta(-3_000);
                }
                let data = f.data();
                let barrier = barrier.clone();
                std::thread::spawn(move || {
                    let mut own = db::open(&data).unwrap();
                    barrier.wait();
                    stock::record(&mut own, &m)
                })
            })
            .collect();
        let ok = handles
            .into_iter()
            .map(|h| h.join().unwrap())
            .filter(|r| r.is_ok())
            .count();
        assert_eq!(ok, 1);
        assert_eq!(stock::stock_at(&c, f.a, f.shelf).unwrap(), 1_000);
        stock::record(&mut c, &issue(f.a, 1_000, f.shelf)).unwrap();
    }
    assert!(stock::verify(&c).unwrap().ok);
}

#[test]
fn the_database_itself_refuses_negative_stock_and_journal_edits() {
    let mut f = fx();
    f.mv(receipt(f.a, 2_000, f.shelf)).unwrap();
    let e =
        f.c.execute("UPDATE stock SET qty = -1 WHERE article_id = ?1", [f.a])
            .unwrap_err();
    assert!(e.to_string().contains("CHECK constraint failed"), "{e}");
    let e =
        f.c.execute("UPDATE movements SET qty = 99", [])
            .unwrap_err();
    assert!(e.to_string().contains("append-only"), "{e}");
    let e = f.c.execute("DELETE FROM movements", []).unwrap_err();
    assert!(e.to_string().contains("append-only"), "{e}");
    let e = f
        .c
        .execute(
            "INSERT INTO movements (at, kind, article_id, from_location_id, qty, reason) VALUES (0, 'adjustment', ?1, ?2, 1, '  ')",
            [f.a, f.shelf],
        )
        .unwrap_err();
    assert!(e.to_string().contains("CHECK constraint failed"), "{e}");
    assert_eq!(f.count("movements"), 1);
}

#[test]
fn transfer_moves_stock_atomically() {
    let mut f = fx();
    f.mv(receipt(f.a, 10_000, f.shelf)).unwrap();
    let m = f
        .mv(MoveInput::new(Kind::Transfer, f.a, 4_000)
            .from(f.shelf)
            .to(f.van))
        .unwrap();
    assert_eq!(
        (m.from.as_deref(), m.to.as_deref(), m.qty, m.delta),
        (Some("SHELF-A"), Some("VAN"), 4.0, 0.0)
    );
    assert_eq!((f.qty(f.a, f.shelf), f.qty(f.a, f.van)), (6_000, 4_000));
    let before = f.snapshot();
    let e = f
        .mv(MoveInput::new(Kind::Transfer, f.a, 7_000)
            .from(f.shelf)
            .to(f.van))
        .unwrap_err();
    assert_eq!(e.code, "insufficient_stock");
    assert_eq!(
        f.mv(MoveInput::new(Kind::Transfer, f.a, 1_000)
            .from(f.shelf)
            .to(f.shelf))
            .unwrap_err()
            .code,
        "same_location"
    );
    assert_eq!(
        f.mv(MoveInput::new(Kind::Transfer, f.a, 1_000).from(f.shelf))
            .unwrap_err()
            .code,
        "required"
    );
    assert_eq!(f.snapshot(), before);

    f.c.execute_batch(
        "CREATE TEMP TRIGGER fail_arrival BEFORE INSERT ON main.stock WHEN NEW.location_id = 2
         BEGIN SELECT RAISE(ABORT, 'simulated failure while booking the arrival'); END;
         CREATE TEMP TRIGGER fail_arrival_upd BEFORE UPDATE ON main.stock WHEN NEW.location_id = 2 AND NEW.qty > OLD.qty
         BEGIN SELECT RAISE(ABORT, 'simulated failure while booking the arrival'); END;",
    )
    .unwrap();
    let e = f
        .mv(MoveInput::new(Kind::Transfer, f.a, 2_000)
            .from(f.shelf)
            .to(f.van))
        .unwrap_err();
    assert!(e.message.contains("simulated failure"), "{e}");
    assert_eq!(
        f.snapshot(),
        before,
        "the departure and the journal entry were rolled back"
    );
    f.c.execute_batch("DROP TRIGGER temp.fail_arrival; DROP TRIGGER temp.fail_arrival_upd;")
        .unwrap();
    f.mv(MoveInput::new(Kind::Transfer, f.a, 6_000)
        .from(f.shelf)
        .to(f.van))
        .unwrap();
    assert_eq!((f.qty(f.a, f.shelf), f.qty(f.a, f.van)), (0, 10_000));
    f.assert_journal_ok();
}

#[test]
fn adjustment_requires_a_reason() {
    let mut f = fx();
    f.mv(receipt(f.a, 10_000, f.shelf)).unwrap();
    for reason in ["", "   ", "\t"] {
        let mut m = MoveInput::new(Kind::Adjustment, f.a, 0)
            .from(f.shelf)
            .reason(reason);
        m.amount = Amount::Counted(8_000);
        assert_eq!(f.mv(m).unwrap_err().code, "reason_required");
    }
    assert_eq!(f.count("movements"), 1);
    let mut m = MoveInput::new(Kind::Adjustment, f.a, 0)
        .from(f.shelf)
        .reason("Stocktake 2026");
    m.amount = Amount::Counted(8_000);
    let r = f.mv(m.clone()).unwrap();
    assert_eq!((r.delta, r.reason.as_str()), (-2.0, "Stocktake 2026"));
    assert_eq!(f.qty(f.a, f.shelf), 8_000);
    assert_eq!(f.mv(m.clone()).unwrap_err().code, "no_change");
    m.amount = Amount::Counted(-1);
    assert_eq!(f.mv(m.clone()).unwrap_err().code, "negative");
    m.amount = Amount::Delta(-9_000);
    assert_eq!(f.mv(m.clone()).unwrap_err().code, "insufficient_stock");
    m.amount = Amount::Delta(1_500);
    assert_eq!(f.mv(m).unwrap().delta, 1.5);
    assert_eq!(f.qty(f.a, f.shelf), 9_500);

    let parsed = MoveInput::from_json(&json!({ "kind": "adjustment", "article_id": f.a, "location_id": f.shelf, "counted": "9,5" })).unwrap();
    assert_eq!(f.mv(parsed).unwrap_err().code, "reason_required");
    assert_eq!(
        MoveInput::from_json(&json!({ "kind": "adjustment", "article_id": f.a, "location_id": f.shelf, "counted": 1, "delta": 1, "reason": "x" }))
            .unwrap_err()
            .code,
        "invalid"
    );
    let e = service::run(
        &f.data(),
        "move",
        &json!({ "kind": "adjustment", "article_id": f.a, "location_id": f.shelf, "delta": -1, "reason": "" }),
    )
    .unwrap_err();
    assert_eq!(e.code, "reason_required");
    f.assert_journal_ok();
}

#[test]
fn verification_detects_a_stock_table_that_does_not_match_the_journal() {
    let mut f = fx();
    f.mv(receipt(f.a, 3_000, f.shelf)).unwrap();
    f.mv(receipt(f.b, 2_500, f.van)).unwrap();
    f.assert_journal_ok();
    f.c.execute(
        "UPDATE stock SET qty = qty + 1000 WHERE article_id = ?1",
        [f.a],
    )
    .unwrap();
    f.c.execute(
        "INSERT INTO stock (article_id, location_id, qty) VALUES (?1, ?2, 5)",
        [f.b, f.shelf],
    )
    .unwrap();
    let v = stock::verify(&f.c).unwrap();
    assert!(!v.ok);
    assert_eq!(v.differences.len(), 2, "{v:?}");
    assert!(v
        .differences
        .iter()
        .any(|d| d.article_id == f.a && d.journal == 3.0 && d.stock == 4.0));
}

#[test]
fn decimal_quantities_low_stock_and_history() {
    let mut f = fx();
    f.mv(receipt(f.b, 2_500, f.van)).unwrap();
    f.mv(issue(f.b, 750, f.van)).unwrap();
    assert_eq!(f.qty(f.b, f.van), 1_750);
    f.mv(receipt(f.a, 5_000, f.shelf)).unwrap();
    let low = catalog::list_articles(
        &f.c,
        &Filter {
            low: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(
        low.iter().map(|a| a.number.as_str()).collect::<Vec<_>>(),
        ["P-1001"]
    );
    f.mv(receipt(f.a, 5_000, f.van)).unwrap();
    assert!(catalog::list_articles(
        &f.c,
        &Filter {
            low: true,
            ..Default::default()
        }
    )
    .unwrap()
    .is_empty());
    f.mv(MoveInput::new(Kind::Transfer, f.a, 2_000)
        .from(f.van)
        .to(f.shelf))
        .unwrap();
    f.mv(issue(f.a, 1_000, f.shelf)).unwrap();
    let h = stock::history(&f.c, f.a, 100).unwrap();
    let kinds: Vec<_> = h
        .iter()
        .map(|m| (m.kind, m.delta, m.balance.unwrap()))
        .collect();
    assert_eq!(
        kinds,
        [
            (Kind::Issue, -1.0, 9.0),
            (Kind::Transfer, 0.0, 10.0),
            (Kind::Receipt, 5.0, 10.0),
            (Kind::Receipt, 5.0, 5.0)
        ]
    );
    let lines = stock::by_location(&f.c, f.a).unwrap();
    assert_eq!(
        lines
            .iter()
            .map(|l| (l.code.as_str(), l.qty))
            .collect::<Vec<_>>(),
        [("SHELF-A", 6.0), ("VAN", 3.0)]
    );
    let t = stock::totals(&f.c).unwrap();
    assert_eq!(
        t.value,
        vec![("CHF".to_string(), 3.15), ("EUR".to_string(), 7.88)]
    );
    f.assert_journal_ok();
}

#[test]
fn articles_with_movements_are_archived_not_deleted() {
    let mut f = fx();
    f.mv(receipt(f.a, 1_000, f.shelf)).unwrap();
    let e = catalog::delete_article(&mut f.c, f.a).unwrap_err();
    assert_eq!(e.code, "has_movements");
    catalog::set_archived(&f.c, f.a, true).unwrap();
    assert_eq!(
        catalog::list_articles(&f.c, &Filter::default())
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        catalog::list_articles(
            &f.c,
            &Filter {
                archived: true,
                ..Default::default()
            }
        )
        .unwrap()
        .len(),
        1
    );
    catalog::delete_article(&mut f.c, f.b).unwrap();
    assert_eq!(
        catalog::delete_location(&mut f.c, f.shelf)
            .unwrap_err()
            .code,
        "in_use"
    );
    let e =
        catalog::save_article(&mut f.c, &json!({ "number": "p-1001", "name": "dup" })).unwrap_err();
    assert_eq!(e.code, "duplicate", "numbers are unique regardless of case");
    let e = catalog::save_article(
        &mut f.c,
        &json!({ "number": "X", "name": "x", "currency": "USD" }),
    )
    .unwrap_err();
    assert_eq!(e.code, "currency");
    let e = catalog::save_article(
        &mut f.c,
        &json!({ "number": "X", "name": "x", "price": "1.005" }),
    )
    .unwrap_err();
    assert_eq!(e.code, "invalid_number");
    let e = catalog::save_article(&mut f.c, &json!({ "number": "X", "name": "" })).unwrap_err();
    assert_eq!(e.code, "required");
}

#[test]
fn scan_finds_articles_by_number_and_barcode() {
    let mut f = fx();
    let a = catalog::save_article(
        &mut f.c,
        &json!({ "number": "F-300", "name": "Oil filter", "barcode": "4006381333931" }),
    )
    .unwrap();
    assert_eq!(
        catalog::find_code(&f.c, "4006381333931")
            .unwrap()
            .unwrap()
            .id,
        a.id
    );
    assert_eq!(
        catalog::find_code(&f.c, " f-300\r").unwrap().unwrap().id,
        a.id
    );
    assert_eq!(catalog::find_code(&f.c, "P-1001").unwrap().unwrap().id, f.a);
    assert!(catalog::find_code(&f.c, "nothing").unwrap().is_none());
    let e = catalog::save_article(
        &mut f.c,
        &json!({ "number": "F-301", "name": "x", "barcode": "4006381333931" }),
    )
    .unwrap_err();
    assert_eq!(e.code, "duplicate_barcode");
}

#[test]
fn first_open_from_several_processes_creates_the_schema_once() {
    for _ in 0..10 {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().to_path_buf();
        let gate = Arc::new(Barrier::new(6));
        let handles: Vec<_> = (0..6)
            .map(|_| {
                let (data, gate) = (data.clone(), gate.clone());
                std::thread::spawn(move || {
                    gate.wait();
                    db::open(&data).map(|_| ()).map_err(|e| e.to_json())
                })
            })
            .collect();
        for h in handles {
            h.join().unwrap().unwrap();
        }
        let c = db::open(&data).unwrap();
        assert!(db::integrity(&c).unwrap().is_empty());
        let n: i64 = c
            .query_row(
                "SELECT count(*) FROM sqlite_schema WHERE type = 'table'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(n >= 5);
    }
}
