use crate::error::{Error, Result};
use crate::index::{Index, Root, ScanProgress, ScanReport, Stats};
use crate::query::{Query, Results, Saved};
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::{json, Value};
use std::path::Path;
use std::sync::atomic::AtomicBool;

#[derive(Debug, Clone, Serialize)]
pub struct Status {
    pub data_dir: String,
    pub roots: Vec<Root>,
    pub excludes: Vec<String>,
    pub stats: Stats,
    pub saved: Vec<Saved>,
    pub recent: Vec<String>,
}

pub fn status(dir: &Path) -> Result<Status> {
    let ix = Index::open(dir)?;
    Ok(Status {
        data_dir: dir.display().to_string(),
        roots: ix.roots()?,
        excludes: ix.excludes()?,
        stats: ix.stats()?,
        saved: ix.saved()?,
        recent: ix.recent()?,
    })
}

pub fn add_root(dir: &Path, path: &str) -> Result<Status> {
    Index::open(dir)?.add_root(Path::new(path))?;
    status(dir)
}

pub fn remove_root(dir: &Path, id: i64) -> Result<Status> {
    Index::open(dir)?.remove_root(id)?;
    status(dir)
}

pub fn add_exclude(dir: &Path, pattern: &str) -> Result<Status> {
    Index::open(dir)?.add_exclude(pattern)?;
    status(dir)
}

pub fn remove_exclude(dir: &Path, pattern: &str) -> Result<Status> {
    Index::open(dir)?.remove_exclude(pattern)?;
    status(dir)
}

pub fn index(
    dir: &Path,
    root: Option<i64>,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(&ScanProgress),
) -> Result<Vec<ScanReport>> {
    let mut ix = Index::open(dir)?;
    let roots: Vec<Root> = ix
        .roots()?
        .into_iter()
        .filter(|r| root.is_none_or(|id| r.id == id))
        .collect();
    if roots.is_empty() {
        return Err(Error::NotFound(match root {
            Some(id) => format!("root {id}"),
            None => "no folder to index; add one first".into(),
        }));
    }
    let mut out = Vec::new();
    for r in &roots {
        let rep = ix.scan(r, cancel, progress)?;
        let stop = rep.cancelled;
        out.push(rep);
        if stop {
            break;
        }
    }
    Ok(out)
}

pub fn search(
    dir: &Path,
    q: &Query,
    remember: bool,
    on_open: &mut dyn FnMut(&Index),
) -> Result<Results> {
    let ix = Index::open(dir)?;
    on_open(&ix);
    let r = ix.search(q)?;
    if remember {
        ix.remember(&q.text)?;
    }
    Ok(r)
}

pub fn indexed_path(dir: &Path, path: &str) -> Result<String> {
    if Index::open(dir)?.contains(path)? {
        Ok(path.to_string())
    } else {
        Err(Error::NotFound(format!("{path} is not in the index")))
    }
}

pub fn save_search(dir: &Path, name: &str, q: &Query) -> Result<Status> {
    Index::open(dir)?.save_search(name, q)?;
    status(dir)
}

pub fn delete_saved(dir: &Path, name: &str) -> Result<Status> {
    Index::open(dir)?.delete_saved(name)?;
    status(dir)
}

pub fn clear_recent(dir: &Path) -> Result<Status> {
    Index::open(dir)?.clear_recent()?;
    status(dir)
}

fn arg<T: DeserializeOwned>(args: &Value, name: &str) -> Result<T> {
    serde_json::from_value(args.get(name).cloned().unwrap_or(Value::Null))
        .map_err(|e| Error::Invalid(format!("argument {name}: {e}")))
}

pub fn dispatch(
    dir: &Path,
    cmd: &str,
    args: &Value,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(&ScanProgress),
) -> Result<Value> {
    Ok(match cmd {
        "get_status" => json!(status(dir)?),
        "add_root" => json!(add_root(dir, &arg::<String>(args, "path")?)?),
        "remove_root" => json!(remove_root(dir, arg(args, "id")?)?),
        "add_exclude" => json!(add_exclude(dir, &arg::<String>(args, "pattern")?)?),
        "remove_exclude" => json!(remove_exclude(dir, &arg::<String>(args, "pattern")?)?),
        "index" => json!(index(dir, arg(args, "root")?, cancel, progress)?),
        "search" => {
            let remember: Option<bool> = arg(args, "remember")?;
            json!(search(
                dir,
                &arg(args, "query")?,
                remember.unwrap_or(false),
                &mut |_| {}
            )?)
        }
        "save_search" => json!(save_search(
            dir,
            &arg::<String>(args, "name")?,
            &arg(args, "query")?
        )?),
        "delete_saved" => json!(delete_saved(dir, &arg::<String>(args, "name")?)?),
        "clear_recent" => json!(clear_recent(dir)?),
        other => return Err(Error::NotFound(format!("unknown command {other}"))),
    })
}
