# OpenFPS (working name)

Frame time monitor and benchmark recorder for games. OpenFPS reads frame times from documented outputs of tools that the user installs and starts (Intel PresentMon on Windows, MangoHud logs on Linux, CSV files of both), adds system telemetry of this computer, computes statistics, stores benchmark runs, compares them and exports the results. Its overlay is a separate window.

Version 0.1.0. Licence Apache-2.0.

## What it does

- **Live monitor**: frame time graph of the last seconds, FPS, frame time, 1 % low of the last 10 s, CPU load (total and per core), RAM, GPU load, VRAM, CPU and GPU temperature. Every value that cannot be read is shown as "unavailable" together with the reason (for example "NVML: NVIDIA driver library not found").
- **Frame sources**
  - *PresentMon (Windows)*: OpenFPS starts the PresentMon console program that the user downloaded and configured (`--output_stdout --no_console_stats --stop_existing_session --session_name OpenFPS [--process_name <game>] [extra arguments]`) and reads its CSV stream. The exact command is shown before it is used. Without a process name OpenFPS follows the first application that is not on an ignore list (`dwm.exe`, `explorer.exe`, OpenFPS itself, WebView2, PresentMon).
  - *MangoHud log (Linux)*: OpenFPS follows the newest log (`<game>_YYYY-MM-DD_HH-MM-SS.csv`, not `_summary.csv`) that MangoHud writes into the configured folder after the capture was started.
  - *Synthetic*: a software frame source for tests, only offered when `OPENFPS_SYNTHETIC=1` is set. Its sessions are marked "Synthetic" everywhere.
- **Benchmark recording**: start and stop with the button or F9 (while OpenFPS has the keyboard focus), optional delay before the start (0–600 s) and optional fixed duration (1 s – 24 h). A run is saved in SQLite with its frame times, telemetry samples (1 per second) and system information (OS, kernel, CPU, cores, RAM, GPU names). If the frame source stops during a recording, the frames so far are saved with a note.
- **Import** of PresentMon 1.x and 2.x CSV files (with a choice of process if the file contains several) and MangoHud CSV logs (system header line, telemetry columns, 1-second telemetry averages).
- **Performance history**: sortable, searchable list with source filter, rename (F2), notes, delete (Del), context menu; details with all statistics, telemetry average/maximum, system and notes; frame time graph of the whole run.
- **Stutters**: number, stutters per minute, longest stutter and share of time for every run, red marks in the frame time graph and a list; a click on an entry shows the 3 s around it, "Whole run" goes back. The same values are in the comparison, the JSON export and the reports (reports list the 20 longest). MangoHud logs show "not available", because their rows are samples and not single frames.
- **Games**: the history grouped by process name (upper and lower case do not matter) with an optional display name, number of runs, latest and best average FPS and 1 % low, a trend line, "Compare the last two", hints when two runs are not comparable, and the spread over repeated runs.
- **What limits the frame rate?**: a cautious hint per run ("mostly graphics card", "mostly processor", "probably limited by a frame limit or V-Sync" or "unclear") with the numbers behind it. See the rule below.
- **Comparison** of two runs: table with difference and percentage (the better value is marked), percentile curve and both frame time graphs on one time axis.
- **Export**: frame times as CSV (`frame,time_ms,frametime_ms,fps`), telemetry as CSV, session as JSON (with the definitions below), report as Markdown and as HTML (one run or a comparison; the HTML report has inline SVG graphs and no scripts). Reports in English or German.
- **Overlay**: a separate always-on-top, transparent, click-through window without decorations and without a taskbar entry. Configurable values (FPS, frame time, 1 % low, CPU, GPU, VRAM, RAM, temperatures, small frame time graph), corner, distances, background opacity and font size, with a live preview in the main window. "Move…" makes the window draggable; "Keep this position" stores the position and makes it click-through again.
- English (en-GB) and German (de-CH, for example 03.12.2026 and 1’234.50), light and dark theme, keyboard shortcuts (F9, Ctrl+O import, Ctrl+E export, Ctrl+F search, Ctrl+1…6 views, F2, Del, arrow keys in the history).

## What it does not do

- No injection into games, no DLL or API hooking, no reading of game memory, no kernel driver, no interaction with anti-cheat systems. The overlay is never drawn inside the game; it is an ordinary window on top of it. Exclusive full-screen games cover all other windows, so the overlay is only visible with borderless or windowed mode.
- OpenFPS does not download, install or update PresentMon or MangoHud and does not enable MangoHud. It starts only the PresentMon program that the user entered.
- OpenFPS never asks for administrator rights. PresentMon needs administrator rights or membership in the local group "Performance Log Users" for ETW; OpenFPS detects both (token elevation and the group SID S-1-5-32-559), shows the result and explains how to grant access. If PresentMon stops with "access denied", the error says so.
- No values are estimated or invented: a value that the sources do not provide stays "unavailable" with its reason.
- The hint about the limit is not a measurement of the cause. OpenFPS does not know the resolution or the graphics settings of a game (no source reports them), so it cannot check them when runs are compared; it says so.
- No cloud, no accounts, no network access.

## Statistics (exact definitions)

All statistics use the frame times (ms) of a run in their order.

- Average FPS = number of frames × 1000 / sum of frame times.
- Percentiles use the nearest-rank method: Pp = the value at rank ⌈p × n / 100⌉ of the sorted frame times (rank at least 1).
- 1 % low = 1000 / P99 frame time; 0.1 % low = 1000 / P99.9 frame time. (This is the "percentile" definition. Some tools instead average the slowest 1 % of frames; those numbers are lower and not comparable.)
- Frame time average, minimum, P50, P90, P95, P99, P99.9, maximum and standard deviation (population).
- Stutter (OpenFPS's own definition): a frame from the 6th frame on that is longer than 2 × the median of up to 30 preceding frames and at least 8 ms longer than this median. Reasons: 2 × means the frame took the time of more than two normal ones; 8 ms is about one refresh of a 120 Hz screen, so short outliers at very high frame rates (for example 4 ms → 9 ms) do not count; the median of the frames before is not moved by single outliers. Stutter time is the sum of the frame times of these frames, the share is stutter time / duration, and stutters per minute = number × 60 000 / duration (ms).
- Live FPS = frames of the last second × 1000 / their frame time sum; live 1 % low uses the last 10 s.
- MangoHud logs: MangoHud writes one row per `log_interval`, not one per frame. If the sum of the logged frame times differs from the elapsed time by more than 10 %, the session is marked "Sampled" and the lows are only an approximation.

These definitions are tested against hand-computed values in `crates/openfps-core/tests/stats.rs`.

## Telemetry sources

- CPU load (total and per core) and RAM: `sysinfo`.
- GPU load, VRAM and GPU temperature: NVML (loaded at run time if the NVIDIA driver provides it; nothing is bundled), Linux sysfs for amdgpu (`gpu_busy_percent`, `mem_info_vram_*`, hwmon temperature) and i915/xe, Windows DXGI adapter list plus PDH counters "GPU Engine" and "GPU Adapter Memory". PDH has no temperature; GPU temperature on Windows needs NVML.
- CPU temperature: `sysinfo` components (hwmon on Linux, with k10temp, coretemp, zenpower and cpu_thermal preferred; WMI thermal zone on Windows, which usually needs administrator rights and is missing on many PCs).
- MangoHud logs carry their own telemetry (CPU/GPU load, temperatures, VRAM, RAM); an all-zero column counts as "not supported or not enabled".
- System telemetry runs on its own thread ("openfps-telemetry"), which is created on the first request after the main window is open; all COM, WMI, PDH, DXGI and NVML calls happen on that thread. If a source panics, or does not answer within 15 s, all system values become "unavailable" with the reason and the app keeps running. `openfps sources` takes one real sample and prints it (used as the CI smoke test on Windows and Linux).

## Comparable runs and spread

- Two runs get a hint if the application differs, the source differs (PresentMon live and PresentMon CSV count as the same), one is at least twice as long as the other, or the graphics driver, graphics card or processor differ and both are known.
- The spread uses the runs of a game that have no such hint against the latest one. With three or more, OpenFPS shows the mean and the sample standard deviation (FPS and %).
- The difference between two runs is "within the usual spread" if it is not larger than 2 × the standard deviation of the comparable runs without the later of the two. With few runs this is only a rough guide.

## What limits the frame rate? (rule)

OpenFPS's own rule. It uses the telemetry samples that contain both GPU load and load per core, and takes the median of the GPU load and the median of the busiest core.

| Result | Condition |
|---|---|
| mostly graphics card | GPU ≥ 95 % |
| mostly processor | GPU < 85 % and busiest core ≥ 90 % |
| probably a frame limit or V-Sync | GPU < 85 %, busiest core < 80 % and at least 90 % of the frames within ±10 % of the median frame time (not for MangoHud rows) |
| unclear | everything else, fewer than 5 such samples, such samples in less than half of all samples, or load not recorded (all imported files: they have no load per core) |

## Data

- The database has a version number (`user_version`). Databases of the first version (0) are updated when they are opened: the stutter values of the stored runs are computed again from their frame times with the current rule, so the count of an old run can become smaller. Nothing else is changed.

- Database `openfps.sqlite` (WAL) in the app data folder: `%LOCALAPPDATA%\org.openecosystem.openfps` on Windows, `$XDG_DATA_HOME` or `~/.local/share/org.openecosystem.openfps` on Linux. `OPENFPS_DATA=<folder>` (or `--data` for the CLI) uses another folder.
- Imported files are read only (up to 512 MiB); they are never changed.
- Environment variables for tests: `OPENFPS_SYNTHETIC=1` enables the synthetic frame source, `OPENFPS_FAKE_TELEMETRY=1` replaces system telemetry with a synthetic sampler.

## Command line

```
openfps stats <file> [--process <name>] [--json]
openfps import <file> [--process <name>] [--name <name>]
openfps list [--json] | show <id> | compare <a> <b> | delete <id>
openfps export <id> [<id2>] --dir <folder> [--format csv,telemetry,json,md,html] [--lang en|de]
openfps record --source presentmon|mangohud|synthetic --duration <s> [--delay <s>] [--name <name>]
openfps sources
```

## Verification

All results below were measured on 2026-12-10 in a cloud VM (Linux 6.18, 4 vCPU shared with other builds, no GPU, rustc 1.97.0, Node 22.23.5, Playwright 1.63.0 with Chromium, WebKitGTK through tauri-driver under Xvfb). All test data is synthetic and lives in temporary folders that are deleted afterwards (`KEEP=1` keeps the native test folder). The capture fixtures in `crates/openfps-core/tests/fixtures` were written by hand following the documented column headers of PresentMon 1.x, PresentMon 2.x and the MangoHud log writer; see the README.txt there. They are not real captures and nothing in them is a measurement.

| Suite | Command | Result |
|---|---|---|
| Core unit tests (statistics helpers, PresentMon/MangoHud headers, sysfs GPU reader with a fake folder, access classification, dates, isolated telemetry thread with a panicking and a hanging fake source) | `cargo test -p openfps-core --lib` | 21 passed |
| Parsers (PresentMon 1.x and 2.x, MangoHud log and sampled log, summary file and unknown format rejected) | `cargo test -p openfps-core --test parsers` | 11 passed |
| Statistics against hand-computed values | `cargo test -p openfps-core --test stats` | 8 passed |
| Recorder with a scripted frame source (delay, duration, stop, cancel, source failure) | `cargo test -p openfps-core --test recorder` | 5 passed |
| Frame sources (MangoHud log tail, a fake PresentMon shell script, "access denied" classification; Unix only) | `cargo test -p openfps-core --test sources` | 5 passed |
| Stutter rule, limit rule, comparability, spread, exports, and migration of a database written by the version before (`tests/fixtures/openfps-0.1.0.sqlite`) | `cargo test -p openfps-core --test analysis` | 7 passed |
| Service commands (import, settings validation, export, comparison, recording with telemetry) | `cargo test -p openfps-core --test service` | 5 passed |
| CLI integration (including `openfps sources` with one real telemetry sample of this computer) | `cargo test -p openfps-cli` | 5 passed |
| Tauri commands and overlay window logic with the Tauri mock runtime (not a GUI test) | `cargo test -p openfps-app` | 4 passed |
| Frontend unit tests | `npm test` (vitest) | 17 passed |
| Browser end-to-end (Vite + Chromium, real CLI through the dev bridge) | `node e2e/ui.e2e.mjs` | 23 passed, 0 failed |
| Native GUI (built debug app, WebKitGTK, Xvfb) | `xvfb-run -a -s "-screen 0 1280x800x24" node e2e/native.e2e.mjs` | 6 passed, 0 failed |
| Native window sizes 1280×720 to 3840×2160 (no cut-off, no horizontal scroll) | `xvfb-run -a -s "-screen 0 3900x2200x24" node ecosystem/tools/native-sizes.mjs <dir> openfps` | 5 ok |
| Lint | `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all --check`, `npm run typecheck` | clean |

The rows for the analysis, frontend and browser tests were updated on 2026-12-22; the native GUI and window size tests were not repeated after stutters, games and the limit hint were added.

The browser test imports the fixtures and checks that the statistics shown equal the CLI output, imports a generated 100,000-frame capture, records a timed synthetic benchmark, starts and stops a recording with F9, follows a MangoHud log written during the capture, compares two runs, exports reports and checks the files, saves frame source and overlay settings and reloads, switches to German and checks Swiss formats, and takes the screenshots. The native test imports a CSV, records a synthetic run with live telemetry of the VM, opens the overlay window (checks that a second window "overlay" exists and is click-through), moves and locks it, hides it and exports a comparison report.

### Measured

- Frame time graph of a 100,000-frame run (preparation: cumulative times and P99.9 for the axis; drawing: min/max band per pixel column plus average line), headless Chromium, 1280×720 window, graph about 690 px wide: 72.4, 54.4, 62.6, 52.9 and 95.6 ms in five runs of the browser test (the VM was shared with other builds). The status bar of the dark screenshots shows the time measured for each window size.
- `openfps stats` of the same 100,000-frame PresentMon CSV (12.4 MB), debug build: 1.25–1.63 s in three runs, at most 31 MB resident memory.

No release build was measured. These numbers come from a shared VM and are only an indication.

## Not verified

- No run with a real game. PresentMon and MangoHud were never run here: the PresentMon process handling is tested with a shell script that prints PresentMon-style output, and the MangoHud tail with a file written by the test. Real PresentMon 1.x/2.x output and real MangoHud logs were not checked, only the documented formats.
- No GPU and no temperature sensor exists in the VM: NVML, amdgpu/i915 sysfs (tested only with a fake sysfs folder), DXGI/PDH, GPU temperature and CPU temperature were not verified on real hardware. In the VM every GPU value and both temperatures are shown as unavailable with their reasons.
- No run on Windows. The Windows code (PresentMon, ETW access check, PDH/DXGI, WebView2 overlay) was not compiled here: a cross-check with `--target x86_64-pc-windows-msvc` fails because the bundled SQLite needs the MSVC C toolchain. The CI workflow builds and tests on Windows.
- Always-on-top: under Xvfb there is no window manager, so the window reports "always on top: no"; the native test checks it only on Windows. The overlay background is black under Xvfb because there is no compositor; transparency needs one.
- Click-through and dragging were checked through the window state the app reports, not by clicking through the window.
- Accessibility was not checked with a screen reader.

## Limitations

- Exclusive full-screen games hide the overlay (it is a normal window).
- F9 works only while OpenFPS has the keyboard focus; there is no global hotkey (a global hotkey would need a system-wide keyboard hook). Use the delay to switch to the game.
- PresentMon: OpenFPS reads `MsBetweenPresents` (1.x: `msBetweenPresents`), falling back to `MsBetweenAppStart` and `FrameTime`. Display-based metrics are not used. When PresentMon exits, OpenFPS waits up to 2 s for its error output before it reports the error.
- Stutters are counted per frame and against the frames before them: after a lasting drop to less than half the frame rate, up to about 15 frames count as stutters until the median has followed.
- The graph spreads frames evenly over its width while its axis shows time, so in runs with very uneven frame times the position on the axis is approximate. The list shows the exact time.
- The limit hint uses the load per core once per second. Windows and Linux move threads between cores, so a game held back by one thread can stay below 90 % on every core; a graphics card that clocks down can report a high load. In such cases the hint is "unclear" or wrong.
- The order of runs uses the start time; for imported files this is estimated from the file date.
- MangoHud rows are samples, not frames (see above). MangoHud logs do not include the total RAM size.
- Telemetry is sampled once per second; short spikes between samples are not seen.
- The live graph keeps the last 10 seconds; the recording keeps every frame in memory until it is saved.

## Security

- No network access, no telemetry, no automatic downloads.
- The only external program OpenFPS starts is the PresentMon executable the user entered, with the arguments shown in the UI, without a shell and without elevation.
- Files are only read when the user imports them; exports are written to the folder the user chose (atomic write).
- HTML reports escape all text and contain no scripts. The app uses the Tauri CSP from `tauri.conf.json`.

## Layout

- `crates/openfps-core`: PresentMon and MangoHud parsers, statistics, frame sources, live engine and recorder, telemetry (sysinfo, GPU module), SQLite store, export, command dispatcher.
- `crates/openfps-cli`: `openfps` command line, including the hidden `ipc` and `serve` commands used by the browser test bridge.
- `app/`: React UI (`src/`), Tauri shell (`src-tauri/`, main window plus overlay window), browser and native tests (`e2e/`).

## Build and test

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
cd app && npm ci && npm run typecheck && npm test && npm run build
node e2e/ui.e2e.mjs        # needs target/debug/openfps (cargo build -p openfps-cli) or OPENFPS_BIN; SHOTS=<dir> saves screenshots
npx tauri build --debug --no-bundle
xvfb-run -a -s "-screen 0 1280x800x24" node e2e/native.e2e.mjs   # NATIVE_APP=<binary> optional
npm run tauri dev          # desktop app, Vite port 5226
```

`cargo test --workspace` also builds `openfps-app` without the Tauri custom protocol; run `npx tauri build --debug --no-bundle` again before the native test, otherwise the binary tries to load the Vite dev server.

The browser test starts Vite on port 5226 with a dev-only bridge (`/__bridge/call`, active only when `OPENFPS_BIN` is set) that sends every call to one `openfps serve` process. The bridge is Vite middleware, so no separate bridge port is used. The native test drives the app through WebDriver on port 4552 (native driver on 4553).

## Screenshots

`docs/screenshots/`, all with synthetic data. Browser screenshots (Chromium, from `SHOTS=<dir> node e2e/ui.e2e.mjs`): `openfps-monitor-light-1280.png` (live monitor with the synthetic source and the VM's telemetry), `openfps-history-light-1280.png` (100,000-frame run), `openfps-history-de-light-1280.png` (German, Swiss formats), `openfps-compare-light-1280.png`, `openfps-sources-light-1280.png`, `openfps-overlay-light-1280.png`, `openfps-history-dark-{1280,1920,2560,3440,3840}.png`, `openfps-compare-dark-1280.png`. Native app screenshots from the native test on Linux: `openfps-native-linux-webdriver.png` and `openfps-native-linux-xvfb.png` (whole Xvfb screen with the overlay window at the top left; black background because Xvfb has no compositor).

## Dependencies

Rust: tauri and tauri-plugin-dialog (MIT/Apache-2.0), serde and serde_json (MIT/Apache-2.0), rusqlite (MIT) with bundled SQLite (public domain), sysinfo (MIT), nvml-wrapper (MIT/Apache-2.0), windows (MIT/Apache-2.0), clap (MIT/Apache-2.0), anyhow (MIT/Apache-2.0), tempfile for tests (MIT/Apache-2.0). JavaScript: React and React DOM (MIT), @tauri-apps/api and @tauri-apps/cli (MIT/Apache-2.0), Vite and @vitejs/plugin-react (MIT), TypeScript (Apache-2.0), Vitest (MIT), Playwright for tests (Apache-2.0), OpenUI from this repository. `python3 ecosystem/tools/licences.py` reports for OpenFPS: cargo 455 packages (450 permissive, 5 weak copyleft), npm 85 packages (73 permissive, 12 weak copyleft), no strong copyleft.

Not bundled, used only if the user installs them: Intel PresentMon (MIT), MangoHud (MIT), the NVIDIA driver's NVML library.

## Licence

Apache-2.0, see `LICENSE`.
