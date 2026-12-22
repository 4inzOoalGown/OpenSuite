use anyhow::{bail, Context};
use clap::{Args, Parser, Subcommand};
use openocr_core::metrics;
use openocr_core::service::{Host, Mode};
use serde_json::{json, Value};
use std::io::Read;
use std::path::PathBuf;

const MAX_IPC_BYTES: u64 = 128 * 1024 * 1024;

/// Local document recognition with Tesseract: import images and scanned PDFs, recognise them and export searchable PDF, DOCX, TXT or JSON
#[derive(Parser)]
#[command(name = "openocr", version)]
struct Cli {
    /// Folder that holds the history database (openocr.sqlite3)
    #[arg(long, env = "OPENOCR_DATA", global = true)]
    data: Option<PathBuf>,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Args, Clone, Default)]
struct Opts {
    /// Tesseract language (repeat for several, e.g. --lang deu --lang eng)
    #[arg(long = "lang")]
    langs: Vec<String>,
    /// Tesseract page segmentation mode (1, 3, 4, 5, 6, 7, 11, 12, 13)
    #[arg(long)]
    psm: Option<u32>,
    /// Resolution to assume when the file has none
    #[arg(long)]
    dpi: Option<u32>,
    /// Turn every page by this many quarter turns clockwise before recognition
    #[arg(long)]
    rotate: Option<u32>,
    #[arg(long)]
    no_auto_rotate: bool,
    #[arg(long)]
    no_deskew: bool,
    #[arg(long)]
    no_binarize: bool,
    #[arg(long)]
    despeckle: bool,
}

impl Opts {
    fn to_json(&self) -> Value {
        let mut o = serde_json::Map::new();
        if !self.langs.is_empty() {
            o.insert("langs".into(), json!(self.langs));
        }
        if let Some(p) = self.psm {
            o.insert("psm".into(), json!(p));
        }
        if let Some(d) = self.dpi {
            o.insert("dpi".into(), json!(d));
        }
        let mut prep = serde_json::Map::new();
        if let Some(r) = self.rotate {
            prep.insert("rotate".into(), json!(r));
        }
        if self.no_auto_rotate {
            prep.insert("auto_rotate".into(), json!(false));
        }
        if self.no_deskew {
            prep.insert("deskew".into(), json!(false));
        }
        if self.no_binarize {
            prep.insert("binarize".into(), json!(false));
        }
        if self.despeckle {
            prep.insert("despeckle".into(), json!(true));
        }
        if !prep.is_empty() {
            o.insert("prep".into(), Value::Object(prep));
        }
        Value::Object(o)
    }
}

#[derive(Subcommand)]
enum Cmd {
    /// Show where Tesseract was found, its version and installed languages
    Engine,
    /// Add files (and the files of --folder) to the history; with --recognize they are recognised one after another
    Add {
        paths: Vec<PathBuf>,
        #[arg(long)]
        folder: Option<PathBuf>,
        #[arg(long)]
        recognize: bool,
        #[command(flatten)]
        opts: Opts,
    },
    /// Recognise a document of the history again
    Recognize {
        id: i64,
        #[command(flatten)]
        opts: Opts,
    },
    /// List the document history
    List {
        #[arg(long)]
        json: bool,
    },
    /// Print the recognised text (with your corrections) of a document
    Show {
        id: i64,
        /// Only this page (1-based)
        #[arg(long)]
        page: Option<i64>,
    },
    /// Write a searchable PDF, DOCX, TXT or JSON into a folder; existing files are never overwritten
    Export {
        id: i64,
        #[arg(long, value_parser = ["pdf", "docx", "txt", "json"])]
        format: String,
        #[arg(long)]
        dir: PathBuf,
    },
    /// Remove a document from the history (the source file is not touched; a stored clipboard picture is deleted)
    Delete { id: i64 },
    /// Recognise a file and compare it with reference text files (one per page): character and word error rate
    Eval {
        file: PathBuf,
        #[arg(long = "gt", required = true)]
        gt: Vec<PathBuf>,
        #[arg(long)]
        json: bool,
        #[command(flatten)]
        opts: Opts,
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
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local").join("share")))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("org.openecosystem.openocr")
}

fn call(h: &Host, cmd: &str, args: Value) -> anyhow::Result<Value> {
    let progress = |p: &Value| {
        eprintln!(
            "  page {}/{} {}",
            p["page"].as_u64().unwrap_or(0) + 1,
            p["pages"].as_u64().unwrap_or(0),
            p["stage"].as_str().unwrap_or("")
        );
    };
    h.dispatch(cmd, &args, Some(&progress)).map_err(|e| {
        let v: Value = serde_json::from_str(&e).unwrap_or(Value::Null);
        anyhow::anyhow!(
            "{} ({})",
            v["message"].as_str().unwrap_or(&e),
            v["code"].as_str().unwrap_or("error")
        )
    })
}

fn abs(p: PathBuf) -> anyhow::Result<String> {
    let a = if p.is_absolute() {
        p
    } else {
        std::env::current_dir()?.join(p)
    };
    Ok(a.display().to_string())
}

fn conf(v: &Value) -> String {
    v.as_f64()
        .map(|c| format!("{c:.1}"))
        .unwrap_or_else(|| "-".into())
}

fn page_texts(h: &Host, id: i64) -> anyhow::Result<Vec<String>> {
    let d = call(h, "document", json!({ "id": id }))?;
    let mut out = Vec::new();
    for p in d["pages"].as_array().cloned().unwrap_or_default() {
        let v = call(h, "page", json!({ "id": id, "page": p["idx"] }))?;
        out.push(v["text"].as_str().unwrap_or("").to_string());
    }
    Ok(out)
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    let data = cli.data.unwrap_or_else(default_data);
    if let Cmd::Ipc { cmd, args } = &cli.cmd {
        let mut text = args.clone();
        if text == "-" {
            text.clear();
            std::io::stdin()
                .take(MAX_IPC_BYTES)
                .read_to_string(&mut text)?;
        }
        let args: Value = serde_json::from_str(&text).context("ipc arguments must be JSON")?;
        let host = Host::system(data, Mode::Inline);
        let out = match host {
            Ok(h) => match h.dispatch(cmd, &args, None) {
                Ok(v) => json!({ "ok": v }),
                Err(e) => json!({ "err": e }),
            },
            Err(e) => json!({ "err": e.to_json() }),
        };
        println!("{out}");
        return Ok(());
    }
    let h = Host::system(data.clone(), Mode::Inline).map_err(|e| anyhow::anyhow!(e.message))?;
    match cli.cmd {
        Cmd::Engine => {
            let e = call(&h, "engine", json!({ "refresh": true }))?;
            if e["found"].as_bool() == Some(true) {
                println!(
                    "Tesseract {} at {} ({})",
                    e["version"].as_str().unwrap_or("?"),
                    e["path"].as_str().unwrap_or("?"),
                    e["source"].as_str().unwrap_or("")
                );
                println!(
                    "languages: {}",
                    e["langs"]
                        .as_array()
                        .map(|a| a
                            .iter()
                            .filter_map(|x| x.as_str())
                            .collect::<Vec<_>>()
                            .join(", "))
                        .unwrap_or_default()
                );
                println!(
                    "orientation detection (osd): {}",
                    if e["osd"].as_bool() == Some(true) {
                        "installed"
                    } else {
                        "not installed"
                    }
                );
                if let Some(d) = e["tessdata"].as_str() {
                    println!("tessdata: {d}");
                }
            } else {
                println!(
                    "Tesseract was not found ({}).",
                    e["problem"].as_str().unwrap_or("")
                );
                for s in e["searched"].as_array().cloned().unwrap_or_default() {
                    println!("  searched {}", s["path"].as_str().unwrap_or(""));
                }
                println!("Install it: Debian/Ubuntu: sudo apt-get install tesseract-ocr tesseract-ocr-eng tesseract-ocr-deu");
                println!("            Windows: install Tesseract (UB Mannheim build) to C:\\Program Files\\Tesseract-OCR or put tesseract.exe on PATH");
                println!("            macOS: brew install tesseract tesseract-lang");
                std::process::exit(2);
            }
        }
        Cmd::Add {
            paths,
            folder,
            recognize,
            opts,
        } => {
            let paths: Vec<String> = paths.into_iter().map(abs).collect::<anyhow::Result<_>>()?;
            let folder = folder.map(abs).transpose()?;
            let r = call(
                &h,
                "import",
                json!({ "paths": paths, "folder": folder, "queue": recognize, "options": opts.to_json() }),
            )?;
            for id in r["added"].as_array().cloned().unwrap_or_default() {
                println!("added {id}");
            }
            for id in r["existing"].as_array().cloned().unwrap_or_default() {
                println!("already in history: {id}");
            }
            for x in r["rejected"].as_array().cloned().unwrap_or_default() {
                println!(
                    "rejected {}: {}",
                    x["path"].as_str().unwrap_or(""),
                    x["error"]["message"].as_str().unwrap_or("")
                );
            }
            for f in r["run"]["finished"].as_array().cloned().unwrap_or_default() {
                println!(
                    "document {}: {}",
                    f["id"],
                    f["status"].as_str().unwrap_or("")
                );
            }
        }
        Cmd::Recognize { id, opts } => {
            let r = call(
                &h,
                "recognize",
                json!({ "id": id, "options": opts.to_json() }),
            )?;
            let d = &r["doc"];
            println!(
                "document {id}: {} in {} ms, {} words, mean confidence {}",
                d["status"].as_str().unwrap_or(""),
                d["duration_ms"],
                d["words"],
                conf(&d["mean_conf"])
            );
            if d["status"] != "done" {
                if let Some(e) = d["error"]["message"].as_str() {
                    println!("{e}");
                }
            }
        }
        Cmd::List { json } => {
            let docs = call(&h, "documents", json!({}))?;
            if json {
                println!("{}", serde_json::to_string_pretty(&docs)?);
            } else {
                for d in docs.as_array().cloned().unwrap_or_default() {
                    println!(
                        "{:>5}  {:<11} {:>3} p  conf {:>5}  {}",
                        d["id"],
                        d["status"].as_str().unwrap_or(""),
                        d["page_count"],
                        conf(&d["mean_conf"]),
                        d["name"].as_str().unwrap_or("")
                    );
                }
            }
        }
        Cmd::Show { id, page } => {
            let texts = page_texts(&h, id)?;
            match page {
                Some(p) => println!(
                    "{}",
                    texts.get((p - 1).max(0) as usize).context("no such page")?
                ),
                None => println!("{}", texts.join("\n\u{0C}\n")),
            }
        }
        Cmd::Export { id, format, dir } => {
            let r = call(
                &h,
                "export",
                json!({ "id": id, "format": format, "dir": abs(dir)? }),
            )?;
            println!("{}", r["path"].as_str().unwrap_or(""));
        }
        Cmd::Delete { id } => {
            call(&h, "delete", json!({ "id": id }))?;
        }
        Cmd::Eval {
            file,
            gt,
            json: as_json,
            opts,
        } => {
            let path = abs(file)?;
            let r = call(
                &h,
                "import",
                json!({ "paths": [path], "queue": false, "options": opts.to_json() }),
            )?;
            let id = r["added"][0]
                .as_i64()
                .or_else(|| r["existing"][0].as_i64())
                .context("file was not imported")?;
            let t0 = std::time::Instant::now();
            let rec = call(
                &h,
                "recognize",
                json!({ "id": id, "options": opts.to_json() }),
            )?;
            let ms = t0.elapsed().as_millis();
            let texts = page_texts(&h, id)?;
            if texts.len() != gt.len() {
                bail!("{} pages but {} reference files", texts.len(), gt.len());
            }
            let mut rows = Vec::new();
            let (mut ce, mut cn, mut we, mut wn) = (0, 0, 0, 0);
            for (i, (t, g)) in texts.iter().zip(&gt).enumerate() {
                let reference =
                    std::fs::read_to_string(g).with_context(|| g.display().to_string())?;
                let r = metrics::rates(&reference, t);
                ce += r.char_errors;
                cn += r.ref_chars;
                we += r.word_errors;
                wn += r.ref_words;
                rows.push(json!({ "page": i + 1, "rates": r }));
            }
            let d = &rec["doc"];
            let pages = call(&h, "document", json!({ "id": id }))?;
            let out = json!({
                "file": path,
                "status": d["status"],
                "duration_ms": ms,
                "mean_conf": d["mean_conf"],
                "chars": cn, "char_errors": ce, "cer": if cn > 0 { ce as f64 / cn as f64 } else { 0.0 },
                "words": wn, "word_errors": we, "wer": if wn > 0 { we as f64 / wn as f64 } else { 0.0 },
                "pages": rows,
                "prep": pages["pages"].as_array().map(|a| a.iter().map(|p| p["prep"].clone()).collect::<Vec<_>>()),
            });
            if as_json {
                println!("{}", serde_json::to_string(&out)?);
            } else {
                println!(
                    "{}: {} | CER {:.4} ({}/{}) | WER {:.4} ({}/{}) | {} ms | conf {}",
                    out["file"].as_str().unwrap_or(""),
                    out["status"].as_str().unwrap_or(""),
                    out["cer"].as_f64().unwrap_or(0.0),
                    ce,
                    cn,
                    out["wer"].as_f64().unwrap_or(0.0),
                    we,
                    wn,
                    ms,
                    conf(&out["mean_conf"])
                );
            }
        }
        Cmd::Ipc { .. } => unreachable!(),
    }
    Ok(())
}
