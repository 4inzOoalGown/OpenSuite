# OpenMonitor (working name)

Shows processor, memory, disk, network, graphics and temperature readings as live graphs and tables, lists processes, raises alerts and records samples to CSV. Incubating inside OpenSuite; not released.

## What it does

- **Processor:** total and per-core load; per-core and average clock; model, manufacturer, architecture, and physical and logical core counts. It also shows the processor temperature where the system exposes it (Linux hwmon `k10temp`, `zenpower`, `coretemp`, `cpu_thermal`). Package power comes from the RAPL energy counters (`/sys/class/powercap/intel-rapl:*/energy_uj`) when they can be read without elevated rights.
- **Memory:** total, used, available and swap.
- **Disks:** a table per disk (device, mount point, file system, size, free space, read and write rates), a chart of the selected disk and a chart of the total. The rates come from `sysinfo`'s per-disk counters.
- **Network:** a table per interface (receive and send rates, totals), a chart of the selected interface and a chart of the total. Loopback is excluded.
- **Graphics:** read behind a `GpuProvider` trait. Every source reports either readings or the reason it has none.
  - **NVML** (NVIDIA, Linux and Windows): `libnvidia-ml.so.1` or `nvml.dll` is loaded at run time from the installed driver through `nvml-wrapper`. It is never bundled or downloaded. Values: load, temperature, video memory used and total, graphics clock, power and fan.
  - **amdgpu sysfs** (Linux): `gpu_busy_percent`, `mem_info_vram_used` and `mem_info_vram_total`, the current `pp_dpm_sclk` level, and hwmon temperature, power and fan.
  - **i915/xe sysfs** (Linux): the current clock (`gt_act_freq_mhz` and `gt_cur_freq_mhz`, or xe `tile0/gt0/freq0`) and hwmon temperature. Load is shown as unavailable, because it needs the i915/xe performance counters, which require elevated rights.
  - **Windows, non-NVIDIA adapters:**
    - Adapters are listed with DXGI.
    - Load comes from the PDH counter `\GPU Engine(*)\Utilization Percentage`. Per adapter, it is the busiest engine type summed over processes.
    - Dedicated memory in use comes from `\GPU Adapter Memory(*)\Dedicated Usage`.
    - These counters are readable by normal users.
    - Temperature, clock, power and fan are unavailable there with a reason.
- **Processes:** PID, name, processor share (of the whole processor), resident memory, and disk read and write rates. The table is sortable and filterable, and only visible rows are rendered.
  - The list is read on a separate thread at its own rate (1, 2, 5 or 10 s), and only while the Processes view is open.
  - On Linux, the disk rates of other users' processes are shown as "–", because `/proc/<pid>/io` is not readable for them.
- **Alerts:** rules are kept and checked in the core on every sample, also while the window is hidden.
  - Each rule has a measurement (processor load, memory load, swap, any temperature sensor, processor temperature, free disk space, graphics load, graphics temperature), a threshold and a minimum duration.
  - A rule fires once when its condition has held for the duration, and re-arms when the condition clears.
  - Triggered alerts are listed in the app with time, measurement, sensor or device, value and threshold. They also appear as in-app notices. There are no operating-system notifications.
  - Rules are saved as `alerts.json` in the app data folder.
- **Statistics:** minimum, average, maximum and current value per measurement over the last 2 minutes, the last 10 minutes or the whole history of 3,600 samples. The Temperatures view shows the same figures per sensor.
- **Recording:** Record or Stop recording in the toolbar, or `--record <file>` in the CLI.
  - Samples are written to a CSV file in `<app data>/recordings/`. A new numbered file (`name-2.csv`, `name-3.csv`, …) starts when the size limit is reached (10, 50, 100 or 500 MB; default 50 MB).
  - An existing file is never overwritten, and each row is written as soon as it is sampled.
- **Display:** you choose which charts the Overview shows. There are views for Overview, Processor, Memory, Disks, Network, Graphics, Processes, Temperatures, Statistics and Alerts. The interface is in German (de-CH formats) or English, with light and dark themes and an interface size of 90–200 %.
- **Sampling and export:** refresh interval of 0.25, 0.5, 1, 2 or 5 s; pause and resume; CSV export of the history.
- **Own overhead:** OpenMonitor's processor time, sample duration and memory are shown in the status bar.
- **Rights:** no kernel drivers, no services, no elevated rights.

Unavailable values are shown as unavailable with a translated reason; nothing is estimated. Examples: processor power on Windows (it needs a kernel driver), RAPL when the counters are readable only by root (the default since Linux 5.10), temperatures in most virtual machines, and Intel GPU load.

## Not done or not verified

- **Graphics readings were not verified on real hardware.** The development container has no GPU. Only these parts are tested:
  - the sysfs parsers, on fixture directories;
  - the PDH instance-name parsing and aggregation, on sample instance names;
  - the "unavailable" paths.

  The NVML and PDH/DXGI code is compile-checked for Windows (`cargo check --target x86_64-pc-windows-msvc`) but has not run on Windows.
- RAPL power was tested only on a fixture directory. This VM exposes no `/sys/class/powercap`.
- No operating-system notifications. The process list has no per-process details or kill action.
- Windows and macOS have not been measured.

## CSV format

`--csv`, `--record`, the app recording and the app export all write the same layout. The first 11 columns are unchanged from version 0.1, in the same order:

    time_ms,cpu_percent,mem_used_bytes,mem_total_bytes,swap_used_bytes,disk_read_bytes_per_s,disk_write_bytes_per_s,net_rx_bytes_per_s,net_tx_bytes_per_s,temp_max_c,openmonitor_cpu_percent

They are followed by:

    unix_time_ms,cpu_mhz_avg,cpu_temp_c,cpu_power_w,mem_available_bytes,swap_total_bytes,
    core0_percent … coreN_percent, core0_mhz … coreN_mhz,
    disk[<device>]_read_bytes_per_s, disk[<device>]_write_bytes_per_s, disk[<device>]_free_bytes   (per disk)
    net[<interface>]_rx_bytes_per_s, net[<interface>]_tx_bytes_per_s                                (per interface)
    gpu<i>[<name>]_util_percent, _temp_c, _vram_used_bytes, _vram_total_bytes, _clock_mhz, _power_w, _fan_percent   (per GPU)

- `time_ms` counts from the start of sampling; `unix_time_ms` is wall-clock time in UTC.
- Unavailable values are empty fields. A device that is missing in a row leaves its fields empty.
- Header fields that contain a comma or a quote are quoted (RFC 4180).
- The export takes its devices from the whole history. A recording file takes its devices from its first sample, so a device that appears later is recorded from the next file onwards.

## Use

```bash
cargo run -p openmonitor-cli -- --interval-ms 1000                 # live table
cargo run -p openmonitor-cli -- --count 60 --csv out.csv             # 60 samples to CSV
cargo run -p openmonitor-cli -- --record rec.csv --record-max-mb 50  # long-term recording with rotation
cargo run -p openmonitor-cli -- --json                               # JSON lines
cargo run -p openmonitor-cli -- info                                 # processor and graphics sources
cargo run --release -p openmonitor-cli -- bench --seconds 20         # own overhead per part and interval
```

The desktop app and the CLI use the same `service::Service` (`crates/openmonitor-core/src/service.rs`). The Tauri commands call it directly. The hidden `openmonitor serve` reads JSON requests from stdin and is used by the browser test bridge; `openmonitor ipc <cmd> <json>` runs a single request.

## Build and test

```bash
cargo test --workspace -j 2
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --check
cargo check --target x86_64-pc-windows-msvc -p openmonitor-core
cargo build -p openmonitor-cli                       # the e2e test drives this binary
cd app && npm ci && npm run typecheck && npm test && npm run build && node e2e/ui.e2e.mjs
SHOTS=../docs/screenshots node e2e/ui.e2e.mjs        # browser screenshots of the UI
npm run perf                                         # rendering cost in Chromium (release CLI)
npx tauri build --no-bundle && npm run desktop-memory   # desktop app memory under Xvfb (Linux)
```

The screenshots in `docs/screenshots/` are browser screenshots of the UI (Chromium, served by Vite, with data from the real CLI), not of the desktop window:

- light Overview at 1280×720;
- light Processes and Graphics views at 1280×720;
- dark German Overview at 1280×720, 1920×1080, 2560×1440, 3440×1440 and 3840×2160.

## Measured

All numbers below come from a cloud VM: 4 vCPU Intel Xeon at 2.30 GHz, 16.9 GB RAM, Linux 6.18, Ubuntu 24.04, no GPU, no temperature sensors, no powercap. Other build jobs were running on the same VM at the same time; the load average was 4.73 before the CLI benchmark and 0.58 before the browser run. Treat the numbers as an order of magnitude.

### CLI overhead (`openmonitor bench`, release build)

Each part runs alone in the CLI process for 20 s per interval:

- `core` is a full `Monitor::sample` without graphics;
- `processes` is a full process-list refresh;
- `gpu` is one read of all graphics providers (all unavailable here).

The columns are:

- `cpu % core`: process CPU time (`CLOCK_PROCESS_CPUTIME_ID`) divided by wall time;
- `cpu ms/call`: process CPU time per call;
- `mean ms` and `p95 ms`: wall time per call;
- `rss MB`: resident memory at the end of the run.

Unedited output:

    openmonitor 0.1.0 bench, release build, 20 s per run
    system: Intel(R) Xeon(R) Processor @ 2.30GHz | 4 logical / 4 physical cores | Linux (Ubuntu 24.04)
    gpu provider NVML: unavailable (NVIDIA driver library not found)
    gpu provider amdgpu sysfs: unavailable (no graphics adapter with the amdgpu driver)
    gpu provider i915/xe sysfs: unavailable (no graphics adapter with the i915 or xe driver)
    part        interval   calls  cpu % core  cpu ms/call     mean ms     p95 ms    rss MB
    core          250 ms      80       0.329        0.822       0.799      1.067       3.7
    core         1000 ms      20       0.086        0.864       0.870      1.093       3.8
    core         2000 ms      10       0.042        0.835       0.810      1.127       3.8
    processes     250 ms      80       1.232        3.080       3.219      4.506       4.1
    processes    1000 ms      20       0.310        3.102       3.114      3.981       4.4
    processes    2000 ms      10       0.156        3.112       3.150      4.392       4.2
    gpu           250 ms      80       0.023        0.059       0.013      0.016       4.2
    gpu          1000 ms      20       0.006        0.057       0.012      0.015       4.2
    gpu          2000 ms      10       0.003        0.053       0.012      0.018       4.2
    peak resident memory of this process 4.3 MB

The GPU rows only measure the cost of asking providers that have no adapter. With a real NVIDIA, AMD or Intel GPU the cost is not known. The cost grows with the number of processes; the process count during the run was not recorded (between 26 and about 100 were seen on this VM during the work).

### UI rendering cost (`npm run perf`)

Headless Chromium 158 with software rendering, 1920×1080, 1 s interval, 60 s per view. The figures are Chrome DevTools Protocol `Performance.getMetrics` deltas and `longtask` entries. They include receiving data from the test bridge. Unedited output:

    browser 158.0.8127.88, headless Chromium (software rendering)
    view overview, 60 s at 1 s sampling, 1920x1080
      main thread busy (TaskDuration)   18.62 ms per second
      script (ScriptDuration)           13.19 ms per second
      layout (LayoutDuration)           0.78 ms per second
      style (RecalcStyleDuration)       0.12 ms per second
      long tasks over 50 ms             0 (0 ms total)
      JS heap used at end               8.3 MB, DOM nodes 340
    view processes, 60 s at 1 s sampling, 1920x1080
      main thread busy (TaskDuration)   48.47 ms per second
      script (ScriptDuration)           37.37 ms per second
      layout (LayoutDuration)           1.12 ms per second
      style (RecalcStyleDuration)       0.17 ms per second
      long tasks over 50 ms             0 (0 ms total)
      JS heap used at end               13.8 MB, DOM nodes 708

### Desktop application (`npm run desktop-memory`, release build)

This measures the complete Tauri app (`openmonitor-app`, 7.4 MB binary): the WebKitGTK web and network processes plus the app process, which also does the sampling. It is measured separately from the CLI. Setup:

- Xvfb at 1920×1080 with no window manager and no GPU, so WebKitGTK renders in software;
- default settings: Overview, 1 s interval;
- 60 s with the window shown, then 60 s with the window hidden.

The window is hidden by unmapping it through python-xlib, because there is no window manager to minimise it.

RSS counts shared libraries once per process; PSS divides them. Unedited output:

    desktop app /home/user/opensuite/incubator/openmonitor/target/release/openmonitor-app
    Xvfb 1920x1080, no window manager, default settings (overview, 1 s interval)
    window shown, 60 s
        26583 openmonitor-app  RSS   155.7 MB  PSS    85.7 MB
        26597 WebKitNetworkPr  RSS    47.3 MB  PSS    20.6 MB
        26627 WebKitWebProces  RSS   360.5 MB  PSS   292.3 MB
      total                    RSS   563.5 MB  PSS   398.6 MB
      CPU of these processes   7.20 % of one core (100 Hz clock ticks)
    window hidden (unmapped through Xlib), 60 s
        26583 openmonitor-app  RSS   152.1 MB  PSS    84.0 MB
        26597 WebKitNetworkPr  RSS    47.3 MB  PSS    20.7 MB
        26627 WebKitWebProces  RSS   366.7 MB  PSS   300.4 MB
      total                    RSS   566.0 MB  PSS   405.1 MB
      CPU of these processes   1.42 % of one core (100 Hz clock ticks)

Most of the desktop app's memory and processor time is the WebKitGTK web view with software rendering, not the sampling: the CLI stays near 4 MB. A Windows build with WebView2 on real hardware has not been measured.
