use crate::carve::{self, Options, Progress, Recovered, Report};
use crate::fs::{self, FsProgress, FsReport};
use crate::history::{self, Entry};
use crate::manifest::Item;
use crate::output::{self, FreeSpace, MARGIN};
use crate::source::{self, read_full_at};
use crate::{manifest, preview as look, Kind};
use base64::Engine;
use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

pub type Result<T> = std::result::Result<T, String>;

pub const PREVIEW: usize = 256;
const THUMB_MAX: u64 = 16 << 20;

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
    json!({
        "kinds": Kind::ALL.iter().map(|k| json!({ "id": k.id(), "cap": k.default_cap() })).collect::<Vec<_>>(),
        "margin": MARGIN,
    })
}

pub fn check_output(path: &Path, source: Option<&Path>, free: &FreeSpace) -> Result<Value> {
    let dir = output::check_output(path, source).map_err(|e| e.to_string())?;
    let free = free(&dir).map_err(|e| format!("cannot read free space: {e}"))?;
    Ok(json!({ "path": dir, "free": free }))
}

pub fn run(
    data: &Path,
    source: &Path,
    out: &Path,
    opts: &Options,
    cancel: &AtomicBool,
    free: &FreeSpace,
    tick: &mut dyn FnMut(&Progress),
) -> Result<Value> {
    let rep = carve::recover(source, out, opts, cancel, free, tick).map_err(|e| e.to_string())?;
    Ok(remember(data, &rep))
}

fn remember(data: &Path, rep: &Report) -> Value {
    let mut v = json!(rep);
    if let Err(e) = history::append(data, &history::entry(rep), history::KEEP) {
        v["history_error"] = json!(e);
    }
    v
}

fn preview_file(args: &Value, cancel: &AtomicBool) -> Result<Value> {
    let s: PathBuf = need(args, "source")?;
    let p = match arg(args, "partition")? {
        Some(part) => look::entry(&s, part, need(args, "id")?, cancel),
        None => look::carved(&s, need(args, "offset")?, need(args, "length")?, cancel),
    };
    p.map(|p| json!(p)).map_err(|e| e.to_string())
}

fn find_run(data: &Path, id: &str) -> Result<Entry> {
    history::read(data)?
        .into_iter()
        .rev()
        .find(|e| e.id == id)
        .ok_or_else(|| format!("unknown run {id}"))
}

pub fn load_any(data: &Path, id: &str) -> Result<Value> {
    let e = find_run(data, id)?;
    if e.mode != fs::recover::MODE {
        return Ok(json!(load_run(data, id)?));
    }
    let p = Path::new(&e.output).join(manifest::JSON);
    let b = std::fs::read(&p).map_err(|x| format!("cannot read {}: {x}", p.display()))?;
    let r: FsReport = serde_json::from_slice(&b).map_err(|x| format!("{}: {x}", p.display()))?;
    if r.id != id {
        return Err(format!(
            "the manifest in {} belongs to another run",
            e.output
        ));
    }
    Ok(json!(r))
}

pub fn fs_run(
    data: &Path,
    args: &Value,
    cancel: &AtomicBool,
    free: &FreeSpace,
    tick: &mut dyn FnMut(&FsProgress),
) -> Result<Value> {
    let s: PathBuf = need(args, "source")?;
    let o: PathBuf = need(args, "output")?;
    let part: u32 = need(args, "partition")?;
    let ids: Vec<u64> = need(args, "ids")?;
    let by_type = arg(args, "by_type")?.unwrap_or(false);
    let rep = fs::fs_recover_selected(&s, &o, part, &ids, by_type, cancel, free, tick)
        .map_err(|e| e.to_string())?;
    let mut v = json!(rep);
    if let Err(e) = history::append(data, &history::fs_entry(&rep), history::KEEP) {
        v["history_error"] = json!(e);
    }
    Ok(v)
}

pub fn load_run(data: &Path, id: &str) -> Result<Report> {
    let e = find_run(data, id)?;
    let r = manifest::read(Path::new(&e.output)).map_err(|e| e.to_string())?;
    if r.id != id {
        return Err(format!(
            "the manifest in {} belongs to another run",
            e.output
        ));
    }
    Ok(r)
}

fn recovered(data: &Path, id: &str, offset: u64) -> Result<(Report, Recovered)> {
    let r = load_run(data, id)?;
    let f = r
        .files
        .iter()
        .find(|f| f.offset == offset)
        .cloned()
        .ok_or_else(|| format!("no recovered file at offset {offset} in run {id}"))?;
    Ok((r, f))
}

pub fn preview(data: &Path, id: &str, offset: u64) -> Result<Value> {
    let (r, f) = recovered(data, id, offset)?;
    let (file, info) = source::open(Path::new(&r.source)).map_err(|e| e.to_string())?;
    let n = (PREVIEW as u64)
        .min(f.length)
        .min(info.size.saturating_sub(offset)) as usize;
    let mut buf = vec![0u8; n];
    let got = read_full_at(&file, &mut buf, offset).map_err(|e| e.to_string())?;
    buf.truncate(got);
    Ok(json!({ "offset": offset, "hex": output::hex(&buf) }))
}

pub fn thumbnail(data: &Path, id: &str, offset: u64) -> Result<Option<String>> {
    let (r, f) = recovered(data, id, offset)?;
    let mime = match f.kind {
        Kind::Jpeg => "image/jpeg",
        Kind::Png => "image/png",
        Kind::Gif => "image/gif",
        _ => return Ok(None),
    };
    let name = match f.file.split_once('/') {
        Some((dir, name)) if dir == f.ext => name,
        _ => &f.file,
    };
    if f.length > THUMB_MAX || name.is_empty() || name.contains(['/', '\\']) {
        return Ok(None);
    }
    let p = PathBuf::from(&r.output).join(&f.file);
    let b = std::fs::read(&p).map_err(|e| format!("cannot read {}: {e}", p.display()))?;
    Ok(Some(format!(
        "data:{mime};base64,{}",
        base64::engine::general_purpose::STANDARD.encode(b)
    )))
}

pub fn options(args: &Value) -> Result<Options> {
    let mut o = Options::default();
    if let Some(k) = arg::<Vec<Kind>>(args, "kinds")? {
        o.kinds = k;
    }
    if let Some(c) = arg(args, "caps")? {
        o.caps = c;
    }
    if let Some(c) = arg::<usize>(args, "chunk")? {
        o.chunk = c;
    }
    Ok(o)
}

pub fn dispatch(
    data: &Path,
    cmd: &str,
    args: &Value,
    cancel: &AtomicBool,
    free: &FreeSpace,
    tick: &mut dyn FnMut(&Value),
) -> Result<Value> {
    let mut fs_tick = |p: &FsProgress| tick(&json!(p));
    Ok(match cmd {
        "fs_analyze" => {
            let s: PathBuf = need(args, "source")?;
            let part: Option<u32> = arg(args, "partition")?;
            json!(fs::analyze(&s, part, cancel, &mut fs_tick).map_err(|e| e.to_string())?)
        }
        "fs_preview" => {
            let s: PathBuf = need(args, "source")?;
            let b = fs::preview(
                &s,
                need(args, "partition")?,
                need(args, "id")?,
                PREVIEW,
                cancel,
            )
            .map_err(|e| e.to_string())?;
            json!({ "hex": output::hex(&b), "length": b.len() })
        }
        "fs_recover" => fs_run(data, args, cancel, free, &mut fs_tick)?,
        "image_create" => {
            let s: PathBuf = need(args, "source")?;
            let d: PathBuf = need(args, "destination")?;
            let resume: bool = arg(args, "resume")?.unwrap_or(false);
            json!(
                crate::imaging::create(&s, &d, resume, cancel, free, &mut |p| tick(&json!(p)))
                    .map_err(|e| e.to_string())?
            )
        }
        "image_status" => {
            let d: PathBuf = need(args, "destination")?;
            json!(crate::imaging::status(&d))
        }
        "image_source" => {
            let s: PathBuf = need(args, "source")?;
            json!(
                crate::imaging::open_source(&s)
                    .map_err(|e| e.to_string())?
                    .1
            )
        }
        "defaults" => defaults(),
        "check_source" => {
            let p: PathBuf = need(args, "path")?;
            json!(source::check_source(&p).map_err(|e| e.to_string())?)
        }
        "check_output" => {
            let p: PathBuf = need(args, "path")?;
            let s: Option<PathBuf> = arg(args, "source")?;
            check_output(&p, s.as_deref(), free)?
        }
        "recover" => {
            let s: PathBuf = need(args, "source")?;
            let o: PathBuf = need(args, "output")?;
            run(data, &s, &o, &options(args)?, cancel, free, &mut |p| {
                tick(&json!(p))
            })?
        }
        "scan" => {
            let s: PathBuf = need(args, "source")?;
            let rep = carve::scan(&s, &options(args)?, cancel, &mut |p| tick(&json!(p)));
            json!(rep.map_err(|e| e.to_string())?)
        }
        "recover_selected" => {
            let s: PathBuf = need(args, "source")?;
            let o: PathBuf = need(args, "output")?;
            let items: Vec<Item> = need(args, "items")?;
            let by_type = arg(args, "by_type")?.unwrap_or(false);
            let opts = options(args)?;
            let mut t = |p: &Progress| tick(&json!(p));
            let rep = carve::recover_selected(&s, &o, &opts, &items, by_type, cancel, free, &mut t)
                .map_err(|e| e.to_string())?;
            remember(data, &rep)
        }
        "preview_file" => preview_file(args, cancel)?,
        "history" => json!(history::read(data)?),
        "load_run" => load_any(data, &need::<String>(args, "id")?)?,
        "preview" => preview(data, &need::<String>(args, "id")?, need(args, "offset")?)?,
        "thumbnail" => json!(thumbnail(
            data,
            &need::<String>(args, "id")?,
            need(args, "offset")?
        )?),
        other => return Err(format!("unknown command {other}")),
    })
}
