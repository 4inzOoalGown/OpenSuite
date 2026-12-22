use crate::db::{self, Query, Settings};
use crate::meta::{self, mesh};
use crate::moves;
use crate::scan::{self, Ctl, Progress};
use crate::similar::{self, Subject};
use crate::thumbs::{self, Cache};
use crate::{hash_file, now_ms, plain_canonical, Error, Result};
use base64::Engine;
use rusqlite::{params, Connection};
use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, MutexGuard};

pub const PREVIEW_LIMIT: u64 = 32 * 1024 * 1024;
pub const MODEL_PREVIEW_LIMIT: u64 = 64 * 1024 * 1024;
const GROUP_LIMIT: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wait {
    Background,
    Foreground,
}

#[derive(Clone)]
pub struct Host {
    pub data: PathBuf,
    pub wait: Wait,
    pub threads: usize,
    conn: Arc<Mutex<Option<Connection>>>,
    ctl: Arc<Ctl>,
    worker: Arc<Mutex<Option<std::thread::JoinHandle<()>>>>,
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

fn to<T: serde::Serialize>(v: &T) -> Value {
    serde_json::to_value(v).unwrap_or(Value::Null)
}

fn b64(b: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(b)
}

fn data_url(mime: &str, b: &[u8]) -> String {
    format!("data:{mime};base64,{}", b64(b))
}

fn clean_text(field: &str, v: &str, max: usize, multiline: bool) -> Result<String> {
    let v = v.trim();
    if v.chars().count() > max {
        return Err(Error::new(
            "too_long",
            format!("{field} is longer than {max} characters"),
        )
        .with("field", field)
        .with("max", max as u64));
    }
    if v.chars()
        .any(|c| c.is_control() && !(multiline && (c == '\n' || c == '\t')))
    {
        return Err(Error::new(
            "control_chars",
            format!("{field} contains control characters"),
        )
        .with("field", field));
    }
    Ok(v.to_string())
}

impl Host {
    pub fn new(data: PathBuf, wait: Wait) -> Host {
        let threads = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(2)
            .clamp(1, 4);
        Host {
            data,
            wait,
            threads,
            conn: Arc::new(Mutex::new(None)),
            ctl: Arc::new(Ctl::default()),
            worker: Arc::new(Mutex::new(None)),
        }
    }

    pub fn db_path(&self) -> PathBuf {
        self.data.join("openasset.db")
    }

    fn db(&self) -> Result<MutexGuard<'_, Option<Connection>>> {
        let mut g = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        if g.is_none() {
            *g = Some(db::open(&self.db_path())?);
        }
        Ok(g)
    }

    fn with<T>(&self, f: impl FnOnce(&mut Connection) -> Result<T>) -> Result<T> {
        let mut g = self.db()?;
        let c = g
            .as_mut()
            .ok_or_else(|| Error::new("db", "no connection"))?;
        f(c)
    }

    fn cache(&self, s: &Settings) -> Cache {
        Cache {
            dir: self.data.join("thumbs"),
            limit: s.cache_mb.saturating_mul(1024 * 1024),
            log_dir: self.data.clone(),
        }
    }

    pub fn progress(&self) -> Progress {
        self.ctl.progress()
    }

    pub fn wait_idle(&self) {
        let h = self.worker.lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Some(h) = h {
            let _ = h.join();
        }
    }

    pub fn dispatch(&self, cmd: &str, args: &Value) -> std::result::Result<Value, String> {
        self.run(cmd, args).map_err(|e| e.to_json())
    }

    pub fn run(&self, cmd: &str, args: &Value) -> Result<Value> {
        match cmd {
            "info" => {
                let fts = self.with(|c| {
                    Ok(c.query_row("SELECT sqlite_compileoption_used('ENABLE_FTS5')", [], |r| r.get::<_, i64>(0))? == 1)
                })?;
                Ok(json!({
                    "version": env!("CARGO_PKG_VERSION"),
                    "data": self.data.display().to_string(),
                    "db": self.db_path().display().to_string(),
                    "thumbs": self.data.join("thumbs").display().to_string(),
                    "log": self.data.join("openasset.log").display().to_string(),
                    "os": std::env::consts::OS,
                    "fts5": fts,
                    "threads": self.threads,
                }))
            }
            "libraries" => self.with(|c| Ok(to(&db::libraries(c)?))),
            "summary" => self.with(|c| {
                let q = |sql: &str| -> Result<i64> { Ok(c.query_row(sql, [], |r| r.get(0))?) };
                Ok(json!({
                    "assets": q("SELECT COUNT(*) FROM assets WHERE status != 'missing'")?,
                    "bytes": q("SELECT COALESCE(SUM(size), 0) FROM assets WHERE status != 'missing'")?,
                    "missing": q("SELECT COUNT(*) FROM assets WHERE status = 'missing'")?,
                    "problems": q("SELECT COUNT(*) FROM assets WHERE status IN ('error', 'unreadable')")?,
                    "issues": q("SELECT COUNT(*) FROM issues")?,
                    "images": q("SELECT COUNT(*) FROM assets WHERE status != 'missing' AND kind = 'image'")?,
                    "audio": q("SELECT COUNT(*) FROM assets WHERE status != 'missing' AND kind = 'audio'")?,
                    "models": q("SELECT COUNT(*) FROM assets WHERE status != 'missing' AND kind = 'model'")?,
                    "textures": q("SELECT COUNT(*) FROM assets WHERE status != 'missing' AND kind = 'image' AND COALESCE(texture_override, auto_texture) = 1")?,
                    "moved": moves::open_count(c)?,
                    "duplicate_groups": q("SELECT COUNT(*) FROM (SELECT hash FROM assets WHERE hash IS NOT NULL AND status != 'missing' GROUP BY hash HAVING COUNT(*) > 1)")?,
                    "duplicate_files": q("SELECT COALESCE(SUM(n), 0) FROM (SELECT COUNT(*) AS n FROM assets WHERE hash IS NOT NULL AND status != 'missing' GROUP BY hash HAVING COUNT(*) > 1)")?,
                }))
            }),
            "add_library" => {
                let p: String = need(args, "path")?;
                self.add_library(p.trim())
            }
            "remove_library" => {
                let id: i64 = need(args, "id")?;
                self.ensure_idle()?;
                self.with(|c| {
                    if c.execute("DELETE FROM libraries WHERE id=?1", [id])? == 0 {
                        return Err(Error::not_found("library", id));
                    }
                    c.execute("DELETE FROM asset_fts WHERE rowid NOT IN (SELECT id FROM assets)", [])?;
                    similar::drop_unused(c)?;
                    Ok(Value::Null)
                })
            }
            "scan_start" => {
                let lib: Option<i64> = arg(args, "library_id")?;
                self.scan_start(lib)
            }
            "scan_status" => self.scan_status(),
            "scan_cancel" => {
                self.ctl.cancel.store(true, Ordering::Relaxed);
                self.scan_status()
            }
            "search" => {
                let q: Query = arg(args, "query")?.unwrap_or_default();
                self.with(|c| Ok(to(&db::search(c, &q)?)))
            }
            "asset" => {
                let id: i64 = need(args, "id")?;
                self.with(|c| {
                    let a = db::asset(c, id)?;
                    let (meta, licence, source_url, attribution) = db::asset_meta(c, id)?;
                    let dups: Vec<db::Asset> = match &a.hash {
                        Some(h) if a.status != "missing" => db::by_hash(c, h)?.into_iter().filter(|d| d.id != id).collect(),
                        _ => Vec::new(),
                    };
                    let thumb_error: Option<String> = match &a.hash {
                        Some(h) => c
                            .query_row("SELECT error FROM thumbs WHERE key=?1", [format!("{h}-v1")], |r| r.get(0))
                            .unwrap_or(None),
                        None => None,
                    };
                    Ok(json!({
                        "asset": a,
                        "meta": meta,
                        "licence": licence,
                        "source_url": source_url,
                        "attribution": attribution,
                        "collections": db::asset_groups(c, "collection", id)?,
                        "projects": db::asset_groups(c, "project", id)?,
                        "duplicates": dups,
                        "thumb_error": thumb_error,
                        "colors": match &a.hash {
                            Some(h) => similar::colors(c, h)?,
                            None => Vec::new(),
                        },
                    }))
                })
            }
            "thumbs" => {
                let ids: Vec<i64> = need(args, "ids")?;
                if ids.len() > 200 {
                    return Err(Error::invalid("ids", "at most 200 thumbnails per call"));
                }
                self.with(|c| {
                    let s = db::settings(c)?;
                    let cache = self.cache(&s);
                    let mut out = serde_json::Map::new();
                    for id in ids {
                        let a = match db::asset(c, id) {
                            Ok(a) => a,
                            Err(_) => continue,
                        };
                        let t = cache.get(c, &a)?;
                        out.insert(
                            id.to_string(),
                            json!({ "data": data_url("image/png", &t.png), "error": t.error, "cached": t.cached }),
                        );
                    }
                    Ok(Value::Object(out))
                })
            }
            "preview" => {
                let id: i64 = need(args, "id")?;
                let a = self.with(|c| db::asset(c, id))?;
                self.preview(&a)
            }
            "set_tags" => {
                let ids: Vec<i64> = need(args, "ids")?;
                let add: Vec<String> = arg(args, "add")?.unwrap_or_default();
                let remove: Vec<String> = arg(args, "remove")?.unwrap_or_default();
                self.with(|c| {
                    db::set_tags(c, &ids, &add, &remove)?;
                    Ok(Value::Null)
                })
            }
            "set_rating" => {
                let ids: Vec<i64> = need(args, "ids")?;
                let r: i64 = need(args, "rating")?;
                if !(0..=5).contains(&r) {
                    return Err(Error::invalid("rating", "rating must be 0 to 5").with("min", 0).with("max", 5));
                }
                self.with(|c| {
                    let tx = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
                    for id in &ids {
                        if tx.execute("UPDATE assets SET rating=?2 WHERE id=?1", params![id, r])? == 0 {
                            return Err(Error::not_found("asset", id));
                        }
                    }
                    tx.commit()?;
                    Ok(Value::Null)
                })
            }
            "set_licence" => {
                let id: i64 = need(args, "id")?;
                let licence = clean_text("licence", &arg::<String>(args, "licence")?.unwrap_or_default(), 200, false)?;
                let url = clean_text("source_url", &arg::<String>(args, "source_url")?.unwrap_or_default(), 2000, false)?;
                let attribution = clean_text("attribution", &arg::<String>(args, "attribution")?.unwrap_or_default(), 4000, true)?;
                if !url.is_empty() && !(url.starts_with("https://") || url.starts_with("http://")) {
                    return Err(Error::new("bad_url", "source URL must start with http:// or https://").with("field", "source_url"));
                }
                self.with(|c| {
                    if c.execute(
                        "UPDATE assets SET licence=?2, source_url=?3, attribution=?4 WHERE id=?1",
                        params![id, licence, url, attribution],
                    )? == 0
                    {
                        return Err(Error::not_found("asset", id));
                    }
                    Ok(Value::Null)
                })
            }
            "set_texture" => {
                let ids: Vec<i64> = need(args, "ids")?;
                let v: Option<bool> = arg(args, "value")?;
                self.with(|c| {
                    let tx = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
                    for id in &ids {
                        tx.execute(
                            "UPDATE assets SET texture_override=?2 WHERE id=?1 AND kind='image'",
                            params![id, v.map(i64::from)],
                        )?;
                    }
                    tx.commit()?;
                    Ok(Value::Null)
                })
            }
            "tags" => self.with(|c| {
                Ok(Value::Array(
                    db::all_tags(c)?
                        .into_iter()
                        .map(|(name, count)| json!({ "name": name, "count": count }))
                        .collect(),
                ))
            }),
            "groups" => {
                let kind: String = need(args, "kind")?;
                self.with(|c| Ok(to(&db::groups(c, &kind)?)))
            }
            "create_group" => {
                let kind: String = need(args, "kind")?;
                let name: String = need(args, "name")?;
                let ids: Vec<i64> = arg(args, "ids")?.unwrap_or_default();
                self.with(|c| {
                    let id = db::create_group(c, &kind, &name)?;
                    if !ids.is_empty() {
                        db::link(c, &kind, id, &ids, true)?;
                    }
                    Ok(json!({ "id": id }))
                })
            }
            "rename_group" => {
                let kind: String = need(args, "kind")?;
                let id: i64 = need(args, "id")?;
                let name: String = need(args, "name")?;
                self.with(|c| db::rename_group(c, &kind, id, &name).map(|_| Value::Null))
            }
            "delete_group" => {
                let kind: String = need(args, "kind")?;
                let id: i64 = need(args, "id")?;
                self.with(|c| db::delete_group(c, &kind, id).map(|_| Value::Null))
            }
            "link" => {
                let kind: String = need(args, "kind")?;
                let id: i64 = need(args, "id")?;
                let ids: Vec<i64> = need(args, "ids")?;
                let add: bool = arg(args, "add")?.unwrap_or(true);
                self.with(|c| Ok(json!({ "changed": db::link(c, &kind, id, &ids, add)? })))
            }
            "duplicates" => self.with(|c| Ok(to(&db::duplicate_groups(c)?))),
            "duplicate_group" => {
                let hash: String = need(args, "hash")?;
                self.with(|c| Ok(to(&db::by_hash(c, &hash)?)))
            }
            "verify_duplicates" => {
                let hash: String = need(args, "hash")?;
                let list = self.with(|c| db::by_hash(c, &hash))?;
                let out: Vec<Value> = list
                    .iter()
                    .map(|a| match hash_file(Path::new(&a.path)) {
                        Ok(h) => json!({ "id": a.id, "path": a.path, "hash": h, "same": h == hash }),
                        Err(e) => json!({ "id": a.id, "path": a.path, "hash": Value::Null, "same": false, "error": e.to_string() }),
                    })
                    .collect();
                let all = !out.is_empty() && out.iter().all(|v| v["same"] == json!(true));
                Ok(json!({ "hash": hash, "files": out, "verified": all, "at": now_ms() }))
            }
            "moved" => self.with(|c| Ok(to(&moves::overview(c)?))),
            "same_file" => {
                let missing: i64 = need(args, "missing")?;
                let present: i64 = need(args, "present")?;
                self.ensure_idle()?;
                self.with(|c| moves::join_by_hand(c, missing, present).map(|_| Value::Null))
            }
            "similar_groups" => {
                let level = similar::level(&arg::<String>(args, "level")?.unwrap_or_else(|| "normal".into()))?;
                let limit = arg::<usize>(args, "limit")?.unwrap_or(100).clamp(1, 1000);
                let mut items = self.with(|c| similar::load(c))?;
                let groups = similar::groups(&mut items, &level);
                self.with(|c| {
                    let mut out = Vec::new();
                    for g in groups.iter().take(limit) {
                        let ids: Vec<i64> = g.iter().take(GROUP_LIMIT).map(|i| items[*i].id).collect();
                        out.push(json!({ "count": g.len(), "items": db::assets(c, &ids)? }));
                    }
                    Ok(json!({ "total": groups.len(), "groups": out }))
                })
            }
            "similar_to" => {
                let id: i64 = need(args, "id")?;
                let level = similar::level(&arg::<String>(args, "level")?.unwrap_or_else(|| "normal".into()))?;
                let (asset, subject) = self.with(|c| {
                    let a = db::asset(c, id)?;
                    let s = similar::subject(c, a.hash.as_deref())?;
                    Ok((a, s))
                })?;
                let (state, error) = match subject {
                    Subject::Ready => ("ok", None),
                    Subject::Plain => ("plain", None),
                    Subject::Pending => ("pending", None),
                    Subject::Failed(e) => ("failed", Some(e)),
                };
                let mut ids = Vec::new();
                if state == "ok" {
                    let hash = asset.hash.clone().unwrap_or_default();
                    let (items, own) = self.with(|c| Ok((similar::load(c)?, similar::item(c, &hash)?)))?;
                    if let Some(own) = own {
                        ids = similar::like(&items, &own, &level);
                    }
                }
                self.with(|c| {
                    let items = db::assets(c, &ids[..ids.len().min(GROUP_LIMIT)])?;
                    Ok(json!({ "asset": asset, "state": state, "error": error, "total": ids.len(), "items": items }))
                })
            }
            "folders" => {
                let id: i64 = need(args, "library_id")?;
                self.with(|c| Ok(to(&db::folders(c, id)?)))
            }
            "issues" => {
                let id: Option<i64> = arg(args, "library_id")?;
                self.with(|c| Ok(to(&db::issues(c, id)?)))
            }
            "remove_missing" => {
                let ids: Option<Vec<i64>> = arg(args, "ids")?;
                self.with(|c| {
                    let tx = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
                    let n = match &ids {
                        Some(ids) => {
                            let mut n = 0;
                            for id in ids {
                                n += tx.execute("DELETE FROM assets WHERE id=?1 AND status='missing'", [id])?;
                            }
                            n
                        }
                        None => tx.execute("DELETE FROM assets WHERE status='missing'", [])?,
                    };
                    tx.execute("DELETE FROM asset_fts WHERE rowid NOT IN (SELECT id FROM assets)", [])?;
                    similar::drop_unused(&tx)?;
                    tx.commit()?;
                    Ok(json!({ "removed": n }))
                })
            }
            "settings" => self.with(|c| Ok(to(&db::settings(c)?))),
            "save_settings" => {
                let s: Settings = need(args, "settings")?;
                if !(16..=100_000).contains(&s.cache_mb) {
                    return Err(Error::invalid("cache_mb", "cache size must be 16 to 100000 MB").with("min", 16).with("max", 100_000));
                }
                let clean = |v: &[String], f: &str| -> Result<Vec<String>> {
                    let mut out = Vec::new();
                    for x in v {
                        let x = clean_text(f, x, 64, false)?.to_lowercase();
                        if !x.is_empty() && !out.contains(&x) {
                            out.push(x);
                        }
                    }
                    Ok(out)
                };
                let s = Settings {
                    cache_mb: s.cache_mb,
                    texture_folders: clean(&s.texture_folders, "texture_folders")?,
                    texture_suffixes: clean(&s.texture_suffixes, "texture_suffixes")?,
                };
                self.with(|c| {
                    db::save_settings(c, &s)?;
                    let rows: Vec<(i64, String)> = {
                        let mut st = c.prepare("SELECT id, rel FROM assets WHERE kind='image'")?;
                        let r = st
                            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
                            .collect::<std::result::Result<_, _>>()?;
                        r
                    };
                    let tx = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
                    for (id, rel) in rows {
                        let t = meta::texture_rule(&rel, &s.texture_folders, &s.texture_suffixes);
                        tx.execute("UPDATE assets SET auto_texture=?2 WHERE id=?1", params![id, t])?;
                    }
                    tx.commit()?;
                    self.cache(&s).evict(c, None)?;
                    Ok(to(&s))
                })
            }
            "cache_stats" => self.with(|c| {
                let s = db::settings(c)?;
                Ok(to(&self.cache(&s).stats(c)?))
            }),
            "clear_cache" => self.with(|c| {
                let s = db::settings(c)?;
                self.cache(&s).clear(c)?;
                Ok(Value::Null)
            }),
            "log" => {
                let text = std::fs::read_to_string(self.data.join("openasset.log")).unwrap_or_default();
                let lines: Vec<&str> = text.lines().collect();
                Ok(json!(lines[lines.len().saturating_sub(200)..]))
            }
            _ => Err(Error::new("unknown_command", format!("unknown command {cmd}")).with("cmd", cmd)),
        }
    }

    fn ensure_idle(&self) -> Result<()> {
        if self.ctl.progress().running {
            return Err(Error::new("scan_running", "indexing is running"));
        }
        Ok(())
    }

    fn add_library(&self, p: &str) -> Result<Value> {
        if p.is_empty() {
            return Err(Error::required("path"));
        }
        let path = PathBuf::from(p);
        if !path.is_absolute() {
            return Err(
                Error::new("not_absolute", format!("{p} is not an absolute path")).with("path", p),
            );
        }
        if !path.is_dir() {
            return Err(Error::new("not_a_folder", format!("{p} is not a folder")).with("path", p));
        }
        let canon = plain_canonical(&path).map_err(|e| Error::io(&path, &e))?;
        let data = plain_canonical(&self.data).unwrap_or(self.data.clone());
        if canon.starts_with(&data) {
            return Err(
                Error::new("overlap", "folder is inside the OpenAsset data folder").with("path", p),
            );
        }
        self.with(|c| {
            for l in db::libraries(c)? {
                let lp = PathBuf::from(&l.path);
                if lp == canon {
                    return Err(Error::new(
                        "already_added",
                        format!("{} is already a library", l.path),
                    )
                    .with("path", l.path));
                }
                if canon.starts_with(&lp) || lp.starts_with(&canon) {
                    return Err(Error::new(
                        "overlap",
                        format!("{} overlaps library {}", canon.display(), l.path),
                    )
                    .with("path", l.path));
                }
            }
            c.execute(
                "INSERT INTO libraries(path, added_at) VALUES(?1, ?2)",
                params![canon.display().to_string(), now_ms()],
            )?;
            Ok(json!({ "id": c.last_insert_rowid(), "path": canon.display().to_string() }))
        })
    }

    fn scan_status(&self) -> Result<Value> {
        let p = self.ctl.progress();
        let last = self.with(|c| db::last_scans(c, 10))?;
        Ok(json!({ "progress": p, "last": last }))
    }

    fn scan_start(&self, lib: Option<i64>) -> Result<Value> {
        let libs: Vec<i64> = self.with(|c| {
            let all = db::libraries(c)?;
            match lib {
                Some(id) => {
                    if !all.iter().any(|l| l.id == id) {
                        return Err(Error::not_found("library", id));
                    }
                    Ok(vec![id])
                }
                None => Ok(all.iter().map(|l| l.id).collect()),
            }
        })?;
        {
            let mut p = self.ctl.progress.lock().unwrap_or_else(|e| e.into_inner());
            if p.running {
                return Err(Error::new("scan_running", "indexing is already running"));
            }
            *p = Progress {
                running: true,
                state: "listing".into(),
                libraries_total: libs.len(),
                started: now_ms(),
                ..Default::default()
            };
        }
        self.ctl.cancel.store(false, Ordering::Relaxed);
        self.wait_idle();
        let ctl = self.ctl.clone();
        let db_path = self.db_path();
        let exclude = vec![
            self.data.clone(),
            plain_canonical(&self.data).unwrap_or(self.data.clone()),
        ];
        let threads = self.threads;
        let job = move || {
            let mut state = "done".to_string();
            let mut message = None;
            let mut sum = Progress::default();
            let prepared =
                db::open(&db_path).and_then(|c| Ok((db::next_run(&c)?, moves::missing_ids(&c)?)));
            let (libs, run, before) = match prepared {
                Ok((run, before)) => (libs, run, before),
                Err(e) => {
                    state = "failed".into();
                    message = Some(e.message);
                    Default::default()
                }
            };
            for (i, id) in libs.iter().enumerate() {
                if ctl.cancel.load(Ordering::Relaxed) {
                    state = "cancelled".into();
                    break;
                }
                match scan::scan_library(&db_path, *id, run, &ctl, &exclude, threads) {
                    Ok(s) if s.state == "cancelled" => {
                        state = "cancelled".into();
                        break;
                    }
                    Ok(s) if s.state == "failed" => state = "failed".into(),
                    Ok(_) => {}
                    Err(e) => {
                        state = "failed".into();
                        message = Some(e.message);
                    }
                }
                let mut p = ctl.progress.lock().unwrap_or_else(|e| e.into_inner());
                p.libraries_done = i + 1;
                sum.add(&p);
            }
            if state != "cancelled" && message.is_none() {
                let joined = db::open(&db_path).and_then(|mut c| {
                    let j = moves::join_clear(&mut c, &before, run)?;
                    similar::drop_unused(&c)?;
                    Ok(j)
                });
                match joined {
                    Ok(j) => {
                        sum.moved = j.moved;
                        sum.new = sum.new.saturating_sub(j.was_new);
                        sum.missing = sum.missing.saturating_sub(j.was_missing);
                    }
                    Err(e) => {
                        state = "failed".into();
                        message = Some(e.message);
                    }
                }
            }
            let mut p = ctl.progress.lock().unwrap_or_else(|e| e.into_inner());
            if state != "cancelled" {
                p.take_totals(&sum);
            }
            p.running = false;
            p.state = state;
            p.message = message;
            p.current.clear();
            p.finished = Some(now_ms());
        };
        match self.wait {
            Wait::Foreground => job(),
            Wait::Background => {
                let h = std::thread::Builder::new()
                    .name("openasset-indexer".into())
                    .spawn(job)
                    .map_err(|e| Error::new("other", e.to_string()))?;
                *self.worker.lock().unwrap_or_else(|e| e.into_inner()) = Some(h);
            }
        }
        self.scan_status()
    }

    fn preview(&self, a: &db::Asset) -> Result<Value> {
        let path = Path::new(&a.path);
        if a.status == "missing" {
            return Err(Error::new("missing", "the file is missing").with("path", a.path.clone()));
        }
        let size = std::fs::metadata(path)
            .map_err(|e| Error::io(path, &e))?
            .len();
        let too_large = |limit: u64| {
            Error::new(
                "preview_too_large",
                format!("file is larger than {} MiB", limit >> 20),
            )
            .with("max", limit >> 20)
        };
        let read = || std::fs::read(path).map_err(|e| Error::io(path, &e));
        match a.kind.as_str() {
            "image" => {
                if matches!(a.format.as_str(), "png" | "jpeg" | "webp") && size <= PREVIEW_LIMIT {
                    let mime = format!("image/{}", a.format);
                    return Ok(
                        json!({ "kind": "image", "mime": mime, "data": data_url(&mime, &read()?), "converted": false }),
                    );
                }
                let png = thumbs::preview_png(path, 40_000_000)
                    .map_err(|e| Error::new("preview_failed", e.clone()).with("detail", e))?;
                Ok(
                    json!({ "kind": "image", "mime": "image/png", "data": data_url("image/png", &png), "converted": true }),
                )
            }
            "audio" => {
                if size > PREVIEW_LIMIT {
                    return Err(too_large(PREVIEW_LIMIT));
                }
                let mime = match a.format.as_str() {
                    "wav" => "audio/wav",
                    "mp3" => "audio/mpeg",
                    _ => "audio/flac",
                };
                Ok(json!({ "kind": "audio", "mime": mime, "data": data_url(mime, &read()?) }))
            }
            "model" => {
                if size > MODEL_PREVIEW_LIMIT {
                    return Err(too_large(MODEL_PREVIEW_LIMIT));
                }
                let bytes = read()?;
                let bytes = if a.format == "gltf" {
                    mesh::inline_gltf(path, &bytes)
                        .map_err(|e| Error::new("preview_failed", e.clone()).with("detail", e))?
                } else {
                    bytes
                };
                Ok(json!({ "kind": "model", "format": a.format, "base64": b64(&bytes) }))
            }
            k => Err(Error::new("preview_failed", format!("no preview for {k}"))),
        }
    }
}
