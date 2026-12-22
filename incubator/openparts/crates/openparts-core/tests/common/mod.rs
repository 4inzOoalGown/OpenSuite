#![allow(dead_code)]

use openparts_core::stock::{self, Kind, MoveInput};
use openparts_core::{catalog, db, Result};
use rusqlite::Connection;
use serde_json::json;
use std::path::PathBuf;
use tempfile::TempDir;

pub struct Fx {
    pub dir: TempDir,
    pub c: Connection,
    pub a: i64,
    pub b: i64,
    pub shelf: i64,
    pub van: i64,
}

impl Fx {
    pub fn data(&self) -> PathBuf {
        self.dir.path().join("data")
    }
    pub fn conn(&self) -> Connection {
        db::open(&self.data()).unwrap()
    }
    pub fn qty(&self, article: i64, loc: i64) -> i64 {
        stock::stock_at(&self.c, article, loc).unwrap()
    }
    pub fn count(&self, table: &str) -> i64 {
        self.c
            .query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))
            .unwrap()
    }
    pub fn mv(&mut self, m: MoveInput) -> Result<stock::Movement> {
        stock::record(&mut self.c, &m)
    }
    pub fn snapshot(&self) -> String {
        let mut out = String::new();
        for t in ["articles", "locations", "suppliers", "movements", "stock"] {
            let mut st = self
                .c
                .prepare(&format!("SELECT * FROM {t} ORDER BY 1, 2"))
                .unwrap();
            let n = st.column_count();
            let rows = st
                .query_map([], |r| {
                    Ok((0..n)
                        .map(|i| format!("{:?}", r.get_ref(i).unwrap()))
                        .collect::<Vec<_>>()
                        .join("|"))
                })
                .unwrap()
                .collect::<rusqlite::Result<Vec<_>>>()
                .unwrap();
            out += &format!("{t}:{}\n", rows.join("\n"));
        }
        out
    }
    pub fn assert_journal_ok(&self) {
        let v = stock::verify(&self.c).unwrap();
        assert!(v.ok, "{v:?}");
    }
}

pub fn fx() -> Fx {
    let dir = tempfile::tempdir().unwrap();
    let mut c = db::open(&dir.path().join("data")).unwrap();
    let shelf =
        catalog::save_location(&c, &json!({ "code": "SHELF-A", "name": "Shelf A" })).unwrap();
    let van = catalog::save_location(&c, &json!({ "code": "VAN", "name": "Service van" })).unwrap();
    let a = catalog::save_article(&mut c, &json!({ "number": "P-1001", "name": "Hex bolt M8x40", "unit": "pcs", "min_stock": 10, "price": "0.35", "location_id": shelf }))
        .unwrap()
        .id;
    let b = catalog::save_article(&mut c, &json!({ "number": "C-2001", "name": "Brake cable", "unit": "m", "price": 4.5, "currency": "EUR" }))
        .unwrap()
        .id;
    Fx {
        dir,
        c,
        a,
        b,
        shelf,
        van,
    }
}

pub fn receipt(article: i64, q: i64, to: i64) -> MoveInput {
    MoveInput::new(Kind::Receipt, article, q).to(to)
}

pub fn issue(article: i64, q: i64, from: i64) -> MoveInput {
    MoveInput::new(Kind::Issue, article, q).from(from)
}
