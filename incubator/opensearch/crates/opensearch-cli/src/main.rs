use anyhow::{Context, Result};
use clap::{Parser, Subcommand, ValueEnum};
use opensearch_core::{service, Index, Kind, Query, Sort};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

#[derive(Parser)]
#[command(
    name = "opensearch",
    version,
    about = "Index folders and search file names"
)]
struct Cli {
    #[arg(long, env = "OPENSEARCH_DATA", default_value_os_t = default_data())]
    data: PathBuf,
    #[command(subcommand)]
    cmd: Cmd,
}

fn default_data() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .or_else(|| std::env::var_os("XDG_DATA_HOME"))
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("OpenSearch")
}

#[derive(Subcommand)]
enum Cmd {
    /// List, add or remove indexed folders
    Roots {
        #[command(subcommand)]
        action: Option<RootCmd>,
    },
    /// List, add or remove exclusions (a name such as node_modules or *.tmp, or a full path)
    Exclude {
        #[command(subcommand)]
        action: Option<ExcludeCmd>,
    },
    /// Index all folders, or one folder by id
    Index {
        #[arg(long)]
        root: Option<i64>,
    },
    /// Search the index
    Search {
        text: Vec<String>,
        #[arg(long)]
        regex: bool,
        #[arg(long)]
        path: bool,
        #[arg(long = "ext", value_delimiter = ',')]
        exts: Vec<String>,
        #[arg(long, value_enum)]
        kind: Option<KindArg>,
        #[arg(long)]
        min_size: Option<u64>,
        #[arg(long)]
        max_size: Option<u64>,
        /// Unix seconds
        #[arg(long)]
        after: Option<i64>,
        #[arg(long)]
        before: Option<i64>,
        #[arg(long, value_enum, default_value = "name")]
        sort: SortArg,
        #[arg(long)]
        desc: bool,
        #[arg(long, default_value_t = 50)]
        limit: u32,
        #[arg(long)]
        json: bool,
    },
    /// Index statistics
    Stats,
    /// Create a synthetic tree, index it and measure
    Bench {
        #[arg(long, default_value_t = 100_000)]
        files: usize,
        #[arg(long)]
        dir: PathBuf,
        #[arg(long, default_value_t = 20)]
        repeat: usize,
    },
    #[command(hide = true)]
    Ipc {
        cmd: String,
        #[arg(default_value = "{}")]
        args: String,
    },
}

#[derive(Subcommand)]
enum RootCmd {
    Add { path: PathBuf },
    Remove { id: i64 },
}

#[derive(Subcommand)]
enum ExcludeCmd {
    Add { pattern: String },
    Remove { pattern: String },
}

#[derive(Clone, Copy, ValueEnum)]
enum KindArg {
    File,
    Dir,
    Link,
}

#[derive(Clone, Copy, ValueEnum)]
enum SortArg {
    Name,
    Path,
    Size,
    Modified,
    Ext,
}

fn main() {
    if let Err(e) = run(Cli::parse()) {
        eprintln!("error: {e:#}");
        std::process::exit(1);
    }
}

fn human(n: i64) -> String {
    let n = n as f64;
    if n < 1024.0 {
        format!("{n} B")
    } else if n < 1048576.0 {
        format!("{:.1} KB", n / 1024.0)
    } else if n < 1073741824.0 {
        format!("{:.1} MB", n / 1048576.0)
    } else {
        format!("{:.2} GB", n / 1073741824.0)
    }
}

fn run(cli: Cli) -> Result<()> {
    let data = &cli.data;
    match cli.cmd {
        Cmd::Roots { action } => {
            let ix = Index::open(data)?;
            match action {
                Some(RootCmd::Add { path }) => {
                    let r = ix.add_root(&path)?;
                    println!(
                        "added {} (id {}); run `opensearch index` next",
                        r.path, r.id
                    );
                }
                Some(RootCmd::Remove { id }) => {
                    let mut ix = ix;
                    ix.remove_root(id)?;
                    println!("removed folder {id} and its entries");
                }
                None => {
                    for r in ix.roots()? {
                        println!(
                            "{:>3}  {}  {} files, {} folders, {}{}",
                            r.id,
                            r.path,
                            r.files,
                            r.dirs,
                            human(r.bytes),
                            if r.complete {
                                ""
                            } else {
                                "  (not fully indexed)"
                            }
                        );
                    }
                }
            }
        }
        Cmd::Exclude { action } => {
            let mut ix = Index::open(data)?;
            match action {
                Some(ExcludeCmd::Add { pattern }) => {
                    let n = ix.add_exclude(&pattern)?;
                    println!("excluded {pattern}; removed {n} entries");
                }
                Some(ExcludeCmd::Remove { pattern }) => {
                    ix.remove_exclude(&pattern)?;
                    println!("removed exclusion {pattern}; run `opensearch index` to pick those files up");
                }
                None => {
                    for p in ix.excludes()? {
                        println!("{p}");
                    }
                }
            }
        }
        Cmd::Index { root } => {
            let cancel: &'static AtomicBool = Box::leak(Box::new(AtomicBool::new(false)));
            let reps = service::index(data, root, cancel, &mut |p| {
                eprint!("\r{} entries, {} errors   ", p.seen, p.errors);
            })?;
            eprintln!();
            for r in reps {
                println!(
                    "{}: {} entries, +{} ~{} -{}, {} errors, {} ms{}",
                    r.root,
                    r.seen,
                    r.added,
                    r.updated,
                    r.removed,
                    r.errors,
                    r.duration_ms,
                    if r.cancelled { ", cancelled" } else { "" }
                );
                for e in r.error_samples.iter().take(5) {
                    println!("  skipped {e}");
                }
            }
        }
        Cmd::Search {
            text,
            regex,
            path,
            exts,
            kind,
            min_size,
            max_size,
            after,
            before,
            sort,
            desc,
            limit,
            json,
        } => {
            let q = Query {
                text: text.join(" "),
                regex,
                match_path: path,
                exts,
                kind: kind.map(|k| match k {
                    KindArg::File => Kind::File,
                    KindArg::Dir => Kind::Dir,
                    KindArg::Link => Kind::Link,
                }),
                min_size,
                max_size,
                after,
                before,
                root: None,
                sort: match sort {
                    SortArg::Name => Sort::Name,
                    SortArg::Path => Sort::Path,
                    SortArg::Size => Sort::Size,
                    SortArg::Modified => Sort::Modified,
                    SortArg::Ext => Sort::Ext,
                },
                desc,
                offset: 0,
                limit,
            };
            let r = Index::open(data)?.search(&q)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&r)?);
            } else {
                for h in &r.hits {
                    println!("{}", h.path);
                }
                eprintln!("{} of {} results, {} ms", r.hits.len(), r.total, r.ms);
            }
        }
        Cmd::Stats => {
            let s = Index::open(data)?.stats()?;
            println!(
                "{} files, {} folders, {} indexed; index {} at {}",
                s.files,
                s.dirs,
                human(s.bytes),
                human(s.index_bytes as i64),
                data.display()
            );
        }
        Cmd::Bench { files, dir, repeat } => bench(files, &dir, repeat)?,
        Cmd::Ipc { cmd, args } => {
            let args: serde_json::Value =
                serde_json::from_str(&args).context("ipc arguments must be JSON")?;
            static CANCEL: AtomicBool = AtomicBool::new(false);
            std::thread::spawn(|| {
                for line in std::io::stdin().lines().map_while(|l| l.ok()) {
                    if line.trim() == "cancel" {
                        CANCEL.store(true, Ordering::Relaxed);
                    }
                }
            });
            let mut progress = |p: &opensearch_core::ScanProgress| {
                eprintln!("{}", serde_json::json!(p));
            };
            let out = match service::dispatch(data, &cmd, &args, &CANCEL, &mut progress) {
                Ok(v) => serde_json::json!({ "ok": v }),
                Err(e) => serde_json::json!({ "err": e.to_string() }),
            };
            println!("{out}");
        }
    }
    Ok(())
}

#[cfg(unix)]
fn usage() -> Option<(f64, u64)> {
    let mut u: libc::rusage = unsafe { std::mem::zeroed() };
    if unsafe { libc::getrusage(libc::RUSAGE_SELF, &mut u) } != 0 {
        return None;
    }
    let cpu = |t: libc::timeval| t.tv_sec as f64 + t.tv_usec as f64 / 1e6;
    let rss = if cfg!(target_os = "macos") {
        u.ru_maxrss as u64
    } else {
        u.ru_maxrss as u64 * 1024
    };
    Some((cpu(u.ru_utime) + cpu(u.ru_stime), rss))
}

#[cfg(not(unix))]
fn usage() -> Option<(f64, u64)> {
    None
}

fn make_tree(dir: &Path, files: usize) -> Result<()> {
    let marker = dir.join(format!(".bench-{files}"));
    if marker.exists() {
        return Ok(());
    }
    let exts = [
        "txt", "pdf", "rs", "jpg", "docx", "xlsx", "md", "png", "zip", "json",
    ];
    let words = [
        "report", "invoice", "photo", "draft", "backup", "notes", "plan", "scan", "export", "final",
    ];
    let per_dir = 100;
    for i in 0..files {
        let d = dir.join(format!(
            "d{:03}/s{:03}",
            i / (per_dir * 50),
            (i / per_dir) % 50
        ));
        if i % per_dir == 0 {
            std::fs::create_dir_all(&d)?;
        }
        let name = format!(
            "{}-{:06}.{}",
            words[(i * 7) % words.len()],
            i,
            exts[(i * 3) % exts.len()]
        );
        std::fs::write(d.join(name), &[b'x'; 16][..(i % 16)])?;
    }
    std::fs::write(marker, b"")?;
    Ok(())
}

fn bench(files: usize, dir: &Path, repeat: usize) -> Result<()> {
    let tree = dir.join("tree");
    let data = dir.join("data");
    let t = Instant::now();
    make_tree(&tree, files)?;
    println!(
        "tree: {files} files under {} (prepared in {:.1} s)",
        tree.display(),
        t.elapsed().as_secs_f64()
    );
    if data.exists() {
        std::fs::remove_dir_all(&data)?;
    }
    let before = usage();
    let mut ix = Index::open(&data)?;
    let root = ix.add_root(&tree)?;
    let t = Instant::now();
    let rep = ix.scan(&root, &AtomicBool::new(false), &mut |_| {})?;
    let full = t.elapsed();
    let after = usage();
    let t = Instant::now();
    let again = ix.scan(&root, &AtomicBool::new(false), &mut |_| {})?;
    let incr = t.elapsed();
    println!(
        "full index: {} entries in {:.2} s ({} errors)",
        rep.seen,
        full.as_secs_f64(),
        rep.errors
    );
    println!(
        "unchanged rescan: {} entries in {:.2} s, {} rows written",
        again.seen,
        incr.as_secs_f64(),
        again.added + again.updated + again.removed
    );
    if let (Some(b), Some(a)) = (before, after) {
        println!("cpu time for full index: {:.2} s", a.0 - b.0);
    }
    ix.conn_checkpoint()?;
    println!(
        "index size: {:.1} MB",
        ix.stats()?.index_bytes as f64 / 1048576.0
    );
    let queries: Vec<(&str, Query)> = vec![
        (
            "substring 'report'",
            Query {
                text: "report".into(),
                ..Default::default()
            },
        ),
        (
            "two terms 'invoice 0042'",
            Query {
                text: "invoice 0042".into(),
                ..Default::default()
            },
        ),
        (
            "rare 'final-099'",
            Query {
                text: "final-099".into(),
                ..Default::default()
            },
        ),
        (
            "glob '*.pdf'",
            Query {
                text: "*.pdf".into(),
                ..Default::default()
            },
        ),
        (
            "extension filter pdf, sorted by size",
            Query {
                exts: vec!["pdf".into()],
                sort: Sort::Size,
                desc: true,
                ..Default::default()
            },
        ),
        (
            "regex '^scan-0\\d+1\\.jpg$'",
            Query {
                text: r"^scan-0\d+1\.jpg$".into(),
                regex: true,
                ..Default::default()
            },
        ),
        ("all entries, first page", Query::default()),
    ];
    println!("search latency over {repeat} runs (first page of 200, includes total count):");
    for (label, q) in queries {
        let mut ms: Vec<f64> = (0..repeat)
            .map(|_| {
                let t = Instant::now();
                let r = ix.search(&q).map(|r| r.total);
                (t.elapsed().as_secs_f64() * 1000.0, r)
            })
            .map(|(m, r)| {
                r.expect("search");
                m
            })
            .collect();
        ms.sort_by(|a, b| a.total_cmp(b));
        let total = ix.search(&q)?.total;
        println!(
            "  {label:<40} {total:>7} hits  median {:>7.2} ms  max {:>7.2} ms",
            ms[ms.len() / 2],
            ms[ms.len() - 1]
        );
    }
    match usage() {
        Some((_, rss)) => println!(
            "peak resident memory of this process: {:.1} MB",
            rss as f64 / 1048576.0
        ),
        None => println!("peak memory: not measured on this platform"),
    }
    Ok(())
}
