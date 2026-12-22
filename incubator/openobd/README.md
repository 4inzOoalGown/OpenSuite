# OpenOBD (working name)

Read-only vehicle diagnostics for ELM327-compatible OBD-II adapters: vehicle identification, trouble codes with freeze frames, readiness monitors, live sensor data with graphs, a labelled fuel consumption estimate, data logging, reports and vehicle profiles. Desktop app (Tauri 2, React) and command line (`openobd`), version 0.1.0.

**Real adapters and real vehicles have not been tested.** Every result in this file comes from the built-in ELM327 simulator. The app shows "Simulator" for simulated connections and "Real adapter: not verified" for every serial or TCP connection.

## What it does

- Connects to ELM327-compatible adapters (and STN11xx chips in ELM mode) over a serial port (USB, or Bluetooth when the operating system offers it as a serial port: rfcomm on Linux, an outgoing COM port on Windows) or TCP (Wi-Fi adapters, usually `192.168.0.10:35000`). Protocol automatic (`ATSP0`) or manual (1 to 9).
- Reads, per control unit: supported-PID bitmaps, VIN, calibration IDs, CVNs and ECU names (mode 09), monitor status and readiness (PID 01), OBD standard, fuel type, fuel system, distance and time since codes were cleared, odometer when the vehicle reports PID A6.
- Reads stored (mode 03), pending (mode 07) and permanent (mode 0A) trouble codes and freeze frames (mode 02, frame 0) and decodes the codes (P/C/B/U, generic or manufacturer specific, subsystem from the code number).
- Live data for up to 16 PIDs from a table of 46 standard mode 01 PIDs, with value, minimum, maximum, raw bytes and the answering control unit; graphs for the last 30 to 300 seconds.
- Fuel consumption estimate (L/h and L/100 km), always labelled as estimate, see below.
- Logging to SQLite with a configurable row interval and row limit; CSV export.
- Reports (HTML for printing, Markdown, JSON) and an optional JSON file that OpenGarage can read.
- Readings (trouble codes, BMW faults, coding values, odometer if the car reports it) are passed on to OpenGarage on the same computer, see "Data". Can be switched off in the settings; simulator readings are never passed on.
- Vehicle profiles keyed by VIN (name, notes, fuel, engine displacement, volumetric efficiency), created automatically when a vehicle reports its VIN.
- Clearing trouble codes (mode 04), off by default, see below.
- Built-in ELM327 simulator for tests and demonstration, also as a loopback TCP server or Linux pseudo-terminal (`openobd simulate`).
- English and German (Swiss formats: 03.12.2026, 1’234.50), light and dark appearance.

## What it does not do

- No manufacturer-specific services, no UDS, no security access (0x27), no coding, no ECU flashing, no immobiliser or key functions, no odometer changes, no actuator tests, no writes of any kind except the single confirmed mode 04 request.
- No trouble code descriptions. No freely licensed list was available, so every code shows "Description not available".
- No manufacturer names from the VIN. The WMI table of NHTSA vPIC was not reachable from the development environment and no other freely licensed table was included; the app shows "Not available" with that reason.
- No Bluetooth LE adapters and no direct Bluetooth pairing.
- No J1939 (trucks), no mode 05/06/08 data.

## Vehicle communication

Only these commands can be sent; `elm::allowed` rejects everything else before it reaches the adapter (the check is unit tested):

| Command | Use |
|---|---|
| `ATZ` | Reset, read the adapter identification |
| `ATE0`, `ATL0`, `ATS1`, `ATH1`, `ATAT1` | Echo off, no line feeds, spaces on, headers on (to see which control unit answers), adaptive timing |
| `ATSPn` | Protocol 0 (automatic) to 9 |
| `ATI`, `AT@1`, `STI` | Adapter version, device description, STN chip identification (an STN chip answers `STI`, an ELM327 answers `?`) |
| `ATRV` | Supply voltage |
| `ATDPN` | Protocol found by the automatic search |
| `ATDP`, `ATSThh` | Allowed but not sent at the moment |

OBD requests (SAE J1979 / ISO 15031-5): mode 01 (one PID per request), mode 02 (freeze frame 0), mode 03, mode 07, mode 0A, mode 09 (one info type per request). Mode 04 can only be sent through the confirmed clear path.

Answers are parsed with headers: CAN 11 bit (`7E8`) and 29 bit (`18DAF110`) with ISO-TP single, first and consecutive frames, and ISO 9141-2 / ISO 14230 / J1850 messages (`48 6B 10 ...` with checksum check). Adapter messages are classified (`NO DATA`, `?`, `UNABLE TO CONNECT`, `CAN ERROR`, `BUS INIT: ...ERROR`, `BUFFER FULL`, timeout without prompt) and shown translated.

### Clearing trouble codes (mode 04)

- Off by default (Settings: "Allow clearing trouble codes (mode 04)"). The CLI uses the same setting.
- When on, "Clear codes…" first reads the engine speed. With the engine running (rpm above 0) the request is refused. The dialog then lists the consequences: stored and pending codes and freeze frames are erased, all readiness monitors are reset to incomplete, the vehicle may fail an emissions inspection until they complete, permanent codes stay, the MIL comes back if the fault is still present. The user must tick an acknowledgement.
- The service hands out a single-use confirmation token valid for 2 minutes. Right before mode 04 is sent, the engine speed is read again and the request is refused if the engine was started in the meantime. Mode 04 is sent exactly once to all control units; there is no batch or automatic clearing. The answer (which control units confirmed or refused) is stored as an event in the database, and codes and vehicle data are read again.
- The CLI (`openobd clear-dtcs`) asks the user to type `CLEAR` after printing the same consequences.

## Decoding

- PIDs: formulas from SAE J1979 (shown in the details pane, for example engine speed `(256 A + B) / 4`). Supported PIDs come from the bitmaps 00, 20, 40, …, per control unit.
- VIN: length and character check (no I, O, Q), region from the first character (ISO 3779 ranges), small manufacturer when position 3 is `9`, model year from position 10 (repeats every 30 years, so two candidates are shown; for North American VINs position 7 chooses between them), check digit (position 9) computed with the standard transliteration and weights; it is required only for North American VINs and is marked "not required" elsewhere.
- Trouble codes: two bytes per code, first two bits give P/C/B/U.

## Coding values

Reads identification and coding values as raw bytes, saves them, compares two readings and exports JSON (`openobd.coding` version 1). It never writes: only services 1A, 21, 22 and the fault request below pass the separate allowlist `elm::allowed_read`; there is no session change, no security access and no way to write values back. The engine must be off.

- BMW E series with CAN (X5 E70): tester 6F1, answers on 6xx, addresses 00 to DE. Per unit 1A 80, 1A 9B, 22 3FFF, 22 F150, 22 F101 and coding blocks 22 3000 to 3EFF. The normal reading leaves a page (30xx, 31xx, …) after 48 (30xx) or 16 refused blocks in a row; "Thorough" tries every block.
- K-line with KWP2000 (Peugeot 206): only the units that answer OBD on pin 7, usually the engine. 1A 80 to 9F and 21 80 to BF. The body computer (BSI) is not reached with an ELM327.
- Unit names come from the public E70 address table (https://emdzej.github.io/ediabasx-docs-sgbd/), not from the car. Units can refuse blocks; refused and unanswered blocks are recorded.
- Tested with the simulator only, not with a car or a real adapter.

## Fault codes of all BMW control units

BMW E series with CAN (X5 E70) only. Finds the units as above and asks each one for its fault memory with `18 02 FF FF` (KWP2000 ReadDTCByStatus), the only request with service 18 that passes `elm::allowed_read`. Each fault has a two-byte code and a status byte (ISO 14230-3: state, kind of fault, warning lamp). Nothing is cleared. The engine may run.

- Units that refuse, stay silent or answer with a wrong length are listed as not read, never as free of faults.
- The last result stays until the next connection and can be exported as JSON (`openobd.faults` version 1).
- No descriptions of BMW codes: no freely licensed list was available.
- Tested with the simulator only, not with a car or a real adapter.

## Fuel consumption estimate

Never measured. The method is shown next to the value:

1. PID 5E (engine fuel rate) when the vehicle reports it: shown as "reported", not estimated.
2. Petrol with MAF (PID 10): L/h = MAF g/s ÷ AFR ÷ 745 g/L × 3600. AFR is 14.7, multiplied by the commanded equivalence ratio (PID 44) when it is selected.
3. Petrol without MAF (speed-density): air g/s = rpm ÷ 120 × VE × displacement L × MAP kPa × 28.97 ÷ (8.314 × intake temperature K). Needs the engine displacement in the vehicle profile; VE defaults to 0.85.
4. Diesel without PID 5E: not available (air mass does not give the fuel quantity).
5. L/100 km = L/h ÷ km/h × 100, only from 5 km/h.

Assumptions: petrol density 745 g/L, stoichiometric operation; during fuel cut-off, enrichment or with ethanol blends the estimate is wrong.

## Simulator

`crates/openobd-core/src/sim.rs` answers like an ELM327 v1.5 (optionally with an STN1110): AT commands, protocol search (`SEARCHING...`), headers on and off, spaces on and off, multi-frame ISO-TP answers (VIN, CALIDs), `NO DATA`, `?`, `UNABLE TO CONNECT`, bus errors after a manual protocol mismatch, one-time `CAN ERROR`, PIDs that never answer (timeouts), negative response `7F 04 22` for mode 04 with the engine running. Scenarios:

- `can11`: petrol car, ISO 15765-4 CAN 11 bit 500 kbaud, engine (7E8) and transmission (7E9) control units, 3 stored, 1 pending, 1 permanent code, freeze frame for P0133.
- `can29`: diesel car, CAN 29 bit, PID 5E, network code U0100.
- `iso9141`: older petrol car on ISO 9141-2 (K-line headers and checksums), no MAF.
- `bmw_e70`: BMW with four control units on CAN 11 bit with extended addresses, for coding values and fault codes.
- `peugeot_206`: K-line (KWP2000), one engine control unit.
- `no_vehicle`: adapter answers, no control unit does.

All VINs, calibration IDs and values are invented. Live values change with time to give realistic graphs. `openobd simulate --tcp 127.0.0.1:0` (loopback only; other addresses are refused) or `--pty` (Linux and macOS) serves it for real serial and TCP paths.

## Data

SQLite database `openobd.sqlite3` in the data folder: settings, profiles, logs and their samples, reports, events. Desktop app: the Tauri app data folder (`org.openecosystem.openobd`); CLI: `%LOCALAPPDATA%\org.openecosystem.openobd`, `$XDG_DATA_HOME/org.openecosystem.openobd` or `~/.local/share/org.openecosystem.openobd`. `OPENOBD_DATA` or `--data` override both.

- Live polling interval 100 to 10,000 ms (default 500), logging interval 100 to 60,000 ms (default 1,000, at most one row per interval), row limit per log 1,000 to 10,000,000 (default 500,000; the log stops and is marked when reached), answer timeout 200 to 30,000 ms (default 2,000).
- Exports never overwrite: a new file name (`-2`, `-3`, …) is chosen. The folder must be an absolute path. CSV text cells that start with `=`, `+`, `-` or `@` are prefixed with `'`.
- Report JSON format `openobd.report` version 1. The OpenGarage file has format `openobd.garage-export` version 1: `exported_at`, `simulated`, `report_id`, `vehicle {vin, name, fuel_type, obd_standard}`, `odometer_km` and `odometer_source` (`obd_mode01_pid_a6` or null), `diagnostics {read_at, mil, dtcs [{code, kind, ecu}], readiness_incomplete, distance_since_clear_km}`. OpenGarage reads it with File → Read OpenOBD file.
- After connecting and after every reading a file `garage-outbox/obd-<id>.json` is written to the data folder (`openobd.garage-export` version 2: `id`, `session` (one per connection), `kind` `obd`, `bmw` or `coding`, `read_at`, `vehicle {vin, name}`, `odometer_km` and `diagnostics`, `bmw` or `coding`). It is written as `.part` and renamed; the newest 200 are kept. OpenGarage takes the files from there and deletes them.

## Command line

```
openobd ports
openobd scan --sim can11 | --serial /dev/ttyUSB0 [--baud 38400] | --tcp 192.168.0.10:35000 [--protocol 0-9] [--json]
openobd live --sim can11 --pids 0C,0D,05,10 --seconds 10 --interval-ms 500 [--log NAME]
openobd clear-dtcs --serial COM3          # needs the setting, engine off and typing CLEAR
openobd simulate --scenario can11 --tcp 127.0.0.1:0 | --pty
openobd coding --serial COM3 [--profile auto|bmw_e|kwp] [--deep] [--dir FOLDER] | codings | coding-diff A B
openobd faults --serial COM3 [--dir FOLDER]
openobd decode-vin VIN | decode-dtc P0133
openobd settings [--allow-clear true|false] [--poll-interval-ms N] [--log-interval-ms N] | profiles | reports | report-export | logs | log-export
```

## UI

Toolbar (connect, read codes, live data, record, create report, filter, settings), navigation (Connection, Vehicle, Trouble codes, Live data, Graphs, Logs, Reports, Vehicle profiles), details pane, status bar (connection, Simulator or not-verified mark, protocol, voltage, codes, MIL, live cycle time, recorded rows, data folder). Both side panes can be resized. Shortcuts: Ctrl+1 to Ctrl+8 views, Ctrl+F or `/` filter, F5 read again, Ctrl+L live data on/off, Ctrl+, settings, Del delete the selected log, report or profile, arrow keys in lists, context menus on code, value, log, report and profile rows. Values that are not available show the reason.

## Verification

All results were measured on 2026-12-10 in a cloud VM (Linux 6.18, 4 vCPU, rustc 1.97.0, Node 22.23, Playwright 1.63.0 with Chromium, WebKitGTK through tauri-driver under Xvfb). Test data is synthetic and lives in temporary folders that are removed afterwards (`KEEP=1` keeps them). Network tests use 127.0.0.1 only.

| Suite | Command | Result |
|---|---|---|
| Core unit tests (allowlist, frame parsing, PID formulas, DTC, VIN, fuel, simulator) | `cargo test -p openobd-core --lib` | 25 passed |
| Service tests with the simulator (connect, codes, freeze frames, clear flow, live data, logs, reports, profiles, errors) | `cargo test -p openobd-core --test service` | 9 passed |
| Transport tests: TCP loopback simulator, refusal of non-loopback and closed ports, Linux pseudo-terminal as serial port (CAN 11, ISO 9141, CAN 29) | `cargo test -p openobd-core --test transport` | 3 passed |
| CLI integration | `cargo test -p openobd-cli` | 4 passed |
| Tauri commands with the Tauri mock runtime (not a GUI test) | `cargo test -p openobd-app` | 2 passed |
| Frontend unit tests | `npm test` (vitest) | 11 passed |
| Browser end-to-end (Vite + Chromium, real CLI through the dev bridge) | `node e2e/ui.e2e.mjs` | 15 passed, 0 failed |
| Native GUI (built debug app, WebKitGTK, Xvfb) | `xvfb-run -a -s "-screen 0 1280x800x24" node e2e/native.e2e.mjs` | 6 passed, 0 failed |
| Lint | `cargo clippy --locked --workspace --all-targets -- -D warnings`, `cargo fmt --all --check`, `npm run typecheck` | clean |

The native test connects to the built-in simulator, reads codes and a freeze frame, records live data and exports CSV, creates and exports a report, connects over TCP to `openobd simulate --tcp` and (Linux only) opens `openobd simulate --pty` as a serial port.

### Measured

Debug build of the CLI, same VM, five runs each, `openobd scan` (connect, identify, read codes, freeze frames and readiness), simulator on the same machine:

- Built-in simulator, `can11`: 63–75 ms.
- TCP loopback simulator (`simulate --tcp 127.0.0.1:0`), `can11`: 18–40 ms.
- Linux pseudo-terminal simulator (`simulate --pty`) at 38,400 baud setting, `iso9141`: 50–74 ms.
- `openobd live --sim can11 --pids 0C,0D,05,10 --seconds 10 --interval-ms 100 --log bench` wrote 10 rows with the default logging interval of 1,000 ms.

The browser test showed a live cycle of 5–6 ms for 5 PIDs against the built-in simulator. These numbers say nothing about real adapters: a real ELM327 answers in tens of milliseconds per request and K-line vehicles are much slower.

## Not verified

- No real adapter, no real vehicle, no Bluetooth adapter. The serial path is tested only with a Linux pseudo-terminal, the Wi-Fi path only with the loopback simulator.
- No run on Windows or macOS here. `cargo clippy --target x86_64-pc-windows-msvc -p openobd-core -p openobd-cli` could not run on Linux because the bundled SQLite C code needs the MSVC compiler. The CI workflow runs the tests and the native test on Windows (the TCP simulator check runs there, the pseudo-terminal check is Linux only).
- The PID formulas, bitmap handling, frame formats and adapter messages were written from the public descriptions of SAE J1979 and the ELM327 data sheet and checked only against the simulator, which was written by the same developer.
- Accessibility was not checked with a screen reader.

## Limitations

- One request per PID; with many PIDs and a slow protocol the live cycle gets long (shown in the header and status bar).
- Freeze frames: only frame 0 and only PIDs listed in the freeze-frame bitmap.
- Legacy (non-CAN) mode 09 answers with message counters are supported; mixed multi-frame answers from several control units at the same time are matched by header.
- The fuel estimate is only as good as the assumptions above.
- Profiles only exist for vehicles that report a valid VIN.

## Layout

- `crates/openobd-core`: ELM327 link, command allowlist and frame parser (`elm.rs`), OBD services (`obd.rs`), PID table (`pids.rs`), DTC and VIN decoding, fuel estimate, simulator and its TCP/PTY servers, SQLite store, reports, and the command dispatcher used by CLI and app (`service.rs`).
- `crates/openobd-cli`: `openobd` command line, including the hidden `ipc` and `ipc-serve` commands used by the browser test bridge.
- `app/`: React UI (`src/`), Tauri shell (`src-tauri/`), browser and native tests (`e2e/`).

## Build and test

```bash
export CARGO_TARGET_DIR=...   # optional
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
cd app && npm ci && npm run typecheck && npm test && npm run build
node e2e/ui.e2e.mjs                       # needs the debug CLI (target/debug/openobd or OPENOBD_BIN); SHOTS=<dir> saves screenshots
npx tauri build --debug --no-bundle
xvfb-run -a -s "-screen 0 1280x800x24" node e2e/native.e2e.mjs   # NATIVE_APP=<binary>, OPENOBD_BIN=<cli> optional
npm run tauri dev                          # desktop app, Vite port 5227
```

The browser test starts Vite on port 5227 with a dev-only bridge (`/__bridge/call`, active only when `OPENOBD_BRIDGE_DATA` is set) that keeps one `openobd ipc-serve` process for the whole run, so a connection stays open between calls. The native test drives the app through WebDriver on port 4554 (native driver on 4555).

## Screenshots

`docs/screenshots/`, all with the simulator. Browser screenshots (Chromium, from `SHOTS=<dir> node e2e/ui.e2e.mjs`): `openobd-light-1280.png` (connection and communication log), `openobd-vehicle-light-1280.png`, `openobd-dtcs-light-1280.png`, `openobd-live-light-1280.png`, `openobd-graphs-light-1280.png`, `openobd-clear-light-1280.png` (clear confirmation), `openobd-de-live-light-1280.png` (German, Swiss formats), `openobd-dark-{1280,1920,2560,3440,3840}.png`. Native app screenshots from the native test on Linux: `openobd-native-linux-webdriver.png`, `openobd-native-linux-xvfb.png` (serial path through a pseudo-terminal).

## Security

- Read-only by default; the only write-like request is the confirmed mode 04 described above.
- The simulator servers listen on loopback only. No network access other than the TCP connection to the adapter address the user enters.
- No administrator rights, no drivers, no raw device writes; serial ports are opened through the operating system like any terminal program.
- Report HTML is escaped; CSV cells are protected against formula injection.

## Dependencies

Rust: rusqlite 0.43 (MIT) with bundled SQLite (public domain), serialport 4.10 (MPL-2.0, used without the libudev feature), serde and serde_json (MIT or Apache-2.0), clap 4 (MIT or Apache-2.0), anyhow (MIT or Apache-2.0), libc (MIT or Apache-2.0), tempfile (MIT or Apache-2.0, tests), tauri 2.13 and tauri-plugin-dialog 2.9 (MIT or Apache-2.0). JavaScript: React 19 (MIT), @tauri-apps/api (MIT or Apache-2.0), Vite 8, vitest 5, TypeScript 5.9 (Apache-2.0), Playwright 1.63 (Apache-2.0); OpenUI from this repository.

## Licence

Apache-2.0, see `LICENSE`. (The registry proposes GPL-3.0-or-later for this app; not decided.)
