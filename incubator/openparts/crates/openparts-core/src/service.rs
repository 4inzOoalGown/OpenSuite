use crate::catalog::{self, Filter};
use crate::csvio::{self, ExportKind};
use crate::stock::{self, Kind, MoveFilter, MoveInput};
use crate::{
    attachments, backup, code128, db, ean, labels, now_ms, picking, purchasing, reports, sheets,
    stamp, stocktake, Error, Result,
};
use base64::Engine;
use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

fn arg<T: DeserializeOwned>(args: &Value, key: &str) -> Result<Option<T>> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => serde_json::from_value(v.clone())
            .map(Some)
            .map_err(|e| Error::invalid(key, format!("{key}: {e}"))),
    }
}

fn with_code128(args: &Value) -> Result<bool> {
    match arg::<String>(args, "code")?.as_deref() {
        None | Some("qr") => Ok(false),
        Some("qr_code128") => Ok(true),
        Some(c) => Err(Error::invalid("code", format!("unknown label code {c}"))),
    }
}

fn data_png(bytes: &[u8]) -> String {
    format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    )
}

fn need<T: DeserializeOwned>(args: &Value, key: &str) -> Result<T> {
    arg(args, key)?.ok_or_else(|| Error::required(key))
}

fn path_arg(args: &Value, key: &str) -> Result<PathBuf> {
    let p: String = need(args, key)?;
    let p = p.trim();
    if p.is_empty() {
        return Err(Error::required(key));
    }
    Ok(PathBuf::from(p))
}

fn delimiter(args: &Value) -> Result<u8> {
    match arg::<String>(args, "delimiter")?.as_deref() {
        None | Some(",") => Ok(b','),
        Some(";") => Ok(b';'),
        Some("\t") => Ok(b'\t'),
        Some(d) => Err(Error::invalid(
            "delimiter",
            format!("unsupported delimiter {d}"),
        )),
    }
}

pub fn info(data: &Path) -> Result<Value> {
    let c = db::open(data)?;
    let t = stock::totals(&c)?;
    Ok(json!({
        "version": env!("CARGO_PKG_VERSION"),
        "database": db::path(data).display().to_string(),
        "schema": db::SCHEMA,
        "totals": t,
        "label_sizes": labels::SIZES.iter().map(|s| json!({ "id": s.id, "w": s.w, "h": s.h })).collect::<Vec<_>>(),
    }))
}

pub fn dispatch(data: &Path, cmd: &str, args: &Value) -> std::result::Result<Value, String> {
    run(data, cmd, args).map_err(|e| e.to_json())
}

pub fn run(data: &Path, cmd: &str, args: &Value) -> Result<Value> {
    let v = match cmd {
        "info" => info(data)?,
        "list_articles" => {
            let c = db::open(data)?;
            let f = Filter {
                q: arg(args, "q")?.unwrap_or_default(),
                category: arg(args, "category")?,
                location_id: arg(args, "location_id")?,
                supplier_id: arg(args, "supplier_id")?,
                low: arg(args, "low")?.unwrap_or(false),
                archived: arg(args, "archived")?.unwrap_or(false),
            };
            json!(catalog::list_articles(&c, &f)?)
        }
        "get_article" => {
            let c = db::open(data)?;
            let id: i64 = need(args, "id")?;
            let limit: i64 = arg(args, "limit")?.unwrap_or(500);
            json!({
                "article": catalog::get_article(&c, id)?,
                "stock": stock::by_location(&c, id)?,
                "history": stock::history(&c, id, limit)?,
            })
        }
        "save_article" => {
            let mut c = db::open(data)?;
            json!(catalog::save_article(
                &mut c,
                args.get("article").unwrap_or(args)
            )?)
        }
        "set_archived" => {
            let c = db::open(data)?;
            json!(catalog::set_archived(
                &c,
                need(args, "id")?,
                need(args, "archived")?
            )?)
        }
        "delete_article" => {
            let mut c = db::open(data)?;
            catalog::delete_article(&mut c, need(args, "id")?)?;
            Value::Null
        }
        "list_locations" => json!(catalog::list_locations(&db::open(data)?)?),
        "save_location" => {
            let c = db::open(data)?;
            json!({ "id": catalog::save_location(&c, args.get("location").unwrap_or(args))? })
        }
        "delete_location" => {
            let mut c = db::open(data)?;
            catalog::delete_location(&mut c, need(args, "id")?)?;
            Value::Null
        }
        "list_suppliers" => json!(catalog::list_suppliers(&db::open(data)?)?),
        "save_supplier" => {
            let c = db::open(data)?;
            json!({ "id": catalog::save_supplier(&c, args.get("supplier").unwrap_or(args))? })
        }
        "delete_supplier" => {
            let c = db::open(data)?;
            catalog::delete_supplier(&c, need(args, "id")?)?;
            Value::Null
        }
        "categories" => json!(catalog::categories(&db::open(data)?)?),
        "move" => {
            let mut c = db::open(data)?;
            let m = MoveInput::from_json(args.get("movement").unwrap_or(args))?;
            let rec = stock::record(&mut c, &m)?;
            json!({ "movement": rec, "article": catalog::get_article(&c, m.article_id)?, "stock": stock::by_location(&c, m.article_id)? })
        }
        "movements" => {
            let c = db::open(data)?;
            let kind = match arg::<String>(args, "kind")? {
                Some(k) => Some(
                    Kind::parse(&k)
                        .ok_or_else(|| Error::invalid("kind", format!("unknown kind {k}")))?,
                ),
                None => None,
            };
            json!(stock::movements(
                &c,
                &MoveFilter {
                    article_id: arg(args, "article_id")?,
                    location_id: arg(args, "location_id")?,
                    kind,
                    limit: arg(args, "limit")?,
                }
            )?)
        }
        "low_stock" => {
            let c = db::open(data)?;
            json!(catalog::list_articles(
                &c,
                &Filter {
                    low: true,
                    ..Default::default()
                }
            )?)
        }
        "verify" => json!(stock::verify(&db::open(data)?)?),
        "scan" => {
            let c = db::open(data)?;
            let code: String = need(args, "code")?;
            json!(catalog::find_code(&c, &code)?)
        }
        "label" => {
            let c = db::open(data)?;
            let a = catalog::get_article(&c, need(args, "id")?)?;
            let size =
                labels::size(&arg::<String>(args, "size")?.unwrap_or_else(|| "62x29".into()))?;
            let png = labels::png(&labels::payload(&a), 8)?;
            let want = with_code128(args)?;
            let enc = want.then(|| code128::encode(&labels::payload(&a)));
            let bars = enc.as_ref().and_then(|r| r.as_ref().ok());
            let info = match bars {
                Some(b) => {
                    let m = labels::module_mm(size, b);
                    json!({
                        "text": b.text,
                        "set": b.set.to_string(),
                        "values": b.values,
                        "check": b.check,
                        "modules": b.modules.len(),
                        "module_mm": (m * 1000.0).round() / 1000.0,
                        "narrow": m < code128::MIN_MODULE_MM,
                        "png": data_png(&labels::code128_png(b, 2)?),
                    })
                }
                None => Value::Null,
            };
            let err = match &enc {
                Some(Err(e)) => json!({ "code": e.code, "message": e.message, "params": e.params }),
                _ => Value::Null,
            };
            json!({
                "content": labels::payload(&a),
                "size": size.id,
                "code": if want { "qr_code128" } else { "qr" },
                "svg": labels::svg(&a, size, bars)?,
                "png": data_png(&png),
                "code128": info,
                "code128_error": err,
            })
        }
        "save_label" => {
            let c = db::open(data)?;
            let a = catalog::get_article(&c, need(args, "id")?)?;
            let dir = path_arg(args, "dir")?;
            let format: String = arg(args, "format")?.unwrap_or_else(|| "svg".into());
            let size =
                labels::size(&arg::<String>(args, "size")?.unwrap_or_else(|| "62x29".into()))?;
            let bars = if with_code128(args)? {
                Some(code128::encode(&labels::payload(&a))?)
            } else {
                None
            };
            let mut stem = labels::file_stem(&a);
            let (bytes, ext) = match format.as_str() {
                "svg" => (labels::svg(&a, size, bars.as_ref())?.into_bytes(), "svg"),
                "png" => (
                    labels::png(&labels::payload(&a), arg(args, "module_px")?.unwrap_or(10))?,
                    "png",
                ),
                "code128_png" => {
                    let b = match bars {
                        Some(b) => b,
                        None => code128::encode(&labels::payload(&a))?,
                    };
                    stem.push_str("-code128");
                    (
                        labels::code128_png(&b, arg(args, "module_px")?.unwrap_or(3))?,
                        "png",
                    )
                }
                "ean_png" => {
                    let g = a.gtin.as_deref().ok_or_else(|| {
                        Error::new("no_gtin", format!("{} has no GTIN", a.number))
                            .with("number", a.number.clone())
                    })?;
                    stem.push_str("-ean");
                    (
                        labels::ean_png(
                            &crate::ean::encode(g)?,
                            arg(args, "module_px")?.unwrap_or(3),
                        )?,
                        "png",
                    )
                }
                f => {
                    return Err(Error::invalid(
                        "format",
                        format!("unknown label format {f}"),
                    ))
                }
            };
            let p = csvio::write_new(&dir, &stem, ext, &bytes)?;
            json!({ "path": p.display().to_string(), "bytes": bytes.len() })
        }
        "import_preview" => {
            let c = db::open(data)?;
            json!(csvio::preview(&c, &path_arg(args, "path")?)?)
        }
        "import_commit" => {
            let mut c = db::open(data)?;
            json!(csvio::commit(&mut c, &path_arg(args, "path")?)?)
        }
        "export_csv" => {
            let c = db::open(data)?;
            let k: String = need(args, "kind")?;
            let kind = ExportKind::parse(&k)
                .ok_or_else(|| Error::invalid("kind", format!("unknown export {k}")))?;
            let (p, rows) = csvio::export(&c, kind, &path_arg(args, "dir")?, delimiter(args)?)?;
            json!({ "path": p.display().to_string(), "rows": rows })
        }
        "backup" => {
            let c = db::open(data)?;
            json!(backup::backup(&c, data, &path_arg(args, "dir")?)?)
        }
        "restore" => json!(backup::restore(data, &path_arg(args, "path")?)?),
        _ => return run2(data, cmd, args),
    };
    Ok(v)
}

fn lang(args: &Value) -> Result<String> {
    Ok(match arg::<String>(args, "lang")?.as_deref() {
        Some("de") => "de".into(),
        _ => "en".into(),
    })
}

fn report_params(args: &Value) -> Result<reports::Params> {
    let now = arg::<i64>(args, "now")?.unwrap_or_else(now_ms);
    let to = arg::<i64>(args, "to_ms")?.unwrap_or(now);
    Ok(reports::Params {
        from: arg::<i64>(args, "from_ms")?.unwrap_or(to - 30 * 86_400_000),
        to,
        days: arg::<i64>(args, "days")?.unwrap_or(180),
        now,
        offset_min: arg::<i64>(args, "offset_min")?
            .unwrap_or(0)
            .clamp(-14 * 60, 14 * 60),
        lang: lang(args)?,
    })
}

fn order_filter(args: &Value) -> Result<purchasing::OrderFilter> {
    Ok(purchasing::OrderFilter {
        status: arg(args, "status")?,
        article_id: arg(args, "article_id")?,
        supplier_id: arg(args, "supplier_id")?,
        open: arg(args, "open")?.unwrap_or(false),
    })
}

fn run2(data: &Path, cmd: &str, args: &Value) -> Result<Value> {
    let v = match cmd {
        "ean_check" => {
            let code: String = need(args, "code")?;
            let (k, g) = ean::validate(&code)?;
            json!({ "kind": k, "code": g })
        }
        "ean_complete" => json!({ "code": ean::complete(&need::<String>(args, "body")?)? }),
        "supplier_articles" => json!(purchasing::supplier_articles(
            &db::open(data)?,
            arg(args, "article_id")?,
            arg(args, "supplier_id")?
        )?),
        "save_supplier_article" => {
            let mut c = db::open(data)?;
            json!(purchasing::save_supplier_article(
                &mut c,
                args.get("item").unwrap_or(args)
            )?)
        }
        "delete_supplier_article" => {
            purchasing::delete_supplier_article(&db::open(data)?, need(args, "id")?)?;
            Value::Null
        }
        "orders" => json!(purchasing::list_orders(
            &db::open(data)?,
            &order_filter(args)?
        )?),
        "order" => json!(purchasing::detail(&db::open(data)?, need(args, "id")?)?),
        "save_order" => {
            let mut c = db::open(data)?;
            json!(purchasing::save_order(
                &mut c,
                args.get("order").unwrap_or(args)
            )?)
        }
        "save_order_line" => {
            let mut c = db::open(data)?;
            json!(purchasing::save_line(
                &mut c,
                args.get("line").unwrap_or(args)
            )?)
        }
        "delete_order_line" => {
            let mut c = db::open(data)?;
            purchasing::delete_line(&mut c, need(args, "id")?)?;
            Value::Null
        }
        "order_status" => {
            let mut c = db::open(data)?;
            json!(purchasing::set_status(
                &mut c,
                need(args, "id")?,
                &need::<String>(args, "status")?,
                &arg::<String>(args, "note")?.unwrap_or_default()
            )?)
        }
        "receive_order" => {
            let mut c = db::open(data)?;
            json!(purchasing::receive_json(&mut c, args)?)
        }
        "attachments" => json!(attachments::list(
            &db::open(data)?,
            arg(args, "article_id")?
        )?),
        "add_attachment" => {
            let mut c = db::open(data)?;
            json!(attachments::add(
                &mut c,
                data,
                need(args, "article_id")?,
                &path_arg(args, "path")?,
                arg::<String>(args, "kind")?.as_deref(),
                &arg::<String>(args, "note")?.unwrap_or_default()
            )?)
        }
        "remove_attachment" => {
            let mut c = db::open(data)?;
            json!(attachments::remove(&mut c, data, need(args, "id")?)?)
        }
        "verify_attachments" => json!(attachments::verify(
            &db::open(data)?,
            data,
            arg(args, "article_id")?
        )?),
        "attachment_path" => json!(
            attachments::path(&db::open(data)?, data, need(args, "id")?)?
                .display()
                .to_string()
        ),
        "attachment_data" => {
            let (a, b) = attachments::read(&db::open(data)?, data, need(args, "id")?)?;
            json!({
                "name": a.name,
                "mime": attachments::mime(&a.name),
                "data": format!(
                    "data:{};base64,{}",
                    attachments::mime(&a.name),
                    base64::engine::general_purpose::STANDARD.encode(&b)
                ),
            })
        }
        "label_templates" => json!(sheets::list(&db::open(data)?)?),
        "save_label_template" => json!(sheets::save(
            &db::open(data)?,
            args.get("template").unwrap_or(args)
        )?),
        "delete_label_template" => {
            sheets::delete(&db::open(data)?, need(args, "id")?)?;
            Value::Null
        }
        "render_labels" => {
            let c = db::open(data)?;
            let t = sheets::get(&c, need(args, "template_id")?)?;
            let items = sheets::items_from_json(&c, args)?;
            json!(sheets::render(
                &t,
                &items,
                arg(args, "skip")?.unwrap_or(0),
                &lang(args)?,
                arg(args, "outline")?.unwrap_or(false)
            )?)
        }
        "export_labels" => {
            let c = db::open(data)?;
            let t = sheets::get(&c, need(args, "template_id")?)?;
            let items = sheets::items_from_json(&c, args)?;
            let (bytes, n, problems) =
                sheets::pdf_bytes(&t, &items, arg(args, "skip")?.unwrap_or(0), &lang(args)?)?;
            let p = csvio::write_new(
                &path_arg(args, "dir")?,
                &format!("openparts-labels-{}", stamp(now_ms())),
                "pdf",
                &bytes,
            )?;
            json!({ "path": p.display().to_string(), "bytes": bytes.len(), "labels": n, "problems": problems })
        }
        "save_png" => {
            let raw: String = need(args, "data")?;
            let b64 = raw.strip_prefix("data:image/png;base64,").unwrap_or(&raw);
            let bytes = base64::engine::general_purpose::STANDARD
                .decode(b64.trim())
                .map_err(|_| Error::invalid("data", "data: not base64"))?;
            if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
                return Err(Error::invalid("data", "data: not a PNG image"));
            }
            let stem: String = arg::<String>(args, "stem")?
                .unwrap_or_else(|| "openparts-labels".into())
                .chars()
                .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
                .take(80)
                .collect();
            let stem = if stem.is_empty() {
                "openparts-labels".into()
            } else {
                stem
            };
            let p = csvio::write_new(&path_arg(args, "dir")?, &stem, "png", &bytes)?;
            json!({ "path": p.display().to_string(), "bytes": bytes.len() })
        }
        "report" => {
            let c = db::open(data)?;
            let p = report_params(args)?;
            match need::<String>(args, "kind")?.as_str() {
                "value_location" => json!(reports::value_by(&c, true)?),
                "value_category" => json!(reports::value_by(&c, false)?),
                "low" => json!(reports::low(&c)?),
                "movements" => json!(reports::movements(&c, p.from, p.to)?),
                "slow" => json!(reports::slow(&c, p.days, p.now)?),
                k => return Err(Error::invalid("kind", format!("unknown report {k}"))),
            }
        }
        "report_csv" => {
            let c = db::open(data)?;
            let (text, rows) = reports::csv_text(
                &c,
                &need::<String>(args, "kind")?,
                &report_params(args)?,
                delimiter(args)?,
            )?;
            json!({ "text": text.trim_start_matches('\u{feff}'), "rows": rows })
        }
        "export_report" => {
            let c = db::open(data)?;
            let p = report_params(args)?;
            let dir = path_arg(args, "dir")?;
            match arg::<String>(args, "format")?.as_deref().unwrap_or("csv") {
                "pdf" => {
                    let path = reports::export_pdf(&c, &p, &dir)?;
                    json!({ "path": path.display().to_string() })
                }
                "csv" => {
                    let (path, rows) = reports::export_csv(
                        &c,
                        &need::<String>(args, "kind")?,
                        &p,
                        &dir,
                        delimiter(args)?,
                    )?;
                    json!({ "path": path.display().to_string(), "rows": rows })
                }
                f => return Err(Error::invalid("format", format!("unknown format {f}"))),
            }
        }
        _ => return run3(data, cmd, args),
    };
    Ok(v)
}

fn run3(data: &Path, cmd: &str, args: &Value) -> Result<Value> {
    let out = || -> Result<crate::picking::Output> {
        Ok(crate::picking::Output {
            pdf: match arg::<String>(args, "format")?.as_deref() {
                Some("pdf") => true,
                None | Some("csv") => false,
                Some(f) => return Err(Error::invalid("format", format!("unknown format {f}"))),
            },
            dir: path_arg(args, "dir")?,
            lang: lang(args)?,
            delimiter: delimiter(args)?,
            offset_min: arg::<i64>(args, "offset_min")?
                .unwrap_or(0)
                .clamp(-14 * 60, 14 * 60),
        })
    };
    if !cmd.contains("pick_li") && !cmd.contains("stocktake") {
        return Err(
            Error::new("unknown_command", format!("unknown command {cmd}")).with("command", cmd),
        );
    }
    let mut c = db::open(data)?;
    let id = || need::<i64>(args, "id");
    let written =
        |(p, rows): (PathBuf, usize)| json!({ "path": p.display().to_string(), "rows": rows });
    Ok(match cmd {
        "pick_lists" => json!(picking::list(&c)?),
        "pick_list" => json!(picking::detail(&c, id()?)?),
        "save_pick_list" => {
            json!(picking::save(&mut c, args.get("list").unwrap_or(args))?)
        }
        "add_pick_line" => json!(picking::add_line(&mut c, args)?),
        "set_pick_line" => json!(picking::set_line(&mut c, args)?),
        "delete_pick_line" => json!(picking::delete_line(&mut c, id()?)?),
        "copy_pick_list" => json!(picking::copy(
            &mut c,
            id()?,
            &need::<String>(args, "name")?
        )?),
        "close_pick_list" => json!(picking::close(&mut c, id()?)?),
        "delete_pick_list" => {
            picking::delete(&mut c, id()?)?;
            Value::Null
        }
        "take_pick_list" => json!(picking::book(&mut c, args, false, &lang(args)?)?),
        "return_pick_list" => json!(picking::book(&mut c, args, true, &lang(args)?)?),
        "order_pick_list" => json!(picking::order_missing(&mut c, id()?)?),
        "export_pick_list" => written(picking::export(&c, id()?, &out()?)?),
        "stocktakes" => json!(stocktake::list(&c)?),
        "stocktake" => json!(stocktake::detail(&c, id()?)?),
        "new_stocktake" => json!(stocktake::create(
            &mut c,
            args.get("stocktake").unwrap_or(args)
        )?),
        "set_stocktake_blind" => json!(stocktake::set_blind(&c, id()?, need(args, "blind")?)?),
        "count_stocktake" => json!(stocktake::count(&mut c, args)?),
        "clear_stocktake_count" => json!(stocktake::clear(&mut c, need(args, "line_id")?)?),
        "recount_stocktake" => json!(stocktake::set_recount(
            &mut c,
            need(args, "line_id")?,
            need(args, "recount")?
        )?),
        "confirm_stocktake" => json!(stocktake::confirm(
            &mut c,
            id()?,
            &need::<Vec<i64>>(args, "lines")?,
            need(args, "confirmed")?
        )?),
        "book_stocktake" => json!(stocktake::book(&mut c, id()?, &lang(args)?)?),
        "delete_stocktake" => {
            stocktake::delete(&mut c, id()?)?;
            Value::Null
        }
        "export_stocktake" => written(stocktake::export(&c, id()?, &out()?)?),
        _ => {
            return Err(
                Error::new("unknown_command", format!("unknown command {cmd}"))
                    .with("command", cmd),
            )
        }
    })
}
