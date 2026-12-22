use crate::analysis::analyze;
use crate::library::library;
use crate::model::Project;
use crate::numbering::{self, Mode};
use crate::{
    blocks, csv, dxf, examples, pdf, render, reports, revisions, sample, store, Error, Result,
};
use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::Instant;

fn arg<T: DeserializeOwned>(args: &Value, key: &str) -> Result<Option<T>> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => serde_json::from_value(v.clone())
            .map(Some)
            .map_err(|e| Error::invalid(key, format!("{key}: {e}"))),
    }
}

fn req<T: DeserializeOwned>(args: &Value, key: &str) -> Result<T> {
    arg(args, key)?.ok_or_else(|| Error::required(key))
}

fn project(args: &Value) -> Result<Project> {
    let v = args
        .get("project")
        .cloned()
        .ok_or_else(|| Error::required("project"))?;
    store::from_value(v)
}

fn state(args: &Value) -> Result<Project> {
    let v = args
        .get("state")
        .cloned()
        .ok_or_else(|| Error::required("state"))?;
    store::from_value(v)
}

fn path(args: &Value, key: &str) -> Result<PathBuf> {
    let p: String = req(args, key)?;
    if p.trim().is_empty() {
        return Err(Error::required(key));
    }
    let p = PathBuf::from(p);
    store::absolute(&p)?;
    Ok(p)
}

fn ms(t: Instant) -> f64 {
    (t.elapsed().as_secs_f64() * 1e5).round() / 100.0
}

fn lang(args: &Value) -> String {
    arg::<String>(args, "lang")
        .ok()
        .flatten()
        .filter(|l| l == "de")
        .unwrap_or_else(|| "en".into())
}

fn page_index(p: &Project, id: &str) -> Result<usize> {
    p.pages
        .iter()
        .position(|pg| pg.id == id)
        .ok_or_else(|| Error::not_found("page", id))
}

pub fn pdf_bytes(p: &Project, pages: Option<&[String]>, lang: &str) -> Result<(Vec<u8>, usize)> {
    let ctx = analyze(p);
    let idx: Vec<usize> = match pages {
        Some(ids) if !ids.is_empty() => ids
            .iter()
            .map(|id| page_index(p, id))
            .collect::<Result<_>>()?,
        _ => (0..p.pages.len()).collect(),
    };
    if idx.is_empty() {
        return Err(Error::new("no_pages", "the project has no pages"));
    }
    let items: Vec<_> = idx
        .iter()
        .map(|&i| render::page_items(&ctx, i, lang))
        .collect();
    Ok((pdf::write(&items, &p.name), idx.len()))
}

pub fn dxf_name(p: &Project, i: usize) -> String {
    let base: String = p
        .name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let num: String = p.pages[i]
        .number
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let base = if base.trim_matches('_').is_empty() {
        "openschema".to_string()
    } else {
        base
    };
    format!("{base}-page-{:03}-{num}.dxf", i + 1)
}

pub fn run(cmd: &str, args: &Value) -> Result<Value> {
    match cmd {
        "info" => Ok(json!({
            "version": env!("CARGO_PKG_VERSION"),
            "format": crate::model::FORMAT,
            "format_version": crate::model::VERSION,
            "extension": store::EXT,
            "symbols": library().symbols.len(),
            "components": library().components.len(),
            "reports": reports::KINDS,
        })),
        "library" => Ok(library().to_json()),
        "new_project" => {
            let name: String = arg(args, "name")?.unwrap_or_default();
            Ok(serde_json::to_value(sample::blank(&name)).unwrap())
        }
        "sample" => Ok(serde_json::to_value(sample::demo()).unwrap()),
        "generate" => {
            let pages: usize = arg(args, "pages")?.unwrap_or(10);
            let wires: usize = arg(args, "wires_per_page")?.unwrap_or(100);
            if pages == 0 || pages > 2000 || !(4..=1000).contains(&wires) {
                return Err(Error::invalid(
                    "pages",
                    "pages 1..2000, wires_per_page 4..1000",
                ));
            }
            Ok(serde_json::to_value(crate::bench::generate(pages, wires)).unwrap())
        }
        "open" => {
            let p = path(args, "path")?;
            let t = Instant::now();
            let project = store::load(&p)?;
            let altered = revisions::altered(&project);
            Ok(
                json!({ "project": project, "path": p, "ms": ms(t), "backup_exists": store::backup_path(&p).is_file(), "altered_revisions": altered }),
            )
        }
        "save" => {
            let p = path(args, "path")?;
            let project = project(args)?;
            let s = store::save(&p, &project)?;
            Ok(json!({ "path": s.path, "bytes": s.bytes, "backup": s.backup }))
        }
        "analyze" => {
            let project = project(args)?;
            let t = Instant::now();
            let ctx = analyze(&project);
            let took = ms(t);
            let mut v = ctx.to_json(arg(args, "nets")?.unwrap_or(false));
            v["ms"] = json!(took);
            if let Some(pid) = arg::<String>(args, "page")? {
                if let Ok(i) = page_index(&project, &pid) {
                    v["items"] = json!(render::page_items_opt(&ctx, i, &lang(args), false));
                    v["page"] = json!(pid);
                }
            }
            Ok(v)
        }
        "number" => {
            let mut project = project(args)?;
            let mode = match arg::<String>(args, "mode")?.as_deref() {
                None | Some("all") => Mode::All,
                Some("new") => Mode::New,
                Some(m) => return Err(Error::invalid("mode", format!("unknown mode {m}"))),
            };
            if let Some(cfg) = arg(args, "numbering")? {
                project.numbering = cfg;
            }
            let t = Instant::now();
            let out = numbering::number(&mut project, mode);
            Ok(json!({ "project": project, "outcome": out, "ms": ms(t) }))
        }
        "clear_numbers" => {
            let mut project = project(args)?;
            let n = numbering::clear(&mut project);
            Ok(json!({ "project": project, "cleared": n }))
        }
        "render" => {
            let project = project(args)?;
            let pid: String = req(args, "page")?;
            let i = page_index(&project, &pid)?;
            let ctx = analyze(&project);
            Ok(json!({ "items": render::page_items(&ctx, i, &lang(args)) }))
        }
        "report" => {
            let project = project(args)?;
            let kind: String = req(args, "kind")?;
            let ctx = analyze(&project);
            let t = reports::table(&ctx, &kind, &lang(args))
                .ok_or_else(|| Error::invalid("kind", format!("unknown report {kind}")))?;
            Ok(serde_json::to_value(t).unwrap())
        }
        "export_csv" => {
            let project = project(args)?;
            let kind: String = req(args, "kind")?;
            let p = path(args, "path")?;
            let ctx = analyze(&project);
            let t = reports::table(&ctx, &kind, &lang(args))
                .ok_or_else(|| Error::invalid("kind", format!("unknown report {kind}")))?;
            let data = csv::write(&t, arg(args, "raw")?.unwrap_or(false));
            store::write_export(
                &p,
                data.as_bytes(),
                arg(args, "overwrite")?.unwrap_or(false),
            )?;
            Ok(json!({ "path": p, "rows": t.rows.len(), "bytes": data.len() }))
        }
        "export_pdf" => {
            let project = project(args)?;
            let p = path(args, "path")?;
            let pages: Option<Vec<String>> = arg(args, "pages")?;
            let t = Instant::now();
            let (data, n) = pdf_bytes(&project, pages.as_deref(), &lang(args))?;
            store::write_export(&p, &data, arg(args, "overwrite")?.unwrap_or(false))?;
            Ok(json!({ "path": p, "pages": n, "bytes": data.len(), "ms": ms(t) }))
        }
        "export_dxf" => {
            let project = project(args)?;
            let dir = path(args, "dir")?;
            if !dir.is_dir() {
                return Err(Error::new("not_a_folder", dir.display().to_string())
                    .with("path", dir.display().to_string()));
            }
            let pages: Option<Vec<String>> = arg(args, "pages")?;
            let overwrite = arg(args, "overwrite")?.unwrap_or(false);
            let idx: Vec<usize> = match pages.as_deref() {
                Some(ids) if !ids.is_empty() => ids
                    .iter()
                    .map(|id| page_index(&project, id))
                    .collect::<Result<_>>()?,
                _ => (0..project.pages.len()).collect(),
            };
            let t = Instant::now();
            let ctx = analyze(&project);
            let names: Vec<PathBuf> = idx
                .iter()
                .map(|&i| dir.join(dxf_name(&project, i)))
                .collect();
            if !overwrite {
                if let Some(e) = names.iter().find(|n| n.exists()) {
                    return Err(Error::new("exists", format!("{} exists", e.display()))
                        .with("path", e.display().to_string()));
                }
            }
            let mut bytes = 0;
            let lang = lang(args);
            for (k, &i) in idx.iter().enumerate() {
                let title = format!("{} / {}", project.name, project.pages[i].number);
                let data = dxf::write(&render::page_items(&ctx, i, &lang), &title);
                bytes += data.len();
                store::write_export(&names[k], &data, true)?;
            }
            Ok(json!({ "files": names, "bytes": bytes, "ms": ms(t) }))
        }
        "blocks_list" => {
            let mut l = blocks::list(&blocks::dir())?;
            l.blocks.splice(0..0, examples::blocks(&lang(args)));
            Ok(serde_json::to_value(l).unwrap())
        }
        "block_make" => {
            let project = project(args)?;
            let page: String = req(args, "page")?;
            let b = blocks::make(&project, &page, &req(args, "selection")?)?;
            Ok(serde_json::to_value(b).unwrap())
        }
        "block_insert" => {
            let mut project = project(args)?;
            let page: String = req(args, "page")?;
            let b: blocks::Block = req(args, "block")?;
            let r = blocks::insert(&mut project, &page, &b, req(args, "x")?, req(args, "y")?)?;
            Ok(json!({ "project": project, "inserted": r }))
        }
        "block_preview" => {
            let mut project = project(args)?;
            let page: String = req(args, "page")?;
            let b: blocks::Block = req(args, "block")?;
            let r = blocks::insert(&mut project, &page, &b, 0.0, 0.0)?;
            Ok(json!({ "inserted": r }))
        }
        "block_save" => {
            let b: blocks::Block = req(args, "block")?;
            let overwrite = arg(args, "overwrite")?.unwrap_or(false);
            let b = blocks::save(&blocks::dir(), &b, overwrite)?;
            Ok(json!({ "id": b.id, "name": b.name }))
        }
        "block_delete" => {
            let id: String = req(args, "id")?;
            blocks::delete(&blocks::dir(), &id)?;
            Ok(json!({ "id": id }))
        }
        "block_import" => {
            let mut b = blocks::read(&path(args, "path")?)?;
            if b.name.trim().is_empty() {
                return Err(Error::new("invalid_block", "block without name")
                    .with("detail", "block without name"));
            }
            b.id.clear();
            let overwrite = arg(args, "overwrite")?.unwrap_or(false);
            let b = blocks::save(&blocks::dir(), &b, overwrite)?;
            Ok(json!({ "id": b.id, "name": b.name }))
        }
        "block_export" => {
            let p = path(args, "path")?;
            let b: blocks::Block = req(args, "block")?;
            blocks::export(&p, &b, arg(args, "overwrite")?.unwrap_or(false))?;
            Ok(json!({ "path": p }))
        }
        "freeze" => {
            let text = |k: &str| arg::<String>(args, k).map(|v| v.unwrap_or_default());
            let r = revisions::freeze(
                &project(args)?,
                &text("index")?,
                &text("date")?,
                &text("name")?,
                &text("note")?,
            )?;
            Ok(json!({ "revision": r }))
        }
        "compare" => {
            let (old, new) = (state(args)?, project(args)?);
            let c = revisions::compare(&analyze(&old), &analyze(&new), &lang(args));
            Ok(json!({ "summary": revisions::summary(&c), "changes": c }))
        }
        "export_changes" => {
            let (old, new) = (state(args)?, project(args)?);
            let p = path(args, "path")?;
            let pages = revisions::compare_pages(
                &analyze(&old),
                &analyze(&new),
                &req(args, "revision")?,
                &lang(args),
                arg(args, "marks")?.unwrap_or(true),
            );
            let data = pdf::write(&pages, &new.name);
            store::write_export(&p, &data, arg(args, "overwrite")?.unwrap_or(false))?;
            Ok(json!({ "path": p, "pages": pages.len(), "bytes": data.len() }))
        }
        _ => Err(Error::new("unknown_command", format!("unknown command {cmd}")).with("cmd", cmd)),
    }
}

pub fn dispatch(cmd: &str, args: &Value) -> std::result::Result<Value, String> {
    run(cmd, args).map_err(|e| e.to_json())
}

pub fn is_project_file(p: &Path) -> bool {
    p.extension().map(|e| e == store::EXT).unwrap_or(false)
}
