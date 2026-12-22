use anyhow::{Context, Result};
use clap::{Parser, Subcommand, ValueEnum};
use opensearch_core::{service, Backend, Index, Kind, Query, Service, Sort, WatchOptions, Watcher};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

mod bench;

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
    /// Watch the indexed folders and keep the index up to date until Ctrl+C
    Watch {
        #[arg(long, default_value_t = 400)]
        debounce_ms: u64,
        /// Poll every N seconds instead of using native change notifications
        #[arg(long)]
        poll: Option<u64>,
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
        /// Match the words against indexed file contents
        #[arg(long)]
        content: bool,
        #[arg(long, default_value_t = 50)]
        limit: u32,
        /// Print every result, fetched page by page
        #[arg(long)]
        all: bool,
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
        #[arg(long, default_value_t = 1000)]
        changes: usize,
        #[arg(long)]
        clean: bool,
    },
    #[command(hide = true)]
    Ipc {
        cmd: String,
        #[arg(default_value = "{}")]
        args: String,
    },
    #[command(hide = true)]
    Serve,
}

#[derive(Subcommand)]
enum RootCmd {
    Add {
        path: PathBuf,
    },
    Remove {
        id: i64,
    },
    /// Turn content indexing on or off for a folder (text, PDF and Office files)
    Set {
        id: i64,
        #[arg(long, value_parser = ["on", "off"])]
        content: String,
        /// Largest text file whose contents are indexed, in bytes
        #[arg(long)]
        max_size: Option<i64>,
    },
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
                Some(RootCmd::Set {
                    id,
                    content,
                    max_size,
                }) => {
                    let r = ix.set_root_options(id, content == "on", max_size)?;
                    println!(
                        "{}: content indexing {}, text files up to {}, documents up to {}; run `opensearch index` next",
                        r.path,
                        if r.content { "on" } else { "off" },
                        human(r.content_max),
                        human(opensearch_core::extract::MAX_FILE)
                    );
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
                if let Some(c) = &r.content {
                    println!(
                        "  contents: {} files read, {} binary skipped, {} without text, {} unreadable documents, {} only in the cloud, {} removed, {} errors",
                        c.indexed, c.binary, c.no_text, c.skipped, c.cloud, c.removed, c.errors
                    );
                    for e in c.skipped_samples.iter().chain(&c.error_samples).take(5) {
                        println!("  skipped {e}");
                    }
                }
            }
        }
        Cmd::Watch { debounce_ms, poll } => watch(data, debounce_ms, poll)?,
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
            content,
            limit,
            all,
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
                content,
                cursor: None,
            };
            let ix = Index::open(data)?;
            if all {
                let mut q = Query { limit: 1000, ..q };
                let mut out = std::io::stdout().lock();
                let mut n = 0u64;
                loop {
                    let r = ix.search(&q)?;
                    for h in &r.hits {
                        n += 1;
                        if json {
                            writeln!(out, "{}", serde_json::to_string(h)?)?;
                        } else {
                            writeln!(out, "{}", h.path)?;
                        }
                    }
                    match r.next {
                        Some(c) => q.cursor = Some(c),
                        None => break,
                    }
                }
                eprintln!("{n} results");
                return Ok(());
            }
            let r = ix.search(&q)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&r)?);
            } else {
                for h in &r.hits {
                    println!("{}", h.path);
                    if let Some(s) = &h.snippet {
                        println!("    {}", s.replace(['\u{2}', '\u{3}'], "*"));
                    }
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
        Cmd::Bench {
            files,
            dir,
            repeat,
            changes,
            clean,
        } => bench::run(files, &dir, repeat, changes, clean)?,
        Cmd::Serve => serve(data)?,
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

fn clock(at: i64) -> String {
    let s = at.rem_euclid(86400);
    format!("{:02}:{:02}:{:02} UTC", s / 3600, s / 60 % 60, s % 60)
}

fn watch(data: &Path, debounce_ms: u64, poll: Option<u64>) -> Result<()> {
    let opts = WatchOptions {
        debounce: Duration::from_millis(debounce_ms),
        backend: if poll.is_some() {
            Backend::Poll
        } else {
            Backend::Native
        },
        poll_interval: Duration::from_secs(poll.unwrap_or(30).max(1)),
        ..Default::default()
    };
    let roots = Index::open(data)?.roots()?;
    if roots.is_empty() {
        anyhow::bail!("no folder to watch; add one with `opensearch roots add <path>`");
    }
    let w = Watcher::start(
        data,
        opts,
        Some(Box::new(|b| {
            println!(
                "{}  {}{} events: +{} ~{} -{} renamed {}{}{}, {} ms",
                clock(b.at),
                if b.rescans > 0 { "rescan, " } else { "" },
                b.events,
                b.added,
                b.updated,
                b.removed,
                b.renamed,
                if b.content > 0 {
                    format!(", {} contents", b.content)
                } else {
                    String::new()
                },
                if b.skipped + b.errors > 0 {
                    format!(", {} skipped, {} errors", b.skipped, b.errors)
                } else {
                    String::new()
                },
                b.ms
            );
        })),
    )?;
    let stop = Arc::new(AtomicBool::new(false));
    let s = stop.clone();
    ctrlc::set_handler(move || s.store(true, Ordering::Relaxed))?;
    eprintln!("watching {} folder(s); Ctrl+C stops", roots.len());
    let mut errors = 0;
    while !stop.load(Ordering::Relaxed) {
        std::thread::sleep(Duration::from_millis(200));
        let st = w.status();
        for e in st.error_samples.iter().skip(errors) {
            eprintln!("warning: {e}");
        }
        errors = st.error_samples.len();
    }
    let st = w.stop();
    println!(
        "stopped: {} batches, +{} ~{} -{} renamed {}, {} rescans, {} errors",
        st.batches,
        st.totals.added,
        st.totals.updated,
        st.totals.removed,
        st.totals.renamed,
        st.totals.rescans,
        st.errors
    );
    Ok(())
}

fn serve(data: &Path) -> Result<()> {
    let svc = Arc::new(Service::new(data.to_path_buf()));
    let out = Arc::new(Mutex::new(std::io::stdout()));
    let send = |out: &Mutex<std::io::Stdout>, v: serde_json::Value| {
        let mut o = out.lock().unwrap();
        let _ = writeln!(o, "{v}");
        let _ = o.flush();
    };
    for line in std::io::stdin().lines() {
        let line = line?;
        let req: serde_json::Value = match serde_json::from_str(&line) {
            Ok(v) => v,
            Err(e) => {
                send(
                    &out,
                    serde_json::json!({ "err": format!("bad request: {e}") }),
                );
                continue;
            }
        };
        let id = req["id"].clone();
        let cmd = req["cmd"].as_str().unwrap_or_default().to_string();
        let args = req.get("args").cloned().unwrap_or(serde_json::json!({}));
        let (svc, out) = (svc.clone(), out.clone());
        std::thread::spawn(move || {
            let o2 = out.clone();
            let mut progress = |p: &opensearch_core::ScanProgress| {
                send(
                    &o2,
                    serde_json::json!({ "event": "index-progress", "data": p }),
                );
            };
            let res = match svc.dispatch(&cmd, &args, &mut progress) {
                Ok(v) => serde_json::json!({ "id": id, "ok": v }),
                Err(e) => serde_json::json!({ "id": id, "err": e.to_string() }),
            };
            send(&out, res);
        });
    }
    svc.watch_stop();
    Ok(())
}
