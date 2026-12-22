use anyhow::{bail, Context};
use clap::{Parser, Subcommand};
use openmonitor_core::gpu::Gpus;
use openmonitor_core::procs::ProcMonitor;
use openmonitor_core::record::{Recorder, DEFAULT_MAX_BYTES};
use openmonitor_core::selfstat::{cpu_time_ns, current_rss, peak_rss, percentile};
use openmonitor_core::service::Service;
use openmonitor_core::{Avail, CsvLayout, History, Monitor, MonitorOptions, Sample};
use serde_json::{json, Value};
use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// CPU, memory, disk, network, GPU and temperature monitor
#[derive(Parser)]
#[command(name = "openmonitor", version)]
struct Cli {
    /// Time between samples in milliseconds
    #[arg(long, default_value_t = 1000, global = true)]
    interval_ms: u64,
    /// Stop after this many samples
    #[arg(long, global = true)]
    count: Option<u64>,
    /// Also write every sample to this CSV file (overwritten)
    #[arg(long)]
    csv: Option<PathBuf>,
    /// Record every sample to this CSV file, starting a new numbered file at the size limit
    #[arg(long)]
    record: Option<PathBuf>,
    /// Size limit per recording file in MB
    #[arg(long, default_value_t = DEFAULT_MAX_BYTES / 1024 / 1024)]
    record_max_mb: u64,
    /// Print one JSON object per sample
    #[arg(long)]
    json: bool,
    /// Do not read graphics adapters
    #[arg(long)]
    no_gpu: bool,
    /// Folder for alert settings and recordings (serve and ipc)
    #[arg(long, global = true)]
    data: Option<PathBuf>,
    #[command(subcommand)]
    cmd: Option<Cmd>,
}

#[derive(Subcommand)]
enum Cmd {
    /// Measure OpenMonitor's own CPU and memory use for each part and interval
    Bench {
        /// Seconds per run
        #[arg(long, default_value_t = 20)]
        seconds: u64,
        /// Intervals in milliseconds
        #[arg(long, value_delimiter = ',', default_value = "250,1000,2000")]
        intervals: Vec<u64>,
        /// Parts to measure: core, processes, gpu
        #[arg(long, value_delimiter = ',', default_value = "core,processes,gpu")]
        parts: Vec<String>,
    },
    /// Measure the memory cost of the sample history
    History {
        /// History sizes in samples
        #[arg(long, value_delimiter = ',', default_value = "600,3600,14400")]
        samples: Vec<usize>,
        #[arg(long, hide = true)]
        child: bool,
    },
    /// Show processor, graphics and sensor information
    Info,
    #[command(hide = true)]
    Serve,
    #[command(hide = true)]
    Ipc {
        cmd: String,
        #[arg(default_value = "{}")]
        args: String,
    },
}

fn mb(b: f64) -> String {
    format!("{:.2} MB/s", b / 1e6)
}

fn avail<T: std::fmt::Display>(a: &Avail<T>, unit: &str) -> String {
    match a {
        Avail::Available { value } => format!("{value} {unit}").trim().to_string(),
        Avail::Unavailable { reason, .. } => format!("unavailable ({reason})"),
    }
}

struct Run {
    n: usize,
    cpu_ms: f64,
    wall_s: f64,
    durations: Vec<f64>,
    rss: u64,
}

fn run(seconds: u64, interval: Duration, mut f: impl FnMut()) -> Run {
    f();
    let wall = Instant::now();
    let cpu0 = cpu_time_ns().unwrap_or(0);
    let mut durations = Vec::new();
    let mut next = Instant::now() + interval;
    while wall.elapsed() < Duration::from_secs(seconds) {
        let now = Instant::now();
        if next > now {
            std::thread::sleep(next - now);
        }
        next += interval;
        let t0 = Instant::now();
        f();
        durations.push(t0.elapsed().as_secs_f64() * 1000.0);
    }
    let cpu_ms = (cpu_time_ns().unwrap_or(0) - cpu0) as f64 / 1e6;
    durations.sort_by(f64::total_cmp);
    Run {
        n: durations.len(),
        cpu_ms,
        wall_s: wall.elapsed().as_secs_f64(),
        durations,
        rss: current_rss().unwrap_or(0),
    }
}

fn bench(seconds: u64, intervals: &[u64], parts: &[String]) -> anyhow::Result<()> {
    let probe = Monitor::with_options(MonitorOptions { gpu: false });
    let info = probe.cpu_info();
    drop(probe);
    println!(
        "openmonitor {} bench, {} build, {} s per run",
        env!("CARGO_PKG_VERSION"),
        if cfg!(debug_assertions) {
            "debug"
        } else {
            "release"
        },
        seconds
    );
    println!(
        "system: {} | {} logical / {} physical cores | {}",
        info.brand,
        info.logical_cores,
        info.physical_cores
            .map(|n| n.to_string())
            .unwrap_or("?".into()),
        info.os
    );
    let gpus = Gpus::detect();
    for s in gpus.status() {
        println!(
            "gpu provider {}: {}",
            s.provider,
            avail(&s.adapters, "adapter(s)")
        );
    }
    println!(
        "{:<10} {:>9} {:>7} {:>11} {:>12} {:>11} {:>10} {:>9}",
        "part", "interval", "calls", "cpu % core", "cpu ms/call", "mean ms", "p95 ms", "rss MB"
    );
    for part in parts {
        for &iv in intervals {
            let interval = Duration::from_millis(iv.max(10));
            let r = match part.as_str() {
                "core" => {
                    let mut m = Monitor::with_options(MonitorOptions { gpu: false });
                    run(seconds, interval, || {
                        m.sample();
                    })
                }
                "processes" => {
                    let mut p = ProcMonitor::new();
                    run(seconds, interval, || {
                        p.refresh();
                    })
                }
                "gpu" => {
                    let mut g = Gpus::detect();
                    run(seconds, interval, || {
                        let _ = g.read();
                    })
                }
                other => bail!("unknown part {other} (core, processes, gpu)"),
            };
            let mean = r.durations.iter().sum::<f64>() / r.n.max(1) as f64;
            println!(
                "{:<10} {:>6} ms {:>7} {:>11.3} {:>12.3} {:>11.3} {:>10.3} {:>9.1}",
                part,
                iv,
                r.n,
                r.cpu_ms / 10.0 / r.wall_s,
                r.cpu_ms / r.n.max(1) as f64,
                mean,
                percentile(&r.durations, 95.0),
                r.rss as f64 / 1e6
            );
        }
    }
    match peak_rss() {
        Some(p) => println!(
            "peak resident memory of this process {:.1} MB",
            p as f64 / 1e6
        ),
        None => println!("peak resident memory: not available on this system"),
    }
    Ok(())
}

fn fill(s: &Sample, n: usize) -> (usize, f64) {
    let before = current_rss().unwrap_or(0);
    let mut h = History::new(n);
    for _ in 0..n {
        h.push(s.clone());
    }
    let grown = current_rss().unwrap_or(0).saturating_sub(before);
    (h.approx_bytes(), grown as f64 / 1e6)
}

fn history_cost(sizes: &[usize], child: bool) -> anyhow::Result<()> {
    let mut m = Monitor::new();
    std::thread::sleep(Duration::from_millis(300));
    let s = m.sample();
    if child {
        let (est, grown) = fill(&s, sizes.first().copied().unwrap_or(0));
        println!("{est} {grown}");
        return Ok(());
    }
    println!(
        "one sample on this system: {} bytes struct + {} bytes heap (estimate), {} bytes as JSON for the UI",
        std::mem::size_of::<Sample>(),
        s.heap_bytes(),
        serde_json::to_string(&s)?.len()
    );
    println!(
        "{:>8} {:>14} {:>15}",
        "samples", "estimate MB", "RSS growth MB"
    );
    let exe = std::env::current_exe()?;
    for &n in sizes {
        let out = std::process::Command::new(&exe)
            .args(["history", "--child", "--samples", &n.to_string()])
            .output()?;
        let text = String::from_utf8_lossy(&out.stdout);
        let mut f = text.split_whitespace();
        let est: f64 = f.next().context("no estimate")?.parse()?;
        let grown: f64 = f.next().context("no RSS")?.parse()?;
        println!("{:>8} {:>14.2} {:>15.2}", n, est / 1e6, grown);
    }
    println!("rows are clones of one real sample, each filled in a new process; RSS growth includes allocator overhead");
    Ok(())
}

fn serve(svc: &Service) -> anyhow::Result<()> {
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
                writeln!(out, "{}", json!({ "id": null, "err": e.to_string() }))?;
                continue;
            }
        };
        let id = req.get("id").cloned().unwrap_or(Value::Null);
        let cmd = req.get("cmd").and_then(|c| c.as_str()).unwrap_or("");
        let args = req.get("args").cloned().unwrap_or(json!({}));
        let resp = match svc.dispatch(cmd, &args) {
            Ok(v) => json!({ "id": id, "ok": v }),
            Err(e) => json!({ "id": id, "err": e }),
        };
        writeln!(out, "{resp}")?;
        out.flush()?;
    }
    Ok(())
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    let interval = Duration::from_millis(cli.interval_ms.clamp(100, 60_000));
    match &cli.cmd {
        Some(Cmd::Bench {
            seconds,
            intervals,
            parts,
        }) => return bench(*seconds, intervals, parts),
        Some(Cmd::History { samples, child }) => return history_cost(samples, *child),
        Some(Cmd::Serve) => return serve(&Service::new(cli.data.clone())),
        Some(Cmd::Ipc { cmd, args }) => {
            let args: Value = serde_json::from_str(args).context("ipc arguments must be JSON")?;
            let svc = Service::new(cli.data.clone());
            let out = match svc.dispatch(cmd, &args) {
                Ok(v) => json!({ "ok": v }),
                Err(e) => json!({ "err": e }),
            };
            println!("{out}");
            return Ok(());
        }
        Some(Cmd::Info) => {
            let i = Service::new(None).info();
            println!("processor  {}", i.cpu.brand);
            println!("vendor     {}", i.cpu.vendor);
            println!(
                "cores      {} logical, {} physical",
                i.cpu.logical_cores,
                i.cpu
                    .physical_cores
                    .map(|n| n.to_string())
                    .unwrap_or("unknown".into())
            );
            println!("system     {} ({})", i.cpu.os, i.cpu.arch);
            for p in i.gpu_providers {
                println!(
                    "gpu        {}: {}",
                    p.provider,
                    avail(&p.adapters, "adapter(s)")
                );
            }
            return Ok(());
        }
        None => {}
    }
    let mut m = Monitor::with_options(MonitorOptions { gpu: !cli.no_gpu });
    let mut csv = match &cli.csv {
        Some(p) => Some((std::fs::File::create(p)?, None::<CsvLayout>)),
        None => None,
    };
    let mut rec = match &cli.record {
        Some(p) => Some(
            Recorder::create(p, cli.record_max_mb.max(1) * 1024 * 1024)
                .with_context(|| format!("cannot record to {}", p.display()))?,
        ),
        None => None,
    };
    let mut out = std::io::stdout().lock();
    let mut n = 0u64;
    loop {
        std::thread::sleep(interval);
        let s = m.sample();
        if let Some((f, layout)) = csv.as_mut() {
            let l = layout.get_or_insert_with(|| {
                let l = CsvLayout::from_samples([&s]);
                let _ = writeln!(f, "{}", l.header());
                l
            });
            writeln!(f, "{}", l.row(&s))?;
        }
        if let Some(r) = rec.as_mut() {
            r.write(&s)?;
        }
        if cli.json {
            writeln!(out, "{}", serde_json::to_string(&s)?)?;
        } else {
            let t = match &s.temps {
                Avail::Available { value } => format!(
                    "{:.0} °C",
                    value.iter().map(|t| t.celsius).fold(f32::MIN, f32::max)
                ),
                Avail::Unavailable { .. } => "–".into(),
            };
            let gpu = match &s.gpu {
                Avail::Available { value } => value
                    .iter()
                    .map(|g| match g.util.get() {
                        Some(u) => format!("{u:.0} %"),
                        None => "–".into(),
                    })
                    .collect::<Vec<_>>()
                    .join("/"),
                Avail::Unavailable { .. } => "–".into(),
            };
            writeln!(
                out,
                "cpu {:5.1} % {:>5} MHz  mem {:5.1}/{:.1} GB  disk r {} w {}  net rx {} tx {}  temp {}  gpu {}",
                s.cpu,
                s.cpu_mhz.get().map(|v| format!("{v:.0}")).unwrap_or("–".into()),
                s.mem_used as f64 / 1e9,
                s.mem_total as f64 / 1e9,
                mb(s.disk_read_bps),
                mb(s.disk_write_bps),
                mb(s.net_rx_bps),
                mb(s.net_tx_bps),
                t,
                gpu
            )?;
        }
        out.flush()?;
        n += 1;
        if cli.count.is_some_and(|c| n >= c) {
            break;
        }
    }
    Ok(())
}
