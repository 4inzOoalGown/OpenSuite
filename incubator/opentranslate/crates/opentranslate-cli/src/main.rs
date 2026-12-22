use anyhow::{bail, Context};
use clap::{Parser, Subcommand};
use opentranslate_core::service::Host;
use serde_json::{json, Value};
use std::io::Read;
use std::path::PathBuf;

/// Offline-first translation with translation memory, glossary and local engines
#[derive(Parser)]
#[command(name = "opentranslate", version)]
struct Cli {
    /// Folder that holds opentranslate.sqlite and settings.json
    #[arg(long, env = "OPENTRANSLATE_DATA", global = true)]
    data: Option<PathBuf>,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Translate a text (argument or standard input) and print the result
    Translate {
        #[arg(long = "from")]
        src: String,
        #[arg(long = "to")]
        tgt: String,
        /// builtin, libre, command, deepl or google
        #[arg(long)]
        engine: Option<String>,
        /// Allow sending the text to the configured online service
        #[arg(long)]
        send_to_cloud: bool,
        /// Print every segment with status and origin
        #[arg(long)]
        segments: bool,
        text: Option<String>,
    },
    /// Translate one document and write the result
    Document {
        file: PathBuf,
        #[arg(long = "from")]
        src: String,
        #[arg(long = "to")]
        tgt: String,
        #[arg(long)]
        engine: Option<String>,
        /// Output file (default: <name>.<to>.<ext> next to the source)
        #[arg(long)]
        out: Option<PathBuf>,
        #[arg(long)]
        overwrite: bool,
        #[arg(long)]
        send_to_cloud: bool,
    },
    /// Translate several documents into a folder
    Batch {
        files: Vec<PathBuf>,
        #[arg(long = "from")]
        src: String,
        #[arg(long = "to")]
        tgt: String,
        #[arg(long)]
        engine: Option<String>,
        #[arg(long)]
        out_dir: PathBuf,
        #[arg(long)]
        overwrite: bool,
        #[arg(long)]
        send_to_cloud: bool,
    },
    /// Show the engines and why an engine is not available
    Engines,
    /// Show the supported document formats
    Formats,
    /// Import a TMX file into the translation memory
    TmImport {
        file: PathBuf,
        #[arg(long = "from")]
        src: String,
        #[arg(long = "to")]
        tgt: String,
    },
    /// Export the translation memory of a language pair as TMX
    TmExport {
        file: PathBuf,
        #[arg(long = "from")]
        src: String,
        #[arg(long = "to")]
        tgt: String,
        #[arg(long)]
        overwrite: bool,
    },
    /// Import glossary terms from CSV or TBX
    TermsImport {
        file: PathBuf,
        #[arg(long = "from")]
        src: String,
        #[arg(long = "to")]
        tgt: String,
    },
    /// Export glossary terms as CSV or TBX (by file extension)
    TermsExport {
        file: PathBuf,
        #[arg(long = "from")]
        src: String,
        #[arg(long = "to")]
        tgt: String,
        #[arg(long)]
        overwrite: bool,
    },
    /// List recent translations
    History {
        #[arg(long, default_value = "")]
        search: String,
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
    base.join("org.openecosystem.opentranslate")
}

fn call(h: &Host, cmd: &str, args: Value) -> anyhow::Result<Value> {
    h.run(cmd, &args, &|_| {})
        .map_err(|e| anyhow::anyhow!("{} ({})", e.message, e.code))
}

fn abs(p: &std::path::Path) -> anyhow::Result<String> {
    Ok(std::path::absolute(p)
        .context("path")?
        .display()
        .to_string())
}

fn cloud_notice(engine: &Option<String>, send: bool) -> anyhow::Result<()> {
    if let Some(e) = engine
        .as_deref()
        .filter(|e| matches!(*e, "deepl" | "google"))
    {
        if !send {
            bail!("{e} is an online service: the text would leave this computer. Add --send-to-cloud to allow it.");
        }
        eprintln!("Notice: text is sent to the online service {e}.");
    }
    Ok(())
}

fn with_confirm(h: &Host, cmd: &str, mut args: Value, send: bool) -> anyhow::Result<Value> {
    match h.run(cmd, &args, &|_| {}) {
        Err(e) if e.code == "confirm_required" && send => {
            args["confirm"] = e.params["fingerprint"].clone();
            call(h, cmd, args)
        }
        Err(e) => bail!("{} ({})", e.message, e.code),
        Ok(v) => Ok(v),
    }
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    let data = cli.data.clone().unwrap_or_else(default_data);
    let h = Host::system(data);
    match cli.cmd {
        Cmd::Ipc { cmd, args } => {
            let args: Value = serde_json::from_str(&args).context("ipc arguments must be JSON")?;
            let out = match h.dispatch(&cmd, &args, &|_| {}) {
                Ok(v) => json!({ "ok": v }),
                Err(e) => json!({ "err": e }),
            };
            println!("{out}");
        }
        Cmd::Translate {
            src,
            tgt,
            engine,
            send_to_cloud,
            segments,
            text,
        } => {
            cloud_notice(&engine, send_to_cloud)?;
            let text = match text {
                Some(t) if t != "-" => t,
                _ => {
                    let mut s = String::new();
                    std::io::stdin().read_to_string(&mut s)?;
                    s
                }
            };
            let v = call(
                &h,
                "translate_text",
                json!({ "text": text, "src": src, "tgt": tgt, "engine": engine, "allow_cloud": send_to_cloud }),
            )?;
            if segments {
                for s in v["segments"].as_array().into_iter().flatten() {
                    let score = s["score"]
                        .as_i64()
                        .map(|x| format!(" {x}%"))
                        .unwrap_or_default();
                    println!(
                        "{:>4} {:<10} {:<10}{} | {} | {}",
                        s["n"],
                        s["status"].as_str().unwrap_or(""),
                        s["engine"].as_str().unwrap_or(""),
                        score,
                        s["source"].as_str().unwrap_or(""),
                        s["target"].as_str().unwrap_or("")
                    );
                }
            } else {
                println!("{}", v["target"].as_str().unwrap_or(""));
            }
            let n = v["segments"].as_array().map_or(0, |a| a.len());
            let t = v["translated"].as_i64().unwrap_or(0);
            if (t as usize) < n {
                eprintln!(
                    "{} of {n} segments have no translation and keep the source text.",
                    n - t as usize
                );
            }
        }
        Cmd::Document {
            file,
            src,
            tgt,
            engine,
            out,
            overwrite,
            send_to_cloud,
        } => {
            cloud_notice(&engine, send_to_cloud)?;
            let d = call(
                &h,
                "open_document",
                json!({ "path": abs(&file)?, "src": src, "tgt": tgt }),
            )?;
            let id = d["id"].clone();
            let r = with_confirm(
                &h,
                "pretranslate",
                json!({ "doc": id, "engine": engine }),
                send_to_cloud,
            )?;
            let out = match out {
                Some(o) => abs(&o)?,
                None => opentranslate_core::service::default_output(
                    std::path::Path::new(&abs(&file)?),
                    &tgt.to_ascii_lowercase(),
                )
                .display()
                .to_string(),
            };
            let e = call(
                &h,
                "export_document",
                json!({ "doc": id, "path": out, "overwrite": overwrite }),
            )?;
            println!(
                "{}: {} segments, {} translated by {}, {} untranslated -> {}",
                d["format"].as_str().unwrap_or(""),
                d["segments"],
                r["translated"],
                r["engine"].as_str().unwrap_or(""),
                e["untranslated"],
                e["path"].as_str().unwrap_or("")
            );
            let q = |k: &str| e["quality"][k].as_u64().unwrap_or(0);
            if q("errors") + q("hints") > 0 {
                eprintln!(
                    "Quality check: {} errors, {} hints. Open the document in the app to review them.",
                    q("errors"),
                    q("hints")
                );
            }
        }
        Cmd::Batch {
            files,
            src,
            tgt,
            engine,
            out_dir,
            overwrite,
            send_to_cloud,
        } => {
            cloud_notice(&engine, send_to_cloud)?;
            let paths: Vec<String> = files
                .iter()
                .map(|f| abs(f))
                .collect::<anyhow::Result<_>>()?;
            let v = with_confirm(
                &h,
                "batch",
                json!({ "paths": paths, "src": src, "tgt": tgt, "engine": engine, "out_dir": abs(&out_dir)?, "overwrite": overwrite }),
                send_to_cloud,
            )?;
            let mut failed = 0;
            for r in v["results"].as_array().into_iter().flatten() {
                if r["ok"] == true {
                    println!(
                        "ok    {} -> {} ({} translated, {} untranslated)",
                        r["path"].as_str().unwrap_or(""),
                        r["output"].as_str().unwrap_or(""),
                        r["translated"],
                        r["untranslated"]
                    );
                } else {
                    failed += 1;
                    println!(
                        "error {}: {}",
                        r["path"].as_str().unwrap_or(""),
                        r["error"]["message"].as_str().unwrap_or("")
                    );
                }
            }
            if failed > 0 {
                std::process::exit(1);
            }
        }
        Cmd::Engines => {
            for e in call(&h, "engines", json!({}))?
                .as_array()
                .into_iter()
                .flatten()
            {
                let state = if e["available"] == true {
                    "available".to_string()
                } else {
                    format!("not available: {}", e["reason"].as_str().unwrap_or(""))
                };
                let cloud = if e["leaves_computer"] == true {
                    " (online: text leaves this computer)"
                } else {
                    ""
                };
                println!(
                    "{:<8} {:<8} {}{} {}",
                    e["id"].as_str().unwrap_or(""),
                    e["kind"].as_str().unwrap_or(""),
                    state,
                    cloud,
                    e["detail"].as_str().unwrap_or("")
                );
            }
        }
        Cmd::Formats => {
            for f in call(&h, "info", json!({}))?["formats"]
                .as_array()
                .into_iter()
                .flatten()
            {
                let list = |k: &str| {
                    f[k].as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|x| x.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                };
                println!(
                    "{:<9} .{:<14} keeps: {}; not: {}",
                    f["format"].as_str().unwrap_or(""),
                    list("extensions").replace(", ", " ."),
                    list("keeps"),
                    list("not")
                );
            }
            println!("Other file types are refused.");
        }
        Cmd::TmImport { file, src, tgt } => {
            let v = call(
                &h,
                "tm_import",
                json!({ "path": abs(&file)?, "src": src, "tgt": tgt }),
            )?;
            println!(
                "{} units read, {} added, {} skipped",
                v["units"], v["added"], v["skipped"]
            );
        }
        Cmd::TmExport {
            file,
            src,
            tgt,
            overwrite,
        } => {
            let v = call(
                &h,
                "tm_export",
                json!({ "path": abs(&file)?, "src": src, "tgt": tgt, "overwrite": overwrite }),
            )?;
            println!(
                "{} entries -> {}",
                v["entries"],
                v["path"].as_str().unwrap_or("")
            );
        }
        Cmd::TermsImport { file, src, tgt } => {
            let v = call(
                &h,
                "terms_import",
                json!({ "path": abs(&file)?, "src": src, "tgt": tgt }),
            )?;
            println!(
                "{} added, {} updated, {} skipped",
                v["added"], v["updated"], v["skipped"]
            );
        }
        Cmd::TermsExport {
            file,
            src,
            tgt,
            overwrite,
        } => {
            let fmt = if file
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("tbx"))
            {
                "tbx"
            } else {
                "csv"
            };
            let v = call(
                &h,
                "terms_export",
                json!({ "path": abs(&file)?, "src": src, "tgt": tgt, "format": fmt, "overwrite": overwrite }),
            )?;
            println!(
                "{} terms -> {}",
                v["terms"],
                v["path"].as_str().unwrap_or("")
            );
        }
        Cmd::History { search } => {
            let v = call(&h, "history", json!({ "q": search, "limit": 50 }))?;
            for it in v["items"].as_array().into_iter().flatten() {
                let src: String = it["source"]
                    .as_str()
                    .unwrap_or("")
                    .chars()
                    .take(60)
                    .collect();
                println!(
                    "{:>5} {}>{} {:<8} {}/{} {}",
                    it["id"],
                    it["src"].as_str().unwrap_or(""),
                    it["tgt"].as_str().unwrap_or(""),
                    it["engine"].as_str().unwrap_or(""),
                    it["translated"],
                    it["segments"],
                    src.replace('\n', " ")
                );
            }
        }
    }
    Ok(())
}
