use crate::qty::{self, MONEY_SCALE, QTY_SCALE};
use crate::{ean, now_ms, Error, Result};
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::Serialize;
use serde_json::{json, Value};

#[derive(Debug, Clone, Serialize)]
pub struct Article {
    pub id: i64,
    pub number: String,
    pub name: String,
    pub category: String,
    pub manufacturer: String,
    pub manufacturer_number: String,
    pub supplier_id: Option<i64>,
    pub supplier: Option<String>,
    pub supplier_number: String,
    pub unit: String,
    pub location_id: Option<i64>,
    pub location: Option<String>,
    pub bin: String,
    pub min_stock: f64,
    pub price: Option<f64>,
    pub currency: String,
    pub barcode: Option<String>,
    pub notes: String,
    pub archived: bool,
    pub created_at: i64,
    pub updated_at: i64,
    pub stock: f64,
    pub low: bool,
    pub gtin: Option<String>,
    pub on_order: f64,
    pub attachments: i64,
}

const ARTICLE_SELECT: &str = "SELECT a.id, a.number, a.name, a.category, a.manufacturer, a.manufacturer_number,
  a.supplier_id, s.name, a.supplier_number, a.unit, a.location_id, l.code, a.bin, a.min_stock, a.price, a.currency,
  a.barcode, a.notes, a.archived, a.created_at, a.updated_at,
  (SELECT COALESCE(SUM(qty), 0) FROM stock WHERE article_id = a.id), a.gtin,
  (SELECT COALESCE(SUM(ol.qty - ol.received), 0) FROM order_lines ol JOIN purchase_orders po ON po.id = ol.order_id
     WHERE ol.article_id = a.id AND po.status IN ('ordered', 'partial') AND ol.qty > ol.received),
  (SELECT count(*) FROM attachments x WHERE x.article_id = a.id)
  FROM articles a
  LEFT JOIN suppliers s ON s.id = a.supplier_id
  LEFT JOIN locations l ON l.id = a.location_id";

fn article_row(r: &Row) -> rusqlite::Result<Article> {
    let min: i64 = r.get(13)?;
    let total: i64 = r.get(21)?;
    Ok(Article {
        id: r.get(0)?,
        number: r.get(1)?,
        name: r.get(2)?,
        category: r.get(3)?,
        manufacturer: r.get(4)?,
        manufacturer_number: r.get(5)?,
        supplier_id: r.get(6)?,
        supplier: r.get(7)?,
        supplier_number: r.get(8)?,
        unit: r.get(9)?,
        location_id: r.get(10)?,
        location: r.get(11)?,
        bin: r.get(12)?,
        min_stock: qty::to_f64(min, QTY_SCALE),
        price: r
            .get::<_, Option<i64>>(14)?
            .map(|p| qty::to_f64(p, MONEY_SCALE)),
        currency: r.get(15)?,
        barcode: r.get(16)?,
        notes: r.get(17)?,
        archived: r.get::<_, i64>(18)? != 0,
        created_at: r.get(19)?,
        updated_at: r.get(20)?,
        stock: qty::to_f64(total, QTY_SCALE),
        low: min > 0 && total < min,
        gtin: r.get(22)?,
        on_order: qty::to_f64(r.get(23)?, QTY_SCALE),
        attachments: r.get(24)?,
    })
}

#[derive(Debug, Default, Clone)]
pub struct Filter {
    pub q: String,
    pub category: Option<String>,
    pub location_id: Option<i64>,
    pub supplier_id: Option<i64>,
    pub low: bool,
    pub archived: bool,
}

pub fn list_articles(c: &Connection, f: &Filter) -> Result<Vec<Article>> {
    let mut sql = format!("{ARTICLE_SELECT} WHERE a.archived = ?1");
    let mut args: Vec<Value> = vec![json!(f.archived as i64)];
    let q = f.q.trim();
    if !q.is_empty() {
        args.push(json!(format!(
            "%{}%",
            q.replace('\\', "\\\\")
                .replace('%', "\\%")
                .replace('_', "\\_")
        )));
        let n = args.len();
        sql += &format!(
            " AND (a.number LIKE ?{n} ESCAPE '\\' OR a.name LIKE ?{n} ESCAPE '\\' OR a.manufacturer LIKE ?{n} ESCAPE '\\'
              OR a.manufacturer_number LIKE ?{n} ESCAPE '\\' OR a.supplier_number LIKE ?{n} ESCAPE '\\'
              OR a.barcode LIKE ?{n} ESCAPE '\\' OR a.gtin LIKE ?{n} ESCAPE '\\' OR a.category LIKE ?{n} ESCAPE '\\' OR a.notes LIKE ?{n} ESCAPE '\\')"
        );
    }
    if let Some(cat) = &f.category {
        args.push(json!(cat));
        sql += &format!(" AND a.category = ?{}", args.len());
    }
    if let Some(l) = f.location_id {
        args.push(json!(l));
        let n = args.len();
        sql += &format!(
            " AND (a.location_id = ?{n} OR EXISTS (SELECT 1 FROM stock x WHERE x.article_id = a.id AND x.location_id = ?{n} AND x.qty > 0))"
        );
    }
    if let Some(s) = f.supplier_id {
        args.push(json!(s));
        sql += &format!(" AND a.supplier_id = ?{}", args.len());
    }
    if f.low {
        sql += " AND a.min_stock > 0 AND (SELECT COALESCE(SUM(qty), 0) FROM stock WHERE article_id = a.id) < a.min_stock";
    }
    sql += " ORDER BY a.number COLLATE NOCASE";
    let mut st = c.prepare(&sql)?;
    let params: Vec<Box<dyn rusqlite::ToSql>> = args
        .into_iter()
        .map(|v| -> Box<dyn rusqlite::ToSql> {
            match v {
                Value::String(s) => Box::new(s),
                Value::Number(n) => Box::new(n.as_i64().unwrap_or(0)),
                _ => Box::new(rusqlite::types::Null),
            }
        })
        .collect();
    let rows = st
        .query_map(rusqlite::params_from_iter(params.iter()), article_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

pub fn get_article(c: &Connection, id: i64) -> Result<Article> {
    c.query_row(
        &format!("{ARTICLE_SELECT} WHERE a.id = ?1"),
        [id],
        article_row,
    )
    .optional()?
    .ok_or_else(|| Error::not_found("article", id))
}

pub fn find_by_number(c: &Connection, number: &str) -> Result<Option<Article>> {
    Ok(c.query_row(
        &format!("{ARTICLE_SELECT} WHERE a.number = ?1"),
        [number.trim()],
        article_row,
    )
    .optional()?)
}

pub fn find_by_barcode(c: &Connection, code: &str) -> Result<Option<Article>> {
    Ok(c.query_row(
        &format!("{ARTICLE_SELECT} WHERE a.barcode = ?1"),
        [code],
        article_row,
    )
    .optional()?)
}

pub fn find_by_gtin(c: &Connection, gtin: &str) -> Result<Option<Article>> {
    Ok(c.query_row(
        &format!("{ARTICLE_SELECT} WHERE a.gtin = ?1"),
        [gtin],
        article_row,
    )
    .optional()?)
}

pub fn find_code(c: &Connection, code: &str) -> Result<Option<Article>> {
    let code = code.trim().trim_matches(|ch: char| ch.is_control());
    if code.is_empty() {
        return Ok(None);
    }
    let by = |col: &str, v: &str| -> Result<Option<Article>> {
        Ok(c.query_row(
            &format!("{ARTICLE_SELECT} WHERE a.{col} = ?1"),
            [v],
            article_row,
        )
        .optional()?)
    };
    if let Some(a) = by("barcode", code)? {
        return Ok(Some(a));
    }
    let numeric = code.bytes().all(|b| b.is_ascii_digit());
    let gtin = match code.len() {
        8 | 13 if numeric => Some(ean::validate(code).map(|(_, g)| g)),
        12 if numeric => Some(ean::validate(&format!("0{code}")).map(|(_, g)| g)),
        _ => None,
    };
    if let Some(Ok(g)) = &gtin {
        if let Some(a) = by("gtin", g)? {
            return Ok(Some(a));
        }
    }
    if let Some(a) = find_by_number(c, code)? {
        return Ok(Some(a));
    }
    match gtin {
        Some(Err(e)) if code.len() != 12 => Err(e),
        _ => Ok(None),
    }
}

pub fn text(v: &Value, key: &str, max: usize) -> Result<String> {
    let s = match v.get(key) {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.trim().to_string(),
        Some(Value::Number(n)) => n.to_string(),
        Some(_) => return Err(Error::invalid(key, format!("{key}: expected text"))),
    };
    check_text(key, &s, max, key == "notes")?;
    Ok(s)
}

pub fn check_text(key: &str, s: &str, max: usize, multiline: bool) -> Result<()> {
    if s.chars().count() > max {
        return Err(
            Error::new("too_long", format!("{key}: at most {max} characters"))
                .with("field", key)
                .with("max", max),
        );
    }
    if s.chars()
        .any(|ch| ch.is_control() && !(multiline && (ch == '\n' || ch == '\t' || ch == '\r')))
    {
        return Err(Error::invalid(
            key,
            format!("{key}: control characters are not allowed"),
        ));
    }
    Ok(())
}

fn opt_id(v: &Value, key: &str) -> Result<Option<i64>> {
    match v.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Number(n)) => n
            .as_i64()
            .map(Some)
            .ok_or_else(|| Error::invalid(key, format!("{key}: expected an id"))),
        Some(Value::String(s)) if s.is_empty() => Ok(None),
        Some(Value::String(s)) => s
            .parse()
            .map(Some)
            .map_err(|_| Error::invalid(key, format!("{key}: expected an id"))),
        _ => Err(Error::invalid(key, format!("{key}: expected an id"))),
    }
}

pub fn currency(s: &str) -> Result<String> {
    let s = s.trim().to_ascii_uppercase();
    match s.as_str() {
        "" => Ok("CHF".into()),
        "CHF" | "EUR" => Ok(s),
        _ => Err(
            Error::new("currency", format!("currency must be CHF or EUR, not {s}"))
                .with("field", "currency")
                .with("value", s),
        ),
    }
}

#[derive(Debug, Clone, Default)]
pub struct ArticleInput {
    pub number: String,
    pub name: String,
    pub category: String,
    pub manufacturer: String,
    pub manufacturer_number: String,
    pub supplier_id: Option<i64>,
    pub supplier_number: String,
    pub unit: String,
    pub location_id: Option<i64>,
    pub bin: String,
    pub min_stock: i64,
    pub price: Option<i64>,
    pub currency: String,
    pub barcode: Option<String>,
    pub notes: String,
    pub gtin: Option<String>,
}

pub fn gtin_input(s: &str) -> Result<Option<String>> {
    let t: String = s.chars().filter(|c| !matches!(c, ' ' | '-')).collect();
    if t.is_empty() {
        return Ok(None);
    }
    Ok(Some(ean::validate(&t)?.1))
}

impl ArticleInput {
    pub fn from_json(v: &Value) -> Result<ArticleInput> {
        let number = text(v, "number", 64)?;
        let name = text(v, "name", 200)?;
        if number.is_empty() {
            return Err(Error::required("number"));
        }
        if name.is_empty() {
            return Err(Error::required("name"));
        }
        let min_stock = qty::from_value(
            v.get("min_stock").unwrap_or(&Value::Null),
            "min_stock",
            qty::QTY_SCALE,
        )?
        .unwrap_or(0);
        if min_stock < 0 {
            return Err(Error::new("negative", "min_stock: must not be negative")
                .with("field", "min_stock"));
        }
        let price = qty::from_value(v.get("price").unwrap_or(&Value::Null), "price", MONEY_SCALE)?;
        if price.is_some_and(|p| p < 0) {
            return Err(
                Error::new("negative", "price: must not be negative").with("field", "price")
            );
        }
        let unit = text(v, "unit", 16)?;
        let barcode = text(v, "barcode", 128)?;
        Ok(ArticleInput {
            number,
            name,
            category: text(v, "category", 100)?,
            manufacturer: text(v, "manufacturer", 100)?,
            manufacturer_number: text(v, "manufacturer_number", 100)?,
            supplier_id: opt_id(v, "supplier_id")?,
            supplier_number: text(v, "supplier_number", 100)?,
            unit: if unit.is_empty() { "pcs".into() } else { unit },
            location_id: opt_id(v, "location_id")?,
            bin: text(v, "bin", 64)?,
            min_stock,
            price,
            currency: currency(&text(v, "currency", 8)?)?,
            barcode: (!barcode.is_empty()).then_some(barcode),
            notes: text(v, "notes", 4000)?,
            gtin: gtin_input(&text(v, "gtin", 32)?)?,
        })
    }
}

fn duplicate(c: &Connection, a: &ArticleInput, id: Option<i64>) -> Result<()> {
    let other: Option<i64> = c
        .query_row(
            "SELECT id FROM articles WHERE number = ?1 AND id IS NOT ?2",
            params![a.number, id],
            |r| r.get(0),
        )
        .optional()?;
    if other.is_some() {
        return Err(Error::new(
            "duplicate",
            format!("article number {} already exists", a.number),
        )
        .with("field", "number")
        .with("value", a.number.clone()));
    }
    if let Some(b) = &a.barcode {
        let other: Option<String> = c
            .query_row(
                "SELECT number FROM articles WHERE barcode = ?1 AND id IS NOT ?2",
                params![b, id],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(n) = other {
            return Err(Error::new(
                "duplicate_barcode",
                format!("barcode {b} is already used by {n}"),
            )
            .with("field", "barcode")
            .with("value", b.clone())
            .with("other", n));
        }
    }
    if let Some(g) = &a.gtin {
        let other: Option<String> = c
            .query_row(
                "SELECT number FROM articles WHERE gtin = ?1 AND id IS NOT ?2",
                params![g, id],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(n) = other {
            return Err(
                Error::new("duplicate_gtin", format!("GTIN {g} is already used by {n}"))
                    .with("field", "gtin")
                    .with("value", g.clone())
                    .with("other", n),
            );
        }
    }
    for (key, table, v) in [
        ("supplier_id", "suppliers", a.supplier_id),
        ("location_id", "locations", a.location_id),
    ] {
        if let Some(x) = v {
            let ok: bool = c.query_row(
                &format!("SELECT EXISTS (SELECT 1 FROM {table} WHERE id = ?1)"),
                [x],
                |r| r.get(0),
            )?;
            if !ok {
                return Err(Error::not_found(&key[..key.len() - 3], x));
            }
        }
    }
    Ok(())
}

pub fn insert_article(c: &Connection, a: &ArticleInput) -> Result<i64> {
    duplicate(c, a, None)?;
    let now = now_ms();
    c.execute(
        "INSERT INTO articles (number, name, category, manufacturer, manufacturer_number, supplier_id, supplier_number, unit,
          location_id, bin, min_stock, price, currency, barcode, notes, created_at, updated_at, gtin)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?16, ?17)",
        params![a.number, a.name, a.category, a.manufacturer, a.manufacturer_number, a.supplier_id, a.supplier_number,
            a.unit, a.location_id, a.bin, a.min_stock, a.price, a.currency, a.barcode, a.notes, now, a.gtin],
    )?;
    let id = c.last_insert_rowid();
    sync_main_supplier(c, id, a)?;
    Ok(id)
}

fn sync_main_supplier(c: &Connection, id: i64, a: &ArticleInput) -> Result<()> {
    if let Some(s) = a.supplier_id {
        c.execute(
            "INSERT INTO supplier_articles (article_id, supplier_id, supplier_number, currency) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (article_id, supplier_id) DO UPDATE SET supplier_number = excluded.supplier_number",
            params![id, s, a.supplier_number, a.currency],
        )?;
    }
    Ok(())
}

pub fn update_article(c: &Connection, id: i64, a: &ArticleInput) -> Result<()> {
    duplicate(c, a, Some(id))?;
    let n = c.execute(
        "UPDATE articles SET number = ?1, name = ?2, category = ?3, manufacturer = ?4, manufacturer_number = ?5,
          supplier_id = ?6, supplier_number = ?7, unit = ?8, location_id = ?9, bin = ?10, min_stock = ?11, price = ?12,
          currency = ?13, barcode = ?14, notes = ?15, updated_at = ?16, gtin = ?18 WHERE id = ?17",
        params![a.number, a.name, a.category, a.manufacturer, a.manufacturer_number, a.supplier_id, a.supplier_number,
            a.unit, a.location_id, a.bin, a.min_stock, a.price, a.currency, a.barcode, a.notes, now_ms(), id, a.gtin],
    )?;
    if n == 0 {
        return Err(Error::not_found("article", id));
    }
    sync_main_supplier(c, id, a)
}

pub fn save_article(c: &mut Connection, v: &Value) -> Result<Article> {
    let a = ArticleInput::from_json(v)?;
    let tx = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let id = match opt_id(v, "id")? {
        Some(id) => {
            update_article(&tx, id, &a)?;
            id
        }
        None => insert_article(&tx, &a)?,
    };
    tx.commit()?;
    get_article(c, id)
}

pub fn set_archived(c: &Connection, id: i64, archived: bool) -> Result<Article> {
    if c.execute(
        "UPDATE articles SET archived = ?1, updated_at = ?2 WHERE id = ?3",
        params![archived as i64, now_ms(), id],
    )? == 0
    {
        return Err(Error::not_found("article", id));
    }
    get_article(c, id)
}

pub fn delete_article(c: &mut Connection, id: i64) -> Result<()> {
    let tx = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let a = get_article(&tx, id)?;
    let moves: i64 = tx.query_row(
        "SELECT count(*) FROM movements WHERE article_id = ?1",
        [id],
        |r| r.get(0),
    )?;
    if moves > 0 {
        return Err(Error::new(
            "has_movements",
            format!(
                "{} has {moves} stock movements and cannot be deleted; archive it instead",
                a.number
            ),
        )
        .with("count", moves)
        .with("number", a.number));
    }
    let (lines, files): (i64, i64) = tx.query_row(
        "SELECT (SELECT count(*) FROM order_lines WHERE article_id = ?1), (SELECT count(*) FROM attachments WHERE article_id = ?1)",
        [id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    if lines > 0 || files > 0 {
        return Err(Error::new(
            "article_in_use",
            format!(
                "{} is used by {lines} order lines and has {files} attachments; archive it instead",
                a.number
            ),
        )
        .with("number", a.number)
        .with("orders", lines)
        .with("files", files));
    }
    let lists: i64 = tx.query_row(
        "SELECT (SELECT count(*) FROM pick_lines WHERE article_id = ?1) + (SELECT count(*) FROM stocktake_lines WHERE article_id = ?1)",
        [id],
        |r| r.get(0),
    )?;
    if lists > 0 {
        return Err(Error::new(
            "article_in_lists",
            format!(
                "{} is on {lists} pick list or stocktaking lines; archive it instead",
                a.number
            ),
        )
        .with("number", a.number)
        .with("count", lists));
    }
    tx.execute("DELETE FROM supplier_articles WHERE article_id = ?1", [id])?;
    tx.execute("DELETE FROM stock WHERE article_id = ?1", [id])?;
    tx.execute("DELETE FROM articles WHERE id = ?1", [id])?;
    tx.commit()?;
    Ok(())
}

#[derive(Debug, Clone, Serialize)]
pub struct Location {
    pub id: i64,
    pub code: String,
    pub name: String,
    pub notes: String,
    pub articles: i64,
    pub movements: i64,
}

pub fn list_locations(c: &Connection) -> Result<Vec<Location>> {
    let mut st = c.prepare(
        "SELECT l.id, l.code, l.name, l.notes,
           (SELECT count(*) FROM stock s WHERE s.location_id = l.id AND s.qty > 0),
           (SELECT count(*) FROM movements m WHERE m.from_location_id = l.id OR m.to_location_id = l.id)
         FROM locations l ORDER BY l.code COLLATE NOCASE",
    )?;
    let rows = st
        .query_map([], |r| {
            Ok(Location {
                id: r.get(0)?,
                code: r.get(1)?,
                name: r.get(2)?,
                notes: r.get(3)?,
                articles: r.get(4)?,
                movements: r.get(5)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(rows)
}

pub fn location_by_code(c: &Connection, code: &str) -> Result<Option<i64>> {
    Ok(c.query_row(
        "SELECT id FROM locations WHERE code = ?1",
        [code.trim()],
        |r| r.get(0),
    )
    .optional()?)
}

pub fn save_location(c: &Connection, v: &Value) -> Result<i64> {
    let code = text(v, "code", 64)?;
    if code.is_empty() {
        return Err(Error::required("code"));
    }
    let name = text(v, "name", 200)?;
    let notes = text(v, "notes", 4000)?;
    let id = opt_id(v, "id")?;
    let other: Option<i64> = c
        .query_row(
            "SELECT id FROM locations WHERE code = ?1 AND id IS NOT ?2",
            params![code, id],
            |r| r.get(0),
        )
        .optional()?;
    if other.is_some() {
        return Err(
            Error::new("duplicate", format!("location {code} already exists"))
                .with("field", "code")
                .with("value", code),
        );
    }
    match id {
        Some(id) => {
            if c.execute(
                "UPDATE locations SET code = ?1, name = ?2, notes = ?3 WHERE id = ?4",
                params![code, name, notes, id],
            )? == 0
            {
                return Err(Error::not_found("location", id));
            }
            Ok(id)
        }
        None => {
            c.execute(
                "INSERT INTO locations (code, name, notes) VALUES (?1, ?2, ?3)",
                params![code, name, notes],
            )?;
            Ok(c.last_insert_rowid())
        }
    }
}

pub fn delete_location(c: &mut Connection, id: i64) -> Result<()> {
    let tx = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let (moves, defaults): (i64, i64) = tx.query_row(
        "SELECT (SELECT count(*) FROM movements WHERE from_location_id = ?1 OR to_location_id = ?1),
                (SELECT count(*) FROM articles WHERE location_id = ?1)",
        [id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    if moves > 0 || defaults > 0 {
        return Err(Error::new(
            "in_use",
            format!("the location is used by {moves} movements and {defaults} articles"),
        )
        .with("movements", moves)
        .with("articles", defaults));
    }
    let takes: i64 = tx.query_row(
        "SELECT (SELECT count(*) FROM stocktakes WHERE location_id = ?1) + (SELECT count(*) FROM stocktake_lines WHERE location_id = ?1)",
        [id],
        |r| r.get(0),
    )?;
    if takes > 0 {
        return Err(Error::new(
            "location_in_stocktake",
            "the location is used by a stocktaking",
        ));
    }
    tx.execute("DELETE FROM stock WHERE location_id = ?1 AND qty = 0", [id])?;
    if tx.execute("DELETE FROM locations WHERE id = ?1", [id])? == 0 {
        return Err(Error::not_found("location", id));
    }
    tx.commit()?;
    Ok(())
}

#[derive(Debug, Clone, Serialize)]
pub struct Supplier {
    pub id: i64,
    pub name: String,
    pub contact: String,
    pub email: String,
    pub phone: String,
    pub website: String,
    pub notes: String,
    pub articles: i64,
    pub customer_number: String,
    pub orders: i64,
}

pub fn list_suppliers(c: &Connection) -> Result<Vec<Supplier>> {
    let mut st = c.prepare(
        "SELECT s.id, s.name, s.contact, s.email, s.phone, s.website, s.notes,
           (SELECT count(DISTINCT a.id) FROM articles a WHERE a.supplier_id = s.id
              OR EXISTS (SELECT 1 FROM supplier_articles x WHERE x.article_id = a.id AND x.supplier_id = s.id)),
           s.customer_number,
           (SELECT count(*) FROM purchase_orders o WHERE o.supplier_id = s.id)
         FROM suppliers s ORDER BY s.name COLLATE NOCASE",
    )?;
    let rows = st
        .query_map([], |r| {
            Ok(Supplier {
                id: r.get(0)?,
                name: r.get(1)?,
                contact: r.get(2)?,
                email: r.get(3)?,
                phone: r.get(4)?,
                website: r.get(5)?,
                notes: r.get(6)?,
                articles: r.get(7)?,
                customer_number: r.get(8)?,
                orders: r.get(9)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(rows)
}

pub fn supplier_by_name(c: &Connection, name: &str) -> Result<Option<i64>> {
    Ok(c.query_row(
        "SELECT id FROM suppliers WHERE name = ?1",
        [name.trim()],
        |r| r.get(0),
    )
    .optional()?)
}

pub fn save_supplier(c: &Connection, v: &Value) -> Result<i64> {
    let name = text(v, "name", 200)?;
    if name.is_empty() {
        return Err(Error::required("name"));
    }
    let f = [
        text(v, "contact", 200)?,
        text(v, "email", 200)?,
        text(v, "phone", 100)?,
        text(v, "website", 300)?,
        text(v, "notes", 4000)?,
        text(v, "customer_number", 100)?,
    ];
    let id = opt_id(v, "id")?;
    let other: Option<i64> = c
        .query_row(
            "SELECT id FROM suppliers WHERE name = ?1 AND id IS NOT ?2",
            params![name, id],
            |r| r.get(0),
        )
        .optional()?;
    if other.is_some() {
        return Err(
            Error::new("duplicate", format!("supplier {name} already exists"))
                .with("field", "name")
                .with("value", name),
        );
    }
    match id {
        Some(id) => {
            if c.execute(
                "UPDATE suppliers SET name = ?1, contact = ?2, email = ?3, phone = ?4, website = ?5, notes = ?6, customer_number = ?8 WHERE id = ?7",
                params![name, f[0], f[1], f[2], f[3], f[4], id, f[5]],
            )? == 0
            {
                return Err(Error::not_found("supplier", id));
            }
            Ok(id)
        }
        None => {
            c.execute(
                "INSERT INTO suppliers (name, contact, email, phone, website, notes, customer_number) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![name, f[0], f[1], f[2], f[3], f[4], f[5]],
            )?;
            Ok(c.last_insert_rowid())
        }
    }
}

pub fn delete_supplier(c: &Connection, id: i64) -> Result<()> {
    let (n, orders): (i64, i64) = c.query_row(
        "SELECT (SELECT count(*) FROM articles WHERE supplier_id = ?1) + (SELECT count(*) FROM supplier_articles WHERE supplier_id = ?1),
                (SELECT count(*) FROM purchase_orders WHERE supplier_id = ?1)",
        [id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    if orders > 0 {
        return Err(Error::new(
            "supplier_has_orders",
            format!("the supplier has {orders} purchase orders and cannot be deleted"),
        )
        .with("count", orders));
    }
    if n > 0 {
        return Err(
            Error::new("in_use", format!("the supplier is used by {n} articles"))
                .with("articles", n)
                .with("movements", 0),
        );
    }
    if c.execute("DELETE FROM suppliers WHERE id = ?1", [id])? == 0 {
        return Err(Error::not_found("supplier", id));
    }
    Ok(())
}

pub fn categories(c: &Connection) -> Result<Vec<Value>> {
    let mut st = c.prepare(
        "SELECT category, count(*) FROM articles WHERE archived = 0 AND category <> '' GROUP BY category ORDER BY category COLLATE NOCASE",
    )?;
    let rows = st
        .query_map([], |r| {
            Ok(json!({ "name": r.get::<_, String>(0)?, "count": r.get::<_, i64>(1)? }))
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(rows)
}
