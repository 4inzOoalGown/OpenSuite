use crate::carve::{self, Options, Progress, Recovered, Report};
use crate::history::{self, Entry};
use crate::output::{self, FreeSpace, MARGIN};
use crate::source::{self, read_full_at};
use crate::{manifest, Kind};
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
    let mut v = json!(rep);
    if let Err(e) = history::append(data, &history::entry(&rep), history::KEEP) {
        v["history_error"] = json!(e);
    }
    Ok(v)
}

fn find_run(data: &Path, id: &str) -> Result<Entry> {
    history::read(data)?
        .into_iter()
        .rev()
        .find(|e| e.id == id)
        .ok_or_else(|| format!("unknown run {id}"))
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
    if f.length > THUMB_MAX || f.file.contains(['/', '\\']) {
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
    tick: &mut dyn FnMut(&Progress),
) -> Result<Value> {
    Ok(match cmd {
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
            run(data, &s, &o, &options(args)?, cancel, free, tick)?
        }
        "history" => json!(history::read(data)?),
        "load_run" => json!(load_run(data, &need::<String>(args, "id")?)?),
        "preview" => preview(data, &need::<String>(args, "id")?, need(args, "offset")?)?,
        "thumbnail" => json!(thumbnail(
            data,
            &need::<String>(args, "id")?,
            need(args, "offset")?
        )?),
        other => return Err(format!("unknown command {other}")),
    })
}
