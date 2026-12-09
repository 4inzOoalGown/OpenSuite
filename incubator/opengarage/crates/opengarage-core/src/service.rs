use crate::export::{self, Data};
use crate::records::{self, Kind, Vehicle};
use crate::{backup, costs, db, docs, odo, reminders, vin, Date, Error, Result};
use rusqlite::Connection;
use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

fn arg<T: DeserializeOwned>(args: &Value, key: &str) -> Result<Option<T>> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => serde_json::from_value(v.clone())
            .map(Some)
            .map_err(|e| Error::invalid(format!("{key}: {e}"))),
    }
}

fn need<T: DeserializeOwned>(args: &Value, key: &str) -> Result<T> {
    arg(args, key)?.ok_or_else(|| Error::invalid(format!("{key}: missing")))
}

fn today(args: &Value) -> Result<Date> {
    Ok(arg::<Date>(args, "today")?.unwrap_or_else(Date::today_utc))
}

pub fn summary(c: &Connection, v: &Vehicle, today: Date) -> Result<Value> {
    let vid = v.id.unwrap_or_default();
    let rs = odo::readings(c, vid)?;
    let items = records::items(c, vid)?;
    let services = records::services(c, vid)?;
    let mut rem: Vec<_> = items
        .iter()
        .map(|i| reminders::for_item(v, i, &services, &rs, today))
        .collect();
    reminders::sort(&mut rem);
    let cur = odo::current(&rs);
    Ok(json!({
        "vehicle": v,
        "current_km": cur.map(|c| c.1),
        "current_date": cur.map(|c| c.0),
        "due": rem.iter().filter(|r| r.status == "due").count(),
        "soon": rem.iter().filter(|r| r.status == "soon").count(),
        "next": rem.first(),
    }))
}

fn slug(s: &str) -> String {
    let s: String = s
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    let s = s
        .split('-')
        .filter(|x| !x.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    if s.is_empty() {
        "vehicle".into()
    } else {
        s.chars().take(40).collect()
    }
}

pub fn export(c: &Connection, data: &Path, args: &Value) -> Result<Value> {
    let vid: i64 = need(args, "vehicle_id")?;
    let kind: String = need(args, "kind")?;
    let lang: String = arg(args, "lang")?.unwrap_or_else(|| "en".into());
    let t = today(args)?;
    let d = Data::load(c, vid)?;
    let (body, ext) = if kind == "report" {
        (export::html(&d, &lang, t), "html")
    } else {
        (export::csv(&d, &kind, t)?, "csv")
    };
    let path = match arg::<PathBuf>(args, "path")? {
        Some(p) => {
            if p.exists() {
                return Err(Error::with(
                    "exists",
                    format!("{} already exists; choose a new file name", p.display()),
                    json!({ "path": p }),
                ));
            }
            p
        }
        None => {
            let dir = data.join("exports");
            std::fs::create_dir_all(&dir)?;
            let base = format!(
                "{}-{kind}-{}",
                slug(&d.vehicle.name),
                crate::stamp(crate::now_secs())
            );
            let mut p = dir.join(format!("{base}.{ext}"));
            let mut n = 2;
            while p.exists() {
                p = dir.join(format!("{base}-{n}.{ext}"));
                n += 1;
            }
            p
        }
    };
    let mut f = std::fs::File::create_new(&path)
        .map_err(|e| Error::io(format!("cannot write {}: {e}", path.display())))?;
    std::io::Write::write_all(&mut f, body.as_bytes())?;
    f.sync_all()?;
    Ok(
        json!({ "path": path, "bytes": body.len(), "sha256": crate::sha256_bytes(body.as_bytes()), "kind": kind }),
    )
}

pub fn timeline(c: &Connection, vid: i64, today: Date) -> Result<Value> {
    let d = Data::load(c, vid)?;
    let mut out = Vec::new();
    for s in &d.services {
        let items: Vec<&str> = s
            .items
            .iter()
            .filter_map(|i| {
                d.items
                    .iter()
                    .find(|x| x.id == Some(*i))
                    .map(|x| x.name.as_str())
            })
            .collect();
        out.push(json!({ "when": s.date, "km": s.km, "type": s.kind, "title": s.title, "detail": s.workshop, "items": items, "amount": s.amount, "currency": s.currency, "id": s.id, "future": false }));
    }
    for p in &d.parts {
        out.push(json!({ "when": p.date, "km": p.km, "type": "part", "title": p.name, "detail": p.part_number, "items": [], "amount": p.amount, "currency": p.currency, "id": p.id, "future": false }));
    }
    for r in d.reminders(today) {
        if let Some(n) = r.next_date {
            out.push(json!({ "when": n, "km": r.due_km, "type": "due", "title": r.item, "detail": r.due_by, "items": [], "amount": null, "currency": null, "id": r.item_id, "future": true, "status": r.status, "estimated": r.estimated }));
        }
    }
    out.sort_by(|a, b| {
        b["when"]
            .as_str()
            .cmp(&a["when"].as_str())
            .then(b["future"].as_bool().cmp(&a["future"].as_bool()))
    });
    Ok(json!(out))
}

pub fn dispatch(data: &Path, cmd: &str, args: &Value) -> Result<Value> {
    match cmd {
        "backup" => {
            return Ok(json!(backup::create(
                data,
                &need::<PathBuf>(args, "path")?
            )?))
        }
        "inspect_backup" => {
            std::fs::create_dir_all(data)?;
            return Ok(json!(backup::inspect(
                &need::<PathBuf>(args, "path")?,
                data
            )?));
        }
        "restore" => {
            let p: PathBuf = need(args, "path")?;
            let mode: String = need(args, "mode")?;
            return Ok(json!(match mode.as_str() {
                "new" => backup::restore_into_new(&p, &need::<PathBuf>(args, "target")?)?,
                "replace" =>
                    backup::restore_replace(&p, data, arg(args, "confirm")?.unwrap_or(false))?,
                _ => return Err(Error::invalid("mode must be new or replace")),
            }));
        }
        "check_vin" => {
            let kind: String = arg(args, "id_kind")?.unwrap_or_else(|| "vin".into());
            return Ok(json!(vin::check(&need::<String>(args, "vin")?, &kind)?));
        }
        "options" => {
            return Ok(json!({
                "fuels": records::FUELS,
                "cost_categories": records::COST_CATEGORIES,
                "service_kinds": records::SERVICE_KINDS,
                "doc_categories": records::DOC_CATEGORIES,
                "exports": export::CSV_KINDS,
                "soon_days": reminders::SOON_DAYS,
                "soon_km": reminders::SOON_KM,
            }))
        }
        _ => {}
    }
    let mut c = db::open(data)?;
    let c = &mut c;
    Ok(match cmd {
        "info" => json!({
            "data": data,
            "database": db::db_path(data),
            "schema_version": db::version(c)?,
            "version": env!("CARGO_PKG_VERSION"),
            "today": Date::today_utc(),
            "counts": backup::counts(c)?,
        }),
        "vehicles" => {
            let t = today(args)?;
            let mut out = Vec::new();
            for v in records::vehicles(c)? {
                out.push(summary(c, &v, t)?);
            }
            json!(out)
        }
        "vehicle" => {
            let v = records::vehicle(c, need(args, "id")?)?;
            summary(c, &v, today(args)?)?
        }
        "save_vehicle" => {
            let v: Vehicle = need(args, "vehicle")?;
            let (v, check) = records::save_vehicle(c, v)?;
            json!({ "vehicle": v, "vin": check })
        }
        "delete_vehicle" => {
            records::delete_vehicle(c, need(args, "id")?)?;
            let removed = docs::collect_garbage(c, data)?;
            json!({ "removed_files": removed })
        }
        "list" => records::list(
            c,
            Kind::parse(&need::<String>(args, "kind")?)?,
            need(args, "vehicle_id")?,
        )?,
        "save" => records::save(
            c,
            Kind::parse(&need::<String>(args, "kind")?)?,
            &need::<Value>(args, "record")?,
        )?,
        "delete" => {
            records::delete(
                c,
                Kind::parse(&need::<String>(args, "kind")?)?,
                need(args, "id")?,
            )?;
            Value::Null
        }
        "readings" => {
            let vid: i64 = need(args, "vehicle_id")?;
            records::vehicle(c, vid)?;
            let rs = odo::readings(c, vid)?;
            let rate = odo::km_per_day(&odo::points(&rs));
            json!({ "readings": rs, "rate": rate })
        }
        "consumption" => json!(Data::load(c, need(args, "vehicle_id")?)?.consumption()),
        "reminders" => {
            let t = today(args)?;
            let ids: Vec<i64> = match arg::<i64>(args, "vehicle_id")? {
                Some(v) => vec![v],
                None => records::vehicles(c)?
                    .into_iter()
                    .filter(|v| !v.archived)
                    .filter_map(|v| v.id)
                    .collect(),
            };
            let mut all = Vec::new();
            for id in ids {
                all.extend(Data::load(c, id)?.reminders(t));
            }
            reminders::sort(&mut all);
            json!(all)
        }
        "costs" => {
            let d = Data::load(c, need(args, "vehicle_id")?)?;
            let es = d.entries();
            json!({ "report": costs::report(&es, &d.readings), "entries": es, "purchase": { "amount": d.vehicle.purchase_price, "currency": d.vehicle.currency } })
        }
        "timeline" => timeline(c, need(args, "vehicle_id")?, today(args)?)?,
        "add_document" => {
            let path: PathBuf = need(args, "path")?;
            json!(docs::add(
                c,
                data,
                docs::NewDoc {
                    vehicle_id: need(args, "vehicle_id")?,
                    source: &path,
                    name: arg(args, "name")?,
                    category: arg(args, "category")?,
                    service_id: arg(args, "service_id")?,
                    note: arg(args, "note")?.unwrap_or_default(),
                    today: today(args)?,
                },
            )?)
        }
        "update_document" => json!(docs::update(
            c,
            need(args, "id")?,
            &need::<String>(args, "name")?,
            &arg::<String>(args, "category")?.unwrap_or_else(|| "other".into()),
            &arg::<String>(args, "note")?.unwrap_or_default()
        )?),
        "delete_document" => {
            docs::delete(c, data, need(args, "id")?)?;
            Value::Null
        }
        "check_documents" => {
            let vid: i64 = need(args, "vehicle_id")?;
            json!(records::documents(c, vid)?
                .iter()
                .map(|d| docs::check(data, d))
                .collect::<Vec<_>>())
        }
        "document_path" => json!(docs::verified_path(c, data, need(args, "id")?)?),
        "export" => export(c, data, args)?,
        other => return Err(Error::invalid(format!("unknown command {other}"))),
    })
}
