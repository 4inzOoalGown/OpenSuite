use crate::money::Currency;
use crate::{odo, vin, Date, Error, Result};
use rusqlite::{Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

pub const FUELS: &[&str] = &[
    "petrol",
    "diesel",
    "electric",
    "hybrid",
    "plugin_hybrid",
    "lpg",
    "cng",
    "other",
];
pub const COST_CATEGORIES: &[&str] = &[
    "insurance",
    "tax",
    "registration",
    "vignette",
    "parking",
    "toll",
    "cleaning",
    "equipment",
    "other",
];
pub const SERVICE_KINDS: &[&str] = &["service", "repair", "inspection"];
pub const DOC_CATEGORIES: &[&str] = &[
    "invoice",
    "registration",
    "insurance",
    "inspection",
    "vignette",
    "warranty",
    "tax",
    "manual",
    "photo",
    "other",
];

fn cur(s: String) -> rusqlite::Result<Currency> {
    Currency::parse(&s)
        .ok_or_else(|| rusqlite::Error::InvalidColumnType(0, s, rusqlite::types::Type::Text))
}

fn date(s: String) -> rusqlite::Result<Date> {
    Date::parse(&s)
        .ok_or_else(|| rusqlite::Error::InvalidColumnType(0, s, rusqlite::types::Type::Text))
}

fn odate(s: Option<String>) -> rusqlite::Result<Option<Date>> {
    s.map(date).transpose()
}

fn ds(d: Option<Date>) -> Option<String> {
    d.map(|d| d.to_string())
}

fn text(s: &str, field: &str, max: usize) -> Result<String> {
    let t = s.trim();
    if t.chars().count() > max {
        return Err(Error::with(
            "too_long",
            format!("{field} is longer than {max} characters"),
            json!({ "field": field, "max": max }),
        ));
    }
    Ok(t.to_string())
}

fn required(s: &str, field: &str, max: usize) -> Result<String> {
    let t = text(s, field, max)?;
    if t.is_empty() {
        return Err(Error::with(
            "required",
            format!("{field} is required"),
            json!({ "field": field }),
        ));
    }
    Ok(t)
}

fn one_of(v: &str, list: &[&str], field: &str) -> Result<String> {
    if list.contains(&v) {
        Ok(v.to_string())
    } else {
        Err(Error::with(
            "invalid_choice",
            format!("{field}: unknown value {v:?}"),
            json!({ "field": field, "value": v }),
        ))
    }
}

fn nonneg(v: Option<i64>, field: &str) -> Result<Option<i64>> {
    match v {
        Some(n) if n < 0 => Err(Error::with(
            "negative",
            format!("{field} cannot be negative"),
            json!({ "field": field }),
        )),
        _ => Ok(v),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Vehicle {
    #[serde(default)]
    pub id: Option<i64>,
    pub kind: String,
    pub name: String,
    #[serde(default)]
    pub make: String,
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub year: Option<i32>,
    #[serde(default = "default_id_kind")]
    pub id_kind: String,
    #[serde(default)]
    pub vin: Option<String>,
    #[serde(default)]
    pub plate: String,
    pub fuel: String,
    pub currency: Currency,
    #[serde(default)]
    pub purchase_date: Option<Date>,
    #[serde(default)]
    pub purchase_price: Option<i64>,
    #[serde(default)]
    pub purchase_km: Option<i64>,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub archived: bool,
}

fn default_id_kind() -> String {
    "vin".into()
}

const VEHICLE_COLS: &str = "id, kind, name, make, model, year, id_kind, vin, plate, fuel, currency, purchase_date, purchase_price, purchase_km, notes, archived";

fn vehicle_row(r: &Row) -> rusqlite::Result<Vehicle> {
    Ok(Vehicle {
        id: r.get(0)?,
        kind: r.get(1)?,
        name: r.get(2)?,
        make: r.get(3)?,
        model: r.get(4)?,
        year: r.get(5)?,
        id_kind: r.get(6)?,
        vin: r.get(7)?,
        plate: r.get(8)?,
        fuel: r.get(9)?,
        currency: cur(r.get(10)?)?,
        purchase_date: odate(r.get(11)?)?,
        purchase_price: r.get(12)?,
        purchase_km: r.get(13)?,
        notes: r.get(14)?,
        archived: r.get(15)?,
    })
}

pub fn vehicles(c: &Connection) -> Result<Vec<Vehicle>> {
    let mut s = c.prepare(&format!(
        "SELECT {VEHICLE_COLS} FROM vehicles ORDER BY archived, name COLLATE NOCASE, id"
    ))?;
    let v = s
        .query_map([], vehicle_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(v)
}

pub fn vehicle(c: &Connection, id: i64) -> Result<Vehicle> {
    c.query_row(
        &format!("SELECT {VEHICLE_COLS} FROM vehicles WHERE id = ?1"),
        [id],
        vehicle_row,
    )
    .optional()?
    .ok_or_else(|| Error::not_found("vehicle", id))
}

pub fn save_vehicle(
    c: &mut Connection,
    mut v: Vehicle,
) -> Result<(Vehicle, Option<vin::VinCheck>)> {
    v.kind = one_of(&v.kind, &["car", "motorcycle"], "kind")?;
    v.name = required(&v.name, "name", 80)?;
    v.make = text(&v.make, "make", 60)?;
    v.model = text(&v.model, "model", 60)?;
    v.plate = text(&v.plate, "plate", 20)?;
    v.notes = text(&v.notes, "notes", 4000)?;
    v.fuel = one_of(&v.fuel, FUELS, "fuel")?;
    v.id_kind = one_of(&v.id_kind, &["vin", "frame"], "id_kind")?;
    if let Some(y) = v.year {
        if !(1885..=2100).contains(&y) {
            return Err(Error::with(
                "year_range",
                format!("year {y} is not plausible"),
                json!({ "year": y }),
            ));
        }
    }
    v.purchase_km = nonneg(v.purchase_km, "purchase_km")?;
    v.purchase_price = nonneg(v.purchase_price, "purchase_price")?;
    let check = match v.vin.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(raw) => {
            let ch = vin::check(raw, &v.id_kind)?;
            v.vin = Some(ch.normalized.clone());
            Some(ch)
        }
        None => {
            v.vin = None;
            None
        }
    };
    let tx = c.transaction()?;
    if let Some(id) = v.id {
        vehicle(&tx, id)?;
    }
    let id = upsert(
        &tx,
        "vehicles",
        &[
            "kind",
            "name",
            "make",
            "model",
            "year",
            "id_kind",
            "vin",
            "plate",
            "fuel",
            "currency",
            "purchase_date",
            "purchase_price",
            "purchase_km",
            "notes",
            "archived",
        ],
        v.id,
        &[
            &v.kind,
            &v.name,
            &v.make,
            &v.model,
            &v.year,
            &v.id_kind,
            &v.vin,
            &v.plate,
            &v.fuel,
            &v.currency.code(),
            &ds(v.purchase_date),
            &v.purchase_price,
            &v.purchase_km,
            &v.notes,
            &v.archived,
        ],
    )?;
    if let (Some(d), Some(km)) = (v.purchase_date, v.purchase_km) {
        odo::validate(&tx, id, d, km, odo::Src::Purchase, id)?;
    }
    tx.commit()?;
    Ok((vehicle(c, id)?, check))
}

pub fn delete_vehicle(c: &mut Connection, id: i64) -> Result<()> {
    let n = c.execute("DELETE FROM vehicles WHERE id = ?1", [id])?;
    if n == 0 {
        return Err(Error::not_found("vehicle", id));
    }
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Odometer {
    #[serde(default)]
    pub id: Option<i64>,
    pub vehicle_id: i64,
    pub date: Date,
    pub km: i64,
    #[serde(default)]
    pub replaced: bool,
    #[serde(default)]
    pub old_final_km: Option<i64>,
    #[serde(default)]
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Fuel {
    #[serde(default)]
    pub id: Option<i64>,
    pub vehicle_id: i64,
    pub date: Date,
    pub km: i64,
    pub quantity: i64,
    #[serde(default)]
    pub unit: Option<String>,
    #[serde(default)]
    pub amount: Option<i64>,
    #[serde(default)]
    pub currency: Option<Currency>,
    #[serde(default = "yes")]
    pub full: bool,
    #[serde(default)]
    pub missed: bool,
    #[serde(default)]
    pub station: String,
    #[serde(default)]
    pub note: String,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Service {
    #[serde(default)]
    pub id: Option<i64>,
    pub vehicle_id: i64,
    #[serde(default = "default_service_kind")]
    pub kind: String,
    pub date: Date,
    #[serde(default)]
    pub km: Option<i64>,
    pub title: String,
    #[serde(default)]
    pub workshop: String,
    #[serde(default)]
    pub amount: Option<i64>,
    #[serde(default)]
    pub currency: Option<Currency>,
    #[serde(default)]
    pub items: Vec<i64>,
    #[serde(default)]
    pub note: String,
}

fn default_service_kind() -> String {
    "service".into()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Cost {
    #[serde(default)]
    pub id: Option<i64>,
    pub vehicle_id: i64,
    pub date: Date,
    pub category: String,
    pub amount: i64,
    #[serde(default)]
    pub currency: Option<Currency>,
    #[serde(default)]
    pub period_from: Option<Date>,
    #[serde(default)]
    pub period_to: Option<Date>,
    #[serde(default)]
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Part {
    #[serde(default)]
    pub id: Option<i64>,
    pub vehicle_id: i64,
    pub date: Date,
    pub name: String,
    #[serde(default)]
    pub part_number: String,
    #[serde(default)]
    pub brand: String,
    #[serde(default = "one")]
    pub quantity: i64,
    #[serde(default)]
    pub amount: Option<i64>,
    #[serde(default)]
    pub currency: Option<Currency>,
    #[serde(default)]
    pub km: Option<i64>,
    #[serde(default)]
    pub service_id: Option<i64>,
    #[serde(default)]
    pub warranty_until: Option<Date>,
    #[serde(default)]
    pub note: String,
}

fn one() -> i64 {
    1
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Item {
    #[serde(default)]
    pub id: Option<i64>,
    pub vehicle_id: i64,
    pub name: String,
    #[serde(default)]
    pub interval_km: Option<i64>,
    #[serde(default)]
    pub interval_months: Option<i32>,
    #[serde(default)]
    pub base_date: Option<Date>,
    #[serde(default)]
    pub base_km: Option<i64>,
    #[serde(default)]
    pub lead_days: Option<i64>,
    #[serde(default)]
    pub lead_km: Option<i64>,
    #[serde(default)]
    pub template: Option<String>,
    #[serde(default)]
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Document {
    pub id: i64,
    pub vehicle_id: i64,
    pub name: String,
    pub original_name: String,
    pub stored: String,
    pub size: i64,
    pub sha256: String,
    pub added: Date,
    pub category: String,
    pub service_id: Option<i64>,
    pub note: String,
    pub expires: Option<Date>,
    pub cost_id: Option<i64>,
    pub part_id: Option<i64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Odometer,
    Fuel,
    Service,
    Cost,
    Part,
    Item,
    Document,
}

impl Kind {
    pub fn parse(s: &str) -> Result<Kind> {
        Ok(match s {
            "odometer" => Kind::Odometer,
            "fuel" => Kind::Fuel,
            "service" => Kind::Service,
            "cost" => Kind::Cost,
            "part" => Kind::Part,
            "item" => Kind::Item,
            "document" => Kind::Document,
            _ => return Err(Error::invalid(format!("unknown record kind {s:?}"))),
        })
    }
    pub fn table(self) -> &'static str {
        match self {
            Kind::Odometer => "odometer",
            Kind::Fuel => "fuel",
            Kind::Service => "services",
            Kind::Cost => "costs",
            Kind::Part => "parts",
            Kind::Item => "items",
            Kind::Document => "documents",
        }
    }
}

pub fn odometers(c: &Connection, vid: i64) -> Result<Vec<Odometer>> {
    let mut s = c.prepare("SELECT id, vehicle_id, date, km, replaced, old_final_km, note FROM odometer WHERE vehicle_id = ?1 ORDER BY date, km, id")?;
    let v = s
        .query_map([vid], |r| {
            Ok(Odometer {
                id: r.get(0)?,
                vehicle_id: r.get(1)?,
                date: date(r.get(2)?)?,
                km: r.get(3)?,
                replaced: r.get(4)?,
                old_final_km: r.get(5)?,
                note: r.get(6)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(v)
}

pub fn fuels(c: &Connection, vid: i64) -> Result<Vec<Fuel>> {
    let mut s = c.prepare("SELECT id, vehicle_id, date, km, quantity, unit, amount, currency, full, missed, station, note FROM fuel WHERE vehicle_id = ?1 ORDER BY date, km, id")?;
    let v = s
        .query_map([vid], |r| {
            Ok(Fuel {
                id: r.get(0)?,
                vehicle_id: r.get(1)?,
                date: date(r.get(2)?)?,
                km: r.get(3)?,
                quantity: r.get(4)?,
                unit: r.get(5)?,
                amount: r.get(6)?,
                currency: Some(cur(r.get(7)?)?),
                full: r.get(8)?,
                missed: r.get(9)?,
                station: r.get(10)?,
                note: r.get(11)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(v)
}

pub fn services(c: &Connection, vid: i64) -> Result<Vec<Service>> {
    let mut s = c.prepare("SELECT id, vehicle_id, kind, date, km, title, workshop, amount, currency, note FROM services WHERE vehicle_id = ?1 ORDER BY date, id")?;
    let mut v = s
        .query_map([vid], |r| {
            Ok(Service {
                id: r.get(0)?,
                vehicle_id: r.get(1)?,
                kind: r.get(2)?,
                date: date(r.get(3)?)?,
                km: r.get(4)?,
                title: r.get(5)?,
                workshop: r.get(6)?,
                amount: r.get(7)?,
                currency: Some(cur(r.get(8)?)?),
                items: vec![],
                note: r.get(9)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut s = c.prepare("SELECT si.service_id, si.item_id FROM service_items si JOIN services s ON s.id = si.service_id WHERE s.vehicle_id = ?1 ORDER BY si.item_id")?;
    let links = s
        .query_map([vid], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for (sid, iid) in links {
        if let Some(x) = v.iter_mut().find(|x| x.id == Some(sid)) {
            x.items.push(iid);
        }
    }
    Ok(v)
}

pub fn costs(c: &Connection, vid: i64) -> Result<Vec<Cost>> {
    let mut s = c.prepare("SELECT id, vehicle_id, date, category, amount, currency, period_from, period_to, note FROM costs WHERE vehicle_id = ?1 ORDER BY date, id")?;
    let v = s
        .query_map([vid], |r| {
            Ok(Cost {
                id: r.get(0)?,
                vehicle_id: r.get(1)?,
                date: date(r.get(2)?)?,
                category: r.get(3)?,
                amount: r.get(4)?,
                currency: Some(cur(r.get(5)?)?),
                period_from: odate(r.get(6)?)?,
                period_to: odate(r.get(7)?)?,
                note: r.get(8)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(v)
}

pub fn parts(c: &Connection, vid: i64) -> Result<Vec<Part>> {
    let mut s = c.prepare("SELECT id, vehicle_id, date, name, part_number, brand, quantity, amount, currency, km, service_id, warranty_until, note FROM parts WHERE vehicle_id = ?1 ORDER BY date, id")?;
    let v = s
        .query_map([vid], |r| {
            Ok(Part {
                id: r.get(0)?,
                vehicle_id: r.get(1)?,
                date: date(r.get(2)?)?,
                name: r.get(3)?,
                part_number: r.get(4)?,
                brand: r.get(5)?,
                quantity: r.get(6)?,
                amount: r.get(7)?,
                currency: Some(cur(r.get(8)?)?),
                km: r.get(9)?,
                service_id: r.get(10)?,
                warranty_until: odate(r.get(11)?)?,
                note: r.get(12)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(v)
}

pub fn items(c: &Connection, vid: i64) -> Result<Vec<Item>> {
    let mut s = c.prepare("SELECT id, vehicle_id, name, interval_km, interval_months, base_date, base_km, note, lead_days, lead_km, template FROM items WHERE vehicle_id = ?1 ORDER BY name COLLATE NOCASE, id")?;
    let v = s
        .query_map([vid], |r| {
            Ok(Item {
                id: r.get(0)?,
                vehicle_id: r.get(1)?,
                name: r.get(2)?,
                interval_km: r.get(3)?,
                interval_months: r.get(4)?,
                base_date: odate(r.get(5)?)?,
                base_km: r.get(6)?,
                note: r.get(7)?,
                lead_days: r.get(8)?,
                lead_km: r.get(9)?,
                template: r.get(10)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(v)
}

pub fn documents(c: &Connection, vid: i64) -> Result<Vec<Document>> {
    let mut s = c.prepare(&format!(
        "SELECT {DOC_COLS} FROM documents WHERE vehicle_id = ?1 ORDER BY added, id"
    ))?;
    let v = s
        .query_map([vid], doc_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(v)
}

pub const DOC_COLS: &str = "id, vehicle_id, name, original_name, stored, size, sha256, added, category, service_id, note, expires, cost_id, part_id";

pub fn doc_row(r: &Row) -> rusqlite::Result<Document> {
    Ok(Document {
        id: r.get(0)?,
        vehicle_id: r.get(1)?,
        name: r.get(2)?,
        original_name: r.get(3)?,
        stored: r.get(4)?,
        size: r.get(5)?,
        sha256: r.get(6)?,
        added: date(r.get(7)?)?,
        category: r.get(8)?,
        service_id: r.get(9)?,
        note: r.get(10)?,
        expires: odate(r.get(11)?)?,
        cost_id: r.get(12)?,
        part_id: r.get(13)?,
    })
}

pub fn document(c: &Connection, id: i64) -> Result<Document> {
    c.query_row(
        &format!("SELECT {DOC_COLS} FROM documents WHERE id = ?1"),
        [id],
        doc_row,
    )
    .optional()?
    .ok_or_else(|| Error::not_found("document", id))
}

pub fn list(c: &Connection, kind: Kind, vid: i64) -> Result<Value> {
    vehicle(c, vid)?;
    Ok(match kind {
        Kind::Odometer => json!(odometers(c, vid)?),
        Kind::Fuel => json!(fuels(c, vid)?),
        Kind::Service => json!(services(c, vid)?),
        Kind::Cost => json!(costs(c, vid)?),
        Kind::Part => json!(parts(c, vid)?),
        Kind::Item => json!(items(c, vid)?),
        Kind::Document => json!(documents(c, vid)?),
    })
}

fn owned_by(c: &Connection, table: &str, id: i64, vid: i64) -> Result<()> {
    let found: Option<i64> = c
        .query_row(
            &format!("SELECT vehicle_id FROM {table} WHERE id = ?1"),
            [id],
            |r| r.get(0),
        )
        .optional()?;
    match found {
        Some(v) if v == vid => Ok(()),
        Some(_) => Err(Error::invalid(format!(
            "{table} {id} belongs to another vehicle"
        ))),
        None => Err(Error::not_found(table, id)),
    }
}

fn existing(c: &Connection, kind: Kind, id: Option<i64>, vid: i64) -> Result<()> {
    if let Some(id) = id {
        owned_by(c, kind.table(), id, vid)?;
    }
    Ok(())
}

fn upsert(
    c: &Connection,
    table: &str,
    cols: &[&str],
    id: Option<i64>,
    vals: &[&dyn rusqlite::ToSql],
) -> Result<i64> {
    match id {
        Some(id) => {
            let set = cols
                .iter()
                .enumerate()
                .map(|(i, c)| format!("{c} = ?{}", i + 1))
                .collect::<Vec<_>>()
                .join(", ");
            let mut all = vals.to_vec();
            all.push(&id);
            c.execute(
                &format!("UPDATE {table} SET {set} WHERE id = ?{}", cols.len() + 1),
                all.as_slice(),
            )?;
            Ok(id)
        }
        None => {
            let qs = (1..=cols.len())
                .map(|i| format!("?{i}"))
                .collect::<Vec<_>>()
                .join(", ");
            c.execute(
                &format!("INSERT INTO {table} ({}) VALUES ({qs})", cols.join(", ")),
                vals,
            )?;
            Ok(c.last_insert_rowid())
        }
    }
}

pub fn save(c: &mut Connection, kind: Kind, rec: &Value) -> Result<Value> {
    let tx = c.transaction()?;
    let id = save_in(&tx, kind, rec)?;
    tx.commit()?;
    get(c, kind, id)
}

pub fn save_in(tx: &Connection, kind: Kind, rec: &Value) -> Result<i64> {
    let parse = |e: serde_json::Error| Error::invalid(format!("{}: {e}", kind.table()));
    Ok(match kind {
        Kind::Odometer => {
            let mut r: Odometer = serde_json::from_value(rec.clone()).map_err(parse)?;
            let v = vehicle(tx, r.vehicle_id)?;
            existing(tx, kind, r.id, r.vehicle_id)?;
            r.note = text(&r.note, "note", 1000)?;
            nonneg(Some(r.km), "km")?;
            if !r.replaced {
                r.old_final_km = None;
            }
            nonneg(r.old_final_km, "old_final_km")?;
            let id = upsert(
                tx,
                "odometer",
                &[
                    "vehicle_id",
                    "date",
                    "km",
                    "replaced",
                    "old_final_km",
                    "note",
                ],
                r.id,
                &[
                    &r.vehicle_id,
                    &r.date.to_string(),
                    &r.km,
                    &r.replaced,
                    &r.old_final_km,
                    &r.note,
                ],
            )?;
            odo::check_all(tx, v.id.unwrap_or_default(), Some((odo::Src::Odometer, id)))?;
            id
        }
        Kind::Fuel => {
            let mut r: Fuel = serde_json::from_value(rec.clone()).map_err(parse)?;
            let v = vehicle(tx, r.vehicle_id)?;
            existing(tx, kind, r.id, r.vehicle_id)?;
            let unit = r.unit.clone().unwrap_or_else(|| {
                if v.fuel == "electric" {
                    "kwh".into()
                } else {
                    "l".into()
                }
            });
            let unit = one_of(&unit, &["l", "kwh"], "unit")?;
            if r.quantity <= 0 {
                return Err(Error::with(
                    "positive",
                    "quantity must be greater than zero",
                    json!({ "field": "quantity" }),
                ));
            }
            nonneg(Some(r.km), "km")?;
            nonneg(r.amount, "amount")?;
            r.station = text(&r.station, "station", 120)?;
            r.note = text(&r.note, "note", 1000)?;
            let cu = r.currency.unwrap_or(v.currency);
            let id = upsert(
                tx,
                "fuel",
                &[
                    "vehicle_id",
                    "date",
                    "km",
                    "quantity",
                    "unit",
                    "amount",
                    "currency",
                    "full",
                    "missed",
                    "station",
                    "note",
                ],
                r.id,
                &[
                    &r.vehicle_id,
                    &r.date.to_string(),
                    &r.km,
                    &r.quantity,
                    &unit,
                    &r.amount,
                    &cu.code(),
                    &r.full,
                    &r.missed,
                    &r.station,
                    &r.note,
                ],
            )?;
            odo::validate(tx, r.vehicle_id, r.date, r.km, odo::Src::Fuel, id)?;
            id
        }
        Kind::Service => {
            let mut r: Service = serde_json::from_value(rec.clone()).map_err(parse)?;
            let v = vehicle(tx, r.vehicle_id)?;
            existing(tx, kind, r.id, r.vehicle_id)?;
            r.kind = one_of(&r.kind, SERVICE_KINDS, "kind")?;
            r.title = required(&r.title, "title", 200)?;
            r.workshop = text(&r.workshop, "workshop", 120)?;
            r.note = text(&r.note, "note", 4000)?;
            nonneg(r.km, "km")?;
            nonneg(r.amount, "amount")?;
            for i in &r.items {
                owned_by(tx, "items", *i, r.vehicle_id)?;
            }
            let cu = r.currency.unwrap_or(v.currency);
            let id = upsert(
                tx,
                "services",
                &[
                    "vehicle_id",
                    "kind",
                    "date",
                    "km",
                    "title",
                    "workshop",
                    "amount",
                    "currency",
                    "note",
                ],
                r.id,
                &[
                    &r.vehicle_id,
                    &r.kind,
                    &r.date.to_string(),
                    &r.km,
                    &r.title,
                    &r.workshop,
                    &r.amount,
                    &cu.code(),
                    &r.note,
                ],
            )?;
            tx.execute("DELETE FROM service_items WHERE service_id = ?1", [id])?;
            for i in &r.items {
                tx.execute(
                    "INSERT OR IGNORE INTO service_items (service_id, item_id) VALUES (?1, ?2)",
                    [id, *i],
                )?;
            }
            if let Some(km) = r.km {
                odo::validate(tx, r.vehicle_id, r.date, km, odo::Src::Service, id)?;
            }
            id
        }
        Kind::Cost => {
            let mut r: Cost = serde_json::from_value(rec.clone()).map_err(parse)?;
            let v = vehicle(tx, r.vehicle_id)?;
            existing(tx, kind, r.id, r.vehicle_id)?;
            r.category = one_of(&r.category, COST_CATEGORIES, "category")?;
            r.note = text(&r.note, "note", 1000)?;
            if let (Some(a), Some(b)) = (r.period_from, r.period_to) {
                if b < a {
                    return Err(Error::with(
                        "period_order",
                        "the period ends before it starts",
                        json!({}),
                    ));
                }
            }
            let cu = r.currency.unwrap_or(v.currency);
            upsert(
                tx,
                "costs",
                &[
                    "vehicle_id",
                    "date",
                    "category",
                    "amount",
                    "currency",
                    "period_from",
                    "period_to",
                    "note",
                ],
                r.id,
                &[
                    &r.vehicle_id,
                    &r.date.to_string(),
                    &r.category,
                    &r.amount,
                    &cu.code(),
                    &ds(r.period_from),
                    &ds(r.period_to),
                    &r.note,
                ],
            )?
        }
        Kind::Part => {
            let mut r: Part = serde_json::from_value(rec.clone()).map_err(parse)?;
            let v = vehicle(tx, r.vehicle_id)?;
            existing(tx, kind, r.id, r.vehicle_id)?;
            r.name = required(&r.name, "name", 200)?;
            r.part_number = text(&r.part_number, "part_number", 80)?;
            r.brand = text(&r.brand, "brand", 80)?;
            r.note = text(&r.note, "note", 1000)?;
            if r.quantity <= 0 {
                return Err(Error::with(
                    "positive",
                    "quantity must be greater than zero",
                    json!({ "field": "quantity" }),
                ));
            }
            nonneg(r.km, "km")?;
            nonneg(r.amount, "amount")?;
            if let Some(s) = r.service_id {
                owned_by(tx, "services", s, r.vehicle_id)?;
            }
            let cu = r.currency.unwrap_or(v.currency);
            let id = upsert(
                tx,
                "parts",
                &[
                    "vehicle_id",
                    "date",
                    "name",
                    "part_number",
                    "brand",
                    "quantity",
                    "amount",
                    "currency",
                    "km",
                    "service_id",
                    "warranty_until",
                    "note",
                ],
                r.id,
                &[
                    &r.vehicle_id,
                    &r.date.to_string(),
                    &r.name,
                    &r.part_number,
                    &r.brand,
                    &r.quantity,
                    &r.amount,
                    &cu.code(),
                    &r.km,
                    &r.service_id,
                    &ds(r.warranty_until),
                    &r.note,
                ],
            )?;
            if let Some(km) = r.km {
                odo::validate(tx, r.vehicle_id, r.date, km, odo::Src::Part, id)?;
            }
            id
        }
        Kind::Item => {
            let mut r: Item = serde_json::from_value(rec.clone()).map_err(parse)?;
            vehicle(tx, r.vehicle_id)?;
            existing(tx, kind, r.id, r.vehicle_id)?;
            r.name = required(&r.name, "name", 120)?;
            r.note = text(&r.note, "note", 1000)?;
            if r.interval_km.is_none() && r.interval_months.is_none() {
                return Err(Error::with(
                    "interval_required",
                    "give an interval in km, in months or both",
                    json!({}),
                ));
            }
            if r.interval_km.is_some_and(|k| k <= 0)
                || r.interval_months.is_some_and(|m| m <= 0 || m > 1200)
            {
                return Err(Error::with(
                    "positive",
                    "intervals must be greater than zero",
                    json!({ "field": "interval" }),
                ));
            }
            nonneg(r.base_km, "base_km")?;
            nonneg(r.lead_days, "lead_days")?;
            nonneg(r.lead_km, "lead_km")?;
            if r.lead_days.is_some_and(|d| d > 3650) {
                return Err(Error::with(
                    "lead_range",
                    "the lead time cannot exceed 3650 days",
                    json!({ "field": "lead_days" }),
                ));
            }
            let template = r
                .template
                .as_deref()
                .map(|t| text(t, "template", 40))
                .transpose()?
                .filter(|t| !t.is_empty());
            upsert(
                tx,
                "items",
                &[
                    "vehicle_id",
                    "name",
                    "interval_km",
                    "interval_months",
                    "base_date",
                    "base_km",
                    "note",
                    "lead_days",
                    "lead_km",
                    "template",
                ],
                r.id,
                &[
                    &r.vehicle_id,
                    &r.name,
                    &r.interval_km,
                    &r.interval_months,
                    &ds(r.base_date),
                    &r.base_km,
                    &r.note,
                    &r.lead_days,
                    &r.lead_km,
                    &template,
                ],
            )?
        }
        Kind::Document => return Err(Error::invalid("documents are added with add_document")),
    })
}

pub fn get(c: &Connection, kind: Kind, id: i64) -> Result<Value> {
    let vid: i64 = c
        .query_row(
            &format!("SELECT vehicle_id FROM {} WHERE id = ?1", kind.table()),
            [id],
            |r| r.get(0),
        )
        .optional()?
        .ok_or_else(|| Error::not_found(kind.table(), id))?;
    let all = list(c, kind, vid)?;
    Ok(all
        .as_array()
        .and_then(|a| a.iter().find(|x| x["id"] == json!(id)).cloned())
        .unwrap_or(Value::Null))
}

pub fn delete(c: &mut Connection, kind: Kind, id: i64) -> Result<()> {
    if kind == Kind::Document {
        return Err(Error::invalid("documents are removed with delete_document"));
    }
    let tx = c.transaction()?;
    let vid: Option<i64> = tx
        .query_row(
            &format!("SELECT vehicle_id FROM {} WHERE id = ?1", kind.table()),
            [id],
            |r| r.get(0),
        )
        .optional()?;
    let vid = vid.ok_or_else(|| Error::not_found(kind.table(), id))?;
    tx.execute(&format!("DELETE FROM {} WHERE id = ?1", kind.table()), [id])?;
    if kind == Kind::Odometer {
        odo::check_all(&tx, vid, None)?;
    }
    tx.commit()?;
    Ok(())
}
