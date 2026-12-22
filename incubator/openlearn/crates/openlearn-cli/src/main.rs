use anyhow::Context;
use clap::{Parser, Subcommand};
use openlearn_core::service::dispatch;
use serde_json::{json, Value};
use std::io::Write;
use std::path::{Path, PathBuf};

/// Question bank, spaced repetition practice and exams (data stays on this computer)
#[derive(Parser)]
#[command(name = "openlearn", version)]
struct Cli {
    /// Folder for the question database
    #[arg(long, env = "OPENLEARN_DATA", hide = true, global = true)]
    data: Option<PathBuf>,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Check a JSON or CSV question file; with --yes, import the valid questions
    Import {
        file: PathBuf,
        /// json or csv (default: from the file extension)
        #[arg(long)]
        format: Option<String>,
        /// Name recorded as the origin of the imported questions (default: file name)
        #[arg(long)]
        label: Option<String>,
        /// Write the questions; without it nothing is written
        #[arg(long)]
        yes: bool,
        /// Import the valid rows even if other rows have errors
        #[arg(long)]
        accept_partial: bool,
    },
    /// Export questions as JSON or CSV
    Export {
        #[arg(long, default_value = "json")]
        format: String,
        /// Only this subject (id from `list`)
        #[arg(long)]
        subject: Option<i64>,
        /// all, user, imported, ai or not_ai
        #[arg(long)]
        origin: Option<String>,
        /// Output file (must not exist); default: standard output
        #[arg(long, short)]
        out: Option<PathBuf>,
    },
    /// List questions
    List {
        /// all, user, imported, ai or not_ai
        #[arg(long)]
        origin: Option<String>,
    },
    /// Load the bundled example set
    Example,
    /// Per-topic statistics and weak topics
    Stats,
    /// Exam history
    Exams,
    /// Compute a Swiss grade (1 to 6) from points
    Grade {
        points: f64,
        max: f64,
        /// Rounding step: 0.1, 0.25 or 0.5
        #[arg(long, default_value_t = 0.5)]
        step: f64,
    },
    #[command(hide = true)]
    Serve,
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
    base.join("OpenLearn")
}

fn call(data: &Path, cmd: &str, args: Value) -> anyhow::Result<Value> {
    dispatch(data, cmd, &args).map_err(anyhow::Error::msg)
}

fn origin_text(o: &Value) -> String {
    match o["kind"].as_str() {
        Some("ai") => format!(
            "AI-generated ({}, {})",
            o["model"].as_str().unwrap_or(""),
            o["date"].as_str().unwrap_or("")
        ),
        Some("imported") => format!("imported ({})", o["source"].as_str().unwrap_or("")),
        _ => "authored by user".into(),
    }
}

fn n(v: &Value) -> i64 {
    v.as_i64().unwrap_or(0)
}

fn pct(v: &Value) -> String {
    v.as_f64()
        .map(|x| format!("{:.0} %", x * 100.0))
        .unwrap_or_else(|| "–".into())
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    let data = cli.data.clone().unwrap_or_else(default_data);
    match cli.cmd {
        Cmd::Ipc { cmd, args } => {
            let args = if args == "-" {
                std::io::read_to_string(std::io::stdin())?
            } else {
                args
            };
            let args: Value = serde_json::from_str(&args).context("ipc arguments must be JSON")?;
            let out = match dispatch(&data, &cmd, &args) {
                Ok(v) => json!({ "ok": v }),
                Err(e) => json!({ "err": e }),
            };
            println!("{out}");
        }
        Cmd::Serve => {
            let stdin = std::io::stdin();
            let mut stdout = std::io::stdout().lock();
            for line in stdin.lines() {
                let line = line?;
                if line.trim().is_empty() {
                    continue;
                }
                let out = match serde_json::from_str::<Value>(&line) {
                    Ok(req) => {
                        let cmd = req["cmd"].as_str().unwrap_or_default().to_string();
                        let r = match dispatch(&data, &cmd, &req["args"]) {
                            Ok(v) => json!({ "ok": v }),
                            Err(e) => json!({ "err": e }),
                        };
                        json!({ "id": req["id"], "res": r })
                    }
                    Err(e) => {
                        json!({ "id": null, "res": { "err": format!("request is not JSON: {e}") } })
                    }
                };
                writeln!(stdout, "{out}")?;
                stdout.flush()?;
            }
        }
        Cmd::Import {
            file,
            format,
            label,
            yes,
            accept_partial,
        } => {
            let content = std::fs::read_to_string(&file)
                .with_context(|| format!("cannot read {}", file.display()))?;
            let format = format.unwrap_or_else(|| {
                if file
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("csv"))
                {
                    "csv"
                } else {
                    "json"
                }
                .into()
            });
            let label = label.unwrap_or_else(|| {
                file.file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default()
            });
            let p = call(
                &data,
                "import_preview",
                json!({ "format": format, "content": content, "label": label }),
            )?;
            for r in p["rows"].as_array().into_iter().flatten() {
                let st = r["status"].as_str().unwrap_or("");
                if st == "ok" && r["warnings"].as_array().is_none_or(|w| w.is_empty()) {
                    continue;
                }
                for e in r["errors"].as_array().into_iter().flatten() {
                    println!(
                        "row {:>4}  error    {}",
                        r["row"].as_u64().unwrap_or(0),
                        e.as_str().unwrap_or("")
                    );
                }
                for w in r["warnings"].as_array().into_iter().flatten() {
                    println!(
                        "row {:>4}  warning  {}",
                        r["row"].as_u64().unwrap_or(0),
                        w.as_str().unwrap_or("")
                    );
                }
            }
            println!(
                "{} rows: {} valid ({} AI-generated), {} with errors, {} duplicates",
                p["total"], p["valid"], p["ai"], p["invalid"], p["duplicates"]
            );
            if !yes {
                println!("nothing written (use --yes to import)");
                if p["invalid"].as_u64().unwrap_or(0) > 0 {
                    std::process::exit(2);
                }
                return Ok(());
            }
            let r = call(
                &data,
                "import_commit",
                json!({ "format": format, "content": content, "label": label, "accept_partial": accept_partial }),
            )?;
            println!("imported {} questions", r["imported"]);
        }
        Cmd::Export {
            format,
            subject,
            origin,
            out,
        } => {
            let r = call(
                &data,
                "export",
                json!({ "format": format, "subject_id": subject, "origin": origin }),
            )?;
            let content = r["content"].as_str().unwrap_or("");
            match out {
                Some(p) => {
                    let mut f = std::fs::OpenOptions::new()
                        .write(true)
                        .create_new(true)
                        .open(&p)
                        .with_context(|| {
                            format!(
                                "cannot create {} (existing files are not overwritten)",
                                p.display()
                            )
                        })?;
                    f.write_all(content.as_bytes())?;
                    eprintln!("exported {} questions to {}", r["count"], p.display());
                }
                None => print!("{content}"),
            }
        }
        Cmd::List { origin } => {
            let qs = call(&data, "questions", json!({ "origin": origin }))?;
            for q in qs.as_array().into_iter().flatten() {
                let ai = if q["origin"]["kind"] == "ai" {
                    "[AI] "
                } else {
                    ""
                };
                println!(
                    "{:>5}  {:<10} {} / {}  {ai}{}",
                    n(&q["id"]),
                    q["answer"]["type"].as_str().unwrap_or(""),
                    q["subject"].as_str().unwrap_or(""),
                    q["topic"].as_str().unwrap_or(""),
                    q["prompt"].as_str().unwrap_or("")
                );
                println!("       origin: {}", origin_text(&q["origin"]));
            }
        }
        Cmd::Example => {
            let r = call(&data, "example_load", json!({}))?;
            println!(
                "loaded {} example questions (all marked AI-generated, see README)",
                r["imported"]
            );
        }
        Cmd::Stats => {
            let s = call(&data, "stats", json!({}))?;
            println!(
                "{:<52} {:>5} {:>4} {:>4} {:>8} {:>8}  weak",
                "topic", "qs", "AI", "due", "answers", "correct"
            );
            for t in s["topics"].as_array().into_iter().flatten() {
                println!(
                    "{:<52} {:>5} {:>4} {:>4} {:>8} {:>8}  {}",
                    format!(
                        "{} / {}",
                        t["subject"].as_str().unwrap_or(""),
                        t["topic"].as_str().unwrap_or("")
                    ),
                    n(&t["questions"]),
                    n(&t["ai"]),
                    n(&t["due"]),
                    n(&t["answers"]),
                    pct(&t["accuracy"]),
                    if t["weak"] == true {
                        "yes"
                    } else if t["enough_data"] == true {
                        ""
                    } else {
                        "not enough data"
                    }
                );
            }
        }
        Cmd::Exams => {
            let l = call(&data, "exams", json!({}))?;
            for e in l.as_array().into_iter().flatten() {
                if e["state"] == "in_progress" {
                    println!(
                        "{:>4}  in progress    {} of {} questions answered (saved)",
                        n(&e["id"]),
                        e["answered"],
                        e["count"]
                    );
                } else if e["state"] == "abandoned" {
                    println!(
                        "{:>4}  abandoned      {} of {} questions answered",
                        n(&e["id"]),
                        e["answered"],
                        e["count"]
                    );
                } else {
                    println!(
                        "{:>4}  grade {:<4} {}  {}/{} points  {} questions{}{}",
                        n(&e["id"]),
                        e["grade"]
                            .as_f64()
                            .map(openlearn_core::grade::trim)
                            .unwrap_or_default(),
                        if e["passed"] == true { "pass" } else { "fail" },
                        e["points"]
                            .as_f64()
                            .map(openlearn_core::grade::trim)
                            .unwrap_or_default(),
                        e["max"]
                            .as_f64()
                            .map(openlearn_core::grade::trim)
                            .unwrap_or_default(),
                        e["count"],
                        if e["partial"] == true {
                            "  partial points"
                        } else {
                            ""
                        },
                        if e["timed_out"] == true {
                            "  time limit exceeded"
                        } else {
                            ""
                        }
                    );
                }
            }
        }
        Cmd::Grade { points, max, step } => {
            let r = call(
                &data,
                "grade",
                json!({ "points": points, "max": max, "step": step }),
            )?;
            println!("{}", r["formula"].as_str().unwrap_or(""));
            if r["grade"]["passed"] != true {
                println!("below 4.0: not passed");
            } else {
                println!("4.0 or higher: passed");
            }
        }
    }
    Ok(())
}
