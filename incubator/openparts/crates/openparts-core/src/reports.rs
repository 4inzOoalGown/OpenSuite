use crate::csvio::{guard, num, write_new};
use crate::pdf::{self, Page};
use crate::qty::{self, QTY_SCALE};
use crate::{fmt_date, fmt_money, fmt_qty, now_ms, stamp, Error, Result};
use rusqlite::{params, Connection};
use serde::Serialize;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize)]
pub struct ValueRow {
    pub group: String,
    pub label: String,
    pub currency: Option<String>,
    pub value: f64,
    pub articles: i64,
    pub unpriced: i64,
}

fn money(v: i64) -> f64 {
    (v as f64 / 1000.0).round() / 100.0
}

pub fn value_by(c: &Connection, by_location: bool) -> Result<Vec<ValueRow>> {
    let (key, label, join) = if by_location {
        (
            "l.code",
            "l.name",
            "JOIN locations l ON l.id = s.location_id",
        )
    } else {
        ("a.category", "''", "")
    };
    let mut st = c.prepare(&format!(
        "SELECT {key}, {label}, CASE WHEN a.price IS NULL THEN NULL ELSE a.currency END AS cur,
           COALESCE(SUM(s.qty * a.price), 0), count(DISTINCT a.id)
         FROM stock s JOIN articles a ON a.id = s.article_id {join}
         WHERE s.qty > 0 AND a.archived = 0
         GROUP BY {key}, cur ORDER BY {key} COLLATE NOCASE, cur IS NULL, cur"
    ))?;
    let rows = st
        .query_map([], |r| {
            let cur: Option<String> = r.get(2)?;
            let n: i64 = r.get(4)?;
            Ok(ValueRow {
                group: r.get(0)?,
                label: r.get(1)?,
                value: money(r.get(3)?),
                articles: n,
                unpriced: if cur.is_none() { n } else { 0 },
                currency: cur,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(rows)
}

#[derive(Debug, Clone, Serialize)]
pub struct LowRow {
    pub id: i64,
    pub number: String,
    pub name: String,
    pub unit: String,
    pub supplier: Option<String>,
    pub stock: f64,
    pub min_stock: f64,
    pub on_order: f64,
    pub shortfall: f64,
    pub after_orders: f64,
    pub covered: bool,
}

pub fn low(c: &Connection) -> Result<Vec<LowRow>> {
    let mut st = c.prepare(
        "SELECT a.id, a.number, a.name, a.unit, s.name, a.min_stock,
           (SELECT COALESCE(SUM(qty), 0) FROM stock WHERE article_id = a.id) AS st,
           (SELECT COALESCE(SUM(ol.qty - ol.received), 0) FROM order_lines ol JOIN purchase_orders po ON po.id = ol.order_id
              WHERE ol.article_id = a.id AND po.status IN ('ordered', 'partial') AND ol.qty > ol.received)
         FROM articles a LEFT JOIN suppliers s ON s.id = a.supplier_id
         WHERE a.archived = 0 AND a.min_stock > 0 AND st < a.min_stock
         ORDER BY a.number COLLATE NOCASE",
    )?;
    let rows = st
        .query_map([], |r| {
            let min: i64 = r.get(5)?;
            let stock: i64 = r.get(6)?;
            let ord: i64 = r.get(7)?;
            let after = (min - stock - ord).max(0);
            Ok(LowRow {
                id: r.get(0)?,
                number: r.get(1)?,
                name: r.get(2)?,
                unit: r.get(3)?,
                supplier: r.get(4)?,
                stock: qty::to_f64(stock, QTY_SCALE),
                min_stock: qty::to_f64(min, QTY_SCALE),
                on_order: qty::to_f64(ord, QTY_SCALE),
                shortfall: qty::to_f64(min - stock, QTY_SCALE),
                after_orders: qty::to_f64(after, QTY_SCALE),
                covered: after == 0,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(rows)
}

#[derive(Debug, Clone, Serialize)]
pub struct MoveRow {
    pub id: i64,
    pub number: String,
    pub name: String,
    pub unit: String,
    pub receipts: f64,
    pub issues: f64,
    pub adjustments: f64,
    pub transfers: i64,
    pub net: f64,
    pub count: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Movements {
    pub from_ms: i64,
    pub to_ms: i64,
    pub count: i64,
    pub by_kind: Vec<(String, i64)>,
    pub rows: Vec<MoveRow>,
}

pub fn movements(c: &Connection, from: i64, to: i64) -> Result<Movements> {
    if to <= from {
        return Err(
            Error::new("period", "the end of the period must be after its start")
                .with("field", "to"),
        );
    }
    let mut st = c.prepare(
        "SELECT a.id, a.number, a.name, a.unit,
           SUM(CASE WHEN m.kind = 'receipt' THEN m.qty ELSE 0 END),
           SUM(CASE WHEN m.kind = 'issue' THEN m.qty ELSE 0 END),
           SUM(CASE WHEN m.kind = 'adjustment' THEN CASE WHEN m.to_location_id IS NULL THEN -m.qty ELSE m.qty END ELSE 0 END),
           SUM(m.kind = 'transfer'), count(*)
         FROM movements m JOIN articles a ON a.id = m.article_id
         WHERE m.at >= ?1 AND m.at < ?2 GROUP BY a.id ORDER BY a.number COLLATE NOCASE",
    )?;
    let rows: Vec<MoveRow> = st
        .query_map(params![from, to], |r| {
            let rc: i64 = r.get(4)?;
            let is: i64 = r.get(5)?;
            let ad: i64 = r.get(6)?;
            Ok(MoveRow {
                id: r.get(0)?,
                number: r.get(1)?,
                name: r.get(2)?,
                unit: r.get(3)?,
                receipts: qty::to_f64(rc, QTY_SCALE),
                issues: qty::to_f64(is, QTY_SCALE),
                adjustments: qty::to_f64(ad, QTY_SCALE),
                transfers: r.get(7)?,
                net: qty::to_f64(rc - is + ad, QTY_SCALE),
                count: r.get(8)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    let mut k = c.prepare(
        "SELECT kind, count(*) FROM movements WHERE at >= ?1 AND at < ?2 GROUP BY kind ORDER BY kind",
    )?;
    let by_kind: Vec<(String, i64)> = k
        .query_map(params![from, to], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(Movements {
        from_ms: from,
        to_ms: to,
        count: by_kind.iter().map(|x| x.1).sum(),
        by_kind,
        rows,
    })
}

#[derive(Debug, Clone, Serialize)]
pub struct SlowRow {
    pub id: i64,
    pub number: String,
    pub name: String,
    pub unit: String,
    pub stock: f64,
    pub last_issue: Option<i64>,
    pub last_movement: Option<i64>,
    pub value: Option<f64>,
    pub currency: String,
}

pub fn slow(c: &Connection, days: i64, now: i64) -> Result<Vec<SlowRow>> {
    if !(1..=3650).contains(&days) {
        return Err(
            Error::new("out_of_range", "days must be between 1 and 3650")
                .with("field", "days")
                .with("min", 1)
                .with("max", 3650),
        );
    }
    let cutoff = now - days * 86_400_000;
    let mut st = c.prepare(
        "SELECT a.id, a.number, a.name, a.unit, a.price, a.currency,
           (SELECT COALESCE(SUM(qty), 0) FROM stock WHERE article_id = a.id) AS st,
           (SELECT MAX(at) FROM movements WHERE article_id = a.id AND kind = 'issue') AS li,
           (SELECT MAX(at) FROM movements WHERE article_id = a.id) AS lm
         FROM articles a WHERE a.archived = 0 AND st > 0 AND (li IS NULL OR li < ?1)
         ORDER BY li IS NOT NULL, li, a.number COLLATE NOCASE",
    )?;
    let rows = st
        .query_map([cutoff], |r| {
            let price: Option<i64> = r.get(4)?;
            let stock: i64 = r.get(6)?;
            Ok(SlowRow {
                id: r.get(0)?,
                number: r.get(1)?,
                name: r.get(2)?,
                unit: r.get(3)?,
                currency: r.get(5)?,
                stock: qty::to_f64(stock, QTY_SCALE),
                value: price.map(|p| money(p * stock)),
                last_issue: r.get(7)?,
                last_movement: r.get(8)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(rows)
}

#[derive(Debug, Clone)]
pub struct Params {
    pub from: i64,
    pub to: i64,
    pub days: i64,
    pub now: i64,
    pub offset_min: i64,
    pub lang: String,
}

pub const KINDS: [&str; 5] = [
    "value_location",
    "value_category",
    "low",
    "movements",
    "slow",
];

pub fn csv_text(c: &Connection, kind: &str, p: &Params, delimiter: u8) -> Result<(String, usize)> {
    let mut w = csv::WriterBuilder::new()
        .delimiter(delimiter)
        .terminator(csv::Terminator::CRLF)
        .from_writer(vec![]);
    let wr = |e: csv::Error| Error::new("io", e.to_string());
    let day = |ms: Option<i64>| {
        ms.map(|m| crate::iso(m + p.offset_min * 60_000)[..10].to_string())
            .unwrap_or_default()
    };
    let n = match kind {
        "value_location" | "value_category" => {
            let rows = value_by(c, kind == "value_location")?;
            w.write_record([
                if kind == "value_location" {
                    "location"
                } else {
                    "category"
                },
                "description",
                "currency",
                "value",
                "articles",
                "unpriced_articles",
            ])
            .map_err(wr)?;
            for r in &rows {
                w.write_record([
                    guard(&r.group),
                    guard(&r.label),
                    r.currency.clone().unwrap_or_default(),
                    if r.currency.is_some() {
                        format!("{:.2}", r.value)
                    } else {
                        String::new()
                    },
                    r.articles.to_string(),
                    r.unpriced.to_string(),
                ])
                .map_err(wr)?;
            }
            rows.len()
        }
        "low" => {
            let rows = low(c)?;
            w.write_record([
                "number",
                "name",
                "unit",
                "supplier",
                "stock",
                "min_stock",
                "on_order",
                "shortfall",
                "shortfall_after_orders",
            ])
            .map_err(wr)?;
            for r in &rows {
                w.write_record([
                    guard(&r.number),
                    guard(&r.name),
                    guard(&r.unit),
                    guard(r.supplier.as_deref().unwrap_or("")),
                    num(r.stock),
                    num(r.min_stock),
                    num(r.on_order),
                    num(r.shortfall),
                    num(r.after_orders),
                ])
                .map_err(wr)?;
            }
            rows.len()
        }
        "movements" => {
            let m = movements(c, p.from, p.to)?;
            w.write_record([
                "number",
                "name",
                "unit",
                "receipts",
                "issues",
                "adjustments",
                "transfers",
                "net_change",
                "movements",
                "from",
                "to",
            ])
            .map_err(wr)?;
            for r in &m.rows {
                w.write_record([
                    guard(&r.number),
                    guard(&r.name),
                    guard(&r.unit),
                    num(r.receipts),
                    num(r.issues),
                    num(r.adjustments),
                    r.transfers.to_string(),
                    num(r.net),
                    r.count.to_string(),
                    day(Some(p.from)),
                    day(Some(p.to - 1)),
                ])
                .map_err(wr)?;
            }
            m.rows.len()
        }
        "slow" => {
            let rows = slow(c, p.days, p.now)?;
            w.write_record([
                "number",
                "name",
                "unit",
                "stock",
                "last_issue",
                "last_movement",
                "value",
                "currency",
                "days",
            ])
            .map_err(wr)?;
            for r in &rows {
                w.write_record([
                    guard(&r.number),
                    guard(&r.name),
                    guard(&r.unit),
                    num(r.stock),
                    day(r.last_issue),
                    day(r.last_movement),
                    r.value.map(|v| format!("{v:.2}")).unwrap_or_default(),
                    r.currency.clone(),
                    p.days.to_string(),
                ])
                .map_err(wr)?;
            }
            rows.len()
        }
        k => return Err(Error::invalid("kind", format!("unknown report {k}"))),
    };
    let bytes = w
        .into_inner()
        .map_err(|e| Error::new("io", e.to_string()))?;
    Ok((String::from_utf8_lossy(&bytes).to_string(), n))
}

pub fn export_csv(
    c: &Connection,
    kind: &str,
    p: &Params,
    dir: &Path,
    delimiter: u8,
) -> Result<(PathBuf, usize)> {
    let (text, n) = csv_text(c, kind, p, delimiter)?;
    let mut bytes = "\u{feff}".as_bytes().to_vec();
    bytes.extend_from_slice(text.as_bytes());
    let path = write_new(
        dir,
        &format!(
            "openparts-report-{}-{}",
            kind.replace('_', "-"),
            stamp(now_ms())
        ),
        "csv",
        &bytes,
    )?;
    Ok((path, n))
}

fn tr(lang: &str, k: &str) -> String {
    let s = match k {
        "title" => ["Inventory report", "Lagerbericht"],
        "generated" => ["Generated on", "Erstellt am"],
        "valueLoc" => ["Stock value by location", "Lagerwert nach Lagerort"],
        "valueCat" => ["Stock value by category", "Lagerwert nach Kategorie"],
        "low" => [
            "Below minimum stock, with open orders",
            "Unter Mindestbestand, mit offenen Bestellungen",
        ],
        "moves" => ["Movements", "Bewegungen"],
        "slow" => ["Slow movers", "Ladenhüter"],
        "slowNote" => [
            "Articles with stock and no issue in the last {d} days.",
            "Artikel mit Bestand ohne Ausgang in den letzten {d} Tagen.",
        ],
        "valueNote" => [
            "Value = current article price × stock. CHF and EUR are never converted.",
            "Wert = aktueller Artikelpreis × Bestand. CHF und EUR werden nie umgerechnet.",
        ],
        "location" => ["Location", "Lagerort"],
        "category" => ["Category", "Kategorie"],
        "description" => ["Description", "Beschreibung"],
        "value" => ["Value", "Wert"],
        "articles" => ["Articles", "Artikel"],
        "unpriced" => ["without price", "ohne Preis"],
        "number" => ["Number", "Nummer"],
        "name" => ["Name", "Bezeichnung"],
        "stock" => ["Stock", "Bestand"],
        "min" => ["Min.", "Min."],
        "onOrder" => ["On order", "Bestellt"],
        "missing" => ["Missing", "Fehlt"],
        "after" => ["After orders", "Nach Bestellungen"],
        "in" => ["Receipts", "Eingänge"],
        "out" => ["Issues", "Ausgänge"],
        "adj" => ["Adjustments", "Korrekturen"],
        "net" => ["Net", "Netto"],
        "lastIssue" => ["Last issue", "Letzter Ausgang"],
        "never" => ["never", "nie"],
        "none" => ["No entries.", "Keine Einträge."],
        "noCategory" => ["(no category)", "(ohne Kategorie)"],
        "period" => ["Period", "Zeitraum"],
        "count" => ["{n} movements", "{n} Bewegungen"],
        "page" => ["Page", "Seite"],
        "of" => ["of", "von"],
        _ => return k.to_string(),
    };
    s[usize::from(lang == "de")].to_string()
}

const W: f32 = 595.28;
const H: f32 = 841.89;
const LEFT: f32 = 48.0;
const RIGHT: f32 = W - 48.0;
const TOP: f32 = H - 54.0;
const BOTTOM: f32 = 60.0;
const SIZE: f32 = 9.0;
const ROW: f32 = 13.0;

pub(crate) struct Writer {
    pages: Vec<Page>,
    cur: Page,
    y: f32,
}

impl Writer {
    pub(crate) fn new() -> Writer {
        Writer {
            pages: vec![],
            cur: Page::new(W, H),
            y: TOP,
        }
    }
    fn page_break(&mut self) {
        let done = std::mem::replace(&mut self.cur, Page::new(W, H));
        self.pages.push(done);
        self.y = TOP;
    }
    fn ensure(&mut self, h: f32) -> bool {
        if self.y - h < BOTTOM {
            self.page_break();
            true
        } else {
            false
        }
    }
    pub(crate) fn heading(&mut self, s: &str) {
        self.ensure(ROW * 4.0);
        self.y -= 10.0;
        self.cur.text(LEFT, self.y, 12.0, true, s);
        self.y -= 5.0;
        self.cur.line(LEFT, self.y, RIGHT, self.y, 0.45, 0.8);
        self.y -= ROW;
    }
    pub(crate) fn note(&mut self, s: &str) {
        self.ensure(ROW);
        self.cur.text(LEFT, self.y, 8.0, false, s);
        self.y -= ROW;
    }
    fn row(&mut self, cols: &[(f32, bool)], cells: &[String], bold: bool) {
        let mut x = LEFT;
        for ((w, right), s) in cols.iter().zip(cells) {
            let t = pdf::fit(s, w - 6.0, SIZE, bold);
            let tx = if *right {
                x + w - 4.0 - pdf::text_width(&t, SIZE, bold)
            } else {
                x + 2.0
            };
            self.cur.text(tx, self.y, SIZE, bold, &t);
            x += w;
        }
    }
    pub(crate) fn table(
        &mut self,
        cols: &[(f32, bool)],
        header: &[String],
        rows: &[Vec<String>],
        none: &str,
    ) {
        if rows.is_empty() {
            self.note(none);
            return;
        }
        let head = |w: &mut Writer| {
            w.cur.rect(LEFT, w.y - 4.0, RIGHT - LEFT, ROW, 0.92);
            w.row(cols, header, true);
            w.y -= ROW;
        };
        self.ensure(ROW * 3.0);
        head(self);
        for cells in rows {
            if self.ensure(ROW) {
                head(self);
            }
            self.row(cols, cells, false);
            self.cur
                .line(LEFT, self.y - 4.0, RIGHT, self.y - 4.0, 0.82, 0.4);
            self.y -= ROW;
        }
        self.y -= 6.0;
    }
    pub(crate) fn title(&mut self, title: &str, sub: &str) {
        self.cur.text(
            LEFT,
            self.y,
            17.0,
            true,
            &pdf::fit(title, RIGHT - LEFT, 17.0, true),
        );
        self.y -= 18.0;
        self.cur.text(
            LEFT,
            self.y,
            SIZE,
            false,
            &pdf::fit(sub, RIGHT - LEFT, SIZE, false),
        );
        self.y -= 14.0;
    }
    pub(crate) fn finish(mut self, title: &str, lang: &str) -> Vec<u8> {
        self.page_break();
        let n = self.pages.len();
        for (i, pg) in self.pages.iter_mut().enumerate() {
            pg.line(LEFT, BOTTOM - 18.0, RIGHT, BOTTOM - 18.0, 0.7, 0.5);
            pg.text(
                LEFT,
                BOTTOM - 30.0,
                8.0,
                false,
                &pdf::fit(
                    &format!(
                        "OpenParts · {title} · {} {} {} {n}",
                        tr(lang, "page"),
                        i + 1,
                        tr(lang, "of")
                    ),
                    RIGHT - LEFT,
                    8.0,
                    false,
                ),
            );
        }
        pdf::finish(self.pages, title, lang)
    }
}

pub fn pdf_report(c: &Connection, p: &Params) -> Result<Vec<u8>> {
    let lang = if p.lang == "de" { "de" } else { "en" };
    let t = |k: &str| tr(lang, k);
    let q = |v: f64| fmt_qty(v, lang);
    let date = |ms: i64| fmt_date(ms + p.offset_min * 60_000, lang);
    let mut w = Writer::new();
    let title = t("title");
    w.cur.text(LEFT, w.y, 17.0, true, &title);
    w.y -= 18.0;
    let sub = format!(
        "{} {} · OpenParts {}",
        t("generated"),
        date(p.now),
        env!("CARGO_PKG_VERSION")
    );
    w.cur.text(LEFT, w.y, SIZE, false, &sub);
    w.y -= 8.0;
    for by_loc in [true, false] {
        w.heading(&t(if by_loc { "valueLoc" } else { "valueCat" }));
        let rows: Vec<Vec<String>> = value_by(c, by_loc)?
            .into_iter()
            .map(|r| {
                vec![
                    if r.group.is_empty() {
                        t("noCategory")
                    } else {
                        r.group.clone()
                    },
                    r.label.clone(),
                    match &r.currency {
                        Some(cur) => fmt_money(r.value, cur, lang),
                        None => format!("– ({})", t("unpriced")),
                    },
                    r.articles.to_string(),
                ]
            })
            .collect();
        w.table(
            &[(120.0, false), (180.0, false), (120.0, true), (79.28, true)],
            &[
                t(if by_loc { "location" } else { "category" }),
                t("description"),
                t("value"),
                t("articles"),
            ],
            &rows,
            &t("none"),
        );
    }
    w.note(&t("valueNote"));
    w.heading(&t("low"));
    let rows: Vec<Vec<String>> = low(c)?
        .into_iter()
        .map(|r| {
            vec![
                r.number.clone(),
                r.name.clone(),
                format!("{} {}", q(r.stock), r.unit),
                q(r.min_stock),
                q(r.on_order),
                q(r.shortfall),
                q(r.after_orders),
            ]
        })
        .collect();
    w.table(
        &[
            (70.0, false),
            (152.0, false),
            (62.0, true),
            (50.0, true),
            (55.0, true),
            (50.0, true),
            (60.28, true),
        ],
        &[
            t("number"),
            t("name"),
            t("stock"),
            t("min"),
            t("onOrder"),
            t("missing"),
            t("after"),
        ],
        &rows,
        &t("none"),
    );
    w.heading(&t("moves"));
    let m = movements(c, p.from, p.to)?;
    w.note(&format!(
        "{} {} – {} · {}",
        t("period"),
        date(p.from),
        date(p.to - 1),
        t("count").replace("{n}", &m.count.to_string())
    ));
    let rows: Vec<Vec<String>> = m
        .rows
        .iter()
        .map(|r| {
            vec![
                r.number.clone(),
                r.name.clone(),
                q(r.receipts),
                q(r.issues),
                q(r.adjustments),
                format!("{} {}", q(r.net), r.unit),
            ]
        })
        .collect();
    w.table(
        &[
            (70.0, false),
            (170.0, false),
            (60.0, true),
            (60.0, true),
            (70.0, true),
            (69.28, true),
        ],
        &[
            t("number"),
            t("name"),
            t("in"),
            t("out"),
            t("adj"),
            t("net"),
        ],
        &rows,
        &t("none"),
    );
    w.heading(&t("slow"));
    w.note(&t("slowNote").replace("{d}", &p.days.to_string()));
    let rows: Vec<Vec<String>> = slow(c, p.days, p.now)?
        .into_iter()
        .map(|r| {
            vec![
                r.number.clone(),
                r.name.clone(),
                format!("{} {}", q(r.stock), r.unit),
                r.last_issue.map(date).unwrap_or_else(|| t("never")),
                r.value
                    .map(|v| fmt_money(v, &r.currency, lang))
                    .unwrap_or_else(|| "–".into()),
            ]
        })
        .collect();
    w.table(
        &[
            (70.0, false),
            (190.0, false),
            (75.0, true),
            (80.0, true),
            (84.28, true),
        ],
        &[
            t("number"),
            t("name"),
            t("stock"),
            t("lastIssue"),
            t("value"),
        ],
        &rows,
        &t("none"),
    );
    Ok(w.finish(&title, lang))
}

pub fn export_pdf(c: &Connection, p: &Params, dir: &Path) -> Result<PathBuf> {
    let bytes = pdf_report(c, p)?;
    write_new(
        dir,
        &format!("openparts-report-{}", stamp(now_ms())),
        "pdf",
        &bytes,
    )
}
