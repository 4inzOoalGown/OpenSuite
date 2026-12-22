use anyhow::{anyhow, bail, Context};
use clap::{Parser, Subcommand};
use opencalc_core::calc::{evaluate, Kind, Outcome, Request};
use opencalc_core::{calcs, num, project::Store, service, text::tr, Lang};
use serde_json::{json, Map, Value};
use std::path::PathBuf;

/// Transparent electrical engineering calculations with every step shown
#[derive(Parser)]
#[command(name = "opencalc", version)]
struct Cli {
    /// Folder for projects
    #[arg(long, env = "OPENCALC_DATA", hide = true, global = true)]
    data: Option<PathBuf>,
    /// Language of the output: en or de
    #[arg(long, default_value = "en", global = true)]
    lang: String,
    /// Significant digits of the final results (2 to 8)
    #[arg(long, default_value_t = 4, global = true)]
    digits: u32,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// List the available calculations with their inputs
    List,
    /// Run a calculation, for example: opencalc calc ohm --mode I U=230V R=4.7kOhm
    Calc {
        id: String,
        #[arg(long)]
        mode: Option<String>,
        /// Print the full result as JSON
        #[arg(long)]
        json: bool,
        /// KEY=VALUE[UNIT]; repeat a list key (R=100 R=220) for several values
        values: Vec<String>,
    },
    /// Manage projects
    #[command(subcommand)]
    Project(ProjectCmd),
    #[command(hide = true)]
    Ipc {
        cmd: String,
        #[arg(default_value = "{}")]
        args: String,
    },
}

#[derive(Subcommand)]
enum ProjectCmd {
    /// List projects
    List,
    /// Create a project
    New { name: String },
    /// Show the calculations of a project
    Show { id: String },
    /// Add a calculation to a project
    Add {
        id: String,
        calc: String,
        #[arg(long)]
        name: String,
        #[arg(long)]
        mode: Option<String>,
        #[arg(long, default_value = "")]
        notes: String,
        values: Vec<String>,
    },
    /// Export a project, or one calculation of it, as PDF
    Export {
        id: String,
        #[arg(long, short)]
        out: PathBuf,
        #[arg(long)]
        entry: Option<String>,
        /// Replace an existing file
        #[arg(long)]
        force: bool,
    },
}

fn default_data() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .or_else(|| std::env::var_os("XDG_DATA_HOME"))
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("OpenCalc")
}

fn split_value(
    def: &opencalc_core::calc::InputDef,
    raw: &str,
    lang: Lang,
) -> anyhow::Result<Value> {
    let s = raw.trim();
    let idx: Vec<usize> = s.char_indices().map(|(i, _)| i).chain([s.len()]).collect();
    for &i in idx.iter().rev() {
        let (n, u) = (&s[..i], s[i..].trim());
        if num::parse(n, lang).is_none() {
            continue;
        }
        if u.is_empty() {
            return Ok(json!({ "value": n, "unit": def.default_unit }));
        }
        if let Some(unit) = def.dim.unit(u) {
            return Ok(json!({ "value": n, "unit": unit.sym }));
        }
    }
    let allowed: Vec<&str> = def.dim.units().iter().map(|u| u.sym).collect();
    bail!(
        "{}: cannot read {raw:?} (number followed by one of: {})",
        def.key,
        allowed.join(", ")
    )
}

fn build_inputs(calc: &str, values: &[String], lang: Lang) -> anyhow::Result<Map<String, Value>> {
    let def = calcs::find(calc)
        .ok_or_else(|| anyhow!("unknown calculation {calc}; see opencalc list"))?;
    let mut m = Map::new();
    for v in values {
        let (k, raw) = v
            .split_once('=')
            .ok_or_else(|| anyhow!("expected KEY=VALUE, got {v}"))?;
        let d = def.inputs.iter().find(|i| i.key == k).ok_or_else(|| {
            anyhow!(
                "{calc} has no input {k}; inputs: {}",
                def.inputs
                    .iter()
                    .map(|i| i.key)
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        })?;
        match d.kind {
            Kind::Choice(_) => {
                m.insert(k.into(), json!(raw));
            }
            Kind::Number => {
                m.insert(k.into(), split_value(d, raw, lang)?);
            }
            Kind::List => {
                let item = split_value(d, raw, lang)?;
                m.entry(k.to_string())
                    .or_insert_with(|| json!([]))
                    .as_array_mut()
                    .expect("list")
                    .push(item);
            }
        }
    }
    Ok(m)
}

fn print_outcome(o: &Outcome, lang: Lang) {
    let mut head = o.title.clone();
    if !o.mode_label.is_empty() {
        head = format!("{head} · {}", o.mode_label);
    }
    println!("{head}");
    println!("\n{}", tr(lang, "sec.given"));
    for g in &o.given {
        let note = g
            .note
            .as_ref()
            .map(|n| format!("  ({n})"))
            .unwrap_or_default();
        println!("  {:<8} {:<40} {}{note}", g.sym, g.label, g.text);
    }
    println!("\n{}", tr(lang, "sec.wanted"));
    for w in &o.wanted {
        println!("  {:<8} {}", w.sym, w.label);
    }
    if !o.conversions.is_empty() {
        println!("\n{}", tr(lang, "sec.conversions"));
        for c in &o.conversions {
            println!("  {c}");
        }
    }
    println!("\n{}", tr(lang, "sec.steps"));
    for (i, s) in o.steps.iter().enumerate() {
        println!("  {}. {}", i + 1, s.label);
        println!("     {}", s.formula);
        println!("     {}", s.substituted);
        println!("     {}", s.result);
    }
    println!("\n{}", tr(lang, "sec.results"));
    for r in &o.results {
        println!(
            "  {} {} {}   ({}; {})",
            r.sym, r.sign, r.text, r.label, r.precision
        );
    }
    println!("  {}", o.precision_note);
    println!("\n{}", tr(lang, "sec.assumptions"));
    for a in &o.assumptions {
        println!("  - {a}");
    }
    println!("\n{}: {}", tr(lang, "sec.disclaimer"), o.disclaimer);
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    let data = cli.data.clone().unwrap_or_else(default_data);
    let lang = Lang::parse(&cli.lang).ok_or_else(|| anyhow!("--lang must be en or de"))?;
    let digits = cli.digits;
    match cli.cmd {
        Cmd::Ipc { cmd, args } => {
            let args: Value = serde_json::from_str(&args).context("ipc arguments must be JSON")?;
            let out = match service::dispatch(&data, &cmd, &args) {
                Ok(v) => json!({ "ok": v }),
                Err(e) => json!({ "err": e }),
            };
            println!("{out}");
        }
        Cmd::List => {
            let cat = service::catalog(lang);
            for g in cat["groups"].as_array().into_iter().flatten() {
                println!("{}", g["label"].as_str().unwrap_or(""));
                for c in g["calcs"].as_array().into_iter().flatten() {
                    let modes: Vec<&str> = c["modes"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|m| m["id"].as_str())
                        .collect();
                    let inputs: Vec<&str> = c["inputs"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|i| i["key"].as_str())
                        .collect();
                    println!(
                        "  {:<14} {}",
                        c["id"].as_str().unwrap_or(""),
                        c["title"].as_str().unwrap_or("")
                    );
                    println!(
                        "  {:<14} modes: {}; inputs: {}",
                        "",
                        modes.join(", "),
                        inputs.join(", ")
                    );
                }
            }
            println!(
                "\n{}: {}",
                cat["not_available_title"].as_str().unwrap_or(""),
                cat["not_available"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|x| x.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            );
        }
        Cmd::Calc {
            id,
            mode,
            json: as_json,
            values,
        } => {
            let def = calcs::find(&id)
                .ok_or_else(|| anyhow!("unknown calculation {id}; see opencalc list"))?;
            let req = Request {
                calc: id.clone(),
                mode: mode.unwrap_or_default(),
                inputs: build_inputs(&id, &values, lang)?,
            };
            let o = evaluate(def, &req, lang, digits);
            if as_json {
                println!("{}", serde_json::to_string_pretty(&o)?);
            } else if o.ok {
                print_outcome(&o, lang);
            }
            if !o.ok {
                for e in &o.errors {
                    eprintln!("error: {}", e.message);
                }
                std::process::exit(2);
            }
        }
        Cmd::Project(p) => {
            let store = Store::new(&data);
            match p {
                ProjectCmd::List => {
                    let (ok, broken) = store.list().map_err(anyhow::Error::msg)?;
                    for p in ok {
                        println!(
                            "{}  {}  ({} calculations, {})",
                            p.id,
                            p.name,
                            p.entries,
                            opencalc_core::date(p.modified, lang)
                        );
                    }
                    for b in broken {
                        eprintln!("warning: {}: {}", b.file, b.error);
                    }
                }
                ProjectCmd::New { name } => {
                    let p = store.create(&name).map_err(anyhow::Error::msg)?;
                    println!("{}", p.id);
                }
                ProjectCmd::Show { id } => {
                    let p = store.get(&id).map_err(anyhow::Error::msg)?;
                    println!("{}  {}", p.id, p.name);
                    for e in &p.entries {
                        println!("  {}  {:<30} {}", e.id, e.name, e.calc);
                    }
                    for c in &p.comparisons {
                        println!(
                            "  {}  {:<30} {} ({} {})",
                            c.id,
                            c.name,
                            c.calc,
                            c.variants.len(),
                            tr(lang, "cmp.variants")
                        );
                    }
                }
                ProjectCmd::Add {
                    id,
                    calc,
                    name,
                    mode,
                    notes,
                    values,
                } => {
                    let inputs = build_inputs(&calc, &values, lang)?;
                    let entry = opencalc_core::project::EntryInput {
                        id: None,
                        name,
                        calc,
                        mode: mode.unwrap_or_default(),
                        inputs,
                        notes,
                    };
                    let (_, eid) = store.save_entry(&id, entry).map_err(anyhow::Error::msg)?;
                    println!("{eid}");
                }
                ProjectCmd::Export {
                    id,
                    out,
                    entry,
                    force,
                } => {
                    let args = json!({ "project": id, "entry": entry, "path": out, "overwrite": force, "lang": cli.lang, "digits": digits });
                    let v = service::export_pdf(&data, &args).map_err(anyhow::Error::msg)?;
                    println!(
                        "{} ({} pages, {} bytes)",
                        v["path"].as_str().unwrap_or(""),
                        v["pages"],
                        v["bytes"]
                    );
                }
            }
        }
    }
    Ok(())
}
