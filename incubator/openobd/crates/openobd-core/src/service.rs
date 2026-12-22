use crate::coding::{self, Plan, Progress, Session};
use crate::elm::{AdapterInfo, Elm, Trace};
use crate::faults as unit_faults;
use crate::fuel::{self, Estimate, Fuel, Params};
use crate::handover::{self, Car};
use crate::link::{self, Link, SerialLink, SimLink, TcpLink};
use crate::obd::{self, DtcScan, Supported, VehicleInfo};
use crate::sim::{Scenario, SimConfig};
use crate::store::{Profile, Settings, Store, MAX_LIVE_PIDS, MAX_POLL_MS, MIN_POLL_MS};
use crate::{dtc, now_ms, pids, report, vin, Error, Result};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Source {
    pub kind: String,
    pub target: String,
    pub baud: Option<u32>,
    pub protocol: u8,
    pub scenario: Option<String>,
    pub simulated: bool,
}

pub struct Conn {
    pub elm: Elm,
    pub source: Source,
    pub adapter: AdapterInfo,
    pub supported: Supported,
    pub vehicle: VehicleInfo,
    pub dtcs: Option<DtcScan>,
    pub connected_at: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Sample {
    pub seq: u64,
    pub t: i64,
    pub v: BTreeMap<String, f64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Latest {
    pub value: f64,
    pub min: f64,
    pub max: f64,
    pub ecu: String,
    pub raw: String,
    pub t: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ActiveLog {
    pub id: i64,
    pub name: String,
    pub interval_ms: u64,
    pub rows: u64,
    pub max_rows: u64,
    pub truncated: bool,
    #[serde(skip)]
    last_t: i64,
}

#[derive(Default)]
struct LiveBuf {
    running: bool,
    pids: Vec<u8>,
    interval_ms: u64,
    seq: u64,
    samples: VecDeque<Sample>,
    latest: BTreeMap<String, Latest>,
    errors: BTreeMap<String, Value>,
    cycle_ms: u64,
    fuel: Option<Estimate>,
    params: Params,
    log: Option<ActiveLog>,
    stopped: Option<Value>,
}

struct Poller {
    stop: Arc<AtomicBool>,
    handle: JoinHandle<()>,
}

struct Inner {
    data: PathBuf,
    db: Mutex<Option<Store>>,
    conn: Mutex<Option<Conn>>,
    live: Mutex<LiveBuf>,
    poller: Mutex<Option<Poller>>,
    reader: Mutex<Option<Poller>>,
    coding: Mutex<Progress>,
    faults: Mutex<Option<Value>>,
    token: Mutex<Option<(String, i64)>>,
    counter: Mutex<u64>,
}

#[derive(Clone)]
pub struct Host {
    inner: Arc<Inner>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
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

fn text(args: &Value, key: &str, max: usize) -> Result<String> {
    let s: String = arg(args, key)?.unwrap_or_default();
    if s.chars().count() > max {
        return Err(Error::new("too_long", format!("{key} is too long"))
            .with("field", key)
            .with("max", max as u64));
    }
    if s.chars().any(|c| c.is_control() && c != '\n' && c != '\t') {
        return Err(Error::new(
            "control_chars",
            format!("{key} contains control characters"),
        )
        .with("field", key));
    }
    Ok(s)
}

fn hex(b: &[u8]) -> String {
    b.iter()
        .map(|x| format!("{x:02X}"))
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn channel(pid: u8) -> String {
    format!("{pid:02X}")
}

const SNAPSHOT_PIDS: [u8; 14] = [
    0x04, 0x05, 0x0B, 0x0C, 0x0D, 0x0F, 0x10, 0x11, 0x2F, 0x42, 0x46, 0x5C, 0x5E, 0xA6,
];

impl Host {
    pub fn new(data: PathBuf) -> Host {
        Host {
            inner: Arc::new(Inner {
                data,
                db: Mutex::new(None),
                conn: Mutex::new(None),
                live: Mutex::new(LiveBuf::default()),
                poller: Mutex::new(None),
                reader: Mutex::new(None),
                coding: Mutex::new(Progress::default()),
                faults: Mutex::new(None),
                token: Mutex::new(None),
                counter: Mutex::new(0),
            }),
        }
    }

    pub fn data(&self) -> &Path {
        &self.inner.data
    }

    pub fn dispatch(&self, cmd: &str, args: &Value) -> std::result::Result<Value, String> {
        self.run(cmd, args).map_err(|e| e.to_json())
    }

    fn db<T>(&self, f: impl FnOnce(&mut Store) -> Result<T>) -> Result<T> {
        let mut g = lock(&self.inner.db);
        if g.is_none() {
            *g = Some(Store::open(&self.inner.data.join("openobd.sqlite3"))?);
        }
        f(g.as_mut().expect("store"))
    }

    fn settings(&self) -> Result<Settings> {
        self.db(|s| s.settings())
    }

    fn with_conn<T>(&self, f: impl FnOnce(&mut Conn) -> Result<T>) -> Result<T> {
        let mut g = lock(&self.inner.conn);
        let c = g
            .as_mut()
            .ok_or_else(|| Error::new("not_connected", "no adapter is connected"))?;
        f(c)
    }

    pub fn run(&self, cmd: &str, a: &Value) -> Result<Value> {
        let j = |v: &dyn erased::Ser| v.to_value();
        if matches!(
            cmd,
            "connect"
                | "vehicle"
                | "dtcs"
                | "clear_prepare"
                | "clear_dtcs"
                | "live_start"
                | "report_create"
                | "coding_start"
                | "faults_start"
        ) && lock(&self.inner.coding).running
        {
            return Err(Error::new(
                "coding_running",
                "the coding values are being read",
            ));
        }
        match cmd {
            "info" => Ok(json!({
                "version": env!("CARGO_PKG_VERSION"),
                "data": self.inner.data.display().to_string(),
                "db": self.inner.data.join("openobd.sqlite3").display().to_string(),
                "os": std::env::consts::OS,
                "protocols": crate::elm::PROTOCOLS.iter().map(|p| json!({ "id": p.0, "name": p.1 })).collect::<Vec<_>>(),
                "scenarios": Scenario::ALL.iter().map(|s| s.id()).collect::<Vec<_>>(),
                "at_commands": ["ATZ", "ATE0", "ATL0", "ATS1", "ATH1", "ATAT1", "ATSPn", "ATI", "AT@1", "STI", "ATRV", "ATDPN"],
                "modes": ["01", "02", "03", "07", "09", "0A", "04 (only after confirmation, off by default)", "1A, 21, 22 (coding values, read only)", "18 (fault codes of all BMW units, read only)"],
            })),
            "settings" => Ok(j(&self.settings()?)),
            "save_settings" => {
                let s: Settings = need(a, "settings")?;
                self.db(|d| d.save_settings(&s))?;
                Ok(j(&s))
            }
            "ports" => Ok(j(&link::list_ports())),
            "pids" => {
                let sup = lock(&self.inner.conn)
                    .as_ref()
                    .map(|c| c.supported.all.clone());
                Ok(Value::Array(
                    pids::PIDS
                        .iter()
                        .map(|d| {
                            let mut v = serde_json::to_value(d).unwrap_or_default();
                            v["supported"] = json!(sup.as_ref().map(|s| s.contains(&d.pid)));
                            v
                        })
                        .collect(),
                ))
            }
            "connect" => self.connect(a),
            "coding_start" => self.coding_start(a, false),
            "faults_start" => self.coding_start(a, true),
            "faults" => Ok(lock(&self.inner.faults).clone().unwrap_or(Value::Null)),
            "faults_export" => {
                let dir = PathBuf::from(need::<String>(a, "dir")?.trim());
                let c = lock(&self.inner.faults)
                    .clone()
                    .ok_or_else(|| Error::new("faults_none", "no fault codes have been read"))?;
                let p = report::write_new(
                    &dir,
                    &report::file_base(
                        "openobd-faults",
                        c["vin"].as_str(),
                        c["created"].as_i64().unwrap_or(0),
                    ),
                    "json",
                    serde_json::to_string_pretty(&c)
                        .unwrap_or_default()
                        .as_bytes(),
                )?;
                Ok(json!({ "path": p.display().to_string() }))
            }
            "coding_stop" => {
                self.stop_coding();
                Ok(j(&lock(&self.inner.coding).clone()))
            }
            "coding_status" => Ok(j(&lock(&self.inner.coding).clone())),
            "codings" => Ok(j(&self.db(|d| d.codings())?)),
            "coding_get" => {
                let id: i64 = need(a, "id")?;
                self.db(|d| d.coding(id))
            }
            "coding_delete" => {
                let id: i64 = need(a, "id")?;
                self.db(|d| d.delete_coding(id))?;
                Ok(Value::Null)
            }
            "coding_diff" => {
                let (x, y): (i64, i64) = (need(a, "a")?, need(a, "b")?);
                let (x, y) = self.db(|d| Ok((d.coding(x)?, d.coding(y)?)))?;
                coding::diff(&x, &y)
            }
            "coding_export" => {
                let id: i64 = need(a, "id")?;
                let dir = PathBuf::from(need::<String>(a, "dir")?.trim());
                let c = self.db(|d| d.coding(id))?;
                let p = report::write_new(
                    &dir,
                    &report::file_base(
                        "openobd-coding",
                        c["vin"].as_str(),
                        c["created"].as_i64().unwrap_or(0),
                    ),
                    "json",
                    serde_json::to_string_pretty(&c)
                        .unwrap_or_default()
                        .as_bytes(),
                )?;
                Ok(json!({ "path": p.display().to_string() }))
            }
            "disconnect" => {
                self.stop_coding();
                self.stop_live();
                *lock(&self.inner.conn) = None;
                *lock(&self.inner.faults) = None;
                self.status()
            }
            "status" => self.status(),
            "trace" => {
                let since: i64 = arg(a, "since")?.unwrap_or(0);
                let g = lock(&self.inner.conn);
                let t: Vec<Trace> = g
                    .as_ref()
                    .map(|c| {
                        c.elm
                            .trace
                            .iter()
                            .filter(|x| x.t >= since)
                            .cloned()
                            .collect()
                    })
                    .unwrap_or_default();
                Ok(j(&t))
            }
            "vehicle" => {
                let (v, vin) = self.with_conn(|c| {
                    c.vehicle = obd::vehicle(&mut c.elm, &c.supported)?;
                    Ok((c.vehicle.clone(), c.vehicle.vin.clone()))
                })?;
                if let Some(vin) = vin {
                    self.remember(&vin, &v)?;
                }
                Ok(j(&v))
            }
            "dtcs" => {
                let s = self.with_conn(|c| {
                    let s = obd::scan_dtcs(&mut c.elm)?;
                    c.dtcs = Some(s.clone());
                    Ok(s)
                })?;
                self.hand_over_dtcs(&s);
                Ok(j(&s))
            }
            "clear_prepare" => self.clear_prepare(),
            "clear_dtcs" => self.clear_dtcs(a),
            "live_start" => self.live_start(a),
            "live_stop" => {
                self.stop_live();
                self.live_read(&json!({ "since": u64::MAX }))
            }
            "live_read" => self.live_read(a),
            "log_start" => self.log_start(a),
            "log_stop" => {
                let l = lock(&self.inner.live).log.take();
                if let Some(l) = &l {
                    self.db(|d| d.end_log(l.id, l.truncated))?;
                }
                Ok(j(&l))
            }
            "logs" => Ok(j(&self.db(|d| d.logs())?)),
            "log_samples" => {
                let id: i64 = need(a, "id")?;
                let max: usize = arg(a, "max")?.unwrap_or(2000).clamp(10, 20000);
                let (info, s) = self.db(|d| Ok((d.log(id)?, d.log_samples(id)?)))?;
                let mut rows: BTreeMap<u64, Sample> = BTreeMap::new();
                for (seq, t, c, v) in s {
                    rows.entry(seq)
                        .or_insert(Sample {
                            seq,
                            t,
                            v: BTreeMap::new(),
                        })
                        .v
                        .insert(c, v);
                }
                let all: Vec<Sample> = rows.into_values().collect();
                let step = all.len().div_ceil(max).max(1);
                let picked: Vec<&Sample> = all.iter().step_by(step).collect();
                Ok(json!({ "log": info, "total": all.len(), "samples": picked }))
            }
            "log_export" => {
                let id: i64 = need(a, "id")?;
                let dir = PathBuf::from(need::<String>(a, "dir")?.trim());
                let (info, s) = self.db(|d| Ok((d.log(id)?, d.log_samples(id)?)))?;
                let body = report::csv(&info, &s);
                let p = report::write_new(
                    &dir,
                    &report::file_base("openobd-log", info.vin.as_deref(), info.started),
                    "csv",
                    body.as_bytes(),
                )?;
                Ok(json!({ "path": p.display().to_string(), "rows": info.rows }))
            }
            "log_delete" => {
                let id: i64 = need(a, "id")?;
                if lock(&self.inner.live)
                    .log
                    .as_ref()
                    .is_some_and(|l| l.id == id)
                {
                    return Err(Error::new("log_active", "stop the recording first"));
                }
                self.db(|d| d.delete_log(id))?;
                Ok(Value::Null)
            }
            "profiles" => Ok(j(&self.db(|d| d.profiles())?)),
            "profile_save" => {
                let p: Value = need(a, "profile")?;
                let vin_s: String = need(&p, "vin")?;
                let info = vin::decode(&vin_s);
                if !info.valid {
                    return Err(Error::invalid("vin", "not a valid VIN")
                        .with("problem", info.problem.unwrap_or("")));
                }
                let name = text(&p, "name", 80)?;
                let notes = text(&p, "notes", 4000)?;
                let fuel =
                    Fuel::parse(&arg::<String>(&p, "fuel")?.unwrap_or_else(|| "petrol".into()))
                        .ok_or_else(|| Error::invalid("fuel", "unknown fuel"))?;
                let displacement_l: Option<f64> = arg(&p, "displacement_l")?;
                if displacement_l.is_some_and(|d| !(0.05..=20.0).contains(&d)) {
                    return Err(
                        Error::invalid("displacement_l", "displacement out of range")
                            .with("min", 0.05)
                            .with("max", 20.0),
                    );
                }
                let ve: f64 = arg(&p, "volumetric_efficiency")?.unwrap_or(0.85);
                if !(0.3..=1.2).contains(&ve) {
                    return Err(Error::invalid(
                        "volumetric_efficiency",
                        "volumetric efficiency out of range",
                    )
                    .with("min", 0.3)
                    .with("max", 1.2));
                }
                let existing = self.db(|d| d.profile(&info.vin))?;
                let prof = Profile {
                    vin: info.vin.clone(),
                    name,
                    notes,
                    fuel,
                    displacement_l,
                    volumetric_efficiency: ve,
                    created: existing.as_ref().map(|x| x.created).unwrap_or_else(now_ms),
                    updated: now_ms(),
                    last_seen: existing.and_then(|x| x.last_seen),
                };
                let saved = self.db(|d| d.save_profile(&prof))?;
                let current = lock(&self.inner.conn)
                    .as_ref()
                    .and_then(|c| c.vehicle.vin.clone());
                if current.as_deref() == Some(&saved.vin) {
                    lock(&self.inner.live).params = saved.params();
                }
                Ok(j(&saved))
            }
            "profile_delete" => {
                let v: String = need(a, "vin")?;
                self.db(|d| d.delete_profile(&v))?;
                Ok(Value::Null)
            }
            "reports" => Ok(j(&self.db(|d| d.reports())?)),
            "report_create" => self.report_create(a),
            "report_get" => {
                let id: i64 = need(a, "id")?;
                self.db(|d| d.report(id))
            }
            "report_delete" => {
                let id: i64 = need(a, "id")?;
                self.db(|d| d.delete_report(id))?;
                Ok(Value::Null)
            }
            "report_export" => {
                let id: i64 = need(a, "id")?;
                let dir = PathBuf::from(need::<String>(a, "dir")?.trim());
                let lang: String = arg(a, "lang")?.unwrap_or_else(|| "en".into());
                let formats: Vec<String> = arg(a, "formats")?
                    .unwrap_or_else(|| vec!["html".into(), "md".into(), "json".into()]);
                if formats.is_empty() {
                    return Err(Error::required("formats"));
                }
                let r = self.db(|d| d.report(id))?;
                let base = report::file_base(
                    "openobd-report",
                    r["vehicle"]["vin"].as_str(),
                    r["created"].as_i64().unwrap_or(0),
                );
                let mut out = vec![];
                for f in &formats {
                    let body = match f.as_str() {
                        "html" => report::html(&r, &lang),
                        "md" => report::markdown(&r, &lang),
                        "json" => serde_json::to_string_pretty(&r).unwrap_or_default(),
                        _ => return Err(Error::invalid("formats", "unknown format")),
                    };
                    out.push(
                        report::write_new(&dir, &base, f, body.as_bytes())?
                            .display()
                            .to_string(),
                    );
                }
                Ok(json!({ "paths": out }))
            }
            "garage_export" => {
                let id: i64 = need(a, "id")?;
                let dir = PathBuf::from(need::<String>(a, "dir")?.trim());
                let r = self.db(|d| d.report(id))?;
                let g = report::garage(&r);
                let base = report::file_base(
                    "openobd-garage",
                    r["vehicle"]["vin"].as_str(),
                    r["created"].as_i64().unwrap_or(0),
                );
                let p = report::write_new(
                    &dir,
                    &base,
                    "json",
                    serde_json::to_string_pretty(&g)
                        .unwrap_or_default()
                        .as_bytes(),
                )?;
                Ok(json!({ "path": p.display().to_string() }))
            }
            "events" => Ok(j(&self.db(|d| d.events())?)),
            "decode_vin" => Ok(j(&vin::decode(&need::<String>(a, "vin")?))),
            "decode_dtc" => {
                let c: String = need(a, "code")?;
                if dtc::raw(&c).is_none() {
                    return Err(Error::invalid("code", "not a trouble code"));
                }
                Ok(j(&dtc::describe(&c)))
            }
            _ => {
                Err(Error::new("unknown_cmd", format!("unknown command {cmd}"))
                    .with("command", cmd))
            }
        }
    }

    fn car(&self) -> Option<Car> {
        if !self.settings().is_ok_and(|s| s.garage) {
            return None;
        }
        let mut car = self
            .with_conn(|c| {
                Ok((!c.source.simulated).then(|| Car {
                    session: format!("{}-{}", c.connected_at, std::process::id()),
                    vin: c.vehicle.vin.clone(),
                    name: None,
                    odometer_km: c.vehicle.odometer_km,
                }))
            })
            .ok()??;
        if let Some(vin) = &car.vin {
            car.name = self
                .db(|d| d.profile(vin))
                .ok()
                .flatten()
                .map(|p| p.name)
                .filter(|n| !n.trim().is_empty());
        }
        Some(car)
    }

    fn hand_over(&self, car: Option<&Car>, kind: &str, read_ms: i64, detail: (&str, Value)) {
        let Some(car) = car else { return };
        let m = handover::message(kind, read_ms, car, detail);
        if let Err(e) = handover::post(&self.inner.data, &m) {
            let v = json!({ "message": e.message });
            let _ = self.db(|d| d.event(car.vin.as_deref(), "garage_failed", &v));
        }
    }

    fn hand_over_dtcs(&self, s: &DtcScan) {
        let l: Vec<Value> = s
            .dtcs
            .iter()
            .map(|d| json!({ "code": d.code, "kind": d.kind, "ecu": d.ecu }))
            .collect();
        self.hand_over(
            self.car().as_ref(),
            "obd",
            s.at,
            ("diagnostics", json!({ "dtcs": l })),
        );
    }

    fn remember(&self, vin_s: &str, v: &VehicleInfo) -> Result<()> {
        let info = vin::decode(vin_s);
        if !info.valid {
            return Ok(());
        }
        let fuel = Fuel::from_obd(v.fuel_type_key.as_deref());
        let p = self.db(|d| {
            if d.profile(vin_s)?.is_none() {
                d.save_profile(&Profile {
                    vin: vin_s.to_string(),
                    name: String::new(),
                    notes: String::new(),
                    fuel,
                    displacement_l: None,
                    volumetric_efficiency: 0.85,
                    created: now_ms(),
                    updated: now_ms(),
                    last_seen: None,
                })?;
            }
            d.seen(vin_s)?;
            d.profile(vin_s)
        })?;
        if let Some(p) = p {
            lock(&self.inner.live).params = p.params();
        }
        Ok(())
    }

    fn connect(&self, a: &Value) -> Result<Value> {
        self.stop_live();
        *lock(&self.inner.conn) = None;
        *lock(&self.inner.faults) = None;
        let settings = self.settings()?;
        let kind: String = need(a, "kind")?;
        let protocol: u8 = arg(a, "protocol")?.unwrap_or(0);
        if protocol > 9 {
            return Err(Error::invalid("protocol", "protocol must be 0 to 9"));
        }
        let timeout = Duration::from_millis(
            arg::<u64>(a, "timeout_ms")?
                .unwrap_or(settings.timeout_ms)
                .clamp(200, 30_000),
        );
        let (link, source): (Box<dyn Link>, Source) = match kind.as_str() {
            "simulator" => {
                let scenario = arg::<String>(a, "scenario")?.unwrap_or_else(|| "can11".into());
                let sc = Scenario::parse(&scenario)
                    .ok_or_else(|| Error::invalid("scenario", "unknown simulator scenario"))?;
                let cfg = SimConfig {
                    scenario: sc,
                    engine_running: arg(a, "engine_running")?.unwrap_or(true),
                    timeout_pids: arg(a, "timeout_pids")?.unwrap_or_default(),
                    bus_error_once: arg(a, "bus_error_once")?.unwrap_or(false),
                    stn: arg(a, "stn")?.unwrap_or(false),
                    coding_changed: arg(a, "coding_changed")?.unwrap_or(false),
                };
                (
                    Box::new(SimLink::new(cfg)),
                    Source {
                        kind,
                        target: scenario.clone(),
                        baud: None,
                        protocol,
                        scenario: Some(scenario),
                        simulated: true,
                    },
                )
            }
            "serial" => {
                let port: String = need(a, "port")?;
                let port = port.trim().to_string();
                if port.is_empty() {
                    return Err(Error::required("port"));
                }
                let baud: u32 = arg(a, "baud")?.unwrap_or(38400);
                if !(1200..=4_000_000).contains(&baud) {
                    return Err(Error::invalid("baud", "baud rate out of range"));
                }
                let l = SerialLink::open(&port, baud).map_err(|e| {
                    Error::new("open_failed", format!("{port}: {e}"))
                        .with("target", port.clone())
                        .with("detail", e.to_string())
                })?;
                (
                    Box::new(l),
                    Source {
                        kind,
                        target: port,
                        baud: Some(baud),
                        protocol,
                        scenario: None,
                        simulated: false,
                    },
                )
            }
            "tcp" => {
                let addr: String = need(a, "address")?;
                let addr = addr.trim().to_string();
                if addr
                    .rsplit_once(':')
                    .and_then(|(_, p)| p.parse::<u16>().ok())
                    .is_none()
                {
                    return Err(Error::invalid(
                        "address",
                        "use host:port, for example 192.168.0.10:35000",
                    ));
                }
                let l = TcpLink::connect(&addr, Duration::from_secs(5)).map_err(|e| {
                    Error::new("open_failed", format!("{addr}: {e}"))
                        .with("target", addr.clone())
                        .with("detail", e.to_string())
                })?;
                let simulated = arg(a, "simulated_endpoint")?.unwrap_or(false);
                (
                    Box::new(l),
                    Source {
                        kind,
                        target: addr,
                        baud: None,
                        protocol,
                        scenario: None,
                        simulated,
                    },
                )
            }
            _ => {
                return Err(Error::invalid(
                    "kind",
                    "kind must be simulator, serial or tcp",
                ))
            }
        };
        let mut elm = Elm::new(link, timeout);
        let adapter = elm.init(protocol)?;
        let supported = obd::supported(&mut elm, 1)?;
        let vehicle = obd::vehicle(&mut elm, &supported)?;
        let dtcs = obd::scan_dtcs(&mut elm).ok();
        let vin = vehicle.vin.clone();
        {
            let mut lb = lock(&self.inner.live);
            *lb = LiveBuf::default();
            lb.params = Params {
                fuel: Fuel::from_obd(vehicle.fuel_type_key.as_deref()),
                ..Params::default()
            };
        }
        *lock(&self.inner.conn) = Some(Conn {
            elm,
            source,
            adapter,
            supported,
            vehicle: vehicle.clone(),
            dtcs: dtcs.clone(),
            connected_at: now_ms(),
        });
        if let Some(v) = vin {
            self.remember(&v, &vehicle)?;
        }
        if let Some(s) = &dtcs {
            self.hand_over_dtcs(s);
        }
        self.status()
    }

    pub fn status(&self) -> Result<Value> {
        let settings = self.settings()?;
        let live = {
            let lb = lock(&self.inner.live);
            json!({ "running": lb.running, "pids": lb.pids, "interval_ms": lb.interval_ms, "cycle_ms": lb.cycle_ms, "log": lb.log, "params": lb.params })
        };
        let vin = lock(&self.inner.conn)
            .as_ref()
            .and_then(|c| c.vehicle.vin.clone());
        let profile = match vin {
            Some(v) => self.db(|d| d.profile(&v))?,
            None => None,
        };
        self.status_with(profile, settings, live)
    }

    fn status_with(
        &self,
        profile: Option<Profile>,
        settings: Settings,
        live: Value,
    ) -> Result<Value> {
        let g = lock(&self.inner.conn);
        let Some(c) = g.as_ref() else {
            return Ok(json!({ "connected": false, "settings": settings, "live": live }));
        };
        Ok(json!({
            "connected": true,
            "source": c.source,
            "adapter": c.adapter,
            "supported": c.supported.all,
            "supported_per_ecu": c.supported.per_ecu,
            "vehicle": c.vehicle,
            "dtcs": c.dtcs,
            "connected_at": c.connected_at,
            "requests": c.elm.requests,
            "timeouts": c.elm.timeouts,
            "profile": profile,
            "settings": settings,
            "live": live,
        }))
    }

    fn new_token(&self) -> String {
        let mut c = lock(&self.inner.counter);
        *c += 1;
        format!("{:x}-{:x}-{:x}", now_ms(), std::process::id(), *c)
    }

    fn clear_prepare(&self) -> Result<Value> {
        let s = self.settings()?;
        if !s.allow_clear_dtc {
            return Err(Error::new(
                "clear_disabled",
                "clearing trouble codes is turned off in the settings",
            ));
        }
        self.stop_live();
        let (vin, stored, pending, engine) = self.with_conn(|c| {
            let engine = if c.supported.all.contains(&0x0C) {
                match obd::read_value(&mut c.elm, 0x0C)? {
                    Some((_, rpm)) if rpm > 0.0 => {
                        return Err(Error::new(
                            "engine_running",
                            "the engine is running; switch it off and leave the ignition on",
                        )
                        .with("rpm", rpm))
                    }
                    Some(_) => "off",
                    None => "unknown",
                }
            } else {
                "unknown"
            };
            let d = c.dtcs.clone().unwrap_or_default();
            Ok((
                c.vehicle.vin.clone(),
                d.dtcs.iter().filter(|x| x.kind == "stored").count(),
                d.dtcs.iter().filter(|x| x.kind == "pending").count(),
                engine,
            ))
        })?;
        let token = self.new_token();
        *lock(&self.inner.token) = Some((token.clone(), now_ms() + 120_000));
        Ok(json!({
            "token": token,
            "vin": vin,
            "stored": stored,
            "pending": pending,
            "engine": engine,
            "consequences": ["dtcs_erased", "freeze_frame_erased", "readiness_reset", "inspection", "permanent_stay", "mil_off"],
            "expires_in_s": 120,
        }))
    }

    fn clear_dtcs(&self, a: &Value) -> Result<Value> {
        let s = self.settings()?;
        if !s.allow_clear_dtc {
            return Err(Error::new(
                "clear_disabled",
                "clearing trouble codes is turned off in the settings",
            ));
        }
        let token: String = need(a, "token")?;
        let ack: bool = arg(a, "acknowledged")?.unwrap_or(false);
        if !ack {
            return Err(Error::new(
                "not_acknowledged",
                "the consequences must be acknowledged",
            ));
        }
        let ok = {
            let mut g = lock(&self.inner.token);
            let valid = g
                .as_ref()
                .is_some_and(|(t, exp)| *t == token && now_ms() <= *exp);
            *g = None;
            valid
        };
        if !ok {
            return Err(Error::new(
                "token_invalid",
                "the confirmation expired or was already used; start again",
            ));
        }
        self.stop_live();
        let (vin, result) = self.with_conn(|c| {
            if c.supported.all.contains(&0x0C) {
                if let Some((_, rpm)) = obd::read_value(&mut c.elm, 0x0C)? {
                    if rpm > 0.0 {
                        return Err(Error::new(
                            "engine_running",
                            "the engine is running; switch it off and leave the ignition on",
                        )
                        .with("rpm", rpm));
                    }
                }
            }
            let msgs = c.elm.clear_dtcs_confirmed()?;
            let acked: Vec<String> = msgs
                .iter()
                .filter(|m| m.data.first() == Some(&0x44))
                .map(|m| m.ecu.clone())
                .collect();
            let refused: Vec<Value> = msgs
                .iter()
                .filter(|m| m.data.len() >= 3 && m.data[0] == 0x7F && m.data[1] == 0x04)
                .map(|m| json!({ "ecu": m.ecu, "nrc": format!("{:02X}", m.data[2]) }))
                .collect();
            Ok((
                c.vehicle.vin.clone(),
                json!({ "acknowledged_by": acked, "refused_by": refused }),
            ))
        })?;
        let detail = result.clone();
        let _ = self.db(|d| d.event(vin.as_deref(), "clear_dtcs", &detail));
        let acked = result["acknowledged_by"]
            .as_array()
            .is_some_and(|x| !x.is_empty());
        let refused = result["refused_by"].as_array().cloned().unwrap_or_default();
        let scan = self.with_conn(|c| {
            let s = obd::scan_dtcs(&mut c.elm)?;
            c.dtcs = Some(s.clone());
            c.vehicle = obd::vehicle(&mut c.elm, &c.supported)?;
            Ok(s)
        })?;
        if !acked {
            if let Some(r) = refused.first() {
                return Err(Error::new(
                    "clear_refused",
                    "the control unit refused to clear the codes",
                )
                .with("nrc", r["nrc"].clone())
                .with("ecu", r["ecu"].clone()));
            }
            return Err(Error::new(
                "clear_no_response",
                "no control unit confirmed the request",
            ));
        }
        self.hand_over_dtcs(&scan);
        Ok(json!({ "result": result, "dtcs": scan }))
    }

    pub fn stop_coding(&self) {
        let p = lock(&self.inner.reader).take();
        if let Some(p) = p {
            p.stop.store(true, Ordering::SeqCst);
            let _ = p.handle.join();
        }
    }

    fn coding_start(&self, a: &Value, faults: bool) -> Result<Value> {
        let deep: bool = arg(a, "deep")?.unwrap_or(false);
        let want: Option<String> = arg(a, "profile")?;
        self.stop_live();
        self.stop_coding();
        let (plan, protocol, vin, source) = self.with_conn(|c| {
            let p = c.adapter.protocol;
            let profile = match want.as_deref() {
                None | Some("auto") => coding::Profile::detect(c.vehicle.vin.as_deref(), p),
                Some(s) => Some(
                    coding::Profile::parse(s)
                        .ok_or_else(|| Error::invalid("profile", "unknown vehicle type"))?,
                ),
            }
            .ok_or_else(|| {
                Error::new(
                    "coding_unknown",
                    "the vehicle type was not recognised; choose it",
                )
            })?;
            if faults && profile != coding::Profile::BmwE {
                return Err(Error::new(
                    "faults_bmw_only",
                    "reading all control units works with BMW E series on CAN only",
                ));
            }
            if !profile.fits(p) {
                return Err(Error::new(
                    "coding_protocol",
                    "this vehicle type does not match the connected protocol",
                )
                .with("protocol", c.adapter.protocol_name.clone()));
            }
            if !faults && c.supported.all.contains(&0x0C) {
                if let Some((_, rpm)) = obd::read_value(&mut c.elm, 0x0C)? {
                    if rpm > 0.0 {
                        return Err(Error::new(
                            "engine_running",
                            "the engine is running; switch it off and leave the ignition on",
                        )
                        .with("rpm", rpm));
                    }
                }
            }
            let kwp_units = c
                .adapter
                .ecus
                .iter()
                .filter_map(|e| u8::from_str_radix(e, 16).ok())
                .collect();
            Ok((
                Plan {
                    profile,
                    deep,
                    kwp_units,
                },
                c.source.protocol,
                c.vehicle.vin.clone(),
                serde_json::to_value(&c.source).unwrap_or_default(),
            ))
        })?;
        *lock(&self.inner.coding) = Progress {
            kind: if faults { "faults" } else { "coding" }.into(),
            running: true,
            phase: "units".into(),
            ..Progress::default()
        };
        let stop = Arc::new(AtomicBool::new(false));
        let (h, s) = (self.clone(), stop.clone());
        let handle =
            std::thread::spawn(move || h.coding_run(plan, faults, protocol, vin, source, s));
        *lock(&self.inner.reader) = Some(Poller { stop, handle });
        Ok(serde_json::to_value(lock(&self.inner.coding).clone()).unwrap_or_default())
    }

    fn coding_run(
        &self,
        plan: Plan,
        faults: bool,
        protocol: u8,
        vin: Option<String>,
        source: Value,
        stop: Arc<AtomicBool>,
    ) {
        let mut units = vec![];
        let mut found = vec![];
        let mut p = lock(&self.inner.coding).clone();
        let car = self.car();
        let res = self
            .with_conn(|c| Session::open(&mut c.elm, plan.profile))
            .and_then(|mut session| {
                let step: &mut coding::Step = &mut |f| self.with_conn(|c| f(&mut c.elm));
                let report: &mut dyn FnMut(&Progress) -> bool = &mut |p| {
                    *lock(&self.inner.coding) = p.clone();
                    !stop.load(Ordering::SeqCst)
                };
                let (s, p) = (&mut session, &mut p);
                if !faults {
                    return coding::read_all(&plan, s, step, report, p, &mut units);
                }
                Ok(coding::find_units(&plan, s, step, report, p, &mut units)?
                    && unit_faults::read(&plan, s, step, report, p, &units, &mut found)?)
            });
        let restored = self.with_conn(|c| {
            c.elm.init(protocol).or_else(|_| {
                std::thread::sleep(Duration::from_secs(1));
                c.elm.init(protocol)
            })
        });
        if restored.is_err() {
            *lock(&self.inner.conn) = None;
        }
        let complete = matches!(res, Ok(true));
        let mut error = res.err().or(restored.err());
        let mut result = None;
        if faults {
            if !found.is_empty() {
                let b = unit_faults::body(vin.as_deref(), &source, complete, &found);
                self.hand_over(
                    car.as_ref(),
                    "bmw",
                    now_ms(),
                    ("bmw", json!({ "complete": complete, "units": found })),
                );
                *lock(&self.inner.faults) = Some(b);
            } else if error.is_none() && complete {
                error = Some(Error::new("faults_no_unit", "no control unit answered"));
            }
        } else if units
            .iter()
            .any(|u| !u.ident.is_empty() || !u.coding.is_empty())
        {
            let b = coding::body(&plan, vin.as_deref(), &source, complete, &units);
            match self.db(|d| d.add_coding(&b)) {
                Ok(id) => {
                    result = Some(id);
                    let values: usize = units.iter().map(|u| u.coding.len()).sum();
                    let v = json!({ "reading": id, "complete": complete, "units": units.len(), "values": values });
                    self.hand_over(car.as_ref(), "coding", now_ms(), ("coding", v));
                }
                Err(e) => error = Some(e),
            }
        } else if error.is_none() && complete {
            error = Some(Error::new("coding_none", "no control unit gave any values"));
        }
        let mut p = lock(&self.inner.coding);
        p.running = false;
        p.complete = complete;
        p.result = result;
        p.units = units.len() as u32;
        p.error = error.and_then(|e| serde_json::from_str(&e.to_json()).ok());
    }

    pub fn stop_live(&self) {
        let p = lock(&self.inner.poller).take();
        if let Some(p) = p {
            p.stop.store(true, Ordering::SeqCst);
            let _ = p.handle.join();
        }
        let log = {
            let mut lb = lock(&self.inner.live);
            lb.running = false;
            lb.log.take()
        };
        if let Some(l) = log {
            let _ = self.db(|d| d.end_log(l.id, l.truncated));
        }
    }

    fn live_start(&self, a: &Value) -> Result<Value> {
        let settings = self.settings()?;
        let list: Vec<String> = need(a, "pids")?;
        let interval: u64 = arg(a, "interval_ms")?.unwrap_or(settings.poll_interval_ms);
        if !(MIN_POLL_MS..=MAX_POLL_MS).contains(&interval) {
            return Err(Error::invalid("interval_ms", "poll interval out of range")
                .with("min", MIN_POLL_MS)
                .with("max", MAX_POLL_MS));
        }
        if list.is_empty() {
            return Err(Error::required("pids"));
        }
        if list.len() > MAX_LIVE_PIDS {
            return Err(Error::new("too_many_pids", "too many values selected")
                .with("max", MAX_LIVE_PIDS as u64));
        }
        let sup = self.with_conn(|c| Ok(c.supported.all.clone()))?;
        let mut pids_v = vec![];
        for s in list {
            let p = u8::from_str_radix(s.trim(), 16)
                .map_err(|_| Error::invalid("pids", "PIDs are hex numbers"))?;
            if pids::def(p).is_none() || !sup.contains(&p) {
                return Err(
                    Error::new("unsupported_pid", format!("PID {p:02X} is not supported"))
                        .with("pid", format!("{p:02X}")),
                );
            }
            if !pids_v.contains(&p) {
                pids_v.push(p);
            }
        }
        self.stop_live();
        {
            let mut lb = lock(&self.inner.live);
            lb.running = true;
            lb.pids = pids_v;
            lb.interval_ms = interval;
            lb.samples.clear();
            lb.latest.clear();
            lb.errors.clear();
            lb.fuel = None;
            lb.stopped = None;
        }
        let stop = Arc::new(AtomicBool::new(false));
        let st = stop.clone();
        let inner = self.inner.clone();
        let host = self.clone();
        let handle = std::thread::spawn(move || poll(inner, host, st));
        *lock(&self.inner.poller) = Some(Poller { stop, handle });
        self.live_read(&json!({ "since": u64::MAX }))
    }

    fn live_read(&self, a: &Value) -> Result<Value> {
        let since: u64 = arg(a, "since")?.unwrap_or(0);
        let lb = lock(&self.inner.live);
        let samples: Vec<&Sample> = lb
            .samples
            .iter()
            .filter(|s| since == u64::MAX || s.seq > since)
            .collect();
        let skip = samples.len().saturating_sub(1200);
        Ok(json!({
            "running": lb.running,
            "pids": lb.pids,
            "interval_ms": lb.interval_ms,
            "cycle_ms": lb.cycle_ms,
            "seq": lb.seq,
            "samples": if since == u64::MAX { vec![] } else { samples[skip..].to_vec() },
            "latest": lb.latest,
            "errors": lb.errors,
            "fuel": lb.fuel,
            "params": lb.params,
            "log": lb.log,
            "stopped": lb.stopped,
        }))
    }

    fn log_start(&self, a: &Value) -> Result<Value> {
        let settings = self.settings()?;
        let name = text(a, "name", 80)?;
        let (vin, source, simulated) = self.with_conn(|c| {
            Ok((
                c.vehicle.vin.clone(),
                format!("{} {}", c.source.kind, c.source.target),
                c.source.simulated,
            ))
        })?;
        let mut lb = lock(&self.inner.live);
        if !lb.running {
            return Err(Error::new("live_not_running", "start live data first"));
        }
        if lb.log.is_some() {
            return Err(Error::new("log_active", "a recording is already running"));
        }
        let mut channels: Vec<String> = lb.pids.iter().map(|p| channel(*p)).collect();
        channels.push("fuel_lph".into());
        channels.push("fuel_l100".into());
        let name = if name.trim().is_empty() {
            report::file_base("log", vin.as_deref(), now_ms())
        } else {
            name
        };
        let id = self.db(|d| {
            d.create_log(
                vin.as_deref(),
                &name,
                settings.log_interval_ms,
                &channels,
                &source,
                simulated,
            )
        })?;
        lb.log = Some(ActiveLog {
            id,
            name,
            interval_ms: settings.log_interval_ms,
            rows: 0,
            max_rows: settings.max_log_rows,
            truncated: false,
            last_t: 0,
        });
        Ok(serde_json::to_value(&lb.log).unwrap_or_default())
    }

    fn report_create(&self, a: &Value) -> Result<Value> {
        let notes = text(a, "notes", 4000)?;
        let live_latest: BTreeMap<String, Latest> = lock(&self.inner.live).latest.clone();
        let running = lock(&self.inner.live).running;
        let (vehicle, dtcs, adapter, source, snapshot) = self.with_conn(|c| {
            c.vehicle = obd::vehicle(&mut c.elm, &c.supported)?;
            let d = obd::scan_dtcs(&mut c.elm)?;
            c.dtcs = Some(d.clone());
            let mut snap = vec![];
            for pid in SNAPSHOT_PIDS {
                let Some(def) = pids::def(pid) else { continue };
                if !c.supported.all.contains(&pid) {
                    continue;
                }
                let v = if running {
                    live_latest.get(&channel(pid)).map(|l| l.value)
                } else {
                    None
                };
                let v = match v {
                    Some(v) => Some(v),
                    None => obd::read_value(&mut c.elm, pid).ok().flatten().map(|x| x.1),
                };
                if let Some(v) = v {
                    snap.push(json!({ "pid": pid, "key": def.key, "value": v, "unit": def.unit }));
                }
            }
            Ok((
                c.vehicle.clone(),
                d,
                c.adapter.clone(),
                c.source.clone(),
                snap,
            ))
        })?;
        let profile = match &vehicle.vin {
            Some(v) => self.db(|d| d.profile(v))?,
            None => None,
        };
        let created = now_ms();
        let body = json!({
            "format": "openobd.report",
            "version": 1,
            "app_version": env!("CARGO_PKG_VERSION"),
            "created": created,
            "created_utc": crate::iso(created),
            "source": source,
            "adapter": adapter,
            "vehicle": vehicle,
            "profile": profile.map(|p| json!({ "name": p.name, "notes": p.notes, "fuel": p.fuel })),
            "dtcs": dtcs,
            "snapshot": snapshot,
            "notes": notes,
        });
        let id = self.db(|d| {
            d.add_report(
                vehicle.vin.as_deref(),
                &format!("{} {}", source.kind, source.target),
                source.simulated,
                dtcs.dtcs.len(),
                vehicle.mil,
                &body,
            )
        })?;
        self.hand_over_dtcs(&dtcs);
        let mut out = body;
        out["id"] = id.into();
        Ok(out)
    }
}

fn poll(inner: Arc<Inner>, host: Host, stop: Arc<AtomicBool>) {
    while !stop.load(Ordering::SeqCst) {
        let start = Instant::now();
        let (list, interval, params) = {
            let lb = lock(&inner.live);
            (lb.pids.clone(), lb.interval_ms, lb.params.clone())
        };
        let mut vals: BTreeMap<u8, f64> = BTreeMap::new();
        let mut latest: Vec<(String, f64, String, String)> = vec![];
        let mut errors: Vec<(String, Value)> = vec![];
        let mut fatal: Option<Value> = None;
        for pid in &list {
            if stop.load(Ordering::SeqCst) {
                break;
            }
            let r = {
                let mut g = lock(&inner.conn);
                match g.as_mut() {
                    None => Err(Error::new("not_connected", "no adapter is connected")),
                    Some(c) => obd::read_pid(&mut c.elm, *pid),
                }
            };
            let ch = channel(*pid);
            match r {
                Ok(list) => {
                    let d = pids::def(*pid);
                    match list.into_iter().find_map(|(e, b)| d.and_then(|d| d.decode(&b)).map(|v| (e, v, b))) {
                        Some((e, v, b)) => {
                            vals.insert(*pid, v);
                            latest.push((ch, v, e, hex(&b[..d.map(|d| d.len()).unwrap_or(b.len()).min(b.len())])));
                        }
                        None => errors.push((ch, json!({ "code": "no_data", "message": "no answer with data", "params": {} }))),
                    }
                }
                Err(e) if matches!(e.code, "link" | "not_connected") => {
                    fatal = Some(serde_json::from_str(&e.to_json()).unwrap_or_default());
                    break;
                }
                Err(e) => errors.push((ch, serde_json::from_str(&e.to_json()).unwrap_or_default())),
            }
        }
        let est = fuel::estimate(&vals, &params);
        let t = now_ms();
        let log_row = {
            let mut lb = lock(&inner.live);
            if let Some(f) = fatal {
                lb.running = false;
                lb.stopped = Some(f);
                stop.store(true, Ordering::SeqCst);
            }
            let mut v: BTreeMap<String, f64> =
                vals.iter().map(|(p, x)| (channel(*p), *x)).collect();
            if let Some(x) = est.l_per_h {
                v.insert("fuel_lph".into(), x);
            }
            if let Some(x) = est.l_per_100km {
                v.insert("fuel_l100".into(), x);
            }
            lb.seq += 1;
            let seq = lb.seq;
            lb.samples.push_back(Sample {
                seq,
                t,
                v: v.clone(),
            });
            while lb.samples.len() > 7200 {
                lb.samples.pop_front();
            }
            for (ch, val, ecu, raw) in latest {
                let e = lb.latest.entry(ch.clone()).or_insert(Latest {
                    value: val,
                    min: val,
                    max: val,
                    ecu: ecu.clone(),
                    raw: raw.clone(),
                    t,
                });
                e.value = val;
                e.min = e.min.min(val);
                e.max = e.max.max(val);
                e.ecu = ecu;
                e.raw = raw;
                e.t = t;
                lb.errors.remove(&ch);
            }
            for (ch, e) in errors {
                lb.errors.insert(ch, e);
            }
            lb.fuel = Some(est);
            lb.cycle_ms = start.elapsed().as_millis() as u64;
            match lb.log.as_mut() {
                Some(l)
                    if !l.truncated && t - l.last_t >= l.interval_ms as i64 && !v.is_empty() =>
                {
                    l.last_t = t;
                    Some((l.id, seq, v))
                }
                _ => None,
            }
        };
        if let Some((id, seq, v)) = log_row {
            let rows: Vec<(String, f64)> = v.into_iter().collect();
            let ok = host.db(|d| d.append_samples(id, seq, t, &rows)).is_ok();
            let mut lb = lock(&inner.live);
            if let Some(l) = lb.log.as_mut().filter(|l| l.id == id) {
                if ok {
                    l.rows += 1;
                }
                if l.rows >= l.max_rows {
                    l.truncated = true;
                    let id = l.id;
                    lb.log = None;
                    drop(lb);
                    let _ = host.db(|d| d.end_log(id, true));
                }
            }
        }
        let wait = Duration::from_millis(interval);
        while start.elapsed() < wait && !stop.load(Ordering::SeqCst) {
            std::thread::sleep(
                Duration::from_millis(10)
                    .min(wait.saturating_sub(start.elapsed()))
                    .max(Duration::from_millis(1)),
            );
        }
    }
}

mod erased {
    use serde_json::Value;
    pub trait Ser {
        fn to_value(&self) -> Value;
    }
    impl<T: serde::Serialize> Ser for T {
        fn to_value(&self) -> Value {
            serde_json::to_value(self).unwrap_or(Value::Null)
        }
    }
}
