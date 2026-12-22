use anyhow::{bail, Context};
use clap::{Args, Parser, Subcommand};
use openobd_core::service::Host;
use openobd_core::sim::{Scenario, SimConfig};
use serde_json::{json, Value};
use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// Read-only OBD-II diagnostics for ELM327-compatible adapters (serial, USB, Wi-Fi) with a built-in simulator
#[derive(Parser)]
#[command(name = "openobd", version)]
struct Cli {
    /// Folder that holds openobd.sqlite3
    #[arg(long, env = "OPENOBD_DATA", global = true)]
    data: Option<PathBuf>,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Args, Clone)]
struct Target {
    /// Built-in simulator scenario: can11, can29, iso9141, bmw_e70, peugeot_206, no_vehicle
    #[arg(long, conflicts_with_all = ["serial", "tcp"])]
    sim: Option<String>,
    /// Serial port of the adapter, for example /dev/ttyUSB0 or COM3
    #[arg(long, conflicts_with = "tcp")]
    serial: Option<String>,
    #[arg(long, default_value_t = 38400)]
    baud: u32,
    /// Wi-Fi adapter as host:port, for example 192.168.0.10:35000
    #[arg(long)]
    tcp: Option<String>,
    /// OBD protocol 1-9, 0 = automatic
    #[arg(long, default_value_t = 0)]
    protocol: u8,
    /// Simulator only: engine switched off (ignition on)
    #[arg(long)]
    engine_off: bool,
}

impl Target {
    fn args(&self) -> anyhow::Result<Value> {
        Ok(match (&self.sim, &self.serial, &self.tcp) {
            (Some(s), _, _) => {
                json!({ "kind": "simulator", "scenario": s, "protocol": self.protocol, "engine_running": !self.engine_off })
            }
            (_, Some(p), _) => {
                json!({ "kind": "serial", "port": p, "baud": self.baud, "protocol": self.protocol })
            }
            (_, _, Some(a)) => json!({ "kind": "tcp", "address": a, "protocol": self.protocol }),
            _ => bail!("give --sim <scenario>, --serial <port> or --tcp <host:port>"),
        })
    }
}

#[derive(Subcommand)]
enum Cmd {
    /// List serial ports
    Ports,
    /// Connect, identify the vehicle and read trouble codes, freeze frames and readiness
    Scan {
        #[command(flatten)]
        target: Target,
        #[arg(long)]
        json: bool,
    },
    /// Read live values for some seconds
    Live {
        #[command(flatten)]
        target: Target,
        /// Hex PIDs separated by commas
        #[arg(long, default_value = "0C,0D,05")]
        pids: String,
        #[arg(long, default_value_t = 5)]
        seconds: u64,
        #[arg(long, default_value_t = 500)]
        interval_ms: u64,
        /// Record into the database under this name
        #[arg(long)]
        log: Option<String>,
    },
    /// Clear trouble codes (mode 04); needs the setting, engine off and typing CLEAR
    ClearDtcs {
        #[command(flatten)]
        target: Target,
    },
    /// Read identification and coding values of all control units (read only) and save them
    Coding {
        #[command(flatten)]
        target: Target,
        /// auto, bmw_e or kwp
        #[arg(long, default_value = "auto")]
        profile: String,
        /// Try every coding block (can take hours)
        #[arg(long)]
        deep: bool,
        /// Also write a JSON file into this folder
        #[arg(long)]
        dir: Option<PathBuf>,
    },
    /// Read the fault codes of all control units of a BMW E series (read only)
    Faults {
        #[command(flatten)]
        target: Target,
        /// Also write a JSON file into this folder
        #[arg(long)]
        dir: Option<PathBuf>,
    },
    /// Saved coding values
    Codings,
    /// Compare two saved sets of coding values
    CodingDiff { a: i64, b: i64 },
    /// Run the ELM327 simulator on a loopback TCP port or a pseudo-terminal (Linux)
    Simulate {
        #[arg(long, default_value = "can11")]
        scenario: String,
        /// Loopback address, for example 127.0.0.1:35000 (port 0 picks a free port)
        #[arg(long)]
        tcp: Option<String>,
        #[arg(long)]
        pty: bool,
        #[arg(long)]
        engine_off: bool,
    },
    /// Decode a VIN offline
    DecodeVin { vin: String },
    /// Decode a trouble code offline
    DecodeDtc { code: String },
    /// Show or change settings
    Settings {
        #[arg(long)]
        allow_clear: Option<bool>,
        #[arg(long)]
        poll_interval_ms: Option<u64>,
        #[arg(long)]
        log_interval_ms: Option<u64>,
    },
    /// Vehicle profiles
    Profiles,
    /// Saved diagnostic reports
    Reports,
    /// Export a report as HTML, Markdown and JSON
    ReportExport {
        id: i64,
        #[arg(long)]
        dir: PathBuf,
        #[arg(long, default_value = "en")]
        lang: String,
        /// Also write the OpenGarage JSON file
        #[arg(long)]
        garage: bool,
    },
    /// Recorded logs
    Logs,
    /// Export a log as CSV
    LogExport {
        id: i64,
        #[arg(long)]
        dir: PathBuf,
    },
    #[command(hide = true)]
    Ipc {
        cmd: String,
        #[arg(default_value = "{}")]
        args: String,
    },
    #[command(hide = true)]
    IpcServe,
}

fn default_data() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .or_else(|| std::env::var_os("XDG_DATA_HOME"))
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("org.openecosystem.openobd")
}

fn call(h: &Host, cmd: &str, args: Value) -> anyhow::Result<Value> {
    h.run(cmd, &args)
        .map_err(|e| anyhow::anyhow!("{} ({})", e.message, e.code))
}

fn num(v: &Value, dec: usize) -> String {
    v.as_f64()
        .map(|x| format!("{x:.dec$}"))
        .unwrap_or_else(|| "not available".into())
}

fn print_scan(s: &Value) {
    let a = &s["adapter"];
    println!(
        "Source:    {} {}{}",
        s["source"]["kind"].as_str().unwrap_or(""),
        s["source"]["target"].as_str().unwrap_or(""),
        if s["source"]["simulated"] == true {
            " (SIMULATOR)"
        } else {
            " (real adapter: not verified by the developers)"
        }
    );
    println!(
        "Adapter:   {} {}",
        a["id"].as_str().unwrap_or(""),
        a["stn"].as_str().unwrap_or("")
    );
    println!("Voltage:   {} V", num(&a["voltage"], 1));
    println!(
        "Protocol:  {} {}",
        a["protocol_name"].as_str().unwrap_or(""),
        if a["auto"] == true { "(automatic)" } else { "" }
    );
    let v = &s["vehicle"];
    let vi = &v["vin_info"];
    println!(
        "VIN:       {}",
        v["vin"].as_str().unwrap_or("not available")
    );
    if vi.is_object() {
        println!(
            "           region {}, check digit {}, model year {}",
            vi["region"].as_str().unwrap_or("unknown"),
            vi["check_digit"].as_str().unwrap_or(""),
            vi["model_years"]
        );
    }
    println!(
        "Standard:  {}",
        v["obd_standard_name"].as_str().unwrap_or("not available")
    );
    println!(
        "Fuel:      {}",
        v["fuel_type_key"].as_str().unwrap_or("not available")
    );
    println!("MIL:       {}", if v["mil"] == true { "ON" } else { "off" });
    for e in v["ecus"].as_array().into_iter().flatten() {
        println!(
            "ECU {}: {} calibration {}",
            e["id"].as_str().unwrap_or(""),
            e["name"].as_str().unwrap_or("-"),
            e["calibration_ids"]
        );
    }
    println!("\nTrouble codes:");
    let list = s["dtcs"]["dtcs"].as_array().cloned().unwrap_or_default();
    if list.is_empty() {
        println!("  none reported");
    }
    for d in list {
        println!(
            "  {} {:<9} ECU {:<8} {} {}, description not available",
            d["code"].as_str().unwrap_or(""),
            d["kind"].as_str().unwrap_or(""),
            d["ecu"].as_str().unwrap_or(""),
            d["system"].as_str().unwrap_or(""),
            d["scope"].as_str().unwrap_or("")
        );
    }
    for f in s["dtcs"]["freeze"].as_array().into_iter().flatten() {
        println!(
            "\nFreeze frame for {} (ECU {}):",
            f["dtc"].as_str().unwrap_or(""),
            f["ecu"].as_str().unwrap_or("")
        );
        for x in f["values"].as_array().into_iter().flatten() {
            println!(
                "  {:<14} {} {}",
                x["key"].as_str().unwrap_or(""),
                num(&x["value"], 1),
                x["unit"].as_str().unwrap_or("")
            );
        }
    }
    for r in v["readiness"].as_array().into_iter().flatten() {
        println!("\nReadiness ECU {}:", r["ecu"].as_str().unwrap_or(""));
        for m in r["monitors"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|m| m["available"] == true)
        {
            println!(
                "  {:<20} {}",
                m["key"].as_str().unwrap_or(""),
                if m["complete"] == true {
                    "complete"
                } else {
                    "incomplete"
                }
            );
        }
    }
}

fn ipc_serve(h: &Host) -> anyhow::Result<()> {
    let stdin = std::io::stdin();
    let mut out = std::io::stdout();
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
    h.stop_live();
    Ok(())
}

fn wait_units(h: &Host) -> anyhow::Result<Value> {
    let mut last = String::new();
    loop {
        let p = call(h, "coding_status", json!({}))?;
        if p["running"] != true {
            return Ok(p);
        }
        let l = format!("{} {}", p["phase"], p["unit"]);
        if l != last {
            eprintln!("{l} {}/{}", p["done"], p["total"]);
            last = l;
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    let data = cli.data.clone().unwrap_or_else(default_data);
    let h = Host::new(data);
    match cli.cmd {
        Cmd::Ipc { cmd, args } => {
            let args: Value = serde_json::from_str(&args).context("ipc arguments must be JSON")?;
            let out = match h.dispatch(&cmd, &args) {
                Ok(v) => json!({ "ok": v }),
                Err(e) => json!({ "err": e }),
            };
            println!("{out}");
        }
        Cmd::IpcServe => ipc_serve(&h)?,
        Cmd::Ports => {
            let p = call(&h, "ports", json!({}))?;
            if p.as_array().is_none_or(|a| a.is_empty()) {
                println!("no serial ports found");
            }
            for x in p.as_array().into_iter().flatten() {
                println!(
                    "{:<24} {:<10} {}",
                    x["name"].as_str().unwrap_or(""),
                    x["kind"].as_str().unwrap_or(""),
                    x["detail"].as_str().unwrap_or("")
                );
            }
        }
        Cmd::Scan { target, json } => {
            let s = call(&h, "connect", target.args()?)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&s)?);
            } else {
                print_scan(&s);
            }
        }
        Cmd::Live {
            target,
            pids,
            seconds,
            interval_ms,
            log,
        } => {
            call(&h, "connect", target.args()?)?;
            let list: Vec<String> = pids
                .split(',')
                .map(|x| x.trim().to_uppercase())
                .filter(|x| !x.is_empty())
                .collect();
            call(
                &h,
                "live_start",
                json!({ "pids": list, "interval_ms": interval_ms }),
            )?;
            if let Some(name) = &log {
                let l = call(&h, "log_start", json!({ "name": name }))?;
                println!("recording into log {}", l["id"]);
            }
            let end = Instant::now() + Duration::from_secs(seconds);
            let mut since = 0u64;
            while Instant::now() < end {
                std::thread::sleep(Duration::from_millis(interval_ms.max(200)));
                let r = call(&h, "live_read", json!({ "since": since }))?;
                since = r["seq"].as_u64().unwrap_or(since);
                let mut parts = vec![];
                for p in &list {
                    let d = u8::from_str_radix(p, 16)
                        .ok()
                        .and_then(openobd_core::pids::def);
                    let v = &r["latest"][p]["value"];
                    let e = &r["errors"][p]["code"];
                    parts.push(match (d, v.as_f64()) {
                        (Some(d), Some(x)) => {
                            format!("{} {x:.*} {}", d.key, d.decimals as usize, d.unit)
                        }
                        _ => format!("{p} {}", e.as_str().unwrap_or("no value")),
                    });
                }
                let f = &r["fuel"];
                if f["available"] == true {
                    parts.push(format!(
                        "fuel estimate {} L/h ({})",
                        num(&f["l_per_h"], 2),
                        f["method"].as_str().unwrap_or("")
                    ));
                }
                println!("{}", parts.join(" | "));
            }
            if log.is_some() {
                let l = call(&h, "log_stop", json!({}))?;
                println!("log {} stopped with {} rows", l["id"], l["rows"]);
            }
            call(&h, "live_stop", json!({}))?;
        }
        Cmd::ClearDtcs { target } => {
            call(&h, "connect", target.args()?)?;
            let p = call(&h, "clear_prepare", json!({}))?;
            println!(
                "Clearing trouble codes (OBD mode 04) for VIN {}:",
                p["vin"].as_str().unwrap_or("unknown")
            );
            println!(
                "- erases {} stored and {} pending codes and the freeze frame data",
                p["stored"], p["pending"]
            );
            println!("- resets all readiness monitors to incomplete; the vehicle may fail an emissions inspection until they complete again");
            println!("- permanent codes stay until the control unit has verified the repair");
            println!("- the MIL goes off, but comes back if the fault is still present");
            print!("Type CLEAR to continue: ");
            std::io::stdout().flush()?;
            let mut s = String::new();
            std::io::stdin().read_line(&mut s)?;
            if s.trim() != "CLEAR" {
                bail!("cancelled, nothing was sent");
            }
            let r = call(
                &h,
                "clear_dtcs",
                json!({ "token": p["token"], "acknowledged": true }),
            )?;
            println!("acknowledged by {}", r["result"]["acknowledged_by"]);
        }
        Cmd::Coding {
            target,
            profile,
            deep,
            dir,
        } => {
            call(&h, "connect", target.args()?)?;
            call(
                &h,
                "coding_start",
                json!({ "profile": profile, "deep": deep }),
            )?;
            let p = wait_units(&h)?;
            if let Some(e) = p["error"].as_object() {
                eprintln!("error: {}", e["message"].as_str().unwrap_or(""));
            }
            let Some(id) = p["result"].as_i64() else {
                bail!("nothing was saved");
            };
            let c = call(&h, "coding_get", json!({ "id": id }))?;
            for u in c["units"].as_array().into_iter().flatten() {
                println!(
                    "{} {}",
                    u["addr"].as_str().unwrap_or(""),
                    u["name"].as_str().unwrap_or("")
                );
                for k in ["ident", "coding"] {
                    for i in u[k].as_array().into_iter().flatten() {
                        println!(
                            "  {:<8} {}",
                            i["id"].as_str().unwrap_or(""),
                            i["data"].as_str().unwrap_or("")
                        );
                    }
                }
            }
            println!("saved as {id}, complete: {}", c["complete"]);
            if let Some(d) = dir {
                let f = call(
                    &h,
                    "coding_export",
                    json!({ "id": id, "dir": std::path::absolute(d)? }),
                )?;
                println!("{}", f["path"].as_str().unwrap_or(""));
            }
        }
        Cmd::Faults { target, dir } => {
            call(&h, "connect", target.args()?)?;
            call(&h, "faults_start", json!({}))?;
            let p = wait_units(&h)?;
            if let Some(e) = p["error"].as_object() {
                eprintln!("error: {}", e["message"].as_str().unwrap_or(""));
            }
            let c = call(&h, "faults", json!({}))?;
            if c.is_null() {
                bail!("no control unit was read");
            }
            for u in c["units"].as_array().into_iter().flatten() {
                let t = |k: &str| u[k].as_str().unwrap_or("").to_string();
                let l = u["faults"].as_array().map_or(0, |f| f.len());
                match u["result"].as_str() {
                    Some("ok") => println!("{} {}: {l} fault codes", t("addr"), t("name")),
                    _ => println!(
                        "{} {}: not read ({} {})",
                        t("addr"),
                        t("name"),
                        t("result"),
                        t("detail")
                    ),
                }
                for f in u["faults"].as_array().into_iter().flatten() {
                    println!(
                        "  {} {} {}{}",
                        f["code"].as_str().unwrap_or(""),
                        f["state"].as_str().unwrap_or(""),
                        f["symptom"].as_str().unwrap_or("-"),
                        if f["lamp"] == true { " lamp" } else { "" }
                    );
                }
            }
            println!("complete: {}", c["complete"]);
            if let Some(d) = dir {
                let f = call(
                    &h,
                    "faults_export",
                    json!({ "dir": std::path::absolute(d)? }),
                )?;
                println!("{}", f["path"].as_str().unwrap_or(""));
            }
        }
        Cmd::Codings => println!(
            "{}",
            serde_json::to_string_pretty(&call(&h, "codings", json!({}))?)?
        ),
        Cmd::CodingDiff { a, b } => println!(
            "{}",
            serde_json::to_string_pretty(&call(&h, "coding_diff", json!({ "a": a, "b": b }))?)?
        ),
        Cmd::Simulate {
            scenario,
            tcp,
            pty,
            engine_off,
        } => {
            let sc = Scenario::parse(&scenario).context("unknown scenario")?;
            let mut cfg = SimConfig::new(sc);
            cfg.engine_running = !engine_off;
            let srv = match (tcp, pty) {
                (Some(a), false) => openobd_core::simserver::serve_tcp(&a, cfg)?,
                #[cfg(unix)]
                (None, true) => openobd_core::simserver::serve_pty(cfg)?,
                _ => bail!("give --tcp <127.0.0.1:port> or --pty (pseudo-terminals only on Linux and macOS)"),
            };
            println!("SIMULATOR {scenario} listening on {}", srv.endpoint);
            std::io::stdout().flush()?;
            let mut s = String::new();
            while std::io::stdin().read_line(&mut s)? > 0 {
                s.clear();
            }
            srv.stop();
        }
        Cmd::DecodeVin { vin } => println!(
            "{}",
            serde_json::to_string_pretty(&call(&h, "decode_vin", json!({ "vin": vin }))?)?
        ),
        Cmd::DecodeDtc { code } => println!(
            "{}",
            serde_json::to_string_pretty(&call(&h, "decode_dtc", json!({ "code": code }))?)?
        ),
        Cmd::Settings {
            allow_clear,
            poll_interval_ms,
            log_interval_ms,
        } => {
            let mut s = call(&h, "settings", json!({}))?;
            if let Some(x) = allow_clear {
                s["allow_clear_dtc"] = json!(x);
            }
            if let Some(x) = poll_interval_ms {
                s["poll_interval_ms"] = json!(x);
            }
            if let Some(x) = log_interval_ms {
                s["log_interval_ms"] = json!(x);
            }
            if allow_clear.is_some() || poll_interval_ms.is_some() || log_interval_ms.is_some() {
                s = call(&h, "save_settings", json!({ "settings": s }))?;
            }
            println!("{}", serde_json::to_string_pretty(&s)?);
        }
        Cmd::Profiles => {
            for p in call(&h, "profiles", json!({}))?
                .as_array()
                .into_iter()
                .flatten()
            {
                println!(
                    "{} {:<24} {} {}",
                    p["vin"].as_str().unwrap_or(""),
                    p["name"].as_str().unwrap_or(""),
                    p["fuel"].as_str().unwrap_or(""),
                    p["notes"].as_str().unwrap_or("").replace('\n', " ")
                );
            }
        }
        Cmd::Reports => {
            for r in call(&h, "reports", json!({}))?
                .as_array()
                .into_iter()
                .flatten()
            {
                println!(
                    "{:>4} {} {} {} codes{}",
                    r["id"],
                    openobd_core::iso(r["created"].as_i64().unwrap_or(0)),
                    r["vin"].as_str().unwrap_or("-"),
                    r["dtcs"],
                    if r["simulated"] == true {
                        " SIMULATOR"
                    } else {
                        ""
                    }
                );
            }
        }
        Cmd::ReportExport {
            id,
            dir,
            lang,
            garage,
        } => {
            let r = call(
                &h,
                "report_export",
                json!({ "id": id, "dir": dir.display().to_string(), "lang": lang }),
            )?;
            for p in r["paths"].as_array().into_iter().flatten() {
                println!("{}", p.as_str().unwrap_or(""));
            }
            if garage {
                println!(
                    "{}",
                    call(
                        &h,
                        "garage_export",
                        json!({ "id": id, "dir": dir.display().to_string() })
                    )?["path"]
                        .as_str()
                        .unwrap_or("")
                );
            }
        }
        Cmd::Logs => {
            for l in call(&h, "logs", json!({}))?
                .as_array()
                .into_iter()
                .flatten()
            {
                println!(
                    "{:>4} {} {:<24} {} rows{}",
                    l["id"],
                    openobd_core::iso(l["started"].as_i64().unwrap_or(0)),
                    l["name"].as_str().unwrap_or(""),
                    l["rows"],
                    if l["simulated"] == true {
                        " SIMULATOR"
                    } else {
                        ""
                    }
                );
            }
        }
        Cmd::LogExport { id, dir } => println!(
            "{}",
            call(
                &h,
                "log_export",
                json!({ "id": id, "dir": dir.display().to_string() })
            )?["path"]
                .as_str()
                .unwrap_or("")
        ),
    }
    Ok(())
}
