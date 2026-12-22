use anyhow::{anyhow, Context};
use clap::{Parser, Subcommand};
use opendriver_core::model::{Flag, Status};
use opendriver_core::text::Lang;
use opendriver_core::{collect, export, service, Mode};
use serde_json::{json, Value};
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::PathBuf;

/// Read-only device and driver inventory. Never installs, updates, replaces or downloads drivers.
#[derive(Parser)]
#[command(name = "opendriver", version)]
struct Cli {
    /// Data folder (default export folder)
    #[arg(long, env = "OPENDRIVER_DATA", global = true)]
    data: Option<PathBuf>,
    /// Language of problem descriptions: en or de
    #[arg(long, default_value = "en", global = true)]
    lang: String,
    /// Use the built-in synthetic Windows WMI example instead of this computer
    #[arg(long, global = true, conflicts_with = "fixture")]
    example: bool,
    /// Read a Windows WMI fixture file (JSON) instead of this computer
    #[arg(long, global = true)]
    fixture: Option<PathBuf>,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// List devices with their drivers
    Devices {
        #[arg(long)]
        json: bool,
        /// Only devices with a problem code, an unsigned driver or no driver
        #[arg(long)]
        flagged: bool,
    },
    /// List loaded kernel modules (Linux)
    Modules,
    /// Write the inventory as CSV (devices) or JSON (everything)
    Export {
        /// csv or json
        #[arg(long, default_value = "csv")]
        format: String,
        /// Output file; default: <data>/exports/opendriver-<time>.<format>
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

const APP_ID: &str = "org.openecosystem.opendriver";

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

fn opt(s: &Option<String>) -> &str {
    s.as_deref().unwrap_or("-")
}

fn main() -> anyhow::Result<()> {
    let mut o = String::new();
    let r = run(Cli::parse(), &mut o);
    let mut out = std::io::stdout().lock();
    match out.write_all(o.as_bytes()).and_then(|_| out.flush()) {
        Err(e) if e.kind() != std::io::ErrorKind::BrokenPipe => return Err(e.into()),
        _ => {}
    }
    r
}

fn run(cli: Cli, o: &mut String) -> anyhow::Result<()> {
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
            let _ = writeln!(o, "{out}");
        }
        Cmd::Devices { json, flagged } => {
            let mut inv = collect(&mode, lang).map_err(|e| anyhow!(e))?;
            if flagged {
                inv.devices.retain(|d| {
                    d.flags
                        .iter()
                        .any(|f| matches!(f, Flag::Problem | Flag::Unsigned | Flag::NoDriver))
                });
            }
            if json {
                let _ = writeln!(o, "{}", serde_json::to_string_pretty(&inv.devices)?);
                return Ok(());
            }
            let _ = writeln!(o, "{}", inv.read_only);
            if let Some(f) = &inv.fixture {
                let _ = writeln!(o, "FIXTURE: {f}");
            }
            for e in &inv.errors {
                let _ = writeln!(o, "ERROR: {e}");
            }
            for d in &inv.devices {
                let status = match d.status {
                    Some(Status::Ok) => "ok",
                    Some(Status::Problem) => "PROBLEM",
                    Some(Status::NoDriver) => "NO DRIVER",
                    Some(Status::NotPresent) => "not present",
                    _ => "unknown",
                };
                let signed = match d.signed {
                    Some(true) => "signed",
                    Some(false) => "UNSIGNED",
                    None => "-",
                };
                let _ = writeln!(
                    o,
                    "{:<12} {:<9} {:<48} {:<16} {:<18} {}",
                    status,
                    signed,
                    d.name,
                    opt(&d.class),
                    opt(&d.driver),
                    opt(&d.version)
                );
                if let Some(p) = &d.problem {
                    let _ = writeln!(o, "             code {}: {}", p.code, p.meaning);
                }
            }
            let _ = writeln!(o, "{} devices", inv.devices.len());
        }
        Cmd::Modules => {
            let inv = collect(&mode, lang).map_err(|e| anyhow!(e))?;
            for m in &inv.modules {
                let _ = writeln!(
                    o,
                    "{:<28} {:>10} {:>3} {:<10} {:<12} {}",
                    m.name,
                    m.size.map(|s| s.to_string()).unwrap_or_default(),
                    m.devices,
                    opt(&m.state),
                    opt(&m.version),
                    m.taint_meaning.join("; ")
                );
            }
            let _ = writeln!(o, "{} modules", inv.modules.len());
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
            let _ = writeln!(o, "{} ({n} bytes)", path.display());
        }
    }
    Ok(())
}
