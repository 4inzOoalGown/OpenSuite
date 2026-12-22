use anyhow::{bail, Context};
use clap::{Parser, Subcommand};
use openaudit_core::service::Host;
use serde_json::{json, Value};
use std::path::PathBuf;

/// Read-only security configuration review of this computer. Nothing is changed: recommendations are only printed.
#[derive(Parser)]
#[command(name = "openaudit", version)]
struct Cli {
    /// Folder for settings, audit history, baselines and the imported advisory database
    #[arg(long, env = "OPENAUDIT_DATA", global = true)]
    data: Option<PathBuf>,
    /// Audit a synthetic host folder instead of this computer (tests and demos)
    #[arg(long, env = "OPENAUDIT_FIXTURE", global = true)]
    fixture: Option<PathBuf>,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Run all checks, compare them with the active baseline and store the result
    Run {
        #[arg(long)]
        baseline: Option<String>,
        #[arg(long)]
        json: bool,
        /// Exit with code 2 if a failed finding has this severity or higher (critical, high, medium, low)
        #[arg(long)]
        fail_on: Option<String>,
    },
    /// List findings of a stored run (default: the latest)
    Findings {
        #[arg(long, default_value = "latest")]
        run: String,
        /// Only this status (fail, pass, info, unknown, needs_admin, not_applicable)
        #[arg(long)]
        status: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Show one finding with source, raw value and recommendation
    Show {
        rule: String,
        #[arg(long, default_value = "latest")]
        run: String,
    },
    /// List stored runs
    Runs,
    /// Compare two runs (new, fixed and changed findings)
    Compare {
        a: String,
        b: String,
        #[arg(long)]
        json: bool,
    },
    /// Write a report (html, md, json, csv, inventory-csv)
    Report {
        #[arg(long)]
        format: String,
        /// File or existing folder
        #[arg(long)]
        out: PathBuf,
        #[arg(long, default_value = "latest")]
        run: String,
        #[arg(long)]
        hide_host: bool,
        #[arg(long, default_value = "en")]
        lang: String,
        /// Include the full software inventory
        #[arg(long)]
        inventory: bool,
    },
    /// Baselines: list, show, export, import, duplicate, use
    Baseline {
        #[command(subcommand)]
        cmd: BaselineCmd,
    },
    /// Offline advisory database: import a folder or file (OSV JSON, RustSec advisory-db), info, clear
    Advisories {
        #[command(subcommand)]
        cmd: AdvCmd,
    },
    /// Project folders scanned for lock files
    Projects {
        #[command(subcommand)]
        cmd: ProjCmd,
    },
    /// Scan the project folders against the imported advisory database now
    Deps {
        #[arg(long)]
        json: bool,
    },
    /// Software inventory of the latest run
    Inventory {
        #[arg(long, default_value = "latest")]
        run: String,
        #[arg(long)]
        json: bool,
    },
    /// List all checks this version knows
    Checks,
    #[command(hide = true)]
    Ipc {
        cmd: String,
        #[arg(default_value = "{}")]
        args: String,
    },
}

#[derive(Subcommand)]
enum BaselineCmd {
    List,
    Show {
        id: String,
    },
    Export {
        id: String,
        out: PathBuf,
    },
    Import {
        file: PathBuf,
    },
    Duplicate {
        id: String,
        #[arg(long)]
        name: Option<String>,
    },
    /// Make a baseline the active one
    Use {
        id: String,
    },
}

#[derive(Subcommand)]
enum AdvCmd {
    Import { path: PathBuf },
    Info,
    Clear,
}

#[derive(Subcommand)]
enum ProjCmd {
    List,
    Add { path: PathBuf },
    Remove { path: PathBuf },
}

fn default_data() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .or_else(|| std::env::var_os("XDG_DATA_HOME"))
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("org.openecosystem.openaudit")
}

fn call(h: &Host, cmd: &str, args: Value) -> anyhow::Result<Value> {
    h.run(cmd, &args, &|_| {})
        .map_err(|e| anyhow::anyhow!("{e}"))
}

fn abs(p: PathBuf) -> anyhow::Result<String> {
    let p = if p.is_absolute() {
        p
    } else {
        std::env::current_dir()?.join(p)
    };
    Ok(p.display().to_string())
}

fn vtext(v: &Value) -> String {
    match v {
        Value::Null => "-".into(),
        Value::String(s) => s.clone(),
        Value::Array(a) => a
            .iter()
            .map(|x| {
                x.as_str().map(String::from).unwrap_or_else(|| {
                    if x["port"].is_number() {
                        format!("{}:{}", x["address"].as_str().unwrap_or(""), x["port"])
                    } else {
                        x.to_string()
                    }
                })
            })
            .collect::<Vec<_>>()
            .join(", "),
        Value::Object(o) if o.contains_key("name") => o["name"].as_str().unwrap_or("").into(),
        x => x.to_string(),
    }
}

fn cut(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_string()
    } else {
        format!("{}…", s.chars().take(n - 1).collect::<String>())
    }
}

fn print_findings(findings: &[Value]) {
    println!(
        "{:>5}  {:<8} {:<14} {:<11} {:<48} VALUE",
        "PRIO", "SEVERITY", "STATUS", "RULE", "CHECK"
    );
    for f in findings {
        let prio = f["risk"]["score"]
            .as_f64()
            .map(|s| format!("{s:.1}"))
            .unwrap_or_else(|| "".into());
        let val = if f["status"] == "unknown"
            || f["status"] == "needs_admin"
            || f["status"] == "not_applicable"
        {
            f["reason"].as_str().unwrap_or("").to_string()
        } else {
            vtext(&f["value"])
        };
        println!(
            "{:>5}  {:<8} {:<14} {:<11} {:<48} {}",
            prio,
            f["severity"].as_str().unwrap_or(""),
            f["status"].as_str().unwrap_or(""),
            f["rule"].as_str().unwrap_or(""),
            cut(f["title"]["en"].as_str().unwrap_or(""), 48),
            cut(&val, 60)
        );
    }
}

fn sev_rank(s: &str) -> i32 {
    match s {
        "critical" => 4,
        "high" => 3,
        "medium" => 2,
        "low" => 1,
        _ => 0,
    }
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    if let Some(f) = &cli.fixture {
        std::env::set_var("OPENAUDIT_FIXTURE", f);
    }
    let data = cli.data.clone().unwrap_or_else(default_data);
    let h = Host::from_env(data).map_err(|e| anyhow::anyhow!("{e}"))?;
    match cli.cmd {
        Cmd::Ipc { cmd, args } => {
            let args: Value = serde_json::from_str(&args).context("ipc arguments must be JSON")?;
            let out = match h.dispatch(&cmd, &args) {
                Ok(v) => json!({ "ok": v }),
                Err(e) => json!({ "err": e }),
            };
            println!("{out}");
        }
        Cmd::Run {
            baseline,
            json,
            fail_on,
        } => {
            if fail_on.as_deref().is_some_and(|t| sev_rank(t) == 0) {
                bail!("--fail-on must be critical, high, medium or low");
            }
            let r = call(&h, "run_audit", json!({ "baseline": baseline }))?;
            if json {
                println!("{}", serde_json::to_string_pretty(&r)?);
            } else {
                if let Some(f) = r["host"]["fixture"].as_str() {
                    println!("FIXTURE MODE: synthetic data from {f}, not this computer");
                }
                println!(
                    "Run {} on {} ({}), baseline {}",
                    r["id"].as_str().unwrap_or(""),
                    r["host"]["name"].as_str().unwrap_or(""),
                    r["host"]["os_name"].as_str().unwrap_or(""),
                    r["baseline"]["name"].as_str().unwrap_or("")
                );
                let s = &r["summary"];
                println!(
                    "Score {} / 100, coverage {} %: {} failed, {} passed, {} info, {} unknown, {} need administrator, {} not applicable",
                    s["score"].as_u64().map(|x| x.to_string()).unwrap_or("-".into()),
                    s["coverage"].as_u64().map(|x| x.to_string()).unwrap_or("-".into()),
                    s["fail"], s["pass"], s["info"], s["unknown"], s["needs_admin"], s["not_applicable"]
                );
                let shown: Vec<Value> = r["findings"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|f| {
                        f["status"] != "pass"
                            && f["status"] != "info"
                            && f["status"] != "not_applicable"
                    })
                    .cloned()
                    .collect();
                print_findings(&shown);
                let d = &r["dependencies"];
                if d["db"].is_object() {
                    println!(
                        "Dependencies: {} packages in {} project folders, {} advisory matches",
                        d["packages"],
                        d["projects"].as_array().map(|a| a.len()).unwrap_or(0),
                        d["findings"].as_array().map(|a| a.len()).unwrap_or(0)
                    );
                }
                println!(
                    "Duration: {} ms (checks are read-only; nothing was changed)",
                    r["duration_ms"]
                );
            }
            if let Some(th) = fail_on {
                let t = sev_rank(&th);
                let hit = r["findings"].as_array().into_iter().flatten().any(|f| {
                    f["status"] == "fail" && sev_rank(f["severity"].as_str().unwrap_or("")) >= t
                }) || r["dependencies"]["findings"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .any(|f| sev_rank(f["severity"].as_str().unwrap_or("")) >= t);
                if hit {
                    std::process::exit(2);
                }
            }
        }
        Cmd::Findings { run, status, json } => {
            let r = call(&h, "run", json!({ "id": run }))?;
            let f: Vec<Value> = r["findings"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|f| status.as_ref().is_none_or(|s| f["status"] == s.as_str()))
                .cloned()
                .collect();
            if json {
                println!("{}", serde_json::to_string_pretty(&f)?);
            } else {
                print_findings(&f);
            }
        }
        Cmd::Show { rule, run } => {
            let r = call(&h, "run", json!({ "id": run }))?;
            let Some(f) = r["findings"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|f| f["rule"] == rule.as_str())
            else {
                bail!("no finding {rule} in run {}", r["id"])
            };
            println!(
                "{} {}",
                f["rule"].as_str().unwrap_or(""),
                f["title"]["en"].as_str().unwrap_or("")
            );
            println!("Status:      {}", f["status"].as_str().unwrap_or(""));
            println!("Severity:    {}", f["severity"].as_str().unwrap_or(""));
            if f["risk"].is_object() {
                println!(
                    "Priority:    {} = weight {} x exposure factor {} ({}{})",
                    f["risk"]["score"],
                    f["risk"]["weight"],
                    f["risk"]["factor"],
                    f["risk"]["basis"].as_str().unwrap_or(""),
                    f["risk"]["detail"]
                        .as_str()
                        .map(|d| format!(": {d}"))
                        .unwrap_or_default()
                );
            }
            println!("Value read:  {}", vtext(&f["value"]));
            println!(
                "Expected:    {} {}",
                f["op"].as_str().unwrap_or(""),
                vtext(&f["expected"])
            );
            println!("Source:      {}", f["source"].as_str().unwrap_or(""));
            if let Some(x) = f["reason"].as_str() {
                println!("Reason:      {x}");
            }
            if let Some(x) = f["note"].as_str() {
                println!("Note:        {x}");
            }
            println!(
                "Why:         {}",
                f["rationale"]["en"].as_str().unwrap_or("")
            );
            println!(
                "Recommended: {}",
                f["remediation"]["text"]["en"].as_str().unwrap_or("")
            );
            if let Some(c) = f["remediation"]["command"].as_str() {
                println!("Command:     {c}   (not executed by OpenAudit)");
            }
            if let Some(c) = f["remediation"]["path"].as_str() {
                println!("Setting:     {c}");
            }
            println!(
                "Risk:        {}",
                f["remediation"]["risk"]["en"].as_str().unwrap_or("")
            );
            println!("Raw value:\n{}", f["raw"].as_str().unwrap_or(""));
        }
        Cmd::Runs => {
            let v = call(&h, "runs", json!({}))?;
            println!(
                "{:<24} {:<24} {:>6} {:>6} {:>8} {:>8} BASELINE",
                "ID", "HOST", "SCORE", "FAIL", "UNKNOWN", "MS"
            );
            for r in v.as_array().into_iter().flatten() {
                println!(
                    "{:<24} {:<24} {:>6} {:>6} {:>8} {:>8} {}",
                    r["id"].as_str().unwrap_or(""),
                    cut(r["host"]["name"].as_str().unwrap_or(""), 24),
                    r["summary"]["score"]
                        .as_u64()
                        .map(|x| x.to_string())
                        .unwrap_or("-".into()),
                    r["summary"]["fail"],
                    r["summary"]["unknown"].as_u64().unwrap_or(0)
                        + r["summary"]["needs_admin"].as_u64().unwrap_or(0),
                    r["duration_ms"],
                    r["baseline"]["name"].as_str().unwrap_or("")
                );
            }
        }
        Cmd::Compare { a, b, json } => {
            let c = call(&h, "compare", json!({ "a": a, "b": b }))?;
            if json {
                println!("{}", serde_json::to_string_pretty(&c)?);
            } else {
                println!(
                    "{} -> {}: {} new, {} fixed, {} changed, {} unchanged",
                    c["a"].as_str().unwrap_or(""),
                    c["b"].as_str().unwrap_or(""),
                    c["counts"]["new"],
                    c["counts"]["fixed"],
                    c["counts"]["changed"],
                    c["counts"]["unchanged"]
                );
                if c["baseline_differs"] == true {
                    println!("Note: the runs used different baselines");
                }
                for x in c["changes"].as_array().into_iter().flatten() {
                    println!(
                        "{:<8} {:<8} {:<30} {} ({} -> {})",
                        x["kind"].as_str().unwrap_or(""),
                        x["severity"].as_str().unwrap_or(""),
                        cut(x["key"].as_str().unwrap_or(""), 30),
                        x["title"]["en"].as_str().unwrap_or(""),
                        x["before"].as_str().unwrap_or("-"),
                        x["after"].as_str().unwrap_or("-")
                    );
                }
            }
        }
        Cmd::Report {
            format,
            out,
            run,
            hide_host,
            lang,
            inventory,
        } => {
            let v = call(
                &h,
                "export_report",
                json!({ "id": run, "format": format, "path": abs(out)?, "hide_host": hide_host, "lang": lang, "inventory": inventory }),
            )?;
            println!("{}", v["path"].as_str().unwrap_or(""));
        }
        Cmd::Baseline { cmd } => match cmd {
            BaselineCmd::List => {
                let s = call(&h, "settings", json!({}))?;
                for b in call(&h, "baselines", json!({}))?
                    .as_array()
                    .into_iter()
                    .flatten()
                {
                    let active = if b["id"] == s["active_baseline"] {
                        "*"
                    } else {
                        " "
                    };
                    println!(
                        "{active} {:<48} {:>4} rules  {}{}",
                        b["id"].as_str().unwrap_or(""),
                        b["enabled"],
                        b["name"].as_str().unwrap_or(""),
                        if b["builtin"] == true {
                            " (built-in, read-only)"
                        } else {
                            ""
                        }
                    );
                }
            }
            BaselineCmd::Show { id } => println!(
                "{}",
                serde_json::to_string_pretty(&call(&h, "baseline", json!({ "id": id }))?)?
            ),
            BaselineCmd::Export { id, out } => println!(
                "{}",
                call(
                    &h,
                    "export_baseline",
                    json!({ "id": id, "path": abs(out)? })
                )?["path"]
                    .as_str()
                    .unwrap_or("")
            ),
            BaselineCmd::Import { file } => {
                let v = call(&h, "import_baseline", json!({ "path": abs(file)? }))?;
                println!("imported as {}", v["baseline"]["id"].as_str().unwrap_or(""));
                for w in v["unknown_checks"].as_array().into_iter().flatten() {
                    println!(
                        "warning: rule {} refers to a check this version does not know",
                        w.as_str().unwrap_or("")
                    );
                }
            }
            BaselineCmd::Duplicate { id, name } => println!(
                "{}",
                call(&h, "duplicate_baseline", json!({ "id": id, "name": name }))?["id"]
                    .as_str()
                    .unwrap_or("")
            ),
            BaselineCmd::Use { id } => {
                call(&h, "save_settings", json!({ "active_baseline": id }))?;
                println!("active baseline: {id}");
            }
        },
        Cmd::Advisories { cmd } => match cmd {
            AdvCmd::Import { path } => {
                let v = call(&h, "advisory_import", json!({ "path": abs(path)? }))?;
                println!(
                    "{} advisories from {} files ({} withdrawn skipped, {} problems)",
                    v["advisories"], v["files"], v["withdrawn"], v["problem_count"]
                );
                for (k, n) in v["by_ecosystem"].as_object().into_iter().flatten() {
                    println!("  {k}: {n}");
                }
                for p in v["problems"].as_array().into_iter().flatten().take(10) {
                    println!("  problem: {}", p.as_str().unwrap_or(""));
                }
            }
            AdvCmd::Info => println!(
                "{}",
                serde_json::to_string_pretty(&call(&h, "advisory_info", json!({}))?)?
            ),
            AdvCmd::Clear => {
                call(&h, "advisory_clear", json!({}))?;
                println!("advisory database removed");
            }
        },
        Cmd::Projects { cmd } => {
            let s = call(&h, "settings", json!({}))?;
            let mut p: Vec<String> = s["projects"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|x| x.as_str().map(String::from))
                .collect();
            match cmd {
                ProjCmd::List => {}
                ProjCmd::Add { path } => {
                    let a = abs(path)?;
                    if !std::path::Path::new(&a).is_dir() {
                        bail!("not a folder: {a}");
                    }
                    p.push(a);
                    call(&h, "save_settings", json!({ "projects": p }))?;
                }
                ProjCmd::Remove { path } => {
                    let a = abs(path)?;
                    p.retain(|x| x != &a);
                    call(&h, "save_settings", json!({ "projects": p }))?;
                }
            }
            for x in call(&h, "settings", json!({}))?["projects"]
                .as_array()
                .into_iter()
                .flatten()
            {
                println!("{}", x.as_str().unwrap_or(""));
            }
        }
        Cmd::Deps { json } => {
            let d = call(&h, "scan_dependencies", json!({}))?;
            if json {
                println!("{}", serde_json::to_string_pretty(&d)?);
            } else {
                if d["db"].is_null() {
                    println!("No advisory database imported (openaudit advisories import <folder>); only lock files are listed.");
                }
                for p in d["projects"].as_array().into_iter().flatten() {
                    println!("{}", p["path"].as_str().unwrap_or(""));
                    for l in p["lockfiles"].as_array().into_iter().flatten() {
                        println!(
                            "  {} ({} packages{})",
                            l["path"].as_str().unwrap_or(""),
                            l["packages"],
                            l["error"]
                                .as_str()
                                .map(|e| format!(", error: {e}"))
                                .unwrap_or_default()
                        );
                    }
                }
                for f in d["findings"].as_array().into_iter().flatten() {
                    println!(
                        "{:<8} {} {} {}: {} (fixed: {})",
                        f["severity"].as_str().unwrap_or(""),
                        f["package"].as_str().unwrap_or(""),
                        f["version"].as_str().unwrap_or(""),
                        f["advisory"].as_str().unwrap_or(""),
                        f["summary"].as_str().unwrap_or(""),
                        vtext(&f["fixed"])
                    );
                }
                println!(
                    "{} packages, {} matches, {} not evaluable",
                    d["packages"],
                    d["findings"].as_array().map(|a| a.len()).unwrap_or(0),
                    d["undetermined"].as_array().map(|a| a.len()).unwrap_or(0)
                );
            }
        }
        Cmd::Inventory { run, json } => {
            let r = call(&h, "run", json!({ "id": run }))?;
            if json {
                println!("{}", serde_json::to_string_pretty(&r["software"])?);
            } else {
                for s in r["software"].as_array().into_iter().flatten() {
                    println!(
                        "{:<48} {:<32} {}",
                        cut(s["name"].as_str().unwrap_or(""), 48),
                        cut(s["version"].as_str().unwrap_or(""), 32),
                        s["arch"].as_str().unwrap_or("")
                    );
                }
            }
        }
        Cmd::Checks => {
            for c in call(&h, "catalog", json!({}))?
                .as_array()
                .into_iter()
                .flatten()
            {
                println!(
                    "{:<42} {:<8} {:<12} {}",
                    c["id"].as_str().unwrap_or(""),
                    c["os"].as_str().unwrap_or(""),
                    c["category"].as_str().unwrap_or(""),
                    c["en"].as_str().unwrap_or("")
                );
            }
        }
    }
    Ok(())
}
