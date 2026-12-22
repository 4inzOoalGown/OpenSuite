use crate::analysis;
use crate::capture::{self, Format};
use crate::export::{self, Lang};
use crate::live::Engine;
use crate::sources::Spec;
use crate::stats;
use crate::store::{Session, Store};
use crate::telemetry::{IsolatedSampler, Sampler, SystemSampler};
use crate::{mangohud, now_ms, perm, presentmon, Error, Result};
use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, UNIX_EPOCH};

pub const METRICS: [&str; 10] = [
    "fps",
    "frametime",
    "low1",
    "cpu",
    "gpu_util",
    "vram",
    "ram",
    "cpu_temp",
    "gpu_temp",
    "graph",
];
pub const CORNERS: [&str; 5] = [
    "top-left",
    "top-right",
    "bottom-left",
    "bottom-right",
    "custom",
];

#[derive(Clone)]
pub struct Host {
    pub data: PathBuf,
    pub engine: Engine,
    store: Arc<Mutex<Option<Store>>>,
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

fn path_arg(args: &Value, key: &str) -> Result<PathBuf> {
    let p: String = need(args, key)?;
    let p = p.trim();
    if p.is_empty() {
        return Err(Error::required(key));
    }
    Ok(PathBuf::from(p))
}

pub fn default_settings() -> Value {
    json!({
        "presentmon": { "program": "", "process": "", "extra_args": "" },
        "mangohud": { "folder": "" },
        "record": { "duration_s": 60, "timed": false, "delay_s": 0 },
        "overlay": {
            "metrics": ["fps", "frametime", "low1", "cpu", "gpu_util", "ram", "graph"],
            "corner": "top-left", "offset_x": 16, "offset_y": 16, "opacity": 0.85, "font_size": 14,
            "custom_x": null, "custom_y": null
        }
    })
}

fn merge(base: &mut Value, over: &Value) {
    match (base, over) {
        (Value::Object(b), Value::Object(o)) => {
            for (k, v) in o {
                match b.get_mut(k) {
                    Some(bv) if bv.is_object() && v.is_object() => merge(bv, v),
                    _ => {
                        b.insert(k.clone(), v.clone());
                    }
                }
            }
        }
        (b, o) => *b = o.clone(),
    }
}

fn num_in(v: &Value, path: &[&str], lo: f64, hi: f64) -> Result<()> {
    let mut cur = v;
    for p in path {
        cur = &cur[p];
    }
    if cur.is_null() {
        return Ok(());
    }
    match cur.as_f64() {
        Some(x) if (lo..=hi).contains(&x) => Ok(()),
        _ => Err(Error::invalid(
            &path.join("."),
            format!("{} must be between {lo} and {hi}", path.join(".")),
        )
        .with("min", lo)
        .with("max", hi)),
    }
}

pub fn validate_settings(v: &Value) -> Result<()> {
    num_in(v, &["overlay", "opacity"], 0.2, 1.0)?;
    num_in(v, &["overlay", "font_size"], 10.0, 32.0)?;
    num_in(v, &["overlay", "offset_x"], 0.0, 4000.0)?;
    num_in(v, &["overlay", "offset_y"], 0.0, 4000.0)?;
    num_in(v, &["overlay", "custom_x"], -20000.0, 20000.0)?;
    num_in(v, &["overlay", "custom_y"], -20000.0, 20000.0)?;
    num_in(v, &["record", "duration_s"], 1.0, 86400.0)?;
    num_in(v, &["record", "delay_s"], 0.0, 600.0)?;
    let corner = v["overlay"]["corner"].as_str().unwrap_or("");
    if !CORNERS.contains(&corner) {
        return Err(Error::invalid(
            "overlay.corner",
            format!("unknown position {corner}"),
        ));
    }
    let metrics = v["overlay"]["metrics"]
        .as_array()
        .ok_or_else(|| Error::invalid("overlay.metrics", "metrics must be a list"))?;
    for m in metrics {
        if !m.as_str().is_some_and(|m| METRICS.contains(&m)) {
            return Err(Error::invalid(
                "overlay.metrics",
                format!("unknown metric {m}"),
            ));
        }
    }
    for k in [
        ["presentmon", "program"],
        ["presentmon", "process"],
        ["presentmon", "extra_args"],
        ["mangohud", "folder"],
    ] {
        if !v[k[0]][k[1]].is_string() {
            return Err(Error::invalid(
                &k.join("."),
                format!("{} must be text", k.join(".")),
            ));
        }
    }
    Ok(())
}

fn file_mtime_ms(p: &Path) -> Option<i64> {
    std::fs::metadata(p)
        .ok()?
        .modified()
        .ok()?
        .duration_since(UNIX_EPOCH)
        .ok()
        .map(|d| d.as_millis() as i64)
}

impl Host {
    pub fn new(
        data: PathBuf,
        sampler: Box<dyn Sampler>,
        synthetic_allowed: bool,
        tick: Duration,
    ) -> Host {
        Host {
            engine: Engine::new(data.clone(), sampler, synthetic_allowed, tick),
            data,
            store: Arc::new(Mutex::new(None)),
        }
    }

    pub fn system(data: PathBuf) -> Host {
        let synthetic = std::env::var("OPENFPS_SYNTHETIC").is_ok_and(|v| v == "1");
        let sampler: Box<dyn Sampler> =
            if std::env::var("OPENFPS_FAKE_TELEMETRY").is_ok_and(|v| v == "1") {
                Box::new(crate::telemetry::FakeSampler { n: 0 })
            } else {
                Box::new(IsolatedSampler::new(|| Box::new(SystemSampler::new(true))))
            };
        Host::new(data, sampler, synthetic, Duration::from_millis(100))
    }

    fn store(&self) -> Result<MutexGuard<'_, Option<Store>>> {
        let mut g = self.store.lock().unwrap_or_else(|e| e.into_inner());
        if g.is_none() {
            *g = Some(Store::open(&self.data)?);
        }
        Ok(g)
    }

    fn with_store<T>(&self, f: impl FnOnce(&mut Store) -> Result<T>) -> Result<T> {
        let mut g = self.store()?;
        f(g.as_mut().expect("store opened"))
    }

    pub fn dispatch(&self, cmd: &str, args: &Value) -> std::result::Result<Value, String> {
        self.run(cmd, args).map_err(|e| e.to_json())
    }

    pub fn settings(&self) -> Result<Value> {
        let mut v = default_settings();
        if let Some(s) = self.with_store(|s| s.setting("settings"))? {
            merge(&mut v, &s);
        }
        Ok(v)
    }

    fn save_settings(&self, args: &Value) -> Result<Value> {
        let patch: Value = need(args, "settings")?;
        let mut v = self.settings()?;
        merge(&mut v, &patch);
        validate_settings(&v)?;
        self.with_store(|s| s.set_setting("settings", &v))?;
        Ok(v)
    }

    fn spec(&self, args: &Value) -> Result<Spec> {
        if let Some(spec) = arg::<Spec>(args, "spec")? {
            return Ok(spec);
        }
        let kind: String = need(args, "source")?;
        let s = self.settings()?;
        let text = |a: &str, b: &str| s[a][b].as_str().unwrap_or("").to_string();
        Ok(match kind.as_str() {
            "presentmon" => Spec::PresentMon {
                program: text("presentmon", "program"),
                process: Some(text("presentmon", "process")).filter(|p| !p.trim().is_empty()),
                extra_args: Some(text("presentmon", "extra_args")).filter(|p| !p.trim().is_empty()),
                launcher_args: Vec::new(),
            },
            "mangohud" => Spec::MangoHud {
                folder: text("mangohud", "folder"),
            },
            "synthetic" => Spec::Synthetic {
                fps: arg(args, "fps")?,
            },
            other => return Err(Error::invalid("source", format!("unknown source {other}"))),
        })
    }

    fn sources(&self) -> Result<Value> {
        let s = self.settings()?;
        let program = s["presentmon"]["program"]
            .as_str()
            .unwrap_or("")
            .trim()
            .to_string();
        let folder = s["mangohud"]["folder"]
            .as_str()
            .unwrap_or("")
            .trim()
            .to_string();
        let latest = if folder.is_empty() {
            None
        } else {
            std::fs::read_dir(&folder).ok().and_then(|rd| {
                rd.flatten()
                    .filter(|e| {
                        let n = e.file_name().to_string_lossy().to_ascii_lowercase();
                        n.ends_with(".csv") && !n.ends_with("_summary.csv")
                    })
                    .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
                    .max_by(|a, b| a.0.cmp(&b.0))
                    .map(|(_, p)| p.display().to_string())
            })
        };
        Ok(json!({
            "presentmon": {
                "os_supported": cfg!(windows),
                "program": program,
                "configured": !program.is_empty(),
                "exists": !program.is_empty() && Path::new(&program).is_file(),
                "process": s["presentmon"]["process"],
                "args": crate::sources::presentmon_args(s["presentmon"]["process"].as_str(), s["presentmon"]["extra_args"].as_str()),
                "access": perm::check(),
            },
            "mangohud": {
                "os_supported": cfg!(target_os = "linux"),
                "folder": folder,
                "configured": !folder.is_empty(),
                "exists": !folder.is_empty() && Path::new(&folder).is_dir(),
                "latest": latest,
            },
            "synthetic": { "allowed": self.engine.synthetic_allowed() },
        }))
    }

    fn import_preview(&self, path: &Path) -> Result<Value> {
        let text = capture::read_text(path)?;
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        match capture::detect(&text) {
            Format::PresentMon => {
                let f = presentmon::parse(&text)?;
                Ok(json!({
                    "format": "presentmon", "file": path.display().to_string(), "version": f.version,
                    "column": f.ft_column, "processes": f.processes.iter().map(|p| json!({
                        "key": p.key(), "app": p.app, "pid": p.pid, "frames": p.frames, "dropped": p.dropped,
                        "stats": stats::compute(&p.frametimes),
                    })).collect::<Vec<_>>(), "bad_rows": f.bad_rows,
                }))
            }
            Format::MangoHud => {
                let c = mangohud::parse(&text, &name, &path.display().to_string())?;
                Ok(json!({
                    "format": "mangohud", "file": path.display().to_string(), "app": c.app, "frames": c.frametimes.len(),
                    "sampled": c.sampled, "system": c.system, "unavailable": c.unavailable, "samples": c.samples.len(),
                    "warnings": c.warnings, "stats": stats::compute(&c.frametimes),
                }))
            }
            Format::MangoHudSummary => Err(Error::new(
                "mangohud_summary",
                "this is a MangoHud summary file; import the frame log of the same run instead",
            )),
            Format::Unknown => Err(Error::new(
                "format",
                "the file is neither a PresentMon CSV nor a MangoHud log",
            )),
        }
    }

    fn import(&self, args: &Value) -> Result<Value> {
        let path = path_arg(args, "path")?;
        let text = capture::read_text(&path)?;
        let file = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let detail = path.display().to_string();
        let mut c =
            match capture::detect(&text) {
                Format::PresentMon => {
                    let f = presentmon::parse(&text)?;
                    presentmon::to_capture(&f, arg::<String>(args, "process")?.as_deref(), &detail)?
                }
                Format::MangoHud => mangohud::parse(&text, &file, &detail)?,
                Format::MangoHudSummary => return Err(Error::new(
                    "mangohud_summary",
                    "this is a MangoHud summary file; import the frame log of the same run instead",
                )),
                Format::Unknown => {
                    return Err(Error::new(
                        "format",
                        "the file is neither a PresentMon CSV nor a MangoHud log",
                    ))
                }
            };
        let dur: f64 = c.frametimes.iter().map(|x| *x as f64).sum();
        c.started_ms = file_mtime_ms(&path)
            .map(|m| m - dur as i64)
            .unwrap_or_else(now_ms);
        let name: String = arg(args, "name")?.unwrap_or_default();
        let id = self.with_store(|s| s.insert(&name, &c))?;
        Ok(json!({ "id": id, "summary": self.with_store(|s| s.summary(id))? }))
    }

    fn session(&self, id: i64) -> Result<Session> {
        self.with_store(|s| s.get(id))
    }

    fn export(&self, args: &Value) -> Result<Value> {
        let dir = path_arg(args, "dir")?;
        let ids: Vec<i64> = match arg::<Vec<i64>>(args, "ids")? {
            Some(v) => v,
            None => vec![need(args, "id")?],
        };
        if ids.is_empty() || ids.len() > 2 {
            return Err(Error::invalid("ids", "export one session or compare two"));
        }
        let formats: Vec<String> = need(args, "formats")?;
        let lang = Lang::parse(arg::<String>(args, "lang")?.as_deref());
        let sessions: Vec<Session> = ids
            .iter()
            .map(|&i| self.session(i))
            .collect::<Result<_>>()?;
        let refs: Vec<&Session> = sessions.iter().collect();
        let files = export::write(&dir, &refs, &formats, lang, now_ms())?;
        Ok(json!({ "files": files.iter().map(|p| p.display().to_string()).collect::<Vec<_>>() }))
    }

    pub fn run(&self, cmd: &str, args: &Value) -> Result<Value> {
        match cmd {
            "info" => Ok(json!({
                "version": env!("CARGO_PKG_VERSION"),
                "data": self.data.display().to_string(),
                "db": self.data.join(crate::store::DB_FILE).display().to_string(),
                "os": if cfg!(windows) { "windows" } else if cfg!(target_os = "macos") { "macos" } else { "linux" },
                "synthetic": self.engine.synthetic_allowed(),
                "sessions": self.with_store(|s| s.count())?,
                "definitions": {
                    "stutter_factor": stats::STUTTER_FACTOR,
                    "stutter_min_extra_ms": stats::STUTTER_MIN_EXTRA_MS,
                    "stutter_window": stats::STUTTER_WINDOW,
                    "stutter_min_history": stats::STUTTER_MIN_HISTORY,
                },
            })),
            "system" => {
                let r = self.engine.reading(Duration::from_millis(900));
                Ok(json!({ "system": self.engine.system(), "reading": r }))
            }
            "settings" => self.settings(),
            "save_settings" => self.save_settings(args),
            "sources" => self.sources(),
            "capture_start" => {
                let spec = self.spec(args)?;
                self.engine.start(&spec)?;
                Ok(self.engine.snapshot(5000.0))
            }
            "capture_stop" => {
                let saved = self.engine.stop();
                Ok(json!({ "saved": saved }))
            }
            "live" => {
                let ms: Option<f64> = arg(args, "recent_ms")?;
                Ok(self
                    .engine
                    .snapshot(ms.unwrap_or(5000.0).clamp(0.0, 10_000.0)))
            }
            "record_start" => {
                if let Some(kind) = arg::<String>(args, "source")? {
                    let live = self.engine.snapshot(0.0);
                    if live["status"] != "running" {
                        self.engine.start(
                            &self.spec(&json!({ "source": kind, "fps": args.get("fps") }))?,
                        )?;
                    }
                }
                let name: String = arg(args, "name")?.unwrap_or_default();
                self.engine
                    .record_start(&name, arg(args, "duration_s")?, arg(args, "delay_s")?)?;
                Ok(self.engine.snapshot(0.0))
            }
            "record_stop" => Ok(json!({ "saved": self.engine.record_stop()? })),
            "record_cancel" => Ok(json!({ "cancelled": self.engine.record_cancel() })),
            "sessions" => Ok(json!(self.with_store(|s| s.list())?)),
            "session" => Ok(json!(self.session(need(args, "id")?)?)),
            "update_session" => {
                let id: i64 = need(args, "id")?;
                let name: Option<String> = arg(args, "name")?;
                let notes: Option<String> = arg(args, "notes")?;
                Ok(json!(self.with_store(|s| s.update(
                    id,
                    name.as_deref(),
                    notes.as_deref()
                ))?))
            }
            "delete_session" => {
                let id: i64 = need(args, "id")?;
                self.with_store(|s| s.delete(id))?;
                Ok(Value::Null)
            }
            "games" => {
                let (runs, names) = self.with_store(|s| Ok((s.runs()?, s.game_names()?)))?;
                Ok(json!(analysis::games(&runs, &names)))
            }
            "rename_game" => {
                let key: String = need(args, "key")?;
                let name: String = need(args, "name")?;
                self.with_store(|s| s.set_game_name(&key, &name))?;
                Ok(Value::Null)
            }
            "compare" => {
                let a = self.session(need(args, "a")?)?;
                let b = self.session(need(args, "b")?)?;
                let runs = self.with_store(|s| s.runs())?;
                Ok(json!({
                    "a": a.summary, "b": b.summary, "stats_a": a.stats, "stats_b": b.stats,
                    "deltas": analysis::deltas(&a, &b),
                    "stutters_unavailable": a.stutters_unavailable.clone().or(b.stutters_unavailable.clone()),
                    "bottleneck_a": a.bottleneck, "bottleneck_b": b.bottleneck,
                    "hints": analysis::hints(&analysis::run_of(&a), &analysis::run_of(&b)),
                    "spread": analysis::pair_spread(a.summary.id, b.summary.id, &runs),
                    "curve_a": stats::percentile_curve(&a.frametimes), "curve_b": stats::percentile_curve(&b.frametimes),
                    "frametimes_a": a.frametimes, "frametimes_b": b.frametimes,
                    "telemetry_a": export::telemetry_summary(&a), "telemetry_b": export::telemetry_summary(&b),
                }))
            }
            "import_preview" => self.import_preview(&path_arg(args, "path")?),
            "import" => self.import(args),
            "export" => self.export(args),
            "access" => Ok(json!(perm::check())),
            other => Err(
                Error::new("unknown_command", format!("unknown command {other}"))
                    .with("cmd", other),
            ),
        }
    }
}
