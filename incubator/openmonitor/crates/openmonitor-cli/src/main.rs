use clap::{Parser, Subcommand};
use openmonitor_core::{csv_row, Avail, Monitor, CSV_HEADER};
use std::io::Write;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// CPU, memory, disk, network and temperature monitor
#[derive(Parser)]
#[command(name = "openmonitor", version)]
struct Cli {
    /// Time between samples in milliseconds
    #[arg(long, default_value_t = 1000, global = true)]
    interval_ms: u64,
    /// Stop after this many samples
    #[arg(long, global = true)]
    count: Option<u64>,
    /// Also write every sample to this CSV file
    #[arg(long)]
    csv: Option<PathBuf>,
    /// Print one JSON object per sample
    #[arg(long)]
    json: bool,
    #[command(subcommand)]
    cmd: Option<Cmd>,
}

#[derive(Subcommand)]
enum Cmd {
    /// Measure OpenMonitor's own CPU and memory use while sampling
    Bench {
        #[arg(long, default_value_t = 30)]
        seconds: u64,
    },
}

fn mb(b: f64) -> String {
    format!("{:.2} MB/s", b / 1e6)
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    let interval = Duration::from_millis(cli.interval_ms.clamp(100, 60_000));
    let mut m = Monitor::new();
    if let Some(Cmd::Bench { seconds }) = cli.cmd {
        let started = Instant::now();
        let (mut n, mut cpu, mut ms, mut rss) = (0u64, 0f64, 0f64, 0u64);
        std::thread::sleep(interval);
        m.sample();
        while started.elapsed().as_secs() < seconds {
            std::thread::sleep(interval);
            let s = m.sample();
            n += 1;
            cpu += s.self_cpu as f64;
            ms += s.sample_ms;
            rss = rss.max(s.self_rss);
        }
        println!("samples {n}, interval {} ms", interval.as_millis());
        println!(
            "openmonitor cpu mean {:.2} % of one core",
            cpu / n.max(1) as f64
        );
        println!("sample duration mean {:.2} ms", ms / n.max(1) as f64);
        println!(
            "sampling share of the interval {:.3} %",
            ms / n.max(1) as f64 * 100.0 / interval.as_millis() as f64
        );
        println!("resident memory peak {:.1} MB", rss as f64 / 1e6);
        return Ok(());
    }
    let mut csv = match &cli.csv {
        Some(p) => {
            let mut f = std::fs::File::create(p)?;
            writeln!(f, "{CSV_HEADER}")?;
            Some(f)
        }
        None => None,
    };
    let mut out = std::io::stdout().lock();
    let mut n = 0u64;
    loop {
        std::thread::sleep(interval);
        let s = m.sample();
        if let Some(f) = csv.as_mut() {
            writeln!(f, "{}", csv_row(&s))?;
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
            writeln!(
                out,
                "cpu {:5.1} %  mem {:5.1}/{:.1} GB  disk r {} w {}  net rx {} tx {}  temp {}",
                s.cpu,
                s.mem_used as f64 / 1e9,
                s.mem_total as f64 / 1e9,
                mb(s.disk_read_bps),
                mb(s.disk_write_bps),
                mb(s.net_rx_bps),
                mb(s.net_tx_bps),
                t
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
