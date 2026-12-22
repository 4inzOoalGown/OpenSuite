use anyhow::{bail, Context};
use clap::{Parser, Subcommand};
use openfps_core::service::Host;
use serde_json::{json, Value};
use std::io::{BufRead, Write};
use std::path::PathBuf;

/// Frame time statistics, PresentMon and MangoHud capture import, system telemetry and benchmark recording
#[derive(Parser)]
#[command(name = "openfps", version)]
struct Cli {
    /// Folder that holds openfps.sqlite
    #[arg(long, env = "OPENFPS_DATA", global = true)]
    data: Option<PathBuf>,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Show statistics of a PresentMon CSV or MangoHud log without storing it
    Stats {
        file: PathBuf,
        /// Process of a PresentMon CSV (name or name:pid); default is the one with most frames
        #[arg(long)]
        process: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Import a PresentMon CSV or MangoHud log as a session
    Import {
        file: PathBuf,
        #[arg(long)]
        process: Option<String>,
        #[arg(long)]
        name: Option<String>,
    },
    /// List stored sessions
    List {
        #[arg(long)]
        json: bool,
    },
    /// Show one session
    Show { id: i64 },
    /// Compare two sessions
    Compare { a: i64, b: i64 },
    /// Write a session (or two for a comparison) as CSV, JSON, Markdown or HTML
    Export {
        #[arg(required = true, num_args = 1..=2)]
        ids: Vec<i64>,
        #[arg(long)]
        dir: PathBuf,
        /// Comma separated: csv, telemetry, json, md, html
        #[arg(long, default_value = "csv,json,md,html")]
        format: String,
        /// en or de
        #[arg(long, default_value = "en")]
        lang: String,
    },
    /// Record a benchmark from a frame source for a fixed time
    Record {
        /// presentmon, mangohud or synthetic (synthetic needs OPENFPS_SYNTHETIC=1)
        #[arg(long)]
        source: String,
        #[arg(long)]
        duration: f64,
        #[arg(long, default_value_t = 0.0)]
        delay: f64,
        #[arg(long, default_value = "")]
        name: String,
    },
    /// Show frame sources, PresentMon access rights and current system telemetry
    Sources,
    /// Delete a session
    Delete { id: i64 },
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
    base.join("org.openecosystem.openfps")
}

fn call(h: &Host, cmd: &str, args: Value) -> anyhow::Result<Value> {
    h.run(cmd, &args).map_err(|e| anyhow::anyhow!("{e}"))
}

fn f(v: &Value, d: usize) -> String {
    v.as_f64()
        .map(|x| format!("{x:.d$}"))
        .unwrap_or_else(|| "-".into())
}

fn print_stats(s: &Value, rows_only: bool) {
    println!("frames            {}", s["frames"]);
    println!(
        "duration          {} s",
        f(&json!(s["duration_ms"].as_f64().unwrap_or(0.0) / 1000.0), 1)
    );
    println!("average fps       {}", f(&s["avg_fps"], 1));
    println!(
        "1 % low fps       {}  (1000 / P99 frame time)",
        f(&s["low1_fps"], 1)
    );
    println!(
        "0.1 % low fps     {}  (1000 / P99.9 frame time)",
        f(&s["low01_fps"], 1)
    );
    println!(
        "frame time ms     avg {}  p50 {}  p90 {}  p95 {}  p99 {}  p99.9 {}  max {}",
        f(&s["ft_avg"], 2),
        f(&s["ft_p50"], 2),
        f(&s["ft_p90"], 2),
        f(&s["ft_p95"], 2),
        f(&s["ft_p99"], 2),
        f(&s["ft_p999"], 2),
        f(&s["ft_max"], 2)
    );
    if rows_only {
        println!("stutters          not available (MangoHud rows are samples, not single frames)");
        return;
    }
    println!(
        "stutters          {}  (> 2 x median of previous 30 frames and at least 8 ms above it)",
        s["stutters"]
    );
    if s["stutters"].as_u64().unwrap_or(0) > 0 {
        println!(
            "stutter details   {} per minute, longest {} ms, {} % of the time",
            f(&s["stutters_per_min"], 1),
            f(&s["stutter_max_ms"], 2),
            f(&s["stutter_share"], 2)
        );
    }
}

fn serve(h: &Host) -> anyhow::Result<()> {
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
                writeln!(out, "{}", json!({ "id": null, "err": e.to_string() }))?;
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
    h.engine.stop();
    Ok(())
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    let data = cli.data.clone().unwrap_or_else(default_data);
    let h = Host::system(data);
    match cli.cmd {
        Cmd::Ipc { cmd, args } => {
            let args: Value = serde_json::from_str(&args).context("ipc arguments are not JSON")?;
            let r = match h.dispatch(&cmd, &args) {
                Ok(v) => json!({ "ok": v }),
                Err(e) => json!({ "err": e }),
            };
            println!("{r}");
        }
        Cmd::Serve => serve(&h)?,
        Cmd::Stats {
            file,
            process,
            json,
        } => {
            let p = call(&h, "import_preview", json!({ "path": file }))?;
            let stats = if p["format"] == "presentmon" {
                let procs = p["processes"].as_array().cloned().unwrap_or_default();
                let pick = match &process {
                    Some(k) => procs
                        .iter()
                        .find(|x| {
                            x["key"] == k.as_str()
                                || x["app"].as_str().is_some_and(|a| a.eq_ignore_ascii_case(k))
                        })
                        .cloned()
                        .with_context(|| format!("process {k} not in the file"))?,
                    None => procs[0].clone(),
                };
                if !json {
                    println!(
                        "PresentMon {} ({}), process {}",
                        p["version"].as_str().unwrap_or(""),
                        p["column"].as_str().unwrap_or(""),
                        pick["key"].as_str().unwrap_or("")
                    );
                }
                pick["stats"].clone()
            } else {
                if !json {
                    println!(
                        "MangoHud log, application {}",
                        p["app"].as_str().unwrap_or("")
                    );
                    if p["sampled"] == true {
                        println!("note: rows are samples, not every frame");
                    }
                }
                p["stats"].clone()
            };
            if json {
                println!("{}", serde_json::to_string_pretty(&stats)?);
            } else {
                print_stats(&stats, p["format"] == "mangohud");
            }
        }
        Cmd::Import {
            file,
            process,
            name,
        } => {
            let r = call(
                &h,
                "import",
                json!({ "path": file, "process": process, "name": name }),
            )?;
            let s = &r["summary"];
            println!(
                "imported session {}: {} ({} frames, {} fps average)",
                r["id"],
                s["name"].as_str().unwrap_or(""),
                s["frames"],
                f(&s["avg_fps"], 1)
            );
        }
        Cmd::List { json } => {
            let v = call(&h, "sessions", json!({}))?;
            if json {
                println!("{}", serde_json::to_string_pretty(&v)?);
            } else {
                for s in v.as_array().into_iter().flatten() {
                    println!(
                        "{:>5}  {:<32} {:<16} {:>9} frames  {:>7} avg  {:>7} 1%low  {}",
                        s["id"],
                        s["name"].as_str().unwrap_or(""),
                        s["source"].as_str().unwrap_or(""),
                        s["frames"],
                        f(&s["avg_fps"], 1),
                        f(&s["low1_fps"], 1),
                        openfps_core::iso(s["started_ms"].as_i64().unwrap_or(0))
                    );
                }
            }
        }
        Cmd::Show { id } => {
            let s = call(&h, "session", json!({ "id": id }))?;
            println!(
                "{} · {} · {}",
                s["name"].as_str().unwrap_or(""),
                s["app"].as_str().unwrap_or(""),
                s["source_detail"].as_str().unwrap_or("")
            );
            if s["synthetic"] == true {
                println!("synthetic test data, not a measurement");
            }
            print_stats(&s["stats"], !s["stutters_unavailable"].is_null());
        }
        Cmd::Compare { a, b } => {
            let c = call(&h, "compare", json!({ "a": a, "b": b }))?;
            println!(
                "{:<12} {:>12} {:>12} {:>12}",
                "",
                format!("#{a}"),
                format!("#{b}"),
                "diff %"
            );
            for d in c["deltas"].as_array().into_iter().flatten() {
                println!(
                    "{:<12} {:>12} {:>12} {:>12}",
                    d["key"].as_str().unwrap_or(""),
                    f(&d["a"], 2),
                    f(&d["b"], 2),
                    f(&d["pct"], 1)
                );
            }
        }
        Cmd::Export {
            ids,
            dir,
            format,
            lang,
        } => {
            let formats: Vec<&str> = format
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .collect();
            let r = call(
                &h,
                "export",
                json!({ "ids": ids, "dir": dir, "formats": formats, "lang": lang }),
            )?;
            for p in r["files"].as_array().into_iter().flatten() {
                println!("{}", p.as_str().unwrap_or(""));
            }
        }
        Cmd::Record {
            source,
            duration,
            delay,
            name,
        } => {
            call(&h, "capture_start", json!({ "source": source }))?;
            call(
                &h,
                "record_start",
                json!({ "name": name, "duration_s": duration, "delay_s": delay }),
            )?;
            eprintln!(
                "recording {duration} s from {source}{}",
                if delay > 0.0 {
                    format!(" after {delay} s")
                } else {
                    String::new()
                }
            );
            loop {
                std::thread::sleep(std::time::Duration::from_millis(250));
                let l = call(&h, "live", json!({ "recent_ms": 0 }))?;
                if l["recording"].is_null() {
                    let saved = call(&h, "capture_stop", json!({}))?;
                    if let Some(e) = l["error"].as_object() {
                        if l["last_saved"].is_null() && saved["saved"].is_null() {
                            bail!(
                                "{}",
                                e.get("message")
                                    .and_then(Value::as_str)
                                    .unwrap_or("capture failed")
                            );
                        }
                    }
                    match l["last_saved"].as_object() {
                        Some(s) => {
                            println!("saved session {}: {} frames", s["id"], s["frames"]);
                            let full = call(&h, "session", json!({ "id": s["id"] }))?;
                            print_stats(&full["stats"], !full["stutters_unavailable"].is_null());
                        }
                        None => bail!("no frames were captured"),
                    }
                    break;
                }
            }
        }
        Cmd::Sources => {
            let s = call(&h, "sources", json!({}))?;
            println!("{}", serde_json::to_string_pretty(&s)?);
            let t = call(&h, "system", json!({}))?;
            println!("{}", serde_json::to_string_pretty(&t)?);
        }
        Cmd::Delete { id } => {
            call(&h, "delete_session", json!({ "id": id }))?;
            println!("deleted session {id}");
        }
    }
    Ok(())
}
