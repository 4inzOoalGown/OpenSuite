use crate::{iso, now_ms, Error, Result};
use serde_json::{json, Value};
use std::io::Write;
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};

pub const DIR: &str = "garage-outbox";
const KEEP: usize = 200;
static SEQ: AtomicU32 = AtomicU32::new(0);

pub struct Car {
    pub session: String,
    pub vin: Option<String>,
    pub name: Option<String>,
    pub odometer_km: Option<f64>,
}

pub fn message(kind: &str, read_ms: i64, car: &Car, detail: (&str, Value)) -> Value {
    let now = now_ms();
    let mut m = json!({
        "format": "openobd.garage-export",
        "version": 2,
        "id": format!("{now}-{}-{}", std::process::id(), SEQ.fetch_add(1, Ordering::SeqCst)),
        "session": car.session,
        "kind": kind,
        "exported_at": iso(now),
        "read_at": iso(read_ms),
        "simulated": false,
        "vehicle": { "vin": car.vin, "name": car.name },
        "odometer_km": car.odometer_km,
    });
    m[detail.0] = detail.1;
    m
}

pub fn post(data: &Path, m: &Value) -> Result<()> {
    let dir = data.join(DIR);
    std::fs::create_dir_all(&dir).map_err(|e| Error::io(&dir, &e))?;
    let name = format!("obd-{}", m["id"].as_str().unwrap_or("0"));
    let (tmp, to) = (
        dir.join(format!("{name}.part")),
        dir.join(format!("{name}.json")),
    );
    let res = std::fs::File::create(&tmp)
        .and_then(|mut f| {
            f.write_all(m.to_string().as_bytes())?;
            f.sync_all()
        })
        .and_then(|_| std::fs::rename(&tmp, &to));
    if let Err(e) = res {
        let _ = std::fs::remove_file(&tmp);
        return Err(Error::io(&to, &e));
    }
    let mut old: Vec<_> = std::fs::read_dir(&dir)
        .map_err(|e| Error::io(&dir, &e))?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    old.sort();
    for p in old.iter().take(old.len().saturating_sub(KEEP)) {
        let _ = std::fs::remove_file(p);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_newest() {
        let d = tempfile::tempdir().unwrap();
        let car = Car {
            session: "1".into(),
            vin: None,
            name: None,
            odometer_km: None,
        };
        for i in 0..KEEP + 3 {
            let mut m = message("obd", 0, &car, ("diagnostics", json!({})));
            m["id"] = json!(format!("{i:05}"));
            post(d.path(), &m).unwrap();
        }
        let mut n: Vec<_> = std::fs::read_dir(d.path().join(DIR))
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        n.sort();
        assert_eq!((n.len(), n[0].as_str()), (KEEP, "obd-00003.json"));
    }
}
