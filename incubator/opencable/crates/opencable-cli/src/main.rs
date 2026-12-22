use anyhow::{bail, Context};
use clap::{Parser, Subcommand};
use opencable_core::analysis::{analyse, route_all};
use opencable_core::model::Status;
use opencable_core::service::Host;
use opencable_core::{ifc, iso, now_ms, reports, sample, store, xlsx};
use serde_json::{json, Value};
use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::time::Instant;

/// Cable and cable tray planning: cable schedules, routing on a tray network, fill ratios, separation rules, pulling lists, exports and IFC exchange
#[derive(Parser)]
#[command(name = "opencable", version)]
struct Cli {
    /// Folder for application data (list of recent projects)
    #[arg(long, env = "OPENCABLE_DATA", global = true)]
    data: Option<PathBuf>,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Create a new project file (with --sample: the synthetic sample floor)
    New {
        file: PathBuf,
        #[arg(long, default_value = "Untitled")]
        name: String,
        #[arg(long)]
        sample: bool,
        /// Overwrite an existing file (a .bak copy is kept)
        #[arg(long)]
        force: bool,
    },
    /// Show counts, totals and issues of a project
    Info {
        file: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Route all planned cables and list the cables whose route or length changed
    Route {
        file: PathBuf,
        /// Store the new routes in the project file
        #[arg(long)]
        write: bool,
    },
    /// List issues (overfill, separation, no route); exit code 2 if there are errors
    Check { file: PathBuf },
    /// Write an export: csv_cables, csv_pulling, csv_segments, csv_materials, csv_issues, xlsx, html, md, ifc, pdf_cutting, csv_cutting, xlsx_cutting, csv_progress, pdf_labels, csv_labels
    Export {
        file: PathBuf,
        #[arg(long)]
        kind: String,
        #[arg(long)]
        out: PathBuf,
        #[arg(long, default_value = "en")]
        lang: String,
        #[arg(long, default_value = ",")]
        delimiter: String,
        /// Label sheet as JSON, for example {"cols":2,"rows":8,"start":1,"order":"walk"}
        #[arg(long)]
        sheet: Option<String>,
    },
    /// Read tray segments, fittings and equipment from an IFC file; with --commit add them to the project
    ImportIfc {
        file: PathBuf,
        ifc: PathBuf,
        #[arg(long)]
        tolerance: Option<f64>,
        #[arg(long)]
        commit: bool,
    },
    /// Write a synthetic project with a grid network for tests and measurements
    Generate {
        file: PathBuf,
        #[arg(long, default_value_t = 1000)]
        cables: usize,
        #[arg(long, default_value_t = 500)]
        segments: usize,
        #[arg(long, default_value_t = 7)]
        seed: u64,
    },
    /// Measure routing, fill recomputation and exports on a synthetic project
    Bench {
        #[arg(long, default_value_t = 20000)]
        cables: usize,
        #[arg(long, default_value_t = 5000)]
        segments: usize,
        /// Folder for the export files (deleted afterwards unless --keep)
        #[arg(long)]
        dir: PathBuf,
        #[arg(long)]
        keep: bool,
    },
    #[command(hide = true)]
    Ipc {
        cmd: String,
        #[arg(default_value = "{}")]
        args: String,
        #[arg(long)]
        project: Option<PathBuf>,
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
    base.join("org.openecosystem.opencable")
}

fn call(h: &Host, cmd: &str, args: Value) -> anyhow::Result<Value> {
    h.run(cmd, &args)
        .map_err(|e| anyhow::anyhow!("{e} ({})", e.code))
}

fn open(h: &Host, file: &std::path::Path) -> anyhow::Result<()> {
    h.open_path(file)
        .map_err(|e| anyhow::anyhow!("{}: {e}", file.display()))
}

fn ms(t: Instant) -> f64 {
    (t.elapsed().as_secs_f64() * 1000.0 * 10.0).round() / 10.0
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    let data = cli.data.clone().unwrap_or_else(default_data);
    let h = Host::new(data);
    match cli.cmd {
        Cmd::Ipc { cmd, args, project } => {
            let args: Value = serde_json::from_str(&args).context("ipc arguments must be JSON")?;
            if let Some(p) = project {
                open(&h, &p)?;
            }
            let out = match h.dispatch(&cmd, &args) {
                Ok(v) => json!({ "ok": v }),
                Err(e) => json!({ "err": e }),
            };
            println!("{out}");
        }
        Cmd::Serve => {
            let stdin = std::io::stdin();
            let mut out = std::io::stdout().lock();
            for line in stdin.lock().lines() {
                let line = line?;
                if line.trim().is_empty() {
                    continue;
                }
                let req: Value = match serde_json::from_str(&line) {
                    Ok(v) => v,
                    Err(e) => {
                        writeln!(
                            out,
                            "{}",
                            json!({ "id": null, "err": format!("bad request: {e}") })
                        )?;
                        continue;
                    }
                };
                let id = req.get("id").cloned().unwrap_or(Value::Null);
                let cmd = req.get("cmd").and_then(|c| c.as_str()).unwrap_or("");
                let args = req.get("args").cloned().unwrap_or(json!({}));
                let resp = match h.dispatch(cmd, &args) {
                    Ok(v) => json!({ "id": id, "ok": v }),
                    Err(e) => json!({ "id": id, "err": e }),
                };
                writeln!(out, "{resp}")?;
                out.flush()?;
            }
        }
        Cmd::New {
            file,
            name,
            sample,
            force,
        } => {
            if file.exists() && !force {
                bail!(
                    "{} exists; use --force to overwrite (a .bak copy is kept)",
                    file.display()
                );
            }
            call(&h, "new", json!({ "name": name, "sample": sample }))?;
            call(&h, "save", json!({ "path": file }))?;
            println!("created {}", file.display());
        }
        Cmd::Info { file, json } => {
            open(&h, &file)?;
            let s = call(&h, "snapshot", json!({}))?;
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(
                        &json!({ "name": s["project"]["name"], "totals": s["analysis"]["totals"], "issues": s["analysis"]["issues"].as_array().map(|a| a.len()) })
                    )?
                );
            } else {
                let t = &s["analysis"]["totals"];
                println!("{}", s["project"]["name"].as_str().unwrap_or(""));
                println!("cables      {} (routed {}, locked {}, no route {}, invalid {}, unconnected {})", t["cables"], t["routed"], t["locked"], t["no_route"], t["invalid"], t["unconnected"]);
                println!(
                    "segments    {} (over {}, warning {}, separation conflicts {})",
                    t["segments"], t["segments_over"], t["segments_warn"], t["separation"]
                );
                println!(
                    "lengths     cables {} m, trays {} m",
                    t["cable_length_m"], t["tray_length_m"]
                );
                println!(
                    "issues      {}",
                    s["analysis"]["issues"]
                        .as_array()
                        .map(|a| a.len())
                        .unwrap_or(0)
                );
            }
        }
        Cmd::Route { file, write } => {
            let mut p = store::load(&file).map_err(|e| anyhow::anyhow!("{e}"))?;
            let (a, affected) = route_all(&mut p);
            let tags: Vec<&str> = affected
                .iter()
                .filter_map(|id| p.cable(id).map(|c| c.tag.as_str()))
                .collect();
            println!(
                "routed {} of {} cables in {:.1} ms; {} affected",
                a.totals.routed + a.totals.locked,
                a.totals.cables,
                a.ms,
                tags.len()
            );
            for t in &tags {
                println!("  {t}");
            }
            if write {
                store::save(&file, &p).map_err(|e| anyhow::anyhow!("{e}"))?;
                println!("saved {}", file.display());
            }
        }
        Cmd::Check { file } => {
            let p = store::load(&file).map_err(|e| anyhow::anyhow!("{e}"))?;
            let a = analyse(&p);
            let t = reports::issues_table(&p, &a, "en");
            for r in &t.rows {
                let cells: Vec<String> = r
                    .iter()
                    .map(|c| match c {
                        reports::Cell::Text(s) => s.clone(),
                        reports::Cell::Num(v) => v.to_string(),
                    })
                    .collect();
                println!("{}", cells.join("\t"));
            }
            let errors = a.issues.iter().filter(|i| i.severity == "error").count();
            println!("{} issues ({} errors)", a.issues.len(), errors);
            if errors > 0 {
                std::process::exit(2);
            }
        }
        Cmd::Export {
            file,
            kind,
            out,
            lang,
            delimiter,
            sheet,
        } => {
            open(&h, &file)?;
            let mut args = json!({ "kind": kind, "path": std::path::absolute(&out)?, "lang": lang, "delimiter": delimiter });
            if let Some(s) = sheet {
                args["sheet"] = serde_json::from_str(&s).context("--sheet must be JSON")?;
            }
            let r = call(&h, "export", args)?;
            println!(
                "wrote {} ({} bytes)",
                r["path"].as_str().unwrap_or(""),
                r["bytes"]
            );
        }
        Cmd::ImportIfc {
            file,
            ifc: path,
            tolerance,
            commit,
        } => {
            open(&h, &file)?;
            let d = call(&h, "ifc_preview", json!({ "path": path }))?;
            println!(
                "{}: schema {}, unit {} m{}, {} carrier segments, {} fittings, {} equipment, {} cable segments (not imported), {} skipped",
                path.display(),
                d["schema"].as_str().unwrap_or("?"),
                d["unit_m"],
                if d["unit_assumed"] == true { " (assumed)" } else { "" },
                d["segments"].as_array().map(|a| a.len()).unwrap_or(0),
                d["fittings"].as_array().map(|a| a.len()).unwrap_or(0),
                d["equipment"].as_array().map(|a| a.len()).unwrap_or(0),
                d["cable_segments"],
                d["skipped"].as_array().map(|a| a.len()).unwrap_or(0)
            );
            for s in d["skipped"].as_array().into_iter().flatten() {
                println!(
                    "  skipped #{} {}: {}",
                    s["entity"],
                    s["ifc_type"].as_str().unwrap_or(""),
                    s["reason"].as_str().unwrap_or("")
                );
            }
            if commit {
                let r = call(
                    &h,
                    "ifc_import",
                    json!({ "path": path, "tolerance": tolerance }),
                )?;
                call(&h, "save", json!({}))?;
                println!("imported: {}", r["result"]);
            } else {
                println!("preview only; add --commit to import");
            }
        }
        Cmd::Generate {
            file,
            cables,
            segments,
            seed,
        } => {
            let mut p = sample::synthetic(cables, segments, seed);
            route_all(&mut p);
            store::save(&file, &p).map_err(|e| anyhow::anyhow!("{e}"))?;
            println!(
                "wrote {} ({} cables, {} segments, {} nodes)",
                file.display(),
                p.cables.len(),
                p.segments.len(),
                p.nodes.len()
            );
        }
        Cmd::Bench {
            cables,
            segments,
            dir,
            keep,
        } => {
            std::fs::create_dir_all(&dir)?;
            let t = Instant::now();
            let mut p = sample::synthetic(cables, segments, 7);
            let gen = ms(t);
            let t = Instant::now();
            let (a, _) = route_all(&mut p);
            let route = ms(t);
            let t = Instant::now();
            let a2 = analyse(&p);
            let reroute = ms(t);
            let mut locked = p.clone();
            for c in locked.cables.iter_mut() {
                c.status = Status::Pulled;
            }
            let t = Instant::now();
            let a3 = analyse(&locked);
            let fill = ms(t);
            let mut changed = p.clone();
            let mid = changed.segments.len() / 2;
            changed.segments.remove(mid);
            let t = Instant::now();
            let (_, affected) = route_all(&mut changed);
            let change = ms(t);
            let t = Instant::now();
            let tables = reports::all_tables(&p, &a, "en");
            let tables_ms = ms(t);
            let t = Instant::now();
            let csv = reports::csv(&tables[0], ',');
            std::fs::write(dir.join("cables.csv"), &csv)?;
            let csv_ms = ms(t);
            let t = Instant::now();
            let x = xlsx::write(&tables).map_err(|e| anyhow::anyhow!("{e}"))?;
            std::fs::write(dir.join("project.xlsx"), &x)?;
            let xlsx_ms = ms(t);
            let t = Instant::now();
            let back = xlsx::read(&x).map_err(|e| anyhow::anyhow!("{e}"))?;
            let read_ms = ms(t);
            let t = Instant::now();
            let i = ifc::export(&p, &a, "bench.ifc", &iso(now_ms())[..19]);
            std::fs::write(dir.join("bench.ifc"), &i)?;
            let ifc_ms = ms(t);
            let t = Instant::now();
            let parsed = ifc::read(&i).map_err(|e| anyhow::anyhow!("{e}"))?;
            let ifc_read = ms(t);
            let t = Instant::now();
            store::save(&dir.join("bench.ocable.json"), &p).map_err(|e| anyhow::anyhow!("{e}"))?;
            let save_ms = ms(t);
            let t = Instant::now();
            let _ =
                store::load(&dir.join("bench.ocable.json")).map_err(|e| anyhow::anyhow!("{e}"))?;
            let load_ms = ms(t);
            let size = |n: &str| std::fs::metadata(dir.join(n)).map(|m| m.len()).unwrap_or(0);
            let out = json!({
                "cables": p.cables.len(), "segments": p.segments.len(), "nodes": p.nodes.len(), "equipment": p.equipment.len(),
                "routed": a.totals.routed, "no_route": a.totals.no_route, "over_capacity": a.totals.over_capacity,
                "segments_over": a.totals.segments_over, "issues": a.issues.len(),
                "ms": {
                    "generate": gen, "route_all_first": route, "route_all_again": reroute, "fill_from_stored_routes": fill,
                    "remove_one_segment_and_reroute": change, "tables": tables_ms, "csv_cables": csv_ms, "xlsx_write": xlsx_ms,
                    "xlsx_read_back": read_ms, "ifc_export": ifc_ms, "ifc_read_back": ifc_read, "project_save": save_ms, "project_load": load_ms
                },
                "affected_by_segment_removal": affected.len(),
                "check": { "reroute_equal": a2.totals.routed == a.totals.routed, "fill_locked": a3.totals.locked, "xlsx_rows": back.iter().map(|s| s.1.len()).sum::<usize>(), "ifc_cable_segments": parsed.cable_segments, "ifc_carrier_segments": parsed.segments.len() },
                "bytes": { "csv": size("cables.csv"), "xlsx": size("project.xlsx"), "ifc": size("bench.ifc"), "project": size("bench.ocable.json") }
            });
            println!("{}", serde_json::to_string_pretty(&out)?);
            if !keep {
                for f in [
                    "cables.csv",
                    "project.xlsx",
                    "bench.ifc",
                    "bench.ocable.json",
                ] {
                    let _ = std::fs::remove_file(dir.join(f));
                }
            }
        }
    }
    Ok(())
}
