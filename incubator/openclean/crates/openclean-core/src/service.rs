use crate::analyze::{analyze_skipping, default_locations, Analysis, Options};
use crate::clean::{
    Batch, CleanReport, Confirm, HistoryEntry, Interrupted, PurgeReport, RecoveryReport, Settings,
    Store, Usage, VerifyReport,
};
use crate::error::{Error, Result};
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::{json, Value};
use std::path::Path;
use std::sync::atomic::AtomicBool;

#[derive(Debug, Clone, Serialize)]
pub struct Status {
    pub data_dir: String,
    pub temp_dirs: Vec<String>,
    pub cache_dirs: Vec<String>,
    pub analysis: Option<Analysis>,
    pub batches: Vec<Batch>,
    pub history: Vec<HistoryEntry>,
    pub recovered: Option<RecoveryReport>,
    pub quarantine_free: Option<u64>,
    pub quarantine: Usage,
    pub settings: Settings,
    pub interrupted: Vec<Interrupted>,
}

pub fn status(dir: &Path) -> Result<Status> {
    let st = Store::open(dir)?;
    let recovered = match st.recover() {
        Ok(r) => Some(r),
        Err(Error::Busy(_)) => None,
        Err(e) => return Err(e),
    };
    let (temp_dirs, cache_dirs) = default_locations();
    let quarantine = st.usage()?;
    Ok(Status {
        interrupted: st.interrupted()?,
        recovered,
        settings: st.settings(),
        quarantine,
        quarantine_free: crate::fsx::free_space(dir).ok(),
        data_dir: dir.display().to_string(),
        temp_dirs,
        cache_dirs,
        analysis: st.analysis().ok(),
        batches: st.batches()?,
        history: st.history()?,
    })
}

pub fn run_analysis(
    dir: &Path,
    opts: &Options,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(&str, u64),
) -> Result<Analysis> {
    let st = Store::open(dir)?;
    let _lock = st.lock()?;
    let a = analyze_skipping(opts, &[dir.to_path_buf()], cancel, progress)?;
    st.save_analysis(&a)?;
    Ok(a)
}

pub fn clean(
    dir: &Path,
    analysis: &str,
    items: &[u64],
    confirm: &Confirm,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<CleanReport> {
    Store::open(dir)?.clean_with(analysis, items, confirm, cancel, progress)
}

pub fn restore(dir: &Path, batch: &str) -> Result<CleanReport> {
    Store::open(dir)?.restore(batch)
}

pub fn rollback_restore(dir: &Path, batch: &str) -> Result<CleanReport> {
    Store::open(dir)?.rollback_restore(batch)
}

pub fn purge(dir: &Path, batch: &str, even_if_changed: bool) -> Result<PurgeReport> {
    Store::open(dir)?.purge_with(batch, even_if_changed)
}

pub fn verify(dir: &Path, batch: Option<&str>) -> Result<VerifyReport> {
    Store::open(dir)?.verify(batch)
}

pub fn usage(dir: &Path) -> Result<Usage> {
    Store::open(dir)?.usage()
}

pub fn set_settings(dir: &Path, s: &Settings) -> Result<Usage> {
    Store::open(dir)?.set_settings(s)
}

fn arg<T: DeserializeOwned>(args: &Value, key: &str) -> Result<T> {
    serde_json::from_value(args.get(key).cloned().unwrap_or(Value::Null))
        .map_err(|e| Error::Invalid(format!("{key}: {e}")))
}

pub fn dispatch(
    dir: &Path,
    cmd: &str,
    args: &Value,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(Value),
) -> Result<Value> {
    Ok(match cmd {
        "get_status" => json!(status(dir)?),
        "analyze" => {
            let opts: Option<Options> = arg(args, "options")?;
            json!(run_analysis(
                dir,
                &opts.unwrap_or_default(),
                cancel,
                &mut |phase, n| progress(json!({ "phase": phase, "count": n }))
            )?)
        }
        "clean" => json!(clean(
            dir,
            &arg::<String>(args, "analysis")?,
            &arg::<Vec<u64>>(args, "items")?,
            &arg::<Option<Confirm>>(args, "confirm")?.unwrap_or_default(),
            cancel,
            &mut |done, total| {
                progress(json!({ "phase": "clean", "count": done, "total": total }))
            }
        )?),
        "restore" => json!(restore(dir, &arg::<String>(args, "batch")?)?),
        "rollback_restore" => json!(rollback_restore(dir, &arg::<String>(args, "batch")?)?),
        "purge" => json!(purge(
            dir,
            &arg::<String>(args, "batch")?,
            arg::<Option<bool>>(args, "even_if_changed")?.unwrap_or(false)
        )?),
        "verify" => json!(verify(
            dir,
            arg::<Option<String>>(args, "batch")?.as_deref()
        )?),
        "get_usage" => json!(usage(dir)?),
        "set_settings" => json!(set_settings(dir, &arg::<Settings>(args, "settings")?)?),
        other => return Err(Error::NotFound(format!("unknown command {other}"))),
    })
}
