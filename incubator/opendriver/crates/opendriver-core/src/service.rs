use crate::text::Lang;
use crate::{collect, computer, export, now, snapshot, Mode};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

fn mode(args: &Value) -> Mode {
    if let Some(p) = args
        .get("fixture")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
    {
        Mode::Fixture(PathBuf::from(p))
    } else if args.get("example").and_then(Value::as_bool) == Some(true) {
        Mode::Example
    } else {
        Mode::Live
    }
}

fn lang(args: &Value) -> Lang {
    Lang::parse(args.get("lang").and_then(Value::as_str))
}

fn flag(args: &Value, key: &str) -> bool {
    args.get(key).and_then(Value::as_bool) == Some(true)
}

fn text<'a>(args: &'a Value, key: &str) -> &'a str {
    args.get(key).and_then(Value::as_str).unwrap_or_default()
}

fn compare(data: &Path, args: &Value) -> Result<snapshot::Comparison, String> {
    let (from, to) = (text(args, "from"), text(args, "to"));
    snapshot::compare(data, &mode(args), from, to, lang(args))
}

pub fn defaults(data: &Path) -> Value {
    json!({
        "data": data,
        "exports": data.join("exports"),
        "host_os": std::env::consts::OS,
        "version": env!("CARGO_PKG_VERSION"),
    })
}

pub fn dispatch(data: &Path, cmd: &str, args: &Value) -> Result<Value, String> {
    match cmd {
        "defaults" => Ok(defaults(data)),
        "inventory" => {
            let mode = mode(args);
            let inv = collect(&mode, lang(args))?;
            let auto = (matches!(mode, Mode::Live) && flag(args, "auto_snapshot"))
                .then(|| snapshot::auto(data, &mode, &inv));
            let mut v = serde_json::to_value(inv).map_err(|e| e.to_string())?;
            if let Some(a) = auto {
                v["auto_snapshot"] = json!(a);
            }
            Ok(v)
        }
        "computer" => {
            let c = computer::collect(&mode(args), lang(args))?;
            serde_json::to_value(c).map_err(|e| e.to_string())
        }
        "snapshots" => snapshot::overview(data, &mode(args)),
        "snapshot_create" => Ok(json!(snapshot::create(data, &mode(args), lang(args))?)),
        "snapshot_discard" => {
            if !flag(args, "confirmed") {
                return Err("not confirmed".into());
            }
            let dir = snapshot::folder(data, &snapshot::store(&mode(args)));
            snapshot::discard(&dir, text(args, "id"))?;
            Ok(json!({}))
        }
        "compare" => Ok(json!(compare(data, args)?)),
        "export" => {
            let format = args.get("format").and_then(Value::as_str).unwrap_or("json");
            let changes = text(args, "what") == "changes";
            let (content, rows) = if changes {
                if format != "csv" {
                    return Err(format!("unknown export format: {format}"));
                }
                let c = compare(data, args)?;
                (snapshot::csv(&c), c.changes.len())
            } else {
                let inv = collect(&mode(args), lang(args))?;
                (export::render(&inv, format)?, inv.devices.len())
            };
            let dir = data.join("exports");
            std::fs::create_dir_all(&dir)
                .map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
            let (path, overwrite) = match args
                .get("path")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
            {
                Some(p) => (PathBuf::from(p.trim()), flag(args, "overwrite")),
                None if changes => (export::changes_path(data, now()), false),
                None => (export::default_path(data, format, now()), false),
            };
            let bytes = export::write_new(&path, &content, overwrite)?;
            Ok(json!({ "path": path, "bytes": bytes, "format": format, "devices": rows }))
        }
        _ => Err(format!("unknown command: {cmd}")),
    }
}
