use anyhow::{anyhow, bail, Context};
use clap::{Parser, Subcommand};
use openbim_core::service::{Host, CIRCLE_SEGMENTS};
use openbim_core::{clash, compare, ifc, quantities, synth};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::Instant;

/// BIM coordination: IFC2x3/IFC4 inspection, federation, clash detection, revision comparison, BCF issues and reports
#[derive(Parser)]
#[command(name = "openbim", version)]
struct Cli {
    /// Folder that holds project.json, issues.json and snapshots
    #[arg(long, env = "OPENBIM_DATA", global = true)]
    data: Option<PathBuf>,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Parse one IFC file and print schema, units, coordinate system, element counts and geometry coverage
    Inspect {
        file: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// List the models of the coordination project
    Models,
    /// Add an IFC file to the coordination project
    Add {
        file: PathBuf,
        /// architectural, structural, mep_hvac, electrical, plumbing or other
        #[arg(long)]
        discipline: Option<String>,
    },
    /// Remove a model from the project (the IFC file is not touched)
    Remove { id: String },
    /// Align a model to a reference model by their IfcMapConversion
    Align { id: String, reference: String },
    /// Define (or update) and run a clash test
    Clash {
        #[arg(long, default_value = "Clash test")]
        name: String,
        /// Model ids of set A (empty = all models)
        #[arg(long = "a", value_delimiter = ',')]
        a: Vec<String>,
        #[arg(long = "b", value_delimiter = ',')]
        b: Vec<String>,
        /// IFC categories of set A, e.g. IFCDUCTSEGMENT,IFCPIPESEGMENT (empty = all)
        #[arg(long = "a-cat", value_delimiter = ',')]
        a_cat: Vec<String>,
        #[arg(long = "b-cat", value_delimiter = ',')]
        b_cat: Vec<String>,
        /// Hard clashes with a penetration up to this many metres are ignored
        #[arg(long, default_value_t = 0.001)]
        tolerance: f64,
        /// Report elements closer than this many metres (0 = hard clashes only)
        #[arg(long, default_value_t = 0.0)]
        clearance: f64,
        #[arg(long)]
        json: bool,
    },
    /// Compare two revisions of an IFC file by GlobalId
    Compare {
        old: PathBuf,
        new: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Export the issues as BCF 2.1 or 3.0
    BcfExport {
        path: PathBuf,
        #[arg(long, default_value = "2.1")]
        version: String,
    },
    /// Import a BCF 2.1 or 3.0 file into the issue list
    BcfImport { path: PathBuf },
    /// Write the coordination report (HTML, Markdown and JSON) into a folder
    Report {
        dir: PathBuf,
        #[arg(long, default_value = "en")]
        lang: String,
    },
    /// Write a copy of a model with its federation transform applied to the root placements
    ExportCopy { id: String, path: PathBuf },
    /// Write synthetic structure and MEP models (IFC4) for tests and benchmarks
    Generate {
        #[arg(long, default_value_t = 2)]
        storeys: usize,
        #[arg(long, default_value_t = 4)]
        nx: usize,
        #[arg(long, default_value_t = 4)]
        ny: usize,
        #[arg(long)]
        out: PathBuf,
    },
    /// Generate synthetic models in a temporary folder and measure parse, mesh and clash times
    Bench {
        #[arg(long, default_value_t = 10)]
        storeys: usize,
        #[arg(long, default_value_t = 29)]
        nx: usize,
        #[arg(long, default_value_t = 29)]
        ny: usize,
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
    base.join("org.openecosystem.openbim")
}

fn call(h: &Host, cmd: &str, args: Value) -> anyhow::Result<Value> {
    h.dispatch(cmd, &args).map_err(|e| {
        let v: Value = serde_json::from_str(&e).unwrap_or(json!({ "message": e }));
        anyhow!("{}", v["message"].as_str().unwrap_or(&e))
    })
}

fn load(file: &Path) -> anyhow::Result<(ifc::Model, f64, f64)> {
    let bytes = std::fs::read(file).with_context(|| format!("reading {}", file.display()))?;
    let t0 = Instant::now();
    let f = openbim_core::step::parse(&bytes).map_err(|e| anyhow!("{}: {e}", file.display()))?;
    let parse = t0.elapsed().as_secs_f64() * 1000.0;
    let t1 = Instant::now();
    let m = ifc::build(f, CIRCLE_SEGMENTS);
    Ok((m, parse, t1.elapsed().as_secs_f64() * 1000.0))
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    let data = cli.data.clone().unwrap_or_else(default_data);
    let host = Host::new(data);
    match cli.cmd {
        Cmd::Ipc { cmd, args } => {
            let args = if args == "-" {
                let mut b = String::new();
                std::io::Read::read_to_string(&mut std::io::stdin(), &mut b)?;
                b
            } else {
                args
            };
            let a: Value = serde_json::from_str(&args).context("ipc args must be JSON")?;
            let out = match host.dispatch(&cmd, &a) {
                Ok(v) => json!({ "ok": v }),
                Err(e) => json!({ "err": e }),
            };
            println!("{out}");
        }
        Cmd::Inspect { file, json } => {
            let (m, parse, mesh) = load(&file)?;
            let mut kinds = std::collections::BTreeMap::<String, usize>::new();
            let mut unsup = std::collections::BTreeMap::<String, usize>::new();
            let mut cats = std::collections::BTreeMap::<String, usize>::new();
            for e in &m.elements {
                *kinds.entry(e.geom.kind.clone()).or_default() += 1;
                *cats.entry(e.category.clone()).or_default() += 1;
                for u in &e.geom.unsupported {
                    *unsup.entry(u.clone()).or_default() += 1;
                }
            }
            let tris: usize = m.meshes.iter().map(|t| t.tri_count()).sum();
            let out = json!({
                "file": file.display().to_string(), "schema": m.schema, "unit": m.unit, "entities": m.file.entities.len(),
                "elements": m.elements.len(), "storeys": m.spatial.iter().filter(|s| s.ty == "IFCBUILDINGSTOREY").count(),
                "triangles": tris, "geometry": kinds, "unsupported": unsup, "categories": cats, "crs": m.crs,
                "parse_ms": parse, "mesh_ms": mesh, "warnings": m.warnings,
            });
            if json {
                println!("{}", serde_json::to_string_pretty(&out)?);
            } else {
                println!(
                    "{} ({}), unit {} ({} m)",
                    file.display(),
                    m.schema,
                    m.unit.name,
                    m.unit.scale
                );
                println!(
                    "entities {}, elements {}, triangles {}",
                    m.file.entities.len(),
                    m.elements.len(),
                    tris
                );
                println!(
                    "geometry: {}",
                    kinds
                        .iter()
                        .map(|(k, v)| format!("{k} {v}"))
                        .collect::<Vec<_>>()
                        .join(", ")
                );
                if !unsup.is_empty() {
                    println!(
                        "unsupported: {}",
                        unsup
                            .iter()
                            .map(|(k, v)| format!("{k} ({v})"))
                            .collect::<Vec<_>>()
                            .join(", ")
                    );
                }
                match (&m.crs.projected_crs, &m.crs.map_conversion) {
                    (c, Some(mc)) => println!(
                        "map conversion: E {} N {} H {} rotation {:.4} deg, CRS {}",
                        mc.eastings,
                        mc.northings,
                        mc.orthogonal_height,
                        mc.rotation_deg,
                        c.as_ref().map(|c| c.name.as_str()).unwrap_or("-")
                    ),
                    _ => println!("map conversion: none"),
                }
                for (k, v) in &cats {
                    println!("  {k:<28} {v}");
                }
                for w in &m.warnings {
                    println!("warning: {w}");
                }
                println!("parse {parse:.1} ms, model+mesh {mesh:.1} ms");
            }
        }
        Cmd::Models => {
            let p = call(&host, "project", json!({}))?;
            for m in p["models"].as_array().cloned().unwrap_or_default() {
                let e = &m["entry"];
                println!(
                    "{}\t{}\t{}\t{}\t{}",
                    e["id"].as_str().unwrap_or(""),
                    e["discipline"].as_str().unwrap_or(""),
                    m["state"]["elements"],
                    e["name"].as_str().unwrap_or(""),
                    e["path"].as_str().unwrap_or("")
                );
            }
        }
        Cmd::Add { file, discipline } => {
            let r = call(
                &host,
                "add_model",
                json!({ "path": file.display().to_string(), "discipline": discipline }),
            )?;
            println!(
                "{}\t{}\t{} elements",
                r["entry"]["id"].as_str().unwrap_or(""),
                r["entry"]["discipline"].as_str().unwrap_or(""),
                r["summary"]["elements"]
                    .as_array()
                    .map(|a| a.len())
                    .unwrap_or(0)
            );
        }
        Cmd::Remove { id } => {
            call(&host, "remove_model", json!({ "id": id }))?;
        }
        Cmd::Align { id, reference } => {
            let r = call(
                &host,
                "align_georef",
                json!({ "id": id, "reference": reference }),
            )?;
            println!("{}", serde_json::to_string_pretty(&r)?);
        }
        Cmd::Clash {
            name,
            a,
            b,
            a_cat,
            b_cat,
            tolerance,
            clearance,
            json,
        } => {
            let p = call(&host, "project", json!({}))?;
            let id = p["clash_tests"]
                .as_array()
                .and_then(|l| l.iter().find(|t| t["name"] == name.as_str()))
                .and_then(|t| t["id"].as_str())
                .unwrap_or("")
                .to_string();
            let up = |v: Vec<String>| {
                v.into_iter()
                    .map(|c| c.to_ascii_uppercase())
                    .collect::<Vec<_>>()
            };
            let test = json!({ "id": id, "name": name, "a": { "models": a, "categories": up(a_cat) }, "b": { "models": b, "categories": up(b_cat) }, "tolerance": tolerance, "clearance": clearance });
            let saved = call(&host, "save_clash_test", json!({ "test": test }))?;
            let r = call(&host, "run_clash", json!({ "id": saved["id"] }))?;
            if json {
                println!("{}", serde_json::to_string_pretty(&r["last"])?);
            } else {
                let last = &r["last"];
                let rows = last["clashes"].as_array().cloned().unwrap_or_default();
                println!(
                    "{} clashes ({} candidates, {} suppressed in openings) in {:.1} ms",
                    rows.len(),
                    last["stats"]["candidates"],
                    last["suppressed_openings"],
                    last["ms"].as_f64().unwrap_or(0.0)
                );
                for c in rows.iter().take(200) {
                    println!(
                        "{}\t{}\t{}\t{:.3}\t{}\t{} {}\t{} {}",
                        c["id"].as_str().unwrap_or(""),
                        c["status"].as_str().unwrap_or(""),
                        c["kind"].as_str().unwrap_or(""),
                        c["value"].as_f64().unwrap_or(0.0),
                        c["storey"].as_str().unwrap_or(""),
                        c["a"]["category"].as_str().unwrap_or(""),
                        c["a"]["name"].as_str().unwrap_or(""),
                        c["b"]["category"].as_str().unwrap_or(""),
                        c["b"]["name"].as_str().unwrap_or("")
                    );
                }
            }
        }
        Cmd::Compare { old, new, json } => {
            let (a, _, _) = load(&old)?;
            let (b, _, _) = load(&new)?;
            let d = compare::diff(&a, &b);
            if json {
                println!("{}", serde_json::to_string_pretty(&d)?);
            } else {
                println!(
                    "added {}, removed {}, changed {}, unchanged {}",
                    d.added.len(),
                    d.removed.len(),
                    d.changed.len(),
                    d.unchanged
                );
                for x in &d.added {
                    println!("+ {} {} {}", x.guid, x.category, x.name);
                }
                for x in &d.removed {
                    println!("- {} {} {}", x.guid, x.category, x.name);
                }
                for x in &d.changed {
                    println!(
                        "~ {} {} {}{}",
                        x.guid,
                        x.category,
                        x.name,
                        if x.geometry { " [geometry]" } else { "" }
                    );
                    for c in &x.changes {
                        println!("    {}: '{}' -> '{}'", c.field, c.old, c.new);
                    }
                }
            }
        }
        Cmd::BcfExport { path, version } => {
            let r = call(
                &host,
                "bcf_export",
                json!({ "path": path.display().to_string(), "version": version }),
            )?;
            println!(
                "{} topics written to {}",
                r["topics"],
                r["path"].as_str().unwrap_or("")
            );
        }
        Cmd::BcfImport { path } => {
            let r = call(
                &host,
                "bcf_import",
                json!({ "path": path.display().to_string() }),
            )?;
            println!("{}", serde_json::to_string_pretty(&r)?);
        }
        Cmd::Report { dir, lang } => {
            let r = call(
                &host,
                "report",
                json!({ "dir": dir.display().to_string(), "lang": lang }),
            )?;
            for f in r["files"].as_array().cloned().unwrap_or_default() {
                println!("{}", f.as_str().unwrap_or(""));
            }
        }
        Cmd::ExportCopy { id, path } => {
            let r = call(
                &host,
                "export_copy",
                json!({ "id": id, "path": path.display().to_string() }),
            )?;
            println!(
                "{} root placements moved, written to {}",
                r["placements"],
                r["path"].as_str().unwrap_or("")
            );
        }
        Cmd::Generate {
            storeys,
            nx,
            ny,
            out,
        } => {
            std::fs::create_dir_all(&out)?;
            let spec = synth::Spec { storeys, nx, ny };
            for (mep, name) in [
                (false, "synthetic-structure.ifc"),
                (true, "synthetic-mep.ifc"),
            ] {
                let p = out.join(name);
                std::fs::write(&p, synth::generate(&spec, mep, if mep { 2 } else { 1 }))?;
                println!("{}", p.display());
            }
        }
        Cmd::Bench { storeys, nx, ny } => {
            if storeys * nx * ny == 0 {
                bail!("storeys, nx and ny must be greater than 0");
            }
            let spec = synth::Spec { storeys, nx, ny };
            let dir = std::env::temp_dir().join(format!("openbim-bench-{}", std::process::id()));
            std::fs::create_dir_all(&dir)?;
            let t0 = Instant::now();
            let sp = dir.join("synthetic-structure.ifc");
            let mp = dir.join("synthetic-mep.ifc");
            std::fs::write(&sp, synth::generate(&spec, false, 1))?;
            std::fs::write(&mp, synth::generate(&spec, true, 2))?;
            let gen_ms = t0.elapsed().as_secs_f64() * 1000.0;
            let size = std::fs::metadata(&sp)?.len() + std::fs::metadata(&mp)?.len();
            let (s, sparse, smesh) = load(&sp)?;
            let (m, mparse, mmesh) = load(&mp)?;
            let tris: usize = s
                .meshes
                .iter()
                .chain(m.meshes.iter())
                .map(|t| t.tri_count())
                .sum();
            let id = openbim_core::geom::Mat4::IDENTITY;
            let mut items = Vec::new();
            for (mi, model) in [&m, &s].iter().enumerate() {
                for (i, t) in model.meshes.iter().enumerate() {
                    items.push(clash::Item {
                        key: (mi, i as u32),
                        mesh: t,
                        m: id,
                        aabb: clash::world_aabb(t, &id),
                        in_a: mi == 0,
                        in_b: mi == 1,
                    });
                }
            }
            let t1 = Instant::now();
            let (hits, st) = clash::run(
                &items,
                &clash::Settings {
                    tolerance: 0.001,
                    clearance: 0.0,
                },
                &|_, _| false,
                &|_| {},
            );
            let clash_ms = t1.elapsed().as_secs_f64() * 1000.0;
            let t2 = Instant::now();
            let values = quantities::measure(&s);
            let measure_ms = t2.elapsed().as_secs_f64() * 1000.0;
            let groups = quantities::group(
                &[quantities::Source {
                    id: "s",
                    name: "structure",
                    discipline: "structural",
                    model: &s,
                    values: &values,
                }],
                &[quantities::Key::Storey, quantities::Key::Category],
            );
            let same = compare::diff(&s, &s);
            let expected =
                storeys * (nx - 1) * ny.div_ceil(5) + storeys * nx.div_ceil(7) * (ny - 1);
            let out = json!({
                "elements": s.elements.len() + m.elements.len(),
                "entities": s.file.entities.len() + m.file.entities.len(),
                "file_bytes": size,
                "triangles": tris,
                "generate_ms": gen_ms,
                "parse_ms": sparse + mparse,
                "model_and_mesh_ms": smesh + mmesh,
                "clash_ms": clash_ms,
                "clash_broad_ms": st.broad_ms,
                "clash_narrow_ms": st.narrow_ms,
                "clash_candidates": st.candidates,
                "clash_triangle_tests": st.narrow_tests,
                "clashes": hits.len(),
                "quantities_elements": groups.total.count,
                "quantities_measure_ms": measure_ms,
                "quantities_group_ms": groups.ms,
                "compare_elements": same.unchanged,
                "compare_ms": same.ms,
                "clashes_expected_by_construction": expected,
                "build": if cfg!(debug_assertions) { "debug" } else { "release" },
            });
            std::fs::remove_file(&sp)?;
            std::fs::remove_file(&mp)?;
            std::fs::remove_dir(&dir)?;
            println!("{}", serde_json::to_string_pretty(&out)?);
        }
    }
    Ok(())
}
