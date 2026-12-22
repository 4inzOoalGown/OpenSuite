use anyhow::{anyhow, Context};
use clap::{Parser, Subcommand};
use openprivacy_core::text::Lang;
use openprivacy_core::{collect, export, service, Mode};
use serde_json::{json, Value};
use std::path::PathBuf;

/// Privacy inventory for Windows (Linux: a few labelled XDG items). Changes only the listed per-user preferences, each after explicit approval.
#[derive(Parser)]
#[command(name = "openprivacy", version)]
struct Cli {
    /// Data folder (default export folder)
    #[arg(long, env = "OPENPRIVACY_DATA", global = true)]
    data: Option<PathBuf>,
    /// Language of the texts: en or de
    #[arg(long, default_value = "en", global = true)]
    lang: String,
    /// Use the built-in synthetic Windows example instead of this computer
    #[arg(long, global = true, conflicts_with = "fixture")]
    example: bool,
    /// Read a Windows fixture file (JSON) instead of this computer
    #[arg(long, global = true)]
    fixture: Option<PathBuf>,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Print the inventory as a table, or as JSON with --json
    Inventory {
        #[arg(long)]
        json: bool,
    },
    /// Write the inventory as JSON or HTML
    Export {
        /// json or html
        #[arg(long, default_value = "json")]
        format: String,
        /// Output file; default: <data>/exports/openprivacy-<time>.<format>
        #[arg(long, short)]
        out: Option<PathBuf>,
        /// Replace an existing file
        #[arg(long)]
        overwrite: bool,
    },
    /// Plan, apply and restore approved per-user preference changes (Windows)
    Change {
        #[command(subcommand)]
        cmd: ChangeCmd,
    },
    #[command(hide = true)]
    Ipc {
        cmd: String,
        #[arg(default_value = "{}")]
        args: String,
    },
}

#[derive(Subcommand)]
enum ChangeCmd {
    /// List the supported settings with current value and policy state
    List,
    /// Show the exact registry write for one setting and its plan id
    Plan { setting: String },
    /// Apply a plan; the plan id must match the current state
    Apply {
        #[arg(long, value_name = "PLAN-ID")]
        approve: String,
    },
    /// Restore the original value recorded in a journal entry
    Restore {
        entry: String,
        /// Restore even if the value was changed by someone else since
        #[arg(long)]
        force: bool,
    },
    /// Show the change journal
    Journal {
        #[arg(long)]
        json: bool,
    },
}

fn print_plan(p: &Value) {
    let s = |k: &str| p[k].as_str().unwrap_or("").to_string();
    println!("{}", s("title"));
    println!("  setting:   {}", s("setting"));
    println!("  value:     {}\\{}", s("key"), s("name"));
    println!(
        "  current:   {} ({})",
        s("current_state"),
        s("current_display")
    );
    println!(
        "  proposed:  {} ({})",
        s("proposed_state"),
        p["proposed"]["display"].as_str().unwrap_or("")
    );
    println!("  write:     {}", s("preview"));
    for pol in p["policies"].as_array().into_iter().flatten() {
        println!(
            "  policy:    {}\\{} = {} ({})",
            pol["location"].as_str().unwrap_or(""),
            pol["name"].as_str().unwrap_or(""),
            pol["raw"].as_str().or(pol["detail"].as_str()).unwrap_or(""),
            pol["text"].as_str().unwrap_or("")
        );
    }
    if let Some(n) = p["policy_note"].as_str() {
        println!("  policy:    {n}");
    }
    println!("  docs:      {}", s("doc"));
    match p["blocked"]["message"].as_str() {
        Some(m) => println!("  REFUSED:   {m}"),
        None => println!("  plan id:   {}", s("plan_id")),
    }
}

fn warn_snapshot(o: &Value) {
    if let Some(e) = o["snapshot_error"].as_str() {
        eprintln!("snapshot not saved: {e}");
    }
}

fn change_cmd(data: &std::path::Path, lang: &str, cmd: ChangeCmd) -> anyhow::Result<bool> {
    let call = |c: &str, extra: Value| {
        let mut a = json!({ "lang": lang });
        if let (Some(o), Some(e)) = (a.as_object_mut(), extra.as_object()) {
            o.extend(e.clone());
        }
        service::dispatch(data, c, &a).map_err(|e| anyhow!(e))
    };
    match cmd {
        ChangeCmd::List => {
            let l = call("change_list", json!({}))?;
            if let Some(r) = l["reason"].as_str() {
                println!("{r}");
            }
            for s in l["settings"].as_array().into_iter().flatten() {
                if s["plan"].is_null() {
                    println!(
                        "{}  {}\\{}",
                        s["setting"].as_str().unwrap_or(""),
                        s["key"].as_str().unwrap_or(""),
                        s["name"].as_str().unwrap_or("")
                    );
                } else {
                    print_plan(&s["plan"]);
                }
            }
            Ok(true)
        }
        ChangeCmd::Plan { setting } => {
            let p = call("change_plan", json!({ "setting": setting }))?;
            print_plan(&p);
            if p["can_apply"] == true {
                println!(
                    "\nTo apply exactly this change: openprivacy change apply --approve {}",
                    p["plan_id"].as_str().unwrap_or("")
                );
            }
            Ok(p["can_apply"] == true)
        }
        ChangeCmd::Apply { approve } => {
            let o = call("change_apply", json!({ "approve": approve }))?;
            println!("{}", o["message"].as_str().unwrap_or(""));
            if let Some(id) = o["entry"]["id"].as_str() {
                println!("journal entry: {id}");
            }
            warn_snapshot(&o);
            Ok(o["ok"] == true)
        }
        ChangeCmd::Restore { entry, force } => {
            let o = call("change_restore", json!({ "entry": entry, "force": force }))?;
            println!("{}", o["message"].as_str().unwrap_or(""));
            warn_snapshot(&o);
            Ok(o["ok"] == true)
        }
        ChangeCmd::Journal { json } => {
            let j = call("change_journal", json!({}))?;
            if json {
                println!("{}", serde_json::to_string_pretty(&j)?);
                return Ok(true);
            }
            println!("{}", j["journal"].as_str().unwrap_or(""));
            for e in j["entries"].as_array().into_iter().flatten() {
                println!(
                    "{}  {:<16} {}\\{}  {} -> {}",
                    e["id"].as_str().unwrap_or(""),
                    e["state"].as_str().unwrap_or(""),
                    e["key"].as_str().unwrap_or(""),
                    e["name"].as_str().unwrap_or(""),
                    e["original"]["display"].as_str().unwrap_or(""),
                    e["written"]["display"].as_str().unwrap_or("")
                );
            }
            Ok(true)
        }
    }
}

const APP_ID: &str = "org.openecosystem.openprivacy";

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

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    let data = cli.data.clone().unwrap_or_else(default_data);
    let lang = Lang::parse(Some(&cli.lang));
    let mode = match (&cli.fixture, cli.example) {
        (Some(f), _) => Mode::Fixture(f.clone()),
        (None, true) => Mode::Example,
        _ => Mode::Live,
    };
    match cli.cmd {
        Cmd::Change { cmd } => {
            if !change_cmd(&data, lang.code(), cmd)? {
                std::process::exit(2);
            }
        }
        Cmd::Ipc { cmd, args } => {
            let args: Value = serde_json::from_str(&args).context("ipc arguments must be JSON")?;
            let out = match service::dispatch(&data, &cmd, &args) {
                Ok(v) => json!({ "ok": v }),
                Err(e) => json!({ "err": e }),
            };
            println!("{out}");
        }
        Cmd::Inventory { json } => {
            let inv = collect(&mode, lang).map_err(|e| anyhow!(e))?;
            if json {
                println!("{}", serde_json::to_string_pretty(&inv)?);
                return Ok(());
            }
            println!("{}", inv.read_only);
            if let Some(f) = &inv.fixture {
                println!("FIXTURE: {f}");
            }
            if let Some(n) = &inv.notice {
                println!("{n}");
            }
            for it in &inv.items {
                let state = serde_json::to_value(it.state)?;
                println!(
                    "{:<46} {:<12} {}",
                    it.title,
                    state.as_str().unwrap_or(""),
                    it.value
                );
                for s in &it.sources {
                    println!(
                        "    {}\\{} = {}",
                        s.location,
                        s.name,
                        s.raw.as_deref().or(s.detail.as_deref()).unwrap_or("")
                    );
                }
            }
        }
        Cmd::Export {
            format,
            out,
            overwrite,
        } => {
            let inv = collect(&mode, lang).map_err(|e| anyhow!(e))?;
            let content = export::render(&inv, &format).map_err(|e| anyhow!(e))?;
            let path = match out {
                Some(p) => p,
                None => {
                    std::fs::create_dir_all(data.join("exports"))?;
                    export::default_path(&data, &format, inv.collected_at)
                }
            };
            let n = export::write_new(&path, &content, overwrite).map_err(|e| anyhow!(e))?;
            println!("{} ({n} bytes)", path.display());
        }
    }
    Ok(())
}
