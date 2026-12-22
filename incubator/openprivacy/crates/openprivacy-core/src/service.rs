use crate::change::{self, journal_path, read_journal, Registry};
use crate::text::{Lang, Tx};
use crate::{backend, collect, export, now, snapshot, Mode};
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
        "host_os": crate::host_os(),
        "version": env!("CARGO_PKG_VERSION"),
        "journal": journal_path(data),
    })
}

fn setting_arg(args: &Value, tx: &Tx) -> Result<change::Setting, String> {
    let id = args.get("setting").and_then(Value::as_str).unwrap_or("");
    change::find(&change::catalog(), id)
        .cloned()
        .ok_or_else(|| tx.f("chg.unknown_setting", &[("id", id)]))
}

fn outcome(data: &Path, o: &change::Outcome) -> Result<Value, String> {
    let mut v = to_value(o)?;
    if let Some(e) = &o.entry {
        if let Err(e) = snapshot::record(data, &e.setting) {
            v["snapshot_error"] = json!(e);
        }
    }
    Ok(v)
}

fn snapshots(data: &Path, cmd: &str, args: &Value) -> Result<Value, String> {
    let l = lang(args);
    if !matches!(mode(args), Mode::Live) {
        return Err(Tx(l).t("snap.fixture"));
    }
    let text = |k: &str| args.get(k).and_then(Value::as_str).unwrap_or("");
    match cmd {
        "snapshot_check" => to_value(&snapshot::check(data)?),
        "snapshot_compare" => to_value(&snapshot::compare(data, text("from"), text("to"), l)?),
        "snapshot_list" => snapshot::overview(data),
        _ => Err(format!("unknown command: {cmd}")),
    }
}

fn to_value<T: serde::Serialize>(v: &T) -> Result<Value, String> {
    serde_json::to_value(v).map_err(|e| e.to_string())
}

pub fn change_list(data: &Path, lang: Lang) -> Value {
    let tx = Tx(lang);
    let b = backend(lang);
    let reg: Result<&dyn Registry, String> = b.registry();
    let settings: Vec<Value> = change::catalog()
        .iter()
        .map(|s| match &reg {
            Ok(r) => json!({ "setting": s.id, "plan": change::plan(*r, s, &tx) }),
            Err(_) => json!({
                "setting": s.id,
                "title": tx.t(&format!("{}.title", s.id)),
                "key": s.key,
                "name": s.name,
                "doc": s.doc,
                "plan": null,
            }),
        })
        .collect();
    json!({
        "available": reg.is_ok(),
        "simulated": matches!(b, crate::Backend::Simulated(_)),
        "reason": reg.err(),
        "journal": journal_path(data),
        "settings": settings,
    })
}

fn change(data: &Path, cmd: &str, args: &Value) -> Result<Value, String> {
    let l = lang(args);
    let tx = Tx(l);
    let jp = journal_path(data);
    if cmd == "change_list" {
        return Ok(change_list(data, l));
    }
    if cmd == "change_journal" {
        let mut j = read_journal(&jp)?;
        j.entries.reverse();
        return Ok(json!({ "journal": jp, "entries": j.entries }));
    }
    let b = backend(l);
    let reg = b.registry()?;
    match cmd {
        "change_plan" => to_value(&change::plan(reg, &setting_arg(args, &tx)?, &tx)),
        "change_apply" => {
            let approve = args.get("approve").and_then(Value::as_str).unwrap_or("");
            let id = match args.get("setting").and_then(Value::as_str) {
                Some(s) if !s.is_empty() => s.to_string(),
                _ => approve
                    .rsplit_once('-')
                    .map(|(s, _)| s.to_string())
                    .unwrap_or_default(),
            };
            let s = setting_arg(&json!({ "setting": id }), &tx)?;
            outcome(data, &change::apply(reg, &jp, &s, approve, &tx, now())?)
        }
        "change_restore" => {
            let entry = args.get("entry").and_then(Value::as_str).unwrap_or("");
            let force = args.get("force").and_then(Value::as_bool) == Some(true);
            outcome(
                data,
                &change::restore(reg, &jp, &change::catalog(), entry, force, &tx, now())?,
            )
        }
        _ => Err(format!("unknown command: {cmd}")),
    }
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
            Ok(json!({ "path": path, "bytes": bytes, "format": format, "items": inv.items.len() }))
        }
        c if c.starts_with("change_") => change(data, c, args),
        c if c.starts_with("snapshot_") => snapshots(data, c, args),
        _ => Err(format!("unknown command: {cmd}")),
    }
}
