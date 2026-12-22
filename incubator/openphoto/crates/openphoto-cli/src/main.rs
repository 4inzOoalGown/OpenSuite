use anyhow::{bail, Context};
use clap::{Parser, Subcommand};
use openphoto_core::edit::{Edit, Hsl, OutSpace};
use openphoto_core::export::Format;
use openphoto_core::service::Host;
use openphoto_core::{pipeline, synth};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::time::Instant;

/// Photo catalogue and non-destructive editor: imports folders by reference, renders edits, exports copies
#[derive(Parser)]
#[command(name = "openphoto", version)]
struct Cli {
    /// Folder that holds catalog.sqlite and the thumbnail cache
    #[arg(long, env = "OPENPHOTO_DATA", global = true)]
    data: Option<PathBuf>,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Add the photos of a folder to the catalogue (files are only read, never moved or changed)
    Import {
        dir: PathBuf,
        /// Do not look into subfolders
        #[arg(long)]
        flat: bool,
        /// Do not read existing XMP sidecar files
        #[arg(long)]
        no_xmp: bool,
    },
    /// List the photos in the catalogue
    List {
        /// Search in names, keywords, captions and camera
        #[arg(long)]
        q: Option<String>,
        /// Only photos with at least this many stars
        #[arg(long)]
        rating: Option<i64>,
        #[arg(long)]
        json: bool,
    },
    /// Show one photo with its metadata and edit settings
    Show { id: i64 },
    /// Render edited copies into a folder
    Export {
        #[arg(required = true)]
        ids: Vec<i64>,
        #[arg(long)]
        dir: PathBuf,
        /// jpeg, png or tiff
        #[arg(long, default_value = "jpeg")]
        format: String,
        /// 8 or 16 (png and tiff)
        #[arg(long, default_value_t = 8)]
        bits: u8,
        /// Scale so that the long edge has at most this many pixels
        #[arg(long)]
        long_edge: Option<u32>,
        /// File name template, for example {date}_{seq}_{name}
        #[arg(long, default_value = "{name}")]
        template: String,
        /// What to do when a target file exists: ask (stop), skip, rename or overwrite
        #[arg(long, default_value = "ask")]
        on_conflict: String,
        /// Keep GPS position in the exported files
        #[arg(long)]
        keep_location: bool,
    },
    /// Write rating, label, keywords, title and caption into XMP sidecar files next to the originals
    Xmp {
        #[arg(required = true)]
        ids: Vec<i64>,
        /// Replace sidecar files that already exist
        #[arg(long)]
        overwrite: bool,
    },
    /// Read rating, label, keywords, title and caption from XMP sidecar files (shows the changes; --apply stores them)
    ReadXmp {
        #[arg(required = true)]
        ids: Vec<i64>,
        /// Replace the catalogue values
        #[arg(long)]
        apply: bool,
    },
    /// Measure render time for a synthetic image held in memory
    Bench {
        #[arg(long, default_value_t = 6000)]
        width: usize,
        #[arg(long, default_value_t = 4000)]
        height: usize,
        #[arg(long, default_value_t = 3)]
        runs: usize,
    },
    #[command(hide = true)]
    Synth {
        dir: PathBuf,
        #[arg(long, default_value_t = 1)]
        scale: u32,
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
    base.join("org.openecosystem.openphoto")
}

fn abs(p: PathBuf) -> anyhow::Result<PathBuf> {
    Ok(if p.is_absolute() {
        p
    } else {
        std::env::current_dir()?.join(p)
    })
}

fn call(h: &Host, cmd: &str, args: Value) -> anyhow::Result<Value> {
    h.run(cmd, &args, &|p| {
        if let (Some(d), Some(t)) = (p["done"].as_u64(), p["total"].as_u64()) {
            eprint!("\r{d}/{t}");
            if d == t {
                eprintln!();
            }
        }
    })
    .map_err(|e| anyhow::anyhow!("{} ({})", e.message, e.code))
}

fn print_issues(v: &Value) {
    for f in v.as_array().into_iter().flatten() {
        println!(
            "  sidecar {}: {}",
            f["path"].as_str().unwrap_or(""),
            f["message"].as_str().unwrap_or("")
        );
    }
}

fn typical() -> Edit {
    let mut hsl = [Hsl::default(); 8];
    hsl[5].s = -20.0;
    hsl[2].h = 10.0;
    Edit {
        temperature: 5600.0,
        tint: 8.0,
        exposure: 0.4,
        contrast: 20.0,
        highlights: -40.0,
        shadows: 30.0,
        saturation: 10.0,
        vibrance: 20.0,
        curve: vec![[0.0, 0.0], [0.25, 0.22], [0.75, 0.8], [1.0, 1.0]],
        hsl,
        vignette: openphoto_core::edit::Vignette {
            amount: -20.0,
            midpoint: 50.0,
            feather: 50.0,
        },
        ..Edit::default()
    }
}

fn bench(w: usize, h: usize, runs: usize) -> anyhow::Result<()> {
    let t = Instant::now();
    let src = synth::gradient(w, h);
    let gen = t.elapsed();
    println!(
        "profile: {}  threads: {}  image: {w}x{h} ({:.1} MP, f32 linear RGB)  generate: {:.0} ms",
        if cfg!(debug_assertions) {
            "debug"
        } else {
            "release"
        },
        openphoto_core::img::threads(),
        (w * h) as f64 / 1e6,
        gen.as_secs_f64() * 1000.0
    );
    let e = typical();
    let mut detail = typical();
    detail.sharpen.amount = 60.0;
    detail.denoise.luma = 30.0;
    let t = Instant::now();
    let proxy = src.fit_down(openphoto_core::service::PROXY);
    println!(
        "proxy {}x{} (long edge {}): {:.0} ms",
        proxy.w,
        proxy.h,
        openphoto_core::service::PROXY,
        t.elapsed().as_secs_f64() * 1000.0
    );
    let mut times = Vec::new();
    for _ in 0..runs {
        let t = Instant::now();
        pipeline::render_fit(&proxy, (w, h), &e, 1600);
        times.push(format!("{:.0}", t.elapsed().as_secs_f64() * 1000.0));
    }
    println!("preview 1600 px from the proxy, typical edit (what the Develop view does per change): runs (ms): {}", times.join(", "));
    let cases: [(&str, &Edit, Option<usize>); 4] = [
        (
            "preview 1600 px from the full image, typical edit",
            &e,
            Some(1600),
        ),
        ("full size, default edit", &Edit::default(), None),
        ("full size, typical edit", &e, None),
        (
            "full size, typical edit + sharpen + luminance NR",
            &detail,
            None,
        ),
    ];
    for (name, edit, max) in cases {
        let mut times = Vec::new();
        let mut dims = (0, 0);
        for _ in 0..runs {
            let t = Instant::now();
            let img = match max {
                Some(m) => pipeline::render_fit(&src, (w, h), edit, m),
                None => pipeline::render(&src, (w, h), edit, pipeline::output_dims(w, h, edit)),
            };
            times.push(t.elapsed().as_secs_f64() * 1000.0);
            dims = (img.w, img.h);
        }
        println!(
            "{name}: output {}x{}  runs (ms): {}",
            dims.0,
            dims.1,
            times
                .iter()
                .map(|t| format!("{t:.0}"))
                .collect::<Vec<_>>()
                .join(", ")
        );
    }
    let img = pipeline::render(&src, (w, h), &e, (w, h));
    let t = Instant::now();
    let jpg = openphoto_core::export::encode(&img, Format::Jpeg, 8, OutSpace::Srgb, 90, None)?;
    println!(
        "JPEG encode full size q90: {:.0} ms ({} bytes)",
        t.elapsed().as_secs_f64() * 1000.0,
        jpg.len()
    );
    Ok(())
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    let data = cli.data.clone().unwrap_or_else(default_data);
    let h = Host::new(data);
    match cli.cmd {
        Cmd::Ipc { cmd, args } => {
            let args: Value = serde_json::from_str(&args).context("ipc arguments must be JSON")?;
            let out = match h.dispatch(&cmd, &args, &|_| {}) {
                Ok(v) => json!({ "ok": v }),
                Err(e) => json!({ "err": e }),
            };
            println!("{out}");
        }
        Cmd::Synth { dir, scale } => {
            for f in synth::fixtures_scaled(&abs(dir)?, scale)? {
                println!("{f}");
            }
        }
        Cmd::Bench {
            width,
            height,
            runs,
        } => bench(width, height, runs.max(1))?,
        Cmd::Import { dir, flat, no_xmp } => {
            let r = call(
                &h,
                "import",
                json!({ "path": abs(dir)?, "recursive": !flat, "read_xmp": !no_xmp }),
            )?;
            println!(
                "found {}, added {}, already in catalogue {}, not supported {}, failed {}",
                r["found"],
                r["added"].as_array().map_or(0, |a| a.len()),
                r["known"],
                r["unsupported"],
                r["failed"].as_array().map_or(0, |a| a.len())
            );
            for f in r["failed"].as_array().into_iter().flatten() {
                println!(
                    "  failed {}: {}",
                    f["path"].as_str().unwrap_or(""),
                    f["message"].as_str().unwrap_or("")
                );
            }
            println!("XMP sidecars read {}", r["sidecars"]);
            print_issues(&r["sidecar_issues"]);
        }
        Cmd::List { q, rating, json } => {
            let v = call(
                &h,
                "photos",
                json!({ "filter": { "q": q, "min_rating": rating } }),
            )?;
            if json {
                println!("{}", serde_json::to_string_pretty(&v)?);
            } else {
                println!(
                    "{:>6}  {:<36} {:>11} {:<5} {:<19} PATH",
                    "ID", "NAME", "SIZE", "STARS", "CAPTURED"
                );
                for p in v.as_array().into_iter().flatten() {
                    let name = match p["copy_name"].as_str() {
                        Some(c) => format!("{} ({c})", p["name"].as_str().unwrap_or("")),
                        None => p["name"].as_str().unwrap_or("").to_string(),
                    };
                    println!(
                        "{:>6}  {:<36} {:>11} {:<5} {:<19} {}",
                        p["id"],
                        name.chars().take(36).collect::<String>(),
                        format!("{}x{}", p["width"], p["height"]),
                        "*".repeat(p["rating"].as_u64().unwrap_or(0) as usize),
                        p["captured"].as_str().unwrap_or("-"),
                        p["path"].as_str().unwrap_or("")
                    );
                }
            }
        }
        Cmd::Show { id } => println!(
            "{}",
            serde_json::to_string_pretty(&call(&h, "photo", json!({ "id": id }))?)?
        ),
        Cmd::Export {
            ids,
            dir,
            format,
            bits,
            long_edge,
            template,
            on_conflict,
            keep_location,
        } => {
            let settings = json!({
                "dir": abs(dir)?, "format": format, "bits": bits, "template": template,
                "resize": if long_edge.is_some() { "long_edge" } else { "none" }, "long_edge": long_edge.unwrap_or(2048),
                "strip_location": !keep_location,
            });
            let r = call(
                &h,
                "export",
                json!({ "ids": ids, "settings": settings, "on_conflict": on_conflict }),
            )?;
            for w in r["written"].as_array().into_iter().flatten() {
                println!(
                    "wrote {} ({}x{})",
                    w["path"].as_str().unwrap_or(""),
                    w["width"],
                    w["height"]
                );
            }
            for s in r["skipped"].as_array().into_iter().flatten() {
                println!(
                    "skipped {} ({})",
                    s["path"].as_str().unwrap_or(""),
                    s["conflict"].as_str().unwrap_or("")
                );
            }
            for f in r["warnings"].as_array().into_iter().flatten() {
                println!(
                    "warning {}: {}",
                    f["path"].as_str().unwrap_or(""),
                    f["message"].as_str().unwrap_or("")
                );
            }
            let failed = r["failed"].as_array().map_or(0, |a| a.len());
            for f in r["failed"].as_array().into_iter().flatten() {
                println!(
                    "failed {}: {}",
                    f["path"].as_str().unwrap_or(""),
                    f["message"].as_str().unwrap_or("")
                );
            }
            if failed > 0 {
                bail!("{failed} exports failed");
            }
        }
        Cmd::Xmp { ids, overwrite } => {
            let r = call(
                &h,
                "write_xmp",
                json!({ "ids": ids, "overwrite": overwrite }),
            )?;
            for w in r["written"].as_array().into_iter().flatten() {
                println!("wrote {}", w.as_str().unwrap_or(""));
            }
        }
        Cmd::ReadXmp { ids, apply } => {
            let r = call(&h, "read_xmp", json!({ "ids": ids, "apply": apply }))?;
            for c in r["changes"].as_array().into_iter().flatten() {
                let fields: Vec<&str> = c["fields"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|f| f.as_str())
                    .collect();
                println!(
                    "{} {} ({}): {}",
                    if apply { "changed" } else { "would change" },
                    c["id"],
                    c["name"].as_str().unwrap_or(""),
                    fields.join(", ")
                );
            }
            println!(
                "changes {}, unchanged {}, without sidecar {}",
                r["changes"].as_array().map_or(0, |a| a.len()),
                r["unchanged"],
                r["missing"]
            );
            print_issues(&r["issues"]);
        }
    }
    Ok(())
}
