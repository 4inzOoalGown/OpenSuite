use anyhow::{anyhow, bail, Context};
use clap::{Parser, Subcommand};
use openbackup_core::crypto::KdfParams;
use openbackup_core::repo::Repo;
use openbackup_core::report::{self, Outcome, Progress, Report};
use openbackup_core::snapshot::Mode;
use openbackup_core::{
    backup, mib, prune, restore, service, stamp, verify, Conflict, Decision, Env, FreeSpace,
};
use serde_json::Value;
use std::collections::HashMap;
use std::io::{IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// Versioned, deduplicated and optionally encrypted backups
#[derive(Parser)]
#[command(name = "openbackup", version)]
struct Cli {
    /// Backup repository (destination folder)
    #[arg(long, short, env = "OPENBACKUP_REPO", global = true)]
    repo: Option<PathBuf>,
    /// File with the repository password (otherwise OPENBACKUP_PASSWORD or a prompt)
    #[arg(long, global = true)]
    password_file: Option<PathBuf>,
    /// Print the report as JSON
    #[arg(long, global = true)]
    json: bool,
    /// Folder for reports and history
    #[arg(long, env = "OPENBACKUP_DATA", hide = true, global = true)]
    data: Option<PathBuf>,
    #[arg(long, hide = true, global = true)]
    fake_free_space: Option<u64>,
    #[arg(long, hide = true, global = true)]
    pause_after_packs: Option<u64>,
    #[arg(long, hide = true, global = true)]
    pause_after_bytes: Option<u64>,
    #[arg(long, hide = true, global = true)]
    test_kdf: bool,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Create a new repository in an empty or new folder
    Init {
        /// Encrypt the repository (XChaCha20-Poly1305, key from the password with Argon2id)
        #[arg(long)]
        encrypt: bool,
    },
    /// Back up a folder
    Backup {
        source: PathBuf,
        /// Exclusion rule (glob), repeatable, for example --exclude '*.tmp' --exclude node_modules/
        #[arg(long, short)]
        exclude: Vec<String>,
        /// File with one exclusion rule per line
        #[arg(long)]
        exclude_file: Option<PathBuf>,
        /// Read every file again instead of trusting unchanged size and modification time
        #[arg(long)]
        full: bool,
        #[arg(long)]
        profile: Option<String>,
    },
    /// List snapshots
    Snapshots,
    /// List the contents of a snapshot folder
    Ls {
        snapshot: String,
        #[arg(default_value = "")]
        path: String,
    },
    /// Restore a snapshot or selected paths into a folder (existing files are never overwritten silently)
    Restore {
        snapshot: String,
        #[arg(long, short)]
        target: PathBuf,
        /// Restore only these paths (files or folders inside the snapshot), repeatable
        #[arg(long = "path")]
        paths: Vec<String>,
        /// What to do with files that already exist: skip (default), rename or ask
        #[arg(long, default_value = "skip")]
        conflict: String,
        /// Only show what would be restored and which files conflict
        #[arg(long)]
        dry_run: bool,
    },
    /// Re-read and re-hash every chunk and check all metadata
    Verify {
        #[arg(long = "snapshot")]
        snapshots: Vec<String>,
        /// Check metadata and the index only, without reading the data
        #[arg(long)]
        metadata_only: bool,
        /// Re-read only this percentage of the pack files, chosen at random (does not mark snapshots as verified)
        #[arg(long, value_parser = clap::value_parser!(u8).range(1..=100))]
        sample: Option<u8>,
    },
    /// Remove snapshots (the last verified snapshot is always kept)
    Forget {
        snapshots: Vec<String>,
        #[arg(long)]
        keep_last: Option<usize>,
    },
    /// Delete data no longer used by any snapshot
    Prune,
    /// List locks and remove stale ones after confirmation
    Unlock {
        /// Also remove locks that do not look stale
        #[arg(long)]
        all: bool,
        /// Remove without asking (check first that the listed processes no longer run)
        #[arg(long)]
        yes: bool,
    },
    /// Show repository information
    Info,
    /// Change the repository password
    Passwd,
    /// List earlier operations
    History,
    /// Print a saved report
    Report { id: String },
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
    base.join("OpenBackup")
}

static CANCEL: AtomicBool = AtomicBool::new(false);

fn pause(what: String) -> ! {
    eprintln!("paused {what}");
    loop {
        std::thread::sleep(Duration::from_secs(1));
    }
}

fn password(cli: &Cli, prompt: &str) -> anyhow::Result<String> {
    if let Some(f) = &cli.password_file {
        let s =
            std::fs::read_to_string(f).with_context(|| format!("cannot read {}", f.display()))?;
        return Ok(s.trim_end_matches(['\r', '\n']).to_string());
    }
    if let Ok(p) = std::env::var("OPENBACKUP_PASSWORD") {
        return Ok(p);
    }
    if !std::io::stdin().is_terminal() {
        bail!("this repository needs a password: use --password-file or OPENBACKUP_PASSWORD");
    }
    Ok(rpassword::prompt_password(prompt)?)
}

fn repo_path(cli: &Cli) -> anyhow::Result<PathBuf> {
    cli.repo
        .clone()
        .ok_or_else(|| anyhow!("choose a repository with --repo or OPENBACKUP_REPO"))
}

fn open(cli: &Cli) -> anyhow::Result<Repo> {
    let p = repo_path(cli)?;
    let c = openbackup_core::repo::read_config(&p).map_err(anyhow::Error::msg)?;
    let given = cli.password_file.is_some() || std::env::var_os("OPENBACKUP_PASSWORD").is_some();
    let pw = if c.encryption.is_some() || given {
        Some(password(cli, "Repository password: ")?)
    } else {
        None
    };
    Repo::open(&p, pw.as_deref()).map_err(anyhow::Error::msg)
}

fn progress_line(p: &Progress) {
    let pct = if p.bytes_total > 0 {
        p.bytes_done as f64 * 100.0 / p.bytes_total as f64
    } else {
        0.0
    };
    let speed = p.bytes_done as f64 / (p.elapsed_ms.max(1) as f64 / 1000.0);
    eprint!(
        "\r{} {}: {} of {} files, {} of {} ({pct:.1} %), {}/s, {} new   ",
        p.op,
        p.phase,
        p.files_done,
        p.files_total,
        mib(p.bytes_done),
        mib(p.bytes_total),
        mib(speed as u64),
        mib(p.new_bytes)
    );
    if p.done {
        eprintln!();
    }
}

fn finish(cli: &Cli, data: &Path, r: Report) -> anyhow::Result<()> {
    let v = service::finish(data, r);
    let r: Report = serde_json::from_value(v.clone())?;
    if cli.json {
        println!("{}", serde_json::to_string_pretty(&v)?);
    } else {
        print!("{}", r.text());
    }
    if let Some(e) = &r.history_error {
        eprintln!("warning: {e}");
    }
    match r.outcome {
        Outcome::Completed => Ok(()),
        Outcome::Warnings => std::process::exit(3),
        Outcome::Damaged => std::process::exit(4),
        Outcome::Cancelled => bail!("cancelled"),
        _ => bail!("{}", r.error.unwrap_or_default()),
    }
}

fn main() -> anyhow::Result<()> {
    openbackup_core::fault::from_env();
    let cli = Cli::parse();
    let data = cli.data.clone().unwrap_or_else(default_data);
    let fake = cli.fake_free_space;
    let fixed = move |_: &Path| Ok(fake.unwrap_or(0));
    let free: &FreeSpace = if fake.is_some() {
        &fixed
    } else {
        &openbackup_core::system_free
    };
    let tty = std::io::stderr().is_terminal();
    let mut tick = |p: &Progress| {
        if tty {
            progress_line(p)
        }
    };
    let kdf = if cli.test_kdf {
        KdfParams {
            m_cost: 256,
            t_cost: 1,
            p_cost: 1,
        }
    } else {
        KdfParams::default()
    };
    match &cli.cmd {
        Cmd::Ipc { cmd, args } => {
            let args: Value = serde_json::from_str(args).context("ipc arguments must be JSON")?;
            std::thread::spawn(|| {
                for line in std::io::stdin().lines().map_while(|l| l.ok()) {
                    if line.trim() == "cancel" {
                        CANCEL.store(true, Ordering::SeqCst);
                    }
                }
            });
            let out = match service::dispatch(&data, cmd, &args, &CANCEL, free, &mut |p| {
                eprintln!("{}", serde_json::json!({ "progress": p }))
            }) {
                Ok(v) => serde_json::json!({ "ok": v }),
                Err(e) => serde_json::json!({ "err": e }),
            };
            println!("{out}");
            return Ok(());
        }
        Cmd::History => {
            let h = report::history(&data).map_err(anyhow::Error::msg)?;
            if cli.json {
                println!("{}", serde_json::to_string_pretty(&h)?);
            }
            for e in h.iter().filter(|_| !cli.json) {
                println!(
                    "{}  {:<8} {:<9} {:>7.1} s  {}  {}",
                    stamp(e.at),
                    format!("{:?}", e.op).to_lowercase(),
                    format!("{:?}", e.outcome).to_lowercase(),
                    e.duration_ms as f64 / 1000.0,
                    e.id,
                    e.repo
                );
            }
            return Ok(());
        }
        Cmd::Report { id } => {
            let (r, t) = report::load(&data, id).map_err(anyhow::Error::msg)?;
            if cli.json {
                println!("{}", serde_json::to_string_pretty(&r)?);
            } else {
                print!("{t}");
            }
            return Ok(());
        }
        _ => {}
    }
    ctrlc::set_handler(|| CANCEL.store(true, Ordering::SeqCst))?;
    let mut env = Env {
        cancel: &CANCEL,
        free,
        progress: &mut tick,
    };
    match &cli.cmd {
        Cmd::Init { encrypt } => {
            let p = repo_path(&cli)?;
            let pw = if *encrypt {
                let a = password(&cli, "New repository password: ")?;
                if cli.password_file.is_none()
                    && std::env::var("OPENBACKUP_PASSWORD").is_err()
                    && a != rpassword::prompt_password("Repeat the password: ")?
                {
                    bail!("the passwords do not match");
                }
                Some(a)
            } else {
                None
            };
            let mut args = serde_json::json!({ "repo": p, "password": pw });
            if cli.test_kdf {
                args["kdf"] = serde_json::json!(kdf);
            }
            let v = service::dispatch(&data, "repo_init", &args, &CANCEL, free, &mut |_| {})
                .map_err(anyhow::Error::msg)?;
            println!(
                "created repository {} at {}{}",
                v["id"].as_str().unwrap_or(""),
                v["path"].as_str().unwrap_or(""),
                if *encrypt { " (encrypted)" } else { "" }
            );
        }
        Cmd::Backup {
            source,
            exclude,
            exclude_file,
            full,
            profile,
        } => {
            let repo = open(&cli)?;
            let mut o = backup::Options::new(source);
            o.excludes = exclude.clone();
            if let Some(f) = exclude_file {
                o.excludes.extend(
                    std::fs::read_to_string(f)
                        .with_context(|| format!("cannot read {}", f.display()))?
                        .lines()
                        .map(String::from),
                );
            }
            o.mode = if *full { Mode::Full } else { Mode::Incremental };
            o.profile = profile.clone();
            if let Some(n) = cli.pause_after_packs {
                o.faults.after_pack = Some(Box::new(move |k| {
                    if k >= n {
                        pause(format!("after {k} packs"))
                    }
                }));
            }
            let r = backup::backup(&repo, o, &mut env).map_err(anyhow::Error::msg)?;
            finish(&cli, &data, r)?;
        }
        Cmd::Snapshots => {
            let repo = open(&cli)?;
            let v = service::snapshots(&repo).map_err(anyhow::Error::msg)?;
            if cli.json {
                println!("{}", serde_json::to_string_pretty(&v)?);
            } else {
                for s in v.as_array().unwrap() {
                    if let Some(e) = s["error"].as_str() {
                        println!("{}  DAMAGED: {e}", &s["id"].as_str().unwrap()[..8]);
                        continue;
                    }
                    println!(
                        "{}  {}  {:>8} files  {:>11}  {:>11} new  {}{}  {}",
                        &s["id"].as_str().unwrap()[..8],
                        stamp(s["time"].as_i64().unwrap_or(0)),
                        s["summary"]["files"],
                        mib(s["summary"]["bytes"].as_u64().unwrap_or(0)),
                        mib(s["summary"]["new_bytes"].as_u64().unwrap_or(0)),
                        if s["verified"].is_null() {
                            "         "
                        } else {
                            "verified "
                        },
                        if s["protected"].as_bool() == Some(true) {
                            "kept"
                        } else {
                            "    "
                        },
                        s["source"].as_str().unwrap_or("")
                    );
                }
            }
        }
        Cmd::Ls { snapshot, path } => {
            let repo = open(&cli)?;
            let s = repo
                .load_snapshot(
                    &repo
                        .resolve_snapshot(snapshot)
                        .map_err(anyhow::Error::msg)?,
                )
                .map_err(anyhow::Error::msg)?;
            for c in openbackup_core::snapshot::children(&s.entries, path) {
                println!(
                    "{:<8} {:>14}  {}{}",
                    format!("{:?}", c.kind).to_lowercase(),
                    c.size,
                    c.path,
                    c.target.map(|t| format!(" -> {t}")).unwrap_or_default()
                );
            }
        }
        Cmd::Restore {
            snapshot,
            target,
            paths,
            conflict,
            dry_run,
        } => {
            let repo = open(&cli)?;
            let conflict = match conflict.as_str() {
                "skip" => Conflict::Skip,
                "rename" => Conflict::Rename,
                "ask" => Conflict::Ask,
                c => bail!("unknown conflict policy {c}; use skip, rename or ask"),
            };
            let mut o = restore::Options {
                snapshot: snapshot.clone(),
                target: target.clone(),
                paths: paths.clone(),
                conflict,
                decisions: HashMap::new(),
            };
            let plan = restore::plan(&repo, &o, free).map_err(anyhow::Error::msg)?;
            if *dry_run {
                println!("{}", serde_json::to_string_pretty(&plan)?);
                return Ok(());
            }
            if conflict == Conflict::Ask && plan.conflicts_total > 0 {
                if !std::io::stdin().is_terminal() {
                    bail!("--conflict ask needs a terminal; use skip or rename");
                }
                for c in &plan.conflicts {
                    eprint!(
                        "{} exists ({} bytes). [s]kip, [r]ename or [o]verwrite? ",
                        c.dest, c.existing_size
                    );
                    std::io::stderr().flush()?;
                    let mut l = String::new();
                    std::io::stdin().read_line(&mut l)?;
                    let d = match l.trim() {
                        "o" | "overwrite" => Decision::Overwrite,
                        "r" | "rename" => Decision::Rename,
                        _ => Decision::Skip,
                    };
                    o.decisions.insert(c.path.clone(), d);
                }
            }
            let mut hooks = restore::Hooks::default();
            if let Some(n) = cli.pause_after_bytes {
                hooks.after_bytes = Some(Box::new(move |b| {
                    if b >= n {
                        pause(format!("after {b} bytes"))
                    }
                }));
            }
            let r = restore::restore(&repo, o, &mut env, hooks).map_err(anyhow::Error::msg)?;
            finish(&cli, &data, r)?;
        }
        Cmd::Verify {
            snapshots,
            metadata_only,
            sample,
        } => {
            let repo = open(&cli)?;
            let r = verify::verify(
                &repo,
                &verify::Options {
                    snapshots: snapshots.clone(),
                    read_data: !metadata_only,
                    sample_percent: *sample,
                },
                &mut env,
            )
            .map_err(anyhow::Error::msg)?;
            finish(&cli, &data, r)?;
        }
        Cmd::Forget {
            snapshots,
            keep_last,
        } => {
            let repo = open(&cli)?;
            if snapshots.is_empty() && keep_last.is_none() {
                bail!("name snapshots to remove or use --keep-last");
            }
            let r = prune::forget(&repo, snapshots, *keep_last).map_err(anyhow::Error::msg)?;
            finish(&cli, &data, r)?;
        }
        Cmd::Prune => {
            let repo = open(&cli)?;
            let r = prune::prune(&repo, &mut env).map_err(anyhow::Error::msg)?;
            finish(&cli, &data, r)?;
        }
        Cmd::Unlock { all, yes } => {
            let repo = open(&cli)?;
            let locks = repo.locks();
            if locks.is_empty() {
                println!("no locks");
                return Ok(());
            }
            for l in &locks {
                println!(
                    "{} {} lock of process {} on {} since {}, last sign of life {}",
                    if l.stale { "STALE " } else { "active" },
                    if l.exclusive { "exclusive" } else { "shared" },
                    l.pid,
                    l.host,
                    stamp(l.time),
                    stamp(l.heartbeat)
                );
            }
            let pick: Vec<String> = locks
                .iter()
                .filter(|l| l.stale || *all)
                .map(|l| l.file.clone())
                .collect();
            if pick.is_empty() {
                println!("no stale locks; locks that look active are only removed with --all");
                return Ok(());
            }
            if !yes {
                if !std::io::stdin().is_terminal() {
                    bail!("removing locks needs a confirmation: check that the processes above no longer run, then run again with --yes");
                }
                eprint!(
                    "Remove {} lock(s)? Only do this if the processes above no longer run. [y/N] ",
                    pick.len()
                );
                std::io::stderr().flush()?;
                let mut l = String::new();
                std::io::stdin().read_line(&mut l)?;
                if !matches!(l.trim(), "y" | "Y" | "yes") {
                    bail!("nothing removed");
                }
            }
            let n = repo.break_locks(&pick, *all).map_err(anyhow::Error::msg)?;
            println!("removed {n} locks");
        }
        Cmd::Info => {
            let v = service::repo_info(&repo_path(&cli)?, free).map_err(anyhow::Error::msg)?;
            println!("{}", serde_json::to_string_pretty(&v)?);
        }
        Cmd::Passwd => {
            let mut repo = open(&cli)?;
            let old = password(&cli, "Current password: ")?;
            let new = rpassword::prompt_password("New password: ")?;
            if new != rpassword::prompt_password("Repeat the new password: ")? {
                bail!("the passwords do not match");
            }
            repo.change_password(&old, &new)
                .map_err(anyhow::Error::msg)?;
            println!("password changed");
        }
        Cmd::Ipc { .. } | Cmd::History | Cmd::Report { .. } => unreachable!(),
    }
    Ok(())
}
