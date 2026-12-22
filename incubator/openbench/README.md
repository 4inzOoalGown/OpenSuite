# OpenBench (working name)

Repeatable CPU, memory and storage benchmarks with run-to-run statistics. Command line plus a desktop app (Tauri 2 + React). Incubating inside OpenSuite; not released.

OpenBench measures this machine and reports what it measured, with the conditions. It has no ranking database, no reference scores and no "overall score". Each result stores the methodology version (`METHODOLOGY.md`, currently **1.1**; 1.1 only adds tests, so results of 1.0 stay comparable), the app version and build type, CPU model, thread count, RAM, OS, kernel, storage target, I/O mode, temperature (or why it is unavailable), the full configuration and the duration of each test.

## Status

**MVP.** All tests, the CLI, the desktop app and the safety rules below are implemented and tested on Linux. Windows and macOS code paths compile (Windows: `cargo check`/`clippy` for the core and CLI) but have **not run**. Temperature reading has only been tested with a simulated sensor because this VM exposes none.

## Tests

The full rules are in [`METHODOLOGY.md`](METHODOLOGY.md); `openbench tests` prints the fixed work of every test.

| Category | Tests | Unit |
|---|---|---|
| CPU, each single-core and multi-core (all logical threads by default) | integer (sort of 1 Mi pseudo-random 32-bit keys × 24), floating point (f64 matrix multiply 512 × 512 × 10), compression (DEFLATE level 6, `flate2` Rust backend, 8 MiB generated text × 2), decompression (inflate of that data × 12), SHA-256 (`sha2`, 32 MiB × 12), BLAKE3 (`blake3`, 32 MiB × 64) | Mkeys/s, GFLOP/s, MB/s |
| Memory, several threads (`memory.read_mt`, `write_mt`, `copy_mt`; not in Quick) | sequential read, write, copy; the buffer is split between all threads, 16 GiB in total per repetition | MB/s |
| Storage, 4 threads (`storage.rand_read_mt`, `rand_write_mt`; not in Quick) | random 4 KiB read and write with 4 threads, queue depth 1 each, on the same test file | IOPS, p50/p95/p99 latency, histogram |
| Memory (one thread) | sequential read, write, copy over a buffer (Quick and Standard 256 MiB); random access latency by pointer chasing through a single-cycle random chain (Sattolo) with 64 B stride | MB/s, ns per load |
| Storage (one thread, queue depth 1) | sequential write and read (1 MiB blocks), random 4 KiB read and write for a set time | MB/s, IOPS, p50/p95/p99 latency, histogram |

- **Determinism.** Inputs come from a SplitMix64 generator with a fixed seed. Every CPU repetition and every thread computes a checksum; checksums must match across threads and repetitions, otherwise the test fails.
- **Statistics.** N repetitions (default 3) plus an untimed warm-up for CPU and memory. Mean, median, min, max, sample standard deviation and coefficient of variation (CV) per test; every repetition is stored.
- **Profiles.**

  | Profile | Repetitions | Memory buffer | Storage test file | Random I/O per repetition |
  |---|---|---|---|---|
  | Quick | 3 | 256 MiB | 256 MiB | 3 s |
  | Standard | 5 | 256 MiB | 1 GiB | 10 s |
  | Custom | 1 to 20 | 16 to 4096 MiB | 16 MiB to 32 GiB | 0.1 to 60 s |

  Quick runs the 20 tests of methodology 1.0. Standard also runs the 5 tests with several threads, after the others; in Custom they can be selected. Custom can also set threads, warm-up, temperature limit, direct I/O and the test selection. The fixed work of the CPU tests is the same in all profiles.
- **Comparisons (rule 2).** A base set and a compared set of one or more runs each are compared test by test. Each side needs at least 3 samples, otherwise the verdict is "too few samples". With 3 or more runs per side the samples are the run means (spread *between* runs); otherwise they are the repetitions (spread *within* runs only, and the app and CLI say so). A difference is "better" or "worse" only if the 95 % confidence interval of Δ (Welch t interval of the difference of means, relative to the base mean) lies entirely beyond ±3 % **and** the interquartile ranges of the two sides do not overlap; otherwise it is "within noise". The app shows the rule, n, mean, median, IQR, Δ and the interval per test; the CLI prints the rule and the interval. Full rule in [`METHODOLOGY.md`](METHODOLOGY.md#comparisons-comparison-rule-2). Warnings appear when methodology, CPU, threads, build type, OS, work, memory size, I/O mode, storage settings or outcome differ between any of the runs.

## Then and now

Set a completed run as reference (history context menu, run conditions, results or the view "Then and now"). Every later comparable run then shows in one sentence whether this computer is as fast as before, slower or faster, overall and for processor, memory and storage. The sentences only count the verdicts of comparison rule 2; "as fast as before" is always said "within the spread", and too few samples are named as such. The view also shows a list of possible reasons to check and a trend chart per test (mean and min to max) over all comparable runs.

- **Comparable:** same processor model, threads, platform, profile, build type, work, memory buffer and warm-up, and methodology 1.0 or 1.1; for storage also the same I/O mode, file size, duration and mount point. There is one reference per such group, stored in `references.json` in the data folder. A reference is not removed when the history drops its oldest runs.
- **Possible reasons** come only from recorded facts: power source, power plan, processor load before the start, highest temperature, OpenBench version, operating system, kernel, memory size, free space and drive. Power source, power plan and load are recorded with new runs, without administrator rights; older runs show "not recorded".
- **It does not** prove a cause, tell apart two computers with the same processor model and platform, or measure the spread between whole runs (it compares two single runs; use Compare with 3 or more runs per side for that). There is no CLI command for it.

Rules and limits: [`METHODOLOGY.md`](METHODOLOGY.md#then-and-now).

## Storage safety

- Only a temporary file `openbench-<pid>-<random>.tmp` in a folder you choose is created (`create_new`). The folder must exist and be a folder (so block and character devices are refused). Device and system paths (`/dev`, `/proc`, `/sys`, `\\.\…`, `\??\…`, `\\?\GLOBALROOT…`) are refused on the given path and again on the canonical path (links into `/dev`), with "… is a device or system path. OpenBench only writes a temporary test file into a normal folder and never opens raw devices."
- Free space must be at least file size plus 64 MiB.
- **Direct I/O** where possible: `O_DIRECT` on Linux, `FILE_FLAG_NO_BUFFERING` on Windows, `F_NOCACHE` on macOS, with 4096-byte aligned buffers, offsets and sizes. If the file system refuses, the run falls back to cached I/O and every storage result is labelled **"may include OS cache"** (UI, CLI, CSV, JSON). Every write repetition ends with `fsync` (`sync_all`), which is included in the measured time (for random writes in the IOPS figure, not in the per-operation latency).
- The file is deleted after the storage tests, also on cancel, error or thermal stop (RAII guard; cancel and an injected I/O error are tested). After a crash the next run deletes the leftover file: a note in the data folder (`pending/`) names exactly this file, and it is deleted only if name, folder and size fit and no running OpenBench holds the note (tested with a killed process). Whether removal worked is stored in the result and shown; the tests check the folder is empty afterwards.

## Thermal safeguard and bounded durations

The CPU temperature is read with `sysinfo` (the CPU package/Tctl/core sensor) at the start and every 500 ms. Above the limit (default 90 °C) the run stops at the next check point and is marked "thermal stop". If no sensor is readable, the UI and CLI show "unavailable" with the reason and the safeguard is inactive. Durations are bounded: fixed work for CPU and memory tests, at most 60 s per random storage repetition, 300 s per sequential storage repetition, 20 repetitions. Cancel works at any point (desktop: Cancel or Esc; CLI: Ctrl+C).

## Desktop app

Toolbar (profile, Start/Cancel, progress, JSON/CSV export, settings), left navigation (Benchmark, Results, History, Compare, Then and now, System, Methodology; Alt+1…6, Then and now Alt+7), resizable inspector and chart panes, status bar with CPU, threads, RAM, temperature, methodology and version. Results: table, bar chart per category (bar = mean, whisker = min to max, dots = repetitions, each row on its own scale), inspector with repetitions, latency percentiles and distribution, and the full run conditions (label editable). History with search, context menu, delete with confirmation. German and English (de-CH formats `09.12.2026`, `1’234.50`; en-GB), light and dark theme. F5 starts, Esc cancels, Ctrl+E / Ctrl+Shift+E export JSON / CSV.

History is stored as one JSON file per run in the app data folder (`results/<id>.json`, at most 500 runs; `OPENBENCH_DATA` overrides the folder). Export: JSON (array of full results) and CSV (one row per test, 42 columns including conditions).

## CLI

```text
openbench info [--folder DIR] [--json]
openbench tests
openbench run [--profile quick|standard] [--tests cpu,memory,storage | ids] [--reps N] [--threads N]
              [--memory-mib N] [--folder DIR] [--file-mib N] [--duration S] [--no-direct] [--no-warmup]
              [--temp-limit C] [--label TEXT] [--json]
openbench history | show ID | compare BASE[,BASE…] OTHER[,OTHER…] | export --format csv|json --out FILE [IDS…] [--force] | delete ID
```

Storage tests run only with `--folder`. Any option besides `--profile`, or a test that is not in the profile, makes the run "Custom".

## Measured on this VM: Quick profile

**Environment.** Cloud VM, `Intel(R) Xeon(R) Processor @ 2.30GHz`, 4 vCPU (4 cores, 4 threads, hypervisor flag set), 15.7 GiB RAM, Ubuntu 24.04, kernel 6.18.44-fc-v1422, rustc 1.97.0, OpenBench 0.1.0 **release build**, methodology 1.0. Storage target: folder on `/tmp`, ext4 on `/dev/vda` (virtio disk, reported as rotational by the guest), direct I/O (`O_DIRECT`). CPU temperature: unavailable (no sensors exposed). Run on 2026-12-09, 16:10–16:13 UTC.

**Noise.** Other agents were compiling Rust and running headless Chrome on the same 4 vCPUs during these runs (`ps` right after the third run: `rustc` at 97 % CPU, several `chrome-headless` processes). The multi-core results are affected most. The virtual disk is backed by the host, whose cache may serve "direct" I/O, so storage numbers are not the speed of a physical disk. Treat all numbers below as this VM at that moment, not as a property of the CPU model.

Command (three times in a row, each about 55 s):

```bash
openbench run --profile quick --folder /tmp/…/ob-bench/disk --label quick-vm-N
```

Raw output of run 1:

```text
OpenBench 0.1.0 (release build), methodology 1.0
run 20261209-161021-423b  2026-12-09 16:10:21 UTC  profile Quick, 3 repetitions, warm-up on
CPU Intel(R) Xeon(R) Processor @ 2.30GHz (4 cores, 4 threads, virtual machine), RAM 15.7 GiB, Ubuntu 24.04 (linux-x86_64), kernel 6.18.44-fc-v1422
CPU temperature: unavailable (no temperature sensors are exposed to this user)
storage: 256 MiB test file in /tmp/claude-0/s/799118540260/scratchpad/ob-bench/disk [/dev/vda ext4 hdd], 3 s per random repetition, I/O direct (o_direct)
test file deleted

test                   thr     unit        mean         min         max     stdev    CV%  notes
cpu.integer.single       1  Mkeys/s       59.37       55.53       63.78     4.153   7.00
cpu.integer.multi        4  Mkeys/s       194.0       183.3       206.6     11.75   6.06
cpu.float.single         1  GFLOP/s       7.290       6.602       8.072     0.739  10.14
cpu.float.multi          4  GFLOP/s       14.72       8.208       18.30     5.652  38.39
cpu.compress.single      1     MB/s       39.65       37.27       40.86     2.063   5.20
cpu.compress.multi       4     MB/s       139.5       131.6       154.1     12.65   9.07
cpu.decompress.single    1     MB/s       288.5       272.1       320.1     27.35   9.48
cpu.decompress.multi     4     MB/s        1005       977.8        1021     23.98   2.39
cpu.sha256.single        1     MB/s        1049       941.3        1119     94.81   9.03
cpu.sha256.multi         4     MB/s        4278        4249        4331     45.37   1.06
cpu.blake3.single        1     MB/s        4929        4498        5219     381.0   7.73
cpu.blake3.multi         4     MB/s       16421       14467       18983      2318  14.12
memory.read              1     MB/s        7588        7513        7735     126.8   1.67
memory.write             1     MB/s        5726        5500        5885     200.9   3.51
memory.copy              1     MB/s        5652        5353        6093     389.7   6.89
memory.latency           1       ns       224.0       212.1       238.6     13.46   6.01
storage.seq_write        1     MB/s       948.1       560.8        1227     346.2  36.51
storage.seq_read         1     MB/s        1303        1228        1369     71.02   5.45
storage.rand_read        1     IOPS       12181       11547       12825     639.2   5.25  p50 73.6 µs, p95 115.3 µs, p99 216.1 µs; 49.9 MB/s
storage.rand_write       1     IOPS       11963       11691       12104     235.9   1.97  p50 73.5 µs, p95 122.8 µs, p99 237.0 µs; 49.0 MB/s

Completed in 55.7 s
```

Means of the three runs (runs 2 and 3 completed in 58.3 s and 53.9 s; every run deleted its test file), with the spread between runs:

| Test | Unit | Run 1 | Run 2 | Run 3 | CV between runs | CV within runs (1 / 2 / 3) |
|---|---|---|---|---|---|---|
| cpu.integer.single | Mkeys/s | 59.37 | 57.97 | 61.29 | 2.8 % | 7.0 / 4.4 / 5.7 % |
| cpu.integer.multi | Mkeys/s | 194.0 | 187.3 | 146.8 | 14.5 % | 6.1 / 5.1 / 16.7 % |
| cpu.float.single | GFLOP/s | 7.290 | 5.958 | 5.358 | 15.9 % | 10.1 / 15.5 / 9.7 % |
| cpu.float.multi | GFLOP/s | 14.72 | 14.72 | 14.50 | 0.9 % | 38.4 / 12.8 / 13.0 % |
| cpu.compress.single | MB/s | 39.65 | 40.46 | 39.76 | 1.1 % | 5.2 / 0.8 / 3.0 % |
| cpu.compress.multi | MB/s | 139.5 | 99.46 | 121.3 | 16.7 % | 9.1 / 7.8 / 3.2 % |
| cpu.decompress.single | MB/s | 288.5 | 297.1 | 300.8 | 2.1 % | 9.5 / 19.1 / 10.3 % |
| cpu.decompress.multi | MB/s | 1005 | 594.9 | 990.7 | 27.0 % | 2.4 / 9.3 / 27.1 % |
| cpu.sha256.single | MB/s | 1049 | 1089 | 1126 | 3.5 % | 9.0 / 3.2 / 3.0 % |
| cpu.sha256.multi | MB/s | 4278 | 2912 | 5433 | 30.0 % | 1.1 / 11.5 / 9.1 % |
| cpu.blake3.single | MB/s | 4929 | 5043 | 5683 | 7.8 % | 7.7 / 25.1 / 18.6 % |
| cpu.blake3.multi | MB/s | 16421 | 11896 | 22448 | 31.3 % | 14.1 / 18.4 / 9.4 % |
| memory.read | MB/s | 7588 | 8256 | 9307 | 10.3 % | 1.7 / 7.1 / 9.3 % |
| memory.write | MB/s | 5726 | 6441 | 7215 | 11.5 % | 3.5 / 2.7 / 4.3 % |
| memory.copy | MB/s | 5652 | 5408 | 5671 | 2.6 % | 6.9 / 1.4 / 1.1 % |
| memory.latency | ns | 224.0 | 235.5 | 186.7 | 11.8 % | 6.0 / 9.6 / 10.2 % |
| storage.seq_write | MB/s | 948.1 | 1395 | 1525 | 23.5 % | 36.5 / 35.7 / 2.6 % |
| storage.seq_read | MB/s | 1303 | 1432 | 1423 | 5.2 % | 5.5 / 27.1 / 4.3 % |
| storage.rand_read | IOPS | 12181 | 11777 | 13768 | 8.4 % | 5.3 / 5.3 / 3.1 % |
| storage.rand_write | IOPS | 11963 | 11169 | 13056 | 7.9 % | 2.0 / 6.1 / 4.7 % |

Random 4 KiB latency p99 was 141–267 µs for reads and 167–369 µs for writes across the three runs; p50 stayed at 69–75 µs.

What this shows: single-thread CPU tests with little memory traffic (integer, compression, decompression, SHA-256) were within about 4 % between runs. Multi-core tests, memory bandwidth and storage moved by 10–31 % between runs on this shared VM, often more than their within-run CV suggests. With the comparison rule of that version (rule 1: max(3 %, 2 × CV)), `openbench compare` run 1 → run 3 marked `cpu.sha256.multi` (+27 %), `cpu.blake3.multi` (+37 %), `memory.read`, `memory.write` and `storage.rand_read` as "better" although nothing changed except the load from other processes: that rule only saw the variation inside each run. Rule 2 (above) replaces it: compare sets of at least 3 runs per side so the spread between runs is measured. Rule 2 has been tested with synthetic sample sets only (see Verification); these three VM runs were not repeated with it, and no hardware numbers have been measured for it.

The browser and native screenshots and the e2e runs use the **debug** build with small custom settings; their numbers are not measurements and the app says so ("Measured with a debug build of OpenBench").

## Verification

All on the VM above, 2026-12-09, Node 22.23.5, Playwright 1.63.0, WebKitGTK through `tauri-driver`. Re-run on 2026-12-10 after comparison rule 2 (same VM type, debug builds with `CARGO_TARGET_DIR=/home/user/cargo-target-new`): the counts below are from that re-run; the Windows type check was not repeated (the change has no platform-specific code).

| Kind | Command | Result |
|---|---|---|
| Rust unit tests (statistics, comparison rule 2 with synthetic sample sets: clear improvement, clear regression, noisy overlap, overlapping IQR, too few samples, no spread, t quantiles; PRNG test vector, workload determinism and checksums, memory plans and pointer chain, storage device refusal, temp file removal on drop, sensor selection) | `cargo test --locked --workspace` | core unit 28 passed |
| Rust integration (short runs of all 20 tests through the service, CPU repeatability, cancel during prepare and measure of storage tests deletes the file, injected I/O error deletes the file, cached-mode labelling, direct I/O on Linux, thermal stop with a fixed and a rising simulated sensor, invalid configs, history/compare/export, run sets with synthetic runs: one run each says "better", three runs each with the same values says "within noise", folder check) | same | core integration 12 passed |
| CLI (run, history, show, compare incl. rule line and a comma-separated run set, export; storage run leaves no file; device refused; thermal limit; `ipc` cancel through stdin) | same | 4 passed |
| Tauri commands on the **mock runtime** (not a GUI test): run, history, compare (single runs and a run set), export, delete, device refusal, stale cancel, thermal stop | same | 4 passed |
| Lint and format | `cargo clippy --locked --workspace --all-targets -- -D warnings`, `cargo fmt --all --check` | clean |
| Windows type check (2026-12-09 only) | `cargo check --locked --target x86_64-pc-windows-msvc -p openbench-core -p openbench-cli --features blake3/pure`, clippy for the core on that target | passed (type check only; `blake3/pure` because the BLAKE3 assembly needs `ml64.exe`, which this Linux host lacks) |
| Frontend | `npm run typecheck`, `npm test`, `npm run build` | passed; vitest 13 passed (formatting incl. de-CH and the confidence interval, statistics, chart scales, histogram positions, config, estimates, filters, CSV; dictionary completeness) |
| Browser e2e (Chromium through the dev-only CLI bridge) | `node e2e/ui.e2e.mjs` | 20 passed, 0 failed: device folder refused, folder info, custom settings, a 9-test run with live progress and file deleted, inspector with latency distribution, label edit, JSON and CSV download, cancel during a 20 s random read with the file deleted, thermal stop (simulated 97 °C), history search and context menu, compare (2 repetitions give "too few samples", rule text in the inspector), delete, run sets with six synthetic results (one run each: "better"; three runs each: "within noise", run-mean basis, chips, removal brings back the within-run note, assessment column fully visible), system and methodology views, German + dark + de-CH formats, no overflow at 1280×720, 1920×1080, 2560×1440, 3440×1440, 3840×2160, no console errors |
| **Native GUI** (Tauri app, WebKitGTK, Xvfb) | `npx tauri build --debug --no-bundle`, then `NATIVE_APP=…/debug/openbench-app xvfb-run -a -s "-screen 0 1280x800x24" node e2e/native.e2e.mjs` | 5 passed, 0 failed: Tauri IPC and inventory, device refusal, 5-test run with `O_DIRECT` and file deleted, cancel with file deleted, history and comparison with the rule text |
| CLI smoke | `cargo run --locked -q -p openbench-cli -- --help` | exit 0 |
| Release quick profile | see above | 3 runs completed |

Re-run on 2026-12-22 after "Then and now" and the tests with several threads (Linux VM, debug builds, other builds running in parallel; tests use synthetic numbers and tiny runs, no speeds were measured):

| Kind | Result |
|---|---|
| `cargo test --locked --workspace` | 61 passed: core unit 34 (new: shared memory buffer, leftover files, power files), core integration 13 and 5 (new: runs and an export written by the unchanged 1.0 build open, stay comparable and show "not recorded"; area sentences, reasons, references), CLI 5 (new: a killed run is cleaned up by the next run), Tauri commands on the mock runtime 4 |
| `cargo clippy --locked --workspace --all-targets -- -D warnings`, `cargo fmt --all --check` | clean |
| `cargo check --locked --target x86_64-pc-windows-gnu -p openbench-core -p openbench-cli --features blake3/pure` | passed (type check only) |
| `npx tsc --noEmit`, `npx vitest run` | clean, 18 passed |
| `node e2e/ui.e2e.mjs` | 23 passed, 0 failed, also with the fonts of the CI machines; "Then and now" in German fits at 960, 1280 and 1920 px |

## Not verified / limitations

- **Power source and power plan** were tested with sample files (Linux) only; this VM has neither. The Windows calls are type-checked but have not run. macOS records neither.
- **Tests with several threads** ran only with tiny work; no real measurements exist yet. On Windows each thread opens the test file itself (untested), because one shared handle would serialise the requests.

- **Windows and macOS have not run.** `FILE_FLAG_NO_BUFFERING`, `F_NOCACHE`, Windows positioned I/O, sensor names and the Windows native e2e (written to pass there; CI runs it) are untested locally.
- **Temperature**: no sensor on this VM, so real readings and the safeguard with a real sensor are not verified; the safeguard is tested with a simulated sensor (`--fake-temp` / `OPENBENCH_FAKE_TEMP_C`, hidden test hooks).
- Direct I/O on file systems that refuse it (tmpfs, some network file systems) falls back to cached mode; this path is tested by forcing cached mode, not on such a file system.
- Storage numbers on this VM go through the hypervisor; physical SSDs/HDDs, USB media and network drives were not measured.
- The storage test with several threads uses 4 threads with queue depth 1 each; deeper queues are not tested.
- The 1.0 memory tests use one thread and do not show the full bandwidth of multi-channel systems; the tests with several threads do more, but threads are not pinned.
- The methodology text in the app is English in both languages.
- Comparison rule 2 is verified with synthetic sample sets and synthetic runs only. Whether 3 runs per side are enough on a given machine depends on how much whole runs vary there; this has not been measured on physical hardware. A comparison of single runs still sees only the variation inside each run (the app and CLI show a note).
- The 95 % interval treats the base mean as exact (no uncertainty in the denominator) and assumes roughly normal samples; with 3 samples per side the IQR is a coarse spread measure.
- Native screenshots are 1280×800 only; the browser screenshots cover the other sizes.

## Layout

| Path | |
|---|---|
| `METHODOLOGY.md` | Methodology 1.1 (embedded in the binary and shown in the app) |
| `crates/openbench-core` | `cpu`, `memory`, `storage` (direct I/O, temp file guard, device refusal), `system` (inventory, temperature), `stats`, `rng`, `run` (profiles, runner, progress, thermal stop), `facts` (power, load), `pending` (leftover test files), `history`, `compare`, `then_now`, `export`, `service` with `dispatch` |
| `crates/openbench-cli` | `openbench` binary, hidden `ipc` command used by the browser test bridge |
| `app/` | Tauri 2 + React 19 desktop app with OpenUI (`incubator/openui`) |

## Build and test

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
cargo build --release -p openbench-cli         # use a release build for real measurements
cd app && npm ci && npm run typecheck && npm test && npm run build
node e2e/ui.e2e.mjs                            # needs ../target/debug/openbench (OPENBENCH_BIN overrides); SHOTS=<dir> saves screenshots
npx tauri build --debug --no-bundle
xvfb-run -a -s "-screen 0 1280x800x24" node e2e/native.e2e.mjs   # NATIVE_APP=<binary>; WebDriver on port 4502
npm run tauri dev                              # desktop app, Vite port 5181
```

The browser test starts Vite on port 5201 with a dev-only bridge (`/__bridge/<cmd>`, active only when `OPENBENCH_BRIDGE_DATA` is set) that runs `openbench ipc` for every call. Tests use generated data in temporary folders and delete them afterwards (`KEEP=1` keeps them).

## Screenshots

Browser screenshots (Chromium through the CLI bridge, debug build, small custom runs) in `docs/screenshots/`: `openbench-setup-light-1280.png`, `openbench-running-light-1280.png`, `openbench-results-light-1280.png`, `openbench-history-light-1280.png`, `openbench-compare-light-1280.png`, `openbench-system-light-1280.png`, `openbench-then-now-light-1280.png` (English, light, 1280×720), `openbench-then-now-dark-1280.png` and `openbench-dark-{1280,1920,2560,3440,3840}.png` (German, dark). Native app (WebKitGTK under Xvfb, 1280×800): `openbench-native-linux-webdriver.png`, `openbench-native-linux-xvfb.png`.

## CI verification

Last verified run before this section was written: [48395454279](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48395454279) on commit 4ddb047, conclusion success.

- (CI run before comparison rule 2; the local re-run after it: 48 Rust tests, 13 vitest, 20 browser e2e, 5 native GUI; CI not yet re-run.)
- Linux (ubuntu-latest): 42 Rust tests, 13 vitest tests, 19 browser end-to-end tests, 5 native GUI tests (tauri-driver, Xvfb)
- Windows (windows-latest runner): 41 Rust tests, 13 vitest tests, 5 native GUI tests (msedgedriver, WebView2); NSIS and MSI installers installed, started and uninstalled by the installer smoke test
- Rust counts include Tauri mock-runtime tests; those are not GUI tests.
- Windows was verified only on the GitHub runner (Windows Server, virtual hardware). Standard user: in full regression run [48407692138](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48407692138) a new local account in the Users group only installed the NSIS build per user (no administrator rights), the app ran for 20 s as that user with its WebView2 process, and the same user uninstalled it. Not verified: physical Windows 10/11 PCs, an interactive desktop session of a standard user, display scaling of 125-200 % (the runner display is 1024x768). See ecosystem/WINDOWS-MANUAL-TEST.md.
- Builds are unsigned development builds.

## Licence

Apache-2.0, see `LICENSE`.
