use anyhow::{bail, Context};
use clap::{Parser, Subcommand};
use opensync_core::service::{Host, Mode};
use serde_json::{json, Value};
use std::path::PathBuf;

/// Peer-to-peer folder synchronisation between paired devices (QUIC + TLS 1.3, pinned device certificates)
#[derive(Parser)]
#[command(name = "opensync", version)]
struct Cli {
    /// Folder with the device key, config.json and the transfer log
    #[arg(long, env = "OPENSYNC_DATA", global = true)]
    data: Option<PathBuf>,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Show the device ID of this device; give it to the other device for pairing
    Id,
    /// Listen for paired devices and synchronise in the background until stopped
    Serve {
        /// Address to listen on, for example 0.0.0.0:22700
        #[arg(long, env = "OPENSYNC_LISTEN")]
        listen: Option<String>,
    },
    /// Devices, folders and their state
    Status {
        #[arg(long)]
        json: bool,
    },
    /// Paired and pending devices
    Device {
        #[command(subcommand)]
        cmd: DeviceCmd,
    },
    /// Synchronised folders
    Folder {
        #[command(subcommand)]
        cmd: FolderCmd,
    },
    /// Synchronise now with one or all paired devices
    Sync {
        #[arg(long)]
        device: Option<String>,
        #[arg(long)]
        folder: Option<String>,
    },
    /// Rescan a folder for local changes
    Scan { folder: String },
    /// Files in the index of a folder
    Files {
        folder: String,
        #[arg(long)]
        deleted: bool,
        #[arg(long, default_value = "")]
        filter: String,
    },
    /// Conflict copies of a folder
    Conflicts { folder: String },
    /// Keep one side of a conflict; the other goes into the version history
    Resolve {
        folder: String,
        path: String,
        /// original or conflict
        #[arg(long)]
        keep: String,
    },
    /// Older and deleted versions kept in .opensync/versions
    Versions { folder: String },
    /// Copy a version back to its place
    Restore { folder: String, version: String },
    /// Decide about deletions held back by the mass-deletion guard
    Deletions {
        folder: String,
        /// approve or reject
        decision: String,
    },
    /// Rehash all files of a folder and compare them with the index
    Verify { folder: String },
    /// Transfer statistics of the last sessions
    Log {
        #[arg(long, default_value_t = 20)]
        limit: usize,
        #[arg(long)]
        json: bool,
    },
    /// Bandwidth limits in KiB/s (0 = unlimited) and other settings
    Set {
        #[arg(long)]
        up: Option<u64>,
        #[arg(long)]
        down: Option<u64>,
        #[arg(long)]
        name: Option<String>,
        #[arg(long)]
        listen: Option<String>,
        #[arg(long)]
        interval: Option<u64>,
        /// Synchronise soon after a change: on or off
        #[arg(long, value_parser = on_off)]
        watch: Option<bool>,
        /// Announce and find devices on the local network (mDNS): on or off
        #[arg(long, value_parser = on_off)]
        discovery: Option<bool>,
    },
    #[command(hide = true)]
    Ipc {
        cmd: String,
        #[arg(default_value = "{}")]
        args: String,
    },
}

#[derive(Subcommand)]
enum DeviceCmd {
    /// Pair a device by its device ID; the other device must add this one too
    Add {
        id: String,
        #[arg(long, default_value = "")]
        name: String,
        /// host:port of the other device, empty for incoming connections only
        #[arg(long, default_value = "")]
        address: String,
    },
    List,
    Remove {
        id: String,
    },
    /// Devices that tried to connect without being paired
    Pending,
}

#[derive(Subcommand)]
enum FolderCmd {
    /// Add a folder and share it with paired devices
    Add {
        path: PathBuf,
        #[arg(long)]
        id: Option<String>,
        #[arg(long, default_value = "")]
        label: String,
        #[arg(long = "share")]
        devices: Vec<String>,
        #[arg(long)]
        create: bool,
    },
    /// Accept a folder another device offers
    Accept {
        id: String,
        #[arg(long)]
        device: String,
        #[arg(long)]
        path: PathBuf,
        #[arg(long)]
        create: bool,
    },
    List,
    Remove {
        id: String,
    },
    /// Set ignore patterns and included subfolders (selective synchronisation)
    Select {
        id: String,
        #[arg(long = "ignore")]
        ignore: Vec<String>,
        #[arg(long = "include")]
        include: Vec<String>,
    },
    Pause {
        id: String,
    },
    Resume {
        id: String,
    },
}

fn on_off(s: &str) -> Result<bool, String> {
    match s {
        "on" => Ok(true),
        "off" => Ok(false),
        _ => Err("use on or off".into()),
    }
}

fn default_data() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .or_else(|| std::env::var_os("XDG_DATA_HOME"))
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("org.openecosystem.opensync")
}

fn call(h: &Host, cmd: &str, args: Value) -> anyhow::Result<Value> {
    h.run(cmd, &args)
        .map_err(|e| anyhow::anyhow!("{} ({})", e.message, e.code))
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

fn abs(p: PathBuf) -> anyhow::Result<String> {
    let p = if p.is_absolute() {
        p
    } else {
        std::env::current_dir()?.join(p)
    };
    Ok(p.display().to_string())
}

fn print(v: &Value) -> anyhow::Result<()> {
    println!("{}", serde_json::to_string_pretty(v)?);
    Ok(())
}

fn session_line(s: &Value) -> String {
    let ms = (s["end"].as_i64().unwrap_or(0) - s["start"].as_i64().unwrap_or(0)).max(1);
    let bin = s["bytes_in"].as_u64().unwrap_or(0);
    let bout = s["bytes_out"].as_u64().unwrap_or(0);
    let state = if s["ok"] == true {
        "ok".to_string()
    } else {
        format!("failed: {}", s["error"].as_str().unwrap_or("see folders"))
    };
    let mut line = format!(
        "{} {} {}: {state}; in {} ({} files), out {}, {} ms, {}/s",
        if s["outgoing"] == true { "->" } else { "<-" },
        s["device_name"]
            .as_str()
            .filter(|n| !n.is_empty())
            .unwrap_or("device"),
        s["device"]
            .as_str()
            .unwrap_or("")
            .chars()
            .take(7)
            .collect::<String>(),
        size(bin),
        s["files_in"],
        size(bout),
        ms,
        size((bin + bout) * 1000 / ms as u64)
    );
    for f in s["folders"].as_array().into_iter().flatten() {
        line.push_str(&format!(
            "\n   {}: {} (in {}, deleted {}, conflicts {}, reused {}, resumed {})",
            f["folder"].as_str().unwrap_or(""),
            f["state"].as_str().unwrap_or(""),
            f["files_in"],
            f["deleted"],
            f["conflicts"],
            size(f["reused"].as_u64().unwrap_or(0)),
            size(f["resumed"].as_u64().unwrap_or(0))
        ));
        for x in f["failed"].as_array().into_iter().flatten() {
            line.push_str(&format!(
                "\n     {} {}: {}",
                x["code"].as_str().unwrap_or(""),
                x["path"].as_str().unwrap_or(""),
                x["message"].as_str().unwrap_or("")
            ));
        }
    }
    line
}

fn main() -> anyhow::Result<()> {
    #[cfg(feature = "fault-injection")]
    opensync_core::fault::from_env();
    let cli = Cli::parse();
    let data = cli.data.clone().unwrap_or_else(default_data);
    let mode = if matches!(cli.cmd, Cmd::Serve { .. }) {
        Mode::Service
    } else {
        Mode::OneShot
    };
    let h = Host::open(&data, mode).map_err(|e| anyhow::anyhow!("{e}"))?;
    match cli.cmd {
        Cmd::Ipc { cmd, args } => {
            let args: Value = serde_json::from_str(&args).context("ipc arguments must be JSON")?;
            let out = match h.dispatch(&cmd, &args) {
                Ok(v) => json!({ "ok": v }),
                Err(e) => json!({ "err": e }),
            };
            println!("{out}");
        }
        Cmd::Id => {
            let i = call(&h, "info", json!({}))?;
            println!("{}", i["id_grouped"].as_str().unwrap_or(""));
            println!("name: {}", i["name"].as_str().unwrap_or(""));
        }
        Cmd::Serve { listen } => {
            let addr = match listen {
                Some(l) => Some(
                    l.parse()
                        .with_context(|| format!("invalid listen address {l}"))?,
                ),
                None => None,
            };
            let a = h.start(addr).map_err(|e| anyhow::anyhow!("{e}"))?;
            let i = call(&h, "info", json!({}))?;
            println!("listening on {a}");
            println!("device ID {}", i["id_grouped"].as_str().unwrap_or(""));
            loop {
                std::thread::park();
            }
        }
        Cmd::Status { json } => {
            let o = call(&h, "overview", json!({}))?;
            if json {
                return print(&o);
            }
            println!(
                "{} {}",
                o["info"]["name"].as_str().unwrap_or(""),
                o["info"]["id_grouped"].as_str().unwrap_or("")
            );
            for d in o["devices"].as_array().into_iter().flatten() {
                println!(
                    "device {} {:<20} {:<8} {}",
                    d["id"]
                        .as_str()
                        .unwrap_or("")
                        .chars()
                        .take(7)
                        .collect::<String>(),
                    d["name"].as_str().unwrap_or(""),
                    d["state"].as_str().unwrap_or(""),
                    d["address"]
                        .as_str()
                        .filter(|a| !a.is_empty())
                        .or(d["last_address"].as_str())
                        .unwrap_or("-")
                );
            }
            for f in o["folders"].as_array().into_iter().flatten() {
                println!(
                    "folder {:<14} {:<16} {} files, {}  {}",
                    f["id"].as_str().unwrap_or(""),
                    f["state"].as_str().unwrap_or(""),
                    f["counts"]["files"],
                    size(f["counts"]["bytes"].as_u64().unwrap_or(0)),
                    f["path"].as_str().unwrap_or("")
                );
            }
            for p in o["pending_devices"].as_array().into_iter().flatten() {
                println!(
                    "pending device {} from {}",
                    p["id"].as_str().unwrap_or(""),
                    p["address"].as_str().unwrap_or("?")
                );
            }
            for p in o["pending_folders"].as_array().into_iter().flatten() {
                println!(
                    "offered folder {} ({}) by {}",
                    p["id"].as_str().unwrap_or(""),
                    p["label"].as_str().unwrap_or(""),
                    p["device"].as_str().unwrap_or("")
                );
            }
        }
        Cmd::Device { cmd } => match cmd {
            DeviceCmd::Add { id, name, address } => {
                let v = call(
                    &h,
                    "device_add",
                    json!({ "id": id, "name": name, "address": address }),
                )?;
                println!("paired {}", v["id"].as_str().unwrap_or(""));
            }
            DeviceCmd::List => print(&call(&h, "overview", json!({}))?["devices"])?,
            DeviceCmd::Remove { id } => {
                call(&h, "device_remove", json!({ "id": id }))?;
            }
            DeviceCmd::Pending => print(&call(&h, "overview", json!({}))?["pending_devices"])?,
        },
        Cmd::Folder { cmd } => match cmd {
            FolderCmd::Add {
                path,
                id,
                label,
                devices,
                create,
            } => {
                let v = call(
                    &h,
                    "folder_add",
                    json!({ "path": abs(path)?, "id": id, "label": label, "devices": devices, "create": create }),
                )?;
                println!("added folder {}", v["id"].as_str().unwrap_or(""));
            }
            FolderCmd::Accept {
                id,
                device,
                path,
                create,
            } => {
                call(
                    &h,
                    "folder_accept",
                    json!({ "id": id, "device": device, "path": abs(path)?, "create": create }),
                )?;
            }
            FolderCmd::List => print(&call(&h, "overview", json!({}))?["folders"])?,
            FolderCmd::Remove { id } => {
                call(&h, "folder_remove", json!({ "id": id }))?;
            }
            FolderCmd::Select {
                id,
                ignore,
                include,
            } => {
                call(
                    &h,
                    "folder_update",
                    json!({ "id": id, "ignore": ignore, "include": include }),
                )?;
            }
            FolderCmd::Pause { id } => {
                call(&h, "folder_pause", json!({ "id": id }))?;
            }
            FolderCmd::Resume { id } => {
                call(&h, "folder_resume", json!({ "id": id }))?;
            }
        },
        Cmd::Sync { device, folder } => {
            let v = call(&h, "sync", json!({ "device": device, "folder": folder }))?;
            let list = v.as_array().cloned().unwrap_or_default();
            if list.is_empty() {
                println!("no paired device shares a folder");
            }
            for s in &list {
                println!("{}", session_line(s));
            }
            if list.iter().any(|s| s["ok"] != true) {
                std::process::exit(2);
            }
        }
        Cmd::Scan { folder } => print(&call(&h, "scan", json!({ "folder": folder }))?)?,
        Cmd::Files {
            folder,
            deleted,
            filter,
        } => {
            let v = call(
                &h,
                "files",
                json!({ "folder": folder, "q": filter, "show": if deleted { "deleted" } else { "live" } }),
            )?;
            for f in v["files"].as_array().into_iter().flatten() {
                println!(
                    "{:>10}  {}  {}",
                    size(f["size"].as_u64().unwrap_or(0)),
                    f["hash"]
                        .as_str()
                        .unwrap_or("")
                        .chars()
                        .take(12)
                        .collect::<String>(),
                    f["path"].as_str().unwrap_or("")
                );
            }
            println!("{} entries", v["total"]);
        }
        Cmd::Conflicts { folder } => print(&call(&h, "conflicts", json!({ "folder": folder }))?)?,
        Cmd::Resolve { folder, path, keep } => print(&call(
            &h,
            "conflict_resolve",
            json!({ "folder": folder, "path": path, "keep": keep }),
        )?)?,
        Cmd::Versions { folder } => {
            for v in call(&h, "versions", json!({ "folder": folder }))?
                .as_array()
                .into_iter()
                .flatten()
            {
                println!(
                    "{:>10}  {}  {}",
                    size(v["size"].as_u64().unwrap_or(0)),
                    v["path"].as_str().unwrap_or(""),
                    v["id"].as_str().unwrap_or("")
                );
            }
        }
        Cmd::Restore { folder, version } => print(&call(
            &h,
            "version_restore",
            json!({ "folder": folder, "id": version }),
        )?)?,
        Cmd::Deletions { folder, decision } => {
            let cmd = match decision.as_str() {
                "approve" => "deletions_approve",
                "reject" => "deletions_reject",
                _ => bail!("decision must be approve or reject"),
            };
            print(&call(&h, cmd, json!({ "folder": folder }))?)?;
        }
        Cmd::Verify { folder } => {
            let v = call(&h, "verify", json!({ "folder": folder }))?;
            print(&v)?;
            if !v["mismatch"].as_array().is_none_or(|a| a.is_empty()) {
                std::process::exit(2);
            }
        }
        Cmd::Log { limit, json } => {
            let v = call(&h, "log", json!({ "limit": limit }))?;
            if json {
                return print(&v);
            }
            for s in v.as_array().into_iter().flatten() {
                println!("{}", session_line(s));
            }
        }
        Cmd::Set {
            up,
            down,
            name,
            listen,
            interval,
            watch,
            discovery,
        } => {
            print(&call(
                &h,
                "settings_save",
                json!({ "up_kib": up, "down_kib": down, "device_name": name, "listen": listen, "interval_secs": interval, "watch": watch, "discovery": discovery }),
            )?)?;
        }
    }
    Ok(())
}
