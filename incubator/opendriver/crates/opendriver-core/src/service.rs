use crate::text::Lang;
use crate::{collect, export, now, Mode};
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
            let inv = collect(&mode(args), lang(args))?;
            serde_json::to_value(inv).map_err(|e| e.to_string())
        }
        "export" => {
            let format = args.get("format").and_then(Value::as_str).unwrap_or("json");
            let inv = collect(&mode(args), lang(args))?;
            let content = export::render(&inv, format)?;
            let dir = data.join("exports");
            std::fs::create_dir_all(&dir)
                .map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
            let (path, overwrite) = match args
                .get("path")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
            {
                Some(p) => (
                    PathBuf::from(p.trim()),
                    args.get("overwrite").and_then(Value::as_bool) == Some(true),
                ),
                None => (export::default_path(data, format, now()), false),
            };
            let bytes = export::write_new(&path, &content, overwrite)?;
            Ok(
                json!({ "path": path, "bytes": bytes, "format": format, "devices": inv.devices.len() }),
            )
        }
        _ => Err(format!("unknown command: {cmd}")),
    }
}
