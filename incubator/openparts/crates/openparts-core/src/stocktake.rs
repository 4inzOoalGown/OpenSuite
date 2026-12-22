use crate::catalog::{get_article, text};
use crate::csvio::{guard, num, write_new};
use crate::picking::{csv_file, label, walk, Output};
use crate::purchasing::{id_of, need_id, next_number};
use crate::qty::{self, MONEY_SCALE, QTY_SCALE};
use crate::reports::Writer;
use crate::stock::{self, Amount, Kind, MoveInput};
use crate::{fmt_date, fmt_money, fmt_qty, now_ms, stamp, Error, Result};
use rusqlite::{params, Connection, OptionalExtension, Row, TransactionBehavior};
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize)]
pub struct Stocktake {
    pub id: i64,
    pub number: String,
    pub name: String,
    pub location_id: Option<i64>,
    pub location: Option<String>,
    pub category: Option<String>,
    pub blind: bool,
    pub status: String,
    pub created_at: i64,
    pub updated_at: i64,
    pub booked_at: Option<i64>,
    pub counted: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Uncounted,
    Recount,
    Conflict,
    Same,
    Moved,
    Difference,
    Booked,
    Skipped,
}

#[derive(Debug, Clone, Serialize)]
pub struct Line {
    pub line_id: Option<i64>,
    pub article_id: i64,
    pub location_id: i64,
    pub number: String,
    pub name: String,
    pub unit: String,
    pub location: String,
    pub bin: String,
    pub expected: f64,
    pub counted: Option<f64>,
    pub difference: Option<f64>,
    pub value: Option<f64>,
    pub currency: String,
    pub counted_at: Option<i64>,
    pub moved: f64,
    pub moves: i64,
    pub confirmed: bool,
    pub state: State,
    #[serde(skip)]
    pub expected_milli: i64,
    #[serde(skip)]
    pub diff_milli: i64,
    #[serde(skip)]
    pub price: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Detail {
    pub stocktake: Stocktake,
    pub lines: Vec<Line>,
}

const SELECT: &str = "SELECT t.id, t.number, t.name, t.location_id, l.code, t.category, t.blind, t.status, t.created_at, t.updated_at, t.booked_at,
  (SELECT count(*) FROM stocktake_lines x WHERE x.stocktake_id = t.id AND x.counted IS NOT NULL)
  FROM stocktakes t LEFT JOIN locations l ON l.id = t.location_id";

fn row(r: &Row) -> rusqlite::Result<Stocktake> {
    Ok(Stocktake {
        id: r.get(0)?,
        number: r.get(1)?,
        name: r.get(2)?,
        location_id: r.get(3)?,
        location: r.get(4)?,
        category: r.get(5)?,
        blind: r.get(6)?,
        status: r.get(7)?,
        created_at: r.get(8)?,
        updated_at: r.get(9)?,
        booked_at: r.get(10)?,
        counted: r.get(11)?,
    })
}

pub fn list(c: &Connection) -> Result<Vec<Stocktake>> {
    let mut st = c.prepare(&format!(
        "{SELECT} ORDER BY t.status = 'booked', t.id DESC LIMIT 5000"
    ))?;
    let rows = st.query_map([], row)?.collect::<rusqlite::Result<_>>()?;
    Ok(rows)
}

pub fn get(c: &Connection, id: i64) -> Result<Stocktake> {
    c.query_row(&format!("{SELECT} WHERE t.id = ?1"), [id], row)
        .optional()?
        .ok_or_else(|| Error::not_found("stocktake", id))
}

fn lines(c: &Connection, t: &Stocktake, only: Option<(i64, i64)>) -> Result<Vec<Line>> {
    let booked = t.status == "booked";
    let mut st = c.prepare(
        "WITH pairs AS (
           SELECT article_id, location_id FROM stocktake_lines WHERE stocktake_id = ?1
           UNION SELECT s.article_id, s.location_id FROM stock s JOIN articles a ON a.id = s.article_id
             WHERE ?4 = 0 AND s.qty > 0 AND (?2 IS NULL OR s.location_id = ?2) AND (?3 IS NULL OR a.category = ?3)
           UNION SELECT id, location_id FROM articles
             WHERE ?4 = 0 AND archived = 0 AND location_id IS NOT NULL AND (?2 IS NULL OR location_id = ?2) AND (?3 IS NULL OR category = ?3)
         ), moves AS (
           SELECT p.article_id AS a, p.location_id AS l, count(*) AS n, SUM(m.kind = 'adjustment') AS adj,
             SUM(CASE WHEN m.to_location_id = p.location_id THEN m.qty ELSE -m.qty END) AS d
           FROM pairs p JOIN stocktake_lines x ON x.stocktake_id = ?1 AND x.article_id = p.article_id AND x.location_id = p.location_id
           JOIN movements m ON m.article_id = p.article_id AND m.id > x.last_movement AND (m.from_location_id = p.location_id OR m.to_location_id = p.location_id)
           WHERE ?4 = 0 GROUP BY 1, 2)
         SELECT x.id, p.article_id, p.location_id, a.number, a.name, a.unit, lo.code, CASE WHEN a.location_id = p.location_id THEN a.bin ELSE '' END,
           COALESCE(s.qty, 0), x.expected, x.counted, x.counted_at, COALESCE(x.recount, 0), COALESCE(x.confirmed, 0),
           CASE WHEN ?4 THEN x.price ELSE a.price END, CASE WHEN ?4 THEN COALESCE(x.currency, a.currency) ELSE a.currency END,
           COALESCE(v.n, 0), COALESCE(v.adj, 0), COALESCE(v.d, 0),
           EXISTS (SELECT 1 FROM movements m WHERE m.stocktake_line_id = x.id)
         FROM pairs p JOIN articles a ON a.id = p.article_id JOIN locations lo ON lo.id = p.location_id
         LEFT JOIN stock s ON s.article_id = p.article_id AND s.location_id = p.location_id
         LEFT JOIN stocktake_lines x ON x.stocktake_id = ?1 AND x.article_id = p.article_id AND x.location_id = p.location_id
         LEFT JOIN moves v ON v.a = p.article_id AND v.l = p.location_id
         WHERE ?5 IS NULL OR (p.article_id = ?5 AND p.location_id = ?6)",
    )?;
    let mut rows = st
        .query_map(
            params![
                t.id,
                t.location_id,
                t.category,
                booked,
                only.map(|o| o.0),
                only.map(|o| o.1)
            ],
            |r| {
                let now: i64 = r.get(8)?;
                let counted: Option<i64> = r.get(10)?;
                let expected = r.get::<_, Option<i64>>(9)?.unwrap_or(now);
                let expected = if counted.is_none() && !booked {
                    now
                } else {
                    expected
                };
                let diff = counted.map_or(0, |n| n - expected);
                let recount: bool = r.get(12)?;
                let price: Option<i64> = r.get(14)?;
                let (moves, adjusted): (i64, i64) = (r.get(16)?, r.get(17)?);
                let state = if booked {
                    match counted {
                        None => State::Uncounted,
                        Some(_) if r.get(19)? => State::Booked,
                        Some(_) if diff == 0 => State::Same,
                        Some(_) => State::Skipped,
                    }
                } else if counted.is_none() {
                    State::Uncounted
                } else if recount {
                    State::Recount
                } else if adjusted > 0 || now + diff < 0 {
                    State::Conflict
                } else if diff == 0 {
                    State::Same
                } else if moves > 0 {
                    State::Moved
                } else {
                    State::Difference
                };
                let f = |v: i64| qty::to_f64(v, QTY_SCALE);
                Ok(Line {
                    line_id: r.get(0)?,
                    article_id: r.get(1)?,
                    location_id: r.get(2)?,
                    number: r.get(3)?,
                    name: r.get(4)?,
                    unit: r.get(5)?,
                    location: r.get(6)?,
                    bin: r.get(7)?,
                    expected: f(expected),
                    counted: counted.map(f),
                    difference: counted.map(|_| f(diff)),
                    value: price.filter(|_| counted.is_some()).map(|p| {
                        ((diff as f64 * p as f64 / 1000.0).round()) / 10f64.powi(MONEY_SCALE as i32)
                    }),
                    currency: r.get(15)?,
                    counted_at: r.get(11)?,
                    moved: f(r.get(18)?),
                    moves,
                    confirmed: r.get(13)?,
                    state,
                    expected_milli: expected,
                    diff_milli: diff,
                    price,
                })
            },
        )?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    rows.sort_by(|a, b| {
        walk(
            (&a.location, &a.bin, &a.number),
            (&b.location, &b.bin, &b.number),
        )
    });
    Ok(rows)
}

pub fn detail(c: &Connection, id: i64) -> Result<Detail> {
    let stocktake = get(c, id)?;
    Ok(Detail {
        lines: lines(c, &stocktake, None)?,
        stocktake,
    })
}

fn counting(c: &Connection, id: i64) -> Result<Stocktake> {
    let t = get(c, id)?;
    if t.status == "counting" {
        return Ok(t);
    }
    Err(Error::new(
        "stocktake_state",
        format!("stocktaking {} is already booked", t.number),
    )
    .with("number", t.number))
}

fn location(c: &Connection, id: i64) -> Result<()> {
    c.query_row("SELECT 1 FROM locations WHERE id = ?1", [id], |_| Ok(()))
        .optional()?
        .ok_or_else(|| Error::not_found("location", id))
}

pub fn create(c: &mut Connection, v: &Value) -> Result<Detail> {
    let name = text(v, "name", 200)?;
    let loc = id_of(v, "location_id")?;
    let category = match v.get("category") {
        None | Some(Value::Null) => None,
        Some(_) => Some(text(v, "category", 200)?),
    };
    let blind = v.get("blind").and_then(Value::as_bool).unwrap_or(false);
    if loc.is_none() && category.is_none() {
        return Err(Error::new(
            "stocktake_scope_required",
            "choose a location or a category",
        )
        .with("field", "location_id"));
    }
    let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if let Some(l) = loc {
        location(&tx, l)?;
    }
    tx.execute(
        "INSERT INTO stocktakes (number, name, location_id, category, blind, status, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, 'counting', ?6, ?6)",
        params![next_number(&tx, "stocktakes", "ST")?, name, loc, category, blind, now_ms()],
    )?;
    let d = detail(&tx, tx.last_insert_rowid())?;
    tx.commit()?;
    Ok(d)
}

pub fn set_blind(c: &Connection, id: i64, blind: bool) -> Result<Stocktake> {
    c.execute(
        "UPDATE stocktakes SET blind = ?1 WHERE id = ?2",
        params![blind, id],
    )?;
    get(c, id)
}

fn touch(tx: &Connection, id: i64) -> Result<()> {
    tx.execute(
        "UPDATE stocktakes SET updated_at = ?1 WHERE id = ?2",
        params![now_ms(), id],
    )?;
    Ok(())
}

pub fn count(c: &mut Connection, v: &Value) -> Result<Line> {
    let id = need_id(v, "id")?;
    let article = need_id(v, "article_id")?;
    let loc = need_id(v, "location_id")?;
    let add = v.get("add").and_then(Value::as_bool).unwrap_or(false);
    let q = qty::from_value(v.get("qty").unwrap_or(&Value::Null), "qty", QTY_SCALE)?
        .ok_or_else(|| Error::required("qty"))?;
    if q < 0 {
        return Err(
            Error::new("negative", "the counted quantity must not be negative")
                .with("field", "qty"),
        );
    }
    let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let t = counting(&tx, id)?;
    let a = get_article(&tx, article)?;
    location(&tx, loc)?;
    if t.location_id.is_some_and(|l| l != loc)
        || t.category.as_ref().is_some_and(|k| *k != a.category)
    {
        return Err(Error::new(
            "stocktake_scope",
            format!("{} does not belong to stocktaking {}", a.number, t.number),
        )
        .with("number", a.number));
    }
    let one = |tx: &Connection| -> Result<Option<Line>> {
        Ok(lines(tx, &t, Some((article, loc)))?.pop())
    };
    let had = one(&tx)?
        .filter(|l| add && l.state != State::Recount)
        .and_then(|l| {
            l.counted
                .map(|_| (l.expected_milli + l.diff_milli, l.moves))
        });
    let total = match had {
        Some((_, moves)) if moves > 0 => {
            return Err(Error::new(
                "count_moved",
                format!(
                    "stock of {} was booked while it was being counted; count it again from the start",
                    a.number
                ),
            )
            .with("number", a.number));
        }
        Some((n, _)) => qty::from_value(
            &Value::String(qty::fmt(n.saturating_add(q), QTY_SCALE)),
            "qty",
            QTY_SCALE,
        )?
        .unwrap_or(0),
        None => q,
    };
    tx.execute(
        "INSERT INTO stocktake_lines (stocktake_id, article_id, location_id, expected, counted, counted_at, last_movement)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, (SELECT COALESCE(MAX(id), 0) FROM movements))
         ON CONFLICT (stocktake_id, article_id, location_id) DO UPDATE SET expected = excluded.expected, counted = excluded.counted,
           counted_at = excluded.counted_at, last_movement = excluded.last_movement, recount = 0, confirmed = 0",
        params![id, article, loc, stock::stock_at(&tx, article, loc)?, total, now_ms()],
    )?;
    touch(&tx, id)?;
    let l = one(&tx)?.ok_or_else(|| Error::not_found("article", article))?;
    tx.commit()?;
    Ok(l)
}

fn owner(c: &Connection, line: i64) -> Result<i64> {
    let id: i64 = c
        .query_row(
            "SELECT stocktake_id FROM stocktake_lines WHERE id = ?1",
            [line],
            |r| r.get(0),
        )
        .optional()?
        .ok_or_else(|| Error::not_found("stocktake_line", line))?;
    counting(c, id)?;
    Ok(id)
}

pub fn clear(c: &mut Connection, line: i64) -> Result<Detail> {
    let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let id = owner(&tx, line)?;
    tx.execute("DELETE FROM stocktake_lines WHERE id = ?1", [line])?;
    touch(&tx, id)?;
    tx.commit()?;
    detail(c, id)
}

pub fn set_recount(c: &mut Connection, line: i64, recount: bool) -> Result<Detail> {
    let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let id = owner(&tx, line)?;
    tx.execute(
        "UPDATE stocktake_lines SET recount = ?1, confirmed = 0 WHERE id = ?2",
        params![recount, line],
    )?;
    touch(&tx, id)?;
    tx.commit()?;
    detail(c, id)
}

fn must_recount(number: &str) -> Error {
    Error::new(
        "stocktake_recount",
        format!("{number} must be counted again before it can be booked"),
    )
    .with("number", number)
}

pub fn confirm(c: &mut Connection, id: i64, ids: &[i64], confirmed: bool) -> Result<Detail> {
    let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let t = counting(&tx, id)?;
    let known: BTreeMap<i64, Line> = lines(&tx, &t, None)?
        .into_iter()
        .filter_map(|l| l.line_id.map(|i| (i, l)))
        .collect();
    for i in ids {
        let l = known
            .get(i)
            .ok_or_else(|| Error::not_found("stocktake_line", i))?;
        if confirmed && !matches!(l.state, State::Difference | State::Moved) {
            if l.state == State::Same {
                continue;
            }
            return Err(must_recount(&l.number));
        }
        tx.execute(
            "UPDATE stocktake_lines SET confirmed = ?1 WHERE id = ?2",
            params![confirmed, i],
        )?;
    }
    touch(&tx, id)?;
    tx.commit()?;
    detail(c, id)
}

pub fn book(c: &mut Connection, id: i64, lang: &str) -> Result<Detail> {
    let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let t = counting(&tx, id)?;
    let all = lines(&tx, &t, None)?;
    if all.iter().all(|l| l.counted.is_none()) {
        return Err(Error::new(
            "stocktake_empty",
            "nothing has been counted yet",
        ));
    }
    let open = all.iter().any(|l| l.diff_milli != 0);
    if open && !all.iter().any(|l| l.confirmed && l.diff_milli != 0) {
        return Err(Error::new(
            "nothing_confirmed",
            "confirm at least one difference",
        ));
    }
    let now = now_ms();
    for l in &all {
        if let (true, Some(line)) = (l.confirmed && l.diff_milli != 0, l.line_id) {
            if !matches!(l.state, State::Difference | State::Moved) {
                return Err(must_recount(&l.number));
            }
            let mut m = MoveInput::new(Kind::Adjustment, l.article_id, 0)
                .from(l.location_id)
                .reason(if lang == "de" {
                    "Inventur"
                } else {
                    "Stocktake"
                });
            m.amount = Amount::Delta(l.diff_milli);
            m.reference = label(&t.number, &t.name);
            m.stocktake_line_id = Some(line);
            stock::record_in(&tx, &m, now)?;
        }
        tx.execute(
            "INSERT INTO stocktake_lines (stocktake_id, article_id, location_id, expected, price, currency) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT (stocktake_id, article_id, location_id) DO UPDATE SET price = excluded.price, currency = excluded.currency",
            params![id, l.article_id, l.location_id, l.expected_milli, l.price, l.currency],
        )?;
    }
    tx.execute(
        "UPDATE stocktakes SET status = 'booked', booked_at = ?1, updated_at = ?1 WHERE id = ?2",
        params![now, id],
    )?;
    tx.commit()?;
    detail(c, id)
}

pub fn delete(c: &mut Connection, id: i64) -> Result<()> {
    let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
    counting(&tx, id)?;
    tx.execute("DELETE FROM stocktake_lines WHERE stocktake_id = ?1", [id])?;
    tx.execute("DELETE FROM stocktakes WHERE id = ?1", [id])?;
    tx.commit()?;
    Ok(())
}

fn tr(lang: &str, k: &str) -> &'static str {
    let s = match k {
        "title" => ["Stocktaking", "Inventur"],
        "counting" => ["not booked yet", "noch nicht gebucht"],
        "booked" => ["Booked on", "Gebucht am"],
        "started" => ["Started on", "Begonnen am"],
        "category" => ["Category", "Kategorie"],
        "location" => ["Location", "Lagerort"],
        "bin" => ["Bin", "Fach"],
        "number" => ["Number", "Nummer"],
        "name" => ["Name", "Bezeichnung"],
        "expected" => ["Expected", "Soll"],
        "counted" => ["Counted", "Gezählt"],
        "difference" => ["Diff.", "Differenz"],
        "value" => ["Value", "Wert"],
        "state" => ["Status", "Status"],
        "sum" => ["Differences", "Differenzen"],
        "noCategory" => ["(no category)", "(ohne Kategorie)"],
        "s.uncounted" => ["not counted", "nicht gezählt"],
        "s.recount" => ["recount", "nachzählen"],
        "s.conflict" => ["recount", "nachzählen"],
        "s.same" => ["matches", "stimmt"],
        "s.moved" => ["open", "offen"],
        "s.difference" => ["open", "offen"],
        "s.booked" => ["booked", "gebucht"],
        "s.skipped" => ["not booked", "nicht gebucht"],
        "note" => [
            "Expected = booked stock at the moment the article was counted.",
            "Soll = gebuchter Bestand im Moment der Zählung.",
        ],
        _ => ["No entries.", "Keine Einträge."],
    };
    s[usize::from(lang == "de")]
}

fn state_id(s: State) -> &'static str {
    match s {
        State::Uncounted => "uncounted",
        State::Recount => "recount",
        State::Conflict => "conflict",
        State::Same => "same",
        State::Moved => "moved",
        State::Difference => "difference",
        State::Booked => "booked",
        State::Skipped => "skipped",
    }
}

pub fn export(c: &Connection, id: i64, o: &Output) -> Result<(PathBuf, usize)> {
    let d = detail(c, id)?;
    let t = &d.stocktake;
    let stem = format!("openparts-{}-{}", t.number.to_lowercase(), stamp(now_ms()));
    if !o.pdf {
        let at = |ms: Option<i64>| {
            ms.map(|m| crate::iso(m + o.offset_min * 60_000)[..16].replace('T', " "))
                .unwrap_or_default()
        };
        let rows: Vec<Vec<String>> = d
            .lines
            .iter()
            .map(|l| {
                vec![
                    t.number.clone(),
                    guard(&l.location),
                    guard(&l.bin),
                    guard(&l.number),
                    guard(&l.name),
                    guard(&l.unit),
                    num(l.expected),
                    l.counted.map(num).unwrap_or_default(),
                    l.difference.map(num).unwrap_or_default(),
                    l.value.map(|v| format!("{v:.2}")).unwrap_or_default(),
                    l.currency.clone(),
                    state_id(l.state).into(),
                    at(l.counted_at),
                ]
            })
            .collect();
        let bytes = csv_file(
            &[
                "stocktaking",
                "location",
                "bin",
                "number",
                "name",
                "unit",
                "expected",
                "counted",
                "difference",
                "value",
                "currency",
                "status",
                "counted_at",
            ],
            &rows,
            o.delimiter,
        )?;
        return Ok((write_new(&o.dir, &stem, "csv", &bytes)?, rows.len()));
    }
    let lang = o.lang.as_str();
    let s = |k: &str| tr(lang, k).to_string();
    let day = |ms: i64| fmt_date(ms + o.offset_min * 60_000, lang);
    let mut w = Writer::new();
    let title = format!("{} {}", s("title"), label(&t.number, &t.name));
    let mut sub = Vec::new();
    if let Some(l) = &t.location {
        sub.push(format!("{}: {l}", s("location")));
    }
    if let Some(k) = &t.category {
        sub.push(format!(
            "{}: {}",
            s("category"),
            if k.is_empty() {
                s("noCategory")
            } else {
                k.clone()
            }
        ));
    }
    sub.push(format!("{} {}", s("started"), day(t.created_at)));
    sub.push(match t.booked_at {
        Some(b) => format!("{} {}", s("booked"), day(b)),
        None => s("counting"),
    });
    w.title(&title, &sub.join(" · "));
    w.note(&s("note"));
    let mut sums: BTreeMap<&str, (f64, f64)> = BTreeMap::new();
    for l in &d.lines {
        if let Some(v) = l.value {
            let e = sums.entry(&l.currency).or_default();
            if v < 0.0 {
                e.0 += v;
            } else {
                e.1 += v;
            }
        }
    }
    let total: Vec<String> = sums
        .iter()
        .map(|(cur, (minus, plus))| {
            format!(
                "{cur} {} / +{}",
                crate::fmt_num(*minus, 2, lang),
                crate::fmt_num(*plus, 2, lang)
            )
        })
        .collect();
    if !total.is_empty() {
        w.note(&format!("{}: {}", s("sum"), total.join(" · ")));
    }
    w.heading(&s("title"));
    let rows: Vec<Vec<String>> = d
        .lines
        .iter()
        .map(|l| {
            let q = |v: Option<f64>| v.map(|v| fmt_qty(v, lang)).unwrap_or_else(|| "–".into());
            vec![
                format!("{} {}", l.location, l.bin).trim().to_string(),
                l.number.clone(),
                l.name.clone(),
                q(Some(l.expected)),
                q(l.counted),
                q(l.difference),
                l.value
                    .map(|v| fmt_money(v, &l.currency, lang))
                    .unwrap_or_else(|| "–".into()),
                s(&format!("s.{}", state_id(l.state))),
            ]
        })
        .collect();
    w.table(
        &[
            (76.0, false),
            (62.0, false),
            (103.28, false),
            (46.0, true),
            (46.0, true),
            (48.0, true),
            (62.0, true),
            (56.0, false),
        ],
        &[
            s("location"),
            s("number"),
            s("name"),
            s("expected"),
            s("counted"),
            s("difference"),
            s("value"),
            s("state"),
        ],
        &rows,
        &s("none"),
    );
    let bytes = w.finish(&title, lang);
    Ok((write_new(&o.dir, &stem, "pdf", &bytes)?, rows.len()))
}
