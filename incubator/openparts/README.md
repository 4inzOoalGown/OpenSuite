# OpenParts (working name)

Parts and spare-parts inventory for a small workshop or a hobbyist: articles with GTIN/EAN, storage locations, suppliers with dated prices, purchase orders with partial receipts, stock movements with an append-only journal, inventory reports (CSV and PDF), datasheets and images per article, QR, Code128 and EAN labels, A4 label sheets as PDF, and verified backups. Incubating inside OpenSuite; not released. Command line plus a desktop app (Tauri 2 + React), data in one SQLite file plus a folder of attachment copies.

## Status

**MVP.** Everything below is implemented and tested on Linux with generated data. Windows was not run in this round (see "Not verified"). No real workshop data, no real barcode scanner and no real label printer were used, and no barcode was read by a scanner.

## What it does

- **Articles**: number (unique, case-insensitive), name, category, manufacturer and manufacturer number, supplier and supplier number, unit, default location and bin, minimum stock, price in CHF or EUR, internal barcode (unique), **GTIN/EAN** (EAN-13 or EAN-8, check digit validated, unique), notes. Articles with movements cannot be deleted, only archived.
- **Locations** (code, description, notes) and **suppliers** (name, contact, customer number, notes). Per article and supplier: supplier article number, price, currency and the **date of the price** (a price without a date is refused), one main supplier. A location or supplier still in use cannot be deleted.
- **Purchase orders** (see below): draft, ordered, partially received, received, cancelled; receipts booked into stock; history of every change.
- **Movements**: receipt, issue, adjustment, transfer. Each movement is one SQLite transaction (`BEGIN IMMEDIATE`). Quantities have up to 3 decimals (stored as integer thousandths), prices 2 decimals (stored as cents).
- **Pick lists** (see below): articles and quantities for a job, with stock, reserved and missing quantity; take out and return completely or in part.
- **Stocktaking** (see below): count a location or category by scanning or typing, check the differences, book only the confirmed ones.
- **Reports**: stock value by location and by category, low stock with open orders, movements in a period, slow movers; as table in the app, CSV, or one PDF with all five.
- **Attachments**: datasheets, images and other files per article, copied into the data folder with their SHA-256.
- **Labels**: single labels with a QR code, Code128 or EAN-13/EAN-8 (SVG and PNG), and **label sheets** from templates (A4 or single labels) as PDF, PNG per page or printed from the app.
- **Scanning** with a keyboard-wedge scanner (the scanner types the code plus Enter); a scan finds the internal barcode, the GTIN or the article number.
- **CSV import** with preview and per-row errors; **CSV export** of articles, stock per location or movements.
- **Backup and restore** with the SQLite backup API and verification; attachments travel inside the backup.
- English (en-GB) and German (de-CH: `03.12.2026`, `1’234.50`), light and dark theme.

## Stock rules

- **No negative stock.** An issue, a transfer or a negative adjustment larger than the stock at that location is refused with "Not enough stock of B-1002 at SHELF-A: 12 pcs available, 13 pcs requested"; nothing is written. The database enforces it as well (`CHECK (qty >= 0)` on the stock table), so a bug or a second program cannot drive it negative either.
- **Concurrent bookings**: every movement takes the write lock first (`BEGIN IMMEDIATE`, 10 s busy timeout) and checks the stock inside that transaction. Tested with two connections issuing the last pieces at the same moment (25 rounds): exactly one succeeds, the other gets `insufficient_stock`.
- **Transfers are atomic**: the journal entry, the decrease at the source and the increase at the destination commit together or not at all (tested by failing the destination update with a temporary trigger).
- **Adjustments need a reason** (stocktake, damage, loss, …). Blank reasons are refused in the core, in the database (`CHECK`) and in the dialog. An adjustment is entered as the counted quantity; the difference is booked.
- **Append-only journal**: triggers refuse `UPDATE` and `DELETE` on `movements`. The stock table is a cache of the journal. **Verify** (status bar, `openparts verify`) compares it with the sum of all movements per article and location, checks that no running balance in the journal ever went below zero, checks that the received quantity of every order line equals the receipts booked for it (`order_differences`), checks the same for the taken and returned quantities of pick list lines (`pick_differences`), and runs `PRAGMA integrity_check` and `foreign_key_check`. It runs on start, after import and after restore.
- The database file has its own `application_id` and `user_version`; files of other programs and files written by a newer OpenParts are refused. Creating the schema on first start is safe when several processes start at once (tested with 6 threads, 10 rounds).

## Schema 3 and the upgrade

Schema 2 adds the GTIN column, supplier customer numbers, supplier prices per article, purchase orders (orders, lines, events), label templates and attachments. Schema 3 adds pick lists, stocktakings and, on movements, the pick list line or stocktaking line they belong to. An older database is upgraded when it is opened:

1. **Copy first.** `VACUUM INTO` writes `<data>/backups/openparts-schema<old>-before-upgrade-<stamp>.sqlite`. The name is new every time (`-2`, `-3`, … if the name is taken; an earlier copy is never overwritten). The copy is opened read-only and must report the old schema and pass `integrity_check`; otherwise it is deleted and the upgrade stops with `upgrade_copy` and the database is untouched.
2. Then the migration runs in one `BEGIN IMMEDIATE` transaction and sets `user_version = 3`; on any error it rolls back.

Restoring an older backup upgrades the restored data the same way. Tested in `crates/openparts-core/tests/upgrade.rs` with a schema 1 file written by the previous release (`tests/fixtures/schema1.sqlite`, generated data): two opens leave two different copies, the copy still has schema 1 and the original rows, the upgraded file keeps all rows and the journal check passes; a file with a newer schema is refused. The step from schema 2 is tested with `tests/fixtures/schema2.sqlite`, written by the version before pick lists (articles, movements, a partly received order, a supplier price, an attachment).

## Purchase orders

- Numbers `PO-<year>-0001`, `-0002`, … A draft gets lines (article, quantity, unit price; empty price = the supplier price for that article in the order currency). **Mark as ordered** fixes the lines. **Receive goods** books receipts for any subset of the lines, each to a chosen location, with the delivery note: reference `PO-2026-0001 / LS 9001`, unit price from the line. All lines of one receipt are one transaction (tested by failing one line: nothing is booked).
- Status follows from the quantities: partially received while any line is open, received when all are complete. A cancelled order keeps its lines and history and accepts no receipt. Allowed actions per status are one table in the core (`purchasing.rs`) and the same table in the UI (`model.ts`, tested by vitest).
- **Over-receipt** (more than ordered) is refused with `over_receive` unless confirmed (`--confirm-over`, checkbox in the dialog). A confirmed over-receipt is written as an extra event `over_confirmed` with the article numbers.
- Every change is an event (`created`, `edited`, `ordered`, `received`, `over_confirmed`, `cancelled`) with time and note, shown as history.
- **On order**: the open quantity of ordered/partial orders is shown per article and in the low-stock report ("covered" when stock plus open orders reaches the minimum).

## Pick lists

- Numbers `PL-<year>-0001`, … One line per article; adding the same article again raises its quantity. Articles are added by number, by any code the scan finds, or with the scanner while the list is open.
- **Reserved** is the open quantity on other open lists. It is information only: it does not stop an issue. **Missing** is the open quantity that stock minus reservations does not cover.
- **Take out** proposes places (default location first, then the location with the most stock) in walking order: location, bin, number, with `B-2` before `B-10`. All lines are issues in one transaction with the reference `PL-2026-0001 · name`; if one line fails, nothing is booked. Never more than the stock or the open quantity. What is not taken stays open.
- **Return** books receipts with the reason "Returned", never more than was taken. A return does not open the line again.
- A list with movements cannot be deleted, only closed; the rest is then no longer reserved. A copy starts with the same lines and nothing taken.
- **Order missing** creates one draft purchase order per main supplier. Quantities already on draft or open orders are deducted; articles without a main supplier are named and not ordered.
- PDF and CSV in walking order. The bin is known only for the default location of an article.

## Stocktaking

- Numbers `ST-<year>-0001`, … Scope: a location, a category or both. Each article and location is one line. Counts are saved at once, so counting can stop and continue later.
- A scan adds 1; typing sets the quantity. With "Every scan counts 1" off, a scan jumps to the quantity field. In a category count an article at several locations asks for the location first. A fast code plus Enter in a quantity field is treated as a scan, not as a quantity.
- **Expected** is the booked stock at the moment of the count and is stored with it. It can be hidden while counting; the check of the differences always shows it.
- **Movements while counting**: the difference is counted minus expected *at the time of the count*. Booking adds this difference to the stock at the time of booking, so receipts, issues and transfers after the count are kept. Example: 10 booked, 8 counted, then 5 received: −2 is booked and 13 are left. Such lines are marked "moved since" and are left out of "Confirm all".
  - A scan that would add to a count after a movement is refused; count again and type the total.
  - After a later *adjustment* of the same stock, or if the difference would take the stock below zero, the line must be counted again and blocks nothing else.
  - A movement that is physically done but booked only after the count cannot be recognised. Book open issues and receipts before counting.
- **Recount** marks a line; it cannot be confirmed until it is counted again or the mark is removed.
- **Booking**: only confirmed differences, as adjustments with the reason "Stocktake" and the reference `ST-2026-0001 · name`, all in one transaction. The stocktaking is then closed. Lines not counted are never treated as zero.
- Report as PDF and CSV with expected, counted, difference, value and status. The value uses the article price; once booked, the price is fixed in the report.

## Reports

| Report | Content |
|---|---|
| Value by location | stock × article price per location and currency; articles without price are counted, not valued |
| Value by category | the same per category |
| Low stock | stock below minimum, missing quantity, open orders, quantity after orders, covered or not |
| Movements | per article in a period (local days, end day inclusive): receipts, issues, adjustments, transfers, net change, count |
| Slow movers | stock on hand with no issue for N days (default 180), last issue, last movement, value |

CSV export: new file `openparts-report-<kind>-<stamp>.csv` (never overwritten), UTF-8 with BOM, formula guard as for the other exports. PDF: one file with all five sections in the chosen language, written with `pdf-writer` and the standard Helvetica font (WinAnsi encoding; characters outside it are printed as `?`).

## Attachments

- A file is **copied** into `<data>/attachments/` under a new name; the original is never changed or moved. Stored: original name, kind (datasheet for PDF, image, other), size, SHA-256 (`sha2` crate), date, note. Limit 50 MiB per file.
- **Verify** recomputes the SHA-256 of every copy and reports missing and changed files. **Open** (desktop) checks the hash first and refuses a changed file (`attachment_changed`), then opens it with the system default program (`open` crate). Only PDF, PNG, JPEG, GIF, WebP, BMP, TXT and CSV copies are opened; any other type (for example `.exe`, `.bat`, `.ps1`, `.lnk`, `.svg`, `.html`) is refused with `attachment_not_openable`, so a program or script attached by mistake is never started; images up to 8 MiB are previewed in the app. Removing an attachment deletes only the app's copy.
- Backups contain the attachment files (table `backup_files`, checked against the SHA-256); restore writes them back and verifies them.

## CSV import and export

- Separator `;`, `,` or tab (detected from the header line), UTF-8 with or without BOM, at most 20 MiB and 50,000 rows.
- Columns (English or German header names; only `number` and `name` are required): `number` (`artikelnummer`, …), `name` (`bezeichnung`), `category` (`kategorie`), `manufacturer` (`hersteller`), `manufacturer_number`, `supplier` (`lieferant`), `supplier_number` (`bestellnummer`), `unit` (`einheit`), `location` (`lagerort`), `bin` (`fach`), `min_stock` (`mindestbestand`), `price` (`preis`), `currency` (`währung`), `barcode` (`code`, `strichcode`), `gtin` (`ean`, `ean13`, `ean8`), `notes` (`bemerkungen`), `stock` (`anfangsbestand`). Numbers may use `1’234.50`, `1'234,50` or `1234.5`. Note: `ean` now maps to the GTIN column, which is validated; an internal code that is not a valid EAN belongs in `barcode`.
- **Preview first.** Every row is checked (number of fields, required values, number formats and decimals, currency, GTIN length and check digit, duplicates inside the file and against existing barcodes and GTINs, opening stock only for new articles and only with a location). Errors are listed per file line. The import button stays disabled while there is any error.
- **All or nothing.** The commit re-validates inside one `IMMEDIATE` transaction; new locations and suppliers are created, existing articles (same number) are updated, opening stock is booked as receipts with reason "CSV import" and the file name as reference. Any error rolls everything back.
- Export writes a new file `openparts-<kind>-<YYYYMMDD-HHMMSS>.csv` (never overwrites; `-2`, `-3`, … if needed), UTF-8 with BOM, separator from the settings. Cells starting with `=`, `+`, `-`, `@` are prefixed with `'` so spreadsheets do not run them as formulas; the import removes that prefix again.

## Barcodes

### EAN-13 and EAN-8 (GTIN)

- Check digit (GS1 mod 10): from the right, the digits before the check digit are weighted 3, 1, 3, 1, …; the check digit is `(10 − sum mod 10) mod 10`. The same rule covers GTIN-8 and GTIN-13. A wrong check digit is **refused, never corrected** ("Wrong check digit: the last digit is 2, it must be 1"); `openparts ean <7 or 12 digits>` computes it.
- Sources: the GS1 General Specifications (section on the check digit calculation, the standard mod-10 method) and the EAN/UPC barcode symbology (ISO/IEC 15420). The test examples are commonly published ones: `400638133393` → `1` (EAN-13 `4006381333931`, the example in the Wikipedia article "International Article Number"), `629104150021` → `3`, ISBN-13 `978030640615` → `7`, EAN-8 `9638507` → `4`. **These sources and examples are from memory: the web pages could not be fetched in this environment, so they were not re-checked online.** The same examples are tested in Rust (`ean.rs`) and in TypeScript (`model.test.ts`).
- Encoding: start guard 101, left half in L/G patterns chosen by the first digit (EAN-13) or L only (EAN-8), centre guard 01010, right half R patterns, end guard 101; 95 modules for EAN-13, 67 for EAN-8; quiet zones 11/7 modules (EAN-13) and 7/7 (EAN-8). The tables are checked for their structure (R is the complement of L, G is R reversed) and a PNG is decoded back by an independent decoder in the test, including the quiet zones.
- Module width: nominal 0.33 mm (magnification 100 %); labels warn below **0.264 mm** (80 %, the lower end of the magnification range as I remember it from the GS1 specification; not re-checked).

### Code128

- Implemented without an extra crate (`code128.rs`). A text of only digits with an even length (at least 2) is encoded in **code set C** (two digits per symbol, start C = 105); anything else in **code set B** (start B = 104). There is no switching between sets inside one barcode, so a mixed text like `AB1234567890` is all set B and wider than necessary. Check symbol = (start + Σ position × value) mod 103, stop, quiet zone 10 modules. Example: `00123456` is 4 set C symbols: start, 4 symbols, check symbol and stop are 79 modules plus the quiet zones, against 101 modules in set B (test `even_digit_numbers_use_set_c_and_decode_back`).
- Only printable ASCII (space to `~`) can be encoded. For other characters (for example `ÖL-5W40`) Code128 is shown as unavailable with the character and its position.
- The check values in the unit tests (`PJJ123C` → 55, `Wikipedia` → 88, `P-1001` → 63, `A` → 34, space → 1) were computed by hand with the formula; no independent barcode program was available. The PNG is decoded back by a small decoder in the test that uses the same pattern table, so it checks the drawing and the set C packing, not the table itself.
- Labels warn below 0.19 mm module width (a common lower limit for printed Code128; not verified with a printer).

## Labels and label sheets

- **Single labels** (label tab, `openparts label`): QR code with the article number, optional Code128 below it, SVG and PNG (`png` = QR, `code128_png` = Code128, `ean_png` = EAN of the GTIN, 3 px per module and 180 px high by default, with quiet zones). Files are never overwritten. The QR PNG is decoded in the tests with `rqrr`.
- **Templates** (`label_templates` table, editable in the app, `openparts templates`): name, label width and height in mm, barcode (QR, Code128, EAN), fields (article number, name, location, category, manufacturer, GTIN, supplier number, price), paper (single label or A4 with columns, rows, margins and gaps) and printer resolution (203, 300 or 600 dpi). Four templates are created: 62 × 29 mm QR, 50 × 25 mm Code128 at 203 dpi, A4 3 × 8 at 70 × 37 mm with EAN, A4 4 × 10 at 48.5 × 25.4 mm with Code128. A template whose labels do not fit on A4 is refused (`template_too_big`, with the needed size).
- **Sheets**: a queue of articles with copies (scan or type the number or GTIN), "skip" for the first N labels of a partly used A4 sheet. The **bar width is snapped to whole printer dots** at the template resolution (for example 0.508 mm = 6 dots at 300 dpi), and the app and CLI show the module width, the dots, the number of modules and the check digit; a module below the minimum shows a warning (but is still written). Articles without a GTIN on an EAN template, or with a number that Code128 cannot encode, are listed as problems and get a label without barcode.
- Output: PDF (vector, one page per sheet, `openparts labels <template> NUMBER*COPIES … --dir`), PNG per page at the template resolution (capped at 300 dpi; 2480 × 3508 px for A4 at 300 dpi), or the system print dialog with the sheet as images at their size in mm. Whether a printer driver scales the page (it must print at 100 %) is not controlled by the app.
- **Scanning**: a USB/Bluetooth scanner in keyboard mode. Fast typing (at most 60 ms between keys, at least 3 characters) followed by Enter anywhere outside an input field is treated as a scan; Enter in the search box does the same. The code is looked up as internal barcode, GTIN (with check digit validation: a scanned EAN with a wrong check digit gives an error, not "not found"), then article number. **Camera scanning is out of scope.**

## Backup and restore

- **Backup** uses the SQLite online backup API into `<folder>/openparts-backup-<stamp>.sqlite.partial`, adds every attachment file to the table `backup_files` of the copy (with its SHA-256), switches the copy to a single file, opens it and checks application id, schema version, `integrity_check`, the journal and the attachment hashes, and only then renames it to `.sqlite` (no overwrite). Missing attachment copies are reported (`attachments_missing`), not hidden.
- **Restore** never touches the live database before the chosen file has been verified: the file is copied into the data folder, the copy is opened and fully checked (not a database, not OpenParts, newer schema, integrity, journal mismatch and attachment data that does not match its SHA-256 are refused with a message), then a **safety backup** of the current data is written to `<data>/backups/`, the attachment files from the backup are written into the attachments folder (files already present with the right hash are kept), the verified copy is written into the live database with the backup API, and the database is opened and checked again; a schema 1 backup is upgraded at that point, with its `VACUUM INTO` copy first. If that last check fails, the safety backup is restored. The app asks for confirmation first.

## Command line

`openparts [--data DIR] <command>`: `list`, `add-location`, `add-article [--gtin]`, `scan CODE`, `ean DIGITS`, `suppliers`, `add-supplier [--contact --customer-number --notes]`, `supplier-price NUMBER SUPPLIER [--supplier-number --price --currency --date]`, `order new|line|send|receive|cancel|list|show`, `attach NUMBER FILE`, `attachments NUMBER`, `detach ID`, `verify-attachments`, `report value_location|value_category|low|movements|slow|pdf [--dir --from --to --days --lang --delimiter]` (without `--dir` the CSV is printed), `templates`, `labels TEMPLATE NUMBER[*COPIES]… --dir [--skip --lang]`, `receive`, `issue`, `adjust`, `transfer`, `history`, `verify`, `import [--commit]`, `export`, `label [--format svg|png|code128_png|ean_png] [--code128]`, `backup`, `restore`; hidden `ipc <cmd> <json>` (`-` reads the JSON from stdin). Every function of the app is also reachable through `ipc` (`service::dispatch`); pick lists and stocktaking have no subcommands of their own.

## Verification

| What | Where | How |
|---|---|---|
| Negative stock refused and nothing written; quantities must be positive; two connections issuing at once (25 rounds, only one succeeds); concurrent transfer/issue/adjust never negative; database `CHECK` and journal triggers; transfer atomicity; adjustment needs a reason; verify detects a tampered stock table; decimals, low stock, history balance, totals; archive instead of delete; scan by number and barcode; schema creation by 6 processes at once | Linux | `crates/openparts-core/tests/stock_rules.rs` (12) |
| Schema 1 and 2 upgrades with a `VACUUM INTO` copy first, a second open never overwrites the first copy, restoring a schema 1 backup upgrades it, newer schema refused | Linux | `crates/openparts-core/tests/upgrade.rs` (4) |
| Suppliers with customer number and dated prices; order state table; full receipt closes the order; over-receipt only with confirmation (`over_confirmed` event); receipt is one transaction and rolls back | Linux | `crates/openparts-core/tests/purchasing.rs` (5) |
| Pick lists: reserved and missing, partial and complete take-out and return, one transaction, copy, close, order drafts without ordering twice, walking order, PDF and CSV, backup and restore | Linux | `crates/openparts-core/tests/picking.rs` (5) |
| Stocktaking: scopes, counting and continuing, movements while counting, recount, adjustment after the count, booking only confirmed differences in one transaction, report, backup and restore | Linux | `crates/openparts-core/tests/stocktake.rs` (7) |
| Attachments copied with SHA-256, originals untouched, changed/missing copies detected, remove deletes only the copy; backup carries the files and restore verifies them | Linux | `crates/openparts-core/tests/attachments.rs` (2) |
| GTIN validated, unique and scannable; CSV import checks GTIN check digits; EAN PNG decoded back with quiet zones; templates, sheets, dot-snapped module width, PDF text and PNG pages; reports (values, low with orders, movements in a period, slow movers, CSV and PDF in both languages) | Linux | `crates/openparts-core/tests/gtin_sheets_reports.rs` (5) |
| CSV: preview writes nothing, bad rows reported per line and nothing written, failure in the middle rolls back, file-level errors, export round trip and formula guard | Linux | `crates/openparts-core/tests/csv_io.rs` (5) |
| Backup verified and never overwrites; restore with safety copy; damaged, foreign, tampered, newer-schema, same-file and missing files refused and live data unchanged | Linux | `crates/openparts-core/tests/backup_restore.rs` (3) |
| QR PNG decodes to the article number (rqrr); Code128 PNG decodes back in set B and set C; SVG escaping and bars; non-ASCII numbers have no barcode; structured errors | Linux | `crates/openparts-core/tests/labels.rs` (7) |
| Unit tests: Code128 table, check values, set C (5); EAN published check digits, wrong digits refused, L/G/R tables, module layout (4); PDF WinAnsi; sheet text wrapping; dates; decimals; natural order | Linux | `crates/openparts-core/src/*.rs` (15) |
| CLI end to end: stock commands, import, `ipc` (also over stdin), Code128 label, EAN, suppliers and prices, order with partial and confirmed over-receipt, reports CSV/PDF, attachments, label sheet PDF | Linux | `crates/openparts-cli/tests/cli.rs` (4) |
| Tauri commands on the **mock runtime** (not a GUI test), including `open_attachment` with a recording opener (a changed copy and an attached `.bat` are not opened) | Linux | `app/src-tauri/tests/commands.rs` (3) |
| Formatting, sorting, scan buffer, GTIN check digits, order status table, over-receipt, periods, sheet counts, sizes, sums of a stocktaking; every UI string translated in both languages; every core error code translated | Node | `app/src/*.test.ts` (vitest, 22) |
| Whole UI in Chromium through the CLI bridge: the 23 earlier checks plus GTIN (live check digit message, scan by EAN, wrong check digit), supplier customer number and dated prices, purchase order (lines, total, ordered, partial receipt, over-receipt needs the checkbox, events), open order in the low-stock report and cancelled order with history, reports (totals equal the core, period, slow movers, CSV and PDF files), attachments (SHA-256, tamper detected, open refused, remove, in the backup), label sheets (30 EAN labels with skip 2 → 2 pages, module width = dots × 25.4 / dpi, PDF with 30 EAN texts, PNG 2480 × 3508, too-big template refused, narrow-bar warning), pick list (scanner, partial take-out, return, files, order draft), stocktaking (scan, typing, continue, movement while counting, recount, booking), take-out dialog at 390 px, German views at 1280 and 3840 | Linux, Chromium | `app/e2e/ui.e2e.mjs` (34) |
| Native app through WebDriver (WebKitGTK): the 6 earlier checks plus a purchase order with partial and confirmed over-receipt (stock and events checked through Tauri IPC), an attachment copied in (SHA-256 and the copy checked on disk), a PDF report, an A4 Code128 label sheet PDF with 5 labels | Linux, Xvfb | `app/e2e/native.e2e.mjs` (10) |

### Results on 2026-12-22, pick lists and stocktaking (Linux)

| Command | Result |
|---|---|
| `cargo fmt --all --check`, `cargo clippy --locked --workspace --all-targets -- -D warnings` | clean, no warnings |
| `cargo test --locked`, `cargo test --locked -p openparts-app` | 78 passed, 0 failed (core 71, CLI 4, Tauri mock runtime 3) |
| `npx tsc --noEmit`, `npx vitest run` | passed; 22 tests |
| `node e2e/ui.e2e.mjs` | 34 passed, 0 failed |
| Browser version (wasm) in Chromium at 390 × 780, by hand with a script that is not in the repository | a schema 2 database written by the previous wasm core was upgraded; take-out, PDF, counting, reload and booking worked |

The native test was not run in this round.

### Results on 2026-12-10, after this round (cloud VM, Linux 6.18, 4 vCPU Intel Xeon 2.30 GHz, 16 GB RAM, rustc 1.97.0 and 1.100.1, Node 22.23.5, Playwright 1.63.0)

| Command | Result |
|---|---|
| `cargo fmt --all --check` | clean |
| `cargo clippy -j 2 --workspace --all-targets -- -D warnings` (1.97) | no warnings |
| `cargo +1.100.1 clippy -j 2 --locked --workspace --all-targets -- -D warnings` | no warnings |
| `cargo test -j 2 --workspace` | core unit 14; core integration 42 (stock_rules 12, csv_io 5, backup_restore 3, labels 7, upgrade 3, purchasing 5, attachments 2, gtin_sheets_reports 5); CLI 4; Tauri mock runtime 3: 63 passed, 0 failed |
| `npx tsc --noEmit`, `npx vitest run` | passed; 20 tests |
| `node e2e/ui.e2e.mjs` (twice) | 31 passed, 0 failed; 31 passed, 0 failed |
| `npx tauri build --debug --no-bundle -- -j 2` then `xvfb-run -a -s "-screen 0 1280x800x24" node e2e/native.e2e.mjs` (twice) | built; 10 passed, 0 failed; 10 passed, 0 failed |

### Measured

2026-12-10, debug build of the CLI, generated CSV with 10,000 articles in 25 locations, all with a valid GTIN, on the VM above with no other build running. Wall-clock time of one run each (`date` before and after):

| Step | Time |
|---|---|
| `openparts import big.csv` (preview, empty database) | 1.97 s |
| `openparts import --commit big.csv` (10,000 articles, 9,931 opening receipts) | 6.26 s |
| `openparts verify` | 0.11 s |
| `openparts report value_location` / `value_category` / `low` | 0.02 / 0.01 / 0.02 s |
| `openparts report movements --from 2026-01-01 --to 2026-12-31` / `slow --days 180` | 0.07 / 0.09 s |
| `openparts report pdf` (all five sections, 10,000 articles; 7.7 MB file) | 0.45 s |
| `openparts labels` 1,000 labels, A4 4 × 10 Code128 (1.5 MB) / A4 3 × 8 EAN (1.8 MB) | 0.16 / 0.16 s |
| 100 × `openparts order line` (one process each) | 0.84 s |
| `openparts order receive` with 100 lines in one transaction | 0.06 s |

Database size after the import: 2.96 MB. The earlier commit time (3.93 s on 2026-12-09, schema 1) was measured on a busier VM; the difference was not investigated. A release build was not measured.

## Not verified

- **Windows**: not run in this round. The native e2e test is written to run there (paths with `path.join`, no Linux-only steps outside `process.platform` guards), but the new checks have not run on WebView2.
- **Scan timing is tested with synthetic key events.** The browser test sends a scan as one burst of `keydown` events inside the page. Keys typed through Playwright get their time stamp only when the renderer accepts them, so a busy renderer (for example 120 ms once) made gaps above 60 ms and the scan check timed out now and then in CI (measured with a probe: 125 ms gap). Whether a real scanner's keys keep their timing in WebView2 and WebKitGTK while the app is busy is not verified. Slow typing is still tested with real Playwright keystrokes.
- **Pick lists and stocktaking** were not run in the native app (WebDriver) or on a real phone.
- **No barcode was read by a real scanner and no label was printed.** Check digits, bar patterns and module widths are checked by tests and own decoders only. Whether EAN labels at 0.508 mm or Code128 at 0.339 mm scan reliably after printing on a 203/300 dpi label printer or an office laser printer is not known. The EAN check-digit sources and the 0.264 mm minimum are from memory (see Barcodes).
- PDF files were checked as text (page count, strings) and not opened in a PDF viewer; the printed size of sheets from the print dialog depends on the printer driver scaling.
- Opening an attachment with the system program was tested with a recording opener (mock runtime) only; the real `open` call was not run in the native test because it would start an external program.
- Real workshop data and imports from real spreadsheet programs (only generated CSV files).
- Power loss during a booking, a migration or a restore (SQLite's own guarantees are relied on; not tested).
- Restore while a second OpenParts window or the CLI is writing at the same time.

Not implemented: camera scanning (out of scope), Code128 code set A and switching between sets inside one barcode, UPC-A/UPC-E and EAN add-ons, GS1-128 application identifiers, sending orders to suppliers (e-mail or PDF order form), partial cancellation of order lines, multiple currencies beyond CHF/EUR, valuation methods (stock value is current price × stock), users and permissions, opening the export folder from the app.

## Layout

| Path | |
|---|---|
| `crates/openparts-core` | `db` (schema, checks, upgrade), `catalog` (articles, locations, suppliers, supplier prices), `stock` (movements, history, verify), `purchasing` (orders), `picking` (pick lists), `stocktake`, `reports`, `attachments`, `csvio`, `labels`, `code128`, `ean`, `sheets` (templates, sheet layout), `pdf`, `backup`, `qty`, `service::dispatch` |
| `crates/openparts-cli` | `openparts` binary (see Command line) |
| `app/` | Tauri 2 + React 19 desktop app with OpenUI (`incubator/openui`); `purchasing.tsx`, `panels.tsx` (supplier prices, files), `reports.tsx`, `labels.tsx` (sheets, templates), `picking.tsx`, `stocktake.tsx` |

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

The browser test starts Vite on port 5203 with a dev-only bridge (`/__bridge/<cmd>`, active only when `OPENPARTS_BRIDGE_DATA` is set) that runs `openparts ipc <cmd> -` for every call and writes the arguments to its stdin (large label PNG pages do not fit on a command line). The native test uses tauri-driver on port 4506. All tests use generated data in temporary folders and delete it afterwards (`KEEP=1` keeps it). Note: `cargo test` rebuilds `openparts-app` as a dev build that loads the UI from the Vite dev server; run `npx tauri build --debug --no-bundle` again before the native test.

The desktop app stores its database in the platform app-data folder (`org.openecosystem.openparts`) unless `OPENPARTS_DATA` is set; the CLI uses the same folder by default.

Dependencies added in this round: `sha2` 0.10 (MIT OR Apache-2.0), `pdf-writer` 0.15 (MIT OR Apache-2.0), `open` 5 (MIT, desktop app only).

## Screenshots

`docs/screenshots/` (generated data). **Browser screenshots** (Chromium, `SHOTS=../docs/screenshots node e2e/ui.e2e.mjs`): `openparts-light-1280.png` (English, history tab), `openparts-label-light-1280.png` (label tab), `openparts-code128-light-1280.png` (label with QR code and Code128), `openparts-orders-light-1280.png` (received order with events), `openparts-reports-light-1280.png` (value by location), `openparts-files-light-1280.png` (attachments), `openparts-labels-light-1280.png` (A4 EAN sheet), `openparts-orders-dark-3840.png` (German, dark, cancelled order), `openparts-dark-{1280,1920,2560,3440,3840}.png` (German, dark). **Native screenshots** (WebKitGTK under Xvfb, label sheet view at the end of the test): `openparts-native-linux-webdriver.png`, `openparts-native-linux-xvfb.png`.

## CI verification

Last verified run before this section was written: [48395660363](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48395660363) on commit 10da19c, conclusion success.

- Linux (ubuntu-latest): 30 Rust tests, 11 vitest tests, 22 browser end-to-end tests, 5 native GUI tests (tauri-driver, Xvfb)
- Windows (windows-latest runner): 30 Rust tests, 11 vitest tests, 5 native GUI tests (msedgedriver, WebView2); NSIS and MSI installers installed, started and uninstalled by the installer smoke test
- Rust counts include Tauri mock-runtime tests; those are not GUI tests.
- Windows was verified only on the GitHub runner (Windows Server, virtual hardware). Standard user: in full regression run [48407692138](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48407692138) a new local account in the Users group only installed the NSIS build per user (no administrator rights), the app ran for 20 s as that user with its WebView2 process, and the same user uninstalled it. Not verified: physical Windows 10/11 PCs, an interactive desktop session of a standard user, display scaling of 125-200 % (the runner display is 1024x768). See ecosystem/WINDOWS-MANUAL-TEST.md.
- Builds are unsigned development builds.
- These CI runs predate Code128, schema 2, purchase orders, reports, attachments and label sheets; the counts above are from that state. The current local counts are under Verification.

On the Windows runner, msedgedriver (WebDriver for WebView2) dropped one typed character in the CSV import path in every run ("openparts-nativ" instead of "openparts-native"). The native test now types again and, if that also fails, sets the value through the input event and says so in the log. Whether a person typing on a real keyboard is affected is not known; not reproduced on Linux.

## Licence

Apache-2.0, see `LICENSE`.
