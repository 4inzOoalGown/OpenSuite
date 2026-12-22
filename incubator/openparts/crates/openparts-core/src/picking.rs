use crate::catalog::{get_article, text};
use crate::csvio::{guard, num, write_new};
use crate::purchasing::{self, need_id, next_number, Order};
use crate::qty::{self, QTY_SCALE};
use crate::reports::Writer;
use crate::stock::{self, Kind, MoveInput, Movement};
use crate::{fmt_date, fmt_qty, now_ms, stamp, Error, Result};
use rusqlite::{params, Connection, OptionalExtension, Row, TransactionBehavior};
use serde::Serialize;
use serde_json::Value;
use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::path::PathBuf;

pub const MAX_LINES: i64 = 1000;

pub struct Output {
    pub pdf: bool,
    pub dir: PathBuf,
    pub lang: String,
    pub delimiter: u8,
    pub offset_min: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct List {
    pub id: i64,
    pub number: String,
    pub name: String,
    pub reference: String,
    pub notes: String,
    pub status: String,
    pub created_at: i64,
    pub updated_at: i64,
    pub closed_at: Option<i64>,
    pub lines: i64,
    pub open_lines: i64,
    pub taken_lines: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Line {
    pub id: i64,
    pub article_id: i64,
    pub number: String,
    pub name: String,
    pub unit: String,
    pub location: String,
    pub bin: String,
    pub supplier: Option<String>,
    pub qty: f64,
    pub taken: f64,
    pub returned: f64,
    pub open: f64,
    pub stock: f64,
    pub reserved: f64,
    pub missing: f64,
    pub to_order: f64,
    #[serde(skip)]
    pub supplier_id: Option<i64>,
    #[serde(skip)]
    pub open_milli: i64,
    #[serde(skip)]
    pub order_milli: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Place {
    pub line_id: i64,
    pub article_id: i64,
    pub number: String,
    pub name: String,
    pub unit: String,
    pub location_id: i64,
    pub location: String,
    pub bin: String,
    pub qty: f64,
    pub stock: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Detail {
    pub list: List,
    pub lines: Vec<Line>,
    pub places: Vec<Place>,
    pub returns: Vec<Place>,
    pub movements: Vec<Movement>,
}

const SELECT: &str = "SELECT p.id, p.number, p.name, p.reference, p.notes, p.status, p.created_at, p.updated_at, p.closed_at,
  (SELECT count(*) FROM pick_lines l WHERE l.list_id = p.id),
  (SELECT count(*) FROM pick_lines l WHERE l.list_id = p.id AND l.taken < l.qty),
  (SELECT count(*) FROM pick_lines l WHERE l.list_id = p.id AND l.taken > 0)
  FROM pick_lists p";

fn row(r: &Row) -> rusqlite::Result<List> {
    Ok(List {
        id: r.get(0)?,
        number: r.get(1)?,
        name: r.get(2)?,
        reference: r.get(3)?,
        notes: r.get(4)?,
        status: r.get(5)?,
        created_at: r.get(6)?,
        updated_at: r.get(7)?,
        closed_at: r.get(8)?,
        lines: r.get(9)?,
        open_lines: r.get(10)?,
        taken_lines: r.get(11)?,
    })
}

pub fn list(c: &Connection) -> Result<Vec<List>> {
    let mut st = c.prepare(&format!(
        "{SELECT} ORDER BY p.status IN ('done', 'closed'), p.id DESC LIMIT 5000"
    ))?;
    let rows = st.query_map([], row)?.collect::<rusqlite::Result<_>>()?;
    Ok(rows)
}

pub fn get(c: &Connection, id: i64) -> Result<List> {
    c.query_row(&format!("{SELECT} WHERE p.id = ?1"), [id], row)
        .optional()?
        .ok_or_else(|| Error::not_found("pick_list", id))
}

pub fn natural(a: &str, b: &str) -> Ordering {
    let (a, b) = (a.to_lowercase(), b.to_lowercase());
    let (mut x, mut y) = (a.as_str(), b.as_str());
    let digits = |s: &str| s.bytes().take_while(u8::is_ascii_digit).count();
    loop {
        let (Some(p), Some(q)) = (x.chars().next(), y.chars().next()) else {
            return x.len().cmp(&y.len());
        };
        if p.is_ascii_digit() && q.is_ascii_digit() {
            let (n, m) = (digits(x), digits(y));
            let (u, v) = (
                x[..n].trim_start_matches('0'),
                y[..m].trim_start_matches('0'),
            );
            let o = u.len().cmp(&v.len()).then_with(|| u.cmp(v));
            if o != Ordering::Equal {
                return o;
            }
            (x, y) = (&x[n..], &y[m..]);
        } else {
            if p != q {
                return p.cmp(&q);
            }
            (x, y) = (&x[p.len_utf8()..], &y[q.len_utf8()..]);
        }
    }
}

pub fn walk(a: (&str, &str, &str), b: (&str, &str, &str)) -> Ordering {
    a.0.is_empty()
        .cmp(&b.0.is_empty())
        .then_with(|| natural(a.0, b.0))
        .then_with(|| natural(a.1, b.1))
        .then_with(|| natural(a.2, b.2))
}

fn f(v: i64) -> f64 {
    qty::to_f64(v, QTY_SCALE)
}

fn lines(c: &Connection, l: &List) -> Result<Vec<Line>> {
    let active = matches!(l.status.as_str(), "open" | "partial");
    let mut st = c.prepare(
        "SELECT l.id, l.article_id, a.number, a.name, a.unit, COALESCE(lo.code, ''), a.bin, a.supplier_id, s.name, l.qty, l.taken, l.returned,
           (SELECT COALESCE(SUM(qty), 0) FROM stock WHERE article_id = a.id),
           (SELECT COALESCE(SUM(x.qty - x.taken), 0) FROM pick_lines x JOIN pick_lists p ON p.id = x.list_id
              WHERE x.article_id = a.id AND x.list_id <> l.list_id AND p.status IN ('open', 'partial')),
           (SELECT COALESCE(SUM(MAX(ol.qty - ol.received, 0)), 0) FROM order_lines ol JOIN purchase_orders po ON po.id = ol.order_id
              WHERE ol.article_id = a.id AND po.status IN ('draft', 'ordered', 'partial'))
         FROM pick_lines l JOIN articles a ON a.id = l.article_id
         LEFT JOIN locations lo ON lo.id = a.location_id LEFT JOIN suppliers s ON s.id = a.supplier_id
         WHERE l.list_id = ?1",
    )?;
    let mut rows = st
        .query_map([l.id], |r| {
            let (want, taken): (i64, i64) = (r.get(9)?, r.get(10)?);
            let (stock, reserved, ordered): (i64, i64, i64) = (r.get(12)?, r.get(13)?, r.get(14)?);
            let open = if active { want - taken } else { 0 };
            let missing = (open - (stock - reserved).max(0)).max(0);
            let order = (open + reserved - stock - ordered).clamp(0, missing);
            Ok(Line {
                id: r.get(0)?,
                article_id: r.get(1)?,
                number: r.get(2)?,
                name: r.get(3)?,
                unit: r.get(4)?,
                location: r.get(5)?,
                bin: r.get(6)?,
                supplier_id: r.get(7)?,
                supplier: r.get(8)?,
                qty: f(want),
                taken: f(taken),
                returned: f(r.get(11)?),
                open: f(open),
                stock: f(stock),
                reserved: f(reserved),
                missing: f(missing),
                to_order: f(order),
                open_milli: open,
                order_milli: order,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    rows.sort_by(|a, b| {
        walk(
            (&a.location, &a.bin, &a.number),
            (&b.location, &b.bin, &b.number),
        )
    });
    Ok(rows)
}

fn spread(
    c: &Connection,
    lines: &[Line],
    sql: &str,
    by_article: bool,
    rest: impl Fn(&Line) -> Result<i64>,
) -> Result<Vec<Place>> {
    let mut st = c.prepare(sql)?;
    let mut out = Vec::new();
    for l in lines {
        let mut left = rest(l)?;
        if left <= 0 {
            continue;
        }
        let at = st
            .query_map([if by_article { l.article_id } else { l.id }], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for (location_id, code, have) in at {
            let q = left.min(have);
            if q <= 0 {
                continue;
            }
            left -= q;
            out.push(Place {
                line_id: l.id,
                article_id: l.article_id,
                number: l.number.clone(),
                name: l.name.clone(),
                unit: l.unit.clone(),
                location_id,
                bin: if code == l.location {
                    l.bin.clone()
                } else {
                    String::new()
                },
                location: code,
                qty: f(q),
                stock: f(have),
            });
        }
    }
    out.sort_by(|a, b| {
        walk(
            (&a.location, &a.bin, &a.number),
            (&b.location, &b.bin, &b.number),
        )
    });
    Ok(out)
}

pub fn detail(c: &Connection, id: i64) -> Result<Detail> {
    let list = get(c, id)?;
    let lines = lines(c, &list)?;
    let places = spread(
        c,
        &lines,
        "SELECT s.location_id, l.code, s.qty FROM stock s JOIN locations l ON l.id = s.location_id JOIN articles a ON a.id = s.article_id
         WHERE s.article_id = ?1 AND s.qty > 0 ORDER BY a.location_id IS s.location_id DESC, s.qty DESC, l.code",
        true,
        |l| Ok(l.open_milli),
    )?;
    let returns = spread(
        c,
        &lines,
        "SELECT x.loc, l.code, SUM(x.d) AS n FROM (
           SELECT from_location_id AS loc, qty AS d FROM movements WHERE pick_line_id = ?1 AND kind = 'issue'
           UNION ALL SELECT to_location_id, -qty FROM movements WHERE pick_line_id = ?1 AND kind = 'receipt') x
         JOIN locations l ON l.id = x.loc GROUP BY x.loc HAVING n > 0 ORDER BY n DESC, l.code",
        false,
        |l| {
            Ok(c.query_row(
                "SELECT taken - returned FROM pick_lines WHERE id = ?1",
                [l.id],
                |r| r.get(0),
            )?)
        },
    )?;
    let ids: Vec<i64> = c
        .prepare("SELECT m.id FROM movements m JOIN pick_lines l ON l.id = m.pick_line_id WHERE l.list_id = ?1 ORDER BY m.id DESC")?
        .query_map([id], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let movements = ids
        .into_iter()
        .map(|m| stock::get_movement(c, m))
        .collect::<Result<_>>()?;
    Ok(Detail {
        list,
        lines,
        places,
        returns,
        movements,
    })
}

fn name(v: &Value) -> Result<String> {
    let n = text(v, "name", 200)?;
    if n.is_empty() {
        return Err(Error::required("name"));
    }
    Ok(n)
}

fn insert(tx: &Connection, name: &str, reference: &str, notes: &str) -> Result<i64> {
    tx.execute(
        "INSERT INTO pick_lists (number, name, reference, notes, status, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, 'open', ?5, ?5)",
        params![next_number(tx, "pick_lists", "PL")?, name, reference, notes, now_ms()],
    )?;
    Ok(tx.last_insert_rowid())
}

pub fn save(c: &mut Connection, v: &Value) -> Result<List> {
    let n = name(v)?;
    let reference = text(v, "reference", 200)?;
    let notes = text(v, "notes", 4000)?;
    let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let id = match purchasing::id_of(v, "id")? {
        Some(id) => {
            get(&tx, id)?;
            tx.execute(
                "UPDATE pick_lists SET name = ?1, reference = ?2, notes = ?3, updated_at = ?4 WHERE id = ?5",
                params![n, reference, notes, now_ms(), id],
            )?;
            id
        }
        None => insert(&tx, &n, &reference, &notes)?,
    };
    let l = get(&tx, id)?;
    tx.commit()?;
    Ok(l)
}

fn editable(c: &Connection, id: i64) -> Result<List> {
    let l = get(c, id)?;
    if matches!(l.status.as_str(), "open" | "partial") {
        return Ok(l);
    }
    Err(Error::new(
        "pick_state",
        format!(
            "pick list {} is {} and cannot be changed",
            l.number, l.status
        ),
    )
    .with("number", l.number)
    .with("status", l.status))
}

fn refresh(tx: &Connection, id: i64) -> Result<()> {
    let l = get(tx, id)?;
    let now = now_ms();
    let status = if l.status == "closed" {
        "closed"
    } else if l.lines > 0 && l.open_lines == 0 {
        "done"
    } else if l.taken_lines > 0 {
        "partial"
    } else {
        "open"
    };
    let closed = match status {
        "done" | "closed" => Some(l.closed_at.unwrap_or(now)),
        _ => None,
    };
    tx.execute(
        "UPDATE pick_lists SET status = ?1, closed_at = ?2, updated_at = ?3 WHERE id = ?4",
        params![status, closed, now, id],
    )?;
    Ok(())
}

fn quantity(v: &Value) -> Result<i64> {
    let q = qty::from_value(v.get("qty").unwrap_or(&Value::Null), "qty", QTY_SCALE)?
        .ok_or_else(|| Error::required("qty"))?;
    if q <= 0 {
        return Err(
            Error::new("not_positive", "the quantity must be greater than zero")
                .with("field", "qty"),
        );
    }
    Ok(q)
}

pub fn add_line(c: &mut Connection, v: &Value) -> Result<Detail> {
    let list = need_id(v, "list_id")?;
    let article = need_id(v, "article_id")?;
    let q = quantity(v)?;
    let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let l = editable(&tx, list)?;
    let a = get_article(&tx, article)?;
    if a.archived {
        return Err(Error::new(
            "pick_archived",
            format!("{} is archived and cannot be put on a pick list", a.number),
        )
        .with("number", a.number)
        .with("field", "article_id"));
    }
    if l.lines >= MAX_LINES {
        return Err(Error::new(
            "too_many_lines",
            format!("a pick list has at most {MAX_LINES} lines"),
        )
        .with("max", MAX_LINES));
    }
    let had: i64 = tx
        .query_row(
            "SELECT qty FROM pick_lines WHERE list_id = ?1 AND article_id = ?2",
            [list, article],
            |r| r.get(0),
        )
        .optional()?
        .unwrap_or(0);
    qty::from_value(
        &Value::String(qty::fmt(had.saturating_add(q), QTY_SCALE)),
        "qty",
        QTY_SCALE,
    )?;
    tx.execute(
        "INSERT INTO pick_lines (list_id, article_id, qty) VALUES (?1, ?2, ?3)
         ON CONFLICT (list_id, article_id) DO UPDATE SET qty = qty + excluded.qty",
        params![list, article, q],
    )?;
    refresh(&tx, list)?;
    tx.commit()?;
    detail(c, list)
}

fn line_of(c: &Connection, id: i64) -> Result<(i64, i64, i64, i64)> {
    c.query_row(
        "SELECT list_id, qty, taken, returned FROM pick_lines WHERE id = ?1",
        [id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
    )
    .optional()?
    .ok_or_else(|| Error::not_found("pick_line", id))
}

pub fn set_line(c: &mut Connection, v: &Value) -> Result<Detail> {
    let id = need_id(v, "id")?;
    let q = quantity(v)?;
    let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let (list, _, taken, _) = line_of(&tx, id)?;
    editable(&tx, list)?;
    if q < taken {
        return Err(below_taken(taken));
    }
    tx.execute(
        "UPDATE pick_lines SET qty = ?1 WHERE id = ?2",
        params![q, id],
    )?;
    refresh(&tx, list)?;
    tx.commit()?;
    detail(c, list)
}

fn below_taken(taken: i64) -> Error {
    Error::new(
        "pick_below_taken",
        format!("{} already taken out", qty::fmt(taken, QTY_SCALE)),
    )
    .with("field", "qty")
    .with("taken", f(taken))
}

pub fn delete_line(c: &mut Connection, id: i64) -> Result<Detail> {
    let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let (list, _, taken, _) = line_of(&tx, id)?;
    editable(&tx, list)?;
    if taken > 0 {
        return Err(below_taken(taken));
    }
    tx.execute("DELETE FROM pick_lines WHERE id = ?1", [id])?;
    refresh(&tx, list)?;
    tx.commit()?;
    detail(c, list)
}

pub fn copy(c: &mut Connection, id: i64, new_name: &str) -> Result<List> {
    let n = name(&serde_json::json!({ "name": new_name }))?;
    let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let l = get(&tx, id)?;
    let new = insert(&tx, &n, "", &l.notes)?;
    tx.execute(
        "INSERT INTO pick_lines (list_id, article_id, qty)
         SELECT ?1, l.article_id, l.qty FROM pick_lines l JOIN articles a ON a.id = l.article_id
         WHERE l.list_id = ?2 AND a.archived = 0 ORDER BY l.id",
        [new, id],
    )?;
    let l = get(&tx, new)?;
    tx.commit()?;
    Ok(l)
}

pub fn close(c: &mut Connection, id: i64) -> Result<List> {
    let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
    editable(&tx, id)?;
    tx.execute(
        "UPDATE pick_lists SET status = 'closed' WHERE id = ?1",
        [id],
    )?;
    refresh(&tx, id)?;
    let l = get(&tx, id)?;
    tx.commit()?;
    Ok(l)
}

pub fn delete(c: &mut Connection, id: i64) -> Result<()> {
    let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let l = get(&tx, id)?;
    if l.taken_lines > 0 {
        return Err(Error::new(
            "pick_has_movements",
            format!("pick list {} has movements and cannot be deleted", l.number),
        )
        .with("number", l.number));
    }
    tx.execute("DELETE FROM pick_lines WHERE list_id = ?1", [id])?;
    tx.execute("DELETE FROM pick_lists WHERE id = ?1", [id])?;
    tx.commit()?;
    Ok(())
}

pub fn label(number: &str, name: &str) -> String {
    let s = format!("{number} · {name}");
    s.trim_end_matches([' ', '·']).chars().take(200).collect()
}

pub fn book(c: &mut Connection, v: &Value, back: bool, lang: &str) -> Result<Detail> {
    let id = need_id(v, "id")?;
    let note = text(v, "note", 2000)?;
    let mut items = Vec::new();
    for x in v
        .get("lines")
        .and_then(Value::as_array)
        .ok_or_else(|| Error::required("lines"))?
    {
        let q =
            qty::from_value(x.get("qty").unwrap_or(&Value::Null), "qty", QTY_SCALE)?.unwrap_or(0);
        if q == 0 {
            continue;
        }
        items.push((need_id(x, "line_id")?, need_id(x, "location_id")?, q));
    }
    if items.is_empty() {
        return Err(
            Error::new("nothing_to_book", "enter a quantity for at least one line")
                .with("field", "qty"),
        );
    }
    let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let l = if back {
        get(&tx, id)?
    } else {
        editable(&tx, id)?
    };
    let now = now_ms();
    for (line, location, q) in items {
        if q < 0 {
            return Err(
                Error::new("not_positive", "the quantity must be greater than zero")
                    .with("field", "qty"),
            );
        }
        let (list, want, taken, returned) = line_of(&tx, line)?;
        if list != id {
            return Err(Error::not_found("pick_line", line));
        }
        let article: i64 = tx.query_row(
            "SELECT article_id FROM pick_lines WHERE id = ?1",
            [line],
            |r| r.get(0),
        )?;
        let rest = if back { taken - returned } else { want - taken };
        if q > rest {
            let a = get_article(&tx, article)?;
            let (code, what) = if back {
                ("over_return", "taken out")
            } else {
                ("over_pick", "open")
            };
            return Err(Error::new(
                code,
                format!(
                    "{}: only {} {} {what}",
                    a.number,
                    qty::fmt(rest, QTY_SCALE),
                    a.unit
                ),
            )
            .with("field", "qty")
            .with("number", a.number)
            .with("unit", a.unit)
            .with("available", f(rest)));
        }
        let mut m = if back {
            MoveInput::new(Kind::Receipt, article, q)
                .to(location)
                .reason(if lang == "de" {
                    "Rückgabe"
                } else {
                    "Returned"
                })
        } else {
            MoveInput::new(Kind::Issue, article, q).from(location)
        };
        m.reference = label(&l.number, &l.name);
        m.note = note.clone();
        m.pick_line_id = Some(line);
        stock::record_in(&tx, &m, now)?;
        tx.execute(
            if back {
                "UPDATE pick_lines SET returned = returned + ?1 WHERE id = ?2"
            } else {
                "UPDATE pick_lines SET taken = taken + ?1 WHERE id = ?2"
            },
            params![q, line],
        )?;
    }
    refresh(&tx, id)?;
    tx.commit()?;
    detail(c, id)
}

#[derive(Debug, Clone, Serialize)]
pub struct Ordered {
    pub orders: Vec<Order>,
    pub lines: usize,
    pub without_supplier: Vec<String>,
}

pub fn order_missing(c: &mut Connection, id: i64) -> Result<Ordered> {
    let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let l = editable(&tx, id)?;
    let mut by: BTreeMap<i64, Vec<(i64, i64)>> = BTreeMap::new();
    let mut without_supplier = Vec::new();
    for x in lines(&tx, &l)? {
        if x.order_milli <= 0 {
            continue;
        }
        match x.supplier_id {
            Some(s) => by.entry(s).or_default().push((x.article_id, x.order_milli)),
            None => without_supplier.push(x.number),
        }
    }
    if by.is_empty() && without_supplier.is_empty() {
        return Err(Error::new(
            "nothing_missing",
            "nothing is missing, or it is already on an order",
        ));
    }
    let n = by.values().map(Vec::len).sum();
    let orders = by
        .into_iter()
        .map(|(s, items)| purchasing::draft_in(&tx, s, &label(&l.number, &l.name), &items))
        .collect::<Result<_>>()?;
    tx.commit()?;
    Ok(Ordered {
        orders,
        lines: n,
        without_supplier,
    })
}

pub fn differences(c: &Connection) -> Result<i64> {
    Ok(c.query_row(
        "SELECT count(*) FROM pick_lines l
         WHERE l.taken <> (SELECT COALESCE(SUM(qty), 0) FROM movements WHERE pick_line_id = l.id AND kind = 'issue')
            OR l.returned <> (SELECT COALESCE(SUM(qty), 0) FROM movements WHERE pick_line_id = l.id AND kind = 'receipt')",
        [],
        |r| r.get(0),
    )?)
}

fn tr(lang: &str, k: &str) -> &'static str {
    let s = match k {
        "title" => ["Pick list", "Entnahmeliste"],
        "created" => ["Created on", "Erstellt am"],
        "take" => ["To take out", "Zu entnehmen"],
        "missing" => ["Missing", "Fehlt"],
        "taken" => ["Already taken out", "Bereits entnommen"],
        "location" => ["Location", "Lagerort"],
        "bin" => ["Bin", "Fach"],
        "number" => ["Number", "Nummer"],
        "name" => ["Name", "Bezeichnung"],
        "qty" => ["Quantity", "Menge"],
        "stock" => ["Stock", "Bestand"],
        "supplier" => ["Supplier", "Lieferant"],
        "returned" => ["Returned", "Zurück"],
        _ => ["No entries.", "Keine Einträge."],
    };
    s[usize::from(lang == "de")]
}

pub(crate) fn csv_file(header: &[&str], rows: &[Vec<String>], delimiter: u8) -> Result<Vec<u8>> {
    let mut w = csv::WriterBuilder::new()
        .delimiter(delimiter)
        .terminator(csv::Terminator::CRLF)
        .from_writer("\u{feff}".as_bytes().to_vec());
    let wr = |e: csv::Error| Error::new("io", e.to_string());
    w.write_record(header).map_err(wr)?;
    for r in rows {
        w.write_record(r).map_err(wr)?;
    }
    w.into_inner().map_err(|e| Error::new("io", e.to_string()))
}

pub fn export(c: &Connection, id: i64, o: &Output) -> Result<(PathBuf, usize)> {
    let d = detail(c, id)?;
    let stem = format!(
        "openparts-{}-{}",
        d.list.number.to_lowercase(),
        stamp(now_ms())
    );
    if !o.pdf {
        let mut rows = Vec::new();
        for l in &d.lines {
            let here: Vec<&Place> = d.places.iter().filter(|p| p.line_id == l.id).collect();
            let mut push = |loc: &str, bin: &str, take: f64, stock: f64| {
                rows.push(vec![
                    guard(loc),
                    guard(bin),
                    guard(&l.number),
                    guard(&l.name),
                    guard(&l.unit),
                    num(l.qty),
                    num(l.taken),
                    num(l.returned),
                    num(l.open),
                    num(take),
                    num(stock),
                    num(l.missing),
                ])
            };
            for p in &here {
                push(&p.location, &p.bin, p.qty, p.stock);
            }
            if here.is_empty() {
                push(&l.location, &l.bin, 0.0, 0.0);
            }
        }
        rows.sort_by(|a, b| walk((&a[0], &a[1], &a[2]), (&b[0], &b[1], &b[2])));
        let bytes = csv_file(
            &[
                "location",
                "bin",
                "number",
                "name",
                "unit",
                "quantity",
                "taken",
                "returned",
                "open",
                "take_here",
                "stock_here",
                "missing",
            ],
            &rows,
            o.delimiter,
        )?;
        return Ok((write_new(&o.dir, &stem, "csv", &bytes)?, rows.len()));
    }
    let lang = o.lang.as_str();
    let t = |k: &str| tr(lang, k).to_string();
    let q = |v: f64, u: &str| format!("{} {u}", fmt_qty(v, lang));
    let mut w = Writer::new();
    let title = format!("{} {}", t("title"), label(&d.list.number, &d.list.name));
    let mut sub = format!(
        "{} {}",
        t("created"),
        fmt_date(now_ms() + o.offset_min * 60_000, lang)
    );
    if !d.list.reference.is_empty() {
        sub = format!("{} · {sub}", d.list.reference);
    }
    w.title(&title, &sub);
    for n in d.list.notes.lines().take(20) {
        w.note(n);
    }
    w.heading(&t("take"));
    let rows: Vec<Vec<String>> = d
        .places
        .iter()
        .map(|p| {
            vec![
                "[   ]".into(),
                p.location.clone(),
                p.bin.clone(),
                p.number.clone(),
                p.name.clone(),
                q(p.qty, &p.unit),
                fmt_qty(p.stock, lang),
            ]
        })
        .collect();
    let mut n = rows.len();
    w.table(
        &[
            (26.0, false),
            (84.0, false),
            (62.0, false),
            (76.0, false),
            (131.28, false),
            (66.0, true),
            (54.0, true),
        ],
        &[
            String::new(),
            t("location"),
            t("bin"),
            t("number"),
            t("name"),
            t("qty"),
            t("stock"),
        ],
        &rows,
        &t("none"),
    );
    let rows: Vec<Vec<String>> = d
        .lines
        .iter()
        .filter(|l| l.missing > 0.0)
        .map(|l| {
            vec![
                l.number.clone(),
                l.name.clone(),
                l.supplier.clone().unwrap_or_default(),
                q(l.missing, &l.unit),
            ]
        })
        .collect();
    if !rows.is_empty() {
        n += rows.len();
        w.heading(&t("missing"));
        w.table(
            &[(90.0, false), (200.0, false), (129.28, false), (80.0, true)],
            &[t("number"), t("name"), t("supplier"), t("missing")],
            &rows,
            &t("none"),
        );
    }
    let rows: Vec<Vec<String>> = d
        .lines
        .iter()
        .filter(|l| l.taken > 0.0)
        .map(|l| {
            vec![
                l.number.clone(),
                l.name.clone(),
                q(l.taken, &l.unit),
                fmt_qty(l.returned, lang),
            ]
        })
        .collect();
    if !rows.is_empty() {
        n += rows.len();
        w.heading(&t("taken"));
        w.table(
            &[(90.0, false), (249.28, false), (80.0, true), (80.0, true)],
            &[t("number"), t("name"), t("qty"), t("returned")],
            &rows,
            &t("none"),
        );
    }
    let bytes = w.finish(&title, lang);
    Ok((write_new(&o.dir, &stem, "pdf", &bytes)?, n))
}

#[cfg(test)]
mod tests {
    use super::natural;
    use std::cmp::Ordering::*;

    #[test]
    fn walking_order_is_natural() {
        assert_eq!(natural("A-2", "A-10"), Less);
        assert_eq!(natural("a-02", "A-2"), Equal);
        assert_eq!(natural("Ä1", "Ä1b"), Less);
        assert_eq!(natural("99999999999999999999999", "100"), Greater);
        assert_eq!(natural("B", "A-9"), Greater);
        assert_eq!(natural("", "x"), Less);
    }
}
