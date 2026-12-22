use crate::cost::{self, Cost, Rates};
use crate::drivers;
use crate::gcode::{self, Check, TempLimits};
use crate::net::{Auth, BaseUrl};
use crate::printer::{safe_name, Driver, FirmwareLimits, Kind, State, Status};
use crate::secrets::{Secrets, Where};
use crate::store::{self, History, Job, PState, Printer, Profile, Settings, Spool, Task};
use crate::{now_ms, preview, stats, Error, Result};
use base64::Engine;
use rusqlite::{params, Connection};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

const STARTING_GRACE_MS: i64 = 90_000;
const STALE_MS: i64 = 120_000;
const DEFAULT_DIAMETER: f64 = 1.75;
const DEFAULT_DENSITY: f64 = 1.24;

#[derive(Clone)]
pub struct Host {
    pub data: PathBuf,
    pub secrets: Arc<Secrets>,
    lock: Arc<Mutex<()>>,
}

fn arg<T: DeserializeOwned>(args: &Value, key: &str) -> Result<Option<T>> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => serde_json::from_value(v.clone())
            .map(Some)
            .map_err(|e| Error::invalid(key, format!("{key}: {e}"))),
    }
}

fn need<T: DeserializeOwned>(args: &Value, key: &str) -> Result<T> {
    arg(args, key)?.ok_or_else(|| Error::required(key))
}

fn flag(args: &Value, key: &str) -> Result<bool> {
    Ok(arg::<bool>(args, key)?.unwrap_or(false))
}

fn text(field: &str, v: &str, max: usize, required: bool) -> Result<String> {
    let v = v.trim();
    if required && v.is_empty() {
        return Err(Error::required(field));
    }
    if v.chars().count() > max {
        return Err(
            Error::new("too_long", format!("{field}: at most {max} characters"))
                .with("field", field)
                .with("max", max as u64),
        );
    }
    if v.chars().any(|c| c.is_control()) {
        return Err(Error::new(
            "control_chars",
            format!("{field} contains control characters"),
        )
        .with("field", field));
    }
    Ok(v.to_string())
}

fn range(field: &str, v: f64, min: f64, max: f64) -> Result<f64> {
    if !v.is_finite() || v < min || v > max {
        return Err(Error::new(
            "out_of_range",
            format!("{field} must be between {min} and {max}"),
        )
        .with("field", field)
        .with("min", min)
        .with("max", max));
    }
    Ok(v)
}

fn optional(field: &str, v: Option<f64>, max: f64) -> Result<Option<f64>> {
    v.map(|x| range(field, x, 0.0, max)).transpose()
}

fn to_json<T: Serialize>(v: T) -> Result<Value> {
    serde_json::to_value(v).map_err(|e| Error::new("internal", e.to_string()))
}

fn account(id: i64) -> String {
    format!("printer:{id}")
}

#[derive(Debug, Clone, Serialize)]
pub struct Limit {
    pub max: f64,
    pub profile_max: f64,
    pub firmware_max: Option<f64>,
    pub confirm_above: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Limits {
    pub nozzle: Limit,
    pub bed: Limit,
    pub chamber_max: Option<f64>,
    pub firmware_source: Option<String>,
}

impl Limits {
    pub fn of(p: &Profile, fw: Option<&FirmwareLimits>) -> Limits {
        let mk = |pmax: f64, fwmax: Option<f64>, confirm: f64| {
            let max = fwmax.map_or(pmax, |f| pmax.min(f));
            Limit {
                max,
                profile_max: pmax,
                firmware_max: fwmax,
                confirm_above: confirm.min(max),
            }
        };
        Limits {
            nozzle: mk(
                p.nozzle_max,
                fw.and_then(|f| f.nozzle_max),
                p.nozzle_confirm,
            ),
            bed: mk(p.bed_max, fw.and_then(|f| f.bed_max), p.bed_confirm),
            chamber_max: p.chamber_max,
            firmware_source: fw.and_then(|f| f.source.clone()),
        }
    }
    pub fn temp(&self) -> TempLimits {
        TempLimits {
            nozzle_max: Some(self.nozzle.max),
            bed_max: Some(self.bed.max),
            chamber_max: self.chamber_max,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct PrinterView {
    #[serde(flatten)]
    pub printer: Printer,
    pub host: String,
    pub encrypted: bool,
    pub profile_name: String,
    pub status: Option<Status>,
    pub phase: String,
    pub problem: Option<Value>,
    pub updated: Option<i64>,
    pub spool: Option<Spool>,
    pub history_id: Option<i64>,
}

#[derive(Debug, Clone, Deserialize)]
struct PrinterInput {
    #[serde(default)]
    id: i64,
    name: String,
    kind: String,
    url: String,
    profile_id: i64,
    auth: String,
    #[serde(default)]
    user: Option<String>,
    #[serde(default)]
    auto_start: bool,
    #[serde(default)]
    notes: String,
    #[serde(default)]
    avg_w: Option<f64>,
    #[serde(default)]
    wear_h: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Estimate {
    pub job_id: Option<i64>,
    pub printer_id: i64,
    pub spool_id: Option<i64>,
    pub needed_g: Option<f64>,
    pub remaining_g: Option<f64>,
    pub supply: Option<&'static str>,
    pub printing: bool,
    pub cost: Cost,
}

#[derive(Debug, Clone, Serialize)]
pub struct TaskView {
    #[serde(flatten)]
    pub task: Task,
    pub printer_name: String,
    pub used_h: f64,
    pub used_m: f64,
    pub fraction: f64,
    pub status: &'static str,
}

#[derive(Debug, Clone, Serialize)]
pub struct Prompt {
    pub printer_id: i64,
    pub printer_name: String,
    pub job_id: i64,
    pub job_name: String,
}

impl Host {
    pub fn new(data: PathBuf, secrets: Secrets) -> Host {
        Host {
            data,
            secrets: Arc::new(secrets),
            lock: Arc::new(Mutex::new(())),
        }
    }
    pub fn system(data: PathBuf) -> Host {
        let s = Secrets::system(&data);
        Host::new(data, s)
    }
    fn guard(&self) -> MutexGuard<'_, ()> {
        self.lock.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn db(&self) -> Result<Connection> {
        store::open(&self.data)
    }
    pub fn dispatch(&self, cmd: &str, args: &Value) -> std::result::Result<Value, String> {
        self.run(cmd, args).map_err(|e| e.to_json())
    }

    pub fn run(&self, cmd: &str, a: &Value) -> Result<Value> {
        match cmd {
            "info" => self.info(),
            "settings" => to_json(store::settings(&self.db()?)?),
            "save_settings" => self.save_settings(a),
            "profiles" => to_json(store::profiles(&self.db()?)?),
            "save_profile" => self.save_profile(a),
            "delete_profile" => self.delete_profile(need(a, "id")?),
            "printers" => to_json(self.views(&self.db()?)?),
            "save_printer" => self.save_printer(a),
            "delete_printer" => self.delete_printer(need(a, "id")?),
            "test_printer" => self.test_printer(a),
            "poll" => self.poll(),
            "printer_detail" => self.printer_detail(need(a, "id")?),
            "cameras" => to_json(self.driver_for(need(a, "id")?)?.1.cameras()?),
            "snapshot" => self.snapshot(need(a, "id")?, arg(a, "camera")?),
            "files" => to_json(self.driver_for(need(a, "id")?)?.1.files()?),
            "set_temperature" => self.set_temperature(a),
            "pause" => self.control(need(a, "id")?, "pause", false),
            "resume" => self.control(need(a, "id")?, "resume", false),
            "cancel" => self.control(need(a, "id")?, "cancel", flag(a, "confirm")?),
            "emergency_stop" => self.control(need(a, "id")?, "emergency_stop", flag(a, "confirm")?),
            "set_auto_start" => self.set_auto_start(need(a, "id")?, need(a, "auto_start")?),
            "check_file" => self.check_file(a),
            "preview" => to_json(store::preview(&self.db()?, &need::<String>(a, "sha256")?)?),
            "estimate" => self.estimate(a),
            "queue_estimates" => self.queue_estimates(),
            "stats" => to_json(stats::stats(
                &self.db()?,
                stats::Period::parse(&need::<String>(a, "period")?)?,
                arg::<String>(a, "printer")?.as_deref(),
            )?),
            "stats_export" => self.stats_export(a),
            "queue" => to_json(store::jobs(&self.db()?)?),
            "queue_add" => self.queue_add(a),
            "queue_move" => self.queue_move(need(a, "id")?, need(a, "dir")?),
            "queue_assign" => self.queue_assign(need(a, "id")?, arg(a, "printer_id")?),
            "queue_remove" => self.queue_remove(need(a, "id")?),
            "queue_start" => self.queue_start(
                need(a, "id")?,
                need(a, "printer_id")?,
                flag(a, "bed_clear")?,
            ),
            "start_remote" => self.start_remote(
                need(a, "id")?,
                &need::<String>(a, "path")?,
                flag(a, "bed_clear")?,
            ),
            "dismiss_prompt" => self.dismiss_prompt(need(a, "printer_id")?, need(a, "job_id")?),
            "spools" => to_json(store::spools(&self.db()?)?),
            "save_spool" => self.save_spool(a),
            "delete_spool" => self.delete_spool(need(a, "id")?),
            "load_spool" => self.load_spool(need(a, "printer_id")?, arg(a, "spool_id")?),
            "history" => to_json(store::history(
                &self.db()?,
                arg(a, "printer_id")?,
                arg(a, "limit")?.unwrap_or(500),
            )?),
            "maintenance" => to_json(self.task_views(&self.db()?)?),
            "save_task" => self.save_task(a),
            "delete_task" => self.delete_task(need(a, "id")?),
            "task_done" => self.task_done(
                need(a, "id")?,
                &arg::<String>(a, "note")?.unwrap_or_default(),
            ),
            "task_log" => self.task_log(need(a, "id")?),
            "events" => to_json(store::events(&self.db()?, arg(a, "limit")?.unwrap_or(200))?),
            "mark_events_read" => {
                self.db()?.execute("UPDATE events SET read = 1", [])?;
                Ok(Value::Null)
            }
            "temps" => self.temps(need(a, "id")?),
            "discover" => self.discover(arg(a, "timeout_ms")?.unwrap_or(3000)),
            _ => Err(
                Error::new("unknown_command", format!("unknown command {cmd}")).with("cmd", cmd),
            ),
        }
    }

    fn info(&self) -> Result<Value> {
        let c = self.db()?;
        Ok(json!({
            "version": env!("CARGO_PKG_VERSION"),
            "data": self.data.display().to_string(),
            "db": self.data.join(store::DB_FILE).display().to_string(),
            "plaintext_credentials": self.secrets.file.exists(),
            "plaintext_path": self.secrets.file.path.display().to_string(),
            "settings": store::settings(&c)?,
            "printers": store::printers(&c)?.len(),
            "unsupported": [{ "kind": "bambu", "reason": "no_published_local_api" }],
        }))
    }

    fn save_settings(&self, a: &Value) -> Result<Value> {
        let mut s: Settings = need(a, "settings")?;
        range("poll_s", s.poll_s as f64, 1.0, 60.0)?;
        range("temp_minutes", s.temp_minutes as f64, 5.0, 240.0)?;
        s.currency = s.currency.trim().to_ascii_uppercase();
        if s.currency.len() != 3 || !s.currency.chars().all(|c| c.is_ascii_uppercase()) {
            return Err(Error::invalid(
                "currency",
                "the currency must be a three-letter code such as CHF",
            ));
        }
        optional("kwh_price", s.kwh_price, 1000.0)?;
        let c = self.db()?;
        store::save_settings(&c, &s)?;
        to_json(s)
    }

    fn save_profile(&self, a: &Value) -> Result<Value> {
        let mut p: Profile = need(a, "profile")?;
        p.name = text("name", &p.name, 80, true)?;
        p.notes = text("notes", &p.notes, 500, false)?;
        range("nozzle_max", p.nozzle_max, 1.0, 500.0)?;
        range("bed_max", p.bed_max, 1.0, 200.0)?;
        if let Some(ch) = p.chamber_max {
            range("chamber_max", ch, 1.0, 120.0)?;
        }
        range("nozzle_confirm", p.nozzle_confirm, 0.0, p.nozzle_max)?;
        range("bed_confirm", p.bed_confirm, 0.0, p.bed_max)?;
        range("nozzle_diameter", p.nozzle_diameter, 0.1, 2.0)?;
        let _g = self.guard();
        let c = self.db()?;
        let id = store::save_profile(&c, &p)?;
        to_json(store::profile(&c, id)?)
    }

    fn delete_profile(&self, id: i64) -> Result<Value> {
        let _g = self.guard();
        let c = self.db()?;
        store::profile(&c, id)?;
        let used: i64 = c.query_row(
            "SELECT COUNT(*) FROM printers WHERE profile_id = ?1",
            [id],
            |r| r.get(0),
        )?;
        if used > 0 {
            return Err(
                Error::new("profile_in_use", "printers still use this profile").with("count", used),
            );
        }
        if store::profiles(&c)?.len() <= 1 {
            return Err(Error::new("last_profile", "at least one profile is needed"));
        }
        c.execute("DELETE FROM profiles WHERE id = ?1", [id])?;
        Ok(Value::Null)
    }

    fn view(&self, c: &Connection, p: Printer) -> Result<PrinterView> {
        let url = BaseUrl::parse(&p.url)?;
        let profile_name = store::profile(c, p.profile_id)
            .map(|x| x.name)
            .unwrap_or_default();
        let ps = store::pstate(c, p.id)?;
        let spool = match p.spool_id {
            Some(id) => store::spool(c, id).ok(),
            None => None,
        };
        let (status, phase, updated, history_id) = match ps {
            Some(s) => (s.status, s.state, Some(s.updated), s.history_id),
            None => (None, "unknown".to_string(), None, None),
        };
        let problem = status
            .as_ref()
            .filter(|s| s.state == State::Offline)
            .and_then(|s| s.message.as_deref())
            .and_then(|m| serde_json::from_str::<Value>(m).ok());
        Ok(PrinterView {
            host: url.host.clone(),
            encrypted: url.encrypted(),
            profile_name,
            status,
            phase,
            problem,
            updated,
            spool,
            history_id,
            printer: p,
        })
    }

    fn views(&self, c: &Connection) -> Result<Vec<PrinterView>> {
        store::printers(c)?
            .into_iter()
            .map(|p| self.view(c, p))
            .collect()
    }

    fn auth_for(&self, p: &Printer) -> Result<Auth> {
        let secret = || -> Result<String> {
            let w = p
                .secret_in
                .as_deref()
                .and_then(Where::parse)
                .ok_or_else(|| {
                    Error::new("secret_missing", "no stored credential for this printer")
                })?;
            self.secrets
                .backend(w)
                .get(&account(p.id))?
                .ok_or_else(|| Error::new("secret_missing", "the stored credential was not found"))
        };
        Ok(match p.auth.as_str() {
            "api_key" => Auth::ApiKey(secret()?),
            "digest" => Auth::Digest {
                user: p.user.clone().unwrap_or_default(),
                password: secret()?,
            },
            _ => Auth::None,
        })
    }

    fn driver(&self, p: &Printer) -> Result<Box<dyn Driver>> {
        drivers::connect(Kind::parse(&p.kind)?, &p.url, self.auth_for(p)?)
    }

    fn driver_for(&self, id: i64) -> Result<(Printer, Box<dyn Driver>)> {
        let p = store::printer(&self.db()?, id)?;
        let d = self.driver(&p)?;
        Ok((p, d))
    }

    fn validate_printer(&self, c: &Connection, i: &PrinterInput) -> Result<Printer> {
        let kind = Kind::parse(i.kind.trim())?;
        let url = BaseUrl::parse(&i.url)?;
        store::profile(c, i.profile_id)?;
        let auth = match (kind, i.auth.as_str()) {
            (_, "none") => "none",
            (_, "api_key") => "api_key",
            (Kind::Prusalink, "digest") => "digest",
            _ => {
                return Err(Error::invalid(
                    "auth",
                    "this authentication is not offered by this printer API",
                ))
            }
        };
        let user = if auth == "digest" {
            Some(text("user", i.user.as_deref().unwrap_or(""), 80, true)?)
        } else {
            None
        };
        Ok(Printer {
            id: i.id,
            name: text("name", &i.name, 80, true)?,
            kind: kind.as_str().into(),
            url: url.base,
            profile_id: i.profile_id,
            auth: auth.into(),
            user,
            secret_in: None,
            auto_start: i.auto_start,
            spool_id: None,
            print_s: 0.0,
            filament_mm: 0.0,
            created: 0,
            notes: text("notes", &i.notes, 500, false)?,
            avg_w: optional("avg_w", i.avg_w, 10_000.0)?,
            wear_h: optional("wear_h", i.wear_h, 10_000.0)?,
        })
    }

    fn save_printer(&self, a: &Value) -> Result<Value> {
        let input: PrinterInput = need(a, "printer")?;
        let secret: Option<String> = arg(a, "secret")?;
        let secret = secret.filter(|s| !s.is_empty());
        if let Some(s) = &secret {
            if s.len() > 512 || s.chars().any(|c| c.is_control()) {
                return Err(Error::invalid("secret", "the key or password is not valid"));
            }
        }
        let allow_plain = flag(a, "allow_plaintext")?;
        let _g = self.guard();
        let c = self.db()?;
        let mut p = self.validate_printer(&c, &input)?;
        let tx = c.unchecked_transaction()?;
        let old = if p.id > 0 {
            Some(store::printer(&tx, p.id)?)
        } else {
            None
        };
        if let Some(o) = &old {
            p.spool_id = o.spool_id;
            p.secret_in = o.secret_in.clone();
        } else {
            p.id = store::insert_printer(&tx, &p)?;
            for (name, kind, h, m) in [
                ("Nozzle", "nozzle", Some(300.0), Some(2000.0)),
                ("Belt tension", "belts", Some(300.0), None),
                ("Lubrication", "lubrication", Some(200.0), None),
            ] {
                store::save_task(
                    &tx,
                    &Task {
                        id: 0,
                        printer_id: p.id,
                        name: name.into(),
                        kind: kind.into(),
                        interval_h: h,
                        interval_m: m,
                        done_print_s: 0.0,
                        done_filament_mm: 0.0,
                        done_at: 0,
                        notes: String::new(),
                    },
                )?;
            }
        }
        if p.auth == "none" {
            if let Some(w) = p.secret_in.as_deref().and_then(Where::parse) {
                self.secrets.backend(w).delete(&account(p.id))?;
            }
            p.secret_in = None;
        } else if let Some(s) = &secret {
            let w = self.secrets.store(&account(p.id), s, allow_plain)?;
            p.secret_in = Some(w.as_str().into());
        } else if p.secret_in.is_none() || old.as_ref().is_some_and(|o| o.auth != p.auth) {
            return Err(Error::required("secret"));
        }
        store::update_printer(&tx, &p)?;
        tx.commit()?;
        to_json(self.view(&c, store::printer(&c, p.id)?)?)
    }

    fn delete_printer(&self, id: i64) -> Result<Value> {
        let _g = self.guard();
        let c = self.db()?;
        let p = store::printer(&c, id)?;
        if let Some(w) = p.secret_in.as_deref().and_then(Where::parse) {
            self.secrets.backend(w).delete(&account(id))?;
        }
        c.execute_batch(&format!(
            "DELETE FROM tasks WHERE printer_id = {id}; DELETE FROM pstate WHERE printer_id = {id};
             DELETE FROM temps WHERE printer_id = {id}; UPDATE jobs SET printer_id = NULL WHERE printer_id = {id} AND state = 'queued';
             DELETE FROM printers WHERE id = {id};"
        ))?;
        Ok(Value::Null)
    }

    fn test_printer(&self, a: &Value) -> Result<Value> {
        let input: PrinterInput = need(a, "printer")?;
        let c = self.db()?;
        let p = self.validate_printer(&c, &input)?;
        let secret: Option<String> = arg::<String>(a, "secret")?.filter(|s| !s.is_empty());
        let auth = match (p.auth.as_str(), secret) {
            ("none", _) => Auth::None,
            ("api_key", Some(s)) => Auth::ApiKey(s),
            ("digest", Some(s)) => Auth::Digest {
                user: p.user.clone().unwrap_or_default(),
                password: s,
            },
            (_, None) if p.id > 0 => {
                let mut stored = store::printer(&c, p.id)?;
                stored.auth = p.auth.clone();
                stored.user = p.user.clone();
                self.auth_for(&stored)?
            }
            _ => return Err(Error::required("secret")),
        };
        let d = drivers::connect(Kind::parse(&p.kind)?, &p.url, auth)?;
        let v = d.version()?;
        let st = d.status()?;
        Ok(
            json!({ "version": v, "state": st.state, "encrypted": BaseUrl::parse(&p.url)?.encrypted() }),
        )
    }

    pub fn poll(&self) -> Result<Value> {
        let printers = store::printers(&self.db()?)?;
        let results: Vec<(Printer, Status)> = std::thread::scope(|s| {
            let hs: Vec<_> = printers
                .into_iter()
                .map(|p| {
                    s.spawn(move || {
                        let st = self.driver(&p).and_then(|d| d.status()).unwrap_or_else(|e| {
                            Status::offline(json!({ "code": e.code, "message": e.message, "params": e.params }).to_string())
                        });
                        (p, st)
                    })
                })
                .collect();
            hs.into_iter().filter_map(|h| h.join().ok()).collect()
        });
        let _g = self.guard();
        let c = self.db()?;
        let settings = store::settings(&c)?;
        let mut events = Vec::new();
        for (p, st) in &results {
            events.extend(self.process(&c, p, st, &settings)?);
        }
        let mut prompts = Vec::new();
        for (p, st) in &results {
            let p = store::printer(&c, p.id)?;
            if !p.auto_start || !st.state.startable() {
                continue;
            }
            let ps = store::pstate(&c, p.id)?.unwrap_or_default();
            if ps.history_id.is_some() {
                continue;
            }
            if let Some(j) = store::next_job(&c, p.id)? {
                if ps.dismissed_job != Some(j.id) {
                    prompts.push(Prompt {
                        printer_id: p.id,
                        printer_name: p.name.clone(),
                        job_id: j.id,
                        job_name: j.name,
                    });
                }
            }
        }
        Ok(
            json!({ "printers": self.views(&c)?, "events": events, "prompts": prompts, "at": now_ms() }),
        )
    }

    fn process(
        &self,
        c: &Connection,
        p: &Printer,
        st: &Status,
        settings: &Settings,
    ) -> Result<Vec<store::Event>> {
        let now = now_ms();
        let prev = store::pstate(c, p.id)?.unwrap_or_default();
        let prev_state = State::parse(&prev.state);
        let mut ps = prev.clone();
        ps.status = Some(st.clone());
        ps.updated = now;
        let mut ev = Vec::new();
        if st.state != State::Offline {
            let at = now;
            let data = serde_json::to_string(&st.heaters).unwrap_or_default();
            c.execute(
                "INSERT INTO temps (printer_id, at, data) VALUES (?1, ?2, ?3)",
                params![p.id, at, data],
            )?;
            c.execute(
                "DELETE FROM temps WHERE printer_id = ?1 AND at < ?2",
                params![p.id, now - settings.temp_minutes as i64 * 60_000],
            )?;
        }
        if matches!(st.state, State::Offline | State::Unknown) {
            store::save_pstate(
                c,
                p.id,
                &PState {
                    state: if prev.state == "starting" {
                        prev.state.clone()
                    } else {
                        st.state.as_str().into()
                    },
                    updated: if prev.state == "starting" {
                        prev.updated
                    } else {
                        now
                    },
                    ..ps
                },
            )?;
            return Ok(ev);
        }
        if prev.state == "starting"
            && !st.state.active()
            && now - prev.updated < STARTING_GRACE_MS
            && st.state != State::Error
        {
            store::save_pstate(
                c,
                p.id,
                &PState {
                    updated: prev.updated,
                    ..ps
                },
            )?;
            return Ok(ev);
        }
        if st.state.active() && ps.history_id.is_none() {
            let h = History {
                id: 0,
                printer_id: p.id,
                printer_name: p.name.clone(),
                file: st.file.clone().unwrap_or_default(),
                job_id: None,
                source: "observed".into(),
                started: now - (st.elapsed_s.unwrap_or(0.0) * 1000.0) as i64,
                ended: None,
                state: "printing".into(),
                duration_s: None,
                filament_g: None,
                filament_source: None,
                spool_id: p.spool_id,
                overridden: false,
                message: None,
                sha256: None,
                meta: None,
                material: None,
                cost: None,
            };
            ps.history_id = Some(store::insert_history(c, &h)?);
            ev.push(store::add_event(
                c,
                p,
                "started",
                st.file.as_deref(),
                ps.history_id,
            )?);
        }
        if st.state == State::Paused && matches!(prev_state, State::Printing)
            || (st.state == State::Paused && prev.state == "starting")
        {
            ev.push(store::add_event(
                c,
                p,
                "paused",
                st.file.as_deref(),
                ps.history_id,
            )?);
        }
        if !st.state.active() && st.state != State::Busy {
            if let Some(hid) = ps.history_id {
                let last_progress = st.progress.or(prev.progress).unwrap_or(0.0);
                let fin = match st.state {
                    State::Finished => "finished",
                    State::Cancelled => "cancelled",
                    State::Error => "error",
                    _ if last_progress >= 0.999 || prev.progress.unwrap_or(0.0) >= 0.999 => {
                        "finished"
                    }
                    _ if prev.state == "starting" => "error",
                    _ => "cancelled",
                };
                let e = self.finalize(c, p, hid, fin, st, &prev)?;
                ev.push(e);
                ps.history_id = None;
            } else if st.state == State::Error && prev_state != State::Error {
                ev.push(store::add_event(c, p, "error", None, None)?);
            }
        }
        ps.state = st.state.as_str().into();
        ps.file = st.file.clone();
        ps.progress = st.progress;
        store::save_pstate(c, p.id, &ps)?;
        let _ = settings;
        Ok(ev)
    }

    fn finalize(
        &self,
        c: &Connection,
        p: &Printer,
        hid: i64,
        fin: &str,
        st: &Status,
        prev: &PState,
    ) -> Result<store::Event> {
        let h = store::history_item(c, hid)?;
        let now = now_ms();
        let prev_st = prev.status.as_ref();
        let same_file = st.file.is_some() && st.file == prev.file;
        let fresh = same_file || now - prev.updated <= STALE_MS;
        let reported_s = st
            .elapsed_s
            .filter(|_| st.file.is_some() && st.file == prev.file)
            .or(prev_st.and_then(|s| s.elapsed_s));
        let elapsed = reported_s.unwrap_or(((now - h.started) as f64 / 1000.0).max(0.0));
        let reported_mm = st
            .filament_used_mm
            .filter(|_| st.file.is_some() && st.file == prev.file)
            .or(prev_st.and_then(|s| s.filament_used_mm))
            .filter(|m| *m > 0.0);
        let job = match h.job_id {
            Some(j) => store::job(c, j).ok(),
            None => None,
        };
        let spool = match h.spool_id {
            Some(s) => store::spool(c, s).ok(),
            None => None,
        };
        let (dia, dens) = spool
            .as_ref()
            .map_or((DEFAULT_DIAMETER, DEFAULT_DENSITY), |s| {
                (s.diameter, s.density)
            });
        let reached = if fin == "finished" {
            Some(1.0)
        } else {
            st.progress.or(prev.progress).map(|p| p.clamp(0.0, 1.0))
        };
        let factor = reached.unwrap_or(0.0);
        let (used_mm, used_g, source) = if let Some(mm) = reported_mm {
            (
                Some(mm),
                Some(gcode::grams_from_mm(mm, dia, dens)),
                Some("reported"),
            )
        } else if let Some(j) = &job {
            let g = j.meta.filament_g.or(j
                .meta
                .filament_mm
                .map(|mm| gcode::grams_from_mm(mm, dia, dens)));
            let mm = j
                .meta
                .filament_mm
                .or(g.map(|g| g / gcode::grams_from_mm(1.0, dia, dens)));
            (
                mm.map(|x| x * factor),
                g.map(|x| x * factor),
                g.map(|_| "estimated"),
            )
        } else {
            (None, None, None)
        };
        let material = spool
            .as_ref()
            .map(|s| s.material.clone())
            .or(job.as_ref().and_then(|j| j.meta.material.clone()))
            .map(|m| m.trim().chars().take(40).collect::<String>())
            .filter(|m| !m.is_empty());
        let cost = cost::cost(
            &rates(&store::settings(c)?, p, spool.as_ref()),
            used_g.filter(|_| match source {
                Some("reported") => fresh,
                _ => fin == "finished" || (fresh && reached.is_some()),
            }),
            reported_s.filter(|_| fresh),
        );
        if let (Some(s), Some(g)) = (&spool, used_g) {
            c.execute(
                "UPDATE spools SET remaining_g = MAX(0, remaining_g - ?2) WHERE id = ?1",
                params![s.id, g],
            )?;
        }
        c.execute(
            "UPDATE printers SET print_s = print_s + ?2, filament_mm = filament_mm + ?3 WHERE id = ?1",
            params![p.id, elapsed, used_mm.unwrap_or(0.0)],
        )?;
        c.execute(
            "UPDATE history SET ended = ?2, state = ?3, duration_s = ?4, filament_g = ?5, filament_source = ?6, message = ?7, material = ?8, cost = ?9 WHERE id = ?1",
            params![hid, now, fin, elapsed, used_g, source, st.message.clone().filter(|_| fin == "error"),
                material, serde_json::to_string(&cost).ok()],
        )?;
        if let Some(j) = &job {
            let js = match fin {
                "finished" => "done",
                "cancelled" => "cancelled",
                _ => "failed",
            };
            c.execute(
                "UPDATE jobs SET state = ?2 WHERE id = ?1",
                params![j.id, js],
            )?;
        }
        let kind = match fin {
            "finished" => "finished",
            "cancelled" => "cancelled",
            _ => "failed",
        };
        store::add_event(c, p, kind, Some(&h.file), Some(hid))
    }

    fn fw_limits(
        &self,
        c: &Connection,
        p: &Printer,
        d: &dyn Driver,
        refresh: bool,
    ) -> Result<Option<FirmwareLimits>> {
        if !d.caps().firmware_limits {
            return Ok(None);
        }
        let ps = store::pstate(c, p.id)?;
        if let (Some(f), false) = (ps.as_ref().and_then(|s| s.fw_limits.clone()), refresh) {
            return Ok(Some(f));
        }
        let f = d.limits()?;
        let mut ps = ps.unwrap_or(PState {
            state: "unknown".into(),
            updated: now_ms(),
            ..PState::default()
        });
        ps.fw_limits = Some(f.clone());
        store::save_pstate(c, p.id, &ps)?;
        Ok(Some(f))
    }

    fn limits(
        &self,
        c: &Connection,
        p: &Printer,
        d: &dyn Driver,
        refresh: bool,
    ) -> Result<(Limits, Option<Value>)> {
        let prof = store::profile(c, p.profile_id)?;
        let (fw, err) = match self.fw_limits(c, p, d, refresh) {
            Ok(f) => (f, None),
            Err(e) => (None, Some(json!({ "code": e.code, "message": e.message }))),
        };
        Ok((Limits::of(&prof, fw.as_ref()), err))
    }

    fn printer_detail(&self, id: i64) -> Result<Value> {
        let (p, d) = self.driver_for(id)?;
        let c = self.db()?;
        let (limits, limits_error) = self.limits(&c, &p, d.as_ref(), false)?;
        Ok(json!({
            "printer": self.view(&c, p.clone())?,
            "caps": d.caps(),
            "limits": limits,
            "limits_error": limits_error,
            "temps": self.temp_samples(&c, id)?,
            "tasks": self.task_views(&c)?.into_iter().filter(|t| t.task.printer_id == id).collect::<Vec<_>>(),
        }))
    }

    fn temp_samples(&self, c: &Connection, id: i64) -> Result<Vec<Value>> {
        let mut s = c.prepare("SELECT at, data FROM temps WHERE printer_id = ?1 ORDER BY at")?;
        let v = s
            .query_map([id], |r| {
                let at: i64 = r.get(0)?;
                let d: String = r.get(1)?;
                Ok(json!({ "at": at, "heaters": serde_json::from_str::<Value>(&d).unwrap_or(Value::Null) }))
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(v)
    }

    fn temps(&self, id: i64) -> Result<Value> {
        to_json(self.temp_samples(&self.db()?, id)?)
    }

    fn snapshot(&self, id: i64, camera: Option<String>) -> Result<Value> {
        let (_, d) = self.driver_for(id)?;
        let cams = d.cameras()?;
        let cam = match camera {
            Some(cid) => cams.into_iter().find(|c| c.id == cid),
            None => cams.into_iter().next(),
        }
        .ok_or_else(|| Error::new("no_camera", "the printer reports no camera"))?;
        let s = d.snapshot(&cam)?;
        Ok(json!({
            "camera": cam, "mime": s.mime, "bytes": s.data.len(), "at": now_ms(),
            "data": base64::engine::general_purpose::STANDARD.encode(&s.data),
        }))
    }

    fn set_temperature(&self, a: &Value) -> Result<Value> {
        let id: i64 = need(a, "id")?;
        let heater: String = need(a, "heater")?;
        let target: f64 = need(a, "target")?;
        let confirm = flag(a, "confirm")?;
        if !target.is_finite() || target < 0.0 {
            return Err(Error::invalid(
                "target",
                "the target temperature must be 0 or more",
            ));
        }
        let (p, d) = self.driver_for(id)?;
        if !d.caps().set_temperature {
            return Err(Error::unsupported("set_temperature", "no_api"));
        }
        if !d.caps().heaters.contains(&heater.as_str()) {
            return Err(Error::invalid("heater", "unknown heater"));
        }
        let c = self.db()?;
        let (limits, _) = self.limits(&c, &p, d.as_ref(), true)?;
        let lim = if heater == "bed" {
            &limits.bed
        } else {
            &limits.nozzle
        };
        if target > lim.max {
            return Err(Error::new(
                "above_limit",
                format!("{target} °C is above the limit of {} °C", lim.max),
            )
            .with("target", target)
            .with("limit", lim.max)
            .with("heater", heater.as_str()));
        }
        if target > lim.confirm_above && !confirm {
            return Err(Error::new(
                "confirm_required",
                format!("{target} °C needs confirmation"),
            )
            .with("target", target)
            .with("threshold", lim.confirm_above)
            .with("heater", heater.as_str()));
        }
        d.set_target(&heater, target)?;
        Ok(json!({ "heater": heater, "target": target, "limit": lim.max }))
    }

    fn control(&self, id: i64, op: &str, confirm: bool) -> Result<Value> {
        let (_, d) = self.driver_for(id)?;
        match op {
            "pause" => d.pause()?,
            "resume" => d.resume()?,
            "cancel" | "emergency_stop" if !confirm => {
                return Err(
                    Error::new("confirm_required", format!("{op} needs confirmation"))
                        .with("op", op),
                )
            }
            "cancel" => d.cancel()?,
            "emergency_stop" => {
                if !d.caps().emergency_stop {
                    return Err(Error::unsupported("emergency_stop", "no_api"));
                }
                d.emergency_stop()?
            }
            _ => return Err(Error::invalid("op", "unknown operation")),
        }
        Ok(json!({ "op": op }))
    }

    fn set_auto_start(&self, id: i64, on: bool) -> Result<Value> {
        let _g = self.guard();
        let c = self.db()?;
        store::printer(&c, id)?;
        c.execute(
            "UPDATE printers SET auto_start = ?2 WHERE id = ?1",
            params![id, on],
        )?;
        to_json(self.view(&c, store::printer(&c, id)?)?)
    }

    fn check_limits(&self, c: &Connection, printer_id: Option<i64>) -> Result<TempLimits> {
        if let Some(id) = printer_id {
            let p = store::printer(c, id)?;
            let prof = store::profile(c, p.profile_id)?;
            let fw = store::pstate(c, id)?.and_then(|s| s.fw_limits);
            return Ok(Limits::of(&prof, fw.as_ref()).temp());
        }
        let mut t = TempLimits::default();
        for p in store::profiles(c)? {
            let lower = |a: Option<f64>, b: f64| Some(a.map_or(b, |x| x.min(b)));
            t.nozzle_max = lower(t.nozzle_max, p.nozzle_max);
            t.bed_max = lower(t.bed_max, p.bed_max);
            if let Some(ch) = p.chamber_max {
                t.chamber_max = lower(t.chamber_max, ch);
            }
        }
        Ok(t)
    }

    fn read_gcode(path: &Path) -> Result<(String, Vec<u8>)> {
        if !path.is_absolute() {
            return Err(Error::new("not_absolute", "the path must be absolute")
                .with("path", path.display().to_string()));
        }
        let name = safe_name(
            &path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default(),
        )?;
        let md = std::fs::metadata(path).map_err(|e| Error::io(path, &e))?;
        if !md.is_file() {
            return Err(
                Error::new("not_a_file", "not a file").with("path", path.display().to_string())
            );
        }
        if md.len() > gcode::MAX_FILE {
            return Err(Error::new("too_large", "the file is too large")
                .with("max", gcode::MAX_FILE / 1024 / 1024));
        }
        let data = std::fs::read(path).map_err(|e| Error::io(path, &e))?;
        Ok((name, data))
    }

    fn check_file(&self, a: &Value) -> Result<Value> {
        let path = PathBuf::from(need::<String>(a, "path")?.trim());
        let (name, data) = Self::read_gcode(&path)?;
        let limits = self.check_limits(&self.db()?, arg(a, "printer_id")?)?;
        let ch = gcode::check(&data, limits);
        Ok(
            json!({ "name": name, "path": path.display().to_string(), "blocked": ch.blocked(), "check": ch,
                "preview": preview::extract(&data).map(|t| t.view()) }),
        )
    }

    fn queue_add(&self, a: &Value) -> Result<Value> {
        let path = PathBuf::from(need::<String>(a, "path")?.trim());
        let printer_id: Option<i64> = arg(a, "printer_id")?;
        let over = flag(a, "override")?;
        let (name, data) = Self::read_gcode(&path)?;
        let _g = self.guard();
        let c = self.db()?;
        let ch: Check = gcode::check(&data, self.check_limits(&c, printer_id)?);
        if ch.blocked() && !over {
            return Err(blocked_error(&ch));
        }
        let j = Job {
            id: 0,
            path: path.display().to_string(),
            name,
            sha256: ch.sha256.clone(),
            bytes: data.len() as i64,
            printer_id,
            state: "queued".into(),
            position: 0,
            override_sha: (ch.blocked() && over).then(|| ch.sha256.clone()),
            override_findings: if ch.blocked() && over {
                ch.total() as i64
            } else {
                0
            },
            meta: ch.meta.clone(),
            created: 0,
            started: None,
            history_id: None,
            error: None,
        };
        let id = store::insert_job(&c, &j)?;
        if let Some(t) = preview::extract(&data) {
            store::save_preview(&c, &j.sha256, &t)?;
        }
        to_json(store::job(&c, id)?)
    }

    fn queue_move(&self, id: i64, dir: i64) -> Result<Value> {
        let _g = self.guard();
        let c = self.db()?;
        let j = store::job(&c, id)?;
        let q: Vec<Job> = store::jobs(&c)?
            .into_iter()
            .filter(|x| x.state == "queued")
            .collect();
        let i = q
            .iter()
            .position(|x| x.id == id)
            .ok_or_else(|| Error::new("not_queued", "only waiting jobs can be moved"))?;
        let k = i as i64 + dir.signum();
        if k >= 0 && (k as usize) < q.len() {
            let o = &q[k as usize];
            c.execute(
                "UPDATE jobs SET position = ?2 WHERE id = ?1",
                params![j.id, o.position],
            )?;
            c.execute(
                "UPDATE jobs SET position = ?2 WHERE id = ?1",
                params![o.id, j.position],
            )?;
        }
        to_json(store::jobs(&c)?)
    }

    fn queue_assign(&self, id: i64, printer_id: Option<i64>) -> Result<Value> {
        let _g = self.guard();
        let c = self.db()?;
        let j = store::job(&c, id)?;
        if j.state != "queued" {
            return Err(Error::new(
                "not_queued",
                "only waiting jobs can be assigned",
            ));
        }
        if let Some(p) = printer_id {
            store::printer(&c, p)?;
        }
        c.execute(
            "UPDATE jobs SET printer_id = ?2 WHERE id = ?1",
            params![id, printer_id],
        )?;
        to_json(store::job(&c, id)?)
    }

    fn queue_remove(&self, id: i64) -> Result<Value> {
        let _g = self.guard();
        let c = self.db()?;
        let j = store::job(&c, id)?;
        if matches!(j.state.as_str(), "printing" | "uploading") {
            return Err(Error::new(
                "job_active",
                "a job that is printing cannot be removed",
            ));
        }
        c.execute("DELETE FROM jobs WHERE id = ?1", [id])?;
        store::drop_unused_previews(&c)?;
        Ok(Value::Null)
    }

    fn estimate_for(
        &self,
        c: &Connection,
        s: &Settings,
        printer_id: i64,
        meta: &gcode::Meta,
    ) -> Result<Estimate> {
        let p = store::printer(c, printer_id)?;
        let spool = p.spool_id.and_then(|id| store::spool(c, id).ok());
        let known = |v: Option<f64>| v.filter(|x| x.is_finite() && *x > 0.0);
        let needed_g = known(meta.filament_g).or(known(meta.filament_mm)
            .zip(spool.as_ref())
            .map(|(mm, s)| gcode::grams_from_mm(mm, s.diameter, s.density)));
        let remaining_g = spool.as_ref().map(|s| s.remaining_g);
        Ok(Estimate {
            job_id: None,
            printer_id,
            spool_id: spool.as_ref().map(|s| s.id),
            needed_g,
            remaining_g,
            supply: cost::supply(needed_g, remaining_g),
            printing: store::pstate(c, p.id)?.is_some_and(|s| s.history_id.is_some()),
            cost: cost::cost(
                &rates(s, &p, spool.as_ref()),
                needed_g,
                known(meta.est_time_s),
            ),
        })
    }

    fn estimate(&self, a: &Value) -> Result<Value> {
        let c = self.db()?;
        let job: Option<i64> = arg(a, "job_id")?;
        let meta = match job {
            Some(id) => store::job(&c, id)?.meta,
            None => gcode::Meta {
                filament_mm: arg(a, "filament_mm")?,
                est_time_s: arg(a, "est_time_s")?,
                ..gcode::Meta::default()
            },
        };
        let mut e = self.estimate_for(&c, &store::settings(&c)?, need(a, "printer_id")?, &meta)?;
        e.job_id = job;
        to_json(e)
    }

    fn queue_estimates(&self) -> Result<Value> {
        let c = self.db()?;
        let s = store::settings(&c)?;
        let mut out = Vec::new();
        for j in store::jobs(&c)?.iter().filter(|j| j.state == "queued") {
            let Some(pid) = j.printer_id else { continue };
            if let Ok(mut e) = self.estimate_for(&c, &s, pid, &j.meta) {
                e.job_id = Some(j.id);
                out.push(e);
            }
        }
        to_json(out)
    }

    fn stats_export(&self, a: &Value) -> Result<Value> {
        let german = arg::<String>(a, "lang")?.as_deref() == Some("de");
        let folder = PathBuf::from(need::<String>(a, "folder")?.trim());
        let c = self.db()?;
        let (text, rows) = stats::csv(
            &c,
            stats::Period::parse(&need::<String>(a, "period")?)?,
            arg::<String>(a, "printer")?.as_deref(),
            german,
        )?;
        let day: String = c.query_row("SELECT date('now','localtime')", [], |r| r.get(0))?;
        let stem = if german {
            "openprint-statistik"
        } else {
            "openprint-statistics"
        };
        let path = stats::write_new(&folder, &format!("{stem}-{day}"), "csv", &text)?;
        Ok(json!({ "path": path.display().to_string(), "rows": rows }))
    }

    fn begin_print(
        &self,
        c: &Connection,
        p: &Printer,
        file: &str,
        job: Option<&Job>,
    ) -> Result<i64> {
        let h = History {
            id: 0,
            printer_id: p.id,
            printer_name: p.name.clone(),
            file: file.into(),
            job_id: job.map(|j| j.id),
            source: "app".into(),
            started: now_ms(),
            ended: None,
            state: "printing".into(),
            duration_s: None,
            filament_g: None,
            filament_source: None,
            spool_id: p.spool_id,
            overridden: job.is_some_and(|j| j.override_sha.is_some()),
            message: None,
            sha256: job.map(|j| j.sha256.clone()),
            meta: job.map(|j| j.meta.clone()),
            material: None,
            cost: None,
        };
        let hid = store::insert_history(c, &h)?;
        let mut ps = store::pstate(c, p.id)?.unwrap_or_default();
        ps.state = "starting".into();
        ps.dismissed_job = None;
        ps.history_id = Some(hid);
        ps.file = Some(file.into());
        ps.progress = Some(0.0);
        ps.updated = now_ms();
        store::save_pstate(c, p.id, &ps)?;
        store::add_event(c, p, "started", Some(file), Some(hid))?;
        Ok(hid)
    }

    fn queue_start(&self, id: i64, printer_id: i64, bed_clear: bool) -> Result<Value> {
        if !bed_clear {
            return Err(Error::new(
                "bed_clear_required",
                "confirm that the print bed is clear",
            ));
        }
        let (p, job, d, data, name) = {
            let _g = self.guard();
            let c = self.db()?;
            let mut job = store::job(&c, id)?;
            if job.state != "queued" {
                return Err(Error::new("not_queued", "this job is not waiting"));
            }
            let p = store::printer(&c, printer_id)?;
            let path = PathBuf::from(&job.path);
            let (name, data) = Self::read_gcode(&path)?;
            let ch = gcode::check(&data, self.check_limits(&c, Some(printer_id))?);
            if ch.sha256 != job.sha256 {
                return Err(Error::new(
                    "file_changed",
                    "the file changed after it was added; add it again",
                )
                .with("path", job.path.clone()));
            }
            if ch.blocked()
                && !(job.override_sha.as_deref() == Some(&ch.sha256)
                    && job.override_findings >= ch.total() as i64)
            {
                return Err(blocked_error(&ch));
            }
            let d = self.driver(&p)?;
            if let Some(t) = preview::extract(&data) {
                store::save_preview(&c, &job.sha256, &t)?;
            }
            job.meta = ch.meta;
            c.execute(
                "UPDATE jobs SET state = 'uploading', printer_id = ?2, error = NULL, meta = ?3 WHERE id = ?1",
                params![id, printer_id, serde_json::to_string(&job.meta).unwrap_or_default()],
            )?;
            (p, job, d, data, name)
        };
        let result = (|| -> Result<String> {
            let st = d.status()?;
            if !st.state.startable() {
                return Err(
                    Error::new("printer_busy", "the printer is not ready to print")
                        .with("state", st.state.as_str()),
                );
            }
            let remote = d.upload(&name, &data)?;
            d.start(&remote)?;
            Ok(remote)
        })();
        let _g = self.guard();
        let c = self.db()?;
        match result {
            Ok(remote) => {
                let hid = self.begin_print(&c, &p, &remote, Some(&job))?;
                c.execute(
                    "UPDATE jobs SET state = 'printing', started = ?2, history_id = ?3 WHERE id = ?1",
                    params![id, now_ms(), hid],
                )?;
                to_json(store::job(&c, id)?)
            }
            Err(e) => {
                c.execute(
                    "UPDATE jobs SET state = 'queued', error = ?2 WHERE id = ?1",
                    params![id, e.message],
                )?;
                Err(e)
            }
        }
    }

    fn start_remote(&self, id: i64, path: &str, bed_clear: bool) -> Result<Value> {
        if !bed_clear {
            return Err(Error::new(
                "bed_clear_required",
                "confirm that the print bed is clear",
            ));
        }
        let (p, d) = self.driver_for(id)?;
        let st = d.status()?;
        if !st.state.startable() {
            return Err(
                Error::new("printer_busy", "the printer is not ready to print")
                    .with("state", st.state.as_str()),
            );
        }
        d.start(path)?;
        let _g = self.guard();
        let c = self.db()?;
        let hid = self.begin_print(&c, &p, path, None)?;
        Ok(json!({ "history_id": hid }))
    }

    fn dismiss_prompt(&self, printer_id: i64, job_id: i64) -> Result<Value> {
        let _g = self.guard();
        let c = self.db()?;
        let mut ps = store::pstate(&c, printer_id)?.unwrap_or(PState {
            state: "unknown".into(),
            ..PState::default()
        });
        ps.dismissed_job = Some(job_id);
        store::save_pstate(&c, printer_id, &ps)?;
        Ok(Value::Null)
    }

    fn save_spool(&self, a: &Value) -> Result<Value> {
        let mut s: Spool = need(a, "spool")?;
        s.name = text("name", &s.name, 80, true)?;
        s.material = text("material", &s.material, 20, true)?;
        s.vendor = text("vendor", &s.vendor, 80, false)?;
        s.notes = text("notes", &s.notes, 500, false)?;
        let col = s.colour.trim().to_ascii_lowercase();
        if col.len() != 7
            || !col.starts_with('#')
            || !col[1..].chars().all(|c| c.is_ascii_hexdigit())
        {
            return Err(Error::invalid(
                "colour",
                "the colour must look like #1a2b3c",
            ));
        }
        s.colour = col;
        range("diameter", s.diameter, 1.0, 3.5)?;
        range("density", s.density, 0.5, 3.0)?;
        range("total_g", s.total_g, 1.0, 10_000.0)?;
        range("remaining_g", s.remaining_g, 0.0, s.total_g)?;
        optional("price", s.price, 100_000.0)?;
        let _g = self.guard();
        let c = self.db()?;
        let id = store::save_spool(&c, &s)?;
        to_json(store::spool(&c, id)?)
    }

    fn delete_spool(&self, id: i64) -> Result<Value> {
        let _g = self.guard();
        let c = self.db()?;
        store::spool(&c, id)?;
        c.execute(
            "UPDATE printers SET spool_id = NULL WHERE spool_id = ?1",
            [id],
        )?;
        c.execute("DELETE FROM spools WHERE id = ?1", [id])?;
        Ok(Value::Null)
    }

    fn load_spool(&self, printer_id: i64, spool_id: Option<i64>) -> Result<Value> {
        let _g = self.guard();
        let c = self.db()?;
        store::printer(&c, printer_id)?;
        if let Some(s) = spool_id {
            store::spool(&c, s)?;
            c.execute(
                "UPDATE printers SET spool_id = NULL WHERE spool_id = ?1",
                [s],
            )?;
        }
        c.execute(
            "UPDATE printers SET spool_id = ?2 WHERE id = ?1",
            params![printer_id, spool_id],
        )?;
        to_json(self.view(&c, store::printer(&c, printer_id)?)?)
    }

    fn task_views(&self, c: &Connection) -> Result<Vec<TaskView>> {
        let printers = store::printers(c)?;
        Ok(store::tasks(c)?
            .into_iter()
            .filter_map(|t| {
                let p = printers.iter().find(|p| p.id == t.printer_id)?;
                let used_h = ((p.print_s - t.done_print_s) / 3600.0).max(0.0);
                let used_m = ((p.filament_mm - t.done_filament_mm) / 1000.0).max(0.0);
                let fh = t
                    .interval_h
                    .filter(|x| *x > 0.0)
                    .map_or(0.0, |i| used_h / i);
                let fm = t
                    .interval_m
                    .filter(|x| *x > 0.0)
                    .map_or(0.0, |i| used_m / i);
                let fraction = fh.max(fm);
                Some(TaskView {
                    printer_name: p.name.clone(),
                    used_h,
                    used_m,
                    fraction,
                    status: if fraction >= 1.0 {
                        "due"
                    } else if fraction >= 0.9 {
                        "soon"
                    } else {
                        "ok"
                    },
                    task: t,
                })
            })
            .collect())
    }

    fn save_task(&self, a: &Value) -> Result<Value> {
        let mut t: Task = need(a, "task")?;
        t.name = text("name", &t.name, 80, true)?;
        t.notes = text("notes", &t.notes, 500, false)?;
        if !["nozzle", "belts", "lubrication", "custom"].contains(&t.kind.as_str()) {
            return Err(Error::invalid("kind", "unknown maintenance kind"));
        }
        t.interval_h = t.interval_h.filter(|x| *x > 0.0);
        t.interval_m = t.interval_m.filter(|x| *x > 0.0);
        if let Some(h) = t.interval_h {
            range("interval_h", h, 1.0, 100_000.0)?;
        }
        if let Some(m) = t.interval_m {
            range("interval_m", m, 1.0, 10_000_000.0)?;
        }
        if t.interval_h.is_none() && t.interval_m.is_none() {
            return Err(Error::required("interval"));
        }
        let _g = self.guard();
        let c = self.db()?;
        let p = store::printer(&c, t.printer_id)?;
        if t.id == 0 {
            t.done_print_s = p.print_s;
            t.done_filament_mm = p.filament_mm;
        }
        let id = store::save_task(&c, &t)?;
        to_json(store::task(&c, id)?)
    }

    fn delete_task(&self, id: i64) -> Result<Value> {
        let _g = self.guard();
        let c = self.db()?;
        store::task(&c, id)?;
        c.execute("DELETE FROM tasks WHERE id = ?1", [id])?;
        Ok(Value::Null)
    }

    fn task_done(&self, id: i64, note: &str) -> Result<Value> {
        let note = text("note", note, 500, false)?;
        let _g = self.guard();
        let c = self.db()?;
        let t = store::task(&c, id)?;
        let p = store::printer(&c, t.printer_id)?;
        let now = now_ms();
        c.execute(
            "UPDATE tasks SET done_print_s = ?2, done_filament_mm = ?3, done_at = ?4 WHERE id = ?1",
            params![id, p.print_s, p.filament_mm, now],
        )?;
        c.execute(
            "INSERT INTO task_log (task_id, printer_id, at, print_s, filament_mm, note) VALUES (?1,?2,?3,?4,?5,?6)",
            params![id, p.id, now, p.print_s, p.filament_mm, note],
        )?;
        to_json(store::task(&c, id)?)
    }

    fn task_log(&self, id: i64) -> Result<Value> {
        let c = self.db()?;
        let mut s = c.prepare("SELECT at, print_s, filament_mm, note FROM task_log WHERE task_id = ?1 ORDER BY at DESC")?;
        let v: Vec<Value> = s
            .query_map([id], |r| {
                Ok(json!({ "at": r.get::<_, i64>(0)?, "print_s": r.get::<_, f64>(1)?, "filament_mm": r.get::<_, f64>(2)?, "note": r.get::<_, String>(3)? }))
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(Value::Array(v))
    }

    fn discover(&self, timeout_ms: u64) -> Result<Value> {
        let c = self.db()?;
        if !store::settings(&c)?.discovery {
            return Err(Error::new(
                "discovery_disabled",
                "network discovery is switched off in the settings",
            ));
        }
        let known: Vec<String> = store::printers(&c)?.into_iter().map(|p| p.url).collect();
        let found = crate::discovery::browse(Duration::from_millis(timeout_ms.clamp(500, 10_000)))?;
        Ok(Value::Array(
            found
                .into_iter()
                .map(|f| {
                    let added = known.contains(&f.url);
                    json!({ "kind": f.kind, "name": f.name, "url": f.url, "host": f.host, "added": added })
                })
                .collect(),
        ))
    }
}

fn rates(s: &Settings, p: &Printer, spool: Option<&Spool>) -> Rates {
    Rates {
        currency: s.currency.clone(),
        price_g: spool.and_then(Spool::price_g),
        kwh_price: s.kwh_price,
        avg_w: p.avg_w,
        wear_h: p.wear_h,
    }
}

fn blocked_error(ch: &Check) -> Error {
    Error::new(
        "gcode_blocked",
        format!("{} lines need attention", ch.total()),
    )
    .with("count", ch.total() as u64)
    .with(
        "findings",
        serde_json::to_value(&ch.findings).unwrap_or(Value::Null),
    )
}
