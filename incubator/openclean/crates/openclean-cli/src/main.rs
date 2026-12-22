use anyhow::{bail, Context};
use clap::{Parser, Subcommand};
use openclean_core::{disk, service, DiskTree, Level, Options};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Parser)]
#[command(
    name = "openclean",
    version,
    about = "Storage analysis and recoverable cleaning"
)]
struct Cli {
    #[arg(long, env = "OPENCLEAN_DATA", global = true)]
    data: Option<PathBuf>,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Analyse temporary files, caches, large files and duplicates (read-only)
    Analyze {
        #[arg(long)]
        no_temp: bool,
        #[arg(long)]
        no_cache: bool,
        /// Temporary folders to inspect instead of the defaults
        #[arg(long = "temp-dir")]
        temp_dirs: Vec<String>,
        /// Cache folders to inspect instead of the defaults
        #[arg(long = "cache-dir")]
        cache_dirs: Vec<String>,
        #[arg(long, default_value_t = 2)]
        temp_age_days: u32,
        /// Folders to search for large files
        #[arg(long = "large")]
        large: Vec<String>,
        #[arg(long, default_value_t = 256)]
        large_min_mib: u64,
        /// Folders to search for duplicate files
        #[arg(long = "dupes")]
        dupes: Vec<String>,
        #[arg(long, default_value_t = 1024)]
        dupe_min_kib: u64,
        #[arg(long = "exclude")]
        excludes: Vec<String>,
        #[arg(long)]
        json: bool,
    },
    /// Show the items of the last analysis
    Items {
        #[arg(long)]
        category: Option<String>,
    },
    /// Move selected items of the last analysis into the quarantine
    Clean {
        items: Vec<u64>,
        #[arg(long)]
        yes: bool,
        /// Also move items on network or user-space (FUSE) file systems
        #[arg(long)]
        allow_network: bool,
    },
    /// List quarantine batches
    Quarantine,
    /// Move a quarantine batch back to its original locations (also resumes an interrupted restore)
    Restore {
        batch: String,
        /// Undo an interrupted restore: move the items it already restored back into the quarantine
        #[arg(long)]
        rollback: bool,
    },
    /// Permanently delete a quarantine batch
    Purge {
        batch: String,
        #[arg(long)]
        yes: bool,
        /// Delete even if items no longer match their record in the quarantine
        #[arg(long)]
        even_if_changed: bool,
    },
    /// Check the quarantine copies against their records (re-hashes copies)
    Verify {
        batch: Option<String>,
    },
    History,
    /// Show the size of the quarantine, free space and limits
    Usage,
    /// Show what takes up space below a folder or drive (only measures; nothing can be cleaned from here)
    UsageTree {
        folder: PathBuf,
        /// Entries to show
        #[arg(long, default_value_t = 20)]
        top: usize,
        /// Largest files to show (at most 100)
        #[arg(long, default_value_t = 10)]
        largest: usize,
        #[arg(long)]
        json: bool,
    },
    /// Show or change the quarantine limit and the free-space margin
    Settings {
        /// Largest total size of the quarantine in MiB
        #[arg(long)]
        limit_mib: Option<u64>,
        /// Remove the quarantine limit
        #[arg(long, conflicts_with = "limit_mib")]
        no_limit: bool,
        /// Free space in MiB that must remain on the quarantine volume after a copy
        #[arg(long)]
        margin_mib: Option<u64>,
    },
    #[command(hide = true)]
    Ipc {
        cmd: String,
        #[arg(default_value = "{}")]
        args: String,
    },
}

fn main() {
    if let Err(e) = run(Cli::parse()) {
        eprintln!("error: {e:#}");
        std::process::exit(1);
    }
}

fn mib(b: u64) -> String {
    format!("{:.1} MiB", b as f64 / 1048576.0)
}

fn print_usage(u: &openclean_core::Usage) {
    println!("quarantine {}", u.path);
    println!(
        "held: {} items in {} batches, {}{}",
        u.items,
        u.batches,
        mib(u.bytes),
        if u.attention > 0 {
            format!(", {} need attention", u.attention)
        } else {
            String::new()
        }
    );
    println!(
        "free on the quarantine volume: {}",
        u.free.map(mib).unwrap_or_else(|| "unknown".into())
    );
    println!(
        "limit: {}",
        u.limit.map(mib).unwrap_or_else(|| "none".into())
    );
    println!("free-space margin: {}", mib(u.margin));
}

fn print_tree(t: &DiskTree, l: &Level, largest: usize) {
    let s = &t.scan;
    println!("{}", s.root);
    println!(
        "{} in {} files and {} folders (file sizes, not space on disk), {} ms",
        mib(s.bytes),
        s.files,
        s.folders,
        s.duration_ms
    );
    let row = |bytes: u64, files: u64, name: &str| {
        let share = bytes as f64 * 100.0 / l.bytes.max(1) as f64;
        println!("{:>14} {share:>5.1}% {files:>9} files  {name}", mib(bytes));
    };
    for e in &l.entries {
        let end = if e.folder.is_some() {
            std::path::MAIN_SEPARATOR_STR
        } else {
            ""
        };
        let mut notes = String::new();
        if e.linked {
            notes += " (hard link, counted elsewhere)";
        }
        if e.missed > 0 {
            notes += &format!(" (not measured below: {})", e.missed);
        }
        row(e.bytes, e.files, &format!("{}{end}{notes}", e.name));
    }
    if let Some(r) = &l.more {
        row(r.bytes, r.files, &format!("{} smaller entries", r.count));
    }
    if let Some(r) = &l.folded {
        row(
            r.bytes,
            r.files,
            &format!("{} folders not broken down", r.count),
        );
    }
    if let Some(p) = &l.problem {
        println!("files of this folder not listed: {p}");
    }
    if largest > 0 && !s.largest.is_empty() {
        println!("largest files:");
        for f in s.largest.iter().take(largest) {
            println!("{:>14}  {}", mib(f.bytes), f.path);
        }
    }
    println!("file types:");
    for k in &s.types {
        let name = format!("{:?}", k.kind).to_lowercase();
        println!("{:>14} {:>9} files  {name}", mib(k.bytes), k.files);
    }
    println!(
        "not measured: {} unreadable, {} on other volumes, {} beyond the limits",
        s.unreadable, s.volumes, s.limited
    );
    for n in &s.notes {
        println!("  {}: {}", n.path, n.reason);
    }
    let all = s.unreadable + s.volumes + s.limited;
    if all > s.notes.len() as u64 {
        println!("  and {} more", all - s.notes.len() as u64);
    }
    println!(
        "not counted: {} links, {} special files, {} online-only files ({}), {} further names of hard-linked files ({})",
        s.links,
        s.special,
        s.placeholders,
        mib(s.placeholder_bytes),
        s.hard_links,
        mib(s.hard_link_bytes)
    );
    if s.hard_links_over {
        println!("too many hard links to follow: some files are counted more than once");
    }
}

fn default_data() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .or_else(|| std::env::var_os("XDG_DATA_HOME"))
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("OpenClean")
}

fn notice_interrupted(data: &std::path::Path) {
    if let Ok(st) = service::status(data) {
        for i in st.interrupted {
            eprintln!(
                "note: the restore of batch {} was interrupted ({} restored, {} still in the quarantine). Resume it with `openclean restore {}` or undo it with `openclean restore {} --rollback`",
                i.batch, i.restored, i.remaining, i.batch, i.batch
            );
        }
    }
}

fn run(cli: Cli) -> anyhow::Result<()> {
    let data = cli.data.unwrap_or_else(default_data);
    let data = data.as_path();
    let never = AtomicBool::new(false);
    if !matches!(
        cli.cmd,
        Cmd::Ipc { .. } | Cmd::Restore { .. } | Cmd::UsageTree { .. }
    ) {
        notice_interrupted(data);
    }
    match cli.cmd {
        Cmd::Analyze {
            no_temp,
            no_cache,
            temp_dirs,
            cache_dirs,
            temp_age_days,
            large,
            large_min_mib,
            dupes,
            dupe_min_kib,
            excludes,
            json,
        } => {
            let mut o = Options {
                temp: !no_temp,
                cache: !no_cache,
                temp_min_age_days: temp_age_days,
                large_roots: large,
                large_min: large_min_mib << 20,
                dupe_roots: dupes,
                dupe_min: dupe_min_kib << 10,
                excludes,
                ..Options::default()
            };
            if !temp_dirs.is_empty() {
                o.temp_dirs = temp_dirs;
            }
            if !cache_dirs.is_empty() {
                o.cache_dirs = cache_dirs;
            }
            let a = service::run_analysis(data, &o, &never, &mut |_, _| {})?;
            if json {
                println!("{}", serde_json::to_string_pretty(&a)?);
                return Ok(());
            }
            println!("analysis {} in {} ms", a.id, a.duration_ms);
            for s in &a.summary {
                println!(
                    "{:<10} {:>6} items {:>12}  reclaimable {:>12}",
                    format!("{:?}", s.category),
                    s.count,
                    mib(s.bytes),
                    mib(s.reclaimable)
                );
            }
            println!(
                "skipped: {} protected, {} unreadable",
                a.protected_skipped, a.unreadable
            );
        }
        Cmd::Items { category } => {
            let a = service::status(data)?.analysis.context("no analysis yet")?;
            for i in &a.items {
                let c = format!("{:?}", i.category).to_lowercase();
                if category.as_deref().is_some_and(|w| w.to_lowercase() != c) {
                    continue;
                }
                let g = i.group.map(|g| format!(" group {g}")).unwrap_or_default();
                let k = format!("{:?}", i.kind).to_lowercase();
                let r = if i.recommended { "*" } else { " " };
                println!(
                    "{:>5}{} {:<9} {:<10} {:>12}  {}{}",
                    i.id,
                    r,
                    c,
                    k,
                    mib(i.size),
                    i.path,
                    g
                );
            }
        }
        Cmd::Clean {
            items,
            yes,
            allow_network,
        } => {
            let a = service::status(data)?.analysis.context("no analysis yet")?;
            if items.is_empty() {
                bail!("name the item numbers to clean (see `openclean items`)");
            }
            if !yes {
                let bytes: u64 = a
                    .items
                    .iter()
                    .filter(|i| items.contains(&i.id))
                    .map(|i| i.size)
                    .sum();
                bail!(
                    "this moves {} items ({}) into the quarantine; repeat with --yes to confirm",
                    items.len(),
                    mib(bytes)
                );
            }
            let confirm = openclean_core::Confirm {
                network: allow_network,
            };
            let r = service::clean(data, &a.id, &items, &confirm, &never, &mut |_, _| {})?;
            println!(
                "moved {} of {} selected items ({} of {}) into batch {}",
                r.moved,
                r.selected,
                mib(r.bytes),
                mib(r.selected_bytes),
                r.batch.unwrap_or_else(|| "-".into())
            );
            println!(
                "same volume {}, copied from other volumes {}, recoverable by deleting the batch about {}",
                mib(r.same_volume_bytes),
                mib(r.other_volume_bytes),
                mib(r.reclaimable_after_purge)
            );
            for f in r.failed {
                println!("skipped {}: {}", f.path, f.reason);
            }
        }
        Cmd::Quarantine => {
            for b in service::status(data)?.batches {
                println!(
                    "{}  {:>4} items  {:>12}",
                    b.id,
                    b.entries.iter().filter(|e| e.held()).count(),
                    mib(b.bytes())
                );
            }
        }
        Cmd::Restore { batch, rollback } => {
            if rollback {
                let r = service::rollback_restore(data, &batch)?;
                println!(
                    "moved {} restored items ({}) back into the quarantine",
                    r.moved,
                    mib(r.bytes)
                );
                for f in r.failed {
                    println!("left in place {}: {}", f.path, f.reason);
                }
            } else {
                let r = service::restore(data, &batch)?;
                println!("restored {} items ({})", r.moved, mib(r.bytes));
                for f in r.failed {
                    println!("not restored {}: {}", f.path, f.reason);
                }
            }
        }
        Cmd::Verify { batch } => {
            let r = service::verify(data, batch.as_deref())?;
            println!(
                "checked {} items: {} match their record, {} changed, {} without a record",
                r.checked,
                r.ok,
                r.damaged.len(),
                r.unverifiable.len()
            );
            for f in &r.damaged {
                println!("changed {}: {}", f.path, f.reason);
            }
            for f in &r.unverifiable {
                println!("not verifiable {}: {}", f.path, f.reason);
            }
            if !r.damaged.is_empty() {
                bail!("{} items in the quarantine changed", r.damaged.len());
            }
        }
        Cmd::Purge {
            batch,
            yes,
            even_if_changed,
        } => {
            if !yes {
                bail!("purging deletes batch {batch} permanently; repeat with --yes to confirm");
            }
            let r = service::purge(data, &batch, even_if_changed)?;
            println!(
                "verified before deletion: {} items, {} without a record, {} changed",
                r.verified, r.unverifiable, r.changed
            );
            println!(
                "deleted {} items ({}); estimated space recovered {}",
                r.items,
                mib(r.bytes),
                mib(r.reclaimable)
            );
            if let (Some(a), Some(b)) = (r.free_before, r.free_after) {
                println!(
                    "free space on the data volume before {} after {}",
                    mib(a),
                    mib(b)
                );
            }
        }
        Cmd::History => {
            for h in service::status(data)?.history {
                println!(
                    "{} {:<8} {} {:>4} items {:>12} {} failed",
                    h.at,
                    h.action,
                    h.batch,
                    h.items,
                    mib(h.bytes),
                    h.failed
                );
            }
        }
        Cmd::Usage => print_usage(&service::usage(data)?),
        Cmd::UsageTree {
            folder,
            top,
            largest,
            json,
        } => {
            let root = std::path::absolute(&folder)?;
            let t = disk::scan(&root, &never, &mut |_, _| {})?;
            let l = t.level(0, top)?;
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(
                        &serde_json::json!({ "scan": t.scan, "level": l })
                    )?
                );
            } else {
                print_tree(&t, &l, largest);
            }
        }
        Cmd::Settings {
            limit_mib,
            no_limit,
            margin_mib,
        } => {
            let mut s = service::status(data)?.settings;
            if limit_mib.is_some() || no_limit || margin_mib.is_some() {
                if let Some(l) = limit_mib {
                    s.quarantine_limit = Some(l << 20);
                }
                if no_limit {
                    s.quarantine_limit = None;
                }
                if let Some(m) = margin_mib {
                    s.free_margin = m << 20;
                }
                print_usage(&service::set_settings(data, &s)?);
            } else {
                print_usage(&service::usage(data)?);
            }
        }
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
            let out = match service::dispatch(data, &cmd, &args, &CANCEL, &mut |p| eprintln!("{p}"))
            {
                Ok(v) => serde_json::json!({ "ok": v }),
                Err(e) => serde_json::json!({ "err": e.to_string() }),
            };
            println!("{out}");
        }
    }
    Ok(())
}
