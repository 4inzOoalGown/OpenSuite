use anyhow::Context;
use clap::{Parser, Subcommand};
use openasset_core::service::{Host, Wait};
use serde_json::{json, Value};
use std::path::PathBuf;

/// Local digital asset catalogue: indexes images, audio and 3D models in folders you add, read-only
#[derive(Parser)]
#[command(name = "openasset", version)]
struct Cli {
    /// Folder that holds the catalogue (openasset.db), the thumbnail cache and the log
    #[arg(long, env = "OPENASSET_DATA", global = true)]
    data: Option<PathBuf>,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// List library folders
    Libraries,
    /// Add a library folder (files in it are only read, never changed)
    Add { path: PathBuf },
    /// Remove a library folder from the catalogue (no file is deleted)
    Remove { id: i64 },
    /// Index all libraries, or one with --library
    Scan {
        #[arg(long)]
        library: Option<i64>,
    },
    /// Search assets (text, tag:x, type:image|audio|model|texture, ext:png, color:blue)
    Search {
        #[arg(default_value = "")]
        q: String,
        #[arg(long)]
        json: bool,
        #[arg(long, default_value_t = 100)]
        limit: i64,
    },
    /// Show one asset with its metadata
    Show { id: i64 },
    /// Add tags to an asset (or remove them with --remove)
    Tag {
        id: i64,
        tags: Vec<String>,
        #[arg(long)]
        remove: bool,
    },
    /// Duplicate groups (same BLAKE3 hash of the full file)
    Duplicates,
    /// Images that look similar: groups, or the ones similar to asset <id>
    Similar {
        id: Option<i64>,
        /// strict, normal or loose
        #[arg(long, default_value = "normal")]
        level: String,
        #[arg(long, default_value_t = 100)]
        limit: usize,
    },
    /// Missing files whose content was found elsewhere, and files recognised again
    Moved,
    /// Say that a missing asset and a present one are the same file
    Same { missing: i64, present: i64 },
    /// Hash the files of a duplicate group again
    Verify { hash: String },
    /// Problems found by the last scan (unreadable files and folders, parse errors)
    Issues,
    /// Write the thumbnail of an asset as PNG
    Thumb { id: i64, out: PathBuf },
    /// Remove missing assets from the catalogue
    PruneMissing,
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
    base.join("org.openecosystem.openasset")
}

fn call(h: &Host, cmd: &str, args: Value) -> anyhow::Result<Value> {
    h.run(cmd, &args).map_err(|e| anyhow::anyhow!("{e}"))
}

fn size(b: i64) -> String {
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

fn info(a: &Value) -> String {
    let mut p = Vec::new();
    if let (Some(w), Some(h)) = (a["width"].as_i64(), a["height"].as_i64()) {
        p.push(format!("{w}x{h}"));
    }
    if let Some(d) = a["duration_ms"].as_i64() {
        p.push(format!("{:.2} s", d as f64 / 1000.0));
    }
    if let Some(t) = a["triangles"].as_i64() {
        p.push(format!("{t} tris"));
    }
    p.join(" ")
}

fn line(a: &Value) -> String {
    format!(
        "{:>6}  {:<6} {:>10}  {:<12} {}",
        a["id"],
        a["format"].as_str().unwrap_or(""),
        size(a["size"].as_i64().unwrap_or(0)),
        info(a),
        a["path"].as_str().unwrap_or("")
    )
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    let data = cli.data.clone().unwrap_or_else(default_data);
    let h = Host::new(data, Wait::Foreground);
    match cli.cmd {
        Cmd::Ipc { cmd, args } => {
            let args: Value = serde_json::from_str(&args).context("ipc arguments must be JSON")?;
            let out = match h.dispatch(&cmd, &args) {
                Ok(v) => json!({ "ok": v }),
                Err(e) => json!({ "err": e }),
            };
            println!("{out}");
        }
        Cmd::Libraries => {
            for l in call(&h, "libraries", json!({}))?
                .as_array()
                .into_iter()
                .flatten()
            {
                println!(
                    "{:>4}  {}  {} assets, {} missing, {} problems{}",
                    l["id"],
                    l["path"].as_str().unwrap_or(""),
                    l["assets"],
                    l["missing"],
                    l["errors"],
                    if l["available"] == json!(false) {
                        "  (not available)"
                    } else {
                        ""
                    }
                );
            }
        }
        Cmd::Add { path } => {
            let v = call(&h, "add_library", json!({ "path": path }))?;
            println!(
                "added library {} ({})",
                v["id"],
                v["path"].as_str().unwrap_or("")
            );
        }
        Cmd::Remove { id } => {
            call(&h, "remove_library", json!({ "id": id }))?;
            println!("removed library {id} from the catalogue; no file was deleted");
        }
        Cmd::Scan { library } => {
            let t = std::time::Instant::now();
            let v = call(&h, "scan_start", json!({ "library_id": library }))?;
            let p = &v["progress"];
            println!(
                "{}: {} files, {} new, {} changed, {} unchanged, {} missing, {} problems in {:.2} s",
                p["state"].as_str().unwrap_or(""),
                p["files_total"],
                p["new"],
                p["changed"],
                p["unchanged"],
                p["missing"],
                p["errors"],
                t.elapsed().as_secs_f64()
            );
            if p["moved"].as_u64().unwrap_or(0) > 0 {
                println!("{} moved files recognised again", p["moved"]);
            }
            if let Some(m) = p["message"].as_str() {
                println!("error: {m}");
            }
        }
        Cmd::Search {
            q,
            json: as_json,
            limit,
        } => {
            let v = call(&h, "search", json!({ "query": { "q": q, "limit": limit } }))?;
            if as_json {
                println!("{}", serde_json::to_string_pretty(&v)?);
            } else {
                for a in v["items"].as_array().into_iter().flatten() {
                    println!(
                        "{:>6}  {:<6} {:<8} {:>10}  {:<18} {}",
                        a["id"],
                        a["format"].as_str().unwrap_or(""),
                        a["status"].as_str().unwrap_or(""),
                        size(a["size"].as_i64().unwrap_or(0)),
                        info(a),
                        a["path"].as_str().unwrap_or("")
                    );
                }
                println!(
                    "{} of {} shown",
                    v["items"].as_array().map_or(0, |a| a.len()),
                    v["total"]
                );
            }
        }
        Cmd::Show { id } => println!(
            "{}",
            serde_json::to_string_pretty(&call(&h, "asset", json!({ "id": id }))?)?
        ),
        Cmd::Tag { id, tags, remove } => {
            let args = if remove {
                json!({ "ids": [id], "remove": tags })
            } else {
                json!({ "ids": [id], "add": tags })
            };
            call(&h, "set_tags", args)?;
            let a = call(&h, "asset", json!({ "id": id }))?;
            println!("tags: {}", a["asset"]["tags"]);
        }
        Cmd::Duplicates => {
            for g in call(&h, "duplicates", json!({}))?
                .as_array()
                .into_iter()
                .flatten()
            {
                println!(
                    "{}  {} copies of {}",
                    g["hash"].as_str().unwrap_or(""),
                    g["count"],
                    size(g["size"].as_i64().unwrap_or(0))
                );
                let hash = g["hash"].as_str().unwrap_or("");
                for a in call(&h, "duplicate_group", json!({ "hash": hash }))?
                    .as_array()
                    .into_iter()
                    .flatten()
                {
                    println!("    {}", a["path"].as_str().unwrap_or(""));
                }
            }
        }
        Cmd::Similar {
            id: Some(id),
            level,
            ..
        } => {
            let v = call(&h, "similar_to", json!({ "id": id, "level": level }))?;
            match v["state"].as_str() {
                Some("plain") => {
                    println!("the image has almost only one colour; nothing to compare")
                }
                Some("pending") => println!("the image has not been compared yet; scan first"),
                Some("failed") => println!("not compared: {}", v["error"].as_str().unwrap_or("")),
                _ => {}
            }
            for a in v["items"].as_array().into_iter().flatten() {
                println!("{}", line(a));
            }
            println!("{} images look similar", v["total"]);
        }
        Cmd::Similar { level, limit, .. } => {
            let v = call(
                &h,
                "similar_groups",
                json!({ "level": level, "limit": limit }),
            )?;
            for g in v["groups"].as_array().into_iter().flatten() {
                println!("{} images look similar", g["count"]);
                for a in g["items"].as_array().into_iter().flatten() {
                    println!("{}", line(a));
                }
            }
            println!(
                "{} of {} groups shown",
                v["groups"].as_array().map_or(0, |g| g.len()),
                v["total"]
            );
        }
        Cmd::Moved => {
            let v = call(&h, "moved", json!({}))?;
            for o in v["open"].as_array().into_iter().flatten() {
                println!("missing ({}):", o["reason"].as_str().unwrap_or(""));
                println!("{}", line(&o["missing"]));
                println!("  same content now at:");
                for a in o["present"].as_array().into_iter().flatten() {
                    println!("{}", line(a));
                }
            }
            println!("{} to decide", v["total"]);
            for m in v["recent"].as_array().into_iter().flatten() {
                println!(
                    "recognised again: {} -> {}",
                    m["from"].as_str().unwrap_or(""),
                    m["to"].as_str().unwrap_or("")
                );
            }
        }
        Cmd::Same { missing, present } => {
            call(
                &h,
                "same_file",
                json!({ "missing": missing, "present": present }),
            )?;
            let a = call(&h, "asset", json!({ "id": missing }))?;
            println!("{}", line(&a["asset"]));
        }
        Cmd::Verify { hash } => {
            let v = call(&h, "verify_duplicates", json!({ "hash": hash }))?;
            for f in v["files"].as_array().into_iter().flatten() {
                println!(
                    "{}  {}",
                    if f["same"] == json!(true) {
                        "same     "
                    } else {
                        "DIFFERENT"
                    },
                    f["path"].as_str().unwrap_or("")
                );
            }
            println!(
                "{}",
                if v["verified"] == json!(true) {
                    "verified: all files have identical content"
                } else {
                    "not verified"
                }
            );
        }
        Cmd::Issues => {
            for i in call(&h, "issues", json!({}))?
                .as_array()
                .into_iter()
                .flatten()
            {
                println!(
                    "{:<18} {}  {}",
                    i["code"].as_str().unwrap_or(""),
                    i["path"].as_str().unwrap_or(""),
                    i["message"].as_str().unwrap_or("")
                );
            }
        }
        Cmd::Thumb { id, out } => {
            let v = call(&h, "thumbs", json!({ "ids": [id] }))?;
            let t = &v[id.to_string()];
            let d = t["data"].as_str().unwrap_or("");
            let b64 = d.split_once(',').map(|x| x.1).unwrap_or("");
            use base64::Engine;
            std::fs::write(&out, base64::engine::general_purpose::STANDARD.decode(b64)?)
                .with_context(|| out.display().to_string())?;
            match t["error"].as_str() {
                Some(e) => println!(
                    "preview failed: {e}; placeholder written to {}",
                    out.display()
                ),
                None => println!("written {}", out.display()),
            }
        }
        Cmd::PruneMissing => {
            let v = call(&h, "remove_missing", json!({}))?;
            println!("{} missing assets removed from the catalogue", v["removed"]);
        }
    }
    Ok(())
}
