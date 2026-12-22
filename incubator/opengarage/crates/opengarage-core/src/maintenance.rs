use crate::odo;
use crate::records::{self, Item, Kind, Vehicle};
use crate::reminders::{self, Lead, Reminder};
use crate::{db, Date, Error, Result};
use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct ItemEvent {
    pub id: i64,
    pub item_id: i64,
    pub kind: String,
    pub date: Date,
    pub until_date: Option<Date>,
    pub until_km: Option<i64>,
    pub reason: String,
    pub service_id: Option<i64>,
    pub ended: Option<Date>,
}

fn event_row(r: &rusqlite::Row) -> rusqlite::Result<ItemEvent> {
    let d = |s: Option<String>| s.and_then(|x| Date::parse(&x));
    Ok(ItemEvent {
        id: r.get(0)?,
        item_id: r.get(1)?,
        kind: r.get(2)?,
        date: d(r.get(3)?).unwrap_or(Date::from_days(0)),
        until_date: d(r.get(4)?),
        until_km: r.get(5)?,
        reason: r.get(6)?,
        service_id: r.get(7)?,
        ended: d(r.get(8)?),
    })
}

const EVENT_COLS: &str =
    "e.id, e.item_id, e.kind, e.date, e.until_date, e.until_km, e.reason, e.service_id, e.ended";

pub fn events(c: &Connection, vid: i64) -> Result<Vec<ItemEvent>> {
    let mut s = c.prepare(&format!(
        "SELECT {EVENT_COLS} FROM item_events e JOIN items i ON i.id = e.item_id WHERE i.vehicle_id = ?1 ORDER BY e.date, e.id"
    ))?;
    let v = s
        .query_map([vid], event_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(v)
}

pub fn lead(c: &Connection) -> Result<Lead> {
    let get = |k: &str, d: i64| -> Result<i64> {
        Ok(db::setting(c, k)?.and_then(|v| v.parse().ok()).unwrap_or(d))
    };
    Ok(Lead {
        days: get("soon_days", reminders::SOON_DAYS)?,
        km: get("soon_km", reminders::SOON_KM)?,
    })
}

pub fn set_lead(c: &Connection, l: Lead) -> Result<Lead> {
    if !(0..=3650).contains(&l.days) || !(0..=1_000_000).contains(&l.km) {
        return Err(Error::with(
            "lead_range",
            "the lead must be 0 to 3650 days and 0 to 1,000,000 km",
            json!({}),
        ));
    }
    db::set_setting(c, "soon_days", &l.days.to_string())?;
    db::set_setting(c, "soon_km", &l.km.to_string())?;
    Ok(l)
}

pub struct Template {
    pub key: &'static str,
    pub en: &'static str,
    pub de: &'static str,
    pub km: Option<i64>,
    pub months: Option<i32>,
    pub car: bool,
    pub motorcycle: bool,
    pub engine: Engine,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Engine {
    Any,
    Combustion,
    Electric,
}

#[allow(clippy::too_many_arguments)]
const fn t(
    key: &'static str,
    en: &'static str,
    de: &'static str,
    km: Option<i64>,
    months: Option<i32>,
    car: bool,
    motorcycle: bool,
    engine: Engine,
) -> Template {
    Template {
        key,
        en,
        de,
        km,
        months,
        car,
        motorcycle,
        engine,
    }
}

pub const TEMPLATES: &[Template] = &[
    t(
        "oil",
        "Oil and filter",
        "Öl und Ölfilter",
        Some(15_000),
        Some(12),
        true,
        false,
        Engine::Combustion,
    ),
    t(
        "moto_oil",
        "Oil and filter",
        "Öl und Ölfilter",
        Some(6_000),
        Some(12),
        false,
        true,
        Engine::Combustion,
    ),
    t(
        "mfk",
        "MFK inspection",
        "MFK-Prüfung",
        None,
        Some(36),
        true,
        true,
        Engine::Any,
    ),
    t(
        "brake_fluid",
        "Brake fluid",
        "Bremsflüssigkeit",
        None,
        Some(24),
        true,
        true,
        Engine::Any,
    ),
    t(
        "tyres",
        "Seasonal tyre change",
        "Radwechsel Sommer/Winter",
        None,
        Some(6),
        true,
        false,
        Engine::Any,
    ),
    t(
        "air_filter",
        "Air filter",
        "Luftfilter",
        Some(30_000),
        Some(24),
        true,
        true,
        Engine::Combustion,
    ),
    t(
        "cabin_filter",
        "Cabin filter",
        "Innenraumfilter",
        Some(30_000),
        Some(24),
        true,
        false,
        Engine::Any,
    ),
    t(
        "spark_plugs",
        "Spark plugs",
        "Zündkerzen",
        Some(60_000),
        Some(48),
        true,
        true,
        Engine::Combustion,
    ),
    t(
        "timing_belt",
        "Timing belt",
        "Zahnriemen",
        Some(120_000),
        Some(72),
        true,
        false,
        Engine::Combustion,
    ),
    t(
        "coolant",
        "Coolant",
        "Kühlflüssigkeit",
        Some(100_000),
        Some(48),
        true,
        true,
        Engine::Any,
    ),
    t(
        "battery_12v",
        "12 V battery check",
        "12-V-Batterie prüfen",
        None,
        Some(24),
        true,
        false,
        Engine::Electric,
    ),
    t(
        "chain",
        "Chain and sprockets",
        "Kettensatz",
        Some(20_000),
        None,
        false,
        true,
        Engine::Any,
    ),
    t(
        "chain_lube",
        "Chain cleaning and lubrication",
        "Kette reinigen und schmieren",
        Some(800),
        None,
        false,
        true,
        Engine::Any,
    ),
    t(
        "valves",
        "Valve clearance",
        "Ventilspiel",
        Some(24_000),
        None,
        false,
        true,
        Engine::Combustion,
    ),
];

pub fn applies(tp: &Template, v: &Vehicle) -> bool {
    let kind_ok = if v.kind == "motorcycle" {
        tp.motorcycle
    } else {
        tp.car
    };
    let electric = v.fuel == "electric";
    kind_ok
        && match tp.engine {
            Engine::Any => true,
            Engine::Combustion => !electric,
            Engine::Electric => electric,
        }
}

pub fn templates(c: &Connection, vid: i64, lang: &str) -> Result<Value> {
    let v = records::vehicle(c, vid)?;
    let have: Vec<String> = records::items(c, vid)?
        .iter()
        .map(|i| i.name.to_lowercase())
        .collect();
    let used: Vec<String> = records::items(c, vid)?
        .into_iter()
        .filter_map(|i| i.template)
        .collect();
    Ok(json!(TEMPLATES
        .iter()
        .filter(|tp| applies(tp, &v))
        .map(|tp| {
            let name = if lang == "de" { tp.de } else { tp.en };
            let exists = used.iter().any(|u| u == tp.key) || have.contains(&name.to_lowercase());
            json!({ "key": tp.key, "name": name, "interval_km": tp.km, "interval_months": tp.months, "exists": exists })
        })
        .collect::<Vec<_>>()))
}

#[derive(Debug, Clone, Deserialize)]
pub struct NewItem {
    #[serde(default)]
    pub template: Option<String>,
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
}

pub fn apply_templates(c: &mut Connection, vid: i64, items: &[NewItem]) -> Result<Value> {
    let tx = c.transaction()?;
    records::vehicle(&tx, vid)?;
    let mut existing: Vec<String> = records::items(&tx, vid)?
        .iter()
        .map(|i| i.name.trim().to_lowercase())
        .collect();
    let mut created = Vec::new();
    let mut skipped = Vec::new();
    for it in items {
        let key = it.name.trim().to_lowercase();
        if existing.contains(&key) {
            skipped.push(it.name.trim().to_string());
            continue;
        }
        let id = records::save_in(
            &tx,
            Kind::Item,
            &json!({ "vehicle_id": vid, "name": it.name, "interval_km": it.interval_km, "interval_months": it.interval_months,
                "base_date": it.base_date, "base_km": it.base_km, "lead_days": it.lead_days, "lead_km": it.lead_km, "template": it.template }),
        )
        .map_err(|e| {
            let mut p = e.params.clone();
            p["item"] = json!(it.name);
            Error::with(e.code, format!("{}: {}", it.name, e.msg), p)
        })?;
        existing.push(key);
        created.push(id);
    }
    tx.commit()?;
    Ok(json!({ "created": created, "skipped": skipped }))
}

fn item_of(c: &Connection, id: i64) -> Result<Item> {
    let vid: i64 = c
        .query_row("SELECT vehicle_id FROM items WHERE id = ?1", [id], |r| {
            r.get(0)
        })
        .optional()?
        .ok_or_else(|| Error::not_found("item", id))?;
    records::items(c, vid)?
        .into_iter()
        .find(|i| i.id == Some(id))
        .ok_or_else(|| Error::not_found("item", id))
}

#[derive(Debug, Clone, Deserialize)]
pub struct Done {
    pub item_id: i64,
    pub date: Date,
    #[serde(default)]
    pub km: Option<i64>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub workshop: String,
    #[serde(default)]
    pub amount: Option<i64>,
    #[serde(default)]
    pub currency: Option<crate::Currency>,
    #[serde(default)]
    pub note: String,
}

pub fn complete(c: &mut Connection, d: &Done) -> Result<Value> {
    let tx = c.transaction()?;
    let item = item_of(&tx, d.item_id)?;
    let vid = item.vehicle_id;
    let kind = d.kind.clone().unwrap_or_else(|| {
        if item.template.as_deref() == Some("mfk") {
            "inspection".into()
        } else {
            "service".into()
        }
    });
    let title = d
        .title
        .clone()
        .filter(|t| !t.trim().is_empty())
        .unwrap_or_else(|| item.name.clone());
    let sid = records::save_in(
        &tx,
        Kind::Service,
        &json!({ "vehicle_id": vid, "kind": kind, "date": d.date, "km": d.km, "title": title, "workshop": d.workshop,
            "amount": d.amount, "currency": d.currency, "items": [d.item_id], "note": d.note }),
    )?;
    tx.execute(
        "INSERT INTO item_events (item_id, kind, date, service_id) VALUES (?1, 'done', ?2, ?3)",
        rusqlite::params![d.item_id, d.date.to_string(), sid],
    )?;
    let eid = tx.last_insert_rowid();
    tx.commit()?;
    Ok(json!({ "service": records::get(c, Kind::Service, sid)?, "event_id": eid }))
}

#[derive(Debug, Clone, Deserialize)]
pub struct Postpone {
    pub item_id: i64,
    pub date: Date,
    #[serde(default)]
    pub until_date: Option<Date>,
    #[serde(default)]
    pub until_km: Option<i64>,
    pub reason: String,
}

pub fn postpone(c: &mut Connection, p: &Postpone) -> Result<ItemEvent> {
    let reason = p.reason.trim();
    if reason.is_empty() {
        return Err(Error::with(
            "required",
            "give a reason for postponing",
            json!({ "field": "reason" }),
        ));
    }
    if reason.chars().count() > 500 {
        return Err(Error::with(
            "too_long",
            "reason is longer than 500 characters",
            json!({ "field": "reason", "max": 500 }),
        ));
    }
    if p.until_date.is_none() && p.until_km.is_none() {
        return Err(Error::with(
            "postpone_target",
            "give a new date, a new odometer value or both",
            json!({}),
        ));
    }
    if let Some(u) = p.until_date {
        if u <= p.date {
            return Err(Error::with(
                "postpone_date",
                "the new date must be after the day it is postponed",
                json!({ "date": p.date }),
            ));
        }
    }
    let tx = c.transaction()?;
    let item = item_of(&tx, p.item_id)?;
    if let Some(k) = p.until_km {
        let cur = odo::current(&odo::readings(&tx, item.vehicle_id)?).map(|c| c.1);
        if k < 0 || cur.is_some_and(|c| k <= c) {
            return Err(Error::with(
                "postpone_km",
                "the new odometer value must be above the current reading",
                json!({ "km": cur }),
            ));
        }
    }
    tx.execute(
        "INSERT INTO item_events (item_id, kind, date, until_date, until_km, reason) VALUES (?1, 'postponed', ?2, ?3, ?4, ?5)",
        rusqlite::params![p.item_id, p.date.to_string(), p.until_date.map(|d| d.to_string()), p.until_km, reason],
    )?;
    let id = tx.last_insert_rowid();
    tx.commit()?;
    event(c, id)
}

pub fn event(c: &Connection, id: i64) -> Result<ItemEvent> {
    c.query_row(
        &format!("SELECT {EVENT_COLS} FROM item_events e WHERE e.id = ?1"),
        [id],
        event_row,
    )
    .optional()?
    .ok_or_else(|| Error::not_found("item_event", id))
}

pub fn cancel_postponement(c: &Connection, id: i64, today: Date) -> Result<()> {
    let n = c.execute(
        "UPDATE item_events SET ended = ?2 WHERE id = ?1 AND kind = 'postponed' AND ended IS NULL",
        rusqlite::params![id, today.to_string()],
    )?;
    if n == 0 {
        return Err(Error::not_found("postponement", id));
    }
    Ok(())
}

pub fn reminder(c: &Connection, item_id: i64, today: Date) -> Result<Reminder> {
    let item = item_of(c, item_id)?;
    let v = records::vehicle(c, item.vehicle_id)?;
    let rs = odo::readings(c, item.vehicle_id)?;
    let svc = records::services(c, item.vehicle_id)?;
    let ev = events(c, item.vehicle_id)?;
    Ok(reminders::for_item(
        &v,
        &item,
        &svc,
        &rs,
        today,
        lead(c)?,
        &ev,
    ))
}

pub fn history(c: &Connection, item_id: i64, today: Date) -> Result<Value> {
    let item = item_of(c, item_id)?;
    let vid = item.vehicle_id;
    let rs = odo::readings(c, vid)?;
    let ev: Vec<ItemEvent> = events(c, vid)?
        .into_iter()
        .filter(|e| e.item_id == item_id)
        .collect();
    let mut svcs: Vec<_> = records::services(c, vid)?
        .into_iter()
        .filter(|s| s.items.contains(&item_id))
        .collect();
    svcs.sort_by_key(|s| (s.date, s.km, s.id));
    let mut out = Vec::new();
    let mut prev: Option<(Date, Option<i64>)> = None;
    for s in &svcs {
        let sid = s.id.unwrap_or_default();
        let km =
            s.km.and_then(|_| odo::effective_at(&rs, odo::Src::Service, sid));
        let (days_since, km_since) = match prev {
            Some((d, k)) => (Some(d.days_until(s.date)), km.zip(k).map(|(a, b)| a - b)),
            None => (None, None),
        };
        let marked = ev
            .iter()
            .any(|e| e.kind == "done" && e.service_id == Some(sid));
        out.push(json!({ "type": "done", "date": s.date, "km": km, "service_id": sid, "kind": s.kind, "title": s.title, "workshop": s.workshop,
            "amount": s.amount, "currency": s.currency, "days_since": days_since, "km_since": km_since, "from_reminder": marked }));
        prev = Some((s.date, km));
    }
    for e in ev.iter().filter(|e| e.kind == "postponed") {
        out.push(json!({ "type": "postponed", "date": e.date, "event_id": e.id, "until_date": e.until_date, "until_km": e.until_km, "reason": e.reason, "ended": e.ended }));
    }
    if item.base_date.is_some() || item.base_km.is_some() {
        out.push(json!({ "type": "base", "date": item.base_date, "km": item.base_km }));
    }
    out.sort_by(|a, b| {
        b["date"]
            .as_str()
            .unwrap_or("")
            .cmp(a["date"].as_str().unwrap_or(""))
    });
    Ok(json!({ "item": item, "reminder": reminder(c, item_id, today)?, "entries": out }))
}
