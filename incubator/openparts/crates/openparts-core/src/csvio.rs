use crate::catalog::{self, check_text, ArticleInput};
use crate::qty::{self, MONEY_SCALE, QTY_SCALE};
use crate::stock::{self, Amount, Kind, MoveFilter, MoveInput};
use crate::{now_ms, stamp, Error, Result};
use rusqlite::{Connection, TransactionBehavior};
use serde::Serialize;
use serde_json::{Map, Value};
use std::collections::{BTreeMap, HashMap};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};

pub const MAX_BYTES: u64 = 20 << 20;
pub const MAX_ROWS: usize = 50_000;

const COLUMNS: &[(&str, &[&str])] = &[
    (
        "number",
        &[
            "number",
            "article_number",
            "part_number",
            "nummer",
            "artikelnummer",
            "artikel_nr",
            "art_nr",
        ],
    ),
    (
        "name",
        &["name", "description", "bezeichnung", "beschreibung"],
    ),
    ("category", &["category", "kategorie"]),
    ("manufacturer", &["manufacturer", "hersteller"]),
    (
        "manufacturer_number",
        &["manufacturer_number", "mpn", "herstellernummer"],
    ),
    ("supplier", &["supplier", "lieferant"]),
    (
        "supplier_number",
        &["supplier_number", "lieferantennummer", "bestellnummer"],
    ),
    ("unit", &["unit", "einheit"]),
    ("location", &["location", "lagerort", "lager"]),
    ("bin", &["bin", "fach", "lagerplatz"]),
    (
        "min_stock",
        &["min_stock", "minimum_stock", "mindestbestand"],
    ),
    ("price", &["price", "preis"]),
    ("currency", &["currency", "währung", "waehrung"]),
    ("barcode", &["barcode", "code", "strichcode"]),
    ("gtin", &["gtin", "ean", "ean13", "ean_13", "ean8", "ean_8"]),
    ("notes", &["notes", "note", "notizen", "bemerkungen"]),
    (
        "stock",
        &["stock", "opening_stock", "bestand", "anfangsbestand"],
    ),
];

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct RowError {
    pub field: String,
    pub code: String,
    pub message: String,
    pub params: Map<String, Value>,
}

impl From<Error> for RowError {
    fn from(e: Error) -> RowError {
        RowError {
            field: e
                .params
                .get("field")
                .and_then(|f| f.as_str())
                .unwrap_or("")
                .to_string(),
            code: e.code.to_string(),
            message: e.message,
            params: e.params,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Row {
    pub line: u64,
    pub number: String,
    pub name: String,
    pub category: String,
    pub location: String,
    pub stock: Option<f64>,
    pub action: &'static str,
    pub errors: Vec<RowError>,
    #[serde(skip)]
    input: Option<ArticleInput>,
    #[serde(skip)]
    existing: Option<i64>,
    #[serde(skip)]
    supplier: Option<String>,
    #[serde(skip)]
    location_code: Option<String>,
    #[serde(skip)]
    opening: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Preview {
    pub file: String,
    pub delimiter: String,
    pub columns: Vec<String>,
    pub ignored_columns: Vec<String>,
    pub file_errors: Vec<RowError>,
    pub rows: Vec<Row>,
    pub error_rows: usize,
    pub create: usize,
    pub update: usize,
    pub opening_stock: usize,
    pub new_locations: Vec<String>,
    pub new_suppliers: Vec<String>,
}

impl Preview {
    pub fn ok(&self) -> bool {
        self.file_errors.is_empty() && self.error_rows == 0 && !self.rows.is_empty()
    }
}

fn file_error(code: &str, msg: String) -> RowError {
    RowError {
        field: String::new(),
        code: code.into(),
        message: msg,
        params: Map::new(),
    }
}

fn unguard(s: &str) -> String {
    let t = s.trim();
    match t.strip_prefix('\'') {
        Some(r) if r.starts_with(['=', '+', '-', '@']) => r.to_string(),
        _ => t.to_string(),
    }
}

fn norm_header(h: &str) -> String {
    h.trim()
        .trim_start_matches('\u{feff}')
        .to_lowercase()
        .replace([' ', '-', '.'], "_")
}

pub fn read_file(path: &Path) -> Result<String> {
    let meta = std::fs::metadata(path).map_err(|e| {
        Error::new("io", format!("cannot read {}: {e}", path.display()))
            .with("path", path.display().to_string())
    })?;
    if !meta.is_file() {
        return Err(
            Error::new("not_a_file", format!("{} is not a file", path.display()))
                .with("path", path.display().to_string()),
        );
    }
    if meta.len() > MAX_BYTES {
        return Err(Error::new(
            "too_large",
            format!("{} is larger than 20 MiB", path.display()),
        )
        .with("path", path.display().to_string()));
    }
    let bytes = std::fs::read(path)?;
    let text = String::from_utf8(bytes).map_err(|_| {
        Error::new(
            "encoding",
            format!(
                "{} is not UTF-8 text; save the file as CSV UTF-8",
                path.display()
            ),
        )
        .with("path", path.display().to_string())
    })?;
    Ok(text.trim_start_matches('\u{feff}').to_string())
}

pub fn preview(c: &Connection, path: &Path) -> Result<Preview> {
    let text = read_file(path)?;
    let mut p = parse(c, &text)?;
    p.file = path.display().to_string();
    Ok(p)
}

pub fn parse(c: &Connection, text: &str) -> Result<Preview> {
    let first = text.lines().next().unwrap_or("");
    let delim = b";,\t"
        .iter()
        .copied()
        .max_by_key(|d| first.bytes().filter(|b| b == d).count())
        .unwrap_or(b',');
    let mut p = Preview {
        file: String::new(),
        delimiter: (delim as char).to_string(),
        columns: vec![],
        ignored_columns: vec![],
        file_errors: vec![],
        rows: vec![],
        error_rows: 0,
        create: 0,
        update: 0,
        opening_stock: 0,
        new_locations: vec![],
        new_suppliers: vec![],
    };
    let mut rd = csv::ReaderBuilder::new()
        .delimiter(delim)
        .flexible(true)
        .has_headers(true)
        .from_reader(text.as_bytes());
    let headers = match rd.headers() {
        Ok(h) => h.clone(),
        Err(e) => {
            p.file_errors.push(file_error(
                "csv",
                format!("cannot read the header line: {e}"),
            ));
            return Ok(p);
        }
    };
    let mut col: HashMap<&'static str, usize> = HashMap::new();
    for (i, h) in headers.iter().enumerate() {
        let n = norm_header(h);
        match COLUMNS
            .iter()
            .find(|(_, aliases)| aliases.contains(&n.as_str()))
        {
            Some((key, _)) if col.contains_key(key) => {
                let mut e = file_error("duplicate_column", format!("column {key} appears twice"));
                e.params.insert("column".into(), Value::from(*key));
                p.file_errors.push(e);
            }
            Some((key, _)) => {
                col.insert(key, i);
                p.columns.push(key.to_string());
            }
            None if n.is_empty() => {}
            None => p.ignored_columns.push(h.trim().to_string()),
        }
    }
    for key in ["number", "name"] {
        if !col.contains_key(key) {
            let mut e = file_error("missing_column", format!("the column {key} is missing"));
            e.params.insert("column".into(), Value::from(key));
            p.file_errors.push(e);
        }
    }
    if !p.file_errors.is_empty() {
        return Ok(p);
    }
    let mut seen: HashMap<String, u64> = HashMap::new();
    let mut seen_barcode: HashMap<String, u64> = HashMap::new();
    let mut seen_gtin: HashMap<String, u64> = HashMap::new();
    let mut new_loc: BTreeMap<String, String> = BTreeMap::new();
    let mut new_sup: BTreeMap<String, String> = BTreeMap::new();
    for rec in rd.records() {
        let rec = match rec {
            Ok(r) => r,
            Err(e) => {
                p.file_errors
                    .push(file_error("csv", format!("invalid CSV: {e}")));
                break;
            }
        };
        if rec.iter().all(|f| f.trim().is_empty()) {
            continue;
        }
        if p.rows.len() >= MAX_ROWS {
            p.file_errors.push(file_error(
                "too_many_rows",
                format!("more than {MAX_ROWS} rows"),
            ));
            break;
        }
        let line = rec.position().map(|x| x.line()).unwrap_or(0);
        let get = |k: &str| col.get(k).and_then(|&i| rec.get(i)).map(unguard);
        let mut errs: Vec<RowError> = vec![];
        if rec.len() != headers.len() {
            let mut e = file_error(
                "columns",
                format!("{} fields instead of {}", rec.len(), headers.len()),
            );
            e.params.insert("found".into(), Value::from(rec.len()));
            e.params
                .insert("expected".into(), Value::from(headers.len()));
            errs.push(e);
        }
        let number = get("number").unwrap_or_default();
        let name = get("name").unwrap_or_default();
        let existing = if number.is_empty() {
            None
        } else {
            catalog::find_by_number(c, &number)?
        };
        let mut row = Row {
            line,
            number: number.clone(),
            name: name.clone(),
            category: get("category").unwrap_or_default(),
            location: get("location").unwrap_or_default(),
            stock: None,
            action: if existing.is_some() {
                "update"
            } else {
                "create"
            },
            errors: vec![],
            input: None,
            existing: existing.as_ref().map(|a| a.id),
            supplier: None,
            location_code: None,
            opening: None,
        };
        let mut input = match &existing {
            Some(a) => ArticleInput {
                number: a.number.clone(),
                name: a.name.clone(),
                category: a.category.clone(),
                manufacturer: a.manufacturer.clone(),
                manufacturer_number: a.manufacturer_number.clone(),
                supplier_id: a.supplier_id,
                supplier_number: a.supplier_number.clone(),
                unit: a.unit.clone(),
                location_id: a.location_id,
                bin: a.bin.clone(),
                min_stock: (a.min_stock * 1000.0).round() as i64,
                price: a.price.map(|x| (x * 100.0).round() as i64),
                currency: a.currency.clone(),
                barcode: a.barcode.clone(),
                notes: a.notes.clone(),
                gtin: a.gtin.clone(),
            },
            None => ArticleInput {
                unit: "pcs".into(),
                currency: "CHF".into(),
                ..Default::default()
            },
        };
        let mut push = |e: Error| errs.push(e.into());
        if number.is_empty() {
            push(Error::required("number"));
        } else if let Err(e) = check_text("number", &number, 64, false) {
            push(e);
        } else if let Some(first) = seen.get(&number.to_lowercase()) {
            push(
                Error::new(
                    "duplicate_in_file",
                    format!("number {number} already appears in line {first}"),
                )
                .with("field", "number")
                .with("line", *first),
            );
        } else {
            seen.insert(number.to_lowercase(), line);
        }
        input.number = number.clone();
        if name.is_empty() {
            push(Error::required("name"));
        }
        input.name = name.clone();
        for (key, max) in [
            ("name", 200),
            ("category", 100),
            ("manufacturer", 100),
            ("manufacturer_number", 100),
            ("supplier_number", 100),
            ("unit", 16),
            ("bin", 64),
            ("notes", 4000),
        ] {
            if let Some(v) = get(key) {
                if let Err(e) = check_text(key, &v, max, key == "notes") {
                    push(e);
                    continue;
                }
                match key {
                    "category" => input.category = v,
                    "manufacturer" => input.manufacturer = v,
                    "manufacturer_number" => input.manufacturer_number = v,
                    "supplier_number" => input.supplier_number = v,
                    "unit" => input.unit = if v.is_empty() { "pcs".into() } else { v },
                    "bin" => input.bin = v,
                    "notes" => input.notes = v,
                    _ => {}
                }
            }
        }
        let num = |key: &str, scale: u32| -> std::result::Result<Option<i64>, Error> {
            match get(key) {
                None => Ok(None),
                Some(v) if v.is_empty() => Ok(None),
                Some(v) => match qty::parse_decimal(&v, scale) {
                    Some(x) if x < 0 => Err(Error::new(
                        "negative",
                        format!("{key}: must not be negative"),
                    )
                    .with("field", key)
                    .with("value", v)),
                    Some(x) => Ok(Some(x)),
                    None => Err(Error::new(
                        "invalid_number",
                        format!("{key}: {v} is not a number with at most {scale} decimals"),
                    )
                    .with("field", key)
                    .with("value", v)
                    .with("scale", scale)),
                },
            }
        };
        match num("min_stock", QTY_SCALE) {
            Ok(v) => {
                if get("min_stock").is_some() {
                    input.min_stock = v.unwrap_or(0);
                }
            }
            Err(e) => push(e),
        }
        match num("price", MONEY_SCALE) {
            Ok(v) => {
                if get("price").is_some() {
                    input.price = v;
                }
            }
            Err(e) => push(e),
        }
        if let Some(cur) = get("currency") {
            match catalog::currency(&cur) {
                Ok(c) => input.currency = c,
                Err(e) => push(e),
            }
        }
        if let Some(b) = get("barcode") {
            if b.is_empty() {
                input.barcode = None;
            } else if let Err(e) = check_text("barcode", &b, 128, false) {
                push(e);
            } else if let Some(first) = seen_barcode.get(&b) {
                push(
                    Error::new(
                        "duplicate_in_file",
                        format!("barcode {b} already appears in line {first}"),
                    )
                    .with("field", "barcode")
                    .with("line", *first),
                );
            } else {
                seen_barcode.insert(b.clone(), line);
                if let Some(other) = catalog::find_by_barcode(c, &b)? {
                    if !other.number.eq_ignore_ascii_case(&number) {
                        push(
                            Error::new(
                                "duplicate_barcode",
                                format!("barcode {b} is already used by {}", other.number),
                            )
                            .with("field", "barcode")
                            .with("value", b.clone())
                            .with("other", other.number),
                        );
                    }
                }
                input.barcode = Some(b);
            }
        }
        if let Some(g) = get("gtin") {
            match catalog::gtin_input(&g) {
                Err(e) => push(e),
                Ok(None) => input.gtin = None,
                Ok(Some(g)) => {
                    if let Some(first) = seen_gtin.get(&g) {
                        push(
                            Error::new(
                                "duplicate_in_file",
                                format!("GTIN {g} already appears in line {first}"),
                            )
                            .with("field", "gtin")
                            .with("line", *first),
                        );
                    } else {
                        seen_gtin.insert(g.clone(), line);
                        if let Some(other) = catalog::find_by_gtin(c, &g)? {
                            if !other.number.eq_ignore_ascii_case(&number) {
                                push(
                                    Error::new(
                                        "duplicate_gtin",
                                        format!("GTIN {g} is already used by {}", other.number),
                                    )
                                    .with("field", "gtin")
                                    .with("value", g.clone())
                                    .with("other", other.number),
                                );
                            }
                        }
                    }
                    input.gtin = Some(g);
                }
            }
        }
        if let Some(s) = get("supplier") {
            if s.is_empty() {
                input.supplier_id = None;
            } else if let Err(e) = check_text("supplier", &s, 200, false) {
                push(e);
            } else {
                match catalog::supplier_by_name(c, &s)? {
                    Some(id) => input.supplier_id = Some(id),
                    None => {
                        new_sup.entry(s.to_lowercase()).or_insert_with(|| s.clone());
                        row.supplier = Some(s);
                    }
                }
            }
        }
        if let Some(l) = get("location") {
            if l.is_empty() {
                input.location_id = None;
            } else if let Err(e) = check_text("location", &l, 64, false) {
                push(e);
            } else {
                match catalog::location_by_code(c, &l)? {
                    Some(id) => input.location_id = Some(id),
                    None => {
                        new_loc.entry(l.to_lowercase()).or_insert_with(|| l.clone());
                        row.location_code = Some(l);
                    }
                }
            }
        }
        match num("stock", QTY_SCALE) {
            Ok(Some(q)) if q > 0 => {
                row.stock = Some(qty::to_f64(q, QTY_SCALE));
                if existing.is_some() {
                    push(Error::new("stock_existing", format!("{number} already exists; change its stock with a movement, not with an import"))
                        .with("field", "stock"));
                } else if input.location_id.is_none() && row.location_code.is_none() {
                    push(
                        Error::new("location_required", "opening stock needs a location")
                            .with("field", "location"),
                    );
                } else {
                    row.opening = Some(q);
                }
            }
            Ok(_) => {}
            Err(e) => push(e),
        }
        row.errors = errs;
        if row.errors.is_empty() {
            if existing.is_some() {
                p.update += 1;
            } else {
                p.create += 1;
            }
            if row.opening.is_some() {
                p.opening_stock += 1;
            }
            row.input = Some(input);
        } else {
            p.error_rows += 1;
        }
        p.rows.push(row);
    }
    if p.rows.is_empty() && p.file_errors.is_empty() {
        p.file_errors
            .push(file_error("empty", "the file has no data rows".into()));
    }
    p.new_locations = new_loc.into_values().collect();
    p.new_suppliers = new_sup.into_values().collect();
    Ok(p)
}

#[derive(Debug, Clone, Serialize)]
pub struct Imported {
    pub created: usize,
    pub updated: usize,
    pub opening_stock: usize,
    pub locations: usize,
    pub suppliers: usize,
}

pub fn commit(c: &mut Connection, path: &Path) -> Result<Imported> {
    let text = read_file(path)?;
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    commit_text(c, &text, &name)
}

pub fn commit_text(c: &mut Connection, text: &str, source: &str) -> Result<Imported> {
    let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let p = parse(&tx, text)?;
    if !p.ok() {
        let n = p.error_rows + p.file_errors.len();
        return Err(Error::new(
            "import_errors",
            format!("the file has {n} errors; nothing was imported"),
        )
        .with("rows", p.error_rows)
        .with("file", p.file_errors.len()));
    }
    let mut locs: HashMap<String, i64> = HashMap::new();
    for l in &p.new_locations {
        let id = catalog::save_location(&tx, &serde_json::json!({ "code": l }))?;
        locs.insert(l.to_lowercase(), id);
    }
    let mut sups: HashMap<String, i64> = HashMap::new();
    for s in &p.new_suppliers {
        let id = catalog::save_supplier(&tx, &serde_json::json!({ "name": s }))?;
        sups.insert(s.to_lowercase(), id);
    }
    let at = now_ms();
    for row in &p.rows {
        let mut input = row.input.clone().expect("validated row");
        if let Some(s) = &row.supplier {
            input.supplier_id = sups.get(&s.to_lowercase()).copied();
        }
        if let Some(l) = &row.location_code {
            input.location_id = locs.get(&l.to_lowercase()).copied();
        }
        let id = match row.existing {
            Some(id) => {
                catalog::update_article(&tx, id, &input)?;
                id
            }
            None => catalog::insert_article(&tx, &input)?,
        };
        if let (Some(q), Some(loc)) = (row.opening, input.location_id) {
            let mut m = MoveInput::new(Kind::Receipt, id, q).to(loc);
            m.amount = Amount::Qty(q);
            m.reason = "CSV import".into();
            m.reference = source.chars().take(200).collect();
            stock::record_in(&tx, &m, at)?;
        }
    }
    tx.commit()?;
    Ok(Imported {
        created: p.create,
        updated: p.update,
        opening_stock: p.opening_stock,
        locations: p.new_locations.len(),
        suppliers: p.new_suppliers.len(),
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportKind {
    Articles,
    Stock,
    Movements,
}

impl ExportKind {
    pub fn parse(s: &str) -> Option<ExportKind> {
        Some(match s {
            "articles" => ExportKind::Articles,
            "stock" => ExportKind::Stock,
            "movements" => ExportKind::Movements,
            _ => return None,
        })
    }
    pub fn id(self) -> &'static str {
        match self {
            ExportKind::Articles => "articles",
            ExportKind::Stock => "stock",
            ExportKind::Movements => "movements",
        }
    }
}

pub fn guard(s: &str) -> String {
    if s.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        format!("'{s}")
    } else {
        s.to_string()
    }
}

pub fn num(v: f64) -> String {
    let s = format!("{v:.3}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" {
        "0".into()
    } else {
        s.to_string()
    }
}

pub fn export_text(c: &Connection, kind: ExportKind, delimiter: u8) -> Result<(String, usize)> {
    let mut w = csv::WriterBuilder::new()
        .delimiter(delimiter)
        .from_writer(vec![]);
    let mut n = 0;
    let wr = |e: csv::Error| Error::new("io", e.to_string());
    match kind {
        ExportKind::Articles => {
            w.write_record([
                "number",
                "name",
                "category",
                "manufacturer",
                "manufacturer_number",
                "supplier",
                "supplier_number",
                "unit",
                "location",
                "bin",
                "min_stock",
                "price",
                "currency",
                "barcode",
                "gtin",
                "notes",
                "archived",
                "stock_total",
            ])
            .map_err(wr)?;
            for archived in [false, true] {
                for a in catalog::list_articles(
                    c,
                    &catalog::Filter {
                        archived,
                        ..Default::default()
                    },
                )? {
                    w.write_record([
                        guard(&a.number),
                        guard(&a.name),
                        guard(&a.category),
                        guard(&a.manufacturer),
                        guard(&a.manufacturer_number),
                        guard(a.supplier.as_deref().unwrap_or("")),
                        guard(&a.supplier_number),
                        guard(&a.unit),
                        guard(a.location.as_deref().unwrap_or("")),
                        guard(&a.bin),
                        num(a.min_stock),
                        a.price.map(|p| format!("{p:.2}")).unwrap_or_default(),
                        a.currency.clone(),
                        guard(a.barcode.as_deref().unwrap_or("")),
                        a.gtin.clone().unwrap_or_default(),
                        guard(&a.notes),
                        if a.archived {
                            "yes".into()
                        } else {
                            String::new()
                        },
                        num(a.stock),
                    ])
                    .map_err(wr)?;
                    n += 1;
                }
            }
        }
        ExportKind::Stock => {
            w.write_record(["number", "name", "location", "location_name", "qty", "unit"])
                .map_err(wr)?;
            let mut st = c.prepare(
                "SELECT a.number, a.name, l.code, l.name, s.qty, a.unit FROM stock s JOIN articles a ON a.id = s.article_id
                 JOIN locations l ON l.id = s.location_id WHERE s.qty > 0 ORDER BY a.number COLLATE NOCASE, l.code COLLATE NOCASE",
            )?;
            let rows = st
                .query_map([], |r| {
                    Ok([
                        guard(&r.get::<_, String>(0)?),
                        guard(&r.get::<_, String>(1)?),
                        guard(&r.get::<_, String>(2)?),
                        guard(&r.get::<_, String>(3)?),
                        qty::fmt(r.get(4)?, QTY_SCALE),
                        guard(&r.get::<_, String>(5)?),
                    ])
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            for r in rows {
                w.write_record(r).map_err(wr)?;
                n += 1;
            }
        }
        ExportKind::Movements => {
            w.write_record([
                "id",
                "time_utc",
                "kind",
                "number",
                "name",
                "from",
                "to",
                "qty",
                "unit",
                "reason",
                "reference",
                "note",
                "unit_price",
                "currency",
            ])
            .map_err(wr)?;
            let mut all = stock::movements(
                c,
                &MoveFilter {
                    limit: Some(100_000),
                    ..Default::default()
                },
            )?;
            all.reverse();
            for m in all {
                w.write_record([
                    m.id.to_string(),
                    crate::iso(m.at),
                    m.kind.id().to_string(),
                    guard(&m.number),
                    guard(&m.name),
                    guard(m.from.as_deref().unwrap_or("")),
                    guard(m.to.as_deref().unwrap_or("")),
                    num(m.qty),
                    guard(&m.unit),
                    guard(&m.reason),
                    guard(&m.reference),
                    guard(&m.note),
                    m.unit_price.map(|p| format!("{p:.2}")).unwrap_or_default(),
                    m.currency.unwrap_or_default(),
                ])
                .map_err(wr)?;
                n += 1;
            }
        }
    }
    let bytes = w
        .into_inner()
        .map_err(|e| Error::new("io", e.to_string()))?;
    Ok((String::from_utf8(bytes).unwrap_or_default(), n))
}

pub fn new_file(dir: &Path, stem: &str, ext: &str) -> Result<(PathBuf, std::fs::File)> {
    let meta = std::fs::metadata(dir).map_err(|e| {
        Error::new("folder", format!("cannot use {}: {e}", dir.display()))
            .with("path", dir.display().to_string())
    })?;
    if !meta.is_dir() {
        return Err(
            Error::new("folder", format!("{} is not a folder", dir.display()))
                .with("path", dir.display().to_string()),
        );
    }
    for i in 1..1000 {
        let name = if i == 1 {
            format!("{stem}.{ext}")
        } else {
            format!("{stem}-{i}.{ext}")
        };
        let p = dir.join(name);
        match OpenOptions::new().write(true).create_new(true).open(&p) {
            Ok(f) => return Ok((p, f)),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => {
                return Err(
                    Error::new("io", format!("cannot create {}: {e}", p.display()))
                        .with("path", p.display().to_string()),
                )
            }
        }
    }
    Err(Error::new("io", "too many files with the same name"))
}

pub fn write_new(dir: &Path, stem: &str, ext: &str, bytes: &[u8]) -> Result<PathBuf> {
    let (p, mut f) = new_file(dir, stem, ext)?;
    let r = f.write_all(bytes).and_then(|_| f.sync_all());
    if let Err(e) = r {
        drop(f);
        let _ = std::fs::remove_file(&p);
        return Err(Error::new(
            "io",
            format!("cannot write {}: {e}", p.display()),
        ));
    }
    Ok(p)
}

pub fn export(
    c: &Connection,
    kind: ExportKind,
    dir: &Path,
    delimiter: u8,
) -> Result<(PathBuf, usize)> {
    let (text, n) = export_text(c, kind, delimiter)?;
    let mut bytes = "\u{feff}".as_bytes().to_vec();
    bytes.extend_from_slice(text.as_bytes());
    let p = write_new(
        dir,
        &format!("openparts-{}-{}", kind.id(), stamp(now_ms())),
        "csv",
        &bytes,
    )?;
    Ok((p, n))
}
