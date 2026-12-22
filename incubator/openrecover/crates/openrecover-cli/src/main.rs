use anyhow::{anyhow, bail, Context};
use clap::{Parser, Subcommand};
use openrecover_core::output::{system_free, FreeSpace};
use openrecover_core::{fs, history, mib, service, Kind, Options, Outcome, Status};
use std::io::IsTerminal;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

/// Recover files from a disk image by signature carving or through FAT/NTFS metadata (the image is only read)
#[derive(Parser)]
#[command(name = "openrecover", version)]
struct Cli {
    /// Folder for the run history
    #[arg(long, env = "OPENRECOVER_DATA", hide = true, global = true)]
    data: Option<PathBuf>,
    /// Pretend the output drive has this many bytes free (tests)
    #[arg(long, hide = true, global = true)]
    fake_free_space: Option<u64>,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Scan an image file and write the recovered files to a new folder inside OUT
    Scan {
        image: PathBuf,
        #[arg(long, short)]
        out: PathBuf,
        /// Comma separated: jpeg,png,gif,pdf,zip,bmp,wav,mp4,heic,docx,xlsx,pptx,odt,epub,mp3 (default: all; zip does not include the document types)
        #[arg(long, value_delimiter = ',')]
        types: Vec<String>,
        /// Maximum size per type, for example --max-size jpeg=16M --max-size zip=1G
        #[arg(long = "max-size", value_name = "TYPE=SIZE")]
        max_size: Vec<String>,
        #[arg(long, hide = true)]
        chunk_size: Option<usize>,
        /// Print the report as JSON
        #[arg(long)]
        json: bool,
    },
    /// List partitions and deleted files found through the file system metadata (MBR/GPT, FAT, NTFS)
    Fs {
        image: PathBuf,
        /// Only this partition (number as listed)
        #[arg(long, short)]
        partition: Option<u32>,
        /// Print the analysis as JSON
        #[arg(long)]
        json: bool,
    },
    /// Recover deleted files of one partition through the file system metadata into a new folder inside OUT
    Undelete {
        image: PathBuf,
        #[arg(long, short)]
        partition: u32,
        #[arg(long, short)]
        out: PathBuf,
        /// Entry ids as listed by `fs` (comma separated)
        #[arg(long, value_delimiter = ',', required_unless_present = "all")]
        ids: Vec<u64>,
        /// Every deleted file of the partition
        #[arg(long)]
        all: bool,
        /// Print the report as JSON
        #[arg(long)]
        json: bool,
    },
    /// Copy a disk image file read-only into a new image file with SHA-256, verification and a read-error map (physical devices are disabled)
    Image {
        source: PathBuf,
        /// New image file to create (never overwritten)
        #[arg(long, short)]
        out: PathBuf,
        /// Continue an interrupted image (OUT.part and OUT.part.json)
        #[arg(long)]
        resume: bool,
        /// Print the report as JSON
        #[arg(long)]
        json: bool,
    },
    /// List earlier runs
    History,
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
    base.join("OpenRecover")
}

fn parse_size(s: &str) -> anyhow::Result<u64> {
    let s = s.trim().to_ascii_lowercase();
    let s = s.trim_end_matches("ib").trim_end_matches('b');
    let (num, mul) = match s.chars().last() {
        Some('k') => (&s[..s.len() - 1], 1u64 << 10),
        Some('m') => (&s[..s.len() - 1], 1 << 20),
        Some('g') => (&s[..s.len() - 1], 1 << 30),
        _ => (s, 1),
    };
    let n: u64 = num
        .trim()
        .parse()
        .with_context(|| format!("invalid size {s}"))?;
    Ok(n * mul)
}

static CANCEL: AtomicBool = AtomicBool::new(false);

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    let data = cli.data.clone().unwrap_or_else(default_data);
    let fake = cli.fake_free_space;
    let fixed = move |_: &std::path::Path| Ok(fake.unwrap_or(0));
    let free: &FreeSpace = if fake.is_some() { &fixed } else { &system_free };
    match cli.cmd {
        Cmd::Ipc { cmd, args } => {
            let args: serde_json::Value =
                serde_json::from_str(&args).context("ipc arguments must be JSON")?;
            std::thread::spawn(|| {
                for line in std::io::stdin().lines().map_while(|l| l.ok()) {
                    if line.trim() == "cancel" {
                        CANCEL.store(true, Ordering::SeqCst);
                    }
                }
            });
            let out = match service::dispatch(&data, &cmd, &args, &CANCEL, free, &mut |p| {
                eprintln!("{}", serde_json::json!({ "progress": p }))
            }) {
                Ok(v) => serde_json::json!({ "ok": v }),
                Err(e) => serde_json::json!({ "err": e }),
            };
            println!("{out}");
        }
        Cmd::Fs {
            image,
            partition,
            json,
        } => {
            ctrlc::set_handler(|| CANCEL.store(true, Ordering::SeqCst))?;
            let a =
                fs::analyze(&image, partition, &CANCEL, &mut |_| {}).map_err(|e| anyhow!("{e}"))?;
            if json {
                println!("{}", serde_json::to_string_pretty(&a)?);
                return Ok(());
            }
            println!(
                "{} ({}), partition table: {}",
                a.source,
                mib(a.source_size),
                fs::recover::id(&a.table.scheme)
            );
            for w in &a.table.warnings {
                println!("warning: {w}");
            }
            for p in &a.table.partitions {
                println!(
                    "  #{:<3} {:<10} {:>10} at {:>12}  {:<24} {}{}",
                    p.index,
                    fs::recover::id(&p.fs),
                    mib(p.length),
                    p.start,
                    p.type_name,
                    p.label.clone().unwrap_or_default(),
                    p.note
                        .as_ref()
                        .map(|n| format!("  ({n})"))
                        .unwrap_or_default()
                );
            }
            for v in &a.volumes {
                println!(
                    "\npartition {}: {} deleted entries{}{}",
                    v.partition,
                    v.entries.iter().filter(|e| !e.live).count(),
                    match v.entries.iter().filter(|e| e.live).count() {
                        0 => String::new(),
                        n => format!(", {n} live entries"),
                    },
                    v.error
                        .as_ref()
                        .map(|e| format!(", error: {e}"))
                        .unwrap_or_default()
                );
                for w in &v.warnings {
                    println!("warning: {w}");
                }
                for e in &v.entries {
                    println!(
                        "  {:>10} {:<4} {:<7} {:>10} {:<7} {:<8} {:>3}/{:<3} {}",
                        e.id,
                        if e.dir { "dir" } else { "file" },
                        if e.live { "live" } else { "deleted" },
                        e.size,
                        fs::recover::id(&e.confidence),
                        fs::recover::id(&e.overwritten),
                        e.allocated,
                        e.clusters,
                        e.display_path()
                    );
                }
            }
        }
        Cmd::Undelete {
            image,
            partition,
            out,
            ids,
            all,
            json,
        } => {
            ctrlc::set_handler(|| CANCEL.store(true, Ordering::SeqCst))?;
            let ids = if all {
                let a = fs::analyze(&image, Some(partition), &CANCEL, &mut |_| {})
                    .map_err(|e| anyhow!("{e}"))?;
                a.volumes
                    .iter()
                    .flat_map(|v| {
                        v.entries
                            .iter()
                            .filter(|e| !e.dir && !e.live && e.recoverable)
                            .map(|e| e.id)
                    })
                    .collect()
            } else {
                ids
            };
            let v = service::fs_run(
                &data,
                &serde_json::json!({ "source": image, "output": out, "partition": partition, "ids": ids }),
                &CANCEL,
                free,
                &mut |_| {},
            )
            .map_err(anyhow::Error::msg)?;
            let rep: fs::FsReport = serde_json::from_value(v.clone())?;
            if json {
                println!("{}", serde_json::to_string_pretty(&v)?);
            } else {
                for f in &rep.files {
                    println!(
                        "{:>10} {:<7} {:<8} {}  {}",
                        f.id,
                        fs::recover::id(&f.confidence),
                        fs::recover::id(&f.overwritten),
                        f.sha256.as_deref().map(|h| &h[..16]).unwrap_or("-"),
                        f.file.clone().or(f.error.clone()).unwrap_or_default()
                    );
                }
                println!(
                    "{} of {} files written to {}",
                    rep.written(),
                    rep.files.len(),
                    rep.output
                );
            }
            if let Some(e) = v.get("history_error").and_then(|e| e.as_str()) {
                eprintln!("warning: {e}");
            }
            match rep.outcome {
                Outcome::Completed => {}
                Outcome::Cancelled => {
                    bail!("cancelled; files recovered so far are listed in the manifest")
                }
                _ => bail!("{}", rep.error.unwrap_or_default()),
            }
        }
        Cmd::Image {
            source,
            out,
            resume,
            json,
        } => {
            ctrlc::set_handler(|| CANCEL.store(true, Ordering::SeqCst))?;
            let tty = std::io::stderr().is_terminal();
            let r =
                openrecover_core::imaging::create(&source, &out, resume, &CANCEL, free, &mut |p| {
                    if tty {
                        eprint!(
                            "\rcopied {} of {} ({:.1} %), {} read errors   ",
                            mib(p.copied),
                            mib(p.total),
                            p.copied as f64 * 100.0 / p.total.max(1) as f64,
                            p.bad
                        );
                        if p.done {
                            eprintln!();
                        }
                    }
                })
                .map_err(|e| anyhow!("{e}"))?;
            if json {
                println!("{}", serde_json::to_string_pretty(&r)?);
            } else {
                println!(
                    "source {} ({} bytes, device {:?}, inode {:?}) opened read-only",
                    r.source.path, r.source.size, r.source.device, r.source.inode
                );
                for b in &r.bad {
                    println!(
                        "read error at {} ({} bytes, written as zeros): {}",
                        b.offset, b.length, b.error
                    );
                }
                match &r.sha256 {
                    Some(h) => println!(
                        "{} bytes written to {}, SHA-256 {h}, verified by re-reading: {}, source unchanged: {}",
                        r.copied,
                        r.destination,
                        r.verified == Some(true),
                        r.source_unchanged == Some(true)
                    ),
                    None => println!(
                        "{} of {} bytes in {}; resume with --resume",
                        r.copied,
                        r.size,
                        r.part.clone().unwrap_or_default()
                    ),
                }
            }
            match r.outcome {
                Outcome::Completed => {}
                Outcome::Cancelled => {
                    bail!("cancelled; the partial image was kept and can be resumed with --resume")
                }
                _ => bail!("{}", r.error.unwrap_or_default()),
            }
        }
        Cmd::History => {
            for h in history::read(&data).map_err(anyhow::Error::msg)? {
                println!(
                    "{}  {:<10} {:>5} found ({} complete)  {}  ->  {}",
                    openrecover_core::stamp(h.at),
                    format!("{:?}", h.outcome).to_lowercase(),
                    h.found,
                    h.complete,
                    h.source,
                    h.output
                );
            }
        }
        Cmd::Scan {
            image,
            out,
            types,
            max_size,
            chunk_size,
            json,
        } => {
            let mut opts = Options::default();
            if !types.is_empty() {
                opts.kinds = types
                    .iter()
                    .map(|t| Kind::parse(t).ok_or_else(|| anyhow!("unknown type {t}")))
                    .collect::<anyhow::Result<_>>()?;
            }
            for m in &max_size {
                let (k, v) = m
                    .split_once('=')
                    .ok_or_else(|| anyhow!("--max-size expects TYPE=SIZE, got {m}"))?;
                let k = Kind::parse(k).ok_or_else(|| anyhow!("unknown type {k}"))?;
                opts.caps.insert(k, parse_size(v)?);
            }
            if let Some(c) = chunk_size {
                opts.chunk = c;
            }
            ctrlc::set_handler(|| CANCEL.store(true, Ordering::SeqCst))?;
            let tty = std::io::stderr().is_terminal();
            let v = service::run(&data, &image, &out, &opts, &CANCEL, free, &mut |p| {
                if tty {
                    let speed = p.scanned as f64 / (p.elapsed_ms.max(1) as f64 / 1000.0);
                    eprint!(
                        "\rscanned {} of {} ({:.1} %), {}/s, {} found   ",
                        mib(p.scanned),
                        mib(p.total),
                        p.scanned as f64 * 100.0 / p.total.max(1) as f64,
                        mib(speed as u64),
                        p.found
                    );
                    if p.done {
                        eprintln!();
                    }
                }
            })
            .map_err(anyhow::Error::msg)?;
            let rep: openrecover_core::Report = serde_json::from_value(v.clone())?;
            if json {
                println!("{}", serde_json::to_string_pretty(&v)?);
            } else {
                for f in &rep.files {
                    println!(
                        "{:>14} 0x{:010x} {:<5} {:>12} {:<9} {:<12} {}  {}",
                        f.offset,
                        f.offset,
                        f.kind.id(),
                        f.length,
                        if f.status == Status::Complete {
                            "complete"
                        } else {
                            "truncated"
                        },
                        f.end.id(),
                        &f.sha256[..16],
                        f.file
                    );
                }
                let secs = rep.duration_ms as f64 / 1000.0;
                println!(
                    "{} files ({} complete) from {} in {:.1} s ({}/s); written to {}",
                    rep.files.len(),
                    rep.complete(),
                    mib(rep.scanned),
                    secs,
                    mib((rep.scanned as f64 / secs.max(0.001)) as u64),
                    rep.output
                );
            }
            if let Some(e) = v.get("history_error").and_then(|e| e.as_str()) {
                eprintln!("warning: {e}");
            }
            match rep.outcome {
                Outcome::Completed => {}
                Outcome::Cancelled => {
                    bail!("cancelled; files recovered so far are listed in the manifest")
                }
                _ => bail!("{}", rep.error.unwrap_or_default()),
            }
        }
    }
    Ok(())
}
