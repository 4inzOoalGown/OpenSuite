# OpenPrint (working name)

Central management for 3D printers that run Moonraker (Klipper), OctoPrint or PrusaLink: printer list with live state, print queue across printers, temperatures, camera, filament spools, printer profiles, print history, desktop notifications and maintenance tracking.

Incubating inside OpenSuite; not released. Version 0.1.0. Command line plus a desktop app (Tauri 2 + React).

## What it does

- **Printers.** Add printers by address (Moonraker, OctoPrint, PrusaLink). Each one gets a profile (temperature limits), an optional API key or digest login, notes and an "auto-start next" switch. The list shows the state (Ready, Printing, Paused, Finished, Cancelled, Error, Busy, Offline), progress, file, nozzle and bed temperature and remaining time. Offline printers show the reason (not reachable, timeout, refused credentials, untrusted certificate).
- **Detail pane.** Current job with progress, elapsed and remaining time (marked `*` when estimated from progress), pause, resume, cancel (with confirmation), emergency stop (with confirmation, only where the API documents one), heater table with set-points, the effective limits and where they come from, a temperature chart (last 5–240 minutes, default 30), a camera snapshot refreshed every 10 seconds plus the MJPEG stream address reported by the printer, the loaded spool, the auto-start switch and the maintenance state.
- **Queue.** Local job queue. A job is a G-code file on this computer; it can be assigned to one printer or to "any printer" and moved up or down. A job starts only when you click Start and confirm that the bed is clear; the file is uploaded at that moment and started through the API. The file is re-read and re-checked at start: if it changed since it was added, the start is refused.
- **Auto-start next (per printer, off by default).** When the printer becomes ready and a job for it (or for any printer) is waiting, OpenPrint opens the start dialog with the bed-clear confirmation. Nothing is started without that confirmation. "Not now" dismisses the offer for this job on this printer until the next print.
- **Printer files.** Files stored on the printer, with size, date and slicer estimates where the API reports them. They can be started (bed-clear confirmation; a warning says that OpenPrint did not check the file).
- **Filament.** Spools with material, colour, vendor, diameter, density, net and remaining weight. A spool can be loaded on a printer. When a print ends, the used filament is deducted: the amount the printer reports (Moonraker `filament_used`, OctoPrint/PrusaLink where available, converted to grams with diameter and density), otherwise the slicer estimate from the G-code comments (PrusaSlicer, OrcaSlicer/Bambu Studio style, Cura, Simplify3D), scaled by the progress reached for cancelled prints. Estimated values are marked.
- **Printer profiles.** Maximum nozzle, bed and optional chamber temperature, the temperature above which a set-point needs confirmation, nozzle diameter.
- **History.** Every print started here or seen on a printer (SQLite): start, printer, file, result, duration, filament and its source, cost, whether a safety override was used. Filter by result. Selecting a print shows its preview, slicer data and cost parts.
- **Costs.** You enter the price of a spool (price per gram = price / net weight), the electricity price per kWh, the average power of each printer and, if you want, wear per print hour. When a print ends, its cost is calculated from filament, electricity (average power × print time) and wear and stored with the print together with the prices used; later price changes do not alter it. A part whose data is missing is shown as "not known"; a total with a missing part is shown as "≥". Default currency CHF, changeable (three-letter code, prices are not converted). The queue (for jobs assigned to a printer) and the start dialog show the expected cost from the slicer data and compare the filament needed with what is left on the loaded spool: likely enough, just enough (less than 10 % spare) or likely not enough. This is a warning and never blocks a start.
- **Statistics.** Per printer or for all, for 30 days, 12 months or everything: prints, success rate (finished of all ended prints), print hours, filament by material, costs by part and currency, and the most frequent failure reasons as the printer reported them. Charts can be switched to tables. The CSV export writes one line per print into a folder you choose; an existing file is never overwritten, the new one gets a number.
- **Preview.** The thumbnail that slicers embed as comments in the G-code (PNG or JPEG) is shown when adding a file, in the queue, the start dialog and the history, with layer height, material and estimated time. Files without a thumbnail show a plain placeholder.
- **Notifications.** Finished, failed/cancelled and paused prints appear as in-app messages, in the Notifications view and, in the desktop app, as operating system notifications (each kind can be switched off).
- **Maintenance.** Tasks per printer with intervals in print hours and/or metres of filament. New printers get three editable suggestions: nozzle (300 h or 2,000 m), belt tension (300 h), lubrication (200 h). Status OK / due soon (≥ 90 %) / due; "Mark done" resets the counters and keeps a log entry with an optional note. Counters start when the printer is added.
- **Discovery (off by default).** When switched on in Settings, "Discover" sends mDNS queries for `_octoprint._tcp` and `_moonraker._tcp` on the local network and lists what answers. Manual addresses always work. PrusaLink does not document an mDNS service type, so it is not searched.
- **UI.** Dense tables (28 px rows, 13 px text), resizable navigation and detail panes, status bar, search (Ctrl+F), keyboard shortcuts (Ctrl+1…9 views, Ctrl+N add printer, Ctrl+O add G-code, F5 refresh), light/dark/system theme, English (en-GB) and German (de-CH formats: 10.12.2026, 1’234.5).

## What it does not do

- No jogging, homing, axis moves, extrusion, bed levelling, macros or free G-code console. The only commands sent are the documented API calls listed below.
- It never sends G-code that changes firmware settings or limits. Temperatures are set only through the documented heater endpoints (OctoPrint) or `SET_HEATER_TEMPERATURE` (Moonraker), within the limits below.
- No slicing, no 3D preview (only the picture the slicer put into the file; no QOI thumbnails), no cloud services, no accounts, no remote access from outside your network.
- No Bambu Lab printers (see below), no Duet, Repetier or vendor clouds.
- No printer firmware updates.
- Costs, statistics and previews send nothing to a printer. Electricity is not measured, only calculated from the average power you enter.
- Prints recorded before costs existed stay "not known"; costs are not calculated afterwards.

## Printer APIs

All clients were written against the published documentation. The URLs below were not re-fetched during this session.

| API | Documentation | Used endpoints |
|---|---|---|
| Moonraker (Klipper) | https://moonraker.readthedocs.io/en/latest/web_api/ ; Klipper `SET_HEATER_TEMPERATURE` https://www.klipper3d.org/G-Codes.html ; `max_temp` https://www.klipper3d.org/Config_Reference.html | `GET /server/info`, `GET /printer/objects/query?webhooks&print_stats&virtual_sdcard&extruder&heater_bed`, `GET /printer/objects/query?configfile=settings` (firmware `max_temp`), `GET /server/files/list?root=gcodes`, `POST /server/files/upload`, `POST /printer/print/start|pause|resume|cancel`, `POST /printer/emergency_stop`, `POST /printer/gcode/script` with `SET_HEATER_TEMPERATURE HEATER=extruder|heater_bed TARGET=n` only, `GET /server/webcams/list` |
| OctoPrint | https://docs.octoprint.org/en/master/api/index.html (version, printer, job, files, settings pages) | `GET /api/version`, `GET /api/printer?exclude=sd,system`, `GET /api/job`, `GET /api/files?recursive=true`, `POST /api/files/local` (upload, then select + print), `POST /api/job` (pause/resume/cancel), `POST /api/printer/tool` and `/api/printer/bed` (target), `POST /api/printer/command` with `M112` only (emergency stop), `GET /api/settings` (webcam) |
| PrusaLink | OpenAPI spec https://github.com/prusa3d/Prusa-Link-Web/blob/master/spec/openapi.yaml | `GET /api/version`, `GET /api/v1/status`, `GET /api/v1/job`, `GET /api/v1/storage`, `GET /api/v1/files/{storage}`, `PUT /api/v1/files/{storage}/{name}` (`Print-After-Upload: ?0`, `Overwrite: ?1`), `POST /api/v1/files/{storage}/{name}` (start), `PUT /api/v1/job/{id}/pause|resume`, `DELETE /api/v1/job/{id}`, `GET /api/v1/cameras`, `GET /api/v1/cameras/snap` |
| Bambu Lab | none | **Not supported.** Bambu Lab publishes no documented local printer API. The printer type is listed in the dialog and in Settings with this reason and cannot be saved. |

Notes:

- Status is read by HTTP polling (1–60 s, default 3 s). The Moonraker WebSocket is not used.
- Authentication: OctoPrint `X-Api-Key`; Moonraker none or `X-Api-Key`; PrusaLink HTTP digest (user + password) or `X-Api-Key`. Digest is computed with the maintained `digest_auth` crate.
- PrusaLink documents neither temperature set-points nor an emergency stop; both are shown as "not offered by API" with the reason.
- OctoPrint has no separate emergency-stop endpoint; the documented way is `M112` through `/api/printer/command`. The confirmation dialog says so.
- After a cancel OctoPrint reports "Operational" (Ready), not "Cancelled"; the history entry still records the cancel.

## Safety

- **Temperature limits.** Effective maximum = the lower of the profile maximum and the firmware maximum where the API reports one (Moonraker: Klipper `configfile` `max_temp` per heater). Set-points above it are refused (the UI clamps the input to the limit and shows why; the core refuses them again). Set-points above the profile's confirmation value need an explicit confirmation (the core refuses them without `confirm`). The UI shows the effective limits and their source.
- **Emergency stop** uses only the API's documented call (Moonraker `/printer/emergency_stop`, OctoPrint `M112` via the command API) and needs a confirmation.
- **G-code validator.** Every file is checked before it is queued and again before it is started, against the limits of the target printer (or the strictest profile). Blocked, with line numbers and the reason:
  - firmware save/load/reset: `M500`, `M501`, `M502`, `M504`, `SAVE_CONFIG`
  - autotune and PID: `M303`, `PID_CALIBRATE`, `M301`, `M304`
  - steps and motion limits: `M92`, `M201`, `M203`, `SET_VELOCITY_LIMIT`
  - motor current: `M906`, `M907`
  - firmware update/restart: `M997`, `M999`, `FIRMWARE_RESTART`, `RESTART`
  - offsets and geometry: `M851`, `M206`, `M428`, `M665`, `M666`
  - endstops and position: `M121`, `M540`, `M211 S0`, `SET_KINEMATIC_POSITION`, `FORCE_MOVE`, `SET_STEPPER_ENABLE`
  - cold extrusion: `M302` with parameters
  - temperatures above the limit: `M104`/`M109`/`M140`/`M190`/`M141`/`M191` (`S`/`R`) and `SET_HEATER_TEMPERATURE`; chamber temperatures when the profile has no chamber limit; unreadable temperature values

  Comments, `N` line numbers and `*` checksums are stripped first. At most 200 findings are listed (the rest are counted). Files over 256 MiB and non-G-code extensions are refused.
- **Override.** A blocked file can be queued only with an explicit per-file override (checkbox with a warning). The override is bound to the file's SHA-256 and the number of findings; if the file changes or the target printer's limits produce more findings, the start is refused. History records that an override was used.
- PrusaSlicer's "emit machine limits to G-code" writes `M201`/`M203`; such files are blocked by design. Switch that option off in the slicer or use the override.
- **Starting prints** always needs an explicit action and the bed-clear confirmation, also with auto-start.
- Files that are already on the printer are not read by OpenPrint and therefore not checked; starting them shows a warning.

## Security

- **Credentials** (API keys, digest passwords) are stored in the operating system keychain through the `keyring` crate (Secret Service on Linux, Credential Manager on Windows, Keychain on macOS), service `org.openecosystem.openprint`, account `printer:<id>`. They are never shown again, never written to the database and never logged (the `Auth` type's debug output is redacted).
- If no keychain is available, saving fails with a clear message. Only after you tick "Store the credential unencrypted" is it written to `credentials-PLAINTEXT.json` in the data folder (atomic write, mode 0600 on Linux/macOS; on Windows the file inherits the folder's permissions). The status bar and Settings then show a permanent warning. The file is removed when it becomes empty.
- **TLS.** HTTPS addresses are verified with the operating system's certificate store (`rustls-platform-verifier`); there is no option to switch verification off. A self-signed certificate is refused with "certificate is not trusted" (tested against a local self-signed server). Plain HTTP is allowed and marked "Unencrypted" (compact "HTTP" badge in narrow tables) in the list, the detail pane and the dialog.
- Addresses with user info, query or fragment are refused; redirects are not followed; responses are limited to 32 MiB; all printer requests have timeouts (10 s, uploads 600 s).
- Camera snapshots are fetched by the backend from the URL the printer API reports (same host only) and shown as a `data:` image, so the webview's CSP stays `img-src 'self' data:`.
- Thumbnails are untrusted: only the first 8 MiB of a file and at most 16 thumbnail blocks are searched, an image may have at most 512 KiB and 2048 × 2048 pixels. The type is decided from the data (PNG or JPEG structure), never from the label; anything else, such as SVG or HTML, is dropped. PNG files are reduced to their image chunks. They are shown only as an `<img>` with a `data:` address.
- No admin rights, no drivers, nothing executed from the network.

## Data

SQLite database `openprint.sqlite` (WAL) in the app data folder (desktop: the Tauri app-local-data folder for `org.openecosystem.openprint`; CLI: `--data` or `OPENPRINT_DATA`). Tables: settings, profiles, printers, spools, jobs, history, tasks, task log, events, temperature samples (kept for the configured window), poll state, previews (removed when no job and no print uses them). Databases of version 1 are extended to version 2 in one transaction when opened; an older OpenPrint then refuses them. The poll state makes print transitions (finished, cancelled, failed, paused) work across separate CLI calls.

## Command line

```
openprint [--data DIR] printers [--json]
openprint [--data DIR] poll [--json]
openprint [--data DIR] add --name N --kind moonraker|octoprint|prusalink --url URL [--auth none|api_key|digest] [--user U] [--secret-env VAR] [--allow-plaintext] [--profile ID]
openprint [--data DIR] check FILE [--printer ID] [--json]     # exit code 2 when blocked
openprint [--data DIR] history [--json]
```

Secrets are only read from an environment variable named with `--secret-env`, never from the command line. The hidden `ipc` subcommand is used by the browser test bridge.

## Verification

Environment: Linux 6.18 x86_64 VM, 4 vCPUs, 15 GiB RAM, rustc/clippy 1.97.0, Node 22.23.5, Playwright 1.63.0 Chromium, WebKitWebDriver + tauri-driver under xvfb. All printers are local fake servers (`crates/openprint-fake`, `tiny_http`) on 127.0.0.1 that implement the documented endpoints used above, including digest auth, API keys, uploads, emergency stop and a synthetic PNG camera image. **No real printer was used.**

| Suite | Command | Result |
|---|---|---|
| Rust unit + integration (core, CLI, fake) | `cargo test --workspace` | core 29 (1 unit, 8 G-code, 9 service, 8 costs/statistics/previews/migration, 1 parallel open, 1 TLS, 1 keychain), CLI 2, fake binary 1: all passed |
| Tauri mock runtime (IPC, not a GUI test) | same, `app/src-tauri/tests/commands.rs` | 3 passed |
| Clippy | `cargo clippy --workspace --all-targets -- -D warnings` | clean |
| Format | `cargo fmt --all --check` | clean |
| Vitest | `cd app && npm test` | 2 files, 14 tests passed |
| Typecheck / build | `npm run typecheck`, `npm run build` | passed |
| Browser e2e (Chromium + Vite dev bridge + CLI + fakes) | `node e2e/ui.e2e.mjs` | 28 checks passed (29 with `SHOTS`) |
| Native GUI (Tauri app, WebKitWebDriver, xvfb) | `npx tauri build --debug --no-bundle` then `xvfb-run -a -s "-screen 0 1280x800x24" node e2e/native.e2e.mjs` | 6 checks passed |

The system-keychain round trip test (`tests/secrets.rs`) found no Secret Service in this VM and reported "round trip not verified"; it passes in that case. Tests use an in-memory keychain or `OPENPRINT_NO_KEYCHAIN=1`.

The migration test uses `crates/openprint-core/tests/common/v1.sqlite`, a database written by the version 1 command line with the fake printers.

### Measured

Debug build of the CLI, same VM, five runs: `openprint check` on a synthetic 34.9 MB G-code file with 1,000,005 lines (no findings): 4.90–5.32 s, peak RSS 47.5–47.8 MB. No release build was measured.

## Not verified

- **No real printer** (Moonraker/Klipper, OctoPrint, PrusaLink) was used. The clients match the documentation and the fakes written from it; differences in real firmware versions are not covered. This includes filament-used reporting, PrusaLink storage names and camera endpoints, and OctoPrint webcam settings.
- Real mDNS discovery on a network (only the record-to-printer mapping is unit-tested; no multicast was sent).
- The Linux Secret Service keychain, Windows Credential Manager and macOS Keychain (no keychain service in this VM).
- Delivery of desktop notifications (the native test only checks that the command reaches the notification plugin).
- Windows and macOS: not run here. `cargo clippy --target x86_64-pc-windows-msvc` could not run because `ring` needs the MSVC C compiler. The CI workflow runs tests, the Windows build and the native test on Windows.
- Accessibility with a screen reader.

## Limitations

- Polling only; a 1 s interval with many printers means many requests.
- One extruder (`tool0`) and the bed are shown; chamber and additional tools are not.
- Moonraker without `configfile` access and OctoPrint/PrusaLink report no firmware limits, so the profile limits apply alone.
- The temperature chart shows samples collected while OpenPrint polls; there is no history from the printer.
- Prints started on the printer itself are recorded as "Started elsewhere"; their filament is taken from the printer report only.
- Remote files are not validated and have no preview; their thumbnail is not fetched from the printer.
- The spool check looks at one job at a time: other waiting jobs and the running print are not deducted (the running print is mentioned).
- If OpenPrint was not running when a print ended and the printer no longer reports that job, its print time and reported filament count as not known for the cost.
- Failure reasons are the texts of the printer API; PrusaLink reports only "needs attention" and many failures have no reason.

## Layout

- `crates/openprint-core`: API clients (`drivers/`), HTTP/TLS (`net.rs`), G-code validator (`gcode.rs`), keychain (`secrets.rs`), SQLite store, discovery and `service::dispatch` used by CLI and app.
- `crates/openprint-cli`: `openprint` command line.
- `crates/openprint-fake`: loopback fake Moonraker/OctoPrint/PrusaLink servers (library for Rust tests, binary for the e2e tests).
- `app/`: React UI (`src/`), Tauri shell (`src-tauri/`), browser and native tests (`e2e/`).

## Build and test

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
cd app && npm ci && npm run typecheck && npm test && npm run build
node e2e/ui.e2e.mjs            # needs target/debug/openprint and openprint-fake (or CARGO_TARGET_DIR / OPENPRINT_BIN / OPENPRINT_FAKE_BIN); SHOTS=<dir> saves screenshots
npx tauri build --debug --no-bundle
xvfb-run -a -s "-screen 0 1280x800x24" node e2e/native.e2e.mjs   # NATIVE_APP overrides the app path; WebDriver on port 4556
npm run dev                    # Vite on 5228; set OPENPRINT_BRIDGE_DATA and OPENPRINT_BIN to use the CLI bridge in a browser
```

## Screenshots

Browser screenshots (Chromium via Playwright, fake printers) in `docs/screenshots/`: `openprint-light-1280.png`, `openprint-gcode-check-light-1280.png`, `openprint-de-light-1280.png`, `openprint-dark-1280.png`, `-1920`, `-2560`, `-3440`, `-3840`, `openprint-queue-dark-1280.png`, `openprint-maintenance-dark-1280.png`, `openprint-statistics-de-dark-1280.png`, `openprint-history-de-dark-1280.png`. Native window (Linux, WebKitGTK under xvfb): `openprint-native-linux-webdriver.png`, `openprint-native-linux-xvfb.png`.

## Dependencies

Rust: serde, serde_json, clap, anyhow, tempfile, percent-encoding, sha2, base64, md-5, keyring, tiny_http, rcgen, ureq, mdns-sd, tauri, tauri-plugin-dialog, tauri-plugin-notification (MIT OR Apache-2.0); rustls (Apache-2.0 OR ISC OR MIT); ring (Apache-2.0 AND ISC); rusqlite (MIT) with bundled SQLite (public domain); digest_auth (MIT).
JavaScript: React, React DOM, Vite, @vitejs/plugin-react, Vitest (MIT); @tauri-apps/api and CLI (Apache-2.0 OR MIT); TypeScript, Playwright (Apache-2.0). UI styles and components from `incubator/openui`.

## Licence

Apache-2.0 (see `LICENSE`). The registry entry proposes GPL-3.0; not decided.
