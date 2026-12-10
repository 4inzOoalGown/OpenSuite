mod common;

use common::*;
use openparts_core::purchasing::{self, allowed, Action, ReceiveLine, Status};
use openparts_core::{catalog, service, stock};
use serde_json::json;

fn supplier(f: &Fx, name: &str) -> i64 {
    catalog::save_supplier(
        &f.c,
        &json!({ "name": name, "customer_number": "K-4711", "contact": "Anna Muster" }),
    )
    .unwrap()
}

fn order_with_lines(f: &mut Fx, sup: i64) -> (i64, i64, i64) {
    let o = purchasing::save_order(&mut f.c, &json!({ "supplier_id": sup, "currency": "CHF" }))
        .unwrap();
    let l1 = purchasing::save_line(
        &mut f.c,
        &json!({ "order_id": o.id, "article_id": f.a, "qty": 10, "unit_price": "0.30" }),
    )
    .unwrap();
    let l2 = purchasing::save_line(
        &mut f.c,
        &json!({ "order_id": o.id, "article_id": f.b, "qty": "2.5" }),
    )
    .unwrap();
    (o.id, l1.id, l2.id)
}

#[test]
fn suppliers_with_customer_number_and_dated_prices_per_article() {
    let mut f = fx();
    let s1 = supplier(&f, "Bossard");
    let s2 = catalog::save_supplier(&f.c, &json!({ "name": "Würth" })).unwrap();
    let list = catalog::list_suppliers(&f.c).unwrap();
    assert_eq!(list[0].customer_number, "K-4711");
    let e = purchasing::save_supplier_article(
        &mut f.c,
        &json!({ "article_id": f.a, "supplier_id": s1, "price": "0.29", "currency": "CHF" }),
    )
    .unwrap_err();
    assert_eq!(e.code, "price_date_required");
    let e = purchasing::save_supplier_article(&mut f.c, &json!({ "article_id": f.a, "supplier_id": s1, "price": "0.29", "price_date": "2026-02-30" })).unwrap_err();
    assert_eq!(e.code, "invalid_date");
    let e = purchasing::save_supplier_article(&mut f.c, &json!({ "article_id": f.a, "supplier_id": s1, "price": "0.29", "currency": "USD", "price_date": "2026-12-01" })).unwrap_err();
    assert_eq!(e.code, "currency");
    let x = purchasing::save_supplier_article(&mut f.c, &json!({ "article_id": f.a, "supplier_id": s1, "supplier_number": "BN-123", "price": "0.29", "currency": "CHF", "price_date": "2026-12-01" })).unwrap();
    assert_eq!(
        (x.price, x.price_date.as_deref(), x.main),
        (Some(0.29), Some("2026-12-01"), false)
    );
    purchasing::save_supplier_article(&mut f.c, &json!({ "article_id": f.a, "supplier_id": s2, "supplier_number": "W-9", "price": "0.31", "currency": "EUR", "price_date": "2026-11-15" })).unwrap();
    let e = purchasing::save_supplier_article(
        &mut f.c,
        &json!({ "article_id": f.a, "supplier_id": s2 }),
    )
    .unwrap_err();
    assert_eq!(e.code, "duplicate_supplier_article");
    let all = purchasing::supplier_articles(&f.c, Some(f.a), None).unwrap();
    assert_eq!(all.len(), 2);
    assert_eq!(all[1].currency, "EUR");
    catalog::save_article(&mut f.c, &json!({ "id": f.a, "number": "P-1001", "name": "Hex bolt M8x40", "supplier_id": s1, "supplier_number": "BN-124" })).unwrap();
    let main = purchasing::supplier_articles(&f.c, Some(f.a), Some(s1)).unwrap();
    assert!(main[0].main);
    assert_eq!(main[0].supplier_number, "BN-124");
    assert_eq!(
        main[0].price,
        Some(0.29),
        "saving the article keeps the dated price"
    );
    assert_eq!(
        purchasing::delete_supplier_article(&f.c, main[0].id)
            .unwrap_err()
            .code,
        "main_supplier"
    );
    assert_eq!(
        catalog::delete_supplier(&f.c, s1).unwrap_err().code,
        "in_use"
    );
    purchasing::delete_supplier_article(&f.c, all[1].id).unwrap();
    catalog::delete_supplier(&f.c, s2).unwrap();
}

#[test]
fn order_state_machine() {
    for (s, ok) in [
        (Status::Draft, [true, true, false, true]),
        (Status::Ordered, [false, false, true, true]),
        (Status::Partial, [false, false, true, true]),
        (Status::Received, [false, false, false, false]),
        (Status::Cancelled, [false, false, false, false]),
    ] {
        for (a, want) in [Action::Edit, Action::Order, Action::Receive, Action::Cancel]
            .into_iter()
            .zip(ok)
        {
            assert_eq!(allowed(s, a), want, "{s:?} {a:?}");
        }
    }
    let mut f = fx();
    let sup = supplier(&f, "Bossard");
    let empty = purchasing::save_order(&mut f.c, &json!({ "supplier_id": sup })).unwrap();
    assert_eq!(empty.status, Status::Draft);
    assert!(
        empty.number.starts_with("PO-") && empty.number.ends_with("-0001"),
        "{}",
        empty.number
    );
    assert_eq!(
        purchasing::set_status(&mut f.c, empty.id, "ordered", "")
            .unwrap_err()
            .code,
        "order_empty"
    );
    let (id, l1, _) = order_with_lines(&mut f, sup);
    let o = purchasing::get_order(&f.c, id).unwrap();
    assert!(o.number.ends_with("-0002"));
    assert_eq!((o.lines, o.total, o.unpriced), (2, 3.0, 1));
    let e = purchasing::receive(
        &mut f.c,
        id,
        &[ReceiveLine {
            line_id: l1,
            qty: 1000,
            location_id: f.shelf,
        }],
        false,
        "",
        "",
    )
    .unwrap_err();
    assert_eq!(
        (e.code, e.params["status"].as_str()),
        ("order_state", Some("draft"))
    );
    assert_eq!(
        catalog::get_article(&f.c, f.a).unwrap().on_order,
        0.0,
        "drafts are not on order"
    );
    purchasing::set_status(&mut f.c, id, "ordered", "sent by e-mail").unwrap();
    assert_eq!(catalog::get_article(&f.c, f.a).unwrap().on_order, 10.0);
    assert_eq!(catalog::get_article(&f.c, f.b).unwrap().on_order, 2.5);
    let e = purchasing::save_line(
        &mut f.c,
        &json!({ "order_id": id, "article_id": f.a, "qty": 1 }),
    )
    .unwrap_err();
    assert_eq!(e.code, "order_state");
    assert_eq!(
        purchasing::delete_line(&mut f.c, l1).unwrap_err().code,
        "order_state"
    );
    assert_eq!(
        purchasing::set_status(&mut f.c, id, "ordered", "")
            .unwrap_err()
            .code,
        "order_state"
    );
    assert_eq!(
        purchasing::set_status(&mut f.c, id, "received", "")
            .unwrap_err()
            .code,
        "invalid"
    );
    let r = purchasing::receive(
        &mut f.c,
        id,
        &[ReceiveLine {
            line_id: l1,
            qty: 4000,
            location_id: f.shelf,
        }],
        false,
        "LS 88",
        "",
    )
    .unwrap();
    assert_eq!(r.order.status, Status::Partial);
    assert_eq!(f.qty(f.a, f.shelf), 4000);
    assert_eq!(catalog::get_article(&f.c, f.a).unwrap().on_order, 6.0);
    let m = stock::get_movement(&f.c, r.movements[0]).unwrap();
    assert_eq!(
        (m.reference.as_str(), m.unit_price, m.currency.as_deref()),
        (
            format!("{} / LS 88", o.number).as_str(),
            Some(0.3),
            Some("CHF")
        )
    );
    let c = purchasing::set_status(&mut f.c, id, "cancelled", "rest not deliverable").unwrap();
    assert_eq!(c.status, Status::Cancelled);
    assert!(c.closed_at.is_some());
    assert_eq!(catalog::get_article(&f.c, f.a).unwrap().on_order, 0.0);
    let d = purchasing::detail(&f.c, id).unwrap();
    assert_eq!(d.lines.len(), 2, "cancelled orders keep their lines");
    assert_eq!(d.lines[0].received, 4.0);
    assert_eq!(d.receipts.len(), 1);
    let kinds: Vec<&str> = d.events.iter().map(|e| e.kind.as_str()).collect();
    assert_eq!(kinds, ["created", "ordered", "received", "cancelled"]);
    assert_eq!(d.events[3].note, "rest not deliverable");
    assert!(
        f.c.execute("DELETE FROM order_events", []).is_err(),
        "history is append-only"
    );
    assert_eq!(
        purchasing::set_status(&mut f.c, id, "cancelled", "")
            .unwrap_err()
            .code,
        "order_state"
    );
    let e = purchasing::receive(
        &mut f.c,
        id,
        &[ReceiveLine {
            line_id: l1,
            qty: 1,
            location_id: f.shelf,
        }],
        false,
        "",
        "",
    )
    .unwrap_err();
    assert_eq!(e.code, "order_state");
    assert_eq!(
        catalog::delete_supplier(&f.c, sup).unwrap_err().code,
        "supplier_has_orders"
    );
    let e = catalog::delete_article(&mut f.c, f.b).unwrap_err();
    assert_eq!(e.code, "article_in_use");
    f.assert_journal_ok();
}

#[test]
fn full_receipt_closes_the_order() {
    let mut f = fx();
    let sup = supplier(&f, "Bossard");
    let (id, l1, l2) = order_with_lines(&mut f, sup);
    purchasing::set_status(&mut f.c, id, "ordered", "").unwrap();
    let r = purchasing::receive(
        &mut f.c,
        id,
        &[
            ReceiveLine {
                line_id: l1,
                qty: 10_000,
                location_id: f.shelf,
            },
            ReceiveLine {
                line_id: l2,
                qty: 2_500,
                location_id: f.van,
            },
        ],
        false,
        "",
        "",
    )
    .unwrap();
    assert_eq!(r.order.status, Status::Received);
    assert_eq!(r.movements.len(), 2);
    assert_eq!((f.qty(f.a, f.shelf), f.qty(f.b, f.van)), (10_000, 2_500));
    assert_eq!(
        purchasing::list_orders(
            &f.c,
            &purchasing::OrderFilter {
                open: true,
                ..Default::default()
            }
        )
        .unwrap()
        .len(),
        0
    );
    assert_eq!(
        purchasing::set_status(&mut f.c, id, "cancelled", "")
            .unwrap_err()
            .code,
        "order_state"
    );
    f.assert_journal_ok();
}

#[test]
fn over_receiving_needs_confirmation() {
    let mut f = fx();
    let sup = supplier(&f, "Bossard");
    let (id, l1, _) = order_with_lines(&mut f, sup);
    purchasing::set_status(&mut f.c, id, "ordered", "").unwrap();
    let before = f.snapshot();
    let e = purchasing::receive(
        &mut f.c,
        id,
        &[ReceiveLine {
            line_id: l1,
            qty: 12_000,
            location_id: f.shelf,
        }],
        false,
        "",
        "",
    )
    .unwrap_err();
    assert_eq!(e.code, "over_receive");
    assert_eq!(
        (
            e.params["ordered"].as_f64(),
            e.params["received"].as_f64(),
            e.params["requested"].as_f64()
        ),
        (Some(10.0), Some(0.0), Some(12.0))
    );
    assert_eq!(f.snapshot(), before, "nothing written");
    assert_eq!(purchasing::lines(&f.c, id).unwrap()[0].received, 0.0);
    let r = purchasing::receive(
        &mut f.c,
        id,
        &[ReceiveLine {
            line_id: l1,
            qty: 12_000,
            location_id: f.shelf,
        }],
        true,
        "",
        "",
    )
    .unwrap();
    assert_eq!(r.over, ["P-1001"]);
    assert_eq!(r.order.status, Status::Partial, "line 2 is still open");
    let l = &purchasing::lines(&f.c, id).unwrap()[0];
    assert_eq!((l.received, l.open), (12.0, 0.0));
    let ev = purchasing::detail(&f.c, id).unwrap().events;
    assert_eq!(
        (
            ev.last().unwrap().kind.as_str(),
            ev.last().unwrap().note.as_str()
        ),
        ("over_confirmed", "P-1001")
    );
    assert_eq!(f.qty(f.a, f.shelf), 12_000);
    let v = service::run(
        &f.data(),
        "receive_order",
        &json!({ "order_id": id, "lines": [{ "line_id": l1, "qty": 1, "location_id": f.shelf }] }),
    )
    .unwrap_err();
    assert_eq!(v.code, "over_receive");
    f.assert_journal_ok();
}

#[test]
fn receiving_is_one_transaction_and_rolls_back() {
    let mut f = fx();
    let sup = supplier(&f, "Bossard");
    let (id, l1, l2) = order_with_lines(&mut f, sup);
    purchasing::set_status(&mut f.c, id, "ordered", "").unwrap();
    let before = f.snapshot();
    let e = purchasing::receive(
        &mut f.c,
        id,
        &[
            ReceiveLine {
                line_id: l1,
                qty: 5_000,
                location_id: f.shelf,
            },
            ReceiveLine {
                line_id: l2,
                qty: 1_000,
                location_id: 9999,
            },
        ],
        false,
        "",
        "",
    )
    .unwrap_err();
    assert_eq!(e.code, "not_found");
    assert_eq!(f.snapshot(), before, "first line rolled back");
    assert_eq!(
        purchasing::get_order(&f.c, id).unwrap().status,
        Status::Ordered
    );
    f.c.execute_batch(
        "CREATE TEMP TRIGGER fail_line AFTER UPDATE ON order_lines WHEN NEW.id = 2 BEGIN SELECT RAISE(ABORT, 'simulated failure'); END;",
    )
    .unwrap();
    assert_eq!(l2, 2);
    let e = purchasing::receive(
        &mut f.c,
        id,
        &[
            ReceiveLine {
                line_id: l1,
                qty: 5_000,
                location_id: f.shelf,
            },
            ReceiveLine {
                line_id: l2,
                qty: 1_000,
                location_id: f.van,
            },
        ],
        false,
        "",
        "",
    )
    .unwrap_err();
    assert_eq!(e.code, "db");
    assert_eq!(
        f.snapshot(),
        before,
        "receipt movement and stock rolled back with the failing update"
    );
    assert_eq!(purchasing::lines(&f.c, id).unwrap()[0].received, 0.0);
    assert_eq!(purchasing::detail(&f.c, id).unwrap().events.len(), 2);
    f.c.execute_batch("DROP TRIGGER fail_line").unwrap();
    let other = purchasing::save_order(&mut f.c, &json!({ "supplier_id": sup })).unwrap();
    let e = purchasing::receive(
        &mut f.c,
        id,
        &[ReceiveLine {
            line_id: 99,
            qty: 1,
            location_id: f.shelf,
        }],
        false,
        "",
        "",
    )
    .unwrap_err();
    assert_eq!(e.code, "line_not_in_order");
    assert_eq!(
        purchasing::receive(&mut f.c, id, &[], false, "", "")
            .unwrap_err()
            .code,
        "nothing_to_receive"
    );
    assert_eq!(other.status, Status::Draft);
    f.c.execute("UPDATE order_lines SET received = 1 WHERE id = ?1", [l1])
        .unwrap();
    let v = stock::verify(&f.c).unwrap();
    assert!(
        !v.ok && v.order_differences == 1,
        "verify finds received quantities that no receipt explains"
    );
}
