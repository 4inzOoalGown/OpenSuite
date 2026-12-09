use clap::Parser;
use opendisk_core::{inventory, Avail};
use std::path::PathBuf;

/// Read-only inventory of volumes and physical disks
#[derive(Parser)]
#[command(name = "opendisk", version)]
struct Cli {
    /// Print JSON instead of a table
    #[arg(long)]
    json: bool,
    /// Read devices from a sysfs copy instead of /sys (for tests)
    #[arg(long, hide = true)]
    sysfs: Option<PathBuf>,
}

fn size(b: u64) -> String {
    let g = b as f64 / 1e9;
    if g >= 1000.0 {
        format!("{:.2} TB", g / 1000.0)
    } else {
        format!("{g:.1} GB")
    }
}

fn show<T: std::fmt::Display>(a: &Avail<T>) -> String {
    match a {
        Avail::Available { value } => value.to_string(),
        Avail::Unavailable { .. } => "unavailable".into(),
    }
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    let inv = inventory(cli.sysfs.as_deref());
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
                size(v.total),
                size(v.available),
                pct,
                v.kind,
                if v.read_only { " read-only" } else { "" }
            );
        }
    }
    println!("\nDisks");
    match &inv.devices {
        Avail::Unavailable { reason } => println!("  unavailable: {reason}"),
        Avail::Available { value } if value.is_empty() => println!("  none reported"),
        Avail::Available { value } => {
            for d in value {
                println!(
                    "  {:<10} {:>10}  model {}  bus {}  rotational {}  temperature {}  partitions {}",
                    d.name,
                    size(d.size),
                    show(&d.model),
                    show(&d.transport),
                    show(&d.rotational),
                    match &d.temperature_c {
                        Avail::Available { value } => format!("{value:.1} °C"),
                        _ => "unavailable".into(),
                    },
                    d.partitions.len()
                );
                println!(
                    "             health: {}",
                    match &d.health {
                        Avail::Available { value } => value.clone(),
                        Avail::Unavailable { reason } => format!("unavailable ({reason})"),
                    }
                );
            }
        }
    }
    Ok(())
}
