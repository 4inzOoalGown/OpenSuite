use crate::config::{self, Device, Folder, Guard, Share, Versioning};
use crate::identity;
use crate::index::{self, Entry, Index};
use crate::node::{self, Node};
use crate::select::{self, Selection};
use crate::stats;
use crate::sync::{self, conflict_original, CONFLICT_MARK};
use crate::{now_ms, versions, Error, Result};
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Service,
    OneShot,
}

#[derive(Clone)]
pub struct Host {
    pub node: Arc<Node>,
    pub mode: Mode,
    cache: Arc<Mutex<HashMap<String, Cached>>>,
}

type Cached = (i64, u64, Counts);

#[derive(Debug, Clone, Copy, Default, Serialize)]
pub struct Counts {
    pub files: u64,
    pub bytes: u64,
    pub deleted: u64,
    pub conflicts: u64,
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

fn text(args: &Value, key: &str) -> Result<String> {
    let s: String = need(args, key)?;
    let s = s.trim().to_string();
    if s.is_empty() {
        return Err(Error::required(key));
    }
    Ok(s)
}

fn to_value<T: Serialize>(v: T) -> Result<Value> {
    serde_json::to_value(v).map_err(|e| Error::new("internal", e.to_string()))
}

fn check_address(a: &str) -> Result<String> {
    let a = a.trim();
    if a.is_empty() {
        return Ok(String::new());
    }
    let ok = a.parse::<SocketAddr>().is_ok()
        || a.rsplit_once(':').is_some_and(|(h, p)| {
            !h.is_empty()
                && p.parse::<u16>().is_ok_and(|p| p > 0)
                && h.chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
        });
    if !ok {
        return Err(
            Error::new("bad_address", format!("not an address with port: {a}"))
                .with("field", "address")
                .with("address", a.to_string()),
        );
    }
    Ok(a.to_string())
}

fn check_folder_path(p: &str, create: bool) -> Result<PathBuf> {
    let path = PathBuf::from(p.trim());
    if !path.is_absolute() {
        return Err(
            Error::new("not_absolute", format!("not an absolute path: {p}"))
                .with("path", p.to_string()),
        );
    }
    if create && !path.exists() {
        std::fs::create_dir_all(&path).map_err(|e| Error::io(&path, &e))?;
    }
    if !path.is_dir() {
        return Err(
            Error::new("not_a_folder", format!("not a folder: {p}")).with("path", p.to_string())
        );
    }
    Ok(path)
}

fn file_row(e: &Entry) -> Value {
    json!({
        "path": e.path, "size": e.size, "mtime": e.mtime / 1_000_000, "hash": e.hash, "by": identity::short(&e.by),
        "deleted": e.deleted, "version": e.version.iter().map(|(k, v)| format!("{}:{v}", identity::short(k))).collect::<Vec<_>>().join(" "),
        "blocks": e.blocks.len(), "conflict": conflict_original(&e.path).is_some(),
    })
}

impl Host {
    pub fn open(data: &Path, mode: Mode) -> Result<Host> {
        Ok(Host {
            node: Node::open(data)?,
            mode,
            cache: Arc::new(Mutex::new(HashMap::new())),
        })
    }

    pub fn start(&self, listen: Option<SocketAddr>) -> Result<SocketAddr> {
        let cfg = self.node.store.load()?;
        let addr = match listen {
            Some(a) => a,
            None => cfg.listen.parse().map_err(|_| {
                Error::new(
                    "bad_address",
                    format!("listen address {} is invalid", cfg.listen),
                )
            })?,
        };
        let a = self.node.listen(addr)?;
        self.node.start_background();
        Ok(a)
    }

    pub fn listen(&self, addr: SocketAddr) -> Result<SocketAddr> {
        self.node.listen(addr)
    }

    pub fn dispatch(&self, cmd: &str, args: &Value) -> std::result::Result<Value, String> {
        self.run(cmd, args).map_err(|e| e.to_json())
    }

    pub fn run(&self, cmd: &str, args: &Value) -> Result<Value> {
        let store = &self.node.store;
        match cmd {
            "info" => Ok(self.info()),
            "overview" => self.overview(),
            "settings_save" => {
                let name: Option<String> = arg(args, "device_name")?;
                let listen: Option<String> = arg(args, "listen")?;
                let interval: Option<u64> = arg(args, "interval_secs")?;
                let watch: Option<bool> = arg(args, "watch")?;
                let discovery: Option<bool> = arg(args, "discovery")?;
                let up: Option<u64> = arg(args, "up_kib")?;
                let down: Option<u64> = arg(args, "down_kib")?;
                store.update(|c| {
                    if let Some(n) = name {
                        let n = config::clean_name("device_name", &n, 64)?;
                        if n.is_empty() {
                            return Err(Error::required("device_name"));
                        }
                        c.device_name = n;
                    }
                    if let Some(l) = listen {
                        l.trim().parse::<SocketAddr>().map_err(|_| {
                            Error::new("bad_address", format!("not an address with port: {l}"))
                                .with("field", "listen")
                                .with("address", l.clone())
                        })?;
                        c.listen = l.trim().to_string();
                    }
                    if let Some(i) = interval {
                        if !(5..=86_400).contains(&i) {
                            return Err(Error::new(
                                "out_of_range",
                                "interval must be 5 to 86400 seconds",
                            )
                            .with("field", "interval_secs")
                            .with("min", 5)
                            .with("max", 86_400));
                        }
                        c.interval_secs = i;
                    }
                    if let Some(w) = watch {
                        c.watch = w;
                    }
                    if let Some(d) = discovery {
                        c.discovery = d;
                    }
                    if let Some(u) = up {
                        c.limits.up_kib = u.min(10_000_000);
                    }
                    if let Some(d) = down {
                        c.limits.down_kib = d.min(10_000_000);
                    }
                    Ok(())
                })?;
                self.node.apply_limits()?;
                self.node.refresh();
                Ok(self.info())
            }
            "device_add" => {
                let id = config::device_id("id", &text(args, "id")?)?;
                if id == self.node.id() {
                    return Err(Error::new("own_device", "this is the ID of this device"));
                }
                let name = config::clean_name(
                    "name",
                    &arg::<String>(args, "name")?.unwrap_or_default(),
                    64,
                )?;
                let address = check_address(&arg::<String>(args, "address")?.unwrap_or_default())?;
                store.update(|c| {
                    if c.device(&id).is_some() {
                        return Err(Error::new("exists", "this device is already paired")
                            .with("key", id.clone()));
                    }
                    c.pending_devices.retain(|p| p.id != id);
                    let address = if address.is_empty() {
                        c.pending_devices
                            .iter()
                            .find(|p| p.id == id)
                            .and_then(|p| p.address.clone())
                            .unwrap_or_default()
                    } else {
                        address
                    };
                    c.devices.push(Device {
                        id: id.clone(),
                        name,
                        address,
                        added_at: now_ms(),
                        ..Default::default()
                    });
                    Ok(())
                })?;
                self.node.wake();
                Ok(json!({ "id": id }))
            }
            "device_update" => {
                let id = text(args, "id")?;
                let name: Option<String> = arg(args, "name")?;
                let address: Option<String> = arg(args, "address")?;
                let paused: Option<bool> = arg(args, "paused")?;
                store.update(|c| {
                    let d = c
                        .devices
                        .iter_mut()
                        .find(|d| d.id == id)
                        .ok_or_else(|| Error::not_found("device", &id))?;
                    if let Some(n) = name {
                        d.name = config::clean_name("name", &n, 64)?;
                    }
                    if let Some(a) = address {
                        d.address = check_address(&a)?;
                    }
                    if let Some(p) = paused {
                        d.paused = p;
                    }
                    Ok(())
                })?;
                Ok(Value::Null)
            }
            "device_remove" => {
                let id = text(args, "id")?;
                store.update(|c| {
                    let n = c.devices.len();
                    c.devices.retain(|d| d.id != id);
                    if n == c.devices.len() {
                        return Err(Error::not_found("device", &id));
                    }
                    for f in &mut c.folders {
                        f.shares.retain(|s| s.device != id);
                    }
                    c.pending_folders.retain(|p| p.device != id);
                    Ok(())
                })?;
                Ok(Value::Null)
            }
            "pending_dismiss" => {
                let id = text(args, "id")?;
                store.update(|c| {
                    c.pending_devices.retain(|p| p.id != id);
                    Ok(())
                })?;
                Ok(Value::Null)
            }
            "folder_add" | "folder_accept" => {
                let accept = cmd == "folder_accept";
                let label = config::clean_name(
                    "label",
                    &arg::<String>(args, "label")?.unwrap_or_default(),
                    120,
                )?;
                let create = arg::<bool>(args, "create")?.unwrap_or(false);
                let path = check_folder_path(&text(args, "path")?, create)?;
                let id = match arg::<String>(args, "id")? {
                    Some(i) if !i.trim().is_empty() => i.trim().to_string(),
                    _ if accept => return Err(Error::required("id")),
                    _ => config::new_folder_id(),
                };
                if !config::valid_folder_id(&id) {
                    return Err(Error::invalid(
                        "id",
                        "folder ID may contain letters, digits, '-', '_' and '.'",
                    ));
                }
                let mut devices: Vec<String> = arg(args, "devices")?.unwrap_or_default();
                if accept {
                    devices.push(text(args, "device")?);
                }
                let path_s = path.display().to_string();
                store.update(|c| {
                    if c.folders.iter().any(|f| f.id == id) {
                        return Err(Error::new("exists", "a folder with this ID exists")
                            .with("key", id.clone()));
                    }
                    for f in &c.folders {
                        let other = Path::new(&f.path);
                        if path.starts_with(other) || other.starts_with(&path) {
                            return Err(Error::new(
                                "overlap",
                                format!("overlaps the folder {}", f.label),
                            )
                            .with("path", f.path.clone()));
                        }
                    }
                    for d in &devices {
                        if c.device(d).is_none() {
                            return Err(Error::not_found("device", d));
                        }
                    }
                    node::write_marker(&path, &id)?;
                    let label = if label.is_empty() {
                        c.pending_folders
                            .iter()
                            .find(|p| p.id == id)
                            .map(|p| p.label.clone())
                            .filter(|l| !l.is_empty())
                            .unwrap_or_else(|| {
                                path.file_name()
                                    .map(|n| n.to_string_lossy().into_owned())
                                    .unwrap_or_else(|| id.clone())
                            })
                    } else {
                        label
                    };
                    c.pending_folders.retain(|p| p.id != id);
                    devices.sort();
                    devices.dedup();
                    c.folders.push(Folder {
                        id: id.clone(),
                        label,
                        path: path_s.clone(),
                        shares: devices
                            .iter()
                            .map(|d| Share {
                                device: d.clone(),
                                include: vec![],
                            })
                            .collect(),
                        added_at: now_ms(),
                        ..Default::default()
                    });
                    Ok(())
                })?;
                let scan = self.node.scan_now(&id).ok();
                self.node.wake();
                self.node.refresh();
                Ok(json!({ "id": id, "path": path_s, "scan": scan }))
            }
            "folder_update" => {
                let id = text(args, "id")?;
                let label: Option<String> = arg(args, "label")?;
                let ignore: Option<Vec<String>> = arg(args, "ignore")?;
                let include: Option<Vec<String>> = arg(args, "include")?;
                let versioning: Option<Versioning> = arg(args, "versioning")?;
                let guard: Option<Guard> = arg(args, "guard")?;
                let shares: Option<Vec<Share>> = arg(args, "shares")?;
                if let Some(i) = &ignore {
                    if i.len() > 500 {
                        return Err(Error::new("too_many", "at most 500 patterns").with("max", 500));
                    }
                    select::check_patterns(i)?;
                }
                store.update(|c| {
                    let known: Vec<String> = c.devices.iter().map(|d| d.id.clone()).collect();
                    let f = c.folder_mut(&id)?;
                    if let Some(l) = label {
                        let l = config::clean_name("label", &l, 120)?;
                        if l.is_empty() {
                            return Err(Error::required("label"));
                        }
                        f.label = l;
                    }
                    if let Some(i) = ignore {
                        f.ignore = i
                            .into_iter()
                            .map(|s| s.trim().to_string())
                            .filter(|s| !s.is_empty())
                            .collect();
                    }
                    if let Some(i) = include {
                        f.include = i
                            .iter()
                            .filter(|s| !s.trim().is_empty())
                            .map(|s| select::clean_prefix(s))
                            .collect::<Result<_>>()?;
                    }
                    if let Some(v) = versioning {
                        f.versioning = Versioning {
                            keep: v.keep.min(1000),
                            days: v.days.min(36_500),
                        };
                    }
                    if let Some(g) = guard {
                        if g.max_percent > 100 {
                            return Err(Error::new("out_of_range", "share must be 0 to 100 %")
                                .with("field", "max_percent")
                                .with("min", 0)
                                .with("max", 100));
                        }
                        f.guard = g;
                    }
                    if let Some(s) = shares {
                        let mut out = vec![];
                        for sh in s {
                            if !known.contains(&sh.device) {
                                return Err(Error::not_found("device", &sh.device));
                            }
                            let include = sh
                                .include
                                .iter()
                                .filter(|s| !s.trim().is_empty())
                                .map(|s| select::clean_prefix(s))
                                .collect::<Result<_>>()?;
                            if !out.iter().any(|x: &Share| x.device == sh.device) {
                                out.push(Share {
                                    device: sh.device,
                                    include,
                                });
                            }
                        }
                        f.shares = out;
                    }
                    Ok(())
                })?;
                Selection::new(&store.load()?.folder(&id)?.ignore, &[])?;
                Ok(Value::Null)
            }
            "folder_remove" => {
                let id = text(args, "id")?;
                store.update(|c| {
                    c.folder(&id)?;
                    c.folders.retain(|f| f.id != id);
                    Ok(())
                })?;
                Ok(Value::Null)
            }
            "folder_pending_dismiss" => {
                let id = text(args, "id")?;
                let device = text(args, "device")?;
                store.update(|c| {
                    c.pending_folders
                        .retain(|p| !(p.id == id && p.device == device));
                    Ok(())
                })?;
                Ok(Value::Null)
            }
            "folder_pause" | "folder_resume" => {
                let id = text(args, "id")?;
                let pause = cmd == "folder_pause";
                store.update(|c| {
                    let f = c.folder_mut(&id)?;
                    match (&f.paused, pause) {
                        (None, true) => {
                            f.paused = Some(config::Pause {
                                reason: "user".into(),
                                at: now_ms(),
                                ..Default::default()
                            });
                        }
                        (Some(p), false) if p.reason == "user" => f.paused = None,
                        (Some(_), false) => {
                            return Err(Error::new(
                                "needs_decision",
                                "approve or reject the pending deletions first",
                            ));
                        }
                        _ => {}
                    }
                    Ok(())
                })?;
                if !pause {
                    self.node.wake();
                }
                Ok(Value::Null)
            }
            "deletions_approve" => {
                let id = text(args, "folder")?;
                let p = node::approve(store, &id)?;
                self.node.wake();
                Ok(json!({ "deletes": p.deletes }))
            }
            "deletions_reject" => {
                let id = text(args, "folder")?;
                let pause = store
                    .load()?
                    .folder(&id)?
                    .paused
                    .clone()
                    .ok_or_else(|| Error::new("not_paused", "the folder is not paused"))?;
                if pause.reason == "user" {
                    return Err(Error::new("not_paused", "the folder is not paused"));
                }
                let me = sync::vkey(self.node.id());
                let kept = self.node.with_folder(&id, |f, idx| {
                    let mut n = 0u64;
                    for d in &pause.paths {
                        if pause.reason == "local_mass_deletion" {
                            if !f.root().join(&d.path).exists()
                                && idx.files.remove(&d.path).is_some()
                            {
                                n += 1;
                            }
                        } else if let Some(e) =
                            idx.files.get(&d.path).filter(|e| !e.deleted).cloned()
                        {
                            let v = idx.bump(&me, &index::merge(&e.version, &d.version));
                            let x = idx.files.get_mut(&d.path).expect("present");
                            x.version = v;
                            x.by = me.clone();
                            n += 1;
                        }
                    }
                    Ok(n)
                })?;
                store.update(|c| {
                    c.folder_mut(&id)?.paused = None;
                    Ok(())
                })?;
                self.node.wake();
                Ok(json!({ "kept": kept }))
            }
            "scan" => {
                let id = text(args, "folder")?;
                to_value(self.node.scan_now(&id)?)
            }
            "files" => {
                let id = text(args, "folder")?;
                let q = arg::<String>(args, "q")?.unwrap_or_default().to_lowercase();
                let show = arg::<String>(args, "show")?.unwrap_or_else(|| "live".into());
                let limit = arg::<usize>(args, "limit")?.unwrap_or(2000).min(20_000);
                let f = store.load()?.folder(&id)?.clone();
                let idx = Index::load(&f.root())?;
                let rows: Vec<&Entry> = idx
                    .files
                    .values()
                    .filter(|e| match show.as_str() {
                        "deleted" => e.deleted,
                        "all" => true,
                        _ => !e.deleted,
                    })
                    .filter(|e| q.is_empty() || e.path.to_lowercase().contains(&q))
                    .collect();
                Ok(json!({
                    "total": rows.len(),
                    "files": rows.iter().take(limit).map(|e| file_row(e)).collect::<Vec<_>>(),
                }))
            }
            "conflicts" => {
                let id = text(args, "folder")?;
                let f = store.load()?.folder(&id)?.clone();
                let idx = Index::load(&f.root())?;
                let out: Vec<Value> = idx
                    .live()
                    .filter_map(|e| {
                        let orig = conflict_original(&e.path)?;
                        let o = idx.files.get(&orig).filter(|o| !o.deleted);
                        Some(json!({
                            "path": e.path, "original": orig, "size": e.size, "mtime": e.mtime / 1_000_000,
                            "device": e.path.rsplit(CONFLICT_MARK).next().and_then(|r| r.get(16..23)).unwrap_or(""),
                            "original_exists": o.is_some(), "original_size": o.map(|o| o.size), "original_mtime": o.map(|o| o.mtime / 1_000_000),
                            "same": o.is_some_and(|o| o.hash == e.hash),
                        }))
                    })
                    .collect();
                Ok(Value::Array(out))
            }
            "conflict_resolve" => {
                let id = text(args, "folder")?;
                let path = text(args, "path")?;
                let keep = text(args, "keep")?;
                let orig = conflict_original(&path)
                    .ok_or_else(|| Error::new("not_conflict", "not a conflict copy"))?;
                if !select::remote_ok(&path) || !select::remote_ok(&orig) {
                    return Err(Error::new("not_conflict", "not a conflict copy"));
                }
                self.node.with_folder(&id, |f, _| {
                    let root = f.root();
                    let (cp, op) = (root.join(&path), root.join(&orig));
                    if !cp.is_file() {
                        return Err(Error::not_found("file", &path));
                    }
                    match keep.as_str() {
                        "original" => {
                            versions::archive_move(&root, &path)?;
                        }
                        "conflict" => {
                            if op.exists() {
                                versions::archive_move(&root, &orig)?;
                            }
                            std::fs::rename(&cp, &op).map_err(|e| Error::io(&cp, &e))?;
                        }
                        _ => {
                            return Err(Error::invalid("keep", "keep must be original or conflict"))
                        }
                    }
                    Ok(())
                })?;
                let r = self.node.scan_now(&id)?;
                self.node.wake();
                Ok(json!({ "kept": if keep == "original" { orig } else { path }, "scan": r }))
            }
            "versions" => {
                let id = text(args, "folder")?;
                let q = arg::<String>(args, "q")?.unwrap_or_default().to_lowercase();
                let f = store.load()?.folder(&id)?.clone();
                let v: Vec<versions::Version> = versions::list(&f.root())?
                    .into_iter()
                    .filter(|v| q.is_empty() || v.path.to_lowercase().contains(&q))
                    .take(5000)
                    .collect();
                to_value(v.into_iter().map(|v| json!({ "id": v.id, "path": v.path, "at": v.at, "size": v.size, "mtime": v.mtime / 1_000_000 })).collect::<Vec<_>>())
            }
            "version_restore" => {
                let id = text(args, "folder")?;
                let vid = text(args, "id")?;
                let path = self
                    .node
                    .with_folder(&id, |f, _| versions::restore(&f.root(), &vid))?;
                let r = self.node.scan_now(&id)?;
                self.node.wake();
                Ok(json!({ "path": path, "scan": r }))
            }
            "verify" => {
                let id = text(args, "folder")?;
                self.node.with_folder(&id, |f, idx| {
                    let root = f.root();
                    let t0 = now_ms();
                    let (mut ok, mut bytes) = (0u64, 0u64);
                    let mut bad = vec![];
                    let mut missing = vec![];
                    for e in idx.live() {
                        let p = root.join(&e.path);
                        if !p.exists() {
                            missing.push(e.path.clone());
                            continue;
                        }
                        match index::hash_file(&p) {
                            Ok(h) if h.hash == e.hash => {
                                ok += 1;
                                bytes += h.size;
                            }
                            Ok(h) => {
                                let changed = std::fs::metadata(&p).map(|m| index::mtime_ns(&m) != e.mtime || m.len() != e.size).unwrap_or(true);
                                bad.push(json!({ "path": e.path, "expected": e.hash, "actual": h.hash, "modified": changed }));
                            }
                            Err(err) => bad.push(json!({ "path": e.path, "error": err.message })),
                        }
                    }
                    Ok(json!({ "ok": ok, "bytes": bytes, "mismatch": bad, "missing": missing, "ms": now_ms() - t0 }))
                })
            }
            "sync" => {
                let device: Option<String> = arg(args, "device")?;
                let folder: Option<String> = arg(args, "folder")?;
                to_value(self.node.sync_now(device.as_deref(), folder.as_deref())?)
            }
            "log" => {
                let limit = arg::<usize>(args, "limit")?.unwrap_or(200).min(2000);
                to_value(stats::read(&self.node.data, limit)?)
            }
            _ => Err(
                Error::new("unknown_command", format!("unknown command {cmd}"))
                    .with("command", cmd.to_string()),
            ),
        }
    }

    pub fn info(&self) -> Value {
        let c = self.node.store.load().unwrap_or_default();
        json!({
            "version": env!("CARGO_PKG_VERSION"),
            "id": self.node.id(),
            "id_grouped": identity::grouped(self.node.id()),
            "name": c.device_name,
            "listen": c.listen,
            "listening": self.node.listening().map(|a| a.to_string()),
            "interval_secs": c.interval_secs,
            "watch": c.watch,
            "discovery": c.discovery,
            "limits": c.limits,
            "data": self.node.data.display().to_string(),
            "mode": if self.mode == Mode::Service { "service" } else { "oneshot" },
            "os": if cfg!(windows) { "windows" } else if cfg!(target_os = "macos") { "macos" } else { "linux" },
        })
    }

    fn counts(&self, f: &Folder) -> Option<Counts> {
        let p = index::meta_dir(&f.root()).join("index.json");
        let m = std::fs::metadata(&p).ok()?;
        let key = (index::mtime_ns(&m), m.len());
        if let Some((a, b, c)) = self
            .cache
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&f.id)
        {
            if (*a, *b) == key {
                return Some(*c);
            }
        }
        let idx = Index::load(&f.root()).ok()?;
        let mut c = Counts::default();
        for e in idx.files.values() {
            if e.deleted {
                c.deleted += 1;
            } else {
                c.files += 1;
                c.bytes += e.size;
                if conflict_original(&e.path).is_some() {
                    c.conflicts += 1;
                }
            }
        }
        self.cache
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(f.id.clone(), (key.0, key.1, c));
        Some(c)
    }

    pub fn overview(&self) -> Result<Value> {
        let c = self.node.store.load()?;
        let log = stats::read(&self.node.data, 400)?;
        let live = self.node.live();
        let states = self.node.device_states();
        let devices: Vec<Value> = c
            .devices
            .iter()
            .map(|d| {
                let last = log.iter().find(|s| s.device == d.id);
                let st = states.get(&d.id);
                let syncing = live.iter().any(|l| l.device == d.id);
                json!({
                    "found": self.node.found.addresses(&d.id),
                    "id": d.id, "id_grouped": identity::grouped(&d.id), "name": d.name, "address": d.address, "paused": d.paused,
                    "added_at": d.added_at, "last_seen": d.last_seen, "last_address": d.last_address,
                    "folders": c.folders.iter().filter(|f| f.share(&d.id).is_some()).map(|f| f.id.clone()).collect::<Vec<_>>(),
                    "state": if d.paused { "paused" } else if syncing { "syncing" } else if st.and_then(|s| s.last_error.as_ref()).is_some() { "error" } else if last.is_some_and(|s| s.ok) { "ok" } else if last.is_some() { "error" } else { "never" },
                    "error": st.and_then(|s| s.last_error.clone()).or_else(|| last.filter(|s| !s.ok).and_then(|s| s.error.clone())),
                    "error_code": st.and_then(|s| s.last_error_code.clone()).or_else(|| last.filter(|s| !s.ok).and_then(|s| s.error_code.clone())),
                    "last_sync": last.map(|s| s.end),
                })
            })
            .collect();
        let folders: Vec<Value> = c
            .folders
            .iter()
            .map(|f| {
                let marker = f.root().join(".opensync").join(node::MARKER).is_file();
                let counts = self.counts(f);
                let last = log.iter().find_map(|s| s.folders.iter().find(|r| r.folder == f.id).map(|r| (s, r)));
                let syncing = live.iter().any(|l| l.folder == f.id);
                let state = if !f.root().is_dir() {
                    "missing"
                } else if !marker {
                    "marker_missing"
                } else if f.paused.as_ref().is_some_and(|p| p.reason != "user") {
                    "needs_decision"
                } else if f.paused.is_some() {
                    "paused"
                } else if f.shares.is_empty() {
                    "unshared"
                } else if syncing {
                    "syncing"
                } else {
                    match last.map(|(_, r)| r.state.as_str()) {
                        Some("synced") => "synced",
                        Some(s @ ("incomplete" | "error" | "remote_unavailable")) => s,
                        Some("paused") => "synced",
                        _ => "waiting",
                    }
                };
                let (watch, watch_error) = match self.node.watch_state(&f.id) {
                    None => (None, None),
                    Some(Ok(())) => (Some("active"), None),
                    Some(Err(e)) => (Some(e.code), Some(e.message)),
                };
                let mut paused = f.paused.clone();
                if let Some(p) = paused.as_mut() {
                    p.paths.truncate(200);
                }
                json!({
                    "id": f.id, "label": f.label, "path": f.path, "shares": f.shares, "ignore": f.ignore, "include": f.include,
                    "versioning": f.versioning, "guard": f.guard, "paused": paused, "pause_paths": f.paused.as_ref().map(|p| p.paths.len()),
                    "approved": f.approved, "added_at": f.added_at, "state": state, "counts": counts,
                    "last_sync": last.map(|(s, _)| s.end), "last_device": last.map(|(s, _)| s.device.clone()),
                    "last_report": last.map(|(_, r)| r.clone()),
                    "watch": watch, "watch_error": watch_error,
                })
            })
            .collect();
        Ok(json!({
            "info": self.info(),
            "devices": devices,
            "folders": folders,
            "pending_devices": c.pending_devices,
            "pending_folders": c.pending_folders,
            "live": live,
            "discovery": {
                "status": self.node.discovery(),
                "devices": self.node.found.devices().iter().map(|f| json!({
                    "id": f.id, "name": f.name, "addresses": f.addresses,
                    "paired": c.device(&f.id).is_some(),
                })).collect::<Vec<_>>(),
            },
            "now": now_ms(),
        }))
    }
}
