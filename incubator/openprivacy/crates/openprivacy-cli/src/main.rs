use anyhow::{anyhow, Context};
use clap::{Parser, Subcommand};
use openprivacy_core::text::Lang;
use openprivacy_core::{collect, export, service, Mode};
use serde_json::{json, Value};
use std::path::PathBuf;

/// Read-only privacy inventory for Windows (Linux: a few labelled XDG items). Changes nothing.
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
    #[command(hide = true)]
    Ipc {
        cmd: String,
        #[arg(default_value = "{}")]
        args: String,
    },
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
