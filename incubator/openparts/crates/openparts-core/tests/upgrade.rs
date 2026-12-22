use openparts_core::{backup, catalog, db, purchasing, sheets, stock};
use std::fs;
use std::path::Path;

const V1: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/schema1.sqlite");

fn version(p: &Path) -> i32 {
    rusqlite::Connection::open(p)
        .unwrap()
        .pragma_query_value(None, "user_version", |r| r.get(0))
        .unwrap()
}

#[test]
fn a_schema_1_database_upgrades_with_a_copy_first() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    fs::create_dir_all(&data).unwrap();
    fs::copy(V1, db::path(&data)).unwrap();
    assert_eq!(version(&db::path(&data)), 1);
    let before = backup::check(Path::new(V1)).unwrap();
    assert_eq!(
        (before.articles, before.movements, before.schema),
        (3, 5, 1)
    );

    let c = db::open(&data).unwrap();
    assert_eq!(version(&db::path(&data)), db::SCHEMA);
    let copies: Vec<_> = fs::read_dir(data.join("backups"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    assert_eq!(copies.len(), 1);
    let name = copies[0].file_name().unwrap().to_string_lossy().to_string();
    assert!(
        name.starts_with("openparts-schema1-before-upgrade-") && name.ends_with(".sqlite"),
        "{name}"
    );
    assert_eq!(version(&copies[0]), 1, "the copy is the old version");
    let old = backup::check(&copies[0]).unwrap();
    assert_eq!((old.articles, old.movements), (3, 5));

    assert!(stock::verify(&c).unwrap().ok);
    let a = catalog::find_by_number(&c, "B-1002").unwrap().unwrap();
    assert_eq!(
        (a.stock, a.gtin.clone(), a.on_order, a.attachments),
        (1.0, None, 0.0, 0)
    );
    assert_eq!(a.supplier.as_deref(), Some("Moto Parts AG"));
    let sa = purchasing::supplier_articles(&c, Some(a.id), None).unwrap();
    assert_eq!(
        (sa.len(), sa[0].supplier_number.as_str(), sa[0].main),
        (1, "MP-778", true),
        "main supplier carried over"
    );
    assert_eq!(
        sheets::list(&c).unwrap().len(),
        4,
        "default label templates"
    );
    assert_eq!(
        catalog::find_code(&c, "3374650247434")
            .unwrap()
            .unwrap()
            .number,
        "L-5001",
        "old barcode still scans"
    );
    drop(c);

    db::open(&data).unwrap();
    assert_eq!(
        fs::read_dir(data.join("backups")).unwrap().count(),
        1,
        "no second copy once upgraded"
    );

    let again = tempfile::tempdir().unwrap();
    let d2 = again.path().join("data");
    fs::create_dir_all(d2.join("backups")).unwrap();
    fs::copy(V1, db::path(&d2)).unwrap();
    let c2 = rusqlite::Connection::open(db::path(&d2)).unwrap();
    let first = db::pre_upgrade_copy(&c2, &db::path(&d2), 1).unwrap();
    let marker = fs::read(&first).unwrap();
    drop(c2);
    db::open(&d2).unwrap();
    let mut names: Vec<String> = fs::read_dir(d2.join("backups"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
        .collect();
    names.sort();
    assert_eq!(
        names.len(),
        2,
        "an earlier copy is never overwritten: {names:?}"
    );
    assert_eq!(fs::read(&first).unwrap(), marker);
}

#[test]
fn restoring_a_schema_1_backup_upgrades_it() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    let c = db::open(&data).unwrap();
    catalog::save_location(&c, &serde_json::json!({ "code": "X" })).unwrap();
    drop(c);
    let r = backup::restore(&data, Path::new(V1)).unwrap();
    assert_eq!((r.articles, r.movements), (3, 5));
    assert_eq!(version(&db::path(&data)), db::SCHEMA);
    let c = db::open(&data).unwrap();
    assert!(stock::verify(&c).unwrap().ok);
    assert_eq!(sheets::list(&c).unwrap().len(), 4);
}

#[test]
fn files_of_a_newer_schema_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    drop(db::open(&data).unwrap());
    rusqlite::Connection::open(db::path(&data))
        .unwrap()
        .pragma_update(None, "user_version", db::SCHEMA + 1)
        .unwrap();
    assert_eq!(db::open(&data).unwrap_err().code, "newer_schema");
}

#[test]
fn a_schema_2_database_of_the_previous_version_upgrades() {
    let v2 = Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/schema2.sqlite"
    ));
    let rows = |c: &rusqlite::Connection| -> Vec<String> {
        [
            "articles",
            "locations",
            "suppliers",
            "supplier_articles",
            "purchase_orders",
            "order_lines",
            "order_events",
            "stock",
            "attachments",
            "label_templates",
        ]
        .iter()
        .map(|t| {
            let mut st = c.prepare(&format!("SELECT * FROM {t}")).unwrap();
            let n = st.column_count();
            let r: Vec<String> = st
                .query_map([], |r| {
                    Ok((0..n)
                        .map(|i| format!("{:?}|", r.get_ref(i).unwrap()))
                        .collect())
                })
                .unwrap()
                .map(|r| r.unwrap())
                .collect();
            format!("{t}: {r:?}")
        })
        .collect()
    };
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    fs::create_dir_all(&data).unwrap();
    fs::copy(v2, db::path(&data)).unwrap();
    assert_eq!(version(&db::path(&data)), 2);
    let before = rows(&rusqlite::Connection::open(db::path(&data)).unwrap());
    let c = db::open(&data).unwrap();
    assert_eq!(version(&db::path(&data)), 3);
    assert_eq!(rows(&c), before);
    let v = stock::verify(&c).unwrap();
    assert!(v.ok && v.movements == 4, "{v:?}");
    let copy = fs::read_dir(data.join("backups"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    assert_eq!(version(&copy), 2);
    drop(c);

    let run =
        |cmd: &str, v: serde_json::Value| openparts_core::service::run(&data, cmd, &v).unwrap();
    let l = run("save_pick_list", serde_json::json!({ "name": "After" }));
    run(
        "add_pick_line",
        serde_json::json!({ "list_id": l["id"], "article_id": 1, "qty": 2 }),
    );
    let t = run(
        "new_stocktake",
        serde_json::json!({ "category": "Ignition" }),
    );
    assert_eq!(t["lines"].as_array().unwrap().len(), 2);

    let other = dir.path().join("other");
    backup::restore(&other, &copy).unwrap();
    assert_eq!(version(&db::path(&other)), 3, "an old backup is upgraded");
    assert_eq!(rows(&db::open(&other).unwrap()), before);
}
