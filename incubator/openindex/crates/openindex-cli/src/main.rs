use anyhow::{bail, Context};
use clap::{Parser, Subcommand};
use openindex_core::index::{Control, Indexer, Progress};
use openindex_core::service::{Host, Wait};
use serde_json::{json, Value};
use std::io::{IsTerminal, Write};
use std::path::PathBuf;

/// Private local document search: indexes folders you add, searches by keywords and lexical similarity, answers with cited passages
#[derive(Parser)]
#[command(name = "openindex", version)]
struct Cli {
    /// Folder that holds the index (index.sqlite) and settings.json
    #[arg(long, env = "OPENINDEX_DATA", global = true)]
    data: Option<PathBuf>,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Show index location, size, counts and the similarity method
    Info,
    /// List indexed folders
    Folders,
    /// Add a folder to the index (nothing is read until you run index)
    Add {
        path: PathBuf,
        /// Only files matching these patterns, e.g. "*.pdf" or "reports/**"
        #[arg(long = "include")]
        include: Vec<String>,
        /// Leave out files matching these patterns, e.g. "**/drafts/**"
        #[arg(long = "exclude")]
        exclude: Vec<String>,
        /// Skip files larger than this (MiB)
        #[arg(long, default_value_t = 100)]
        max_mb: u64,
        /// Also index hidden files and folders
        #[arg(long)]
        hidden: bool,
    },
    /// Remove a folder and delete its documents from the index
    Remove { id: i64 },
    /// Index new, changed, renamed and removed files of all folders (or one)
    Index {
        #[arg(long)]
        folder: Option<i64>,
        /// Print only the summary
        #[arg(long, short)]
        quiet: bool,
    },
    /// State of the last indexing run
    Status,
    /// Search the index
    Search {
        query: String,
        /// hybrid, keyword or semantic (lexical similarity, not a neural model)
        #[arg(long, default_value = "hybrid")]
        mode: String,
        /// Only these types: pdf, word, sheet, slides, mail, text, html
        #[arg(long = "type")]
        types: Vec<String>,
        #[arg(long = "folder")]
        folders: Vec<i64>,
        #[arg(long, default_value_t = 10)]
        limit: usize,
        #[arg(long)]
        json: bool,
    },
    /// Answer a question with passages from your documents (extract, not generated)
    Ask {
        question: String,
        /// Also ask the endpoint configured in settings.json (off by default)
        #[arg(long)]
        generate: bool,
        /// Confirm sending the listed passages to a non-local endpoint
        #[arg(long)]
        yes: bool,
        #[arg(long)]
        json: bool,
    },
    /// Show the text of a document page, sheet, slide or section
    Show {
        doc: i64,
        #[arg(long)]
        seg: Option<u32>,
    },
    /// Files that could not be indexed, with the reason
    Problems,
    /// Rewrite the index file to drop deleted text and free space
    Compact,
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
    base.join("org.openecosystem.openindex")
}

fn call(h: &Host, cmd: &str, args: Value) -> anyhow::Result<Value> {
    h.run(cmd, &args).map_err(|e| anyhow::anyhow!("{e}"))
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

fn s(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}

fn summary(p: &Value) -> String {
    format!(
        "{}: {} added, {} updated, {} renamed, {} removed, {} unchanged, {} not indexed",
        s(&p["state"]),
        p["added"],
        p["updated"],
        p["renamed"],
        p["removed"],
        p["unchanged"],
        p["failed"]
    )
}

fn snippet(p: &Value) -> String {
    p["snippet"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|x| {
            if x["hl"] == true {
                format!("[{}]", s(&x["text"]))
            } else {
                s(&x["text"]).to_string()
            }
        })
        .collect()
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    let data = cli.data.clone().unwrap_or_else(default_data);
    let h = Host::system(data.clone(), Wait::Foreground);
    match cli.cmd {
        Cmd::Ipc { cmd, args } => {
            let args: Value = serde_json::from_str(&args).context("ipc arguments must be JSON")?;
            let out = match h.dispatch(&cmd, &args) {
                Ok(v) => json!({ "ok": v }),
                Err(e) => json!({ "err": e }),
            };
            println!("{out}");
        }
        Cmd::Info => {
            let v = call(&h, "info", json!({}))?;
            println!(
                "index:      {} ({})",
                s(&v["index_file"]),
                size(v["index_bytes"].as_u64().unwrap_or(0))
            );
            println!("            contains the extracted text of your documents");
            println!(
                "documents:  {} indexed, {} not indexed, {} passages",
                v["counts"]["indexed"], v["counts"]["problems"], v["counts"]["chunks"]
            );
            println!(
                "similarity: {} ({} dimensions; lexical, not a neural model)",
                s(&v["embedding"]["method"]),
                v["embedding"]["dims"]
            );
            if v["generation"]["enabled"] == true {
                println!(
                    "generation: {} ({})",
                    s(&v["generation"]["endpoint"]),
                    if v["generation"]["loopback"] == true {
                        "this computer"
                    } else {
                        "other computer, asks before sending"
                    }
                );
            } else {
                println!("generation: off (no network connections)");
            }
        }
        Cmd::Folders => {
            let v = call(&h, "folders", json!({}))?;
            for f in v.as_array().into_iter().flatten() {
                println!(
                    "{:>3}  {}  {} documents, {} not indexed{}",
                    f["id"],
                    s(&f["path"]),
                    f["counts"]["indexed"],
                    f["counts"]["problems"],
                    if f["available"] == true {
                        ""
                    } else {
                        "  (not available)"
                    }
                );
            }
        }
        Cmd::Add {
            path,
            include,
            exclude,
            max_mb,
            hidden,
        } => {
            let path = if path.is_absolute() {
                path
            } else {
                std::env::current_dir()?.join(path)
            };
            let v = call(
                &h,
                "add_folder",
                json!({ "path": path, "include": include, "exclude": exclude, "max_mb": max_mb, "hidden": hidden }),
            )?;
            println!(
                "added folder {} ({}); run `openindex index` to read it",
                v["id"],
                s(&v["path"])
            );
        }
        Cmd::Remove { id } => {
            let v = call(&h, "remove_folder", json!({ "id": id }))?;
            println!(
                "removed folder {id} and {} documents from the index",
                v["documents"]
            );
        }
        Cmd::Index { folder, quiet } => {
            let quiet = quiet || !std::io::stderr().is_terminal();
            let control = Control::default();
            let last = std::sync::Mutex::new(String::new());
            let report = |p: &Progress| {
                if quiet {
                    return;
                }
                let line = format!(
                    "{} {}/{} {}",
                    p.state,
                    p.done,
                    p.total,
                    p.current.as_deref().unwrap_or("")
                );
                let mut l = last.lock().unwrap_or_else(|e| e.into_inner());
                if *l != line {
                    eprint!("\r\x1b[2K{}", line.chars().take(110).collect::<String>());
                    let _ = std::io::stderr().flush();
                    *l = line;
                }
            };
            let p = Indexer::new(&data, &control, &report)
                .run(folder)
                .map_err(|e| anyhow::anyhow!("{e}"))?;
            if !quiet {
                eprintln!();
            }
            let p = serde_json::to_value(&p)?;
            println!("{}", summary(&p));
            for e in p["folder_errors"].as_array().into_iter().flatten() {
                println!(
                    "folder not readable: {}: {}",
                    s(&e["path"]),
                    s(&e["detail"])
                );
            }
        }
        Cmd::Status => {
            let p = call(&h, "index_status", json!({}))?;
            println!("{}", summary(&p));
            if p["state"] == "interrupted" {
                println!("the last run did not finish; run `openindex index` to resume");
            }
        }
        Cmd::Search {
            query,
            mode,
            types,
            folders,
            limit,
            json,
        } => {
            let v = call(
                &h,
                "search",
                json!({ "q": query, "mode": mode, "limit": limit, "filters": { "groups": types, "folders": folders } }),
            )?;
            if json {
                println!("{}", serde_json::to_string_pretty(&v)?);
                return Ok(());
            }
            for r in v["results"].as_array().into_iter().flatten() {
                println!("{}  [{}]", s(&r["doc"]["path"]), s(&r["doc"]["format"]));
                for p in r["passages"].as_array().into_iter().flatten() {
                    println!("    {:<24} {}", s(&p["cite_text"]), snippet(p));
                }
            }
            println!(
                "{} documents ({} ms, mode {})",
                v["total_docs"],
                v["took_ms"],
                s(&v["mode"])
            );
        }
        Cmd::Ask {
            question,
            generate,
            yes,
            json,
        } => {
            let mut args = json!({ "question": question, "generate": generate });
            let v = match h.run("ask", &args) {
                Ok(v) => v,
                Err(e) if e.code == "confirm_required" => {
                    println!(
                        "These passages would be sent to {}:",
                        s(&e.params["endpoint"])
                    );
                    for p in e.params["passages"].as_array().into_iter().flatten() {
                        println!(
                            "  [{}] {} ({}), {} characters",
                            p["n"],
                            s(&p["path"]),
                            s(&p["cite"]),
                            p["chars"]
                        );
                    }
                    if !yes {
                        bail!("nothing was sent; run again with --yes to send these passages");
                    }
                    args["confirm"] = e.params["fingerprint"].clone();
                    call(&h, "ask", args)?
                }
                Err(e) => bail!("{e}"),
            };
            if json {
                println!("{}", serde_json::to_string_pretty(&v)?);
                return Ok(());
            }
            if let Some(g) = v["generated"].as_object() {
                println!(
                    "Generated by {} at {} (may be wrong; check the sources):",
                    s(&g["model"]),
                    s(&g["endpoint"])
                );
                println!("{}\n", s(&g["text"]));
            }
            println!("Extract from your documents (not generated):");
            if v["extract"].as_array().is_none_or(|a| a.is_empty()) {
                println!("  no matching sentence found");
            }
            for x in v["extract"].as_array().into_iter().flatten() {
                println!("  {} [{}]", s(&x["text"]), x["n"]);
            }
            println!("Sources:");
            for p in v["passages"].as_array().into_iter().flatten() {
                println!(
                    "  [{}] {} ({})",
                    p["n"],
                    s(&p["doc"]["path"]),
                    s(&p["passage"]["cite_text"])
                );
            }
        }
        Cmd::Show { doc, seg } => {
            let v = call(&h, "preview", json!({ "doc": doc, "seg": seg }))?;
            println!(
                "{} ({} {})",
                s(&v["doc"]["path"]),
                s(&v["segments"][0]["kind"]),
                v["seg"]
            );
            println!("{}", s(&v["text"]));
        }
        Cmd::Problems => {
            let v = call(&h, "documents", json!({ "problems": true }))?;
            for d in v["documents"].as_array().into_iter().flatten() {
                println!(
                    "{:<11} {}  {}",
                    s(&d["status"]),
                    s(&d["path"]),
                    s(&d["detail"])
                );
            }
            println!("{} files not indexed", v["total"]);
        }
        Cmd::Compact => {
            let v = call(&h, "compact", json!({}))?;
            println!(
                "index compacted: {}",
                size(v["bytes"].as_u64().unwrap_or(0))
            );
        }
    }
    Ok(())
}
