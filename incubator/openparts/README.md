# OpenParts (working name)

Parts and spare-parts inventory for a small workshop or a hobbyist: articles, storage locations, suppliers, stock movements with an append-only journal, low-stock list, CSV import and export, QR and Code128 labels and verified backups. Incubating inside OpenSuite; not released. Command line plus a desktop app (Tauri 2 + React), data in one SQLite file.

## Status

**MVP.** The stock rules, CSV import, labels and backup/restore below are implemented and tested on Linux with generated data. Windows was not run and could not be type-checked from Linux (see "Not verified"). No real workshop data, no real barcode scanner and no real label printer were used.

## What it does

- **Articles**: number (unique, case-insensitive), name, category, manufacturer and manufacturer number, supplier and supplier number, unit, default location and bin, minimum stock, price in CHF or EUR, barcode/EAN (unique), notes. Articles with movements cannot be deleted, only archived.
- **Locations** (code, description, notes) and **suppliers** (name, contact, notes). A location or supplier still in use cannot be deleted.
- **Movements**: receipt, issue, adjustment, transfer. Each movement is one SQLite transaction (`BEGIN IMMEDIATE`). Quantities have up to 3 decimals (stored as integer thousandths), prices 2 decimals (stored as cents).
- **Low-stock list** (stock below the minimum, with the missing quantity), **per-article history** with running balance, **journal** of all movements with a type filter, stock per location.
- **CSV import** with preview and per-row errors; **CSV export** of articles, stock per location or movements.
- **Labels** with a QR code and optionally a Code128-B barcode, as SVG and PNG (50×25, 62×29, 100×50 mm), print from the app.
- **Scanning** with a keyboard-wedge scanner (the scanner types the code plus Enter).
- **Backup and restore** with the SQLite backup API and verification.
- English (en-GB) and German (de-CH: `09.12.2026`, `1’234.50`), light and dark theme.

## Stock rules

- **No negative stock.** An issue, a transfer or a negative adjustment larger than the stock at that location is refused with "Not enough stock of B-1002 at SHELF-A: 12 pcs available, 13 pcs requested"; nothing is written. The database enforces it as well (`CHECK (qty >= 0)` on the stock table), so a bug or a second program cannot drive it negative either.
- **Concurrent bookings**: every movement takes the write lock first (`BEGIN IMMEDIATE`, 10 s busy timeout) and checks the stock inside that transaction. Tested with two connections issuing the last pieces at the same moment (25 rounds): exactly one succeeds, the other gets `insufficient_stock`.
- **Transfers are atomic**: the journal entry, the decrease at the source and the increase at the destination commit together or not at all (tested by failing the destination update with a temporary trigger).
- **Adjustments need a reason** (stocktake, damage, loss, …). Blank reasons are refused in the core, in the database (`CHECK`) and in the dialog. An adjustment is entered as the counted quantity; the difference is booked.
- **Append-only journal**: triggers refuse `UPDATE` and `DELETE` on `movements`. The stock table is a cache of the journal. **Verify** (status bar, `openparts verify`) compares it with the sum of all movements per article and location, checks that no running balance in the journal ever went below zero, and runs `PRAGMA integrity_check` and `foreign_key_check`. It runs on start, after import and after restore.
- The database file has its own `application_id` and `user_version`; files of other programs and files written by a newer OpenParts are refused. Creating the schema on first start is safe when several processes start at once (tested with 6 threads, 10 rounds).

## CSV import and export

- Separator `;`, `,` or tab (detected from the header line), UTF-8 with or without BOM, at most 20 MiB and 50,000 rows.
- Columns (English or German header names; only `number` and `name` are required): `number` (`artikelnummer`, …), `name` (`bezeichnung`), `category` (`kategorie`), `manufacturer` (`hersteller`), `manufacturer_number`, `supplier` (`lieferant`), `supplier_number` (`bestellnummer`), `unit` (`einheit`), `location` (`lagerort`), `bin` (`fach`), `min_stock` (`mindestbestand`), `price` (`preis`), `currency` (`währung`), `barcode` (`ean`), `notes` (`bemerkungen`), `stock` (`anfangsbestand`). Numbers may use `1’234.50`, `1'234,50` or `1234.5`.
- **Preview first.** Every row is checked (number of fields, required values, number formats and decimals, currency, duplicates inside the file and against existing barcodes, opening stock only for new articles and only with a location). Errors are listed per file line. The import button stays disabled while there is any error.
- **All or nothing.** The commit re-validates inside one `IMMEDIATE` transaction; new locations and suppliers are created, existing articles (same number) are updated, opening stock is booked as receipts with reason "CSV import" and the file name as reference. Any error rolls everything back.
- Export writes a new file `openparts-<kind>-<YYYYMMDD-HHMMSS>.csv` (never overwrites; `-2`, `-3`, … if needed), UTF-8 with BOM, separator from the settings. Cells starting with `=`, `+`, `-`, `@` are prefixed with `'` so spreadsheets do not run them as formulas; the import removes that prefix again.

## Labels and scanning

- The QR code (crate `qrcode`) contains the article number. The SVG label has the QR code, number, name and location/bin; the PNG (crate `png`, 300 dpi) has the QR code only. Files are named `label-<number>.svg/.png` and are never overwritten. The tests decode the PNG with `rqrr`.
- **Code128-B** (optional, "Codes on the label: QR + Code128" in the label tab, `openparts label --code128` on the command line): the article number as a Code128 barcode in code set B, written in `crates/openparts-core/src/code128.rs` without an extra crate (start B, one symbol per character, check symbol = (104 + Σ position × value) mod 103, stop; 10-module quiet zone on each side). The bars run across the full label width below the QR code; the module width follows from the label width (0.484 mm for `B-1002` on 62×29 mm). The label tab shows the check value, the number of modules and the module width, and warns below 0.19 mm. The bars are drawn as exact vector widths; they are not snapped to the dot grid of a printer.
- Only printable ASCII (space to `~`) can be encoded. For an article number with other characters (for example `ÖL-5W40`), Code128 is shown as unavailable with the character and its position, the label keeps the QR code only, printing a list says how many labels have no barcode, and saving a Code128 file is refused (`code128` error).
- "Save barcode PNG" (`--format code128_png`) writes `label-<number>-code128.png`: the barcode alone, 3 pixels per module at 300 dpi (0.254 mm), 120 pixels high.
- The check values in the unit tests (`PJJ123C` → 55, `Wikipedia` → 88, `P-1001` → 63, `A` → 34, space → 1) were computed by hand with the formula above; no independent barcode program or web reference was available in this environment. The pattern table is checked for its structure (6 elements of 1–4 modules summing to 11, an even number of bar modules, no duplicates, stop 13 modules) and against the well-known patterns of value 0, start B and stop. The PNG is read back by a small decoder in the test (bar widths → symbols → check symbol → text); that decoder uses the same pattern table, so it checks the drawing, not the table.
- **Scanning**: a USB/Bluetooth scanner in keyboard mode. Fast typing (at most 60 ms between keys, at least 3 characters) followed by Enter anywhere outside an input field is treated as a scan; Enter in the search box does the same. The code is looked up as barcode first, then as article number. **Camera scanning is out of scope.**
- Print: "Print" (one label) and "Print labels" (all shown articles) open the system print dialog with only the labels on the page. Printing to a real label printer was not tested.

## Backup and restore

- **Backup** uses the SQLite online backup API into `<folder>/openparts-backup-<stamp>.sqlite.partial`, switches the copy to a single file, opens it and checks application id, schema version, `integrity_check` and the journal, and only then renames it to `.sqlite` (no overwrite).
- **Restore** never touches the live database before the chosen file has been verified: the file is copied into the data folder, the copy is opened and fully checked (not a database, not OpenParts, newer schema, integrity, journal mismatch are refused with a message), then a **safety backup** of the current data is written to `<data>/backups/`, then the verified copy is written into the live database with the backup API and checked again. If that last check fails, the safety backup is restored. The app asks for confirmation first.

## Verification

| What | Where | How |
|---|---|---|
| Negative stock refused and nothing written; quantities must be positive; two connections issuing at once (25 rounds, only one succeeds); concurrent transfer/issue/adjust never negative; database `CHECK` and journal triggers; transfer atomicity; adjustment needs a reason; verify detects a tampered stock table; decimals, low stock, history balance, totals; archive instead of delete; scan by number and barcode; schema creation by 6 processes at once | Linux | `crates/openparts-core/tests/stock_rules.rs` (12) |
| CSV: preview writes nothing, bad rows reported per line and nothing written, failure in the middle rolls back, file-level errors, export round trip and formula guard | Linux | `crates/openparts-core/tests/csv_io.rs` (5) |
| Backup verified and never overwrites; restore with safety copy; damaged (corrupted pages), foreign, tampered, newer-schema, same-file and missing files refused and live data unchanged | Linux | `crates/openparts-core/tests/backup_restore.rs` (3) |
| PNG label decodes to the article number (rqrr), SVG escaping, no overwrite, structured errors; Code128 PNG decodes back to the article number (own decoder, 4 module widths), SVG with Code128 has one bar per dark run on every label size, non-ASCII numbers have no barcode and no file is written | Linux | `crates/openparts-core/tests/labels.rs` (6) and 3 unit tests |
| Code128-B: pattern table structure, hand-computed check values, full module pattern of a short code, non-ASCII refused | Linux | `crates/openparts-core/src/code128.rs` (4 unit tests) |
| CLI commands end to end, including `label --code128` and `--format code128_png` | Linux | `crates/openparts-cli/tests/cli.rs` (3) |
| Tauri commands on the **mock runtime** (not a GUI test) | Linux | `app/src-tauri/tests/commands.rs` (2) |
| Formatting, sorting, scan buffer; every UI string translated; every core error code translated | Node | `app/src/*.test.ts` (vitest, 11) |
| Whole UI in Chromium through the CLI bridge: empty start, broken CSV (4 row errors, nothing written), import, search, keyboard-wedge scan (fast vs slow typing), receipt, issue beyond stock refused, adjustment reason, transfer, history, low stock, journal, new/edit article with duplicate checks, context menu, labels (SVG/PNG files, print layout), Code128 label (check value shown, SVG with bars, barcode PNG size, unavailable for `ÖL-5W40` with the reason, print warning), CSV export, backup, corrupt backup refused, restore, locations and suppliers, German + dark with Swiss formats, no overflow at 1280×720, 1920×1080, 2560×1440, 3440×1440, 3840×2160, no console errors | Linux, Chromium | `app/e2e/ui.e2e.mjs` (23) |
| Native app through WebDriver (WebKitGTK): Tauri IPC, database in `OPENPARTS_DATA`, CSV import with row errors, issue beyond stock refused, PNG label, Code128 label and barcode PNG, verified backup | Linux, Xvfb | `app/e2e/native.e2e.mjs` (6) |

### Results on 2026-12-10, after adding Code128 (cloud VM, Linux 6.18, 4 vCPU Intel Xeon 2.30 GHz, 16 GB RAM, rustc 1.97.0, Node 22.23.5, Playwright 1.63.0)

| Command | Result |
|---|---|
| `cargo test --locked --workspace` | core unit 7, stock_rules 12, csv_io 5, backup_restore 3, labels 6, CLI 3, Tauri mock runtime 2: 38 passed, 0 failed |
| `cargo clippy --locked --workspace --all-targets -- -D warnings` | no warnings (clippy 1.97) |
| `cargo fmt --all --check` | clean |
| `cargo check --target x86_64-pc-windows-msvc -p openparts-core -p openparts-cli` (2026-12-09, not repeated) | **failed to build**: the bundled SQLite C code needs the MSVC tools (`lib.exe`), which are not available on Linux. Not type-checked for Windows. |
| `npx tsc --noEmit`, `npx vitest run` | passed; 11 tests |
| `node e2e/ui.e2e.mjs` | 23 passed, 0 failed |
| `npx tauri build --debug --no-bundle` then `xvfb-run -a -s "-screen 0 1280x800x24" node e2e/native.e2e.mjs` | built; 6 passed, 0 failed |

### Measured

Measured on 2026-12-09, before Code128 was added. Debug build of the CLI (`target/debug/openparts`), generated CSV with 10,000 articles in 25 locations (9,983 with opening stock), on a VM shared with other builds running at the same time. Wall-clock time of one run each:

| Step | Time |
|---|---|
| `openparts import big.csv` (preview, empty database) | 1.19 s |
| `openparts import --commit big.csv` (10,000 articles + 9,983 receipts in one transaction) | 3.93 s |
| `openparts verify` (10,000 articles, 9,983 movements) | 0.17 s |
| `openparts list` (10,000 rows) | 0.23 s |
| 200 × `openparts receive` (one process per booking, each a separate transaction with fsync) | 35.4 s (≈177 ms each; CPU time of a single run was ≈40 ms, the rest was waiting) |

Database size after the import: 2.0 MB. A release build was not measured. An earlier version took 29.0 s for the same commit because every article lookup summed the whole stock table; that was fixed before these numbers.

## Not verified

- **Windows**: not run and not type-checked (see above). The native e2e test is written to run there (no Linux-only steps outside `process.platform` guards), but has not.
- Real barcode scanners (only simulated key timing), real label printers, WebKitGTK and WebView2 print output. In particular, no Code128 label was read by a real scanner and none was printed; whether the bars survive printing on a 203 or 300 dpi label printer, and whether 0.19 mm is a sensible lower limit, is not verified.
- Real workshop data and imports from real spreadsheet programs (only generated CSV files).
- Power loss during a booking or a restore (SQLite's own guarantees are relied on; not tested).
- Restore while a second OpenParts window or the CLI is writing at the same time.

Not implemented: camera scanning (out of scope), EAN barcodes and Code128 code sets A and C (numbers are not packed in pairs, so long numeric codes are wider than necessary), purchase orders, multiple currencies beyond CHF/EUR, valuation methods (stock value is current price × stock), users and permissions, opening the export folder from the app.

## Layout

| Path | |
|---|---|
| `crates/openparts-core` | `db` (schema, checks), `catalog` (articles, locations, suppliers), `stock` (movements, history, verify), `csvio`, `labels`, `code128` (Code128-B encoder), `backup`, `qty` (decimal parsing), `service::dispatch` |
| `crates/openparts-cli` | `openparts` binary: `list`, `add-location`, `add-article`, `receive`, `issue`, `adjust`, `transfer`, `history`, `verify`, `import [--commit]`, `export`, `label`, `backup`, `restore`, hidden `ipc <cmd> <json>`; `--data <dir>` or `OPENPARTS_DATA` |
| `app/` | Tauri 2 + React 19 desktop app with OpenUI (`incubator/openui`) |

## Build and test

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --check
cd app && npm ci && npm run typecheck && npm test && npm run build
node e2e/ui.e2e.mjs                       # needs target/debug/openparts (OPENPARTS_BIN=<path>); SHOTS=<dir> saves screenshots
npx tauri build --debug --no-bundle
xvfb-run -a -s "-screen 0 1280x800x24" node e2e/native.e2e.mjs   # NATIVE_APP=<binary>, OPENPARTS_DATA=<dir> optional
npm run tauri dev                          # desktop app, Vite port 5183
```

The browser test starts Vite on port 5203 with a dev-only bridge (`/__bridge/<cmd>`, active only when `OPENPARTS_BRIDGE_DATA` is set) that runs `openparts ipc` for every call. The native test uses tauri-driver on port 4506. All tests use generated data in temporary folders and delete it afterwards (`KEEP=1` keeps it).

The desktop app stores its database in the platform app-data folder (`org.openecosystem.openparts`) unless `OPENPARTS_DATA` is set; the CLI uses the same folder by default.

## Screenshots

`docs/screenshots/` (generated data). **Browser screenshots** (Chromium, `SHOTS=../docs/screenshots node e2e/ui.e2e.mjs`): `openparts-light-1280.png` (English, history tab), `openparts-label-light-1280.png` (label tab), `openparts-code128-light-1280.png` (label with QR code and Code128), `openparts-dark-{1280,1920,2560,3440,3840}.png` (German, dark). **Native screenshots** (WebKitGTK under Xvfb): `openparts-native-linux-webdriver.png`, `openparts-native-linux-xvfb.png`.

## CI verification

Last verified run before this section was written: [48395660363](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48395660363) on commit 10da19c, conclusion success.

- Linux (ubuntu-latest): 30 Rust tests, 11 vitest tests, 22 browser end-to-end tests, 5 native GUI tests (tauri-driver, Xvfb)
- Windows (windows-latest runner): 30 Rust tests, 11 vitest tests, 5 native GUI tests (msedgedriver, WebView2); NSIS and MSI installers installed, started and uninstalled by the installer smoke test
- Rust counts include Tauri mock-runtime tests; those are not GUI tests.
- Windows was verified only on the GitHub runner (Windows Server, virtual hardware). Standard user: in full regression run [48407692138](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48407692138) a new local account in the Users group only installed the NSIS build per user (no administrator rights), the app ran for 20 s as that user with its WebView2 process, and the same user uninstalled it. Not verified: physical Windows 10/11 PCs, an interactive desktop session of a standard user, display scaling of 125-200 % (the runner display is 1024x768). See ecosystem/WINDOWS-MANUAL-TEST.md.
- Builds are unsigned development builds.
- These CI runs predate Code128; the counts above are from that state. The current local counts are under Verification.

On the Windows runner, msedgedriver (WebDriver for WebView2) dropped one typed character in the CSV import path in every run ("openparts-nativ" instead of "openparts-native"). The native test now types again and, if that also fails, sets the value through the input event and says so in the log. Whether a person typing on a real keyboard is affected is not known; not reproduced on Linux.

## Licence

Apache-2.0, see `LICENSE`.
