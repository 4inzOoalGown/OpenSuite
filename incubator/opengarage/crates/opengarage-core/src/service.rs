use crate::export::{self, Data};
use crate::records::{self, Kind, Vehicle};
use crate::{
    backup, costs, db, docs, maintenance, obd, odo, pdf, reminders, vin, Date, Error, Result,
};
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
    let d = Data::load(c, v.id.unwrap_or_default())?;
    let rem = d.all_reminders(today);
    let cur = odo::current(&d.readings);
    Ok(json!({
        "vehicle": v,
        "current_km": cur.map(|c| c.1),
        "current_date": cur.map(|c| c.0),
        "overdue": rem.iter().filter(|r| r.status == "overdue").count(),
        "due": rem.iter().filter(|r| r.status == "due").count(),
        "soon": rem.iter().filter(|r| r.status == "soon").count(),
        "next": rem.first(),
    }))
}

pub(crate) fn publish_new(tmp: &Path, path: &Path) -> Result<()> {
    let exists = || {
        Error::with(
            "exists",
            format!("{} already exists; choose a new file name", path.display()),
            json!({ "path": path }),
        )
    };
    match std::fs::hard_link(tmp, path) {
        Ok(()) => {
            let _ = std::fs::remove_file(tmp);
            Ok(())
        }
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Err(exists()),
        Err(_) => {
            if path.exists() {
                return Err(exists());
            }
            std::fs::rename(tmp, path)?;
            Ok(())
        }
    }
}

pub fn write_new(path: &Path, bytes: &[u8]) -> Result<()> {
    let exists = |p: &Path| {
        Error::with(
            "exists",
            format!("{} already exists; choose a new file name", p.display()),
            json!({ "path": p }),
        )
    };
    if path.exists() {
        return Err(exists(path));
    }
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    if !parent.is_dir() {
        return Err(Error::with(
            "no_folder",
            format!("the folder {} does not exist", parent.display()),
            json!({ "path": parent }),
        ));
    }
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let tmp = parent.join(format!(
        ".{name}.{}-{}.part",
        crate::pid(),
        crate::now_secs()
    ));
    let res = (|| -> Result<()> {
        let mut f = std::fs::File::create_new(&tmp)
            .map_err(|e| Error::io(format!("cannot write {}: {e}", tmp.display())))?;
        std::io::Write::write_all(&mut f, bytes)?;
        f.sync_all()?;
        drop(f);
        publish_new(&tmp, path)
    })();
    if res.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    res
}

fn record_verified(data: &Path, i: &backup::Inspection) {
    if !i.ok {
        return;
    }
    if let Ok(c) = db::open(data) {
        let v = json!({ "path": i.path, "sha256": i.archive_sha256, "size": i.archive_size, "verified_at": crate::now_secs(),
            "created": i.manifest.as_ref().map(|m| m.created) });
        let _ = db::set_setting(&c, "last_verified_backup", &v.to_string());
    }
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
    let (from, to): (Option<Date>, Option<Date>) = (arg(args, "from")?, arg(args, "to")?);
    if let (Some(a), Some(b)) = (from, to) {
        if b < a {
            return Err(Error::with(
                "period_order",
                "the period ends before it starts",
                json!({}),
            ));
        }
    }
    let (body, ext) = match kind.as_str() {
        "report" => (export::html(&d, &lang, t).into_bytes(), "html"),
        "pdf" => (
            pdf::report(
                &d,
                &pdf::Options {
                    from,
                    to,
                    lang: lang.clone(),
                    today: t,
                },
            )?,
            "pdf",
        ),
        _ => (export::csv(&d, &kind, t)?.into_bytes(), "csv"),
    };
    let path = match arg::<PathBuf>(args, "path")? {
        Some(p) => p,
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
    write_new(&path, &body)?;
    Ok(
        json!({ "path": path, "bytes": body.len(), "sha256": crate::sha256_bytes(&body), "kind": kind }),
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
    for r in obd::list(c, Some(vid))? {
        out.push(json!({ "when": r.date, "km": r.km, "type": "diagnostic", "title": r.kind, "detail": "", "items": obd::codes(&r), "count": obd::count(&r), "amount": null, "currency": null, "id": r.id, "future": false }));
    }
    for r in d.all_reminders(today) {
        if let Some(n) = r.next_date {
            let (ty, id) = if r.source == "document" {
                ("expiry", r.document_id.unwrap_or_default())
            } else {
                ("due", r.item_id)
            };
            out.push(json!({ "when": n, "km": r.due_km, "type": ty, "title": r.item, "detail": r.due_by, "items": [], "amount": null, "currency": null, "id": id, "future": true, "status": r.status, "estimated": r.estimated }));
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
            let p: PathBuf = need(args, "path")?;
            let created = backup::create(data, &p)?;
            let mut out = json!(created);
            if arg::<bool>(args, "verify")?.unwrap_or(false) {
                let i = backup::verify(&p, data);
                record_verified(data, &i);
                out["verification"] = json!(i);
            }
            return Ok(out);
        }
        "verify_backup" => {
            std::fs::create_dir_all(data)?;
            let i = backup::verify(&need::<PathBuf>(args, "path")?, data);
            record_verified(data, &i);
            return Ok(json!(i));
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
                "trend_months": costs::TREND_MONTHS,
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
                all.extend(Data::load(c, id)?.all_reminders(t));
            }
            reminders::sort(&mut all);
            json!(all)
        }
        "costs" => {
            let d = Data::load(c, need(args, "vehicle_id")?)?;
            let es = d.entries();
            json!({ "report": costs::report(&es, &d.readings), "entries": es, "purchase": { "amount": d.vehicle.purchase_price, "currency": d.vehicle.currency } })
        }
        "obd_sync" => obd::sync(c, data, arg(args, "offset_min")?.unwrap_or(0))?,
        "obd_import" => {
            let p: PathBuf = need(args, "path")?;
            json!(obd::import_file(
                c,
                &p,
                arg(args, "offset_min")?.unwrap_or(0)
            )?)
        }
        "diagnostics" => json!(obd::list(c, arg(args, "vehicle_id")?)?),
        "assign_diagnostic" => json!(obd::assign(
            c,
            need(args, "id")?,
            need(args, "vehicle_id")?
        )?),
        "delete_diagnostic" => {
            obd::delete(c, need(args, "id")?)?;
            Value::Null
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
                    cost_id: arg(args, "cost_id")?,
                    part_id: arg(args, "part_id")?,
                    expires: arg(args, "expires")?,
                    note: arg(args, "note")?.unwrap_or_default(),
                    today: today(args)?,
                },
            )?)
        }
        "update_document" => {
            let u: docs::DocUpdate = serde_json::from_value(args.clone())
                .map_err(|e| Error::invalid(format!("update_document: {e}")))?;
            json!(docs::update(c, &u)?)
        }
        "find_documents" => {
            let f: docs::Filter = serde_json::from_value(args.clone())
                .map_err(|e| Error::invalid(format!("find_documents: {e}")))?;
            json!(docs::find(c, &f, today(args)?)?)
        }
        "verify_documents" => json!(docs::verify_all(c, data, arg(args, "vehicle_id")?)?),
        "settings" => {
            let last: Option<Value> =
                db::setting(c, "last_verified_backup")?.and_then(|s| serde_json::from_str(&s).ok());
            json!({ "lead": maintenance::lead(c)?, "last_verified_backup": last })
        }
        "set_lead" => json!(maintenance::set_lead(c, need(args, "lead")?)?),
        "templates" => maintenance::templates(
            c,
            need(args, "vehicle_id")?,
            &arg::<String>(args, "lang")?.unwrap_or_else(|| "en".into()),
        )?,
        "apply_templates" => maintenance::apply_templates(
            c,
            need(args, "vehicle_id")?,
            &need::<Vec<maintenance::NewItem>>(args, "items")?,
        )?,
        "complete_item" => {
            let d: maintenance::Done = serde_json::from_value(args.clone())
                .map_err(|e| Error::invalid(format!("complete_item: {e}")))?;
            maintenance::complete(c, &d)?
        }
        "postpone_item" => {
            let p: maintenance::Postpone = serde_json::from_value(args.clone())
                .map_err(|e| Error::invalid(format!("postpone_item: {e}")))?;
            json!(maintenance::postpone(c, &p)?)
        }
        "cancel_postponement" => {
            maintenance::cancel_postponement(c, need(args, "id")?, today(args)?)?;
            Value::Null
        }
        "item_history" => maintenance::history(c, need(args, "item_id")?, today(args)?)?,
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
