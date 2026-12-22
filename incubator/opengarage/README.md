# OpenGarage (working name)

Keeps the records of your cars and motorcycles on your own computer: vehicles, odometer, fuel and charging, services and repairs, parts, maintenance intervals, insurance, tax and other costs, and documents such as invoices. It works out consumption, running costs, cost per km and which maintenance is due. There is no online account and no network access. Incubating inside OpenSuite; not released. Command line plus a desktop app (Tauri 2 + React).

## Status

**MVP.** The features below are implemented and tested on Linux with synthetic data. The Rust core could not be type-checked for Windows on the build machine (the bundled SQLite C code needs the MSVC tools, see "Not verified"). The app has not been used with real vehicle records over a longer time and has had no independent review.

## What it does

- **Vehicles.** Car or motorcycle; name, make, model, year, plate, fuel (petrol, diesel, electric, hybrid, plug-in hybrid, LPG, CNG, other), default currency (CHF or EUR), purchase date, price and odometer, notes, archived flag.
- **VIN and frame number.** A VIN must have 17 characters and no I, O or Q; anything else is refused with a reason. The check digit (position 9) is computed. A mismatch is only a warning, because many European VINs do not use a check digit; for North American VINs (first character 1–5) the warning says that the digit is required there. A valid European VIN is never rejected. Older motorcycles can use "frame number" instead (4–30 letters and digits).
- **Odometer.** Readings come from purchase, odometer entries, fuel entries, services and parts. Within one odometer they must not go down over time (same-day readings are not ordered), otherwise saving is refused with "61,000 km on 04/04/2025 is lower than 64,480 km on 12/03/2025 (service)…". A replaced odometer or instrument cluster is recorded as an odometer entry marked "replaced", optionally with the last reading of the old one; from then on the total distance continues (`effective km = km + offset of the earlier odometers`).
- **Fuel and charging.** Litres or kWh (3 decimals), amount, full or partial fill, "a previous fill-up was not recorded", station, note.
- **Consumption, full to full.** A value is computed only between two full fills: all quantities after the earlier full fill up to and including the next full fill, divided by the distance. Partial fills are added to the next full fill. A fill marked "missed" starts again from that point (no value for it), because the quantity in between is unknown. Every fill without a value shows why (reference, partial, missed, before the first full fill, no distance). Litres give l/100 km, kWh give kWh/100 km; mixed vehicles get one figure per unit. The average is total quantity / total distance over the measured segments, not an average of averages.
- **Services, repairs, inspections** with workshop, amount and the maintenance items done. **Parts** with part number, brand, quantity, amount, odometer, the service they were fitted at and warranty date.
- **Maintenance intervals** per item in km, months or both (oil, brakes, tyres, MFK, timing belt …), whichever comes first. The last time an item was done is the latest service that lists it; if there is none, the start date/odometer given on the item; else the purchase.
- **Maintenance templates.** 14 typical intervals (oil, MFK, brake fluid, tyre change, filters, spark plugs, timing belt, coolant, 12 V battery, chain, chain lubrication, valve clearance), filtered by car or motorcycle and combustion or electric drive, in English or German. The intervals can be changed in the dialog before adding; items with the same name are skipped. All selected items are added in one transaction. Added items keep the template key (used e.g. to record MFK as an inspection) and stay editable like any other item.
- **Mark done from a reminder.** Creates the service entry for the item and a "done" event in one transaction (both or nothing); the odometer check applies as for any service.
- **Postpone.** A reminder can be postponed to a new date and/or km with a required reason. The original due date and km stay visible; the postponement ends when the item is next done or when it is ended by hand. Ended postponements stay in the history (they are marked as ended, not deleted).
- **Item history.** Every time an item was done (with the days and km since the previous time, and whether it was marked done from the reminder), postponements with reason, and the start value.
- **Reminders.** Due date = last date + months (the day is clamped to the month end: 31 January + 1 month = 29 February 2024 or 28 February 2025). Due km = last km + interval. For km intervals a projected date is computed from the average distance per day (readings of the last 365 days, or all readings if that window spans less than 30 days). The reminder takes whichever comes first. Status: overdue (date or km passed), due (today or exactly at the km), due soon (within the lead time), OK, or unknown with the reason (no last service and no start value, no odometer readings, not enough readings for a projection …). The lead time is a setting (default 30 days and 1,000 km, 0–3,650 days and 0–1,000,000 km); each item can override it. Projected dates are marked "estimated", and the inspector shows the basis of the projection (km per day, from which readings and dates).
- **Document expiry reminders.** Documents with a "valid until" date (insurance, MFK report, vignette, warranty, registration, tax notice …) appear in the reminders as "expires", with the same overdue/due/soon/OK states and the day lead time.
- **Costs.** Fuel, services, parts and other costs (insurance, tax, registration, vignette, parking, toll, cleaning, equipment, other) with optional period. Totals per year, month and category, per currency. CHF and EUR are never converted into each other; every total is shown per currency. Amounts are stored as integer minor units (Rappen, cents). The purchase price is shown but not counted as running cost.
- **Cost per km.** Distance in a period is the odometer difference, interpolated linearly at the period bounds between readings; it is marked incomplete when the readings do not cover the whole period. "All years" starts on 1 January of the first year with costs (not before the first reading), so years without recorded costs do not lower the figure.
- **Documents.** A file (up to 1 GiB) is copied into the data folder as `attachments/<first 2 hex>/<sha256>.<ext>`; the same content is stored once. Before it is opened with the system default application its SHA-256 is checked; a changed or missing copy is reported and not opened. Copies no longer referenced are removed when a vehicle is deleted. Categories: invoice, registration, insurance, inspection report, vignette, warranty, tax notice, manual, photo, other. Each document can have a "valid until" date and links to one service, one cost and one part of the same vehicle (a link to another vehicle is refused). The documents tab filters by category, validity (expiring within the lead time, expired, no expiry date) and link, plus the text filter; `opengarage documents` does the same on the command line. "Verify documents" recomputes the SHA-256 of every stored copy on demand and reports missing and changed files; it never deletes or repairs anything.
- **PDF report.** Per vehicle and period (or all records), in German or English with de-CH or en-GB formats: vehicle data, running costs per category and year with yearly total, distance (interpolated, marked "*" when the readings cover the period only partly) and cost per km, fuel consumption with the full-to-full average and the fills, services and repairs, and open reminders including expiring documents. Multi-page with repeated table headers and "Page n of N". Written by the core with [pdf-writer](https://github.com/typst/pdf-writer) (MIT OR Apache-2.0) using the PDF standard fonts Helvetica/Helvetica-Bold with WinAnsi encoding, so no font file is embedded. The file is written to a temporary `.part` file, flushed and renamed; an existing file is never overwritten.
- **Readings from OpenOBD.** At the start, after every change and when the window gets the focus, OpenGarage takes the files in `garage-outbox/` of OpenOBD (`OPENOBD_DATA`, else the neighbouring folder with `openobd` instead of `opengarage` in its name). A reading goes to the vehicle with the same VIN; readings without a VIN or with an unknown one wait until they are assigned to a vehicle or a new one is created, readings of the same connection follow. They appear in the tab "Diagnosis", the timeline and the overview. A reported odometer value is added as an odometer entry unless it is already covered that day; if it is lower than an earlier reading it is not added and the reading says so. The same result on the same day stays one entry. Unusable files are renamed to `.bad`. File → Read OpenOBD file takes a single file, for example from another computer.
- **Exports.** CSV for fuel, services, costs, odometer, parts and reminders (comma separated, ISO dates, decimal point, text cells starting with `= + - @` get a leading `'` against formula injection). A printable HTML report (with print styles) with vehicle data, costs per year and currency, cost per km, consumption, reminders and all records, built from the stored data in German or English. Exports go to `exports/` in the data folder; the desktop app can save a copy elsewhere and open the file.
- **Backup.** One zip file: `manifest.json` (format, version, app and schema version, record counts, size and SHA-256 of every file), a consistent snapshot of the database (`VACUUM INTO`) and all attachments. It is written to `<name>.part` and renamed; an existing file is never overwritten, so an earlier (verified) backup is never replaced or deleted.
- **Verify backup** (core, `opengarage verify`, File → Verify backup…, and optionally right after creating a backup, on by default in the app): archive readable (size and SHA-256 of the zip), manifest, entries and paths, size and SHA-256 of every file, SQLite `integrity_check` on a temporary copy, record counts against the manifest, every document hash against the archived attachments. Each step is reported as OK, failed or not checked (with why). The archive is only read. A backup that passes is recorded as "last verified backup" (path, size, SHA-256, time), shown in Settings; a failed verification does not replace that record.
- **Restore.** The archive is checked first: only listed entries, no absolute or `..` paths, size and SHA-256 of every file, SQLite integrity check, record counts against the manifest, and every document hash in the database against the attachments. Then either into a new or empty folder (the current data is not touched; the folder is removed again if the restore fails), or replacing the current data after an explicit confirmation; the current database and attachments are moved into `replaced-<date-time>/` inside the data folder, nothing is deleted.
- **Storage.** SQLite (rusqlite with bundled SQLite), foreign keys on, each change in one transaction. The schema is versioned with `PRAGMA user_version`; each migration runs in its own transaction. A database written by a newer version is refused instead of being changed. Before an existing database is upgraded, a copy is written with `VACUUM INTO` next to it (`garage.sqlite3.v<old version>.bak`; an existing copy is never overwritten, a new name is chosen). Schema 4 adds the readings from OpenOBD. Schema 3 adds item lead times and template keys, document expiry and cost/part links, the item event table (done/postponed) and a settings table.
- **Desktop UI.** Menu bar, toolbar, vehicle list on the left, tabs (overview, timeline, fuel, services, maintenance, costs, parts, odometer, documents, analysis, diagnosis), inspector on the right, status bar, resizable side panes. Dense sortable tables (28 px rows, 13 px text), filter (Ctrl+F), context menus, keyboard shortcuts (Ctrl+N new entry, Ctrl+Shift+N new vehicle, Ctrl+, settings, Alt+1…0 tabs, arrows/Enter/Delete in tables), monthly stacked cost chart, costs by category, cost per km as a rolling 12-month line over time, cost per km by year, consumption over time (points placed by date, with the average as a dashed line). All charts are plain SVG (no chart library) with a title and description, and each has a "Show values as a table" fallback. CHF and EUR are never mixed in one chart; the currency is chosen above the charts. "All reminders" lists every vehicle. German (de-CH: 03.12.2026, 1’234.50) and English (en-GB: 03/12/2026, 1,234.50), light, dark or system theme. Values that cannot be computed are shown as "not available" with the reason.

## What it does not do

- No online account, sync, cloud, telemetry, price lookups or VIN decoding beyond region and check digit.
- No currency conversion. No other currencies than CHF and EUR. Metric units only (km, litres, kWh).
- No multiple users or encryption of the data folder; use disk encryption of the operating system if needed.
- No notifications outside the app; reminders are shown when the app is open (or with `opengarage reminders`).
- No import from other apps except readings from OpenOBD.

## Data folder

The desktop app and the CLI use the same folder: `OPENGARAGE_DATA` if set, else `%LOCALAPPDATA%\org.openecosystem.opengarage` (Windows), `$XDG_DATA_HOME/org.openecosystem.opengarage` or `~/.local/share/org.openecosystem.opengarage` (Linux), `~/Library/Application Support/org.openecosystem.opengarage` (macOS). It holds `garage.sqlite3`, `attachments/`, `exports/` and, after a replacing restore, `replaced-*/`. The CLI also takes `--data <folder>`.

## Command line

```
opengarage vehicles                      # odometer and reminder status per vehicle
opengarage reminders [--vehicle ID]      # overdue, due, soon, ok, unknown; includes expiring documents
opengarage costs VEHICLE_ID              # per year and all years, per currency, cost per km
opengarage consumption VEHICLE_ID        # per fill, full to full
opengarage export VEHICLE_ID fuel|services|costs|odometer|parts|reminders|report|pdf [--lang de|en] [--out FILE] [--from YYYY-MM-DD] [--to YYYY-MM-DD]
opengarage templates VEHICLE_ID [--lang de|en]
opengarage done ITEM_ID --date YYYY-MM-DD [--km N] [--amount MINOR_UNITS] [--workshop TEXT]
opengarage postpone ITEM_ID [--until YYYY-MM-DD] [--until-km N] --reason TEXT
opengarage history ITEM_ID
opengarage documents [--vehicle ID] [--category C] [--search TEXT] [--expiring DAYS]
opengarage verify-documents [--vehicle ID]   # exit code 2 if a copy is missing or changed
opengarage backup FILE.zip [--verify]
opengarage verify FILE.zip                   # every step; exit code 2 if a step fails
opengarage restore FILE.zip --into NEW_FOLDER
opengarage restore FILE.zip --replace --yes
```

`--today YYYY-MM-DD` sets the date used for reminders. The hidden `ipc` command is the JSON interface used by the browser e2e bridge.

## Verification

### Results on 2026-12-10 (cloud VM, Linux 6.18, rustc 1.97.0 for the build and tests, Node 22.23, Playwright 1.63.0, WebKitGTK WebDriver via tauri-driver)

| Level | Command | Result |
|---|---|---|
| Unit (Rust) | `cargo test -p opengarage-core --lib` | 18 passed |
| Integration (Rust core) | `cargo test -p opengarage-core --tests` | 31 passed (calculations 7, data 5, reminders 4, maintenance 5, documents 3, backup_verify 4, pdf_report 3) |
| Integration (CLI, separate processes) | `cargo test -p opengarage-cli` | 3 passed |
| Mock runtime (Tauri commands, `tauri::test`) | `cargo test -p opengarage-app` | 4 passed |
| All Rust | `cargo test --workspace` | 56 passed |
| Frontend unit (vitest) | `npm test` | 27 passed (3 files) |
| Browser e2e (Vite + CLI bridge, Chromium) | `node e2e/ui.e2e.mjs`, run twice in a row | 25 passed, both runs |
| Native GUI (Linux, WebKitGTK, Xvfb) | `xvfb-run … node e2e/native.e2e.mjs`, run twice in a row | 10 passed, both runs |
| Lint | `cargo clippy --workspace --all-targets -- -D warnings` (1.97.0 and 1.100.1 with `--locked`), `cargo fmt --all --check`, `npm run typecheck` | clean |

What the acceptance tests check, among others:

- **Persistence:** data written, the database closed and reopened (core), the page reloaded (browser), the desktop app closed and started again (native).
- **Cost calculations** against hand-computed values: 2023 = CHF 3,200.00 over 12,000 km and EUR 50.00 kept separate; all years CHF 4,450.00 / 24,000 km; July 2023 distance 1,011 km (6,000 km × 31/184 days); report total CHF 2,009.70; consumption 7.5 / 7.5 / 6.5 l/100 km with a partial fill and a missed fill; EV 10 kWh/100 km; distance across a replaced odometer.
- **Reminders:** whichever comes first (date vs projected km date), month ends (31 January + 1 month → 29 February 2024), leap years (MFK on 29 February 2024 + 12 months → 28 February 2025), "due" by km before the date, estimated projections, unavailable reasons.
- **Exports:** every CSV parsed back and compared with the records; the HTML report checked for the computed values.
- **Schema upgrade:** a version 2 database is upgraded to version 3 with its records intact, after a `VACUUM INTO` copy was written; a second upgrade copy never overwrites the first.
- **Maintenance:** templates applied in one transaction (duplicates skipped, a failing item rolls back all), mark done creates the service and the event together (a refused odometer value saves neither), postponement validation (reason, later date, higher km), ended postponements kept in the history, lead time setting and per-item override.
- **PDF:** the file parses with lopdf (MIT, test-only dependency) and the decoded page text contains the computed values in de-CH format (e.g. `CHF 1’834.50`, `10’113 km`, `CHF 0.181`, `Durchschnitt: 7.47 l/100 km · 3 Messstrecken`), records outside the period are absent, long reports break pages and repeat table headers, the export never overwrites an existing file. The browser and native e2e tests also parse the exported PDF and check its text.
- **Documents:** expiry states and filters, links to another vehicle refused, "verify documents" reports a changed and a missing copy and leaves both files in place.
- **Backup verification:** all seven steps OK for a good archive; a truncated archive fails at "archive" with the other steps "not checked"; a changed attachment, a changed database and a wrong record count each fail their step; the last verified backup record is only written for a passing archive.
- **Backup round trip:** backup, restore into a new folder and replace, then every table and every attachment compared by SHA-256; damaged archives, `..` paths, unlisted entries, missing manifest and changed hashes are refused.

### Measured timings (debug build, same VM, measured 2026-12-09 before the changes of 2026-12-10; PDF export and backup verification with all steps were not timed)

Synthetic dataset: 5 vehicles, 5,000 fuel entries, 5,000 cost entries, 712,704 byte database. Each command is a separate CLI process (as in the browser bridge), 5 runs:

```
ipc info (process start + open db)           median     3.3 ms  min     2.5  max     4.1  (n=5)
ipc vehicles (summaries, reminders)          median    11.5 ms  min    10.2  max    18.4  (n=5)
ipc costs (1 vehicle, 2000 entries)          median    47.1 ms  min    39.1  max    58.6  (n=5)
ipc consumption (1 vehicle, 1000 fills)      median    50.7 ms  min    35.7  max    69.5  (n=5)
ipc reminders (all vehicles)                 median    34.9 ms  min    34.7  max    38.4  (n=5)
export fuel CSV (1000 rows)                  median    23.2 ms  min    18.2  max    26.7  (n=5)
export HTML report (1 vehicle)               median    26.5 ms  min    23.1  max    33.8  (n=5)
backup (zip, all data)                       median   116.9 ms  min    98.1  max   149.1  (n=5)
verify backup                                median    23.7 ms  min    21.0  max    26.9  (n=5)
```

The rows were inserted directly with SQLite for speed, so the odometer check did not run on them. Release builds were not measured.

## Not verified

- Windows: not built or run here. `cargo check --target x86_64-pc-windows-msvc -p opengarage-core` fails on this machine because the bundled SQLite (C code) needs `lib.exe` from the MSVC tools; the Rust code itself was therefore not type-checked for Windows. CI builds and tests on `windows-latest`.
- macOS: not built.
- Opening documents and exports with the system default application: tested with an injected opener in the mock-runtime test, not with a real application.
- The native file pickers (Browse…): not exercised by the tests; the e2e tests type paths.
- Printing the HTML report to PDF.
- Screen readers and high-contrast modes. The charts have SVG titles, descriptions and table fallbacks, but no screen reader was used.
- PDF output in a PDF viewer: the PDFs were parsed with lopdf and their text extracted in the tests; they were not opened and looked at in Acrobat, Preview or a browser viewer, and not checked against PDF/A.
- The new features on Windows: the native e2e test uses `path.join` and no Linux-only paths, but it was run only on Linux here.
- Large attachments (the 1 GiB limit is enforced but was not tested with a file of that size).

## Known limitations

- Fuel prices are stored per entry only as total amount; the price per unit is derived.
- The PDF uses the standard Helvetica font with WinAnsi encoding: characters outside Windows-1252 (e.g. Cyrillic or CJK names) are printed as "?". Text widths use the Helvetica metrics; long cells are shortened with "…".
- Mark done and postpone work on maintenance items only; document expiry reminders are resolved by editing the document's "valid until" date.
- The cost-per-km trend is a rolling 12-month window per month; months where the odometer readings cover the window only partly are drawn hollow and are less reliable.
- At 1280 px width with both side panes open, the widest tables (maintenance, all reminders) scroll horizontally; the status and next date columns come first.
- At very wide windows without display scaling (3440, 3840 px) the overview and analysis use two columns; much of the screen stays empty because the content is dense by design.

## Layout

```
crates/opengarage-core   data model, SQLite, calculations, exports, backup/restore, JSON service
crates/opengarage-cli    command line (binary "opengarage")
app/src-tauri            desktop shell (Tauri 2), tests/commands.rs = mock-runtime tests
app/src                  React UI (OpenUI styles), vitest tests
app/e2e                  browser e2e (ui.e2e.mjs), native e2e (native.e2e.mjs), CLI bridge, synthetic fixture
docs/screenshots         screenshots from the e2e runs
```

## Build and test

```
cargo test --workspace                         # unit, integration, mock runtime
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
cd app
npm ci
npm run typecheck && npm test && npm run build
node e2e/ui.e2e.mjs                            # needs the CLI: cargo build -p opengarage-cli
npx tauri build --debug --no-bundle
xvfb-run -a -s "-screen 0 1280x800x24" node e2e/native.e2e.mjs   # Linux, needs tauri-driver and WebKitWebDriver
npx tauri dev                                  # development, Vite on port 5182
```

The e2e tests find the binaries in `../target/debug` or `$CARGO_TARGET_DIR/debug`; `OPENGARAGE_BIN` and `NATIVE_APP` override the paths. `SHOTS=<folder>` saves screenshots. The browser e2e uses ports 5202 (Vite with the bridge), the native e2e port 4504 (WebDriver). All test data is synthetic and created in temporary folders.

The Vite bridge (`/__bridge/<command>`, only when `OPENGARAGE_BRIDGE_DATA` is set, only in the dev server) runs `opengarage ipc` so the UI can be tested in a normal browser. Commands that need the desktop (file pickers, opening files) return "Only available in the desktop app".

## Screenshots

Browser screenshots (Chromium via Playwright, Vite dev server with the CLI bridge, synthetic data):

- `docs/screenshots/opengarage-browser-light-1280.png`: overview, light, 1280×720
- `docs/screenshots/opengarage-browser-analysis-light-1280.png`: analysis, light, 1280×720
- `docs/screenshots/opengarage-browser-costs-de-1280.png`: costs in German, 1280×720
- `docs/screenshots/opengarage-browser-dark-1280.png`: maintenance, dark, 1280×720
- `docs/screenshots/opengarage-browser-dark-1920.png`: fuel, dark, 1920×1080
- `docs/screenshots/opengarage-browser-dark-2560.png`: timeline, dark, 2560×1440
- `docs/screenshots/opengarage-browser-dark-3440.png`: analysis, dark, 3440×1440
- `docs/screenshots/opengarage-browser-dark-3840.png`: overview, dark, 3840×2160
- `docs/screenshots/opengarage-browser-reminders-dark-1280.png`: all reminders with document expiries, dark, 1280×720
- `docs/screenshots/opengarage-browser-documents-light-1280.png`: documents with validity, links and filters, light, 1280×720
- `docs/screenshots/opengarage-browser-maintenance-light-1280.png`: maintenance with a postponed item, inspector with projection basis and history, light, 1280×720

Native screenshots (debug desktop app on Linux, WebKitGTK, Xvfb 1280×800):

- `docs/screenshots/opengarage-native-linux-analysis.png` (WebDriver screenshot)
- `docs/screenshots/opengarage-native-linux-webdriver.png` (WebDriver screenshot)
- `docs/screenshots/opengarage-native-linux-xvfb.png` (whole Xvfb screen)
- `docs/screenshots/opengarage-native-linux-backup-verified.png` (backup dialog with the verification steps, WebDriver screenshot)

## CI verification

The CI results below are from before the changes of 2026-12-10 (PDF report, maintenance templates, postponing, document expiry, backup verification, new charts); the counts there are the old ones. Last verified run before this section was written: [48395454270](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48395454270) on commit 4ddb047, conclusion success.

- Linux (ubuntu-latest): 34 Rust tests, 18 vitest tests, 18 browser end-to-end tests, 7 native GUI tests (tauri-driver, Xvfb)
- Windows (windows-latest runner): 34 Rust tests, 18 vitest tests, 7 native GUI tests (msedgedriver, WebView2); NSIS and MSI installers installed, started and uninstalled by the installer smoke test
- Rust counts include Tauri mock-runtime tests; those are not GUI tests.
- Windows was verified only on the GitHub runner (Windows Server, virtual hardware). Standard user: in full regression run [48407692138](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48407692138) a new local account in the Users group only installed the NSIS build per user (no administrator rights), the app ran for 20 s as that user with its WebView2 process, and the same user uninstalled it. Not verified: physical Windows 10/11 PCs, an interactive desktop session of a standard user, display scaling of 125-200 % (the runner display is 1024x768). See ecosystem/WINDOWS-MANUAL-TEST.md.
- Builds are unsigned development builds.

## Dependencies added on 2026-12-10

- `pdf-writer` 0.15 (MIT OR Apache-2.0), core: writes the PDF report.
- `lopdf` 0.48 (MIT), dev-dependency of the core only, without default features: parses the PDFs in the tests.

## Licence

Apache-2.0, see `LICENSE`.
