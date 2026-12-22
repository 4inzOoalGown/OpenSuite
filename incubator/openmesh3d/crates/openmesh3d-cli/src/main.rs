use anyhow::{bail, Context};
use base64::Engine;
use clap::{Parser, Subcommand};
use openmesh3d_core::service::Host;
use serde_json::{json, Value};
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::time::Instant;

/// Mesh inspection, repair and conversion for STL, OBJ, PLY and 3MF
#[derive(Parser)]
#[command(name = "openmesh3d", version)]
struct Cli {
    /// Folder that holds settings.json
    #[arg(long, env = "OPENMESH3D_DATA", global = true)]
    data: Option<PathBuf>,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Print version, formats and limits
    Info,
    /// Inspect a mesh file (counts, volume, holes, non-manifold edges, self-intersections, wall thickness)
    Analyze {
        file: PathBuf,
        #[arg(long)]
        json: bool,
        /// Skip the self-intersection test
        #[arg(long)]
        fast: bool,
    },
    /// Repair a mesh and write the result; operations run in the given order (default: auto)
    Repair {
        input: PathBuf,
        output: PathBuf,
        /// weld, remove_degenerate, remove_duplicates, unify_winding, orient_outward, fill_holes, remove_small_shells, make_manifold, auto
        #[arg(long = "op")]
        ops: Vec<String>,
    },
    /// Convert between STL, OBJ, PLY and 3MF (format from the extension)
    Convert {
        input: PathBuf,
        output: PathBuf,
        #[arg(long)]
        ascii: bool,
    },
    /// Reduce the triangle count with quadric error metrics
    Simplify {
        input: PathBuf,
        output: PathBuf,
        #[arg(long)]
        faces: Option<usize>,
        #[arg(long)]
        ratio: Option<f64>,
        #[arg(long)]
        max_error: Option<f64>,
    },
    /// Printability check with the saved thresholds
    Check {
        file: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Measure load, analysis, repair, split and arrange time on a synthetic torus
    Bench {
        #[arg(long, default_value_t = 1_000_000)]
        triangles: usize,
        /// Folder for the temporary STL file (deleted afterwards)
        #[arg(long)]
        dir: Option<PathBuf>,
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
    base.join("org.openecosystem.openmesh3d")
}

fn call(h: &Host, cmd: &str, args: Value) -> anyhow::Result<Value> {
    h.dispatch(cmd, &args, &|_, _| {})
        .map_err(|e| anyhow::anyhow!("{} ({})", e.message, e.code))
}

fn open(h: &Host, p: &Path) -> anyhow::Result<Vec<u32>> {
    let r = call(h, "open", json!({ "path": p }))?;
    let ids: Vec<u32> = r["objects"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["id"].as_u64().unwrap() as u32)
        .collect();
    for o in r["objects"].as_array().unwrap() {
        for w in o["warnings"].as_array().into_iter().flatten() {
            eprintln!(
                "warning: {} ({})",
                w["code"].as_str().unwrap_or(""),
                w["count"]
            );
        }
    }
    if ids.is_empty() {
        bail!("no mesh in {}", p.display());
    }
    Ok(ids)
}

fn ipc_value(h: &Host, cmd: &str, args: &Value) -> Value {
    if cmd == "mesh_buffer" || cmd == "overlay" {
        return match h.binary(cmd, args) {
            Ok(b) => {
                json!({ "ok": { "b64": base64::engine::general_purpose::STANDARD.encode(b) } })
            }
            Err(e) => json!({ "err": e.to_json() }),
        };
    }
    match h.dispatch(cmd, args, &|_, _| {}) {
        Ok(v) => json!({ "ok": v }),
        Err(e) => json!({ "err": e.to_json() }),
    }
}

fn print_report(r: &Value, unit: &str) {
    let b = &r["bbox"];
    println!("vertices       {}", r["vertices"]);
    println!("triangles      {}", r["faces"]);
    println!("shells         {}", r["shells"]);
    if !b.is_null() {
        println!(
            "size           {:.4} x {:.4} x {:.4} {unit}",
            b["size"][0].as_f64().unwrap_or(0.0),
            b["size"][1].as_f64().unwrap_or(0.0),
            b["size"][2].as_f64().unwrap_or(0.0)
        );
    }
    println!("area           {:.6}", r["area"].as_f64().unwrap_or(0.0));
    let rel = if r["volume_reliable"].as_bool() == Some(true) {
        ""
    } else {
        " (not reliable: mesh is not closed or not consistently oriented)"
    };
    println!(
        "volume         {:.6}{rel}",
        r["volume"].as_f64().unwrap_or(0.0)
    );
    println!("closed         {}", r["closed"]);
    println!(
        "holes          {} ({} boundary edges)",
        r["holes"], r["boundary_edges"]
    );
    println!(
        "non-manifold   {} edges, {} vertices",
        r["nonmanifold_edges"], r["nonmanifold_vertices"]
    );
    println!(
        "winding        {} inconsistent edges, {} inward shells",
        r["inconsistent_edges"], r["inward_shells"]
    );
    println!(
        "degenerate     {} triangles, {} duplicates",
        r["degenerate_faces"], r["duplicate_faces"]
    );
    match r["self_intersections"].as_object() {
        Some(s) => println!("intersections  {} triangle pairs", s["pairs"]),
        None => println!("intersections  not checked"),
    }
    if let Some(t) = r["thin_wall"].as_object() {
        match t["min"].as_f64() {
            Some(m) => println!(
                "thinnest wall  {m:.4} {unit} (estimate from {} rays)",
                t["hits"]
            ),
            None => println!("thinnest wall  unavailable"),
        }
    }
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    let data = cli.data.clone().unwrap_or_else(default_data);
    let h = Host::new(data);
    match cli.cmd {
        Cmd::Ipc { cmd, args } => {
            let a: Value = serde_json::from_str(&args).context("arguments must be JSON")?;
            println!("{}", ipc_value(&h, &cmd, &a));
        }
        Cmd::IpcServe => {
            let stdin = std::io::stdin();
            let mut out = std::io::stdout().lock();
            for line in stdin.lock().lines() {
                let line = line?;
                if line.trim().is_empty() {
                    continue;
                }
                let v: Value = serde_json::from_str(&line).unwrap_or(Value::Null);
                let r = ipc_value(&h, v["cmd"].as_str().unwrap_or(""), &v["args"]);
                writeln!(out, "{r}")?;
                out.flush()?;
            }
        }
        Cmd::Info => println!(
            "{}",
            serde_json::to_string_pretty(&call(&h, "info", json!({}))?)?
        ),
        Cmd::Analyze {
            file,
            json: as_json,
            fast,
        } => {
            let ids = open(&h, &file)?;
            for id in ids {
                let r = call(
                    &h,
                    "analyze",
                    json!({ "id": id, "options": { "self_intersections": !fast } }),
                )?;
                if as_json {
                    println!("{}", serde_json::to_string_pretty(&r["report"])?);
                } else {
                    print_report(&r["report"], r["unit"].as_str().unwrap_or(""));
                }
            }
        }
        Cmd::Repair { input, output, ops } => {
            let ids = open(&h, &input)?;
            let ops = if ops.is_empty() {
                vec!["auto".to_string()]
            } else {
                ops
            };
            for id in &ids {
                for op in &ops {
                    let r = call(&h, "repair", json!({ "id": id, "op": op }))?;
                    let c = &r["change"];
                    println!(
                        "{op}: merged {} vertices, removed {} / added {} triangles, flipped {}, split {} vertices, filled {} holes, {} holes not filled",
                        c["merged_vertices"], c["removed_faces"], c["added_faces"], c["flipped_faces"], c["split_vertices"], c["holes_filled"], c["unfilled"].as_array().map(|x| x.len()).unwrap_or(0)
                    );
                }
            }
            let r = call(&h, "export", json!({ "ids": ids, "path": output }))?;
            println!(
                "wrote {} ({} bytes)",
                r["path"].as_str().unwrap_or(""),
                r["bytes"]
            );
        }
        Cmd::Convert {
            input,
            output,
            ascii,
        } => {
            let ids = open(&h, &input)?;
            let r = call(
                &h,
                "export",
                json!({ "ids": ids, "path": output, "ascii": ascii }),
            )?;
            println!(
                "wrote {} ({} bytes)",
                r["path"].as_str().unwrap_or(""),
                r["bytes"]
            );
        }
        Cmd::Simplify {
            input,
            output,
            faces,
            ratio,
            max_error,
        } => {
            let ids = open(&h, &input)?;
            for id in &ids {
                let r = call(
                    &h,
                    "simplify",
                    json!({ "id": id, "target_faces": faces, "ratio": ratio, "max_error": max_error }),
                )?;
                println!(
                    "{} -> {} triangles, largest error {:.6}",
                    r["change"]["faces_before"],
                    r["change"]["faces_after"],
                    r["max_error"].as_f64().unwrap_or(0.0)
                );
            }
            let r = call(&h, "export", json!({ "ids": ids, "path": output }))?;
            println!(
                "wrote {} ({} bytes)",
                r["path"].as_str().unwrap_or(""),
                r["bytes"]
            );
        }
        Cmd::Check {
            file,
            json: as_json,
        } => {
            let ids = open(&h, &file)?;
            for id in ids {
                let r = call(&h, "printability", json!({ "id": id }))?;
                if as_json {
                    println!("{}", serde_json::to_string_pretty(&r)?);
                    continue;
                }
                for i in r["report"]["items"].as_array().into_iter().flatten() {
                    println!(
                        "{:<20} {:<12} value {} limit {}{}",
                        i["check"].as_str().unwrap_or(""),
                        i["status"].as_str().unwrap_or(""),
                        i["value"],
                        i["limit"],
                        if i["heuristic"] == true {
                            "  (heuristic)"
                        } else {
                            ""
                        }
                    );
                }
                println!("verdict: {}", r["report"]["verdict"].as_str().unwrap_or(""));
            }
        }
        Cmd::Bench { triangles, dir } => bench(&h, triangles, dir)?,
    }
    Ok(())
}

fn bench(h: &Host, triangles: usize, dir: Option<PathBuf>) -> anyhow::Result<()> {
    let tmp = match dir {
        Some(d) => tempfile_in(&d)?,
        None => tempfile_in(&std::env::temp_dir())?,
    };
    let n = ((triangles as f64 / 4.0).sqrt()).round().max(3.0) as u32;
    let m = n * 2;
    let t0 = Instant::now();
    let mesh = openmesh3d_core::prim::torus(40.0, 15.0, m, n);
    let gen_ms = t0.elapsed().as_secs_f64() * 1e3;
    let bytes = openmesh3d_core::io::stl::write_binary(&mesh);
    let file = tmp.join("bench-torus.stl");
    std::fs::write(&file, &bytes)?;
    drop(mesh);
    let t = Instant::now();
    let r = call(h, "open", json!({ "path": file }))?;
    let load_ms = t.elapsed().as_secs_f64() * 1e3;
    let id = r["objects"][0]["id"].clone();
    let t = Instant::now();
    let a = call(h, "analyze", json!({ "id": id }))?;
    let analyze_ms = t.elapsed().as_secs_f64() * 1e3;
    let t = Instant::now();
    let rp = call(h, "repair", json!({ "id": id, "op": "auto" }))?;
    let repair_ms = t.elapsed().as_secs_f64() * 1e3;
    let t = Instant::now();
    let buf = h
        .binary("mesh_buffer", &json!({ "id": id }))
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    let buffer_ms = t.elapsed().as_secs_f64() * 1e3;
    std::fs::remove_file(&file)?;
    std::fs::remove_dir(&tmp)?;
    let mut prepare = serde_json::Map::new();
    let plane = json!({ "id": id, "origin": [0, 0, 1], "normal": [0.1, 0.2, 1] });
    let mut pinned = plane.clone();
    pinned["pins"] = json!({});
    let fit = json!({ "id": id, "fit": true, "build_mm": [80, 80, 80], "pins": {} });
    for (name, args) in [
        ("split", plane),
        ("split_pins", pinned),
        ("split_fit_pins", fit),
    ] {
        let t = Instant::now();
        let r = call(h, "split", args)?;
        let ms = t.elapsed().as_secs_f64() * 1e3;
        let (v, p) = (
            r["volume"].as_f64().unwrap_or(0.0),
            r["parts_volume"].as_f64().unwrap_or(0.0),
        );
        prepare.insert(
            name.into(),
            json!({ "ms": ms, "parts": r["created"].as_array().map(|x| x.len()), "volume_deviation": (p - v).abs() / v, "pins": r["pins"] }),
        );
        call(h, "undo", json!({ "id": r["created"][0] }))?;
    }
    for (name, cmd, args) in [
        (
            "arrange_4_copies",
            "arrange",
            json!({ "items": [{ "id": id, "copies": 4 }], "build_mm": [250, 250, 200] }),
        ),
        ("material", "material", json!({ "ids": [id] })),
    ] {
        let t = Instant::now();
        call(h, cmd, args)?;
        prepare.insert(name.into(), json!(t.elapsed().as_secs_f64() * 1e3));
    }
    let rep = &a["report"];
    println!(
        "{}",
        serde_json::to_string_pretty(&json!({
            "triangles": rep["faces"], "vertices": rep["vertices"], "stl_bytes": bytes.len(), "generate_ms": gen_ms,
            "load_ms": load_ms, "analyze_ms": analyze_ms, "analyze_stages_ms": rep["ms"], "repair_auto_ms": repair_ms, "mesh_buffer_ms": buffer_ms, "mesh_buffer_bytes": buf.len(),
            "closed": rep["closed"], "self_intersection_pairs": rep["self_intersections"]["pairs"], "thin_wall_min": rep["thin_wall"]["min"],
            "prepare": prepare, "repair_change": rp["change"], "threads": std::thread::available_parallelism().map(|x| x.get()).unwrap_or(1),
        }))?
    );
    Ok(())
}

fn tempfile_in(d: &Path) -> anyhow::Result<PathBuf> {
    for i in 0..100u32 {
        let p = d.join(format!("openmesh3d-bench-{}-{i}", std::process::id()));
        if std::fs::create_dir(&p).is_ok() {
            return Ok(p);
        }
    }
    bail!("could not create a temporary folder in {}", d.display())
}
