use anyhow::{anyhow, bail, Context};
use clap::{Parser, Subcommand};
use opentransfer_core::service::Host;
use serde_json::{json, Value};
use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// Private file transfer between paired devices on the local network
#[derive(Parser)]
#[command(name = "opentransfer", version)]
struct Cli {
    /// Folder that holds the device key and opentransfer.db
    #[arg(long, env = "OPENTRANSFER_DATA", global = true)]
    data: Option<PathBuf>,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Show this device: name, key fingerprint, data folder
    Info,
    /// Show or change settings
    Settings {
        #[arg(long)]
        name: Option<String>,
        #[arg(long)]
        download_dir: Option<PathBuf>,
        #[arg(long)]
        listen: Option<String>,
        #[arg(long)]
        port: Option<u16>,
        /// Local network discovery (mDNS): on or off
        #[arg(long)]
        discovery: Option<String>,
    },
    /// Show a pairing code and wait for the other device
    Invite {
        /// Address to put into the code (default: first local IPv4 address)
        #[arg(long)]
        address: Option<String>,
    },
    /// Pair with the device that shows this code
    Pair { code: String },
    /// List paired devices
    Peers,
    /// Remove a paired device; it can no longer send to or receive from this device
    Unpair { peer: String },
    /// Listen for transfers from paired devices; every transfer must be approved here
    Receive,
    /// Send files or folders to a paired device
    Send {
        peer: String,
        #[arg(required = true)]
        paths: Vec<PathBuf>,
    },
    /// Past transfers
    History,
    /// Security and pairing log
    Log,
    #[command(hide = true)]
    Ipc {
        cmd: String,
        #[arg(default_value = "{}")]
        args: String,
    },
    #[command(hide = true)]
    Serve,
}

fn default_data() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .or_else(|| std::env::var_os("XDG_DATA_HOME"))
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("org.openecosystem.opentransfer")
}

fn call(h: &Host, cmd: &str, args: Value) -> anyhow::Result<Value> {
    h.run(cmd, &args).map_err(|e| anyhow!("{e}"))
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

fn ask(q: &str) -> bool {
    print!("{q} [y/N] ");
    let _ = std::io::stdout().flush();
    let mut s = String::new();
    std::io::stdin().lock().read_line(&mut s).is_ok()
        && matches!(s.trim(), "y" | "Y" | "yes" | "j" | "ja")
}

fn find_peer(h: &Host, q: &str) -> anyhow::Result<Value> {
    let peers = call(h, "peers", json!({}))?;
    let ql = q.to_lowercase();
    let m: Vec<&Value> = peers
        .as_array()
        .into_iter()
        .flatten()
        .filter(|p| {
            p["fingerprint"]
                .as_str()
                .is_some_and(|f| f.starts_with(&ql))
                || p["name"].as_str().is_some_and(|n| n.to_lowercase() == ql)
        })
        .collect();
    match m.as_slice() {
        [p] => Ok((*p).clone()),
        [] => bail!("no paired device matches {q}"),
        _ => bail!("{q} matches more than one device; use more of the fingerprint"),
    }
}

fn wait_pairing(h: &Host, id: Option<&str>) -> anyhow::Result<()> {
    let mut asked = false;
    loop {
        let st = call(h, "state", json!({}))?;
        let p = st["pairings"]
            .as_array()
            .into_iter()
            .flatten()
            .rev()
            .find(|p| id.is_none_or(|i| p["id"] == i))
            .cloned();
        if let Some(p) = p {
            match p["status"].as_str().unwrap_or("") {
                "confirm" if !asked => {
                    asked = true;
                    println!("device:       {}", p["peer_name"].as_str().unwrap_or(""));
                    println!("fingerprint:  {}", p["peer_fp"].as_str().unwrap_or(""));
                    println!("verification: {}", p["sas"].as_str().unwrap_or(""));
                    let ok = ask("Does the other device show the same verification code?");
                    call(h, "pair_decide", json!({ "id": p["id"], "accept": ok }))?;
                    if ok {
                        println!("waiting for the other device to confirm…");
                    }
                }
                "paired" => {
                    println!("paired with {}", p["peer_name"].as_str().unwrap_or(""));
                    return Ok(());
                }
                "connecting" | "confirm" => {}
                s => bail!(
                    "pairing ended: {s} {}",
                    p["error"]["message"].as_str().unwrap_or("")
                ),
            }
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

fn serve(h: &Host) -> anyhow::Result<()> {
    let stdin = std::io::stdin();
    let mut out = std::io::stdout().lock();
    for line in stdin.lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let req: Value = match serde_json::from_str(&line) {
            Ok(v) => v,
            Err(e) => {
                writeln!(
                    out,
                    "{}",
                    json!({ "id": null, "err": format!("bad request: {e}") })
                )?;
                continue;
            }
        };
        let id = req["id"].clone();
        let cmd = req["cmd"].as_str().unwrap_or("");
        let r = match h.dispatch(cmd, &req["args"]) {
            Ok(v) => json!({ "id": id, "ok": v }),
            Err(e) => json!({ "id": id, "err": e }),
        };
        writeln!(out, "{r}")?;
        out.flush()?;
    }
    Ok(())
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    let data = cli.data.clone().unwrap_or_else(default_data);
    let h = Host::open(data).map_err(|e| anyhow!("{e}"))?;
    match cli.cmd {
        Cmd::Ipc { cmd, args } => {
            let args: Value = serde_json::from_str(&args).context("ipc arguments must be JSON")?;
            let out = match h.dispatch(&cmd, &args) {
                Ok(v) => json!({ "ok": v }),
                Err(e) => json!({ "err": e }),
            };
            println!("{out}");
        }
        Cmd::Serve => serve(&h)?,
        Cmd::Info => {
            let i = call(&h, "info", json!({}))?;
            println!("name:        {}", i["name"].as_str().unwrap_or(""));
            println!("fingerprint: {}", i["fingerprint"].as_str().unwrap_or(""));
            println!("short:       {}", i["short"].as_str().unwrap_or(""));
            println!("data:        {}", i["data"].as_str().unwrap_or(""));
        }
        Cmd::Settings {
            name,
            download_dir,
            listen,
            port,
            discovery,
        } => {
            let mut s = call(&h, "settings", json!({}))?;
            let changed = name.is_some()
                || download_dir.is_some()
                || listen.is_some()
                || port.is_some()
                || discovery.is_some();
            if let Some(v) = name {
                s["device_name"] = json!(v);
            }
            if let Some(v) = download_dir {
                s["download_dir"] = json!(v);
            }
            if let Some(v) = listen {
                s["listen_addr"] = json!(v);
            }
            if let Some(v) = port {
                s["port"] = json!(v);
            }
            if let Some(v) = discovery {
                s["discovery"] = json!(matches!(v.as_str(), "on" | "true" | "1"));
            }
            if changed {
                s = call(&h, "save_settings", json!({ "settings": s }))?;
            }
            println!("{}", serde_json::to_string_pretty(&s)?);
        }
        Cmd::Invite { address } => {
            let inv = call(&h, "invite_start", json!({ "address": address }))?;
            println!("pairing code: {}", inv["code"].as_str().unwrap_or(""));
            println!("address:      {}", inv["address"].as_str().unwrap_or(""));
            println!("Enter this code on the other device. Waiting (10 minutes)…");
            wait_pairing(&h, None)?;
        }
        Cmd::Pair { code } => {
            let r = call(&h, "pair", json!({ "code": code }))?;
            wait_pairing(&h, r["id"].as_str())?;
        }
        Cmd::Peers => {
            let peers = call(&h, "peers", json!({}))?;
            println!(
                "{:<24} {:<22} {:<10} FINGERPRINT",
                "NAME", "ADDRESS", "CHECK"
            );
            for p in peers.as_array().into_iter().flatten() {
                println!(
                    "{:<24} {:<22} {:<10} {}",
                    p["name"].as_str().unwrap_or(""),
                    p["address"].as_str().unwrap_or(""),
                    p["sas"].as_str().unwrap_or(""),
                    p["fingerprint"].as_str().unwrap_or("")
                );
            }
        }
        Cmd::Unpair { peer } => {
            let p = find_peer(&h, &peer)?;
            call(&h, "unpair", json!({ "fingerprint": p["fingerprint"] }))?;
            println!("removed {}", p["name"].as_str().unwrap_or(""));
        }
        Cmd::Receive => {
            let st = call(&h, "set_receive", json!({ "enabled": true }))?;
            let dir = call(&h, "settings", json!({}))?["download_dir"].clone();
            println!(
                "listening on {} (paired devices only), saving to {}",
                st["listening"].as_str().unwrap_or(""),
                dir.as_str().unwrap_or("")
            );
            println!("Ctrl+C stops receiving.");
            let mut seen = std::collections::HashSet::new();
            loop {
                let st = call(&h, "state", json!({}))?;
                for o in st["offers"].as_array().into_iter().flatten() {
                    let id = o["id"].as_str().unwrap_or("").to_string();
                    if !seen.insert(id.clone()) {
                        continue;
                    }
                    println!(
                        "\n{} ({}) wants to send {} files, {}:",
                        o["peer_name"].as_str().unwrap_or(""),
                        &o["peer_fp"].as_str().unwrap_or("")[..16],
                        o["file_count"],
                        size(o["total"].as_u64().unwrap_or(0))
                    );
                    for f in o["files"].as_array().into_iter().flatten().take(20) {
                        println!(
                            "  {:>10}  {} -> {}",
                            size(f["size"].as_u64().unwrap_or(0)),
                            f["path"].as_str().unwrap_or(""),
                            f["dest"].as_str().unwrap_or("")
                        );
                    }
                    let ok = ask("Accept?");
                    call(&h, "offer_decide", json!({ "id": id, "accept": ok }))?;
                }
                for t in call(&h, "history", json!({ "limit": 20 }))?
                    .as_array()
                    .into_iter()
                    .flatten()
                {
                    let id = format!("done-{}", t["id"].as_str().unwrap_or(""));
                    if t["direction"] == "in"
                        && seen.contains(t["id"].as_str().unwrap_or(""))
                        && seen.insert(id)
                    {
                        println!(
                            "{}: {} checksum {}",
                            t["peer_name"].as_str().unwrap_or(""),
                            t["status"].as_str().unwrap_or(""),
                            t["checksum"].as_str().unwrap_or("-")
                        );
                    }
                }
                std::thread::sleep(Duration::from_millis(300));
            }
        }
        Cmd::Send { peer, paths } => {
            let p = find_peer(&h, &peer)?;
            let paths: Vec<PathBuf> = paths
                .iter()
                .map(|x| std::path::absolute(x).unwrap_or(x.clone()))
                .collect();
            let r = call(
                &h,
                "send",
                json!({ "fingerprint": p["fingerprint"], "paths": paths }),
            )?;
            let id = r["id"].as_str().unwrap_or("").to_string();
            let mut last = Instant::now() - Duration::from_secs(5);
            let mut status = String::new();
            loop {
                let st = call(&h, "state", json!({}))?;
                if let Some(t) = st["transfers"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .find(|t| t["id"] == id.as_str())
                {
                    let s = t["status"].as_str().unwrap_or("").to_string();
                    if s != status || last.elapsed() > Duration::from_secs(2) {
                        println!(
                            "{s}: {} of {}",
                            size(t["done_bytes"].as_u64().unwrap_or(0)),
                            size(t["total_bytes"].as_u64().unwrap_or(0))
                        );
                        status = s;
                        last = Instant::now();
                    }
                } else if let Some(t) = call(&h, "history", json!({ "limit": 50 }))?
                    .as_array()
                    .into_iter()
                    .flatten()
                    .find(|t| t["id"] == id.as_str())
                {
                    println!("{}", t["status"].as_str().unwrap_or(""));
                    for f in t["files"].as_array().into_iter().flatten() {
                        println!(
                            "  {}  {}  {}",
                            f["status"].as_str().unwrap_or(""),
                            f["hash"].as_str().unwrap_or(""),
                            f["path"].as_str().unwrap_or("")
                        );
                    }
                    if t["status"] != "completed" {
                        bail!(
                            "{}",
                            t["error"]["message"]
                                .as_str()
                                .unwrap_or("transfer did not complete")
                        );
                    }
                    println!("checksum: {}", t["checksum"].as_str().unwrap_or("-"));
                    break;
                }
                std::thread::sleep(Duration::from_millis(200));
            }
        }
        Cmd::History => {
            for t in call(&h, "history", json!({}))?
                .as_array()
                .into_iter()
                .flatten()
            {
                println!(
                    "{} {:<4} {:<18} {:<20} {:>10} {}",
                    t["started"],
                    t["direction"].as_str().unwrap_or(""),
                    t["status"].as_str().unwrap_or(""),
                    t["peer_name"].as_str().unwrap_or(""),
                    size(t["total_bytes"].as_u64().unwrap_or(0)),
                    t["checksum"].as_str().unwrap_or("-")
                );
            }
        }
        Cmd::Log => {
            for e in call(&h, "events", json!({}))?
                .as_array()
                .into_iter()
                .flatten()
            {
                println!(
                    "{} {:<22} {} {}",
                    e["ts"],
                    e["kind"].as_str().unwrap_or(""),
                    e["peer"].as_str().unwrap_or("-"),
                    e["detail"]
                );
            }
        }
    }
    Ok(())
}
