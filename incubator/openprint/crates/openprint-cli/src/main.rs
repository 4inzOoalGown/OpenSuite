use anyhow::bail;
use clap::{Parser, Subcommand};
use openprint_core::service::Host;
use serde_json::{json, Value};
use std::path::PathBuf;

/// 3D printer management for Moonraker (Klipper), OctoPrint and PrusaLink printers
#[derive(Parser)]
#[command(name = "openprint", version)]
struct Cli {
    /// Folder that holds openprint.sqlite
    #[arg(long, env = "OPENPRINT_DATA", global = true)]
    data: Option<PathBuf>,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// List printers with their last known state
    Printers {
        #[arg(long)]
        json: bool,
    },
    /// Ask every printer for its state now
    Poll {
        #[arg(long)]
        json: bool,
    },
    /// Add a printer
    Add {
        name: String,
        /// moonraker, octoprint or prusalink
        kind: String,
        url: String,
        /// none, api_key or digest (PrusaLink only)
        #[arg(long, default_value = "none")]
        auth: String,
        #[arg(long)]
        user: Option<String>,
        /// Read the API key or password from this environment variable
        #[arg(long)]
        secret_env: Option<String>,
        /// Store the credential in a plaintext file when no system keychain is available
        #[arg(long)]
        allow_plaintext: bool,
        #[arg(long, default_value_t = 1)]
        profile: i64,
    },
    /// Check a G-code file against the safety rules without sending it
    Check {
        file: PathBuf,
        #[arg(long)]
        printer: Option<i64>,
        #[arg(long)]
        json: bool,
    },
    /// Print history
    History {
        #[arg(long)]
        json: bool,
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
    base.join("org.openecosystem.openprint")
}

fn call(h: &Host, cmd: &str, args: Value) -> anyhow::Result<Value> {
    h.run(cmd, &args).map_err(|e| anyhow::anyhow!("{e}"))
}

fn pct(v: &Value) -> String {
    v.as_f64()
        .map(|p| format!("{:.0} %", p * 100.0))
        .unwrap_or_else(|| "–".into())
}

fn temp(st: &Value, id: &str) -> String {
    st["heaters"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|h| h["id"] == id)
        .map(|h| {
            format!(
                "{}/{}",
                h["actual"]
                    .as_f64()
                    .map_or("–".into(), |x| format!("{x:.0}")),
                h["target"]
                    .as_f64()
                    .map_or("–".into(), |x| format!("{x:.0}"))
            )
        })
        .unwrap_or_else(|| "–".into())
}

fn table(list: &Value) {
    println!(
        "{:<4} {:<24} {:<10} {:<10} {:>7} {:>9} {:>9}  URL",
        "ID", "NAME", "API", "STATE", "DONE", "NOZZLE", "BED"
    );
    for p in list.as_array().into_iter().flatten() {
        let st = &p["status"];
        println!(
            "{:<4} {:<24} {:<10} {:<10} {:>7} {:>9} {:>9}  {}{}",
            p["id"],
            p["name"].as_str().unwrap_or(""),
            p["kind"].as_str().unwrap_or(""),
            p["phase"].as_str().unwrap_or(""),
            pct(&st["progress"]),
            temp(st, "tool0"),
            temp(st, "bed"),
            p["url"].as_str().unwrap_or(""),
            if p["encrypted"] == true {
                ""
            } else {
                "  (unencrypted)"
            }
        );
    }
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    let data = cli.data.clone().unwrap_or_else(default_data);
    let h = Host::system(data);
    match cli.cmd {
        Cmd::Ipc { cmd, args } => {
            let a: Value = serde_json::from_str(&args)?;
            let out = match h.dispatch(&cmd, &a) {
                Ok(v) => json!({ "ok": v }),
                Err(e) => json!({ "err": e }),
            };
            println!("{out}");
        }
        Cmd::Printers { json } => {
            let v = call(&h, "printers", json!({}))?;
            if json {
                println!("{}", serde_json::to_string_pretty(&v)?);
            } else {
                table(&v);
            }
        }
        Cmd::Poll { json } => {
            let v = call(&h, "poll", json!({}))?;
            if json {
                println!("{}", serde_json::to_string_pretty(&v)?);
            } else {
                table(&v["printers"]);
                for e in v["events"].as_array().into_iter().flatten() {
                    println!(
                        "event: {} {} {}",
                        e["printer_name"].as_str().unwrap_or(""),
                        e["kind"].as_str().unwrap_or(""),
                        e["file"].as_str().unwrap_or("")
                    );
                }
            }
        }
        Cmd::Add {
            name,
            kind,
            url,
            auth,
            user,
            secret_env,
            allow_plaintext,
            profile,
        } => {
            let secret = match secret_env {
                Some(var) => match std::env::var(&var) {
                    Ok(v) => Some(v),
                    Err(_) => bail!("environment variable {var} is not set"),
                },
                None => None,
            };
            let v = call(
                &h,
                "save_printer",
                json!({ "printer": { "name": name, "kind": kind, "url": url, "auth": auth, "user": user, "profile_id": profile },
                        "secret": secret, "allow_plaintext": allow_plaintext }),
            )?;
            println!(
                "added printer {} ({}); credential: {}",
                v["id"],
                v["name"].as_str().unwrap_or(""),
                v["secret_in"].as_str().unwrap_or("none")
            );
            if v["secret_in"] == "file" {
                eprintln!("warning: the credential is stored UNENCRYPTED in a plaintext file because no system keychain is available");
            }
        }
        Cmd::Check {
            file,
            printer,
            json,
        } => {
            let v = call(
                &h,
                "check_file",
                json!({ "path": file, "printer_id": printer }),
            )?;
            if json {
                println!("{}", serde_json::to_string_pretty(&v)?);
            } else {
                let c = &v["check"];
                println!(
                    "{}: {} lines, sha256 {}",
                    v["name"].as_str().unwrap_or(""),
                    c["lines"],
                    c["sha256"].as_str().unwrap_or("")
                );
                for f in c["findings"].as_array().into_iter().flatten() {
                    println!(
                        "  line {:>6}  {:<10} {:<20} {}",
                        f["line"].as_u64().unwrap_or(0),
                        f["code"].as_str().unwrap_or(""),
                        f["rule"].as_str().unwrap_or(""),
                        f["text"].as_str().unwrap_or("")
                    );
                }
                if v["blocked"] == true {
                    println!(
                        "blocked: {} findings",
                        c["findings"].as_array().map_or(0, |a| a.len()) as u64
                            + c["more_findings"].as_u64().unwrap_or(0)
                    );
                    std::process::exit(2);
                }
                println!("ok: no blocked commands");
            }
        }
        Cmd::History { json } => {
            let v = call(&h, "history", json!({}))?;
            if json {
                println!("{}", serde_json::to_string_pretty(&v)?);
            } else {
                for r in v.as_array().into_iter().flatten() {
                    println!(
                        "{:<6} {:<20} {:<30} {:<10} {:>8} {:>8}",
                        r["id"],
                        r["printer_name"].as_str().unwrap_or(""),
                        r["file"].as_str().unwrap_or(""),
                        r["state"].as_str().unwrap_or(""),
                        r["duration_s"]
                            .as_f64()
                            .map_or("–".into(), |d| format!("{:.0} min", d / 60.0)),
                        r["filament_g"]
                            .as_f64()
                            .map_or("–".into(), |g| format!("{g:.1} g"))
                    );
                }
            }
        }
    }
    Ok(())
}
