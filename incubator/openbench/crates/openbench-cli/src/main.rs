use anyhow::{anyhow, bail, Context};
use clap::{Parser, Subcommand, ValueEnum};
use openbench_core::run::{Config, Profile, TestStatus};
use openbench_core::service::{self, Env};
use openbench_core::storage::StorageConfig;
use openbench_core::{compare, history, stamp, Category, RunResult, TestId};
use serde_json::json;
use std::io::IsTerminal;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

/// Repeatable CPU, memory and storage benchmarks
#[derive(Parser)]
#[command(name = "openbench", version)]
struct Cli {
    /// Folder for the result history
    #[arg(long, env = "OPENBENCH_DATA", hide = true, global = true)]
    data: Option<PathBuf>,
    /// Simulated CPU temperature in °C (tests)
    #[arg(long, hide = true, global = true)]
    fake_temp: Option<f32>,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Clone, Copy, ValueEnum)]
enum ProfileArg {
    Quick,
    Standard,
}

#[derive(Clone, Copy, ValueEnum)]
enum Format {
    Json,
    Csv,
}

#[derive(Subcommand)]
enum Cmd {
    /// Show the hardware inventory
    Info {
        /// Also describe the drive that holds this folder
        #[arg(long)]
        folder: Option<PathBuf>,
        #[arg(long)]
        json: bool,
    },
    /// List the tests and their fixed work
    Tests,
    /// Run benchmarks and save the result in the history
    Run {
        #[arg(long, value_enum, default_value = "quick")]
        profile: ProfileArg,
        /// Comma separated test ids (see `openbench tests`), or cpu, memory, storage
        #[arg(long, value_delimiter = ',')]
        tests: Vec<String>,
        /// Repetitions per test
        #[arg(long)]
        reps: Option<u32>,
        /// Threads for the multi-core and *_mt memory tests (0 = all logical threads)
        #[arg(long)]
        threads: Option<usize>,
        /// Memory test buffer in MiB
        #[arg(long)]
        memory_mib: Option<u64>,
        /// Folder for the temporary storage test file (enables the storage tests)
        #[arg(long)]
        folder: Option<PathBuf>,
        /// Storage test file size in MiB
        #[arg(long)]
        file_mib: Option<u64>,
        /// Seconds per random I/O repetition
        #[arg(long)]
        duration: Option<f64>,
        /// Use the OS cache for storage tests instead of direct I/O
        #[arg(long)]
        no_direct: bool,
        /// Skip the untimed warm-up run of CPU and memory tests
        #[arg(long)]
        no_warmup: bool,
        /// Stop when the CPU temperature exceeds this value in °C (if readable)
        #[arg(long)]
        temp_limit: Option<f32>,
        #[arg(long)]
        label: Option<String>,
        #[arg(long)]
        json: bool,
        #[arg(long, hide = true)]
        work_divisor: Option<u32>,
    },
    /// List saved runs
    History {
        #[arg(long)]
        json: bool,
    },
    /// Show a saved run
    Show {
        id: String,
        #[arg(long)]
        json: bool,
    },
    /// Compare saved runs (OTHER against BASE); each side may list several ids separated by commas
    Compare {
        base: String,
        other: String,
        #[arg(long)]
        json: bool,
    },
    /// Export saved runs as CSV or JSON
    Export {
        #[arg(required = true)]
        ids: Vec<String>,
        #[arg(long, value_enum, default_value = "json")]
        format: Format,
        #[arg(long, short)]
        out: PathBuf,
        /// Replace an existing file
        #[arg(long)]
        force: bool,
    },
    /// Delete a saved run
    Delete { id: String },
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
    base.join("OpenBench")
}

static CANCEL: AtomicBool = AtomicBool::new(false);

fn fmt(v: f64) -> String {
    let a = v.abs();
    if a >= 1000.0 {
        format!("{v:.0}")
    } else if a >= 100.0 {
        format!("{v:.1}")
    } else if a >= 10.0 {
        format!("{v:.2}")
    } else {
        format!("{v:.3}")
    }
}

fn mib(b: u64) -> String {
    format!("{:.1} GiB", b as f64 / (1u64 << 30) as f64)
}

fn print_run(r: &RunResult) {
    let s = &r.system;
    println!(
        "OpenBench {} ({} build), methodology {}",
        r.app_version, r.build, r.methodology_version
    );
    println!(
        "run {}  {}  profile {:?}, {} repetitions, warm-up {}",
        r.id,
        stamp(r.started),
        r.config.profile,
        r.config.repetitions,
        if r.config.warmup { "on" } else { "off" }
    );
    println!(
        "CPU {} ({} cores, {} threads{}), RAM {}, {} {} ({}), kernel {}",
        s.cpu_model,
        s.physical_cores
            .map(|c| c.to_string())
            .unwrap_or_else(|| "?".into()),
        s.logical_threads,
        if s.virtualized == Some(true) {
            ", virtual machine"
        } else {
            ""
        },
        mib(s.ram_total),
        s.os_name,
        s.os_version,
        r.target,
        s.kernel
    );
    match (r.thermal.start_c, r.thermal.max_c) {
        (Some(a), Some(m)) => println!(
            "CPU temperature {a:.1} °C at start, {m:.1} °C max (limit {} °C)",
            r.thermal.limit_c
        ),
        _ => println!(
            "CPU temperature: unavailable ({})",
            r.thermal.note.clone().unwrap_or_default()
        ),
    }
    if let Some(st) = &r.storage {
        let io = st
            .io
            .as_ref()
            .map(|i| format!("{:?} ({})", i.mode, i.method).to_lowercase())
            .unwrap_or_else(|| "-".into());
        let t = st.target.as_ref();
        println!(
            "storage: {} MiB test file in {} [{} {} {}], {} s per random repetition, I/O {}{}",
            st.file_mib,
            st.folder,
            t.and_then(|t| t.device.clone()).unwrap_or_default(),
            t.and_then(|t| t.file_system.clone()).unwrap_or_default(),
            t.map(|t| t.kind.clone()).unwrap_or_default(),
            st.random_seconds,
            io,
            st.io
                .as_ref()
                .and_then(|i| i.note.clone())
                .map(|n| format!(" - {n}"))
                .unwrap_or_default()
        );
        println!(
            "test file {}",
            if st.removed { "deleted" } else { "NOT deleted" }
        );
    }
    println!();
    println!(
        "{:<22} {:>3} {:>8} {:>11} {:>11} {:>11} {:>9} {:>6}  notes",
        "test", "thr", "unit", "mean", "min", "max", "stdev", "CV%"
    );
    for t in &r.tests {
        let mut notes = vec![];
        if let Some(l) = &t.latency {
            notes.push(format!(
                "p50 {:.1} µs, p95 {:.1} µs, p99 {:.1} µs",
                l.p50_us, l.p95_us, l.p99_us
            ));
        }
        let mbs: Vec<f64> = t.samples.iter().filter_map(|s| s.mb_s).collect();
        if !mbs.is_empty() {
            notes.push(format!(
                "{:.1} MB/s",
                mbs.iter().sum::<f64>() / mbs.len() as f64
            ));
        }
        if t.io
            .as_ref()
            .is_some_and(|i| i.mode == openbench_core::storage::IoMode::Cached)
        {
            notes.push("may include OS cache".into());
        }
        if t.status != TestStatus::Completed {
            notes.push(
                format!("{:?}: {}", t.status, t.error.clone().unwrap_or_default()).to_lowercase(),
            );
        }
        match &t.stats {
            Some(st) => println!(
                "{:<22} {:>3} {:>8} {:>11} {:>11} {:>11} {:>9} {:>6.2}  {}",
                t.id.id(),
                t.threads,
                t.unit,
                fmt(st.mean),
                fmt(st.min),
                fmt(st.max),
                fmt(st.stdev),
                st.cv_percent,
                notes.join("; ")
            ),
            None => println!(
                "{:<22} {:>3} {:>8} {:>11}  {}",
                t.id.id(),
                t.threads,
                t.unit,
                "-",
                notes.join("; ")
            ),
        }
    }
    println!();
    println!(
        "{:?} in {:.1} s{}",
        r.outcome,
        r.duration_ms as f64 / 1000.0,
        r.error
            .as_ref()
            .map(|e| format!(": {e}"))
            .unwrap_or_default()
    );
}

fn select(tests: &[String], profile: &[TestId]) -> anyhow::Result<Vec<TestId>> {
    if tests.is_empty() {
        return Ok(profile.to_vec());
    }
    let mut out = vec![];
    for t in tests {
        let cat = match t.as_str() {
            "cpu" => Some(Category::Cpu),
            "memory" => Some(Category::Memory),
            "storage" => Some(Category::Storage),
            _ => None,
        };
        match cat {
            Some(c) => out.extend(profile.iter().filter(|x| x.category() == c)),
            None => out.push(
                TestId::parse(t)
                    .ok_or_else(|| anyhow!("unknown test {t} (see `openbench tests`)"))?,
            ),
        }
    }
    Ok(out)
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    let data = cli.data.clone().unwrap_or_else(default_data);
    let env = Env::new(data.clone()).with_temp(cli.fake_temp);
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
            let out = match service::dispatch(&env, &cmd, &args, &CANCEL, &mut |p| {
                eprintln!("{}", json!({ "progress": p }))
            }) {
                Ok(v) => json!({ "ok": v }),
                Err(e) => json!({ "err": e }),
            };
            println!("{out}");
        }
        Cmd::Info { folder, json } => {
            let v = service::dispatch(
                &env,
                "system_info",
                &json!({ "folder": folder }),
                &CANCEL,
                &mut |_| {},
            )
            .map_err(anyhow::Error::msg)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&v)?);
            } else {
                let i: openbench_core::system::Inventory = serde_json::from_value(v)?;
                println!("CPU            {} ({})", i.cpu_model, i.cpu_vendor);
                println!(
                    "cores/threads  {} / {}",
                    i.physical_cores
                        .map(|c| c.to_string())
                        .unwrap_or_else(|| "unavailable".into()),
                    i.logical_threads
                );
                println!(
                    "frequency      {}",
                    i.cpu_mhz
                        .map(|m| format!("{m} MHz (reported)"))
                        .unwrap_or_else(|| "unavailable".into())
                );
                println!(
                    "memory         {} total, {} available",
                    mib(i.ram_total),
                    mib(i.ram_available)
                );
                println!(
                    "OS             {} {} ({}), kernel {}",
                    i.os_name, i.os_version, i.arch, i.kernel
                );
                println!(
                    "virtual        {}",
                    i.virtualized
                        .map(|v| if v {
                            "yes (hypervisor flag)"
                        } else {
                            "no hypervisor flag"
                        }
                        .to_string())
                        .unwrap_or_else(|| "unknown".into())
                );
                println!(
                    "CPU temp       {}",
                    i.cpu_temp_c
                        .map(|c| format!(
                            "{c:.1} °C ({})",
                            i.cpu_temp_sensor.clone().unwrap_or_default()
                        ))
                        .unwrap_or_else(|| format!(
                            "unavailable: {}",
                            i.cpu_temp_note.clone().unwrap_or_default()
                        ))
                );
                if let Some(s) = i.storage {
                    println!(
                        "storage        {} on {} ({}, {}, {}), {} free",
                        s.folder,
                        s.mount_point.unwrap_or_default(),
                        s.device.unwrap_or_default(),
                        s.file_system.unwrap_or_default(),
                        s.kind,
                        s.available.map(mib).unwrap_or_else(|| "?".into())
                    );
                }
            }
        }
        Cmd::Tests => {
            let mut c = Config::quick();
            let (fm, ds) = Config::storage_defaults(Profile::Quick);
            c.storage = Some(StorageConfig {
                folder: PathBuf::from("."),
                file_mib: fm,
                random_seconds: ds,
                direct: true,
                fail_after_ops: None,
            });
            for t in TestId::ALL {
                let w = openbench_core::run::work_text(t, &c);
                let note = if t.in_quick() { "" } else { " [not in quick]" };
                println!("{:<22} {:<8} {}{note}", t.id(), t.unit(), w);
            }
        }
        Cmd::Run {
            profile,
            tests,
            reps,
            threads,
            memory_mib,
            folder,
            file_mib,
            duration,
            no_direct,
            no_warmup,
            temp_limit,
            label,
            json,
            work_divisor,
        } => {
            let base = match profile {
                ProfileArg::Quick => Config::quick(),
                ProfileArg::Standard => Config::standard(),
            };
            let mut c = base.clone();
            c.tests = select(&tests, &base.tests)?;
            if folder.is_none() {
                if !tests.is_empty() && c.tests.iter().any(|t| t.category() == Category::Storage) {
                    bail!("storage tests need --folder");
                }
                c.tests.retain(|t| t.category() != Category::Storage);
            }
            let (fm, ds) = Config::storage_defaults(base.profile);
            c.storage = folder.map(|f| StorageConfig {
                folder: f,
                file_mib: file_mib.unwrap_or(fm),
                random_seconds: duration.unwrap_or(ds),
                direct: !no_direct,
                fail_after_ops: None,
            });
            if let Some(r) = reps {
                c.repetitions = r;
            }
            if let Some(t) = threads {
                c.threads = t;
            }
            if let Some(m) = memory_mib {
                c.memory_mib = m;
            }
            if no_warmup {
                c.warmup = false;
            }
            if let Some(t) = temp_limit {
                c.temp_limit_c = t;
            }
            if let Some(d) = work_divisor {
                c.work_divisor = d;
            }
            let custom = c.repetitions != base.repetitions
                || c.threads != base.threads
                || c.memory_mib != base.memory_mib
                || c.warmup != base.warmup
                || c.temp_limit_c != base.temp_limit_c
                || c.work_divisor != base.work_divisor
                || c.tests.iter().any(|t| !base.tests.contains(t))
                || file_mib.is_some()
                || duration.is_some()
                || no_direct;
            if custom {
                c.profile = Profile::Custom;
            }
            ctrlc::set_handler(|| CANCEL.store(true, Ordering::SeqCst))?;
            let tty = std::io::stderr().is_terminal();
            let v = service::run(
                &env,
                &json!({ "config": c, "label": label }),
                &CANCEL,
                &mut |p| {
                    if tty {
                        let name = p.test.map(|t| t.id()).unwrap_or_default();
                        eprint!(
                            "\r{:>5.1} %  {:<22} {:?} {}/{}            ",
                            p.fraction * 100.0,
                            name,
                            p.phase,
                            (p.rep + 1).min(p.reps),
                            p.reps
                        );
                        if p.done {
                            eprintln!();
                        }
                    }
                },
            )
            .map_err(anyhow::Error::msg)?;
            let r: RunResult = serde_json::from_value(v.clone())?;
            if json {
                println!("{}", serde_json::to_string_pretty(&v)?);
            } else {
                print_run(&r);
            }
            if let Some(e) = v.get("history_error").and_then(|e| e.as_str()) {
                eprintln!("warning: {e}");
            }
            match r.outcome {
                openbench_core::Outcome::Completed => {}
                o => bail!("{o:?}: {}", r.error.unwrap_or_default()),
            }
        }
        Cmd::History { json } => {
            let h = history::list(&data).map_err(anyhow::Error::msg)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&h)?);
            } else {
                for s in h {
                    println!(
                        "{}  {}  {:<9} {:<12} {:>2} tests ×{}  {:>6.1} s  {}  {}",
                        s.id,
                        stamp(s.started),
                        format!("{:?}", s.profile).to_lowercase(),
                        format!("{:?}", s.outcome).to_lowercase(),
                        s.tests,
                        s.repetitions,
                        s.duration_ms as f64 / 1000.0,
                        s.cpu_model,
                        s.label.unwrap_or_default()
                    );
                }
            }
        }
        Cmd::Show { id, json } => {
            let r = history::load(&data, &id).map_err(anyhow::Error::msg)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&r)?);
            } else {
                print_run(&r);
            }
        }
        Cmd::Compare { base, other, json } => {
            let ids = |v: &str| -> Vec<String> {
                v.split(',')
                    .map(|x| x.trim().to_string())
                    .filter(|x| !x.is_empty())
                    .collect()
            };
            let load = |v: &str| -> anyhow::Result<Vec<RunResult>> {
                let v = ids(v);
                if v.is_empty() {
                    bail!("choose at least one run per side");
                }
                v.iter()
                    .map(|id| history::load(&data, id).map_err(anyhow::Error::msg))
                    .collect()
            };
            let (a, b) = (load(&base)?, load(&other)?);
            let c =
                compare::compare_sets(&a.iter().collect::<Vec<_>>(), &b.iter().collect::<Vec<_>>());
            if json {
                println!("{}", serde_json::to_string_pretty(&c)?);
            } else {
                for w in &c.warnings {
                    println!("note: {} differs: {} / {}", w.code, w.base, w.other);
                }
                println!(
                    "rule {}: at least {} samples per side; better/worse only if the {} % confidence interval (Welch) of the difference lies beyond ±{} % and the interquartile ranges do not overlap",
                    c.rule.version, c.rule.min_samples, c.rule.confidence_percent, c.rule.min_effect_percent
                );
                println!(
                    "{:<22} {:>8} {:>11} {:>11} {:>9} {:>19} {:>11} {:>7}  verdict",
                    "test", "unit", "base", "other", "delta %", "95% CI %", "basis", "n"
                );
                for r in &c.rows {
                    let m = |s: &Option<openbench_core::stats::Stats>| {
                        s.as_ref()
                            .map(|s| fmt(s.mean))
                            .unwrap_or_else(|| "-".into())
                    };
                    let n = |s: &Option<openbench_core::stats::Stats>| {
                        s.as_ref()
                            .map(|s| s.n.to_string())
                            .unwrap_or_else(|| "-".into())
                    };
                    println!(
                        "{:<22} {:>8} {:>11} {:>11} {:>9} {:>19} {:>11} {:>7}  {:?}",
                        r.id.id(),
                        r.unit,
                        m(&r.base),
                        m(&r.other),
                        r.delta_percent
                            .map(|d| format!("{d:+.2}"))
                            .unwrap_or_else(|| "-".into()),
                        r.ci_percent
                            .map(|[a, b]| format!("{a:+.1} … {b:+.1}"))
                            .unwrap_or_else(|| "-".into()),
                        r.basis
                            .map(|b| format!("{b:?}").to_lowercase())
                            .unwrap_or_else(|| "-".into()),
                        format!("{}/{}", n(&r.base), n(&r.other)),
                        r.verdict
                    );
                }
                if c.rows
                    .iter()
                    .any(|r| r.basis == Some(compare::Basis::Repetitions))
                {
                    println!("basis repetitions: between-run variation is not measured; give at least {} runs per side (comma-separated ids) for a run-level comparison", c.rule.min_samples);
                }
            }
        }
        Cmd::Export {
            ids,
            format,
            out,
            force,
        } => {
            if out.exists() && !force {
                bail!("{} exists; use --force to replace it", out.display());
            }
            let f = match format {
                Format::Json => "json",
                Format::Csv => "csv",
            };
            service::export(&data, &json!({ "ids": ids, "format": f, "path": out }))
                .map_err(anyhow::Error::msg)?;
            eprintln!("wrote {}", out.display());
        }
        Cmd::Delete { id } => {
            history::delete(&data, &id).map_err(anyhow::Error::msg)?;
        }
    }
    Ok(())
}
