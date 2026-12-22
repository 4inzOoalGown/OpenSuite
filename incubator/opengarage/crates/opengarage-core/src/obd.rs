use crate::records::{self, Kind, Vehicle};
use crate::{odo, vin, Date, Error, Result};
use rusqlite::{params, Connection, OptionalExtension, Row, Transaction, TransactionBehavior};
use serde::Serialize;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

pub const FORMAT: &str = "openobd.garage-export";
pub const VERSION: u64 = 2;
const MAX_BYTES: u64 = 4 << 20;
const MAX_KM: f64 = 9_999_999.0;

#[derive(Debug, Clone, Serialize)]
pub struct Diagnostic {
    pub id: i64,
    pub vehicle_id: Option<i64>,
    #[serde(skip)]
    session: Option<String>,
    pub kind: String,
    pub date: Date,
    pub read_at: String,
    pub vin: Option<String>,
    pub name: Option<String>,
    pub km: Option<i64>,
    pub km_state: String,
    pub body: Value,
}

struct Message {
    source: String,
    session: Option<String>,
    kind: String,
    date: Date,
    read_at: String,
    vin: Option<String>,
    name: Option<String>,
    km: Option<i64>,
    body: Value,
}

const COLS: &str = "id, vehicle_id, kind, date, read_at, vin, name, km, km_state, body, session";

fn row(r: &Row) -> rusqlite::Result<Diagnostic> {
    let bad = |i| rusqlite::Error::InvalidColumnType(i, "text".into(), rusqlite::types::Type::Text);
    Ok(Diagnostic {
        id: r.get(0)?,
        vehicle_id: r.get(1)?,
        kind: r.get(2)?,
        date: Date::parse(&r.get::<_, String>(3)?).ok_or_else(|| bad(3))?,
        read_at: r.get(4)?,
        vin: r.get(5)?,
        name: r.get(6)?,
        km: r.get(7)?,
        km_state: r.get(8)?,
        body: serde_json::from_str(&r.get::<_, String>(9)?).map_err(|_| bad(9))?,
        session: r.get(10)?,
    })
}

// OpenOBD liegt im Nachbarordner
pub fn outbox(data: &Path) -> Option<PathBuf> {
    let dir = match std::env::var_os("OPENOBD_DATA") {
        Some(d) => PathBuf::from(d),
        None => {
            let name = data.file_name()?.to_str()?;
            if !name.contains("opengarage") {
                return None;
            }
            data.with_file_name(name.replace("opengarage", "openobd"))
        }
    };
    Some(dir.join("garage-outbox"))
}

fn invalid(why: impl Into<String>) -> Error {
    Error::new("obd_invalid", why)
}

fn local_date(iso: &str, offset_min: i64) -> Option<Date> {
    let d = Date::parse(iso.get(..10)?)?;
    let n = |a: usize, b: usize| iso.get(a..b)?.parse::<i64>().ok();
    if iso.get(10..11)? != "T" || !iso.ends_with('Z') {
        return None;
    }
    let min = n(11, 13)? * 60 + n(14, 16)? + offset_min.clamp(-1440, 1440);
    Some(d.add_days(min.div_euclid(1440)))
}

fn codes_valid(v: &Value) -> bool {
    v.as_array().is_some_and(|l| {
        l.iter().all(|d| {
            d["code"]
                .as_str()
                .is_some_and(|c| !c.is_empty() && c.len() <= 12)
        })
    })
}

fn parse(m: &Value, offset_min: i64) -> Result<Message> {
    if m["format"] != FORMAT {
        return Err(invalid("not a file from OpenOBD"));
    }
    let version = m["version"].as_u64().unwrap_or(0);
    if version > VERSION {
        return Err(Error::new("obd_newer", "written by a newer OpenOBD"));
    }
    if m["simulated"] != false {
        return Err(Error::new(
            "obd_simulated",
            "simulator readings are not stored",
        ));
    }
    let d = &m["diagnostics"];
    let kind = if version < 2 {
        "obd"
    } else {
        m["kind"].as_str().unwrap_or("")
    };
    let body = match kind {
        "obd" if codes_valid(&d["dtcs"]) => json!({ "dtcs": d["dtcs"] }),
        "bmw"
            if m["bmw"]["units"].as_array().is_some_and(|l| {
                l.iter()
                    .all(|u| u["addr"].is_string() && codes_valid(&u["faults"]))
            }) =>
        {
            json!({ "complete": m["bmw"]["complete"], "units": m["bmw"]["units"] })
        }
        "coding" if m["coding"]["values"].is_u64() => m["coding"].clone(),
        _ => return Err(invalid("the reading is incomplete")),
    };
    let read_at = m["read_at"]
        .as_str()
        .or(d["read_at"].as_str())
        .ok_or_else(|| invalid("the reading has no date"))?
        .to_string();
    let date =
        local_date(&read_at, offset_min).ok_or_else(|| invalid("the reading has no valid date"))?;
    let vin = m["vehicle"]["vin"]
        .as_str()
        .and_then(|s| vin::check(s, "vin").ok())
        .map(|c| c.normalized);
    let source = match m["id"].as_str() {
        Some(s) if version >= 2 => format!("obd-{s}"),
        _ => format!(
            "report-{}-{read_at}-{}",
            m["report_id"],
            vin.as_deref().unwrap_or("")
        ),
    };
    Ok(Message {
        source,
        session: m["session"].as_str().map(String::from),
        kind: kind.into(),
        date,
        read_at,
        vin,
        name: m["vehicle"]["name"]
            .as_str()
            .map(|s| s.trim().chars().take(80).collect::<String>())
            .filter(|s| !s.is_empty()),
        km: m["odometer_km"]
            .as_f64()
            .filter(|k| (0.0..=MAX_KM).contains(k))
            .map(|k| k.floor() as i64),
        body,
    })
}

fn owner(c: &Connection, vin: Option<&str>, session: Option<&str>) -> Result<Option<i64>> {
    let Some(vin) = vin else {
        return Ok(c
            .query_row(
                "SELECT vehicle_id FROM diagnostics WHERE session = ?1 AND vin IS NULL AND vehicle_id IS NOT NULL LIMIT 1",
                [session],
                |r| r.get(0),
            )
            .optional()?);
    };
    let mut l: Vec<Vehicle> = records::vehicles(c)?
        .into_iter()
        .filter(|v| v.id_kind == "vin" && v.vin.as_deref() == Some(vin))
        .collect();
    if l.iter().any(|v| !v.archived) {
        l.retain(|v| !v.archived);
    }
    Ok(match l.as_slice() {
        [v] => v.id,
        _ => None,
    })
}

fn begin(c: &mut Connection) -> Result<Transaction<'_>> {
    Ok(c.transaction_with_behavior(TransactionBehavior::Immediate)?)
}

fn add_km(tx: &mut Transaction, vid: i64, date: Date, km: Option<i64>) -> Result<&'static str> {
    let Some(km) = km else { return Ok("none") };
    let known = odo::readings(tx, vid)?
        .iter()
        .any(|r| r.date == date && r.km >= km);
    if known {
        return Ok("known");
    }
    let sp = tx.savepoint()?;
    let rec = json!({ "vehicle_id": vid, "date": date, "km": km, "note": "OpenOBD" });
    match records::save_in(&sp, Kind::Odometer, &rec) {
        Ok(_) => {
            sp.commit()?;
            Ok("added")
        }
        Err(e) if e.code.starts_with("odometer") => {
            drop(sp);
            Ok("refused")
        }
        Err(e) => Err(e),
    }
}

pub fn list(c: &Connection, vid: Option<i64>) -> Result<Vec<Diagnostic>> {
    let sql = format!(
        "SELECT {COLS} FROM diagnostics WHERE vehicle_id IS ?1 ORDER BY read_at DESC, id DESC"
    );
    let mut st = c.prepare(&sql)?;
    let l = st.query_map([vid], row)?.collect::<rusqlite::Result<_>>()?;
    Ok(l)
}

fn get(c: &Connection, id: i64) -> Result<Diagnostic> {
    c.query_row(
        &format!("SELECT {COLS} FROM diagnostics WHERE id = ?1"),
        [id],
        row,
    )
    .optional()?
    .ok_or_else(|| Error::not_found("diagnostic", id))
}

pub fn delete(c: &Connection, id: i64) -> Result<()> {
    match c.execute("DELETE FROM diagnostics WHERE id = ?1", [id])? {
        0 => Err(Error::not_found("diagnostic", id)),
        _ => Ok(()),
    }
}

pub fn codes(d: &Diagnostic) -> Vec<String> {
    let of = |v: &Value| -> Vec<String> {
        v.as_array()
            .into_iter()
            .flatten()
            .filter_map(|x| x["code"].as_str().map(String::from))
            .collect()
    };
    let mut out = match d.kind.as_str() {
        "obd" => of(&d.body["dtcs"]),
        "bmw" => d.body["units"]
            .as_array()
            .into_iter()
            .flatten()
            .flat_map(|u| of(&u["faults"]))
            .collect(),
        _ => vec![],
    };
    let mut seen = std::collections::HashSet::new();
    out.retain(|c| seen.insert(c.clone()));
    out
}

pub fn count(d: &Diagnostic) -> u64 {
    match d.kind.as_str() {
        "coding" => d.body["values"].as_u64().unwrap_or(0),
        "bmw" => d.body["units"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|u| u["faults"].as_array().map_or(0, |f| f.len() as u64))
            .sum(),
        _ => codes(d).len() as u64,
    }
}

fn link(tx: &mut Transaction, id: i64, vid: i64) -> Result<()> {
    let d = get(tx, id)?;
    let state = add_km(tx, vid, d.date, d.km)?;
    tx.execute(
        "UPDATE diagnostics SET vehicle_id = ?2, km_state = ?3 WHERE id = ?1",
        params![id, vid, state],
    )?;
    Ok(())
}

fn store(c: &mut Connection, m: &Message) -> Result<(i64, bool)> {
    let mut tx = begin(c)?;
    let known: Option<i64> = tx
        .query_row(
            "SELECT id FROM diagnostics WHERE source = ?1",
            [&m.source],
            |r| r.get(0),
        )
        .optional()?;
    if let Some(id) = known {
        return Ok((id, false));
    }
    let body = m.body.to_string();
    let same: Option<i64> = tx
        .query_row(
            "SELECT id FROM diagnostics WHERE (vin = ?1 OR (vin IS NULL AND ?1 IS NULL AND session = ?2)) AND kind = ?3 AND date = ?4 AND body = ?5",
            params![m.vin, m.session, m.kind, m.date.to_string(), body],
            |r| r.get(0),
        )
        .optional()?;
    if let Some(id) = same {
        tx.execute(
            "UPDATE diagnostics SET source = ?2, session = ?6, read_at = max(read_at, ?3), km = coalesce(max(km, ?4), km, ?4), name = coalesce(?5, name) WHERE id = ?1",
            params![id, m.source, m.read_at, m.km, m.name, m.session],
        )?;
        if let Some(vid) = get(&tx, id)?.vehicle_id {
            link(&mut tx, id, vid)?;
        }
        tx.commit()?;
        return Ok((id, false));
    }
    tx.execute(
        "INSERT INTO diagnostics (source, kind, date, read_at, vin, name, km, body, session) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![m.source, m.kind, m.date.to_string(), m.read_at, m.vin, m.name, m.km, body, m.session],
    )?;
    let id = tx.last_insert_rowid();
    if let Some(vid) = owner(&tx, m.vin.as_deref(), m.session.as_deref())? {
        link(&mut tx, id, vid)?;
    }
    tx.commit()?;
    Ok((id, true))
}

fn read(p: &Path, offset_min: i64) -> Result<Message> {
    if std::fs::metadata(p)?.len() > MAX_BYTES {
        return Err(invalid("the file is too large"));
    }
    let m: Value =
        serde_json::from_slice(&std::fs::read(p)?).map_err(|e| invalid(e.to_string()))?;
    parse(&m, offset_min)
}

pub fn import_file(c: &mut Connection, p: &Path, offset_min: i64) -> Result<Value> {
    let (id, added) = store(c, &read(p, offset_min)?)?;
    Ok(json!({ "added": added, "diagnostic": get(c, id)? }))
}

fn claim(c: &mut Connection) -> Result<usize> {
    let mut n = 0;
    let mut open = list(c, None)?;
    open.reverse();
    for d in open {
        if let Some(vid) = owner(c, d.vin.as_deref(), d.session.as_deref())? {
            let mut tx = begin(c)?;
            link(&mut tx, d.id, vid)?;
            tx.commit()?;
            n += 1;
        }
    }
    Ok(n)
}

pub fn sync(c: &mut Connection, data: &Path, offset_min: i64) -> Result<Value> {
    let mut files: Vec<PathBuf> = outbox(data)
        .and_then(|d| std::fs::read_dir(d).ok())
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    files.sort();
    let (mut added, mut failed) = (0, 0);
    for p in files {
        match read(&p, offset_min) {
            Ok(m) => {
                added += usize::from(store(c, &m)?.1);
                let _ = std::fs::remove_file(&p);
            }
            Err(e) if e.code.starts_with("obd_") => {
                failed += 1;
                if e.code != "obd_newer" {
                    let _ = std::fs::rename(&p, p.with_extension("bad"));
                }
            }
            Err(_) => {}
        }
    }
    let claimed = claim(c)?;
    Ok(json!({ "added": added, "claimed": claimed, "failed": failed, "open": list(c, None)? }))
}

pub fn assign(c: &mut Connection, id: i64, vid: i64) -> Result<Diagnostic> {
    let d = get(c, id)?;
    if d.vehicle_id.is_some() {
        return Err(Error::new(
            "obd_assigned",
            "the reading already belongs to a vehicle",
        ));
    }
    let v = records::vehicle(c, vid)?;
    let mut tx = begin(c)?;
    if let Some(vin) = &d.vin {
        match v.vin.as_deref() {
            Some(x) if v.id_kind == "vin" && x != vin => {
                return Err(Error::with(
                    "obd_other_vin",
                    "the vehicle has a different VIN",
                    json!({ "vin": x, "read": vin }),
                ))
            }
            None => {
                tx.execute(
                    "UPDATE vehicles SET vin = ?2, id_kind = 'vin' WHERE id = ?1",
                    params![vid, vin],
                )?;
            }
            _ => {}
        }
    }
    link(&mut tx, id, vid)?;
    tx.commit()?;
    claim(c)?;
    get(c, id)
}
