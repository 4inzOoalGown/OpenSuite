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
        /// GTIN (EAN-13 or EAN-8); a wrong check digit is refused
        #[arg(long)]
        gtin: Option<String>,
    },
    /// Find an article by barcode, GTIN/EAN or number, as a scanner would
    Scan { code: String },
    /// Check an EAN-13/EAN-8, or complete 12 or 7 digits with the check digit
    Ean { code: String },
    /// List suppliers
    Suppliers,
    /// Add a supplier
    AddSupplier {
        name: String,
        #[arg(long, default_value = "")]
        contact: String,
        /// Our customer number at this supplier
        #[arg(long, default_value = "")]
        customer_number: String,
        #[arg(long, default_value = "")]
        notes: String,
    },
    /// Record the supplier article number and price of an article at a supplier
    SupplierPrice {
        number: String,
        supplier: String,
        #[arg(long, default_value = "")]
        supplier_number: String,
        #[arg(long)]
        price: Option<String>,
        #[arg(long, default_value = "CHF")]
        currency: String,
        /// Price date, YYYY-MM-DD (required with --price)
        #[arg(long)]
        date: Option<String>,
    },
    /// Purchase orders
    #[command(subcommand)]
    Order(OrderCmd),
    /// Copy a datasheet or image into the data folder and attach it to an article
    Attach {
        number: String,
        file: PathBuf,
        /// datasheet, image or other (default: from the file type)
        #[arg(long)]
        kind: Option<String>,
        #[arg(long, default_value = "")]
        note: String,
    },
    /// List the attachments of an article
    Attachments { number: String },
    /// Remove an attachment (only the copy in the data folder is deleted)
    Detach { id: i64 },
    /// Check the SHA-256 of every attachment copy
    VerifyAttachments,
    /// Inventory report: value_location, value_category, low, movements, slow, or pdf (all sections)
    Report {
        kind: String,
        /// Write a file into this folder instead of printing CSV
        #[arg(long)]
        dir: Option<PathBuf>,
        /// Start of the movement period, YYYY-MM-DD (default: 30 days back)
        #[arg(long)]
        from: Option<String>,
        /// End of the movement period, YYYY-MM-DD, inclusive (default: today)
        #[arg(long)]
        to: Option<String>,
        /// Slow movers: no issue in this many days
        #[arg(long, default_value_t = 180)]
        days: i64,
        #[arg(long, default_value = "en")]
        lang: String,
        #[arg(long, default_value = ",")]
        delimiter: String,
    },
    /// List label templates
    Templates,
    /// Write a PDF label sheet for articles with a label template (NUMBER or NUMBER*COPIES)
    Labels {
        template: String,
        #[arg(long)]
        dir: PathBuf,
        /// Leave this many labels empty at the start of the first sheet
        #[arg(long, default_value_t = 0)]
        skip: usize,
        #[arg(long, default_value = "en")]
        lang: String,
        #[arg(required = true)]
        numbers: Vec<String>,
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
    /// Write a label (svg, png = QR code, code128_png = Code128 barcode, ean_png = EAN barcode of the GTIN) for an article into a folder
    Label {
        number: String,
        #[arg(long)]
        dir: PathBuf,
        #[arg(long, default_value = "svg")]
        format: String,
        #[arg(long, default_value = "62x29")]
        size: String,
        /// Add a Code128 barcode (set C for an even number of digits, otherwise set B) below the QR code (svg)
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

#[derive(Subcommand)]
enum OrderCmd {
    /// Create a draft order for a supplier
    New {
        supplier: String,
        #[arg(long, default_value = "CHF")]
        currency: String,
        #[arg(long, default_value = "")]
        reference: String,
    },
    /// Add a line to a draft order
    Line {
        order: String,
        number: String,
        qty: String,
        /// Unit price (default: the supplier price in the order currency)
        #[arg(long)]
        price: Option<String>,
    },
    /// Mark a draft order as ordered
    Send { order: String },
    /// Receive goods: NUMBER=QTY per article, booked into stock in one transaction
    Receive {
        order: String,
        /// Location code to book into
        #[arg(long)]
        to: String,
        /// Allow receiving more than ordered
        #[arg(long)]
        confirm_over: bool,
        #[arg(long, default_value = "")]
        reference: String,
        #[arg(required = true)]
        lines: Vec<String>,
    },
    /// Cancel an order (its history is kept)
    Cancel {
        order: String,
        #[arg(long, default_value = "")]
        note: String,
    },
    /// List orders
    List {
        /// Only ordered and partially received orders
        #[arg(long)]
        open: bool,
    },
    /// Show an order with its lines and history
    Show { order: String },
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
    fn supplier(&self, name: &str) -> anyhow::Result<i64> {
        let v = self.call("list_suppliers", json!({}))?;
        v.as_array()
            .into_iter()
            .flatten()
            .find(|s| {
                s["name"]
                    .as_str()
                    .is_some_and(|c| c.eq_ignore_ascii_case(name))
            })
            .and_then(|s| s["id"].as_i64())
            .with_context(|| format!("supplier {name} not found"))
    }
    fn order(&self, number: &str) -> anyhow::Result<Value> {
        let v = self.call("orders", json!({}))?;
        let id = v
            .as_array()
            .into_iter()
            .flatten()
            .find(|o| {
                o["number"]
                    .as_str()
                    .is_some_and(|c| c.eq_ignore_ascii_case(number))
            })
            .and_then(|o| o["id"].as_i64())
            .with_context(|| format!("order {number} not found"))?;
        self.call("order", json!({ "id": id }))
    }
}

fn date_arg(s: &Option<String>, end: bool) -> anyhow::Result<Option<i64>> {
    match s {
        None => Ok(None),
        Some(d) => match openparts_core::date_ms(d) {
            Some(ms) => Ok(Some(if end { ms + 86_400_000 } else { ms })),
            None => bail!("{d}: expected a date as YYYY-MM-DD"),
        },
    }
}

fn print_order(v: &Value) {
    let o = &v["order"];
    println!(
        "{} {} {} {} total {}",
        o["number"].as_str().unwrap_or(""),
        o["supplier"].as_str().unwrap_or(""),
        o["status"].as_str().unwrap_or(""),
        o["currency"].as_str().unwrap_or(""),
        money(&o["total"])
    );
    for l in v["lines"].as_array().into_iter().flatten() {
        println!(
            "  {:<16} {:<30} ordered {:>8} received {:>8} {} {}",
            l["number"].as_str().unwrap_or(""),
            l["name"]
                .as_str()
                .unwrap_or("")
                .chars()
                .take(30)
                .collect::<String>(),
            num(&l["qty"]),
            num(&l["received"]),
            l["unit"].as_str().unwrap_or(""),
            if l["unit_price"].is_null() {
                "no price".to_string()
            } else {
                money(&l["unit_price"])
            }
        );
    }
    for e in v["events"].as_array().into_iter().flatten() {
        println!(
            "  {} {} {}",
            openparts_core::iso(e["at"].as_i64().unwrap_or(0)),
            e["kind"].as_str().unwrap_or(""),
            e["note"].as_str().unwrap_or("")
        );
    }
}

fn money(v: &Value) -> String {
    v.as_f64()
        .map(|f| format!("{f:.2}"))
        .unwrap_or_else(|| "-".into())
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
            let text = if args == "-" {
                let mut s = String::new();
                std::io::Read::read_to_string(&mut std::io::stdin(), &mut s)?;
                s
            } else {
                args
            };
            let args: Value = serde_json::from_str(&text).context("ipc arguments must be JSON")?;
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
            gtin,
        } => {
            let loc = match location {
                Some(l) => Some(ctx.location(&l)?),
                None => None,
            };
            let a = ctx.call(
                "save_article",
                json!({ "article": { "number": number, "name": name, "unit": unit, "category": category, "location_id": loc,
                    "min_stock": min_stock, "price": price, "currency": currency, "gtin": gtin } }),
            )?;
            println!(
                "article {} added (id {})",
                a["number"].as_str().unwrap_or(""),
                a["id"]
            );
        }
        Cmd::Scan { code } => {
            let v = ctx.call("scan", json!({ "code": code }))?;
            if v.is_null() {
                bail!("no article with barcode, GTIN or number {code}");
            }
            print_articles(&json!([v]));
        }
        Cmd::Ean { code } => {
            let digits: String = code.chars().filter(|c| !matches!(c, ' ' | '-')).collect();
            if digits.len() == 12 || digits.len() == 7 {
                let v = ctx.call("ean_complete", json!({ "body": digits }))?;
                println!("{}", v["code"].as_str().unwrap_or(""));
            } else {
                let v = ctx.call("ean_check", json!({ "code": digits }))?;
                println!(
                    "{} is a valid {}",
                    v["code"].as_str().unwrap_or(""),
                    if v["kind"] == "ean8" {
                        "EAN-8"
                    } else {
                        "EAN-13"
                    }
                );
            }
        }
        Cmd::Suppliers => {
            let v = ctx.call("list_suppliers", json!({}))?;
            println!(
                "{:<30} {:<24} {:<16} ARTICLES",
                "NAME", "CONTACT", "CUSTOMER NO."
            );
            for s in v.as_array().into_iter().flatten() {
                println!(
                    "{:<30} {:<24} {:<16} {}",
                    s["name"].as_str().unwrap_or(""),
                    s["contact"].as_str().unwrap_or(""),
                    s["customer_number"].as_str().unwrap_or(""),
                    s["articles"]
                );
            }
        }
        Cmd::AddSupplier {
            name,
            contact,
            customer_number,
            notes,
        } => {
            let v = ctx.call(
                "save_supplier",
                json!({ "supplier": { "name": name, "contact": contact, "customer_number": customer_number, "notes": notes } }),
            )?;
            println!("supplier {name} added (id {})", v["id"]);
        }
        Cmd::SupplierPrice {
            number,
            supplier,
            supplier_number,
            price,
            currency,
            date,
        } => {
            let a = ctx.article(&number)?;
            let s = ctx.supplier(&supplier)?;
            let existing = ctx.call(
                "supplier_articles",
                json!({ "article_id": a.id, "supplier_id": s }),
            )?;
            let id = existing.get(0).and_then(|x| x["id"].as_i64());
            ctx.call(
                "save_supplier_article",
                json!({ "item": { "id": id, "article_id": a.id, "supplier_id": s, "supplier_number": supplier_number,
                    "price": price, "currency": currency, "price_date": date } }),
            )?;
            println!("{number} at {supplier} saved");
        }
        Cmd::Order(oc) => match oc {
            OrderCmd::New {
                supplier,
                currency,
                reference,
            } => {
                let s = ctx.supplier(&supplier)?;
                let v = ctx.call(
                    "save_order",
                    json!({ "order": { "supplier_id": s, "currency": currency, "reference": reference } }),
                )?;
                println!("{}", v["number"].as_str().unwrap_or(""));
            }
            OrderCmd::Line {
                order,
                number,
                qty,
                price,
            } => {
                let o = ctx.order(&order)?;
                let a = ctx.article(&number)?;
                ctx.call(
                    "save_order_line",
                    json!({ "line": { "order_id": o["order"]["id"], "article_id": a.id, "qty": qty, "unit_price": price } }),
                )?;
                println!("{qty} {} {number} added to {order}", a.unit);
            }
            OrderCmd::Send { order } => {
                let o = ctx.order(&order)?;
                ctx.call(
                    "order_status",
                    json!({ "id": o["order"]["id"], "status": "ordered" }),
                )?;
                println!("{order} ordered");
            }
            OrderCmd::Receive {
                order,
                to,
                confirm_over,
                reference,
                lines,
            } => {
                let o = ctx.order(&order)?;
                let loc = ctx.location(&to)?;
                let mut list = vec![];
                for l in &lines {
                    let (n, q) = l
                        .split_once('=')
                        .with_context(|| format!("{l}: expected NUMBER=QTY"))?;
                    let line = o["lines"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .find(|x| {
                            x["number"]
                                .as_str()
                                .is_some_and(|c| c.eq_ignore_ascii_case(n))
                        })
                        .with_context(|| format!("{n} is not on order {order}"))?;
                    list.push(json!({ "line_id": line["id"], "qty": q, "location_id": loc }));
                }
                let v = ctx.call(
                    "receive_order",
                    json!({ "order_id": o["order"]["id"], "lines": list, "confirm_over": confirm_over, "reference": reference }),
                )?;
                println!(
                    "{} movements booked; {order} is now {}",
                    v["movements"].as_array().map_or(0, |m| m.len()),
                    v["order"]["status"].as_str().unwrap_or("")
                );
            }
            OrderCmd::Cancel { order, note } => {
                let o = ctx.order(&order)?;
                ctx.call(
                    "order_status",
                    json!({ "id": o["order"]["id"], "status": "cancelled", "note": note }),
                )?;
                println!("{order} cancelled");
            }
            OrderCmd::List { open } => {
                let v = ctx.call("orders", json!({ "open": open }))?;
                println!(
                    "{:<14} {:<24} {:<10} {:>6} {:>10} TOTAL",
                    "NUMBER", "SUPPLIER", "STATUS", "LINES", "OPEN QTY"
                );
                for o in v.as_array().into_iter().flatten() {
                    println!(
                        "{:<14} {:<24} {:<10} {:>6} {:>10} {} {}",
                        o["number"].as_str().unwrap_or(""),
                        o["supplier"].as_str().unwrap_or(""),
                        o["status"].as_str().unwrap_or(""),
                        o["lines"],
                        num(&o["open_qty"]),
                        o["currency"].as_str().unwrap_or(""),
                        money(&o["total"])
                    );
                }
            }
            OrderCmd::Show { order } => print_order(&ctx.order(&order)?),
        },
        Cmd::Attach {
            number,
            file,
            kind,
            note,
        } => {
            let a = ctx.article(&number)?;
            let v = ctx.call(
                "add_attachment",
                json!({ "article_id": a.id, "path": file, "kind": kind, "note": note }),
            )?;
            println!(
                "attachment {} copied as {} (sha256 {})",
                v["id"],
                v["stored"].as_str().unwrap_or(""),
                v["sha256"].as_str().unwrap_or("")
            );
        }
        Cmd::Attachments { number } => {
            let a = ctx.article(&number)?;
            let v = ctx.call("attachments", json!({ "article_id": a.id }))?;
            for x in v.as_array().into_iter().flatten() {
                println!(
                    "{:>5} {:<10} {:>10} {}  {}",
                    x["id"],
                    x["kind"].as_str().unwrap_or(""),
                    x["size"],
                    x["sha256"].as_str().unwrap_or(""),
                    x["name"].as_str().unwrap_or("")
                );
            }
        }
        Cmd::Detach { id } => {
            let v = ctx.call("remove_attachment", json!({ "id": id }))?;
            println!(
                "attachment {id} removed; the copy {} was deleted",
                v["stored"].as_str().unwrap_or("")
            );
        }
        Cmd::VerifyAttachments => {
            let v = ctx.call("verify_attachments", json!({}))?;
            println!(
                "{} checked, {} missing, {} changed",
                v["checked"], v["missing"], v["changed"]
            );
            if v["ok"] != json!(true) {
                bail!("attachment verification failed");
            }
        }
        Cmd::Report {
            kind,
            dir,
            from,
            to,
            days,
            lang,
            delimiter,
        } => {
            let mut args = json!({ "kind": kind, "days": days, "lang": lang, "delimiter": delimiter,
                "from_ms": date_arg(&from, false)?, "to_ms": date_arg(&to, true)? });
            match (kind.as_str(), dir) {
                ("pdf", Some(dir)) => {
                    args["format"] = json!("pdf");
                    args["dir"] = json!(dir);
                    let v = ctx.call("export_report", args)?;
                    println!("{}", v["path"].as_str().unwrap_or(""));
                }
                ("pdf", None) => bail!("the PDF report needs --dir"),
                (_, Some(dir)) => {
                    args["format"] = json!("csv");
                    args["dir"] = json!(dir);
                    let v = ctx.call("export_report", args)?;
                    println!(
                        "{} rows written to {}",
                        v["rows"],
                        v["path"].as_str().unwrap_or("")
                    );
                }
                (_, None) => {
                    let v = ctx.call("report_csv", args)?;
                    print!("{}", v["text"].as_str().unwrap_or(""));
                }
            }
        }
        Cmd::Templates => {
            let v = ctx.call("label_templates", json!({}))?;
            for t in v.as_array().into_iter().flatten() {
                println!(
                    "{:>3}  {:<40} {} x {} mm  {}  {} dpi",
                    t["id"],
                    t["name"].as_str().unwrap_or(""),
                    num(&t["width"]),
                    num(&t["height"]),
                    t["code"].as_str().unwrap_or(""),
                    t["dpi"]
                );
            }
        }
        Cmd::Labels {
            template,
            dir,
            skip,
            lang,
            numbers,
        } => {
            let v = ctx.call("label_templates", json!({}))?;
            let t = v
                .as_array()
                .into_iter()
                .flatten()
                .find(|t| {
                    t["name"]
                        .as_str()
                        .is_some_and(|n| n.eq_ignore_ascii_case(&template))
                        || t["id"].as_i64().is_some_and(|i| template.parse() == Ok(i))
                })
                .with_context(|| format!("label template {template} not found"))?;
            let mut items = vec![];
            for n in &numbers {
                let (num, copies) = match n.rsplit_once('*') {
                    Some((a, c)) => (
                        a,
                        c.parse::<usize>()
                            .with_context(|| format!("{n}: copies must be a number"))?,
                    ),
                    None => (n.as_str(), 1),
                };
                items.push(json!({ "id": ctx.article(num)?.id, "copies": copies }));
            }
            let v = ctx.call(
                "export_labels",
                json!({ "template_id": t["id"], "items": items, "skip": skip, "lang": lang, "dir": dir }),
            )?;
            for p in v["problems"].as_array().into_iter().flatten() {
                eprintln!(
                    "{}: {}",
                    p["number"].as_str().unwrap_or(""),
                    p["message"].as_str().unwrap_or("")
                );
            }
            println!(
                "{} labels written to {}",
                v["labels"],
                v["path"].as_str().unwrap_or("")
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
