use anyhow::{bail, Context};
use clap::{Parser, Subcommand};
use openparts_core::service;
use serde_json::{json, Value};
use std::path::PathBuf;

/// Parts and spare-parts inventory with an append-only stock journal
#[derive(Parser)]
#[command(name = "openparts", version)]
struct Cli {
    /// Folder that holds openparts.sqlite
    #[arg(long, env = "OPENPARTS_DATA", global = true)]
    data: Option<PathBuf>,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// List articles with their stock
    List {
        /// Search text
        #[arg(long, short)]
        query: Option<String>,
        /// Only articles below their minimum stock
        #[arg(long)]
        low: bool,
        #[arg(long)]
        json: bool,
    },
    /// Add a storage location
    AddLocation {
        code: String,
        #[arg(long, default_value = "")]
        name: String,
    },
    /// Add an article
    AddArticle {
        number: String,
        name: String,
        #[arg(long, default_value = "pcs")]
        unit: String,
        #[arg(long)]
        category: Option<String>,
        /// Default storage location (code)
        #[arg(long)]
        location: Option<String>,
        #[arg(long)]
        min_stock: Option<String>,
        #[arg(long)]
        price: Option<String>,
        #[arg(long, default_value = "CHF")]
        currency: String,
    },
    /// Book goods in
    Receive {
        number: String,
        qty: String,
        #[arg(long)]
        to: String,
        #[arg(long, default_value = "")]
        reference: String,
    },
    /// Book goods out
    Issue {
        number: String,
        qty: String,
        #[arg(long)]
        from: String,
        #[arg(long, default_value = "")]
        reference: String,
    },
    /// Correct the stock at a location after counting (a reason is required)
    Adjust {
        number: String,
        #[arg(long)]
        counted: String,
        #[arg(long)]
        at: String,
        #[arg(long)]
        reason: String,
    },
    /// Move stock between locations
    Transfer {
        number: String,
        qty: String,
        #[arg(long)]
        from: String,
        #[arg(long)]
        to: String,
    },
    /// Movement history of one article
    History { number: String },
    /// Compare the stock table with the movement journal and run the SQLite integrity check
    Verify,
    /// Check a CSV file, and import it with --commit (all rows or nothing)
    Import {
        file: PathBuf,
        #[arg(long)]
        commit: bool,
    },
    /// Export articles, stock or movements as CSV into a folder
    Export {
        kind: String,
        #[arg(long)]
        dir: PathBuf,
        #[arg(long, default_value = ",")]
        delimiter: String,
    },
    /// Write a label (svg, png = QR code, code128_png = Code128-B barcode) for an article into a folder
    Label {
        number: String,
        #[arg(long)]
        dir: PathBuf,
        #[arg(long, default_value = "svg")]
        format: String,
        #[arg(long, default_value = "62x29")]
        size: String,
        /// Add a Code128-B barcode below the QR code (svg)
        #[arg(long)]
        code128: bool,
    },
    /// Copy the database into a new verified backup file in a folder
    Backup {
        #[arg(long)]
        dir: PathBuf,
    },
    /// Replace the database with a verified backup (a safety copy of the current state is made first)
    Restore { file: PathBuf },
    #[command(hide = true)]
    Ipc {
        cmd: String,
        #[arg(default_value = "{}")]
        args: String,
    },
}

fn default_data() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .or_else(|| std::env::var_os("XDG_DATA_HOME"))
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("org.openecosystem.openparts")
}

struct Art {
    id: i64,
    unit: String,
}

struct Ctx {
    data: PathBuf,
}

impl Ctx {
    fn call(&self, cmd: &str, args: Value) -> anyhow::Result<Value> {
        service::run(&self.data, cmd, &args).map_err(|e| anyhow::anyhow!("{e}"))
    }
    fn article(&self, number: &str) -> anyhow::Result<Art> {
        let v = self.call("scan", json!({ "code": number }))?;
        match (v["id"].as_i64(), v["unit"].as_str()) {
            (Some(id), Some(unit)) => Ok(Art {
                id,
                unit: unit.to_string(),
            }),
            _ => bail!("article {number} not found"),
        }
    }
    fn location(&self, code: &str) -> anyhow::Result<i64> {
        let v = self.call("list_locations", json!({}))?;
        v.as_array()
            .into_iter()
            .flatten()
            .find(|l| {
                l["code"]
                    .as_str()
                    .is_some_and(|c| c.eq_ignore_ascii_case(code))
            })
            .and_then(|l| l["id"].as_i64())
            .with_context(|| format!("location {code} not found"))
    }
}

fn num(v: &Value) -> String {
    match v.as_f64() {
        Some(f) => {
            let t = format!("{f:.3}");
            t.trim_end_matches('0').trim_end_matches('.').to_string()
        }
        None => "-".into(),
    }
}

fn print_articles(v: &Value) {
    println!(
        "{:<16} {:<36} {:>12} {:<6} {:>10} LOCATION",
        "NUMBER", "NAME", "STOCK", "UNIT", "MIN"
    );
    for a in v.as_array().into_iter().flatten() {
        println!(
            "{:<16} {:<36} {:>12} {:<6} {:>10} {}{}",
            a["number"].as_str().unwrap_or(""),
            a["name"]
                .as_str()
                .unwrap_or("")
                .chars()
                .take(36)
                .collect::<String>(),
            num(&a["stock"]),
            a["unit"].as_str().unwrap_or(""),
            num(&a["min_stock"]),
            a["location"].as_str().unwrap_or(""),
            if a["low"].as_bool() == Some(true) {
                "  LOW"
            } else {
                ""
            }
        );
    }
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    let ctx = Ctx {
        data: cli.data.clone().unwrap_or_else(default_data),
    };
    match cli.cmd {
        Cmd::Ipc { cmd, args } => {
            let args: Value = serde_json::from_str(&args).context("ipc arguments must be JSON")?;
            let out = match service::dispatch(&ctx.data, &cmd, &args) {
                Ok(v) => json!({ "ok": v }),
                Err(e) => json!({ "err": e }),
            };
            println!("{out}");
        }
        Cmd::List { query, low, json } => {
            let v = ctx.call("list_articles", json!({ "q": query, "low": low }))?;
            if json {
                println!("{}", serde_json::to_string_pretty(&v)?);
            } else {
                print_articles(&v);
            }
        }
        Cmd::AddLocation { code, name } => {
            let v = ctx.call("save_location", json!({ "code": code, "name": name }))?;
            println!("location {code} added (id {})", v["id"]);
        }
        Cmd::AddArticle {
            number,
            name,
            unit,
            category,
            location,
            min_stock,
            price,
            currency,
        } => {
            let loc = match location {
                Some(l) => Some(ctx.location(&l)?),
                None => None,
            };
            let a = ctx.call(
                "save_article",
                json!({ "article": { "number": number, "name": name, "unit": unit, "category": category, "location_id": loc,
                    "min_stock": min_stock, "price": price, "currency": currency } }),
            )?;
            println!(
                "article {} added (id {})",
                a["number"].as_str().unwrap_or(""),
                a["id"]
            );
        }
        Cmd::Receive {
            number,
            qty,
            to,
            reference,
        } => {
            let a = ctx.article(&number)?;
            let v = ctx.call("move", json!({ "kind": "receipt", "article_id": a.id, "qty": qty, "to_location_id": ctx.location(&to)?, "reference": reference }))?;
            println!(
                "received {qty} {}; stock now {}",
                a.unit,
                num(&v["article"]["stock"])
            );
        }
        Cmd::Issue {
            number,
            qty,
            from,
            reference,
        } => {
            let a = ctx.article(&number)?;
            let v = ctx.call("move", json!({ "kind": "issue", "article_id": a.id, "qty": qty, "from_location_id": ctx.location(&from)?, "reference": reference }))?;
            println!(
                "issued {qty} {}; stock now {}",
                a.unit,
                num(&v["article"]["stock"])
            );
        }
        Cmd::Adjust {
            number,
            counted,
            at,
            reason,
        } => {
            let a = ctx.article(&number)?;
            let v = ctx.call("move", json!({ "kind": "adjustment", "article_id": a.id, "counted": counted, "location_id": ctx.location(&at)?, "reason": reason }))?;
            println!(
                "adjusted by {}; stock now {}",
                num(&v["movement"]["delta"]),
                num(&v["article"]["stock"])
            );
        }
        Cmd::Transfer {
            number,
            qty,
            from,
            to,
        } => {
            let a = ctx.article(&number)?;
            ctx.call("move", json!({ "kind": "transfer", "article_id": a.id, "qty": qty, "from_location_id": ctx.location(&from)?, "to_location_id": ctx.location(&to)? }))?;
            println!("moved {qty} {} from {from} to {to}", a.unit);
        }
        Cmd::History { number } => {
            let a = ctx.article(&number)?;
            let v = ctx.call("get_article", json!({ "id": a.id }))?;
            for m in v["history"].as_array().into_iter().flatten().rev() {
                println!(
                    "{}  {:<10} {:>10} {:<8} {:<8} balance {:>10}  {}",
                    openparts_core::iso(m["at"].as_i64().unwrap_or(0)),
                    m["kind"].as_str().unwrap_or(""),
                    num(&m["delta"]),
                    m["from"].as_str().unwrap_or("-"),
                    m["to"].as_str().unwrap_or("-"),
                    num(&m["balance"]),
                    m["reason"].as_str().unwrap_or("")
                );
            }
        }
        Cmd::Verify => {
            let v = ctx.call("verify", json!({}))?;
            println!("{}", serde_json::to_string_pretty(&v)?);
            if v["ok"] != json!(true) {
                bail!("verification failed");
            }
        }
        Cmd::Import { file, commit } => {
            let p = ctx.call("import_preview", json!({ "path": file }))?;
            for e in p["file_errors"].as_array().into_iter().flatten() {
                println!("file: {}", e["message"].as_str().unwrap_or(""));
            }
            for r in p["rows"].as_array().into_iter().flatten() {
                for e in r["errors"].as_array().into_iter().flatten() {
                    println!(
                        "line {}: {}",
                        r["line"],
                        e["message"].as_str().unwrap_or("")
                    );
                }
            }
            println!(
                "{} new, {} updated, {} with opening stock, {} rows with errors",
                p["create"], p["update"], p["opening_stock"], p["error_rows"]
            );
            if commit {
                let r = ctx.call("import_commit", json!({ "path": file }))?;
                println!(
                    "imported: {} created, {} updated",
                    r["created"], r["updated"]
                );
            } else {
                println!("nothing written (use --commit to import)");
            }
        }
        Cmd::Export {
            kind,
            dir,
            delimiter,
        } => {
            let v = ctx.call(
                "export_csv",
                json!({ "kind": kind, "dir": dir, "delimiter": delimiter }),
            )?;
            println!(
                "{} rows written to {}",
                v["rows"],
                v["path"].as_str().unwrap_or("")
            );
        }
        Cmd::Label {
            number,
            dir,
            format,
            size,
            code128,
        } => {
            let a = ctx.article(&number)?;
            let code = if code128 { "qr_code128" } else { "qr" };
            let v = ctx.call(
                "save_label",
                json!({ "id": a.id, "dir": dir, "format": format, "size": size, "code": code }),
            )?;
            println!("{}", v["path"].as_str().unwrap_or(""));
        }
        Cmd::Backup { dir } => {
            let v = ctx.call("backup", json!({ "dir": dir }))?;
            println!(
                "verified backup written to {} ({} articles, {} movements)",
                v["path"].as_str().unwrap_or(""),
                v["articles"],
                v["movements"]
            );
        }
        Cmd::Restore { file } => {
            let v = ctx.call("restore", json!({ "path": file }))?;
            println!(
                "restored {} articles and {} movements from {}; the previous state is in {}",
                v["articles"],
                v["movements"],
                v["from"].as_str().unwrap_or(""),
                v["safety_copy"].as_str().unwrap_or("")
            );
        }
    }
    Ok(())
}
