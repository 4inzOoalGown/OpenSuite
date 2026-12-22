use anyhow::{anyhow, Context};
use clap::{Parser, Subcommand};
use opengarage_core::export::{money, num};
use opengarage_core::{service, Date};
use serde_json::{json, Value};
use std::path::PathBuf;

/// Car and motorcycle records: fuel, services, costs, reminders (local only)
#[derive(Parser)]
#[command(name = "opengarage", version)]
struct Cli {
    /// Data folder (database and attachments)
    #[arg(long, env = "OPENGARAGE_DATA", global = true)]
    data: Option<PathBuf>,
    /// Date used as today (YYYY-MM-DD)
    #[arg(long, global = true)]
    today: Option<String>,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// List vehicles with odometer and reminder status
    Vehicles,
    /// Show maintenance reminders (all vehicles or one)
    Reminders {
        #[arg(long)]
        vehicle: Option<i64>,
    },
    /// Show running costs per year and cost per km
    Costs { vehicle: i64 },
    /// Show fuel consumption per fill (full to full)
    Consumption { vehicle: i64 },
    /// Write a CSV export, the HTML report or the PDF report
    Export {
        vehicle: i64,
        /// fuel, services, costs, odometer, parts, reminders, report (HTML) or pdf
        kind: String,
        #[arg(long, short)]
        out: Option<PathBuf>,
        #[arg(long, default_value = "en")]
        lang: String,
        /// First day of the report period (YYYY-MM-DD, pdf only)
        #[arg(long)]
        from: Option<String>,
        /// Last day of the report period (YYYY-MM-DD, pdf only)
        #[arg(long)]
        to: Option<String>,
    },
    /// Write a backup archive (database and attachments with SHA-256 manifest)
    Backup {
        out: PathBuf,
        /// Verify the archive right after writing it
        #[arg(long)]
        verify: bool,
    },
    /// Check a backup archive without restoring it
    Verify { archive: PathBuf },
    /// List documents, optionally filtered
    Documents {
        #[arg(long)]
        vehicle: Option<i64>,
        #[arg(long)]
        category: Option<String>,
        /// Text in name, original file name or note
        #[arg(long)]
        search: Option<String>,
        /// Only documents that expire within this many days (or already expired)
        #[arg(long)]
        expiring: Option<i64>,
    },
    /// Check the SHA-256 of every stored document copy (nothing is changed or deleted)
    VerifyDocuments {
        #[arg(long)]
        vehicle: Option<i64>,
    },
    /// Maintenance templates that fit a vehicle
    Templates {
        vehicle: i64,
        #[arg(long, default_value = "en")]
        lang: String,
    },
    /// Mark a maintenance item as done; records a service entry
    Done {
        item: i64,
        #[arg(long)]
        date: String,
        #[arg(long)]
        km: Option<i64>,
        /// Amount in minor units (Rappen, cents)
        #[arg(long)]
        amount: Option<i64>,
        #[arg(long, default_value = "")]
        workshop: String,
    },
    /// Postpone a maintenance item with a reason
    Postpone {
        item: i64,
        #[arg(long)]
        until: Option<String>,
        #[arg(long)]
        until_km: Option<i64>,
        #[arg(long)]
        reason: String,
    },
    /// History of a maintenance item
    History { item: i64 },
    /// Restore a backup into a new folder, or replace the current data with --replace
    Restore {
        archive: PathBuf,
        /// New or empty folder to restore into
        #[arg(long, conflicts_with = "replace")]
        into: Option<PathBuf>,
        /// Replace the current data; it is moved into a replaced-<time> folder
        #[arg(long)]
        replace: bool,
        /// Confirm --replace
        #[arg(long)]
        yes: bool,
    },
    #[command(hide = true)]
    Ipc {
        cmd: String,
        #[arg(default_value = "{}")]
        args: String,
    },
}

const APP_ID: &str = "org.openecosystem.opengarage";

fn default_data() -> PathBuf {
    let home = || std::env::var_os("HOME").map(PathBuf::from);
    let base = if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
    } else if cfg!(target_os = "macos") {
        home().map(|h| h.join("Library/Application Support"))
    } else {
        std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| home().map(|h| h.join(".local/share")))
    };
    base.unwrap_or_else(|| PathBuf::from(".")).join(APP_ID)
}

fn call(data: &std::path::Path, cmd: &str, args: Value) -> anyhow::Result<Value> {
    service::dispatch(data, cmd, &args).map_err(|e| anyhow!("{e}"))
}

fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or("")
}

fn km(v: &Value) -> String {
    v.as_i64()
        .map(|k| format!("{} km", num(k as f64, 0, "en")))
        .unwrap_or_else(|| "-".into())
}

fn print_verification(r: &Value) {
    for c in r["checks"].as_array().into_iter().flatten() {
        println!(
            "{:<8} {:<10} {}",
            s(c, "status"),
            s(c, "key"),
            s(c, "detail")
        );
    }
    if r["ok"] == true {
        println!(
            "ok: {} attachments, {} bytes, archive sha256 {}",
            r["attachments"],
            r["bytes"],
            s(r, "archive_sha256")
        );
    } else {
        for p in r["problems"].as_array().into_iter().flatten() {
            eprintln!("problem: {}", p.as_str().unwrap_or(""));
        }
    }
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    let data = cli.data.clone().unwrap_or_else(default_data);
    let today = match &cli.today {
        Some(t) => Some(Date::parse(t).ok_or_else(|| anyhow!("--today expects YYYY-MM-DD"))?),
        None => None,
    };
    let mut base = json!({});
    if let Some(t) = today {
        base["today"] = json!(t);
    }
    let with = |mut v: Value| {
        if let Some(t) = today {
            v["today"] = json!(t);
        }
        v
    };
    match cli.cmd {
        Cmd::Ipc { cmd, args } => {
            let args: Value = serde_json::from_str(&args).context("ipc arguments must be JSON")?;
            let out = match service::dispatch(&data, &cmd, &args) {
                Ok(v) => json!({ "ok": v }),
                Err(e) => json!({ "err": e.to_json() }),
            };
            println!("{out}");
        }
        Cmd::Vehicles => {
            for v in call(&data, "vehicles", base)?
                .as_array()
                .into_iter()
                .flatten()
            {
                let veh = &v["vehicle"];
                println!(
                    "{:>4}  {:<24} {:<10} {:>12}  overdue {} · due {} · soon {}",
                    veh["id"],
                    s(veh, "name"),
                    s(veh, "plate"),
                    km(&v["current_km"]),
                    v["overdue"],
                    v["due"],
                    v["soon"]
                );
            }
        }
        Cmd::Reminders { vehicle } => {
            for r in call(&data, "reminders", with(json!({ "vehicle_id": vehicle })))?
                .as_array()
                .into_iter()
                .flatten()
            {
                println!(
                    "{:<7} {:<20} {:<24} next {} ({})  due date {}  due km {}",
                    s(r, "status"),
                    s(r, "vehicle"),
                    s(r, "item"),
                    r["next_date"].as_str().unwrap_or("-"),
                    r["due_by"].as_str().unwrap_or("-"),
                    r["due_date"].as_str().unwrap_or("-"),
                    km(&r["due_km"])
                );
            }
        }
        Cmd::Costs { vehicle } => {
            let r = call(&data, "costs", json!({ "vehicle_id": vehicle }))?;
            for p in r["report"]["years"]
                .as_array()
                .into_iter()
                .flatten()
                .chain(std::iter::once(&r["report"]["all"]))
            {
                for (c, total) in p["totals"].as_object().into_iter().flatten() {
                    let cur = opengarage_core::Currency::parse(c)
                        .ok_or_else(|| anyhow!("currency {c}"))?;
                    let per = p["per_km"][c]
                        .as_f64()
                        .map(|x| format!("{} {}/km", c, num(x / 100.0, 3, "en")))
                        .unwrap_or_else(|| "cost per km unavailable".into());
                    println!(
                        "{:<6} {:>16}  {:>12}  {per}",
                        s(p, "key"),
                        money(total.as_i64().unwrap_or(0), cur, "en"),
                        km(&p["distance"])
                    );
                }
            }
        }
        Cmd::Consumption { vehicle } => {
            let r = call(&data, "consumption", json!({ "vehicle_id": vehicle }))?;
            for f in r["fills"].as_array().into_iter().flatten() {
                let unit = if s(f, "unit") == "kwh" { "kWh" } else { "l" };
                let c = f["consumption"]
                    .as_f64()
                    .map(|c| format!("{c:.2} {unit}/100 km"))
                    .unwrap_or_else(|| s(f, "reason").replace('_', " "));
                println!(
                    "{}  {:>12}  {:>8.2} {unit}  {}  {c}",
                    s(f, "date"),
                    km(&f["km"]),
                    f["quantity"].as_f64().unwrap_or(0.0) / 1000.0,
                    if f["full"] == true {
                        "full   "
                    } else {
                        "partial"
                    }
                );
            }
            for u in r["units"].as_array().into_iter().flatten() {
                let unit = if s(u, "unit") == "kwh" { "kWh" } else { "l" };
                match u["average"].as_f64() {
                    Some(a) => println!(
                        "average {a:.2} {unit}/100 km over {} and {} segments",
                        km(&u["distance"]),
                        u["segments"]
                    ),
                    None => println!(
                        "average {unit}/100 km unavailable: no complete full-to-full segment"
                    ),
                }
            }
        }
        Cmd::Export {
            vehicle,
            kind,
            out,
            lang,
            from,
            to,
        } => {
            let r = call(
                &data,
                "export",
                with(
                    json!({ "vehicle_id": vehicle, "kind": kind, "path": out, "lang": lang, "from": from, "to": to }),
                ),
            )?;
            println!(
                "{}  {} bytes  sha256 {}",
                s(&r, "path"),
                r["bytes"],
                s(&r, "sha256")
            );
        }
        Cmd::Backup { out, verify } => {
            let r = call(&data, "backup", json!({ "path": out, "verify": verify }))?;
            println!(
                "{}  {} bytes  {} files",
                s(&r, "path"),
                r["size"],
                r["manifest"]["files"].as_array().map_or(0, |a| a.len())
            );
            for w in r["warnings"].as_array().into_iter().flatten() {
                eprintln!("warning: {}", w.as_str().unwrap_or(""));
            }
            if verify {
                print_verification(&r["verification"]);
                if r["verification"]["ok"] != true {
                    std::process::exit(2);
                }
            }
        }
        Cmd::Verify { archive } => {
            let r = call(&data, "verify_backup", json!({ "path": archive }))?;
            print_verification(&r);
            if r["ok"] != true {
                std::process::exit(2);
            }
        }
        Cmd::Documents {
            vehicle,
            category,
            search,
            expiring,
        } => {
            let r = call(
                &data,
                "find_documents",
                with(
                    json!({ "vehicle_id": vehicle, "category": category, "q": search, "expiring_within": expiring }),
                ),
            )?;
            for d in r.as_array().into_iter().flatten() {
                println!(
                    "{:>4}  {:<4} {:<12} {:<32} expires {:<10}  {}",
                    d["id"],
                    d["vehicle_id"],
                    s(d, "category"),
                    s(d, "name"),
                    d["expires"].as_str().unwrap_or("-"),
                    &s(d, "sha256")[..12.min(s(d, "sha256").len())]
                );
            }
        }
        Cmd::VerifyDocuments { vehicle } => {
            let r = call(&data, "verify_documents", json!({ "vehicle_id": vehicle }))?;
            for d in r["documents"].as_array().into_iter().flatten() {
                if d["ok"] != true {
                    eprintln!("{}: {} ({})", s(d, "problem"), s(d, "name"), s(d, "stored"));
                }
            }
            println!(
                "{} documents checked: {} ok, {} missing, {} changed",
                r["checked"], r["ok"], r["missing"], r["changed"]
            );
            if r["ok"] != r["checked"] {
                std::process::exit(2);
            }
        }
        Cmd::Templates { vehicle, lang } => {
            for t in call(
                &data,
                "templates",
                json!({ "vehicle_id": vehicle, "lang": lang }),
            )?
            .as_array()
            .into_iter()
            .flatten()
            {
                println!(
                    "{:<14} {:<34} {:>9} {:>4}  {}",
                    s(t, "key"),
                    s(t, "name"),
                    km(&t["interval_km"]),
                    t["interval_months"]
                        .as_i64()
                        .map(|m| format!("{m} mo"))
                        .unwrap_or_else(|| "-".into()),
                    if t["exists"] == true { "exists" } else { "" }
                );
            }
        }
        Cmd::Done {
            item,
            date,
            km: k,
            amount,
            workshop,
        } => {
            let r = call(
                &data,
                "complete_item",
                json!({ "item_id": item, "date": date, "km": k, "amount": amount, "workshop": workshop }),
            )?;
            println!(
                "service {} recorded: {} on {}",
                r["service"]["id"],
                s(&r["service"], "title"),
                s(&r["service"], "date")
            );
        }
        Cmd::Postpone {
            item,
            until,
            until_km,
            reason,
        } => {
            let today = today.unwrap_or_else(Date::today_utc);
            let r = call(
                &data,
                "postpone_item",
                json!({ "item_id": item, "date": today, "until_date": until, "until_km": until_km, "reason": reason }),
            )?;
            println!(
                "postponed until {} {}",
                r["until_date"].as_str().unwrap_or("-"),
                km(&r["until_km"])
            );
        }
        Cmd::History { item } => {
            let r = call(&data, "item_history", with(json!({ "item_id": item })))?;
            let rem = &r["reminder"];
            println!(
                "{}: {} · next {} ({})",
                s(&r["item"], "name"),
                s(rem, "status"),
                rem["next_date"].as_str().unwrap_or("-"),
                rem["due_by"].as_str().unwrap_or("-")
            );
            for e in r["entries"].as_array().into_iter().flatten() {
                match s(e, "type") {
                    "done" => println!(
                        "{}  done       {:>12}  {}",
                        s(e, "date"),
                        km(&e["km"]),
                        s(e, "title")
                    ),
                    "postponed" => println!(
                        "{}  postponed  until {} {}  {}",
                        s(e, "date"),
                        e["until_date"].as_str().unwrap_or("-"),
                        km(&e["until_km"]),
                        s(e, "reason")
                    ),
                    _ => println!(
                        "{}  start      {:>12}",
                        e["date"].as_str().unwrap_or("-"),
                        km(&e["km"])
                    ),
                }
            }
        }
        Cmd::Restore {
            archive,
            into,
            replace,
            yes,
        } => {
            let r = match (into, replace) {
                (Some(t), false) => call(
                    &data,
                    "restore",
                    json!({ "path": archive, "mode": "new", "target": t }),
                )?,
                (None, true) => {
                    if !yes {
                        return Err(anyhow!(
                            "--replace moves the current data aside; add --yes to confirm"
                        ));
                    }
                    call(
                        &data,
                        "restore",
                        json!({ "path": archive, "mode": "replace", "confirm": true }),
                    )?
                }
                _ => return Err(anyhow!("choose --into <new folder> or --replace --yes")),
            };
            println!("restored into {}", s(&r, "data"));
            if let Some(k) = r["kept"].as_str() {
                println!("previous data kept in {k}");
            }
        }
    }
    Ok(())
}
