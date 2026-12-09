use crate::crypto::KdfParams;
use crate::fsutil::MARGIN;
use crate::repo::{read_config, Repo};
use crate::report::{self, Op, Progress, Report};
use crate::snapshot::{children, Mode};
use crate::{backup, profiles, prune, restore, verify, Conflict, Decision, Env, FreeSpace};
use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Mutex, OnceLock};

pub type Result<T> = std::result::Result<T, String>;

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

type KeyCache = Mutex<HashMap<(String, String, [u8; 32]), crate::crypto::Keys>>;
static KEYS: OnceLock<KeyCache> = OnceLock::new();

fn open(args: &Value) -> Result<Repo> {
    let path: PathBuf = need(args, "repo")?;
    let pw: Option<String> = arg(args, "password")?;
    let cfg = read_config(&path).map_err(String::from)?;
    let (Some(_), Some(p)) = (&cfg.encryption, pw.as_deref().filter(|p| !p.is_empty())) else {
        return Repo::open(&path, pw.as_deref()).map_err(String::from);
    };
    let key = (
        path.display().to_string(),
        serde_json::to_string(&cfg.encryption).unwrap_or_default(),
        *blake3::hash(p.as_bytes()).as_bytes(),
    );
    let cache = KEYS.get_or_init(Default::default);
    if let Some(k) = cache.lock().unwrap().get(&key).cloned() {
        return Repo::with_keys(&path, cfg, k).map_err(String::from);
    }
    let r = Repo::open(&path, Some(p)).map_err(String::from)?;
    cache.lock().unwrap().insert(key, r.keys.clone());
    Ok(r)
}

pub fn defaults() -> Value {
    json!({
        "kdf": KdfParams::default(),
        "chunker": { "algorithm": "fastcdc-2020", "min": 256 << 10, "avg": 1 << 20, "max": 4 << 20 },
        "pack_target": 16 << 20,
        "margin": MARGIN,
        "conflicts": ["skip", "rename", "ask"],
        "default_excludes": ["*.tmp", "~$*", ".DS_Store", "Thumbs.db", "node_modules/", ".cache/"],
    })
}

pub fn finish(data: &Path, mut r: Report) -> Value {
    if let Err(e) = report::save(data, &r) {
        r.history_error = Some(e);
    }
    json!(r)
}

fn dir_size(p: &Path) -> (u64, u64) {
    let mut n = 0;
    let mut b = 0;
    let mut stack = vec![p.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            match e.metadata() {
                Ok(m) if m.is_dir() => stack.push(e.path()),
                Ok(m) => {
                    n += 1;
                    b += m.len();
                }
                Err(_) => {}
            }
        }
    }
    (n, b)
}

pub fn repo_info(path: &Path, free: &FreeSpace) -> Result<Value> {
    let c = read_config(path).map_err(String::from)?;
    let r = Repo {
        root: std::fs::canonicalize(path).map_err(|e| e.to_string())?,
        config: c.clone(),
        keys: crate::crypto::Keys::plain(),
    };
    let packs = r.all_packs().map_err(String::from)?;
    let (_, index_bytes) = dir_size(&r.root.join("index"));
    let (_, snap_bytes) = dir_size(&r.root.join("snapshots"));
    let snapshots = r.list("snapshots").map_err(String::from)?;
    let verified = r.verified();
    let locks = r.locks();
    Ok(json!({
        "path": r.root,
        "id": c.id,
        "format": c.format,
        "version": c.version,
        "created": c.created,
        "encrypted": c.encryption.is_some(),
        "encryption": c.encryption.as_ref().map(|e| json!({ "cipher": e.cipher, "kdf": e.kdf, "m_cost": e.params.m_cost, "t_cost": e.params.t_cost, "p_cost": e.params.p_cost })),
        "chunker": c.chunker,
        "hash": c.hash,
        "pack_target": c.pack_target,
        "packs": packs.len(),
        "pack_bytes": packs.iter().map(|(_, s)| s).sum::<u64>(),
        "index_files": r.list("index").map_err(String::from)?.len(),
        "index_bytes": index_bytes,
        "snapshot_bytes": snap_bytes,
        "snapshots": snapshots.len(),
        "verified": verified,
        "locks": locks,
        "tmp_files": r.tmp_files().len(),
        "free": free(&r.root).ok(),
    }))
}

pub fn check_folder(path: &Path, role: &str, free: &FreeSpace) -> Result<Value> {
    if path.as_os_str().is_empty() {
        return Err("choose a folder".into());
    }
    let exists = path.is_dir();
    if path.exists() && !exists {
        return Err(format!("{} is not a folder", path.display()));
    }
    let is_repo = path.join("config.json").is_file() && read_config(path).is_ok();
    let empty = exists
        && std::fs::read_dir(path)
            .map(|mut d| d.next().is_none())
            .unwrap_or(false);
    match role {
        "source" if !exists => {
            return Err(format!(
                "the source folder {} does not exist",
                path.display()
            ))
        }
        "source" if is_repo => {
            return Err(
                "this folder is a backup repository; choose the folder with your data".into(),
            )
        }
        "repo"
            if !exists
                && !path
                    .parent()
                    .is_some_and(|p| p.as_os_str().is_empty() || p.is_dir()) =>
        {
            return Err(format!(
                "the folder {} does not exist",
                path.parent().unwrap().display()
            ))
        }
        _ => {}
    }
    let probe = if exists {
        path.to_path_buf()
    } else {
        path.parent().map(Path::to_path_buf).unwrap_or_default()
    };
    let encrypted = is_repo
        && read_config(path)
            .map(|c| c.encryption.is_some())
            .unwrap_or(false);
    Ok(json!({
        "path": std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf()),
        "exists": exists,
        "is_repo": is_repo,
        "encrypted": encrypted,
        "empty": empty,
        "free": free(&probe).ok(),
    }))
}

pub fn snapshots(repo: &Repo) -> Result<Value> {
    let marks: HashMap<String, i64> = repo
        .verified()
        .into_iter()
        .map(|v| (v.snapshot, v.time))
        .collect();
    let protected = prune::protected(repo);
    let heads = repo.snapshot_heads().map_err(String::from)?;
    Ok(Value::Array(
        heads
            .into_iter()
            .map(|(id, h)| match h {
                Ok(h) => json!({ "id": id, "time": h.time, "finished": h.finished, "host": h.host, "source": h.source, "profile": h.profile, "parent": h.parent, "mode": h.mode, "excludes": h.excludes, "summary": h.summary, "verified": marks.get(&id), "protected": protected.as_ref() == Some(&id), "error": null }),
                Err(e) => json!({ "id": id, "error": e, "verified": null, "protected": false }),
            })
            .collect(),
    ))
}

fn find(repo: &Repo, snap: &str, q: &str, limit: usize) -> Result<Value> {
    let s = repo
        .load_snapshot(&repo.resolve_snapshot(snap).map_err(String::from)?)
        .map_err(String::from)?;
    let q = q.to_lowercase();
    let hits: Vec<Value> = s
        .entries
        .iter()
        .filter(|e| e.path.to_lowercase().contains(&q))
        .take(limit)
        .map(|e| json!({ "path": e.path, "type": e.kind, "size": e.size, "mtime_ns": e.mtime_ns, "changed": e.changed }))
        .collect();
    Ok(json!(hits))
}

pub fn dispatch(
    data: &Path,
    cmd: &str,
    args: &Value,
    cancel: &AtomicBool,
    free: &FreeSpace,
    tick: &mut dyn FnMut(&Progress),
) -> Result<Value> {
    let mut env = Env {
        cancel,
        free,
        progress: tick,
    };
    Ok(match cmd {
        "defaults" => defaults(),
        "profiles" => json!(profiles::list(data)?),
        "profile_save" => json!(profiles::save(data, need(args, "profile")?)?),
        "profile_delete" => {
            profiles::delete(data, &need::<String>(args, "id")?)?;
            json!(profiles::list(data)?)
        }
        "check_folder" => check_folder(
            &need::<PathBuf>(args, "path")?,
            &arg::<String>(args, "role")?.unwrap_or_default(),
            free,
        )?,
        "repo_init" => {
            let path: PathBuf = need(args, "repo")?;
            let pw: Option<String> = arg(args, "password")?;
            let kdf: KdfParams = arg(args, "kdf")?.unwrap_or_default();
            let r = Repo::init(&path, pw.as_deref().filter(|p| !p.is_empty()), kdf)?;
            let mut rep = Report::new(Op::Init, &r.root.display().to_string(), &r.config.id);
            rep.details = json!({ "encrypted": r.keys.encrypted() });
            rep.finish();
            report::save(data, &rep).ok();
            repo_info(&r.root, free)?
        }
        "repo_info" => repo_info(&need::<PathBuf>(args, "repo")?, free)?,
        "unlock" => {
            let r = open(args)?;
            json!({ "removed": r.remove_stale_locks(arg::<bool>(args, "all")?.unwrap_or(false)) })
        }
        "change_password" => {
            let mut r = open(args)?;
            r.change_password(
                &need::<String>(args, "password")?,
                &need::<String>(args, "new_password")?,
            )?;
            json!(true)
        }
        "snapshots" => snapshots(&open(args)?)?,
        "snapshot_ls" => {
            let r = open(args)?;
            let id = r.resolve_snapshot(&need::<String>(args, "snapshot")?)?;
            let s = r.load_snapshot(&id)?;
            json!({ "snapshot": id, "path": arg::<String>(args, "path")?.unwrap_or_default(), "children": children(&s.entries, &arg::<String>(args, "path")?.unwrap_or_default()) })
        }
        "snapshot_find" => find(
            &open(args)?,
            &need::<String>(args, "snapshot")?,
            &need::<String>(args, "query")?,
            arg::<usize>(args, "limit")?.unwrap_or(500),
        )?,
        "backup" => {
            let r = open(args)?;
            let mut o = backup::Options::new(need::<PathBuf>(args, "source")?);
            o.excludes = arg(args, "excludes")?.unwrap_or_default();
            o.mode = arg::<Mode>(args, "mode")?.unwrap_or_default();
            o.profile = arg(args, "profile")?;
            finish(data, backup::backup(&r, o, &mut env)?)
        }
        "restore_plan" => {
            let r = open(args)?;
            json!(restore::plan(&r, &restore_opts(args)?, free)?)
        }
        "restore" => {
            let r = open(args)?;
            finish(
                data,
                restore::restore(&r, restore_opts(args)?, &mut env, restore::Hooks::default())?,
            )
        }
        "verify" => {
            let r = open(args)?;
            let o = verify::Options {
                snapshots: arg(args, "snapshots")?.unwrap_or_default(),
                read_data: arg(args, "read_data")?.unwrap_or(true),
            };
            finish(data, verify::verify(&r, &o, &mut env)?)
        }
        "forget" => {
            let r = open(args)?;
            let ids: Vec<String> = arg(args, "snapshots")?.unwrap_or_default();
            let keep: Option<usize> = arg(args, "keep_last")?;
            if ids.is_empty() && keep.is_none() {
                return Err("choose snapshots to remove or a number of snapshots to keep".into());
            }
            finish(data, prune::forget(&r, &ids, keep)?)
        }
        "prune" => finish(data, prune::prune(&open(args)?, &mut env)?),
        "history" => {
            let repo_id: Option<String> = arg(args, "repo_id")?;
            let h = report::history(data)?;
            json!(h
                .into_iter()
                .filter(|e| repo_id.as_ref().is_none_or(|r| &e.repo_id == r))
                .collect::<Vec<_>>())
        }
        "report" => {
            let (r, t) = report::load(data, &need::<String>(args, "id")?)?;
            json!({ "report": r, "text": t })
        }
        other => return Err(format!("unknown command {other}")),
    })
}

fn restore_opts(args: &Value) -> Result<restore::Options> {
    Ok(restore::Options {
        snapshot: need(args, "snapshot")?,
        target: need(args, "target")?,
        paths: arg(args, "paths")?.unwrap_or_default(),
        conflict: arg::<Conflict>(args, "conflict")?.unwrap_or_default(),
        decisions: arg::<HashMap<String, Decision>>(args, "decisions")?.unwrap_or_default(),
    })
}
