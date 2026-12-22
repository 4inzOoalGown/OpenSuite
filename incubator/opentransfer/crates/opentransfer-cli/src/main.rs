use anyhow::{anyhow, bail, Context};
use clap::{Parser, Subcommand};
use opentransfer_core::service::Host;
use opentransfer_core::text::TEXT_MAX;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, Read, Write};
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
    /// Send files or folders to paired devices
    Send {
        peer: String,
        /// Send to this device too (can be repeated)
        #[arg(long)]
        also: Vec<String>,
        #[arg(required = true)]
        paths: Vec<PathBuf>,
    },
    /// Send a text or link to paired devices
    SendText {
        peer: String,
        /// Send to this device too (can be repeated)
        #[arg(long)]
        also: Vec<String>,
        /// The text; - reads it from standard input
        text: String,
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

fn find_peers(h: &Host, first: String, also: Vec<String>) -> anyhow::Result<Vec<Value>> {
    std::iter::once(first)
        .chain(also)
        .map(|q| Ok(find_peer(h, &q)?["fingerprint"].clone()))
        .collect()
}

fn wait_sent(h: &Host, ids: &Value) -> anyhow::Result<()> {
    let mut open: Vec<Value> = ids.as_array().cloned().unwrap_or_default();
    let many = open.len() > 1;
    let mut shown: HashMap<String, (String, Instant)> = HashMap::new();
    let mut failed = Vec::new();
    while !open.is_empty() {
        let st = call(h, "state", json!({}))?;
        let live = st["transfers"].as_array().cloned().unwrap_or_default();
        let past = call(h, "history", json!({ "limit": 1000 }))?;
        open.retain(|id| {
            let find = |l: &[Value]| l.iter().find(|t| &t["id"] == id).cloned();
            let label = |t: &Value| match t["peer_name"].as_str() {
                Some(n) if many => format!("{n}: "),
                _ => String::new(),
            };
            let key = id.as_str().unwrap_or("").to_string();
            if let Some(t) = find(&live) {
                let s = t["status"].as_str().unwrap_or("").to_string();
                let old = shown.get(&key);
                if old.is_none_or(|(o, at)| *o != s || at.elapsed() > Duration::from_secs(2)) {
                    println!(
                        "{}{s}: {} of {}",
                        label(&t),
                        size(t["done_bytes"].as_u64().unwrap_or(0)),
                        size(t["total_bytes"].as_u64().unwrap_or(0))
                    );
                    shown.insert(key, (s, Instant::now()));
                }
                return true;
            }
            let Some(t) = find(past.as_array().map(Vec::as_slice).unwrap_or(&[])) else {
                return true;
            };
            println!("{}{}", label(&t), t["status"].as_str().unwrap_or(""));
            for f in t["files"].as_array().into_iter().flatten() {
                println!(
                    "  {}  {}  {}",
                    f["status"].as_str().unwrap_or(""),
                    f["hash"].as_str().unwrap_or(""),
                    f["path"].as_str().unwrap_or("")
                );
            }
            if t["status"] != "completed" {
                failed.push(format!(
                    "{}{}",
                    label(&t),
                    t["error"]["message"]
                        .as_str()
                        .unwrap_or("transfer did not complete")
                ));
            } else if t["kind"] != "text" {
                println!("checksum: {}", t["checksum"].as_str().unwrap_or("-"));
            }
            false
        });
        std::thread::sleep(Duration::from_millis(200));
    }
    if !failed.is_empty() {
        bail!("{}", failed.join("\n"));
    }
    Ok(())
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
                    let what = match o["kind"].as_str() {
                        Some("text") => "a text".to_string(),
                        _ => format!("{} files", o["file_count"]),
                    };
                    println!(
                        "\n{} ({}) wants to send {what}, {}:",
                        o["peer_name"].as_str().unwrap_or(""),
                        &o["peer_fp"].as_str().unwrap_or("")[..16],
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
                        let head = format!(
                            "{}: {}",
                            t["peer_name"].as_str().unwrap_or(""),
                            t["status"].as_str().unwrap_or("")
                        );
                        if t["kind"] != "text" {
                            println!("{head} checksum {}", t["checksum"].as_str().unwrap_or("-"));
                            continue;
                        }
                        println!("{head}");
                        if let Ok(v) = call(&h, "text", json!({ "id": t["id"] })) {
                            println!("{}", v["shown"].as_str().unwrap_or(""));
                        }
                    }
                }
                std::thread::sleep(Duration::from_millis(300));
            }
        }
        Cmd::Send { peer, also, paths } => {
            let fps = find_peers(&h, peer, also)?;
            let paths: Vec<PathBuf> = paths
                .iter()
                .map(|x| std::path::absolute(x).unwrap_or(x.clone()))
                .collect();
            let r = call(&h, "send", json!({ "fingerprints": fps, "paths": paths }))?;
            wait_sent(&h, &r["ids"])?;
        }
        Cmd::SendText { peer, also, text } => {
            let fps = find_peers(&h, peer, also)?;
            let text = if text == "-" {
                let mut s = String::new();
                std::io::stdin()
                    .take(TEXT_MAX as u64 + 1)
                    .read_to_string(&mut s)
                    .context("the text must be UTF-8")?;
                s
            } else {
                text
            };
            let r = call(
                &h,
                "send_text",
                json!({ "fingerprints": fps, "text": text }),
            )?;
            wait_sent(&h, &r["ids"])?;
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
                    match t["kind"].as_str() {
                        Some("text") => "text",
                        _ => t["checksum"].as_str().unwrap_or("-"),
                    }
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
