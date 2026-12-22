use anyhow::{bail, Context};
use clap::{Parser, Subcommand, ValueEnum};
use openschema_core::analysis::analyze;
use openschema_core::model::{Project, Scheme};
use openschema_core::numbering::{self, Mode};
use openschema_core::{bench, csv, dxf, pdf, render, reports, sample, service, store};
use serde_json::{json, Value};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Instant;

/// Electrical schematics with a connectivity model: checks, wire numbering, reports, PDF and DXF export
#[derive(Parser)]
#[command(name = "openschema", version)]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Clone, Copy, ValueEnum)]
enum SchemeArg {
    Potential,
    PageColumn,
    Wire,
}

#[derive(Subcommand)]
enum Cmd {
    /// Create an empty project file with one circuit page
    New {
        file: PathBuf,
        #[arg(long, default_value = "")]
        name: String,
    },
    /// Write the motor starter sample project
    Sample { file: PathBuf },
    /// Write a synthetic project for performance measurements
    Generate {
        file: PathBuf,
        #[arg(long, default_value_t = 200)]
        pages: usize,
        #[arg(long, default_value_t = 100)]
        wires_per_page: usize,
    },
    /// Show counts of pages, symbols, wires, devices, potentials and check results
    Info { file: PathBuf },
    /// Run the connection consistency checks; exit code 1 when errors are found
    Check {
        file: PathBuf,
        #[arg(long)]
        json: bool,
        /// Also fail on warnings
        #[arg(long)]
        strict: bool,
    },
    /// Number the wires and write the project back (a .bak copy of the previous file is kept)
    Number {
        file: PathBuf,
        /// Keep numbers that are already set and only number new wires
        #[arg(long)]
        new_only: bool,
        #[arg(long, value_enum)]
        scheme: Option<SchemeArg>,
        #[arg(long)]
        prefix: Option<String>,
        #[arg(long)]
        start: Option<u32>,
        /// Show what would change without writing
        #[arg(long)]
        dry_run: bool,
    },
    /// List the potentials (nets) derived from wires, terminals, junctions, page connectors and potential symbols
    Netlist {
        file: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Print or export a report: bom, wires, terminals, cables, nets
    Report {
        file: PathBuf,
        kind: String,
        /// Write CSV to this file
        #[arg(long)]
        csv: Option<PathBuf>,
        #[arg(long, default_value = "en")]
        lang: String,
        #[arg(long)]
        overwrite: bool,
        /// Do not prefix cells that start with = + - @ (spreadsheet formula guard)
        #[arg(long)]
        raw: bool,
    },
    /// Export all pages as one vector PDF
    Pdf {
        file: PathBuf,
        out: PathBuf,
        #[arg(long, default_value = "en")]
        lang: String,
        #[arg(long)]
        overwrite: bool,
    },
    /// Export every page as an ASCII DXF R12 file into a folder
    Dxf {
        file: PathBuf,
        dir: PathBuf,
        #[arg(long, default_value = "en")]
        lang: String,
        #[arg(long)]
        overwrite: bool,
    },
    /// Re-read an exported PDF or DXF with the built-in reader and print what it contains
    Verify { file: PathBuf },
    /// Measure load, netlist, numbering, checks and export times
    Bench {
        file: Option<PathBuf>,
        #[arg(long, default_value_t = 200)]
        pages: usize,
        #[arg(long, default_value_t = 100)]
        wires_per_page: usize,
        /// Folder for the export files (deleted afterwards unless --keep)
        #[arg(long)]
        out: Option<PathBuf>,
        #[arg(long)]
        keep: bool,
    },
    #[command(hide = true)]
    Ipc {
        cmd: String,
        /// JSON arguments, or - to read them from standard input
        #[arg(default_value = "{}")]
        args: String,
    },
}

fn abs(p: &Path) -> anyhow::Result<PathBuf> {
    if p.is_absolute() {
        Ok(p.to_path_buf())
    } else {
        Ok(std::env::current_dir()?.join(p))
    }
}

fn load(p: &Path) -> anyhow::Result<Project> {
    store::load(&abs(p)?).map_err(|e| anyhow::anyhow!("{}: {e}", p.display()))
}

fn save(p: &Path, project: &Project) -> anyhow::Result<()> {
    store::save(&abs(p)?, project).map_err(|e| anyhow::anyhow!("{e}"))?;
    Ok(())
}

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.0
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    match cli.cmd {
        Cmd::Ipc { cmd, args } => {
            let text = if args == "-" {
                let mut s = String::new();
                std::io::stdin().read_to_string(&mut s)?;
                s
            } else {
                args
            };
            let args: Value = serde_json::from_str(&text).context("ipc arguments must be JSON")?;
            let out = match service::dispatch(&cmd, &args) {
                Ok(v) => json!({ "ok": v }),
                Err(e) => json!({ "err": e }),
            };
            println!("{out}");
        }
        Cmd::New { file, name } => {
            let f = abs(&file)?;
            if f.exists() {
                bail!("{} exists", f.display());
            }
            save(&f, &sample::blank(&name))?;
            println!("{}", f.display());
        }
        Cmd::Sample { file } => {
            let f = abs(&file)?;
            if f.exists() {
                bail!("{} exists", f.display());
            }
            save(&f, &sample::demo())?;
            println!("{}", f.display());
        }
        Cmd::Generate {
            file,
            pages,
            wires_per_page,
        } => {
            let f = abs(&file)?;
            let p = bench::generate(pages, wires_per_page);
            save(&f, &p)?;
            println!(
                "{}: {} pages, {} symbols, {} wires",
                f.display(),
                p.pages.len(),
                p.symbol_count(),
                p.wire_count()
            );
        }
        Cmd::Info { file } => {
            let p = load(&file)?;
            let ctx = analyze(&p);
            let s = ctx.summary();
            println!(
                "{}",
                if p.name.is_empty() {
                    "(no name)"
                } else {
                    &p.name
                }
            );
            for k in [
                "pages", "symbols", "wires", "devices", "cables", "nets", "numbered", "errors",
                "warnings", "infos",
            ] {
                println!("  {:<10} {}", k, s[k]);
            }
        }
        Cmd::Check {
            file,
            json: as_json,
            strict,
        } => {
            let p = load(&file)?;
            let ctx = analyze(&p);
            if as_json {
                println!("{}", serde_json::to_string_pretty(&ctx.issues)?);
            } else {
                for i in &ctx.issues {
                    let page = i
                        .page
                        .as_deref()
                        .and_then(|id| p.pages.iter().find(|pg| pg.id == id))
                        .map(|pg| pg.number.clone())
                        .unwrap_or_else(|| "-".into());
                    let detail: Vec<String> = i
                        .params
                        .iter()
                        .map(|(k, v)| {
                            format!(
                                "{k}={}",
                                v.as_str()
                                    .map(|s| s.to_string())
                                    .unwrap_or_else(|| v.to_string())
                            )
                        })
                        .collect();
                    println!(
                        "{:<8} {:<24} page {:<5} {:<5} {:<8} {}",
                        i.severity,
                        i.code,
                        page,
                        i.target,
                        i.id,
                        detail.join(" ")
                    );
                }
                let s = ctx.summary();
                println!(
                    "{} errors, {} warnings, {} notes",
                    s["errors"], s["warnings"], s["infos"]
                );
            }
            let s = ctx.summary();
            if s["errors"].as_u64() > Some(0) || (strict && s["warnings"].as_u64() > Some(0)) {
                std::process::exit(1);
            }
        }
        Cmd::Number {
            file,
            new_only,
            scheme,
            prefix,
            start,
            dry_run,
        } => {
            let mut p = load(&file)?;
            if let Some(s) = scheme {
                p.numbering.scheme = match s {
                    SchemeArg::Potential => Scheme::Potential,
                    SchemeArg::PageColumn => Scheme::PageColumn,
                    SchemeArg::Wire => Scheme::Wire,
                };
            }
            if let Some(x) = prefix {
                p.numbering.prefix = x;
            }
            if let Some(x) = start {
                p.numbering.start = x;
            }
            let out = numbering::number(&mut p, if new_only { Mode::New } else { Mode::All });
            println!(
                "numbered {}, changed {}, locked {}, kept {}",
                out.numbered, out.changed, out.locked, out.kept
            );
            if !dry_run {
                save(&file, &p)?;
            }
        }
        Cmd::Netlist {
            file,
            json: as_json,
        } => {
            let p = load(&file)?;
            let ctx = analyze(&p);
            let t = reports::table(&ctx, "nets", "en").unwrap();
            if as_json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&ctx.to_json(true)["nets"])?
                );
            } else {
                print_table(&t);
            }
        }
        Cmd::Report {
            file,
            kind,
            csv: out,
            lang,
            overwrite,
            raw,
        } => {
            let p = load(&file)?;
            let ctx = analyze(&p);
            let Some(t) = reports::table(&ctx, &kind, &lang) else {
                bail!(
                    "unknown report {kind}; use one of {}",
                    reports::KINDS.join(", ")
                )
            };
            match out {
                Some(o) => {
                    let o = abs(&o)?;
                    store::write_export(&o, csv::write(&t, raw).as_bytes(), overwrite)
                        .map_err(|e| anyhow::anyhow!("{e}"))?;
                    println!("{}: {} rows", o.display(), t.rows.len());
                }
                None => print_table(&t),
            }
        }
        Cmd::Pdf {
            file,
            out,
            lang,
            overwrite,
        } => {
            let p = load(&file)?;
            let (data, n) =
                service::pdf_bytes(&p, None, &lang).map_err(|e| anyhow::anyhow!("{e}"))?;
            let o = abs(&out)?;
            store::write_export(&o, &data, overwrite).map_err(|e| anyhow::anyhow!("{e}"))?;
            println!("{}: {n} pages, {} bytes", o.display(), data.len());
        }
        Cmd::Dxf {
            file,
            dir,
            lang,
            overwrite,
        } => {
            let p = load(&file)?;
            let dir = abs(&dir)?;
            let r = service::run(
                "export_dxf",
                &json!({ "project": p, "dir": dir, "lang": lang, "overwrite": overwrite }),
            )
            .map_err(|e| anyhow::anyhow!("{e}"))?;
            for f in r["files"].as_array().into_iter().flatten() {
                println!("{}", f.as_str().unwrap_or(""));
            }
        }
        Cmd::Verify { file } => {
            let b = std::fs::read(&file).with_context(|| file.display().to_string())?;
            if b.starts_with(b"%PDF") {
                let r = pdf::inspect(&b).map_err(|e| anyhow::anyhow!("PDF: {e}"))?;
                println!(
                    "PDF ok: {} objects, {} pages, {} line segments, {} text strings",
                    r.objects,
                    r.pages,
                    r.lines,
                    r.texts.len()
                );
            } else {
                let r = dxf::inspect(&b).map_err(|e| anyhow::anyhow!("DXF: {e}"))?;
                println!(
                    "DXF ok: version {}, sections {}, layers {}",
                    r.version,
                    r.sections.join(","),
                    r.layers.join(",")
                );
                for (k, v) in &r.entities {
                    println!("  {k:<8} {v}");
                }
                println!(
                    "  bounds {:.1} {:.1} {:.1} {:.1}",
                    r.bounds.0, r.bounds.1, r.bounds.2, r.bounds.3
                );
            }
        }
        Cmd::Bench {
            file,
            pages,
            wires_per_page,
            out,
            keep,
        } => bench_cmd(file, pages, wires_per_page, out, keep)?,
    }
    Ok(())
}

fn print_table(t: &reports::Table) {
    let mut w: Vec<usize> = t.columns.iter().map(|c| c.chars().count()).collect();
    for r in &t.rows {
        for (i, c) in r.iter().enumerate() {
            w[i] = w[i].max(c.chars().count()).min(40);
        }
    }
    let line = |r: &[String]| {
        let cells: Vec<String> = r
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let c: String = c.chars().take(40).collect();
                format!("{:<w$}", c, w = w[i])
            })
            .collect();
        println!("{}", cells.join("  ").trim_end());
    };
    line(&t.columns);
    for r in &t.rows {
        line(r);
    }
}

fn bench_cmd(
    file: Option<PathBuf>,
    pages: usize,
    wpp: usize,
    out: Option<PathBuf>,
    keep: bool,
) -> anyhow::Result<()> {
    let tmp = match &out {
        Some(o) => abs(o)?,
        None => std::env::temp_dir().join(format!("openschema-bench-{}", std::process::id())),
    };
    std::fs::create_dir_all(&tmp)?;
    let path = match file {
        Some(f) => abs(&f)?,
        None => {
            let t = Instant::now();
            let p = bench::generate(pages, wpp);
            let gen = ms(t);
            let f = tmp.join("generated.oschema");
            let t = Instant::now();
            store::save(&f, &p).map_err(|e| anyhow::anyhow!("{e}"))?;
            println!("generate      {:>9.1} ms", gen);
            println!(
                "save          {:>9.1} ms  ({} bytes)",
                ms(t),
                std::fs::metadata(&f)?.len()
            );
            f
        }
    };
    let t = Instant::now();
    let mut p = store::load(&path).map_err(|e| anyhow::anyhow!("{e}"))?;
    println!(
        "load          {:>9.1} ms  ({} pages, {} symbols, {} wires, {} devices)",
        ms(t),
        p.pages.len(),
        p.symbol_count(),
        p.wire_count(),
        p.devices.len()
    );
    let t = Instant::now();
    let ctx = analyze(&p);
    let an = ms(t);
    let s = ctx.summary();
    println!("analyse       {:>9.1} ms  (netlist + cross-references + checks: {} nets, {} errors, {} warnings, {} notes)", an, s["nets"], s["errors"], s["warnings"], s["infos"]);
    let t = Instant::now();
    let j = serde_json::to_vec(&ctx.to_json(false))?;
    println!("analysis json {:>9.1} ms  ({} bytes)", ms(t), j.len());
    drop(ctx);
    let t = Instant::now();
    let o1 = numbering::number(&mut p, Mode::All);
    println!(
        "number all    {:>9.1} ms  ({} wires numbered, {} changed)",
        ms(t),
        o1.numbered,
        o1.changed
    );
    let t = Instant::now();
    let o2 = numbering::number(&mut p, Mode::All);
    println!(
        "number again  {:>9.1} ms  ({} changed: stable when 0)",
        ms(t),
        o2.changed
    );
    let ctx = analyze(&p);
    let t = Instant::now();
    let items: Vec<_> = (0..p.pages.len())
        .map(|i| render::page_items(&ctx, i, "en"))
        .collect();
    let r = ms(t);
    let t = Instant::now();
    let pdfb = pdf::write(&items, &p.name);
    let pdf_ms = ms(t);
    let pf = tmp.join("bench.pdf");
    std::fs::write(&pf, &pdfb)?;
    println!("render pages  {:>9.1} ms", r);
    println!(
        "pdf           {:>9.1} ms  ({} pages, {} bytes)",
        pdf_ms,
        p.pages.len(),
        pdfb.len()
    );
    let t = Instant::now();
    let mut dbytes = 0;
    for (i, it) in items.iter().enumerate() {
        let d = dxf::write(it, &p.pages[i].number);
        dbytes += d.len();
        if i == 0 {
            std::fs::write(tmp.join("bench-page1.dxf"), &d)?;
        }
    }
    println!(
        "dxf all pages {:>9.1} ms  ({} bytes in total, not written except page 1)",
        ms(t),
        dbytes
    );
    let t = Instant::now();
    let mut rows = 0;
    for k in reports::KINDS {
        rows += reports::table(&ctx, k, "en")
            .map(|t| csv::write(&t, false).len())
            .unwrap_or(0);
    }
    println!(
        "reports csv   {:>9.1} ms  ({} bytes, all five reports)",
        ms(t),
        rows
    );
    let t = Instant::now();
    let insp = pdf::inspect(&pdfb).map_err(|e| anyhow::anyhow!(e))?;
    println!(
        "pdf re-read   {:>9.1} ms  ({} pages, {} text strings)",
        ms(t),
        insp.pages,
        insp.texts.len()
    );
    if !keep {
        for f in ["generated.oschema", "bench.pdf", "bench-page1.dxf"] {
            let _ = std::fs::remove_file(tmp.join(f));
        }
        if out.is_none() {
            let _ = std::fs::remove_dir(&tmp);
        }
    } else {
        println!("files kept in {}", tmp.display());
    }
    Ok(())
}
