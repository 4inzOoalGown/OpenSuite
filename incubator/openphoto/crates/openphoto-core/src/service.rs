use crate::catalog::{self, Filter, Photo};
use crate::edit::{self, Edit, OutSpace};
use crate::export::{self, Settings};
use crate::img::Img;
use crate::import::{self, thumb_path, Failed};
use crate::pipeline::{self, histogram, render_fit, to_rgb8};
use crate::{auto, color, decode, now_ms, xmp, Error, Result};
use base64::Engine;
use rayon::prelude::*;
use rusqlite::Connection;
use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

pub const PROXY: usize = 2048;
pub const CACHE: usize = 4;

pub struct Proxy {
    pub img: Img,
    pub full: (usize, usize),
}

#[derive(Default)]
struct State {
    proxies: Vec<(String, Arc<Proxy>)>,
    jobs: HashMap<String, Arc<AtomicBool>>,
}

#[derive(Clone)]
pub struct Host {
    pub data: PathBuf,
    state: Arc<Mutex<State>>,
}

pub type Progress<'a> = &'a dyn Fn(Value);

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

fn ids(args: &Value) -> Result<Vec<i64>> {
    let v: Vec<i64> = need(args, "ids")?;
    if v.is_empty() {
        return Err(Error::required("ids"));
    }
    Ok(v)
}

fn path_arg(args: &Value, key: &str) -> Result<PathBuf> {
    let p: String = need(args, key)?;
    let p = p.trim();
    if p.is_empty() {
        return Err(Error::required(key));
    }
    let p = PathBuf::from(p);
    if !p.is_absolute() {
        return Err(Error::new(
            "not_absolute",
            format!("{} is not an absolute path", p.display()),
        )
        .with("path", p.display().to_string()));
    }
    Ok(p)
}

pub fn data_url(mime: &str, bytes: &[u8]) -> String {
    format!(
        "data:{mime};base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    )
}

impl Host {
    pub fn new(data: PathBuf) -> Host {
        Host {
            data,
            state: Arc::new(Mutex::new(State::default())),
        }
    }

    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn catalog_path(&self) -> PathBuf {
        self.data.join("catalog.sqlite")
    }

    pub fn db(&self) -> Result<Connection> {
        catalog::open(&self.catalog_path())
    }

    pub fn dispatch(
        &self,
        cmd: &str,
        args: &Value,
        progress: Progress,
    ) -> std::result::Result<Value, String> {
        self.run(cmd, args, progress).map_err(|e| e.to_json())
    }

    pub fn proxy(&self, p: &Photo) -> Result<Arc<Proxy>> {
        let key = format!("{}|{}|{}", p.path, p.mtime, p.size);
        if let Some(x) = self.state().proxies.iter().find(|x| x.0 == key) {
            return Ok(x.1.clone());
        }
        let d = decode::decode(Path::new(&p.path))?;
        let full = (d.img.w, d.img.h);
        let px = Arc::new(Proxy {
            img: d.img.fit_down(PROXY),
            full,
        });
        let mut st = self.state();
        st.proxies.retain(|x| x.0 != key);
        st.proxies.push((key, px.clone()));
        while st.proxies.len() > CACHE {
            st.proxies.remove(0);
        }
        Ok(px)
    }

    fn job(&self, args: &Value) -> Result<(String, Arc<AtomicBool>)> {
        let id: String = arg(args, "job")?.unwrap_or_else(|| format!("job-{}", now_ms()));
        let flag = Arc::new(AtomicBool::new(false));
        self.state().jobs.insert(id.clone(), flag.clone());
        Ok((id, flag))
    }

    fn end_job(&self, id: &str) {
        self.state().jobs.remove(id);
    }

    pub fn cancel(&self, id: &str) -> bool {
        match self.state().jobs.get(id) {
            Some(f) => {
                f.store(true, Ordering::Relaxed);
                true
            }
            None => false,
        }
    }

    pub fn refresh_thumb(&self, c: &Connection, id: i64) -> Result<()> {
        let p = catalog::photo(c, id)?;
        let e = catalog::edit(c, id)?;
        let px = self.proxy(&p)?;
        let t = render_fit(&px.img, px.full, &e, import::THUMB);
        crate::write_atomic(
            &thumb_path(&self.data, id),
            &export::jpeg_bytes(&t, OutSpace::Srgb, 82),
        )
    }

    fn thumb(&self, c: &Connection, id: i64) -> Option<String> {
        let path = thumb_path(&self.data, id);
        if !path.is_file() {
            self.refresh_thumb(c, id).ok()?;
        }
        std::fs::read(&path)
            .ok()
            .map(|b| data_url("image/jpeg", &b))
    }

    fn detail(&self, c: &Connection, id: i64) -> Result<Value> {
        let p = catalog::photo(c, id)?;
        let e = catalog::edit(c, id)?;
        let (steps, pos) = catalog::history(c, id)?;
        let exists = Path::new(&p.path).is_file();
        Ok(json!({
            "exif": catalog::exif_fields(c, p.file_id)?,
            "edit": e,
            "groups": e.changed_groups(),
            "history": steps,
            "pos": pos,
            "collections": catalog::photo_collections(c, id)?,
            "copies": catalog::copies(c, p.file_id)?.into_iter().map(|(id, n)| json!({ "id": id, "copy_name": n })).collect::<Vec<_>>(),
            "exists": exists,
            "sidecar": exists && xmp::find(Path::new(&p.path)).is_some(),
            "photo": p,
        }))
    }

    fn after_edit(&self, c: &Connection, id: i64) -> Result<Value> {
        let _ = self.refresh_thumb(c, id);
        self.detail(c, id)
    }

    pub fn run(&self, cmd: &str, args: &Value, progress: Progress) -> Result<Value> {
        match cmd {
            "info" => Ok(json!({
                "version": env!("CARGO_PKG_VERSION"),
                "data": self.data.display().to_string(),
                "catalog": self.catalog_path().display().to_string(),
                "raw_decoder": decode::raw_decoder(),
                "raster": decode::RASTER,
                "raw": if cfg!(feature = "raw") { decode::RAW.to_vec() } else { Vec::new() },
                "threads": rayon::current_num_threads(),
                "gpu": Value::Null,
                "os": if cfg!(windows) { "windows" } else if cfg!(target_os = "macos") { "macos" } else { "linux" },
            })),
            "library" => {
                let c = self.db()?;
                Ok(json!({
                    "folders": catalog::folders(&c)?,
                    "collections": catalog::collections(&c)?,
                    "keywords": catalog::keywords(&c)?,
                    "counts": catalog::counts(&c)?,
                }))
            }
            "import" => {
                let dir = path_arg(args, "path")?;
                let recursive = arg::<bool>(args, "recursive")?.unwrap_or(true);
                let read_xmp = arg::<bool>(args, "read_xmp")?.unwrap_or(true);
                let (job, flag) = self.job(args)?;
                let mut c = self.db()?;
                let r = import::import_folder(
                    &mut c,
                    &self.data,
                    &dir,
                    recursive,
                    read_xmp,
                    &|d, t, p| {
                        progress(
                            json!({ "job": job, "kind": "import", "done": d, "total": t, "item": p }),
                        )
                    },
                    &flag,
                );
                self.end_job(&job);
                Ok(serde_json::to_value(r?).unwrap_or_default())
            }
            "cancel" => {
                let job: String = need(args, "job")?;
                Ok(json!({ "cancelled": self.cancel(&job) }))
            }
            "remove_folder" => {
                let id: i64 = need(args, "id")?;
                let c = self.db()?;
                let ids = catalog::remove_folder(&c, id)?;
                for p in &ids {
                    let _ = std::fs::remove_file(thumb_path(&self.data, *p));
                }
                Ok(json!({ "removed": ids.len() }))
            }
            "photos" => {
                let f: Filter = arg(args, "filter")?.unwrap_or_default();
                Ok(serde_json::to_value(catalog::photos(&self.db()?, &f)?).unwrap_or_default())
            }
            "photo" => self.detail(&self.db()?, need(args, "id")?),
            "thumbs" => {
                let c = self.db()?;
                let mut out = serde_json::Map::new();
                for id in ids(args)?.into_iter().take(500) {
                    out.insert(
                        id.to_string(),
                        self.thumb(&c, id).map(Value::String).unwrap_or(Value::Null),
                    );
                }
                Ok(Value::Object(out))
            }
            "render" => {
                let id: i64 = need(args, "id")?;
                let c = self.db()?;
                let p = catalog::photo(&c, id)?;
                let mut e = match args.get("edit").filter(|v| !v.is_null()) {
                    Some(v) => edit::parse(v)?,
                    None => catalog::edit(&c, id)?,
                };
                if arg::<bool>(args, "before")?.unwrap_or(false) {
                    let mut b = Edit::default();
                    b.merge(&e, &["geometry".into()]);
                    e = b;
                }
                let max = arg::<usize>(args, "max")?.unwrap_or(1600).clamp(64, 4096);
                let space: OutSpace = arg(args, "space")?.unwrap_or_default();
                let t = std::time::Instant::now();
                let px = self.proxy(&p)?;
                let decode_ms = t.elapsed().as_secs_f64() * 1000.0;
                let t = std::time::Instant::now();
                let img = render_fit(&px.img, px.full, &e, max);
                let render_ms = t.elapsed().as_secs_f64() * 1000.0;
                let rgb = to_rgb8(&img, space);
                let hist = histogram(&rgb);
                let jpg = export::encode(&img, export::Format::Jpeg, 8, space, 88, None)?;
                let (ow, oh) = pipeline::output_dims(px.full.0, px.full.1, &e);
                Ok(json!({
                    "url": data_url("image/jpeg", &jpg),
                    "w": img.w, "h": img.h,
                    "full_w": px.full.0, "full_h": px.full.1,
                    "out_w": ow, "out_h": oh,
                    "histogram": hist,
                    "decode_ms": decode_ms,
                    "render_ms": render_ms,
                }))
            }
            "save_edit" => {
                let id: i64 = need(args, "id")?;
                let e = edit::parse(args.get("edit").ok_or_else(|| Error::required("edit"))?)?;
                let label: String = arg(args, "label")?.unwrap_or_else(|| "edit".into());
                let mut c = self.db()?;
                catalog::save_edit(&mut c, id, &e, &label)?;
                self.after_edit(&c, id)
            }
            "undo" | "redo" | "history_goto" => {
                let id: i64 = need(args, "id")?;
                let mut c = self.db()?;
                let (steps, pos) = catalog::history(&c, id)?;
                let last = steps.last().map(|s| s.seq).unwrap_or(0);
                let to = match cmd {
                    "undo" => pos - 1,
                    "redo" => pos + 1,
                    _ => need(args, "seq")?,
                };
                if to < 0 || to > last {
                    return Err(Error::new("no_step", "nothing to undo or redo").with("seq", to));
                }
                catalog::goto(&mut c, id, to)?;
                self.after_edit(&c, id)
            }
            "set_meta" => {
                let ids = ids(args)?;
                let n = catalog::set_fields(&mut self.db()?, &ids, args)?;
                Ok(json!({ "updated": n }))
            }
            "keywords" => {
                let ids = ids(args)?;
                let add: Vec<String> = arg(args, "add")?.unwrap_or_default();
                let remove: Vec<String> = arg(args, "remove")?.unwrap_or_default();
                catalog::keywords_edit(&mut self.db()?, &ids, &add, &remove)?;
                Ok(json!({ "updated": ids.len() }))
            }
            "create_collection" => {
                let name: String = need(args, "name")?;
                let c = self.db()?;
                let id = catalog::create_collection(&c, &name)?;
                if let Some(ids) = arg::<Vec<i64>>(args, "ids")? {
                    drop(c);
                    catalog::collection_items(&mut self.db()?, id, &ids, true)?;
                }
                Ok(json!({ "id": id }))
            }
            "rename_collection" => {
                catalog::rename_collection(
                    &self.db()?,
                    need(args, "id")?,
                    &need::<String>(args, "name")?,
                )?;
                Ok(Value::Null)
            }
            "delete_collection" => {
                catalog::delete_collection(&self.db()?, need(args, "id")?)?;
                Ok(Value::Null)
            }
            "collection_add" | "collection_remove" => {
                let ids = ids(args)?;
                catalog::collection_items(
                    &mut self.db()?,
                    need(args, "id")?,
                    &ids,
                    cmd == "collection_add",
                )?;
                Ok(Value::Null)
            }
            "virtual_copy" => {
                let id: i64 = need(args, "id")?;
                let c = &mut self.db()?;
                let new = catalog::virtual_copy(c, id)?;
                let _ = std::fs::copy(thumb_path(&self.data, id), thumb_path(&self.data, new));
                Ok(json!({ "id": new }))
            }
            "remove_photos" => {
                let ids = ids(args)?;
                catalog::remove_photos(&mut self.db()?, &ids)?;
                for p in &ids {
                    let _ = std::fs::remove_file(thumb_path(&self.data, *p));
                }
                Ok(json!({ "removed": ids.len() }))
            }
            "presets" => {
                Ok(serde_json::to_value(catalog::presets(&self.db()?)?).unwrap_or_default())
            }
            "save_preset" => {
                let name: String = need(args, "name")?;
                let groups: Vec<String> = need(args, "groups")?;
                let e = edit::parse(args.get("edit").ok_or_else(|| Error::required("edit"))?)?;
                Ok(json!({ "id": catalog::save_preset(&self.db()?, &name, &groups, &e)? }))
            }
            "delete_preset" => {
                catalog::delete_preset(&self.db()?, need(args, "id")?)?;
                Ok(Value::Null)
            }
            "apply_preset" => {
                let ids = ids(args)?;
                let mut c = self.db()?;
                let p = catalog::preset(&c, need(args, "id")?)?;
                self.paste(
                    &mut c,
                    &ids,
                    &p.edit,
                    &p.groups,
                    &format!("preset:{}", p.name),
                )
            }
            "paste_settings" => {
                let ids = ids(args)?;
                let groups: Vec<String> = need(args, "groups")?;
                edit::check_groups(&groups)?;
                let e = edit::parse(args.get("edit").ok_or_else(|| Error::required("edit"))?)?;
                self.paste(&mut self.db()?, &ids, &e, &groups, "paste")
            }
            "export_preset" => {
                let c = self.db()?;
                let p = catalog::preset(&c, need(args, "id")?)?;
                let dir = path_arg(args, "dir")?;
                if !dir.is_dir() {
                    return Err(Error::new(
                        "not_a_folder",
                        format!("{} is not a folder", dir.display()),
                    )
                    .with("path", dir.display().to_string()));
                }
                let name: String = p
                    .name
                    .chars()
                    .map(|c| {
                        if c.is_alphanumeric() || c == '-' || c == ' ' {
                            c
                        } else {
                            '_'
                        }
                    })
                    .collect();
                let path = dir.join(format!("{}.openphoto-preset.json", name.trim()));
                let body = json!({ "format": "openphoto-preset", "version": 1, "name": p.name, "groups": p.groups, "edit": p.edit });
                crate::write_new(
                    &path,
                    serde_json::to_string_pretty(&body)
                        .unwrap_or_default()
                        .as_bytes(),
                )?;
                Ok(json!({ "path": path.display().to_string() }))
            }
            "import_preset" => {
                let path = path_arg(args, "path")?;
                let md = std::fs::metadata(&path).map_err(|e| Error::io(&path, &e))?;
                if md.len() > 1 << 20 {
                    return Err(Error::new("too_large", "preset file is too large").with("max", 1));
                }
                let s = std::fs::read_to_string(&path).map_err(|e| Error::io(&path, &e))?;
                let v: Value = serde_json::from_str(&s)
                    .map_err(|_| Error::new("not_json", "not a JSON file"))?;
                if v["format"] != "openphoto-preset" {
                    return Err(Error::new("wrong_format", "not an OpenPhoto preset"));
                }
                if v["version"].as_i64().unwrap_or(0) > 1 {
                    return Err(Error::new("newer_format", "preset from a newer OpenPhoto"));
                }
                let e = edit::parse(&v["edit"])?;
                let groups: Vec<String> = serde_json::from_value(v["groups"].clone())
                    .map_err(|_| Error::invalid("groups", "groups"))?;
                let name = arg::<String>(args, "name")?
                    .or_else(|| v["name"].as_str().map(String::from))
                    .unwrap_or_default();
                let id = catalog::save_preset(&self.db()?, &name, &groups, &e)?;
                Ok(json!({ "id": id, "name": name }))
            }
            "auto" => {
                let id: i64 = need(args, "id")?;
                let c = self.db()?;
                let p = catalog::photo(&c, id)?;
                let e = match args.get("edit").filter(|v| !v.is_null()) {
                    Some(v) => edit::parse(v)?,
                    None => catalog::edit(&c, id)?,
                };
                let px = self.proxy(&p)?;
                Ok(serde_json::to_value(auto::suggest(&px.img, px.full, &e)).unwrap_or_default())
            }
            "pick_wb" => {
                let id: i64 = need(args, "id")?;
                let c = self.db()?;
                let p = catalog::photo(&c, id)?;
                let e = match args.get("edit").filter(|v| !v.is_null()) {
                    Some(v) => edit::parse(v)?,
                    None => catalog::edit(&c, id)?,
                };
                let x: f32 = need(args, "x")?;
                let y: f32 = need(args, "y")?;
                let px = self.proxy(&p)?;
                let s = pipeline::sample_pre_wb(&px.img, px.full, &e, (x, y), 1600);
                let (t, tint) = color::neutralise(s).ok_or_else(|| {
                    Error::new(
                        "not_neutral",
                        "this point is too dark or clipped to set the white balance",
                    )
                })?;
                Ok(json!({
                    "temperature": t.clamp(2000.0, 25000.0).round(),
                    "tint": tint.clamp(-150.0, 150.0).round(),
                    "sample": s,
                }))
            }
            "write_xmp" => {
                let ids = ids(args)?;
                let overwrite = arg::<bool>(args, "overwrite")?.unwrap_or(false);
                let c = self.db()?;
                let photos = ids
                    .iter()
                    .map(|i| catalog::photo(&c, *i))
                    .collect::<Result<Vec<_>>>()?;
                let (masters, copies): (Vec<&Photo>, Vec<&Photo>) =
                    photos.iter().partition(|p| p.copy_name.is_none());
                let exists: Vec<String> = masters
                    .iter()
                    .map(|p| xmp::sidecar(Path::new(&p.path)))
                    .filter(|s| s.exists())
                    .map(|s| s.display().to_string())
                    .collect();
                if !exists.is_empty() && !overwrite {
                    return Err(Error::new(
                        "sidecars_exist",
                        format!("{} sidecar files already exist", exists.len()),
                    )
                    .with("count", exists.len())
                    .with("paths", exists));
                }
                let mut written = Vec::new();
                for p in masters {
                    written.push(xmp::write(p, overwrite)?.display().to_string());
                }
                Ok(
                    json!({ "written": written, "skipped_copies": copies.iter().map(|p| p.id).collect::<Vec<_>>() }),
                )
            }
            "read_xmp" => {
                let ids = ids(args)?;
                let apply = arg::<bool>(args, "apply")?.unwrap_or(false);
                let mut c = self.db()?;
                let photos = ids
                    .iter()
                    .map(|i| catalog::photo(&c, *i))
                    .collect::<Result<Vec<_>>>()?;
                let (masters, copies): (Vec<&Photo>, Vec<&Photo>) =
                    photos.iter().partition(|p| p.copy_name.is_none());
                let found: Vec<_> = masters
                    .par_iter()
                    .map(|p| {
                        let path = xmp::find(Path::new(&p.path))?;
                        let r = xmp::read(&path);
                        Some((path, r))
                    })
                    .collect();
                let (mut changes, mut issues) = (Vec::new(), Vec::new());
                let (mut unchanged, mut missing) = (0, 0);
                let tx = c.transaction()?;
                for (p, f) in masters.iter().zip(found) {
                    match f {
                        None => missing += 1,
                        Some((path, Err(e))) => issues.push(Failed::new(&path, e)),
                        Some((path, Ok(s))) => {
                            issues.extend(s.issues());
                            let fields = s.changes(p);
                            if fields.is_empty() {
                                unchanged += 1;
                                continue;
                            }
                            if apply {
                                catalog::apply_sidecar(&tx, p.id, &s)?;
                            }
                            changes.push(json!({ "id": p.id, "name": p.name, "sidecar": path.display().to_string(), "fields": fields }));
                        }
                    }
                }
                tx.commit()?;
                Ok(json!({
                    "applied": apply, "changes": changes, "unchanged": unchanged, "missing": missing,
                    "skipped_copies": copies.iter().map(|p| p.id).collect::<Vec<_>>(), "issues": issues,
                }))
            }
            "export_plan" => {
                let ids = ids(args)?;
                let s: Settings = need(args, "settings")?;
                let c = self.db()?;
                let photos = ids
                    .iter()
                    .map(|i| catalog::photo(&c, *i))
                    .collect::<Result<Vec<_>>>()?;
                Ok(
                    serde_json::to_value(export::plan(&photos, &s, &catalog::original_paths(&c)?)?)
                        .unwrap_or_default(),
                )
            }
            "export" => {
                let ids = ids(args)?;
                let s: Settings = need(args, "settings")?;
                let on_conflict: String = arg(args, "on_conflict")?.unwrap_or_else(|| "ask".into());
                let c = self.db()?;
                let items = ids
                    .iter()
                    .map(|i| Ok((catalog::photo(&c, *i)?, catalog::edit(&c, *i)?)))
                    .collect::<Result<Vec<_>>>()?;
                let protected = catalog::original_paths(&c)?;
                drop(c);
                let (job, flag) = self.job(args)?;
                let r = export::run(
                    &items,
                    &s,
                    &protected,
                    &on_conflict,
                    &|d, t, p| {
                        progress(
                            json!({ "job": job, "kind": "export", "done": d, "total": t, "item": p }),
                        )
                    },
                    &flag,
                );
                self.end_job(&job);
                Ok(serde_json::to_value(r?).unwrap_or_default())
            }
            _ => Err(
                Error::new("unknown_command", format!("unknown command {cmd}")).with("cmd", cmd),
            ),
        }
    }

    fn paste(
        &self,
        c: &mut Connection,
        ids: &[i64],
        src: &Edit,
        groups: &[String],
        label: &str,
    ) -> Result<Value> {
        for id in ids {
            let mut e = catalog::edit(c, *id)?;
            e.merge(src, groups);
            e.validate()?;
            catalog::save_edit(c, *id, &e, label)?;
            let _ = self.refresh_thumb(c, *id);
        }
        Ok(json!({ "updated": ids.len() }))
    }
}
