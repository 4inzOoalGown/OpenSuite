use crate::catalog::{check_text, get_article};
use crate::qty::{self, MONEY_SCALE, QTY_SCALE};
use crate::{db, now_ms, Error, Result};
use rusqlite::{params, Connection, OptionalExtension, Row, TransactionBehavior};
use serde::Serialize;
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Receipt,
    Issue,
    Adjustment,
    Transfer,
}

impl Kind {
    pub fn id(self) -> &'static str {
        match self {
            Kind::Receipt => "receipt",
            Kind::Issue => "issue",
            Kind::Adjustment => "adjustment",
            Kind::Transfer => "transfer",
        }
    }
    pub fn parse(s: &str) -> Option<Kind> {
        Some(match s {
            "receipt" => Kind::Receipt,
            "issue" => Kind::Issue,
            "adjustment" => Kind::Adjustment,
            "transfer" => Kind::Transfer,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Amount {
    Qty(i64),
    Delta(i64),
    Counted(i64),
}

#[derive(Debug, Clone)]
pub struct MoveInput {
    pub kind: Kind,
    pub article_id: i64,
    pub amount: Amount,
    pub from: Option<i64>,
    pub to: Option<i64>,
    pub reason: String,
    pub reference: String,
    pub note: String,
    pub unit_price: Option<i64>,
    pub currency: Option<String>,
    pub order_line_id: Option<i64>,
    pub pick_line_id: Option<i64>,
    pub stocktake_line_id: Option<i64>,
}

impl MoveInput {
    pub fn new(kind: Kind, article_id: i64, qty_milli: i64) -> MoveInput {
        MoveInput {
            kind,
            article_id,
            amount: Amount::Qty(qty_milli),
            from: None,
            to: None,
            reason: String::new(),
            reference: String::new(),
            note: String::new(),
            unit_price: None,
            currency: None,
            order_line_id: None,
            pick_line_id: None,
            stocktake_line_id: None,
        }
    }
    pub fn from(mut self, l: i64) -> Self {
        self.from = Some(l);
        self
    }
    pub fn to(mut self, l: i64) -> Self {
        self.to = Some(l);
        self
    }
    pub fn reason(mut self, r: &str) -> Self {
        self.reason = r.into();
        self
    }

    pub fn from_json(v: &Value) -> Result<MoveInput> {
        let kind = v
            .get("kind")
            .and_then(|k| k.as_str())
            .and_then(Kind::parse)
            .ok_or_else(|| {
                Error::invalid(
                    "kind",
                    "kind must be receipt, issue, adjustment or transfer",
                )
            })?;
        let id = |k: &str| -> Result<Option<i64>> {
            match v.get(k) {
                None | Some(Value::Null) => Ok(None),
                Some(x) => x
                    .as_i64()
                    .map(Some)
                    .ok_or_else(|| Error::invalid(k, format!("{k}: expected an id"))),
            }
        };
        let article_id = id("article_id")?.ok_or_else(|| Error::required("article_id"))?;
        let get = |k: &str| qty::from_value(v.get(k).unwrap_or(&Value::Null), k, QTY_SCALE);
        let amount = if kind == Kind::Adjustment {
            match (get("delta")?, get("counted")?) {
                (Some(d), None) => Amount::Delta(d),
                (None, Some(c)) => Amount::Counted(c),
                (None, None) => return Err(Error::required("counted")),
                _ => {
                    return Err(Error::invalid(
                        "delta",
                        "give either delta or counted, not both",
                    ))
                }
            }
        } else {
            Amount::Qty(get("qty")?.ok_or_else(|| Error::required("qty"))?)
        };
        let (mut from, mut to) = (id("from_location_id")?, id("to_location_id")?);
        if kind == Kind::Adjustment {
            if let Some(l) = id("location_id")? {
                from = Some(l);
                to = Some(l);
            }
        }
        let s = |k: &str, max: usize| -> Result<String> {
            let t = v
                .get(k)
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            check_text(k, &t, max, k == "note")?;
            Ok(t)
        };
        Ok(MoveInput {
            kind,
            article_id,
            amount,
            from,
            to,
            reason: s("reason", 300)?,
            reference: s("reference", 200)?,
            note: s("note", 2000)?,
            unit_price: qty::from_value(
                v.get("unit_price").unwrap_or(&Value::Null),
                "unit_price",
                MONEY_SCALE,
            )?,
            currency: None,
            order_line_id: None,
            pick_line_id: None,
            stocktake_line_id: None,
        })
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Movement {
    pub id: i64,
    pub at: i64,
    pub kind: Kind,
    pub article_id: i64,
    pub number: String,
    pub name: String,
    pub unit: String,
    pub from_location_id: Option<i64>,
    pub from: Option<String>,
    pub to_location_id: Option<i64>,
    pub to: Option<String>,
    pub qty: f64,
    pub delta: f64,
    pub reason: String,
    pub reference: String,
    pub note: String,
    pub unit_price: Option<f64>,
    pub currency: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub balance: Option<f64>,
}

const MOVE_SELECT: &str = "SELECT m.id, m.at, m.kind, m.article_id, a.number, a.name, a.unit,
  m.from_location_id, lf.code, m.to_location_id, lt.code, m.qty,
  CASE WHEN m.from_location_id IS NULL THEN m.qty WHEN m.to_location_id IS NULL THEN -m.qty ELSE 0 END AS delta,
  m.reason, m.reference, m.note, m.unit_price, m.currency";
const MOVE_FROM: &str = " FROM movements m JOIN articles a ON a.id = m.article_id
  LEFT JOIN locations lf ON lf.id = m.from_location_id LEFT JOIN locations lt ON lt.id = m.to_location_id";

fn move_row(r: &Row, balance: bool) -> rusqlite::Result<Movement> {
    let kind: String = r.get(2)?;
    Ok(Movement {
        id: r.get(0)?,
        at: r.get(1)?,
        kind: Kind::parse(&kind).unwrap_or(Kind::Adjustment),
        article_id: r.get(3)?,
        number: r.get(4)?,
        name: r.get(5)?,
        unit: r.get(6)?,
        from_location_id: r.get(7)?,
        from: r.get(8)?,
        to_location_id: r.get(9)?,
        to: r.get(10)?,
        qty: qty::to_f64(r.get(11)?, QTY_SCALE),
        delta: qty::to_f64(r.get(12)?, QTY_SCALE),
        reason: r.get(13)?,
        reference: r.get(14)?,
        note: r.get(15)?,
        unit_price: r
            .get::<_, Option<i64>>(16)?
            .map(|p| qty::to_f64(p, MONEY_SCALE)),
        currency: r.get(17)?,
        balance: if balance {
            Some(qty::to_f64(r.get(18)?, QTY_SCALE))
        } else {
            None
        },
    })
}

pub fn stock_at(c: &Connection, article: i64, location: i64) -> Result<i64> {
    Ok(c.query_row(
        "SELECT qty FROM stock WHERE article_id = ?1 AND location_id = ?2",
        [article, location],
        |r| r.get(0),
    )
    .optional()?
    .unwrap_or(0))
}

fn location_code(c: &Connection, id: i64) -> Result<String> {
    c.query_row("SELECT code FROM locations WHERE id = ?1", [id], |r| {
        r.get(0)
    })
    .optional()?
    .ok_or_else(|| Error::not_found("location", id))
}

pub fn record(c: &mut Connection, m: &MoveInput) -> Result<Movement> {
    let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let id = record_in(&tx, m, now_ms())?;
    tx.commit()?;
    get_movement(c, id)
}

pub fn record_in(tx: &Connection, m: &MoveInput, at: i64) -> Result<i64> {
    let article = get_article(tx, m.article_id)?;
    let qty_err =
        |code: &'static str, msg: &str| Error::new(code, msg.to_string()).with("field", "qty");
    let (from, to, q) = match (m.kind, m.amount) {
        (Kind::Receipt, Amount::Qty(q)) => (
            None,
            Some(m.to.ok_or_else(|| Error::required("to_location_id"))?),
            q,
        ),
        (Kind::Issue, Amount::Qty(q)) => (
            Some(m.from.ok_or_else(|| Error::required("from_location_id"))?),
            None,
            q,
        ),
        (Kind::Transfer, Amount::Qty(q)) => {
            let f = m.from.ok_or_else(|| Error::required("from_location_id"))?;
            let t = m.to.ok_or_else(|| Error::required("to_location_id"))?;
            if f == t {
                return Err(Error::new(
                    "same_location",
                    "a transfer needs two different locations",
                )
                .with("field", "to_location_id"));
            }
            (Some(f), Some(t), q)
        }
        (Kind::Adjustment, amount) => {
            if m.reason.trim().is_empty() {
                return Err(
                    Error::new("reason_required", "an adjustment needs a reason")
                        .with("field", "reason"),
                );
            }
            let l = m
                .from
                .or(m.to)
                .ok_or_else(|| Error::required("location_id"))?;
            location_code(tx, l)?;
            let delta = match amount {
                Amount::Delta(d) => d,
                Amount::Counted(n) if n < 0 => {
                    return Err(qty_err(
                        "negative",
                        "the counted quantity must not be negative",
                    ))
                }
                Amount::Counted(n) => n - stock_at(tx, m.article_id, l)?,
                Amount::Qty(q) => q,
            };
            if delta == 0 {
                return Err(qty_err(
                    "no_change",
                    "the adjustment does not change the stock",
                ));
            }
            if delta > 0 {
                (None, Some(l), delta)
            } else {
                (Some(l), None, -delta)
            }
        }
        _ => return Err(Error::invalid("qty", "this movement needs a quantity")),
    };
    if q <= 0 {
        return Err(qty_err(
            "not_positive",
            "the quantity must be greater than zero",
        ));
    }
    if let Some(t) = to {
        location_code(tx, t)?;
    }
    if let Some(f) = from {
        let code = location_code(tx, f)?;
        let available = stock_at(tx, m.article_id, f)?;
        if available < q {
            return Err(Error::new(
                "insufficient_stock",
                format!(
                    "not enough stock of {} at {code}: {} {} available, {} {} requested",
                    article.number,
                    qty::fmt(available, QTY_SCALE),
                    article.unit,
                    qty::fmt(q, QTY_SCALE),
                    article.unit
                ),
            )
            .with("field", "qty")
            .with("number", article.number.clone())
            .with("location", code)
            .with("available", qty::to_f64(available, QTY_SCALE))
            .with("requested", qty::to_f64(q, QTY_SCALE))
            .with("unit", article.unit.clone()));
        }
    }
    let price_cur = m.unit_price.map(|_| {
        m.currency
            .clone()
            .unwrap_or_else(|| article.currency.clone())
    });
    tx.execute(
        "INSERT INTO movements (at, kind, article_id, from_location_id, to_location_id, qty, reason, reference, note, unit_price, currency, order_line_id, pick_line_id, stocktake_line_id)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
        params![at, m.kind.id(), m.article_id, from, to, q, m.reason.trim(), m.reference, m.note, m.unit_price, price_cur, m.order_line_id, m.pick_line_id, m.stocktake_line_id],
    )?;
    let id = tx.last_insert_rowid();
    if let Some(f) = from {
        tx.execute(
            "UPDATE stock SET qty = qty - ?1 WHERE article_id = ?2 AND location_id = ?3",
            params![q, m.article_id, f],
        )?;
    }
    if let Some(t) = to {
        tx.execute(
            "INSERT INTO stock (article_id, location_id, qty) VALUES (?1, ?2, ?3)
             ON CONFLICT (article_id, location_id) DO UPDATE SET qty = qty + excluded.qty",
            params![m.article_id, t, q],
        )?;
    }
    Ok(id)
}

pub fn get_movement(c: &Connection, id: i64) -> Result<Movement> {
    c.query_row(
        &format!("{MOVE_SELECT}{MOVE_FROM} WHERE m.id = ?1"),
        [id],
        |r| move_row(r, false),
    )
    .optional()?
    .ok_or_else(|| Error::not_found("movement", id))
}

#[derive(Debug, Default, Clone)]
pub struct MoveFilter {
    pub article_id: Option<i64>,
    pub location_id: Option<i64>,
    pub kind: Option<Kind>,
    pub limit: Option<i64>,
}

pub fn movements(c: &Connection, f: &MoveFilter) -> Result<Vec<Movement>> {
    let limit = f.limit.unwrap_or(2000).clamp(1, 100_000);
    let mut sql = format!("{MOVE_SELECT}{MOVE_FROM} WHERE 1 = 1");
    let mut args: Vec<Box<dyn rusqlite::ToSql>> = vec![];
    if let Some(a) = f.article_id {
        args.push(Box::new(a));
        sql += &format!(" AND m.article_id = ?{}", args.len());
    }
    if let Some(l) = f.location_id {
        args.push(Box::new(l));
        let n = args.len();
        sql += &format!(" AND (m.from_location_id = ?{n} OR m.to_location_id = ?{n})");
    }
    if let Some(k) = f.kind {
        args.push(Box::new(k.id()));
        sql += &format!(" AND m.kind = ?{}", args.len());
    }
    sql += &format!(" ORDER BY m.id DESC LIMIT {limit}");
    let mut st = c.prepare(&sql)?;
    let rows = st
        .query_map(rusqlite::params_from_iter(args.iter()), |r| {
            move_row(r, false)
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(rows)
}

pub fn history(c: &Connection, article: i64, limit: i64) -> Result<Vec<Movement>> {
    get_article(c, article)?;
    let sql = format!(
        "SELECT * FROM ({MOVE_SELECT}, SUM(CASE WHEN m.from_location_id IS NULL THEN m.qty WHEN m.to_location_id IS NULL THEN -m.qty ELSE 0 END)
           OVER (ORDER BY m.id) AS balance {MOVE_FROM} WHERE m.article_id = ?1) ORDER BY id DESC LIMIT ?2"
    );
    let mut st = c.prepare(&sql)?;
    let rows = st
        .query_map(params![article, limit.clamp(1, 100_000)], |r| {
            move_row(r, true)
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(rows)
}

#[derive(Debug, Clone, Serialize)]
pub struct StockLine {
    pub location_id: i64,
    pub code: String,
    pub name: String,
    pub qty: f64,
}

pub fn by_location(c: &Connection, article: i64) -> Result<Vec<StockLine>> {
    let mut st = c.prepare(
        "SELECT s.location_id, l.code, l.name, s.qty FROM stock s JOIN locations l ON l.id = s.location_id
         WHERE s.article_id = ?1 AND s.qty > 0 ORDER BY l.code COLLATE NOCASE",
    )?;
    let rows = st
        .query_map([article], |r| {
            Ok(StockLine {
                location_id: r.get(0)?,
                code: r.get(1)?,
                name: r.get(2)?,
                qty: qty::to_f64(r.get(3)?, QTY_SCALE),
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(rows)
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Difference {
    pub article_id: i64,
    pub location_id: i64,
    pub journal: f64,
    pub stock: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Verification {
    pub ok: bool,
    pub integrity: Vec<String>,
    pub differences: Vec<Difference>,
    pub negative_steps: i64,
    pub order_differences: i64,
    pub pick_differences: i64,
    pub movements: i64,
    pub checked_at: i64,
}

const JOURNAL: &str = "WITH j AS (
  SELECT id, article_id, to_location_id AS loc, qty AS d FROM movements WHERE to_location_id IS NOT NULL
  UNION ALL SELECT id, article_id, from_location_id, -qty FROM movements WHERE from_location_id IS NOT NULL)";

pub fn verify(c: &Connection) -> Result<Verification> {
    let integrity = db::integrity(c)?;
    let mut st = c.prepare(&format!(
        "{JOURNAL}, sums AS (SELECT article_id, loc, SUM(d) AS q FROM j GROUP BY article_id, loc)
         SELECT COALESCE(sums.article_id, s.article_id), COALESCE(sums.loc, s.location_id), COALESCE(sums.q, 0), COALESCE(s.qty, 0)
         FROM sums FULL OUTER JOIN stock s ON s.article_id = sums.article_id AND s.location_id = sums.loc
         WHERE COALESCE(sums.q, 0) <> COALESCE(s.qty, 0)"
    ))?;
    let differences: Vec<Difference> = st
        .query_map([], |r| {
            Ok(Difference {
                article_id: r.get(0)?,
                location_id: r.get(1)?,
                journal: qty::to_f64(r.get(2)?, QTY_SCALE),
                stock: qty::to_f64(r.get(3)?, QTY_SCALE),
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    let negative_steps: i64 = c.query_row(
        &format!(
            "{JOURNAL} SELECT count(*) FROM (SELECT SUM(d) OVER (PARTITION BY article_id, loc ORDER BY id, d DESC) AS run FROM j) WHERE run < 0"
        ),
        [],
        |r| r.get(0),
    )?;
    let movements: i64 = c.query_row("SELECT count(*) FROM movements", [], |r| r.get(0))?;
    let order_differences = if db::has_table(c, "order_lines")? {
        crate::purchasing::order_differences(c)?
    } else {
        0
    };
    let pick_differences = if db::has_table(c, "pick_lines")? {
        crate::picking::differences(c)?
    } else {
        0
    };
    Ok(Verification {
        ok: integrity.is_empty()
            && differences.is_empty()
            && negative_steps == 0
            && order_differences == 0
            && pick_differences == 0,
        integrity,
        differences,
        negative_steps,
        order_differences,
        pick_differences,
        movements,
        checked_at: now_ms(),
    })
}

#[derive(Debug, Clone, Serialize)]
pub struct Totals {
    pub articles: i64,
    pub archived: i64,
    pub low: i64,
    pub locations: i64,
    pub suppliers: i64,
    pub movements: i64,
    pub value: Vec<(String, f64)>,
    pub unpriced: i64,
    pub open_orders: i64,
    pub open_picks: i64,
    pub open_stocktakes: i64,
    pub attachments: i64,
}

pub fn totals(c: &Connection) -> Result<Totals> {
    let q = |sql: &str| -> Result<i64> { Ok(c.query_row(sql, [], |r| r.get(0))?) };
    let mut st = c.prepare(
        "SELECT a.currency, SUM(s.qty * a.price) FROM stock s JOIN articles a ON a.id = s.article_id
         WHERE a.price IS NOT NULL AND s.qty > 0 AND a.archived = 0 GROUP BY a.currency ORDER BY a.currency",
    )?;
    let value = st
        .query_map([], |r| {
            let v: i64 = r.get(1)?;
            Ok((r.get::<_, String>(0)?, (v as f64 / 1000.0).round() / 100.0))
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(Totals {
        articles: q("SELECT count(*) FROM articles WHERE archived = 0")?,
        archived: q("SELECT count(*) FROM articles WHERE archived = 1")?,
        low: q("SELECT count(*) FROM articles a WHERE a.archived = 0 AND a.min_stock > 0
                AND COALESCE((SELECT SUM(qty) FROM stock s WHERE s.article_id = a.id), 0) < a.min_stock")?,
        locations: q("SELECT count(*) FROM locations")?,
        suppliers: q("SELECT count(*) FROM suppliers")?,
        movements: q("SELECT count(*) FROM movements")?,
        value,
        unpriced: q("SELECT count(DISTINCT a.id) FROM articles a JOIN stock s ON s.article_id = a.id
                     WHERE a.price IS NULL AND s.qty > 0 AND a.archived = 0")?,
        open_orders: q("SELECT count(*) FROM purchase_orders WHERE status IN ('ordered', 'partial')")?,
        open_picks: q("SELECT count(*) FROM pick_lists WHERE status IN ('open', 'partial')")?,
        open_stocktakes: q("SELECT count(*) FROM stocktakes WHERE status = 'counting'")?,
        attachments: q("SELECT count(*) FROM attachments")?,
    })
}
