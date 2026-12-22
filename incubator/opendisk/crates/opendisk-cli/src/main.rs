use anyhow::Context;
use clap::{Parser, Subcommand};
use opendisk_core::report::{self, Format};
use opendisk_core::{service, Avail};
use std::path::PathBuf;

/// Read-only inventory and diagnostics of volumes and physical disks
#[derive(Parser)]
#[command(name = "opendisk", version)]
struct Cli {
    /// Print JSON instead of a table
    #[arg(long)]
    json: bool,
    /// Write a report to this file (.json, .csv, .txt or .html)
    #[arg(long, value_name = "FILE")]
    report: Option<PathBuf>,
    /// Read devices from a sysfs copy instead of /sys (for tests)
    #[arg(long, hide = true, global = true)]
    sysfs: Option<PathBuf>,
    /// Folder for the diagnostic history
    #[arg(long, env = "OPENDISK_DATA", hide = true, global = true)]
    data: Option<PathBuf>,
    #[command(subcommand)]
    cmd: Option<Cmd>,
}

#[derive(Subcommand)]
enum Cmd {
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
    base.join("OpenDisk")
}

fn show<T: std::fmt::Display>(a: &Avail<T>) -> String {
    match a {
        Avail::Available { value } => value.to_string(),
        Avail::Unavailable { .. } => "unavailable".into(),
    }
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    let data = cli.data.unwrap_or_else(default_data);
    if let Some(Cmd::Ipc { cmd, args }) = cli.cmd {
        let mut args: serde_json::Value =
            serde_json::from_str(&args).context("ipc arguments must be JSON")?;
        if let (Some(root), Some(o)) = (&cli.sysfs, args.as_object_mut()) {
            o.insert("fixture".into(), serde_json::json!(root));
        }
        let out = match service::dispatch(&data, &cmd, &args) {
            Ok(v) => serde_json::json!({ "ok": v }),
            Err(e) => serde_json::json!({ "err": e }),
        };
        println!("{out}");
        return Ok(());
    }
    let inv = service::assessed_inventory(&data, cli.sysfs.as_deref());
    if let Some(path) = &cli.report {
        let n = service::export_report(&inv, path, Format::from_path(path))
            .map_err(anyhow::Error::msg)?;
        eprintln!("report written to {} ({n} bytes)", path.display());
        return Ok(());
    }
    if cli.json {
        println!("{}", serde_json::to_string_pretty(&inv)?);
        return Ok(());
    }
    println!("source: {} ({})", inv.source, inv.platform);
    if !inv.volumes.is_empty() {
        println!("\nVolumes");
        for v in &inv.volumes {
            let pct = if v.total > 0 {
                v.used as f64 * 100.0 / v.total as f64
            } else {
                0.0
            };
            println!(
                "  {:<24} {:<8} {:>10} total {:>10} free {:>5.1}% used {}{}",
                v.mount,
                v.file_system,
                report::bytes(v.total),
                report::bytes(v.available),
                pct,
                v.kind,
                if v.read_only { " read-only" } else { "" }
            );
        }
    }
    println!("\nDisks");
    match &inv.devices {
        Avail::Unavailable { reason, .. } => println!("  unavailable: {reason}"),
        Avail::Available { value } if value.is_empty() => println!("  none reported"),
        Avail::Available { value } => {
            for d in value {
                let h = &d.health;
                println!(
                    "  {:<10} {:>10}  model {}  bus {}  rotational {}  temperature {}  partitions {}",
                    d.name,
                    report::bytes(d.size),
                    show(&d.model),
                    show(&d.transport),
                    show(&d.rotational),
                    match &h.temperature_c {
                        Avail::Available { value } => format!("{value:.1} °C"),
                        _ => "unavailable".into(),
                    },
                    d.partitions.len()
                );
                if let Some(a) = &d.assessment {
                    println!("             assessment: {}", report::assessment_line(a));
                }
                let mut parts = vec![];
                if let Avail::Available { value } = &h.reported_status {
                    parts.push(format!(
                        "reported status {} ({})",
                        value.status,
                        report::origin_label(&value.origin)
                    ));
                }
                for (label, a) in [
                    ("power-on hours", &h.power_on_hours),
                    ("power cycles", &h.power_cycles),
                ] {
                    if let Avail::Available { value } = a {
                        parts.push(format!("{label} {value}"));
                    }
                }
                if let Avail::Available { value } = &h.wear_percent {
                    parts.push(format!("wear {value} %"));
                }
                if let Avail::Available { value } = &h.smart {
                    parts.push(format!("SMART attributes {}", value.len()));
                }
                let health = if parts.is_empty() {
                    let reason = h
                        .nvme
                        .percentage_used
                        .reason()
                        .filter(|_| d.transport.value().map(String::as_str) == Some("nvme"))
                        .or(h.smart.reason())
                        .unwrap_or("not reported");
                    format!("unavailable ({reason})")
                } else {
                    parts.join(", ")
                };
                println!("             health: {health}");
                let sources: Vec<String> = d
                    .sources
                    .iter()
                    .map(|s| match &s.result {
                        Avail::Available { value } => {
                            format!("{} {value}", report::origin_label(&s.id))
                        }
                        Avail::Unavailable { reason, .. } => {
                            format!("{} unavailable ({reason})", report::origin_label(&s.id))
                        }
                    })
                    .collect();
                println!("             sources: {}", sources.join("; "));
            }
        }
    }
    Ok(())
}
