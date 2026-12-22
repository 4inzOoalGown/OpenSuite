use crate::catalog::{self, check_text, get_article, text};
use crate::qty::{self, MONEY_SCALE, QTY_SCALE};
use crate::stock::{self, Kind, MoveInput, Movement};
use crate::{iso, now_ms, Error, Result};
use rusqlite::{params, Connection, OptionalExtension, Row, TransactionBehavior};
use serde::Serialize;
use serde_json::Value;

pub(crate) fn id_of(v: &Value, key: &str) -> Result<Option<i64>> {
    match v.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) if s.trim().is_empty() => Ok(None),
        Some(Value::String(s)) => s
            .trim()
            .parse()
            .map(Some)
            .map_err(|_| Error::invalid(key, format!("{key}: expected an id"))),
        Some(x) => x
            .as_i64()
            .map(Some)
            .ok_or_else(|| Error::invalid(key, format!("{key}: expected an id"))),
    }
}

pub(crate) fn need_id(v: &Value, key: &str) -> Result<i64> {
    id_of(v, key)?.ok_or_else(|| Error::required(key))
}

pub fn valid_date(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return false;
    }
    let num = |r: std::ops::Range<usize>| s[r].parse::<u32>().ok();
    match (num(0..4), num(5..7), num(8..10)) {
        (Some(y), Some(m), Some(d)) if (1..=12).contains(&m) && d >= 1 => {
            let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
            let days = [
                31,
                if leap { 29 } else { 28 },
                31,
                30,
                31,
                30,
                31,
                31,
                30,
                31,
                30,
                31,
            ];
            d <= days[m as usize - 1] && s[..4].bytes().all(|c| c.is_ascii_digit())
        }
        _ => false,
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct SupplierArticle {
    pub id: i64,
    pub article_id: i64,
    pub number: String,
    pub name: String,
    pub supplier_id: i64,
    pub supplier: String,
    pub supplier_number: String,
    pub price: Option<f64>,
    pub currency: String,
    pub price_date: Option<String>,
    pub notes: String,
    pub main: bool,
}

const SA_SELECT: &str = "SELECT x.id, x.article_id, a.number, a.name, x.supplier_id, s.name, x.supplier_number, x.price, x.currency,
  x.price_date, x.notes, a.supplier_id IS x.supplier_id
  FROM supplier_articles x JOIN articles a ON a.id = x.article_id JOIN suppliers s ON s.id = x.supplier_id";

fn sa_row(r: &Row) -> rusqlite::Result<SupplierArticle> {
    Ok(SupplierArticle {
        id: r.get(0)?,
        article_id: r.get(1)?,
        number: r.get(2)?,
        name: r.get(3)?,
        supplier_id: r.get(4)?,
        supplier: r.get(5)?,
        supplier_number: r.get(6)?,
        price: r
            .get::<_, Option<i64>>(7)?
            .map(|p| qty::to_f64(p, MONEY_SCALE)),
        currency: r.get(8)?,
        price_date: r.get(9)?,
        notes: r.get(10)?,
        main: r.get(11)?,
    })
}

pub fn supplier_articles(
    c: &Connection,
    article: Option<i64>,
    supplier: Option<i64>,
) -> Result<Vec<SupplierArticle>> {
    let mut st = c.prepare(&format!(
        "{SA_SELECT} WHERE (?1 IS NULL OR x.article_id = ?1) AND (?2 IS NULL OR x.supplier_id = ?2)
         ORDER BY a.number COLLATE NOCASE, s.name COLLATE NOCASE"
    ))?;
    let rows = st
        .query_map(params![article, supplier], sa_row)?
        .collect::<rusqlite::Result<_>>()?;
    Ok(rows)
}

pub fn save_supplier_article(c: &mut Connection, v: &Value) -> Result<SupplierArticle> {
    let article_id = need_id(v, "article_id")?;
    let supplier_id = need_id(v, "supplier_id")?;
    let number = text(v, "supplier_number", 100)?;
    let notes = text(v, "notes", 2000)?;
    let price = qty::from_value(v.get("price").unwrap_or(&Value::Null), "price", MONEY_SCALE)?;
    if price.is_some_and(|p| p < 0) {
        return Err(Error::new("negative", "price: must not be negative").with("field", "price"));
    }
    let currency = catalog::currency(&text(v, "currency", 8)?)?;
    let date = text(v, "price_date", 10)?;
    let date = if date.is_empty() {
        None
    } else if valid_date(&date) {
        Some(date)
    } else {
        return Err(
            Error::new("invalid_date", format!("{date} is not a date (YYYY-MM-DD)"))
                .with("field", "price_date")
                .with("value", date),
        );
    };
    if price.is_some() && date.is_none() {
        return Err(Error::new(
            "price_date_required",
            "a supplier price needs the date it was quoted",
        )
        .with("field", "price_date"));
    }
    let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
    get_article(&tx, article_id)?;
    let exists: bool = tx.query_row(
        "SELECT EXISTS (SELECT 1 FROM suppliers WHERE id = ?1)",
        [supplier_id],
        |r| r.get(0),
    )?;
    if !exists {
        return Err(Error::not_found("supplier", supplier_id));
    }
    let id = id_of(v, "id")?;
    let other: Option<i64> = tx
        .query_row(
            "SELECT id FROM supplier_articles WHERE article_id = ?1 AND supplier_id = ?2 AND id IS NOT ?3",
            params![article_id, supplier_id, id],
            |r| r.get(0),
        )
        .optional()?;
    if other.is_some() {
        return Err(Error::new(
            "duplicate_supplier_article",
            "this supplier is already listed for the article",
        )
        .with("field", "supplier_id"));
    }
    let id = match id {
        Some(id) => {
            if tx.execute(
                "UPDATE supplier_articles SET supplier_id = ?1, supplier_number = ?2, price = ?3, currency = ?4, price_date = ?5, notes = ?6
                 WHERE id = ?7 AND article_id = ?8",
                params![supplier_id, number, price, currency, date, notes, id, article_id],
            )? == 0
            {
                return Err(Error::not_found("supplier_article", id));
            }
            id
        }
        None => {
            tx.execute(
                "INSERT INTO supplier_articles (article_id, supplier_id, supplier_number, price, currency, price_date, notes)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![article_id, supplier_id, number, price, currency, date, notes],
            )?;
            tx.last_insert_rowid()
        }
    };
    tx.execute(
        "UPDATE articles SET supplier_number = ?1 WHERE id = ?2 AND supplier_id = ?3",
        params![number, article_id, supplier_id],
    )?;
    let r = tx.query_row(&format!("{SA_SELECT} WHERE x.id = ?1"), [id], sa_row)?;
    tx.commit()?;
    Ok(r)
}

pub fn delete_supplier_article(c: &Connection, id: i64) -> Result<()> {
    let main: Option<bool> = c
        .query_row(
            "SELECT a.supplier_id IS x.supplier_id FROM supplier_articles x JOIN articles a ON a.id = x.article_id WHERE x.id = ?1",
            [id],
            |r| r.get(0),
        )
        .optional()?;
    match main {
        None => Err(Error::not_found("supplier_article", id)),
        Some(true) => Err(Error::new(
            "main_supplier",
            "this is the main supplier of the article; choose another main supplier in the article first",
        )),
        Some(false) => {
            c.execute("DELETE FROM supplier_articles WHERE id = ?1", [id])?;
            Ok(())
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Draft,
    Ordered,
    Partial,
    Received,
    Cancelled,
}

impl Status {
    pub fn id(self) -> &'static str {
        match self {
            Status::Draft => "draft",
            Status::Ordered => "ordered",
            Status::Partial => "partial",
            Status::Received => "received",
            Status::Cancelled => "cancelled",
        }
    }
    pub fn parse(s: &str) -> Option<Status> {
        Some(match s {
            "draft" => Status::Draft,
            "ordered" => Status::Ordered,
            "partial" => Status::Partial,
            "received" => Status::Received,
            "cancelled" => Status::Cancelled,
            _ => return None,
        })
    }
    pub fn open(self) -> bool {
        matches!(self, Status::Ordered | Status::Partial)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Edit,
    Order,
    Receive,
    Cancel,
}

impl Action {
    pub fn id(self) -> &'static str {
        match self {
            Action::Edit => "edit",
            Action::Order => "order",
            Action::Receive => "receive",
            Action::Cancel => "cancel",
        }
    }
}

pub fn allowed(s: Status, a: Action) -> bool {
    matches!(
        (s, a),
        (Status::Draft, Action::Edit)
            | (Status::Draft, Action::Order)
            | (Status::Draft, Action::Cancel)
            | (Status::Ordered, Action::Receive)
            | (Status::Ordered, Action::Cancel)
            | (Status::Partial, Action::Receive)
            | (Status::Partial, Action::Cancel)
    )
}

#[derive(Debug, Clone, Serialize)]
pub struct Order {
    pub id: i64,
    pub number: String,
    pub supplier_id: i64,
    pub supplier: String,
    pub customer_number: String,
    pub status: Status,
    pub currency: String,
    pub reference: String,
    pub notes: String,
    pub created_at: i64,
    pub ordered_at: Option<i64>,
    pub closed_at: Option<i64>,
    pub updated_at: i64,
    pub lines: i64,
    pub open_qty: f64,
    pub total: f64,
    pub unpriced: i64,
}

const ORDER_SELECT: &str = "SELECT o.id, o.number, o.supplier_id, s.name, s.customer_number, o.status, o.currency, o.reference, o.notes,
  o.created_at, o.ordered_at, o.closed_at, o.updated_at,
  (SELECT count(*) FROM order_lines l WHERE l.order_id = o.id),
  (SELECT COALESCE(SUM(MAX(l.qty - l.received, 0)), 0) FROM order_lines l WHERE l.order_id = o.id),
  (SELECT COALESCE(SUM(l.qty * l.unit_price), 0) FROM order_lines l WHERE l.order_id = o.id AND l.unit_price IS NOT NULL),
  (SELECT count(*) FROM order_lines l WHERE l.order_id = o.id AND l.unit_price IS NULL)
  FROM purchase_orders o JOIN suppliers s ON s.id = o.supplier_id";

fn order_row(r: &Row) -> rusqlite::Result<Order> {
    let status: String = r.get(5)?;
    let total: i64 = r.get(15)?;
    Ok(Order {
        id: r.get(0)?,
        number: r.get(1)?,
        supplier_id: r.get(2)?,
        supplier: r.get(3)?,
        customer_number: r.get(4)?,
        status: Status::parse(&status).unwrap_or(Status::Draft),
        currency: r.get(6)?,
        reference: r.get(7)?,
        notes: r.get(8)?,
        created_at: r.get(9)?,
        ordered_at: r.get(10)?,
        closed_at: r.get(11)?,
        updated_at: r.get(12)?,
        lines: r.get(13)?,
        open_qty: qty::to_f64(r.get(14)?, QTY_SCALE),
        total: (total as f64 / 1000.0).round() / 100.0,
        unpriced: r.get(16)?,
    })
}

#[derive(Debug, Clone, Serialize)]
pub struct Line {
    pub id: i64,
    pub order_id: i64,
    pub article_id: i64,
    pub number: String,
    pub name: String,
    pub unit: String,
    pub location_id: Option<i64>,
    pub qty: f64,
    pub received: f64,
    pub open: f64,
    pub unit_price: Option<f64>,
    pub supplier_number: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Event {
    pub id: i64,
    pub at: i64,
    pub kind: String,
    pub note: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct OrderDetail {
    pub order: Order,
    pub lines: Vec<Line>,
    pub events: Vec<Event>,
    pub receipts: Vec<Movement>,
}

#[derive(Debug, Default, Clone)]
pub struct OrderFilter {
    pub status: Option<String>,
    pub article_id: Option<i64>,
    pub supplier_id: Option<i64>,
    pub open: bool,
}

pub fn list_orders(c: &Connection, f: &OrderFilter) -> Result<Vec<Order>> {
    if let Some(s) = &f.status {
        if Status::parse(s).is_none() {
            return Err(Error::invalid(
                "status",
                format!("unknown order status {s}"),
            ));
        }
    }
    let mut st = c.prepare(&format!(
        "{ORDER_SELECT} WHERE (?1 IS NULL OR o.status = ?1) AND (?2 IS NULL OR o.supplier_id = ?2)
           AND (?3 IS NULL OR EXISTS (SELECT 1 FROM order_lines l WHERE l.order_id = o.id AND l.article_id = ?3))
           AND (?4 = 0 OR o.status IN ('ordered', 'partial'))
         ORDER BY o.id DESC"
    ))?;
    let rows = st
        .query_map(
            params![f.status, f.supplier_id, f.article_id, f.open as i64],
            order_row,
        )?
        .collect::<rusqlite::Result<_>>()?;
    Ok(rows)
}

pub fn get_order(c: &Connection, id: i64) -> Result<Order> {
    c.query_row(&format!("{ORDER_SELECT} WHERE o.id = ?1"), [id], order_row)
        .optional()?
        .ok_or_else(|| Error::not_found("order", id))
}

pub fn order_by_number(c: &Connection, number: &str) -> Result<Order> {
    c.query_row(
        &format!("{ORDER_SELECT} WHERE o.number = ?1"),
        [number.trim()],
        order_row,
    )
    .optional()?
    .ok_or_else(|| Error::not_found("order", number.trim()))
}

pub fn lines(c: &Connection, order: i64) -> Result<Vec<Line>> {
    let mut st = c.prepare(
        "SELECT l.id, l.order_id, l.article_id, a.number, a.name, a.unit, a.location_id, l.qty, l.received, l.unit_price, l.supplier_number
         FROM order_lines l JOIN articles a ON a.id = l.article_id WHERE l.order_id = ?1 ORDER BY l.id",
    )?;
    let rows = st
        .query_map([order], |r| {
            let q: i64 = r.get(7)?;
            let rec: i64 = r.get(8)?;
            Ok(Line {
                id: r.get(0)?,
                order_id: r.get(1)?,
                article_id: r.get(2)?,
                number: r.get(3)?,
                name: r.get(4)?,
                unit: r.get(5)?,
                location_id: r.get(6)?,
                qty: qty::to_f64(q, QTY_SCALE),
                received: qty::to_f64(rec, QTY_SCALE),
                open: qty::to_f64((q - rec).max(0), QTY_SCALE),
                unit_price: r
                    .get::<_, Option<i64>>(9)?
                    .map(|p| qty::to_f64(p, MONEY_SCALE)),
                supplier_number: r.get(10)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(rows)
}

pub fn detail(c: &Connection, id: i64) -> Result<OrderDetail> {
    let order = get_order(c, id)?;
    let mut st =
        c.prepare("SELECT id, at, kind, note FROM order_events WHERE order_id = ?1 ORDER BY id")?;
    let events = st
        .query_map([id], |r| {
            Ok(Event {
                id: r.get(0)?,
                at: r.get(1)?,
                kind: r.get(2)?,
                note: r.get(3)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    let mut ids = c.prepare(
        "SELECT m.id FROM movements m JOIN order_lines l ON l.id = m.order_line_id WHERE l.order_id = ?1 ORDER BY m.id",
    )?;
    let mids: Vec<i64> = ids
        .query_map([id], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let receipts = mids
        .into_iter()
        .map(|m| stock::get_movement(c, m))
        .collect::<Result<_>>()?;
    Ok(OrderDetail {
        lines: lines(c, id)?,
        order,
        events,
        receipts,
    })
}

fn event(c: &Connection, order: i64, kind: &str, note: &str) -> Result<()> {
    c.execute(
        "INSERT INTO order_events (order_id, at, kind, note) VALUES (?1, ?2, ?3, ?4)",
        params![order, now_ms(), kind, note],
    )?;
    Ok(())
}

fn state_error(o: &Order, a: Action) -> Error {
    Error::new(
        "order_state",
        format!(
            "order {} is {}; {} is not possible",
            o.number,
            o.status.id(),
            a.id()
        ),
    )
    .with("number", o.number.clone())
    .with("status", o.status.id())
    .with("action", a.id())
}

fn require(o: &Order, a: Action) -> Result<()> {
    if allowed(o.status, a) {
        Ok(())
    } else {
        Err(state_error(o, a))
    }
}

pub(crate) fn next_number(c: &Connection, table: &str, letters: &str) -> Result<String> {
    let year = &iso(now_ms())[..4];
    let prefix = format!("{letters}-{year}-");
    let last: Option<String> = c
        .query_row(
            &format!("SELECT number FROM {table} WHERE number LIKE ?1 || '%' ORDER BY length(number) DESC, number DESC LIMIT 1"),
            [&prefix],
            |r| r.get(0),
        )
        .optional()?;
    let n = last
        .and_then(|s| s[prefix.len()..].parse::<u32>().ok())
        .unwrap_or(0);
    Ok(format!("{prefix}{:04}", n + 1))
}

fn supplier_exists(c: &Connection, id: i64) -> Result<()> {
    let ok: bool = c.query_row(
        "SELECT EXISTS (SELECT 1 FROM suppliers WHERE id = ?1)",
        [id],
        |r| r.get(0),
    )?;
    if ok {
        Ok(())
    } else {
        Err(Error::not_found("supplier", id))
    }
}

pub fn save_order(c: &mut Connection, v: &Value) -> Result<Order> {
    let supplier = need_id(v, "supplier_id")?;
    let reference = text(v, "reference", 200)?;
    let notes = text(v, "notes", 4000)?;
    let currency = catalog::currency(&text(v, "currency", 8)?)?;
    let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
    supplier_exists(&tx, supplier)?;
    let now = now_ms();
    let id = match id_of(v, "id")? {
        Some(id) => {
            let o = get_order(&tx, id)?;
            require(&o, Action::Edit)?;
            if o.currency != currency && o.lines > 0 {
                let priced: i64 = tx.query_row(
                    "SELECT count(*) FROM order_lines WHERE order_id = ?1 AND unit_price IS NOT NULL",
                    [id],
                    |r| r.get(0),
                )?;
                if priced > 0 {
                    return Err(Error::new(
                        "order_currency",
                        "the order has priced lines; remove their prices before changing the currency",
                    )
                    .with("field", "currency"));
                }
            }
            tx.execute(
                "UPDATE purchase_orders SET supplier_id = ?1, reference = ?2, notes = ?3, currency = ?4, updated_at = ?5 WHERE id = ?6",
                params![supplier, reference, notes, currency, now, id],
            )?;
            event(&tx, id, "edited", "")?;
            id
        }
        None => {
            let number = next_number(&tx, "purchase_orders", "PO")?;
            tx.execute(
                "INSERT INTO purchase_orders (number, supplier_id, status, currency, reference, notes, created_at, updated_at)
                 VALUES (?1, ?2, 'draft', ?3, ?4, ?5, ?6, ?6)",
                params![number, supplier, currency, reference, notes, now],
            )?;
            let id = tx.last_insert_rowid();
            event(&tx, id, "created", "")?;
            id
        }
    };
    let o = get_order(&tx, id)?;
    tx.commit()?;
    Ok(o)
}

pub fn save_line(c: &mut Connection, v: &Value) -> Result<Line> {
    let order_id = need_id(v, "order_id")?;
    let article_id = need_id(v, "article_id")?;
    let q = qty::from_value(v.get("qty").unwrap_or(&Value::Null), "qty", QTY_SCALE)?
        .ok_or_else(|| Error::required("qty"))?;
    if q <= 0 {
        return Err(
            Error::new("not_positive", "the quantity must be greater than zero")
                .with("field", "qty"),
        );
    }
    let price = qty::from_value(
        v.get("unit_price").unwrap_or(&Value::Null),
        "unit_price",
        MONEY_SCALE,
    )?;
    if price.is_some_and(|p| p < 0) {
        return Err(
            Error::new("negative", "unit_price: must not be negative").with("field", "unit_price")
        );
    }
    let snum = text(v, "supplier_number", 100)?;
    let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let o = get_order(&tx, order_id)?;
    require(&o, Action::Edit)?;
    let a = get_article(&tx, article_id)?;
    if a.archived {
        return Err(Error::new(
            "archived",
            format!("{} is archived and cannot be ordered", a.number),
        )
        .with("number", a.number)
        .with("field", "article_id"));
    }
    let known: Option<(String, Option<i64>, String)> = tx
        .query_row(
            "SELECT supplier_number, price, currency FROM supplier_articles WHERE article_id = ?1 AND supplier_id = ?2",
            params![article_id, o.supplier_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;
    let snum = if snum.is_empty() {
        known.as_ref().map(|k| k.0.clone()).unwrap_or_default()
    } else {
        snum
    };
    let price = match (price, v.get("unit_price")) {
        (Some(p), _) => Some(p),
        (None, Some(Value::String(_))) => None,
        (None, _) => known.and_then(|k| (k.2 == o.currency).then_some(k.1).flatten()),
    };
    let id = match id_of(v, "id")? {
        Some(id) => {
            if tx.execute(
                "UPDATE order_lines SET article_id = ?1, qty = ?2, unit_price = ?3, supplier_number = ?4 WHERE id = ?5 AND order_id = ?6",
                params![article_id, q, price, snum, id, order_id],
            )? == 0
            {
                return Err(Error::not_found("order_line", id));
            }
            id
        }
        None => {
            tx.execute(
                "INSERT INTO order_lines (order_id, article_id, qty, unit_price, supplier_number) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![order_id, article_id, q, price, snum],
            )?;
            tx.last_insert_rowid()
        }
    };
    tx.execute(
        "UPDATE purchase_orders SET updated_at = ?1 WHERE id = ?2",
        params![now_ms(), order_id],
    )?;
    let l = lines(&tx, order_id)?
        .into_iter()
        .find(|l| l.id == id)
        .ok_or_else(|| Error::not_found("order_line", id))?;
    tx.commit()?;
    Ok(l)
}

pub(crate) fn draft_in(
    tx: &Connection,
    supplier: i64,
    reference: &str,
    items: &[(i64, i64)],
) -> Result<Order> {
    supplier_exists(tx, supplier)?;
    let mut known: Vec<(String, Option<i64>, String)> = Vec::new();
    for (article, _) in items {
        known.push(
            tx.query_row(
                "SELECT supplier_number, price, currency FROM supplier_articles WHERE article_id = ?1 AND supplier_id = ?2",
                params![article, supplier],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?
            .unwrap_or_default(),
        );
    }
    let currency = known
        .iter()
        .find(|k| k.1.is_some())
        .map_or("CHF", |k| k.2.as_str())
        .to_string();
    let now = now_ms();
    tx.execute(
        "INSERT INTO purchase_orders (number, supplier_id, status, currency, reference, created_at, updated_at)
         VALUES (?1, ?2, 'draft', ?3, ?4, ?5, ?5)",
        params![next_number(tx, "purchase_orders", "PO")?, supplier, currency, reference, now],
    )?;
    let id = tx.last_insert_rowid();
    event(tx, id, "created", reference)?;
    for ((article, q), (number, price, cur)) in items.iter().zip(&known) {
        let price = price.filter(|_| *cur == currency);
        tx.execute(
            "INSERT INTO order_lines (order_id, article_id, qty, unit_price, supplier_number) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![id, article, q, price, number],
        )?;
    }
    get_order(tx, id)
}

pub fn delete_line(c: &mut Connection, id: i64) -> Result<()> {
    let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let order: i64 = tx
        .query_row(
            "SELECT order_id FROM order_lines WHERE id = ?1",
            [id],
            |r| r.get(0),
        )
        .optional()?
        .ok_or_else(|| Error::not_found("order_line", id))?;
    require(&get_order(&tx, order)?, Action::Edit)?;
    tx.execute("DELETE FROM order_lines WHERE id = ?1", [id])?;
    tx.commit()?;
    Ok(())
}

pub fn set_status(c: &mut Connection, id: i64, to: &str, note: &str) -> Result<Order> {
    check_text("note", note, 2000, true)?;
    let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let o = get_order(&tx, id)?;
    let now = now_ms();
    match to {
        "ordered" => {
            require(&o, Action::Order)?;
            if o.lines == 0 {
                return Err(
                    Error::new("order_empty", format!("order {} has no lines", o.number))
                        .with("number", o.number.clone()),
                );
            }
            tx.execute(
                "UPDATE purchase_orders SET status = 'ordered', ordered_at = ?1, updated_at = ?1 WHERE id = ?2",
                params![now, id],
            )?;
            event(&tx, id, "ordered", note.trim())?;
        }
        "cancelled" => {
            require(&o, Action::Cancel)?;
            tx.execute(
                "UPDATE purchase_orders SET status = 'cancelled', closed_at = ?1, updated_at = ?1 WHERE id = ?2",
                params![now, id],
            )?;
            event(&tx, id, "cancelled", note.trim())?;
        }
        _ => {
            return Err(Error::invalid(
                "status",
                format!("an order cannot be set to {to}"),
            ))
        }
    }
    let o = get_order(&tx, id)?;
    tx.commit()?;
    Ok(o)
}

#[derive(Debug, Clone)]
pub struct ReceiveLine {
    pub line_id: i64,
    pub qty: i64,
    pub location_id: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Received {
    pub order: Order,
    pub movements: Vec<i64>,
    pub over: Vec<String>,
}

pub fn receive_json(c: &mut Connection, v: &Value) -> Result<Received> {
    let order = need_id(v, "order_id")?;
    let mut list = Vec::new();
    for x in v
        .get("lines")
        .and_then(|l| l.as_array())
        .ok_or_else(|| Error::required("lines"))?
    {
        let q =
            qty::from_value(x.get("qty").unwrap_or(&Value::Null), "qty", QTY_SCALE)?.unwrap_or(0);
        if q == 0 {
            continue;
        }
        list.push(ReceiveLine {
            line_id: need_id(x, "line_id")?,
            qty: q,
            location_id: need_id(x, "location_id")?,
        });
    }
    let s = |k: &str, max: usize| -> Result<String> { text(v, k, max) };
    receive(
        c,
        order,
        &list,
        v.get("confirm_over")
            .and_then(|b| b.as_bool())
            .unwrap_or(false),
        &s("reference", 200)?,
        &s("note", 2000)?,
    )
}

pub fn receive(
    c: &mut Connection,
    order: i64,
    list: &[ReceiveLine],
    confirm_over: bool,
    reference: &str,
    note: &str,
) -> Result<Received> {
    let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let o = get_order(&tx, order)?;
    require(&o, Action::Receive)?;
    if list.is_empty() {
        return Err(Error::new(
            "nothing_to_receive",
            "enter a quantity for at least one line",
        )
        .with("field", "qty"));
    }
    let all = lines(&tx, order)?;
    let mut movements = Vec::new();
    let mut over = Vec::new();
    let mut summary = Vec::new();
    let now = now_ms();
    for r in list {
        let l = all.iter().find(|l| l.id == r.line_id).ok_or_else(|| {
            Error::new(
                "line_not_in_order",
                format!("line {} does not belong to order {}", r.line_id, o.number),
            )
            .with("number", o.number.clone())
        })?;
        if r.qty <= 0 {
            return Err(
                Error::new("not_positive", "the quantity must be greater than zero")
                    .with("field", "qty"),
            );
        }
        let (ordered, done): (i64, i64) = tx.query_row(
            "SELECT qty, received FROM order_lines WHERE id = ?1",
            [l.id],
            |x| Ok((x.get(0)?, x.get(1)?)),
        )?;
        if done + r.qty > ordered {
            if !confirm_over {
                return Err(Error::new(
                    "over_receive",
                    format!(
                        "{} {} of {} would exceed order {}: ordered {}, already received {}; confirm to receive more than ordered",
                        qty::fmt(r.qty, QTY_SCALE),
                        l.unit,
                        l.number,
                        o.number,
                        qty::fmt(ordered, QTY_SCALE),
                        qty::fmt(done, QTY_SCALE)
                    ),
                )
                .with("field", "qty")
                .with("number", l.number.clone())
                .with("order", o.number.clone())
                .with("unit", l.unit.clone())
                .with("ordered", qty::to_f64(ordered, QTY_SCALE))
                .with("received", qty::to_f64(done, QTY_SCALE))
                .with("requested", qty::to_f64(r.qty, QTY_SCALE))
                .with("line_id", l.id));
            }
            over.push(l.number.clone());
        }
        let mut m = MoveInput::new(Kind::Receipt, l.article_id, r.qty).to(r.location_id);
        m.reference = if reference.trim().is_empty() {
            o.number.clone()
        } else {
            format!("{} / {}", o.number, reference.trim())
        };
        m.note = note.trim().to_string();
        m.unit_price = l.unit_price.map(|p| (p * 100.0).round() as i64);
        m.currency = Some(o.currency.clone());
        m.order_line_id = Some(l.id);
        movements.push(stock::record_in(&tx, &m, now)?);
        tx.execute(
            "UPDATE order_lines SET received = received + ?1 WHERE id = ?2",
            params![r.qty, l.id],
        )?;
        summary.push(format!(
            "{} {} {}",
            l.number,
            qty::fmt(r.qty, QTY_SCALE),
            l.unit
        ));
    }
    let open: i64 = tx.query_row(
        "SELECT count(*) FROM order_lines WHERE order_id = ?1 AND received < qty",
        [order],
        |r| r.get(0),
    )?;
    let (status, closed) = if open == 0 {
        ("received", Some(now))
    } else {
        ("partial", None)
    };
    tx.execute(
        "UPDATE purchase_orders SET status = ?1, closed_at = ?2, updated_at = ?3 WHERE id = ?4",
        params![status, closed, now, order],
    )?;
    let mut text = summary.join("; ");
    if !note.trim().is_empty() {
        text.push_str(&format!(" – {}", note.trim()));
    }
    event(&tx, order, "received", &text)?;
    if !over.is_empty() {
        event(&tx, order, "over_confirmed", &over.join(", "))?;
    }
    let o = get_order(&tx, order)?;
    tx.commit()?;
    Ok(Received {
        order: o,
        movements,
        over,
    })
}

pub fn order_differences(c: &Connection) -> Result<i64> {
    Ok(c.query_row(
        "SELECT count(*) FROM order_lines l WHERE l.received <> (SELECT COALESCE(SUM(m.qty), 0) FROM movements m WHERE m.order_line_id = l.id AND m.kind = 'receipt')",
        [],
        |r| r.get(0),
    )?)
}
