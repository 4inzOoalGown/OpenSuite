use crate::run::{self, Config, Profile, Progress};
use crate::system::{self, TempSource};
use crate::tests::TestId;
use crate::{compare, export, history, pending, storage, then_now};
use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

pub type Result<T> = std::result::Result<T, String>;

pub struct Env {
    pub data: PathBuf,
    pub temp: TempSource,
}

impl Env {
    pub fn new(data: PathBuf) -> Env {
        Env {
            data,
            temp: system::system_temp(),
        }
    }
    pub fn with_temp(mut self, t: Option<f32>) -> Env {
        if let Some(c) = t {
            self.temp = system::fixed_temp(c);
        }
        self
    }
}

fn arg<T: DeserializeOwned>(args: &Value, key: &str) -> Result<Option<T>> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => serde_json::from_value(v.clone())
            .map(Some)
            .map_err(|e| format!("{key}: {e}")),
    }
}

fn need<T: DeserializeOwned>(args: &Value, key: &str) -> Result<T> {
    arg(args, key)?.ok_or_else(|| format!("{key}: missing"))
}

pub fn defaults() -> Value {
    let quick = Config::quick();
    let tests: Vec<Value> = TestId::ALL
        .iter()
        .map(|t| {
            let mut c = quick.clone();
            c.storage = Some(storage::StorageConfig {
                folder: PathBuf::from("."),
                file_mib: Config::storage_defaults(Profile::Quick).0,
                random_seconds: Config::storage_defaults(Profile::Quick).1,
                direct: true,
                fail_after_ops: None,
            });
            json!({
                "spec": run::work_spec(*t, &c),
                "id": t,
                "category": t.category(),
                "unit": t.unit(),
                "higher_is_better": t.higher_is_better(),
                "multi": t.threads(2) == 2,
                "threads": (t.threads(1) != 1).then(|| t.threads(1)),
                "in_quick": t.in_quick(),
            })
        })
        .collect();
    let sd = |p| {
        let (m, s) = Config::storage_defaults(p);
        json!({ "file_mib": m, "random_seconds": s })
    };
    json!({
        "profiles": { "quick": quick, "standard": Config::standard() },
        "storage": { "quick": sd(Profile::Quick), "standard": sd(Profile::Standard) },
        "tests": tests,
        "limits": {
            "repetitions": run::MAX_REPETITIONS,
            "file_mib": [storage::MIN_FILE_MIB, storage::MAX_FILE_MIB],
            "random_seconds": [0.1, 60.0],
            "memory_mib": [16, 4096],
            "temp_limit_c": [40.0, 110.0],
        },
        "methodology_version": crate::METHODOLOGY_VERSION,
        "app_version": crate::VERSION,
        "build": crate::build_profile(),
        "direct_method": storage::direct_method(),
        "logical_threads": std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1),
    })
}

pub fn check_folder(path: &Path, direct: bool) -> Result<Value> {
    let dir = storage::check_folder(path)?;
    let free = storage::free_space(&dir).map_err(|e| format!("cannot read free space: {e}"))?;
    let io = storage::probe(&dir, direct)?;
    Ok(json!({
        "path": dir,
        "free": free,
        "info": system::storage_info(&dir),
        "io": io,
    }))
}

pub fn run(
    env: &Env,
    args: &Value,
    cancel: &AtomicBool,
    tick: &mut dyn FnMut(&Progress),
) -> Result<Value> {
    let config: Config = need(args, "config")?;
    pending::recover(&env.data);
    let mut r = run::run_in(&config, &env.temp, cancel, tick, Some(&env.data))?;
    r.label = arg::<String>(args, "label")?
        .map(|l| l.trim().chars().take(120).collect::<String>())
        .filter(|l| !l.is_empty());
    let saved = history::save(&env.data, &r);
    let mut v = json!(r);
    if let Err(e) = saved {
        v["history_error"] = json!(e);
    }
    Ok(v)
}

pub fn export(data: &Path, args: &Value) -> Result<Value> {
    let ids: Vec<String> = need(args, "ids")?;
    if ids.is_empty() {
        return Err("choose at least one run to export".into());
    }
    let format: String = arg(args, "format")?.unwrap_or_else(|| "json".into());
    let runs = ids
        .iter()
        .map(|id| history::load(data, id))
        .collect::<Result<Vec<_>>>()?;
    let content = match format.as_str() {
        "json" => export::json(&runs),
        "csv" => export::csv(&runs),
        other => return Err(format!("unknown export format {other}")),
    };
    let path: Option<PathBuf> = arg(args, "path")?;
    if let Some(p) = &path {
        std::fs::write(p, &content).map_err(|e| format!("cannot write {}: {e}", p.display()))?;
    }
    Ok(json!({ "filename": export::filename(&runs, &format), "content": content, "path": path }))
}

fn runs(data: &Path, args: &Value, key: &str) -> Result<Vec<run::RunResult>> {
    let ids: Vec<String> = match args.get(key) {
        Some(Value::String(one)) => vec![one.clone()],
        _ => need(args, key)?,
    };
    if ids.is_empty() {
        return Err(format!("{key}: choose at least one run"));
    }
    let mut seen = std::collections::HashSet::new();
    ids.iter()
        .filter(|id| seen.insert(id.as_str()))
        .map(|id| history::load(data, id))
        .collect()
}

pub fn dispatch(
    env: &Env,
    cmd: &str,
    args: &Value,
    cancel: &AtomicBool,
    tick: &mut dyn FnMut(&Progress),
) -> Result<Value> {
    let data = env.data.as_path();
    Ok(match cmd {
        "defaults" => defaults(),
        "methodology" => json!(crate::METHODOLOGY),
        "system_info" => {
            let f: Option<PathBuf> = arg(args, "folder")?;
            let f = f.and_then(|p| storage::check_folder(&p).ok());
            json!(system::inventory(f.as_deref(), &env.temp))
        }
        "check_folder" => {
            let p: PathBuf = need(args, "path")?;
            check_folder(&p, arg(args, "direct")?.unwrap_or(true))?
        }
        "run" => run(env, args, cancel, tick)?,
        "history" => json!(history::list(data)?),
        "load_run" => json!(history::load(data, &need::<String>(args, "id")?)?),
        "delete_run" => {
            history::delete(data, &need::<String>(args, "id")?)?;
            Value::Null
        }
        "set_label" => json!(history::set_label(
            data,
            &need::<String>(args, "id")?,
            arg(args, "label")?
        )?),
        "compare" => {
            let a = runs(data, args, "base")?;
            let b = runs(data, args, "other")?;
            let (a, b): (Vec<_>, Vec<_>) = (a.iter().collect(), b.iter().collect());
            json!(compare::compare_sets(&a, &b))
        }
        "then_now" => json!(then_now::load(data, arg::<String>(args, "id")?.as_deref())?),
        "set_reference" => {
            let id: String = need(args, "id")?;
            then_now::set_reference(data, &id, arg(args, "on")?.unwrap_or(true))?;
            Value::Null
        }
        "export" => export(data, args)?,
        other => return Err(format!("unknown command {other}")),
    })
}
