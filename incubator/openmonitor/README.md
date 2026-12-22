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
  - The view asks the service for the list every second, passing the time of the list it already has. If the list has not been refreshed since, the reply carries no rows and `"unchanged": true` (120 bytes on this VM instead of about 5 KB for 50 processes).
  - Rows that did not change are not re-rendered, and the table does not re-render when a new sample arrives for the other views.
  - The list is read on a separate thread at its own rate (1, 2, 5 or 10 s), and only while the Processes view is open and the window is visible.
  - On Linux, the disk rates of other users' processes are shown as "–", because `/proc/<pid>/io` is not readable for them.
  - **Details:** selecting a row shows path, command line, parent process, user, start time, threads, memory and processor share. They are read every 2 s while selected. Values the account may not read are shown as unavailable with the reason.
  - **End process** (German: "Prozess beenden") ends the selected process, and only that one, never its children.
    - It needs a click and then a confirmation that names the program and PID and says that unsaved data is lost. Cancel has the focus.
    - The process is identified by PID and start time. The core (`procctl`) checks both again right before the end and acts on a handle of that process (`pidfd` on Linux, a process handle on Windows), so a reused PID is never hit. Linux before 5.3 has no `pidfd`; there it checks and then calls `kill`.
    - Linux: the program is asked to quit first (`SIGTERM`). Only if it is still running after 1.5 s does the dialog offer "Force end" (`SIGKILL`) as a second step; the core refuses a forced end without the request before it.
    - Windows: only an immediate end exists (`TerminateProcess`), and the dialog says so.
    - The core refuses, with a reason: OpenMonitor itself, its parent and its web view processes; PID 0, 1 and 4; processes it cannot identify; on Windows the system processes (System, Registry, Memory Compression, smss, csrss, wininit, winlogon, services, lsass, svchost, dwm, fontdrvhost and others) and every process Windows marks as critical; on Linux kernel threads, init, `systemd*`, the D-Bus daemon and the display server or desktop shell (Xorg, gnome-shell, KWin).
    - No elevated rights are requested. "Access denied" is reported as such.
- **Alerts:** rules are kept and checked in the core on every sample, also while the window is hidden (then every 5 s, see "Memory and background use").
  - Each rule has a measurement (processor load, memory load, swap, any temperature sensor, processor temperature, free disk space, graphics load, graphics temperature), a threshold and a minimum duration.
  - A rule fires once when its condition has held for the duration, and re-arms when the condition clears.
  - Triggered alerts are listed in the app with time, measurement, sensor or device, value and threshold. They also appear as in-app notices.
  - The desktop app also shows an operating-system notification, also while the window is hidden. It can be switched off in the Alerts view (on by default). Alerts that fire in the same sample share one notification with up to four lines. If the notification fails, the alert, the list and the in-app notice are not affected.
  - Rules are saved as `alerts.json` in the app data folder.
- **Statistics:** minimum, average, maximum and current value per measurement over the last 2 minutes, the last 10 minutes or the whole history (3,600 samples by default; see "Memory and background use"). The Temperatures view shows the same figures per sensor.
- **Recording:** Record or Stop recording in the toolbar, or `--record <file>` in the CLI.
  - Samples are written to a CSV file in `<app data>/recordings/`. A new numbered file (`name-2.csv`, `name-3.csv`, …) starts when the size limit is reached (10, 50, 100 or 500 MB; default 50 MB).
  - An existing file is never overwritten, and each row is written as soon as it is sampled.
- **Display:** you choose which charts the Overview shows. There are views for Overview, Processor, Memory, Disks, Network, Graphics, Processes, Temperatures, Statistics and Alerts. The interface is in German (de-CH formats) or English, with light and dark themes and an interface size of 90–200 %.
- **Sampling and export:** refresh interval of 0.25, 0.5, 1, 2 or 5 s; pause and resume; CSV export of the history.
- **Own overhead:** OpenMonitor's processor time, sample duration and memory are shown in the status bar.
- **Rights:** no kernel drivers, no services, no elevated rights.

Unavailable values are shown as unavailable with a translated reason; nothing is estimated. Examples: processor power on Windows (it needs a kernel driver), RAPL when the counters are readable only by root (the default since Linux 5.10), temperatures in most virtual machines, and Intel GPU load.

## Memory and background use

- **History length** (Settings): 600, 1,800, 3,600 (default), 7,200 or 14,400 samples. The service clamps it to 60–36,000. The history lives in the app process (Rust); statistics, CSV export and the CPU, memory and other charts read from it. Lowering it drops the oldest samples at once. The settings dialog shows the time it covers at the current interval and its estimated memory (bytes per sample of the current history × length).
- **The window keeps only the last 120 samples** (what the charts draw). Before, the web view kept up to 3,600 parsed samples as JavaScript objects, which grew the web process for the first hour.
- **Hidden or minimised window:** when the page is hidden (WebKitGTK and WebView2 report `document.visibilityState`), the window is minimised, or it was hidden from the tray:
  - the service samples every 5 s instead of the chosen interval, unless a recording is running (then the interval is kept, so the CSV keeps its rate);
  - the process list is not read at all, and the web view stops asking for samples and processes; alert events are fetched every 5 s;
  - on return, the process list is read at once and the missed samples are fetched.
  The worker threads now sleep on a condition variable instead of waking every 25 ms.
- **Tray icon** (Settings → System tray, off by default): Show OpenMonitor, Hide window, Quit OpenMonitor; a left click on the icon shows the window on Windows (not verified). "Closing the window keeps OpenMonitor running in the tray" is off by default and only takes effect while the tray icon exists. On Linux the icon needs `libayatana-appindicator3` (or `libappindicator3`) and a desktop with a StatusNotifier host; if the library is missing, the setting reports this instead of crashing.
- **Linux web view:** OpenMonitor sets `WEBKIT_DISABLE_COMPOSITING_MODE=1` for WebKitGTK unless it is already set or `OPENMONITOR_WEBKIT_COMPOSITING=1` is set. With accelerated compositing on a machine without a usable GPU (this VM), WebKitGTK loads Mesa llvmpipe and LLVM into the web process; that was the largest part of the 563 MB. The UI has no animations that need compositing. On a desktop with a real GPU the effect has not been measured.

Memory cost of the history (`openmonitor history`, on this VM: 4 logical cores, no GPU, no temperature sensors). A machine with more cores, disks, interfaces or GPUs has larger samples:

    one sample on this system: 448 bytes struct + 1149 bytes heap (estimate), 1661 bytes as JSON for the UI
     samples    estimate MB   RSS growth MB
         600           1.05            1.13
        3600           5.40            6.94
       14400          21.58           27.85
    rows are clones of one real sample, each filled in a new process; RSS growth includes allocator overhead

## Not done or not verified

- **Graphics readings were not verified on real hardware.** The development container has no GPU. Only these parts are tested:
  - the sysfs parsers, on fixture directories;
  - the PDH instance-name parsing and aggregation, on sample instance names;
  - the "unavailable" paths.

  The NVML and PDH/DXGI code is compile-checked for Windows (`cargo check --target x86_64-pc-windows-msvc`) but has not run on Windows.
- RAPL power was tested only on a fixture directory. This VM exposes no `/sys/class/powercap`.
- Process details and "End process" were tested on Linux only (core, browser UI and desktop app). The Windows code is type-checked (`cargo check --target x86_64-pc-windows-gnu`) but has not run on Windows. On macOS both report that they are not supported.
- Operating-system notifications: on Linux the desktop app was seen to send exactly one `Notify` call on the session bus, but no notification service was running, so none was seen on screen. Not tested on Windows. Windows may drop notifications of a program without a registered application ID (a Start menu shortcut of an installer sets it), such as a portable copy.
- Changing or adding an alert rule re-arms all rules, so a condition that still holds is reported again.
- Windows and macOS have not been measured. WebView2 on Windows has its own process model and memory behaviour; none of the desktop numbers below apply to it, and the WebKitGTK compositing switch does not exist there.
- The tray icon was created under Xvfb without a StatusNotifier host, so it was not seen or clicked; the menu actions are not covered by an automated test.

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
npx tauri build --no-bundle && node ../tools/measure.mjs   # desktop app memory and CPU under Xvfb (Linux, about 25 min)
npx tauri build --debug --no-bundle && NATIVE_APP=<target>/debug/openmonitor-app xvfb-run -a -s "-screen 0 1280x800x24" node e2e/native.e2e.mjs
../target/release/openmonitor history                 # memory cost of the sample history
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

### Desktop application before and after (`tools/measure.mjs`, release build)

A user reported about 563 MB. `tools/measure.mjs` (Linux only) starts the release app under Xvfb through tauri-driver/WebKitWebDriver (port 4530, override with `WEBDRIVER_PORT`) and reads the app process and its WebKit network and web processes separately: `VmRSS`, `RssAnon`, `RssFile` and `VmHWM` from `/proc/<pid>/status`, `Pss` from `/proc/<pid>/smaps_rollup`, and CPU as `utime+stime` from `/proc/<pid>/stat` over each interval. Each scenario uses a new process and new empty XDG folders. Points are taken when the UI first shows a sample ("at start"), then 1, 5 and 10 minutes later, then after 120 s with the window unmapped through python-xlib (there is no window manager to minimise it). Startup is the time from the process start time in `/proc/<pid>/stat` to the first sample shown in the status bar, polled every 50 ms through WebDriver, so it includes WebDriver latency.

    cd incubator/openmonitor
    python3 -m pip install python-xlib            # for the hidden-window phase; PYTHON=<python with it>
    OPENMONITOR_APP=target/release/openmonitor-app node tools/measure.mjs > out.txt
    # MEASURE_AT=1,5,10  MEASURE_HIDDEN=120  MEASURE_VIEWS=overview,processes  MEASURE_ENV=KEY=VALUE,...

Environment for all three runs: the same cloud VM (4 vCPU Intel Xeon at 2.30 GHz, 16.9 GB RAM, Linux 6.18, Ubuntu 24.04.5), WebKitGTK 2.52.6, Xvfb 1920×1080×24 without GPU or window manager, default settings (1 s interval, 3,600-sample history), the same script. Other agents were building on the same VM; the 1-minute load average before each scenario is in the raw files (4.29 and 0.05 for the first baseline, 1.16 and 0.10 for the new build, 0.57 and 0.17 for the second baseline). Memory is not sensitive to that load; CPU figures are. Raw output, unedited:

- `docs/measurements/before-raw.txt`: build of the unchanged code, 16:37 UTC;
- `docs/measurements/after-raw.txt`: this version, 19:23 UTC;
- `docs/measurements/before-rerun-raw.txt`: the same unchanged build again, 19:47 UTC, right after the new build, to check that the baseline repeats.

Totals of the three processes (app + WebKit network + WebKit web), RSS / PSS in MB, CPU in % of one core over the interval before the point:

| Overview view | before | before, again | after |
|---|---|---|---|
| startup to first sample | 3.26 s | 2.79 s | 2.75 s |
| at start | 556.5 / 382.5 | 554.5 / 383.1 | 383.7 / 236.4 |
| after 1 min | 609.5 / 435.1, 16.96 % | 607.1 / 435.3, 17.59 % | 403.0 / 253.4, 3.72 % |
| after 5 min | 657.5 / 487.2, 7.91 % | 654.8 / 483.0, 8.38 % | 401.4 / 251.8, 3.35 % |
| after 10 min | 651.6 / 484.3, 8.02 % | 645.3 / 473.5, 8.24 % | 401.6 / 252.0, 3.32 % |
| hidden 120 s | 627.5 / 464.2, 1.53 % | 625.7 / 457.8, 1.48 % | 396.9 / 247.1, 0.18 % |

| Processes view | before | before, again | after |
|---|---|---|---|
| startup to first sample | 3.25 s | 2.88 s | 2.74 s |
| at start | 593.3 / 421.7 | 596.0 / 424.4 | 398.0 / 248.4 |
| after 1 min | 608.0 / 436.2, 8.90 % | 648.6 / 476.7, 18.68 % | 417.0 / 264.6, 5.50 % |
| after 5 min | 668.7 / 496.8, 8.15 % | 702.8 / 530.9, 9.60 % | 483.3 / 333.3, 4.56 % |
| after 10 min | 706.5 / 534.6, 7.61 % | 707.8 / 535.9, 9.33 % | 505.8 / 355.7, 4.55 % |
| hidden 120 s | 684.8 / 516.9, 1.62 % | 700.4 / 528.6, 1.82 % | 502.0 / 352.0, 0.09 % |

What the numbers show:

- The WebKit web process was the bulk: 338.6 MB RSS at start and 437.0 MB after 10 minutes on the Overview (first baseline), against 173.4 MB and 185.8 MB after. A 3-minute test with only `WEBKIT_DISABLE_COMPOSITING_MODE=1` set on the unchanged build gave 191.9 MB instead of 433.9 MB for the web process (3 minutes each, Overview only, raw output in `docs/measurements/compositing-experiment-raw.txt`; indicative only, because a build was running at the same time, which also explains the 21 s startup of its first run). `MALLOC_ARENA_MAX=2` made no clear difference (420.8 MB) and is not used. With compositing the web process had `libLLVM` (57.6 MB resident) and Mesa `libgallium` mapped, that is, software OpenGL.
- In the baseline the web process grew by about 100 MB in the first 10 minutes in both views. On the Overview this growth is gone (anon RSS 37.5 → 47.7 MB); the window now keeps 120 samples instead of 3,600.
- In the Processes view the web process still grew in this version: anon RSS 43.5 → 146.9 MB in 10 minutes. The cause was found and fixed in session 5; see "Processes view: web process growth" below.
- The app process (Tauri, GTK and the sampler) stays at about 163–172 MB RSS, most of it shared libraries (file RSS about 120 MB); the sample history is a few MB of it (table above).
- Hidden: the baseline went on reading the process list and sampling every second. Now the app process used 0.12 % (Overview) and 0.04 % (Processes) of one core while hidden.
- `npm run desktop-memory` (`app/e2e/desktop-memory.mjs`) is the older 60 s measurement that gave the reported 563 MB; it is kept but superseded.

WebView2 on Windows is a different engine with a different process model. None of these numbers apply to it, and Windows memory was not measured.

### Processes view: web process growth (session 5)

**Terms.** *Core* is the `openmonitor-app` process (Tauri, GTK and the Rust sampler). *Web view* is the two WebKitGTK child processes: `WebKitWebProcess` (page, JavaScript, rendering) and `WebKitNetworkProcess`. *Total* is the sum of the three. CLI numbers (`openmonitor bench`) are not application memory and are not used here. PSS (`/proc/<pid>/smaps_rollup`) splits shared libraries between every process that maps them, so it drops when another WebKit app runs on the machine; anon RSS (`RssAnon`) is the figure to compare across runs.

**Cause.** Every number in the UI was formatted with `Number.prototype.toLocaleString(locale, options)`. In JavaScriptCore each such call builds a new `Intl.NumberFormat`, whose ICU formatter lives on the glibc heap, outside the JavaScript heap. JavaScriptCore only runs a collection when its own heap has grown by about 32 MB, so thousands of these formatters were alive at a time. The Processes view formats four numbers in each of about 30 rows, several times a second (it also re-rendered on every sample for the other views), so the glibc heap of the web process grew to about 40–60 MB.

Evidence (`docs/measurements/s5-webprocess-experiments-raw.txt`, debug builds, 4–12 min per run):

- The growth is in the glibc main heap (`[heap]` mapping of the web process): 3.8 → 62.1 MB in 4 min with the unchanged build (e8), 3.8 → 65.8 MB (e7).
- It is live memory, not freed memory kept by malloc: at 4 min, `malloc_stats()` (called through gdb) reported 40.4 MB in use of 43.5 MB, and `malloc_trim(0)` lowered anon RSS only from 110.9 to 109.9 MB (e9).
- Replacing `toLocaleString` with one reused `Intl.NumberFormat` per locale and options (injected into the unchanged build) left 3.8 MB in use (e10), and the `[heap]` mapping stayed at 3.6 MB.
- The JavaScript heap does not grow: with `JSC_logGC=1`, the heap after each collection was 3.5–5.3 MB over 12 min, and the heap reached 32.7–33.0 MB before the larger collections (e14, fixed build).
- Ruled out as the main cause:
  - IPC payload: calling the `processes` command every second on the Overview, without the table, behaved like the Overview alone (e1 against e2);
  - row order: sorting by name, so rows never move, grew as much as sorting by processor load (e4);
  - number of DOM nodes: stayed at 363 elements and 30 rendered rows in every run; with a filter that matches nothing (0 rows), the web process still grew (39.9 → 89.6 MB anon in 5 min) while the status bar and navigation went on formatting numbers twice a second (e3);
  - retained data in the UI: the JS heap after collection stays at 3.5–5.3 MB (e14); in Chromium the heap after a forced collection did not change over 20 s (browser test below).

**Changes.**

- `app/src/model.ts`: one cached `Intl.NumberFormat` per locale and fraction digits, one cached `Intl.DateTimeFormat` per locale (at most 64 of each; the cache is cleared when full). All number formatting in `App.tsx` and `views.tsx` goes through it.
- `app/src/views.tsx`: the Processes view is memoised, so new samples for the other views do not re-render it; each row is memoised and re-renders only when its values change.
- IPC: `processes` takes an optional `since` (the `unix_ms` of the list the view already has). When the list has not been refreshed since, the reply has no rows and `"unchanged": true`. With the default 2 s list refresh and 1 s polling, about half of the replies are 120 bytes instead of about 5 KB (50 processes on this VM).
- Unchanged: the process list itself, sorting, filtering, the refresh choices (1, 2, 5, 10 s), virtual rows and everything in the other views.

**Tests that guard this.**

- vitest (`model.test.ts`): a formatter is reused for the same locale and digits; the output equals `toLocaleString`; the cache stays bounded after 20,000 formatted values; no source file outside `model.ts` calls `toLocale*String(` or `new Intl.`.
- Rust (`service.rs` unit test, `app/src-tauri/tests/commands.rs` mock runtime): an unchanged reply has no rows, keeps the process count and is under 160 bytes as JSON; `since` 0, 1 or missing returns all rows.
- Browser e2e (Chromium, CLI bridge): 23 s in the Processes view with a 2 s list refresh; rendered rows stay within the visible rows plus overscan, DOM elements do not grow, the JS heap after a forced collection grows by less than 2 MB, at least 3 unchanged replies under 200 bytes.
- Native e2e (WebKitGTK through WebDriver): 18 s in the Processes view; rendered rows within the visible bound and DOM elements not growing by more than 20; an unchanged reply through Tauri IPC is under 200 bytes. The filter is cleared by setting the input value from a script, not by typing.

**Measured.** Same VM as above: 4 vCPU Intel Xeon 2.30 GHz, 16.9 GB RAM, Linux 6.18, Ubuntu 24.04.5, WebKitGTK 2.52.6, Xvfb 1920×1080×24 without GPU or window manager, compositing off (default), 1 s interval, 3,600-sample history, `tools/measure.mjs`. Both builds are **debug** builds of the Rust side (`npx tauri build --debug --no-bundle`), with the same production Vite bundle a release build embeds; a release build was not made, because the disk shared with other agents had 4–7 GB free. The core process of a debug build is larger than the release build of the earlier tables (binary 42.8 MB instead of 7.8 MB), so its RSS is not comparable with those tables. "before" is the session 4 code, "after" this version. The `built` time in the raw headers is the time the binary was copied for the run.

10 minutes per view, the two builds one after the other with no other OpenMonitor instance running (`docs/measurements/s5-before-10min-raw.txt`, `s5-after-10min-raw.txt`; load average before the scenarios 0.72, 0.61, 0.89 and 0.00). RSS / PSS in MB; CPU in % of one core over the interval before the point:

| Processes view | before | after |
|---|---|---|
| at start: core | 176.9 / 113.1 | 176.3 / 112.7 |
| at start: web view (web + network) | 182.7 / 123.0 + 47.4 / 21.0 | 180.2 / 120.5 + 47.4 / 21.0 |
| at start: total | 407.0 / 257.0 | 403.9 / 254.2 |
| after 10 min: core | 179.5 / 115.6 | 177.6 / 114.0 |
| after 10 min: web process | 260.7 / 200.8 (anon 119.0, peak RSS 313.0) | 220.7 / 161.0 (anon 79.2, peak RSS 236.3) |
| after 10 min: network process | 47.6 / 21.0 | 47.6 / 21.0 |
| after 10 min: total | 487.8 / 337.4 | 446.0 / 296.0 |
| active CPU, minute 5–10 (core + web + network) | 4.67 % (1.78 + 2.84 + 0.06) | 3.57 % (1.60 + 1.92 + 0.05) |
| background CPU, window hidden 120 s | 0.10 % | 0.10 % |
| web RSS growth, start → 10 min | 7.80 MB/min | 4.05 MB/min |

| Overview view | before | after |
|---|---|---|
| at start: total | 394.0 / 243.6 | 392.4 / 244.4 |
| after 10 min: core | 177.7 / 114.0 | 176.8 / 113.0 |
| after 10 min: web process | 207.4 / 147.7 (anon 68.6) | 189.2 / 129.5 (anon 50.2) |
| after 10 min: total | 432.7 / 282.7 | 413.7 / 263.6 |
| idle CPU, minute 5–10 (Overview visible, no input) | 3.01 % | 3.03 % |
| background CPU, window hidden 120 s | 0.12 % | 0.12 % |
| web RSS growth, start → 10 min | 3.32 MB/min | 1.58 MB/min |

Longer runs, Processes view, run at the same time as each other (so PSS is split between them, and I compiled and ran tests on the VM between minute 10 and 20 of the 60-minute run): before 30 min (`s5-before-processes-30min-raw.txt`), after 60 min (`s5-after-processes-60min-raw.txt`). Web process anon RSS in MB; total RSS in MB; total CPU in % of one core:

| point | before: web anon | before: total RSS | before: CPU | after: web anon | after: total RSS | after: CPU |
|---|---|---|---|---|---|---|
| at start | 41.5 | 406.1 | – | 38.4 | 402.8 | – |
| 1 min | 64.5 | 431.7 | 5.78 % | 48.3 | 415.3 | 4.70 % |
| 5 min | 131.8 | 499.8 | 4.76 % | 77.1 | 445.0 | 3.76 % |
| 10 min | 147.4 | 516.3 | 4.51 % | 80.7 | 449.3 | 3.68 % |
| 20 min | 144.3 | 514.8 | 4.35 % | 67.0 | 437.3 | 3.65 % |
| 30 min | 132.5 | 504.1 | 4.37 % | 87.3 | 459.4 | 3.46 % |
| 45 min | – | – | – | 76.9 | 450.8 | 3.59 % |
| 60 min | – | – | – | 73.1 | 447.6 | 3.74 % |
| hidden 120 s | 132.5 | 500.3 | 0.11 % | 73.3 | 444.3 | 0.08 % |

What the numbers show:

- Before, the web process grew by about 75–105 MB anon in the first 10 minutes and then stayed at about 120–150 MB: it levels off, but at a high level. After, it moves between about 65 and 90 MB: a 5-second sampler on the web process between minute 32 and 64 of the 60-minute run saw anon RSS 64.7–90.4 MB and RSS 206.5–233.3 MB. That range is the JavaScript garbage that JavaScriptCore collects at about 32 MB (see above), not a leak.
- Growth rate of the web process RSS after the first 10 minutes: before −0.75 MB/min (minute 10 → 30); after −0.15 MB/min (minute 10 → 60) and −0.47 MB/min (minute 30 → 60). Over the whole run: before 3.10 MB/min (0 → 30 min), after 0.61 MB/min (0 → 60 min).
- Core process: anon RSS 38.7 → 47.8 MB over 60 minutes. That is the sample history filling up to 3,600 samples (1 s interval), as in "Memory cost of the history"; it stops at the cap.
- Processor: in the Processes view the web process used 1.92 % instead of 2.84 % of one core; the Overview is unchanged (3.03 % against 3.01 %). Hidden, both builds use 0.10–0.12 % in total.
- Not explained: in the 60-minute run the web process reached a peak RSS of 333.3 MB once, between minute 10 and 20, while I was compiling and running tests on the same VM; at the marks before and after it was 222.5 and 208.8 MB. The 5-second sampler was started only after that. A 9-minute run of the fixed build with three busy loops on the 4 vCPUs (e15) peaked at 223.5 MB, so processor load alone did not reproduce it. The 10-minute runs without load peaked at 236.3 MB (after) and 313.0 MB (before).
- Windows (WebView2) and macOS were not measured. V8 and WebKit differ in how `toLocaleString` is implemented, so the effect there is unknown.
