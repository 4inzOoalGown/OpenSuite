use crate::calc::{evaluate, Kind, Request, DIGITS_DEFAULT, LIST_MAX, LIST_MIN};
use crate::calcs::{self, GROUPS};
use crate::project::{write_atomic, write_new, ComparisonInput, EntryInput, Store};
use crate::study::{self, SweepRequest, Variant};
use crate::text::tr;
use crate::{now_secs, pdf, Lang};
use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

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

fn lang(args: &Value) -> Lang {
    args.get("lang")
        .and_then(|v| v.as_str())
        .and_then(Lang::parse)
        .unwrap_or_default()
}

fn digits(args: &Value) -> u32 {
    args.get("digits")
        .and_then(|v| v.as_u64())
        .map(|d| d as u32)
        .unwrap_or(DIGITS_DEFAULT)
}

pub fn catalog(lang: Lang) -> Value {
    let groups: Vec<Value> = GROUPS
        .iter()
        .map(|g| {
            let calcs: Vec<Value> = calcs::CALCS
                .iter()
                .filter(|c| c.group == *g)
                .map(|c| {
                    let inputs: Vec<Value> = c
                        .inputs
                        .iter()
                        .map(|i| {
                            let (kind, options) = match i.kind {
                                Kind::Number => ("number", vec![]),
                                Kind::List => ("list", vec![]),
                                Kind::Choice(o) => (
                                    "choice",
                                    o.iter().map(|x| json!({ "id": x, "label": tr(lang, &format!("choice.{x}")) })).collect(),
                                ),
                            };
                            json!({
                                "key": i.key,
                                "sym": i.sym,
                                "label": tr(lang, i.name),
                                "kind": kind,
                                "dim": i.dim.key(),
                                "units": i.dim.units().iter().map(|u| u.sym).collect::<Vec<_>>(),
                                "unit": i.unit,
                                "default_unit": i.default_unit,
                                "rule": i.rule,
                                "modes": i.modes,
                                "when": i.when.map(|(k, v)| json!({ "key": k, "values": v })),
                                "options": options,
                                "example": i.example,
                            })
                        })
                        .collect();
                    json!({
                        "id": c.id,
                        "group": c.group,
                        "title": tr(lang, &format!("calc.{}", c.id)),
                        "desc": tr(lang, &format!("desc.{}", c.id)),
                        "modes": c.modes.iter().map(|m| json!({
                            "id": m,
                            "label": if c.modes.len() > 1 { tr(lang, &format!("mode.{}.{m}", c.id)) } else { "" },
                        })).collect::<Vec<_>>(),
                        "inputs": inputs,
                        "outputs": c.outputs.iter().map(|o| json!({ "key": o.key, "sym": o.sym, "label": tr(lang, o.name), "final": o.fin })).collect::<Vec<_>>(),
                    })
                })
                .collect();
            json!({ "id": g, "label": tr(lang, &format!("group.{g}")), "calcs": calcs })
        })
        .collect();
    json!({
        "groups": groups,
        "variants": { "min": study::VARIANTS_MIN, "max": study::VARIANTS_MAX },
        "points": { "min": study::POINTS_MIN, "max": study::POINTS_MAX, "default": study::POINTS_DEFAULT },
        "list": { "min": LIST_MIN, "max": LIST_MAX },
        "not_available": [tr(lang, "na.cable"), tr(lang, "na.protection")],
        "not_available_title": tr(lang, "na.title"),
        "disclaimer": tr(lang, "disclaimer"),
    })
}

pub fn calculate(args: &Value) -> Result<Value> {
    let req: Request =
        serde_json::from_value(args.clone()).map_err(|e| format!("invalid request: {e}"))?;
    let def = calcs::find(&req.calc).ok_or_else(|| format!("unknown calculation {}", req.calc))?;
    Ok(json!(evaluate(def, &req, lang(args), digits(args))))
}

pub fn sweep(args: &Value) -> Result<study::Sweep> {
    let req: SweepRequest =
        serde_json::from_value(args.clone()).map_err(|e| format!("invalid request: {e}"))?;
    let def = calcs::find(&req.base.calc)
        .ok_or_else(|| format!("unknown calculation {}", req.base.calc))?;
    study::sweep(def, &req, lang(args), digits(args))
}

pub fn compare(args: &Value) -> Result<Value> {
    let calc: String = need(args, "calc")?;
    let def = calcs::find(&calc).ok_or_else(|| format!("unknown calculation {calc}"))?;
    let mode: String = arg(args, "mode")?.unwrap_or_default();
    let variants: Vec<Variant> = need(args, "variants")?;
    study::compare(def, &mode, &variants, lang(args), digits(args)).map(|c| json!(c))
}

fn check_target(path: &Path, ext: &str, overwrite: bool) -> Result<()> {
    if path.as_os_str().is_empty() {
        return Err("path: missing".into());
    }
    if path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case(ext))
        != Some(true)
    {
        return Err(format!("the file name must end with .{ext}"));
    }
    if path.is_dir() {
        return Err(format!("{} is a folder", path.display()));
    }
    if path.exists() && !overwrite {
        return Err(format!("exists: {}", path.display()));
    }
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    if !parent.is_dir() {
        return Err(format!("the folder {} does not exist", parent.display()));
    }
    Ok(())
}

pub fn export_csv(args: &Value) -> Result<Value> {
    let path: PathBuf = need(args, "path")?;
    check_target(&path, "csv", false)?;
    let s = sweep(args)?;
    if let Some(e) = s.errors.first() {
        return Err(e.message.clone());
    }
    let text = study::csv(&s, lang(args));
    write_new(&path, text.as_bytes()).map_err(|e| {
        if e.kind() == std::io::ErrorKind::AlreadyExists {
            format!("exists: {}", path.display())
        } else {
            format!("cannot write {}: {e}", path.display())
        }
    })?;
    Ok(json!({ "path": path, "bytes": text.len(), "rows": s.rows.len() }))
}

pub fn export_pdf(data: &Path, args: &Value) -> Result<Value> {
    let store = Store::new(data);
    let p = store.get(&need::<String>(args, "project")?)?;
    let entry: Option<String> = arg(args, "entry")?;
    let comparison: Option<String> = arg(args, "comparison")?;
    let only = match (&entry, &comparison) {
        (_, Some(c)) => pdf::Scope::Comparison(c),
        (Some(e), None) => pdf::Scope::Entry(e),
        _ => pdf::Scope::Project,
    };
    let path: PathBuf = need(args, "path")?;
    let overwrite = arg::<bool>(args, "overwrite")?.unwrap_or(false);
    check_target(&path, "pdf", overwrite)?;
    let r = pdf::render(&p, only, lang(args), digits(args), now_secs())?;
    write_atomic(&path, &r.bytes).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    Ok(json!({ "path": path, "bytes": r.bytes.len(), "pages": r.pages }))
}

pub fn dispatch(data: &Path, cmd: &str, args: &Value) -> Result<Value> {
    let store = Store::new(data);
    Ok(match cmd {
        "catalog" => catalog(lang(args)),
        "calculate" => calculate(args)?,
        "projects" => {
            let (ok, broken) = store.list()?;
            json!({ "projects": ok, "broken": broken })
        }
        "project_create" => json!(store.create(&need::<String>(args, "name")?)?),
        "project_get" => json!(store.get(&need::<String>(args, "id")?)?),
        "project_update" => {
            let name: Option<String> = arg(args, "name")?;
            let notes: Option<String> = arg(args, "notes")?;
            json!(store.update(
                &need::<String>(args, "id")?,
                name.as_deref(),
                notes.as_deref()
            )?)
        }
        "project_duplicate" => {
            let name: Option<String> = arg(args, "name")?;
            json!(store.duplicate(&need::<String>(args, "id")?, name.as_deref())?)
        }
        "project_delete" => {
            store.delete(&need::<String>(args, "id")?)?;
            Value::Null
        }
        "entry_save" => {
            let e: EntryInput = need(args, "entry")?;
            let (p, id) = store.save_entry(&need::<String>(args, "project")?, e)?;
            json!({ "project": p, "id": id })
        }
        "entry_duplicate" => {
            let name: Option<String> = arg(args, "name")?;
            let (p, id) = store.duplicate_entry(
                &need::<String>(args, "project")?,
                &need::<String>(args, "id")?,
                name.as_deref(),
            )?;
            json!({ "project": p, "id": id })
        }
        "entry_delete" => json!(store.delete_entry(
            &need::<String>(args, "project")?,
            &need::<String>(args, "id")?
        )?),
        "sweep" => json!(sweep(args)?),
        "compare" => compare(args)?,
        "comparison_save" => {
            let c: ComparisonInput = need(args, "comparison")?;
            let (p, id) = store.save_comparison(&need::<String>(args, "project")?, c)?;
            json!({ "project": p, "id": id })
        }
        "comparison_delete" => json!(store.delete_comparison(
            &need::<String>(args, "project")?,
            &need::<String>(args, "id")?
        )?),
        "export_csv" => export_csv(args)?,
        "export_pdf" => export_pdf(data, args)?,
        other => return Err(format!("unknown command {other}")),
    })
}
