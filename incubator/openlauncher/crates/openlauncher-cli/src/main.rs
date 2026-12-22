use anyhow::{bail, Context};
use clap::{Parser, Subcommand};
use openlauncher_core::service::{Host, Wait};
use serde_json::{json, Value};
use std::path::PathBuf;

/// Local game library: lists games of Steam, Epic, GOG, Heroic and Lutris (read-only) and your own entries, and starts them
#[derive(Parser)]
#[command(name = "openlauncher", version)]
struct Cli {
    /// Folder that holds library.json and plays.jsonl
    #[arg(long, env = "OPENLAUNCHER_DATA", global = true)]
    data: Option<PathBuf>,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// List all games
    List {
        /// Only games of this store (steam, epic, gog, heroic, lutris, manual)
        #[arg(long)]
        store: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Show which store folders were searched and what was found
    Stores {
        #[arg(long)]
        json: bool,
    },
    /// Show one game with its launch command and play sessions
    Show { key: String },
    /// Add a game of your own (any program or shortcut)
    Add {
        name: String,
        program: String,
        #[arg(long, default_value = "", allow_hyphen_values = true)]
        args: String,
        #[arg(long, default_value = "")]
        cwd: String,
        #[arg(long = "tag")]
        tags: Vec<String>,
    },
    /// Remove a game you added (the play log is kept)
    Remove { key: String },
    /// Start a game and wait for it; prints the exact command first
    Launch {
        key: String,
        /// Confirm the command of a program that was never started from OpenLauncher
        #[arg(long)]
        yes: bool,
    },
    /// Add up the size of the install folder
    Size { key: String },
    /// Play sessions recorded by OpenLauncher
    Plays { key: Option<String> },
    /// Write the library (own entries, favourites, tags, play log) as JSON into a folder
    Export {
        #[arg(long)]
        dir: PathBuf,
    },
    /// Check a library export, and import it with --commit
    Import {
        file: PathBuf,
        #[arg(long)]
        commit: bool,
    },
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
    base.join("org.openecosystem.openlauncher")
}

fn call(h: &Host, cmd: &str, args: Value) -> anyhow::Result<Value> {
    h.run(cmd, &args).map_err(|e| anyhow::anyhow!("{e}"))
}

fn size(b: u64) -> String {
    const U: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    let mut v = b as f64;
    let mut i = 0;
    while v >= 1024.0 && i < U.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 {
        format!("{b} B")
    } else {
        format!("{v:.1} {}", U[i])
    }
}

fn duration(ms: i64) -> String {
    let m = ms / 60_000;
    if m < 60 {
        format!("{m} min")
    } else {
        format!("{} h {:02} min", m / 60, m % 60)
    }
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    let data = cli.data.clone().unwrap_or_else(default_data);
    let h = Host::system(data, Wait::Foreground);
    if !matches!(cli.cmd, Cmd::Ipc { .. }) {
        if let Err(e) = h.recover() {
            eprintln!("warning: open sessions not closed: {}", e.to_json());
        }
    }
    match cli.cmd {
        Cmd::Ipc { cmd, args } => {
            let args: Value = serde_json::from_str(&args).context("ipc arguments must be JSON")?;
            let out = match h.dispatch(&cmd, &args) {
                Ok(v) => json!({ "ok": v }),
                Err(e) => json!({ "err": e }),
            };
            println!("{out}");
        }
        Cmd::List { store, json } => {
            let v = call(&h, "library", json!({}))?;
            let games: Vec<&Value> = v["games"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|g| store.as_ref().is_none_or(|s| g["store"] == s.as_str()))
                .collect();
            if json {
                println!("{}", serde_json::to_string_pretty(&games)?);
            } else {
                println!(
                    "{:<34} {:<8} {:<40} {:>10} {:>12}",
                    "KEY", "STORE", "NAME", "SIZE", "PLAYED"
                );
                for g in games {
                    println!(
                        "{:<34} {:<8} {:<40} {:>10} {:>12}",
                        g["key"].as_str().unwrap_or(""),
                        g["store"].as_str().unwrap_or(""),
                        g["name"]
                            .as_str()
                            .unwrap_or("")
                            .chars()
                            .take(40)
                            .collect::<String>(),
                        g["reported_size"]
                            .as_u64()
                            .map(size)
                            .unwrap_or_else(|| "-".into()),
                        g["play_ms"]
                            .as_i64()
                            .filter(|x| *x > 0)
                            .map(duration)
                            .unwrap_or_else(|| "-".into()),
                    );
                }
            }
        }
        Cmd::Stores { json } => {
            let v = call(&h, "library", json!({}))?;
            if json {
                println!("{}", serde_json::to_string_pretty(&v["stores"])?);
            } else {
                for r in v["stores"].as_array().into_iter().flatten() {
                    let found = r["found"].as_bool() == Some(true);
                    println!(
                        "{}: {}",
                        r["store"].as_str().unwrap_or(""),
                        if found {
                            format!(
                                "found, {} game{}",
                                r["games"],
                                if r["games"] == 1 { "" } else { "s" }
                            )
                        } else {
                            "not found".into()
                        }
                    );
                    for s in r["searched"].as_array().into_iter().flatten() {
                        println!(
                            "  {} {}",
                            if s["found"].as_bool() == Some(true) {
                                "found  "
                            } else {
                                "missing"
                            },
                            s["path"].as_str().unwrap_or("")
                        );
                    }
                    for p in r["problems"].as_array().into_iter().flatten() {
                        println!(
                            "  problem {}: {}",
                            p["path"].as_str().unwrap_or(""),
                            p["message"].as_str().unwrap_or("")
                        );
                    }
                    for k in r["skipped"].as_array().into_iter().flatten() {
                        println!(
                            "  skipped {}: {} ({})",
                            k["path"].as_str().unwrap_or(""),
                            k["count"],
                            k["reason"].as_str().unwrap_or("")
                        );
                    }
                }
            }
        }
        Cmd::Show { key } => {
            let v = call(&h, "game", json!({ "key": key }))?;
            println!("{}", serde_json::to_string_pretty(&v)?);
        }
        Cmd::Add {
            name,
            program,
            args,
            cwd,
            tags,
        } => {
            let v = call(
                &h,
                "save_entry",
                json!({ "entry": { "name": name, "program": program, "args": args, "working_dir": cwd, "tags": tags } }),
            )?;
            println!("added {}", v["key"].as_str().unwrap_or(""));
        }
        Cmd::Remove { key } => {
            call(&h, "delete_entry", json!({ "key": key }))?;
            println!("removed {key}");
        }
        Cmd::Launch { key, yes } => {
            let p = call(&h, "launch_plan", json!({ "key": key }))?;
            let plan = &p["plan"];
            if plan["kind"] == "none" {
                bail!(
                    "{} cannot be started from here ({})",
                    p["name"].as_str().unwrap_or(&key),
                    plan["reason"].as_str().unwrap_or("")
                );
            }
            println!("command: {}", plan["display"].as_str().unwrap_or(""));
            if let Some(c) = plan["cwd"].as_str() {
                println!("folder:  {c}");
            }
            for w in plan["warnings"].as_array().into_iter().flatten() {
                println!("warning: {}", w.as_str().unwrap_or(""));
            }
            if p["confirmed"] != json!(true) && !yes {
                bail!("this command was never started from OpenLauncher; check it and run again with --yes");
            }
            let r = call(
                &h,
                "launch",
                json!({ "key": key, "fingerprint": plan["fingerprint"], "confirm": yes }),
            )?;
            match r["duration_ms"].as_i64() {
                Some(d) => println!("finished after {} (exit code {})", duration(d), r["exit"]),
                None => println!("handed over to the store; play time is not tracked"),
            }
        }
        Cmd::Size { key } => {
            let v = call(&h, "compute_size", json!({ "key": key }))?;
            println!(
                "{} in {} files ({}), {} entries not readable",
                size(v["size"]["bytes"].as_u64().unwrap_or(0)),
                v["size"]["files"],
                v["size"]["path"].as_str().unwrap_or(""),
                v["size"]["skipped"]
            );
        }
        Cmd::Plays { key } => {
            let v = call(&h, "sessions", json!({ "key": key }))?;
            for s in v.as_array().into_iter().flatten() {
                println!(
                    "{}  {:<34} {}",
                    openlauncher_core::iso(s["start"].as_i64().unwrap_or(0)),
                    s["key"].as_str().unwrap_or(""),
                    match (s["duration_ms"].as_i64(), s["end_reason"].as_str()) {
                        (Some(d), Some("launcher_closed")) =>
                            format!("{} (until the launcher closed)", duration(d)),
                        (Some(d), Some("estimated")) =>
                            format!("{} (estimated end: last heartbeat)", duration(d)),
                        (Some(d), _) => duration(d),
                        (None, _) if s["tracked"] == json!(true) => "not finished".into(),
                        (None, _) => "not tracked".into(),
                    }
                );
            }
        }
        Cmd::Export { dir } => {
            let v = call(&h, "export", json!({ "dir": dir }))?;
            println!(
                "{} entries, {} favourites/tags, {} play records written to {}",
                v["entries"],
                v["meta"],
                v["plays"],
                v["path"].as_str().unwrap_or("")
            );
        }
        Cmd::Import { file, commit } => {
            let p = call(&h, "import_preview", json!({ "path": file }))?;
            for i in p["issues"].as_array().into_iter().flatten() {
                println!(
                    "{}: {}",
                    i["at"].as_str().unwrap_or(""),
                    i["message"].as_str().unwrap_or("")
                );
            }
            println!(
                "{} new entries, {} changed, {} favourite/tag changes, {} new play records",
                p["new_entries"].as_array().map_or(0, |a| a.len()),
                p["changed_entries"].as_array().map_or(0, |a| a.len()),
                p["meta_changes"],
                p["new_plays"]
            );
            if commit {
                call(&h, "import_commit", json!({ "path": file }))?;
                println!("imported");
            } else {
                println!("nothing written (use --commit to import)");
            }
        }
    }
    Ok(())
}
