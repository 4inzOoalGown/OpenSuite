# OpenMonitor (working name)

Shows processor, memory, disk and network use as live graphs, with temperatures where the system exposes them. Incubating inside OpenSuite; not released.

## What it does

- Total and per-core processor load, memory and swap, disk read/write and network receive/send rates (loopback excluded), from the `sysinfo` crate on Linux, Windows and macOS
- Temperatures from the sensors the operating system exposes to a normal user (Linux hwmon; on Windows only what WMI reports without drivers)
- Refresh interval 0.5, 1, 2 or 5 s; pause and resume; the last 3,600 samples are kept in memory
- CSV export (`time_ms,cpu_percent,mem_used_bytes,…,temp_max_c,openmonitor_cpu_percent`); missing temperatures are left empty
- OpenMonitor's own processor time, sample duration and memory are shown in the status bar
- No kernel drivers, no services, no elevated rights

Unavailable values are shown as unavailable with a reason; nothing is estimated:

- Graphics load is not read (it needs vendor libraries such as NVML or D3DKMT).
- Temperatures are often unavailable on Windows without vendor drivers and in virtual machines.

Not yet: per-process list, alerts, long-term recording to disk from the app (the CLI can write CSV continuously), per-disk and per-interface breakdown.

## Use

```bash
cargo run -p openmonitor-cli -- --interval-ms 1000              # live table
cargo run -p openmonitor-cli -- --count 60 --csv out.csv          # record 60 samples
cargo run -p openmonitor-cli -- --json                            # JSON lines (used by the browser test bridge)
cargo run --release -p openmonitor-cli -- bench --seconds 30      # own overhead
cargo test --workspace
cd app && npm ci && npm test && npm run build && node e2e/ui.e2e.mjs
npx tauri build
```

## Measured overhead

Release build, cloud VM with 4 vCPU (Xeon at 2.30 GHz), Linux 6.18, otherwise idle. Unedited output:

    samples 29, interval 1000 ms
    openmonitor cpu mean 0.00 % of one core
    sample duration mean 0.59 ms
    sampling share of the interval 0.059 %
    resident memory peak 3.0 MB

    samples 79, interval 250 ms
    openmonitor cpu mean 0.15 % of one core
    sample duration mean 0.60 ms
    sampling share of the interval 0.242 %
    resident memory peak 2.9 MB

At 1 s the process CPU counter shows 0.00 % because a sample takes about 0.6 ms and the kernel counts CPU time in 10 ms ticks; the sampling share line is the measured sample duration divided by the interval. Windows and physical machines have not been measured.

Processor load was checked against a known load: with two busy loops on the four vCPUs, OpenMonitor reported 50.0, 50.4 and 50.2 %.
