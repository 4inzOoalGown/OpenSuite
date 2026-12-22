# OpenSchema (working name)

A prototype for drawing electrical schematics. The project file holds a real connectivity model: symbols with connection points, wires between them, devices with reference designations and cables with cores. Potentials (nets), wire numbers, cross-references, terminal diagrams, checks and reports are all computed from that model, not from the drawing.

This is an incubator prototype inside OpenSuite and has not been released. It has a command line and a desktop app (Tauri 2 + React).

It makes no claim of conformance with IEC, EN, NIN or any other standard. Check every drawing yourself before you use it for anything real.

## What it does

- **Multi-page projects.** Five page types:
  - circuit diagram;
  - single-line diagram;
  - distribution diagram;
  - principle diagram;
  - terminal diagram.

  Every page is A3 landscape with a frame, 10 columns of 40 mm and a title block. The title block has seven editable fields at project level; a page can override values in the project file.
- **Editor.**
  - SVG canvas with a 5 mm grid and snapping.
  - Place, wire, move, rotate (90° steps) and delete, with undo/redo.
  - Zoom and pan with the wheel, middle button, Space+drag or Home (fit).
  - Pages list with a context menu; devices and cables lists; symbol library with search; inspector for symbols, wires and pages.
  - Checks panel and report tabs. Every row jumps to its place on the page.
  - Status bar showing page, cursor position (mm and column), counts, check summary, numbering state and analysis time.
  - Keyboard shortcuts: Ctrl+N/O/S/Shift+S/P, Ctrl+Z/Y, V, W, R, Del, PgUp/PgDn, Home, +/−, F9, Esc.
  - English (en-GB) and German (de-CH formats, e.g. `1’234.50`, `03.12.2026`); light, dark or follow the system.
- **Connectivity model (Rust core).** Union-find over:
  - symbol connection points and free wire ends;
  - wires;
  - internal bridges of symbols (terminals, junctions, busbar);
  - same-named page connectors and potential symbols (L1, N, 24V, PE …).

  Only circuit pages form electrical potentials. Overview pages (single-line, distribution, principle) are representations: their wires are not part of the potentials, and they are not numbered.
- **Devices.** Reference designations in the style of IEC 81346 (`=function+location-product`). The UI shows the short form relative to the page (e.g. `-K1` on a page with `=A1+C1`).
  - One device can have one main representation (coil, breaker, motor …), any number of secondary ones (contacts) and overview representations.
  - Cross-references (`/page.column`) are computed. A coil shows a contact mirror listing every contact with its connection numbers and location; contacts and overview symbols point to the main symbol; page connectors point to their partners.
- **Wire numbering.** Three configurable schemes:
  - per potential with a counter;
  - per potential as `page.column.n`;
  - one number per wire.

  You can set a prefix, start value and digits, and choose whether potential names (L1, N, 24V) are used as numbers.
  - The order is page → column → position, so running it again gives the same result. The tests check that a second run changes nothing.
  - Locked numbers are kept and skipped by the counter.
  - Mode "only wires without number" keeps existing numbers.
- **Cables.** A cable has cores. A wire can be assigned to a cable core; the core and the cable tag appear on the drawing and in the cable report.
- **Terminal strips.** Terminals belong to a strip device. A terminal page draws the terminal diagram of a strip from the connections: upper and lower target, wire number and cable core.
- **Checks.** Each check reports a location (page, column, x/y) and can jump to it:
  - unconnected connection points;
  - wires ending on nothing;
  - references to missing connection points, devices, cables or cores;
  - duplicate identifiers, duplicate cables, duplicate terminals, more than one main representation;
  - contacts whose device has no coil or main symbol;
  - more contacts of a kind than the component has;
  - a core assigned to more than one wire;
  - short circuits between differently named potentials;
  - page connectors without a partner, unnamed potential symbols, terminals without number, symbols without device;
  - unknown symbols or components;
  - duplicate wire numbers across potentials;
  - conflicting locked numbers on one potential.
- **Reports.** Material list (BOM), wire list, terminal list, cable list and potential list, shown in the UI and exported as CSV.
  - CSV is UTF-8, comma-separated, RFC 4180 quoting, with machine-readable column keys in the header.
  - Cells starting with `=`, `+`, `-`, `@`, tab or CR get a leading apostrophe so spreadsheets do not run them as formulas. `--raw` on the command line disables this.
- **PDF export.** Written by its own writer (PDF 1.4) as a multi-page vector document using the standard Helvetica font (WinAnsi), with one A3 page per drawing page. The built-in reader re-parses the file in the tests: it checks the xref offsets and the page count and extracts the text.
- **DXF export.** One ASCII DXF R12 (AC1009) file per page, with:
  - layers FRAME, TITLEBLOCK, SYMBOLS, WIRES, TEXT, XREF and CABLES;
  - entities LINE, CIRCLE, ARC and TEXT;
  - text encoded as cp1252, with `\U+XXXX` for other characters.

  The tests re-parse the files with the built-in reader and, when available, with ezdxf (see Verification).
- **Project files.** `.oschema` files contain versioned JSON (`"format": "openschema-project", "version": 1`). Saving works like this:
  1. The file is written to a temporary file in the same folder, created exclusively, and synced.
  2. The previous version is copied to `<file>.bak`.
  3. The temporary file is renamed over the target.
  4. On Unix, the folder is synced.

  When opening, the app rejects other formats, newer versions, invalid JSON and files over 256 MiB. Exports never replace an existing file unless confirmed (UI) or `--overwrite` is given (CLI).

## What it does not do

- No conformance with IEC 60617, IEC 81346, EN 61082, NIN or any other standard is claimed or checked. The 24 symbols were drawn for this project *in the style of* IEC 60617; they were not copied from any library.
- The component database is a generic sample catalogue of 17 entries with part numbers `GENERIC-*`. It contains no manufacturer data, and its contact counts and cable cores are invented.
- There is no PLC I/O, no black boxes or macros, no revision management or change tracking, no free graphics or text on pages, and no symbol editor.
- There is no import of DXF, DWG or any other CAD format. Exports have not been opened in AutoCAD or any other CAD program.
- No electrical calculations: no voltage drop, short-circuit current, selectivity or cable sizing.

## Command line

```text
openschema new FILE | sample FILE | generate FILE --pages N --wires-per-page N
openschema info FILE
openschema check FILE [--json] [--strict]       # exit code 1 on errors (or warnings with --strict)
openschema number FILE [--new-only] [--scheme potential|page-column|wire] [--prefix P] [--start N] [--dry-run]
openschema netlist FILE
openschema report FILE bom|wires|terminals|cables|nets [--csv OUT] [--lang en|de] [--overwrite] [--raw]
openschema pdf FILE OUT.pdf [--lang en|de] [--overwrite]
openschema dxf FILE OUTDIR [--lang en|de] [--overwrite]
openschema verify OUT.pdf|OUT.dxf
openschema bench [--pages 200] [--wires-per-page 100] [--out DIR] [--keep]
```

`number` writes the project back using the same atomic save as the app, so a `.bak` is kept. `bench` works in its own temporary folder; with `--out`, it removes only the files it wrote itself.

## Verification

All results below come from runs on 2026-12-10 in a cloud VM shared with other jobs. The environment was:

- Linux 6.18, 4 vCPU (Intel Xeon 2.10 GHz), 15 GB RAM;
- rustc 1.97.0, Node 22.23.5, Playwright 1.63.0 with Chromium;
- WebKitGTK through tauri-driver under Xvfb.

All test data is synthetic: the built-in sample "Motor starter (sample)", the generator, and small projects built in the tests. Tests run in temporary folders that are deleted afterwards (`KEEP=1` keeps the folders of the e2e tests).

| Suite | Command | Result |
|---|---|---|
| Core model tests: library, tags, geometry, potentials, short circuits, cross-references, every check with its location, numbering stability/locks/schemes, generated project | `cargo test -p openschema-core --test model` | 12 passed |
| Core export tests: PDF round trip and escaping, pdftotext, DXF R12 round trip and arcs, ezdxf, CSV guard, reports, atomic save and backup, load rejections, service commands | `cargo test -p openschema-core --test exports` | 11 passed |
| CLI integration | `cargo test -p openschema-cli` | 4 passed |
| Tauri commands with the Tauri mock runtime (not a GUI test) | `cargo test -p openschema-app` | 4 passed |
| Frontend unit tests | `npm test` (vitest) | 19 passed |
| Browser end-to-end (Vite + Chromium, real CLI through the dev bridge) | `node e2e/ui.e2e.mjs` | 15 passed, 0 failed |
| Native GUI (built debug app, WebKitGTK, Xvfb) | `xvfb-run -a -s "-screen 0 1280x800x24" node e2e/native.e2e.mjs` | 6 passed, 0 failed |
| Lint | `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all --check`, `npm run typecheck` | clean |
| Windows type check | `cargo check --target x86_64-pc-windows-msvc -p openschema-core -p openschema-cli --all-targets` | clean |

Two export tests use external tools when they are present and skip with a message otherwise:

- The pdftotext test needs poppler (pdftotext 24.02.0 here).
- The ezdxf test needs Python with ezdxf, found through `OPENSCHEMA_EZDXF_PYTHON` or `python3`. Here ezdxf 1.4.5 was installed into a temporary virtual environment from PyPI. It reads a page with `ezdxf.recover` and reports 0 auditor errors.

In CI, these two tests run only if the runner provides the tools.

The browser test runs these steps against the real CLI:

1. Places a coil and a contact on an empty page and draws a wire between their connection points.
2. Assigns a new device and checks the computed cross-reference.
3. Numbers the wires, then undoes and redoes.
4. Deletes a symbol and checks that a dangling wire is reported.
5. Opens the sample.
6. Deletes the coil, jumps from a check row to the faulty contact and undoes.
7. Reads all five reports.
8. Saves (checking the JSON on disk and the `.bak`).
9. Exports a PDF, then exports it again with the overwrite confirmation.
10. Exports DXF and checks five AC1009 files.
11. Exports CSV.
12. Opens the saved file, including the rejection of a relative path.
13. Switches to German and back.
14. Fails on any console error.

The native test does the same core steps through Tauri IPC in the built app: sample, clear and renumber, save as, save again (.bak), open, PDF and DXF export, and the jump from a check row.

### Measured

Debug build of the CLI (no release build was measured). The command was `openschema bench --pages 200 --wires-per-page 100`, which generates a project with 200 pages, 22,000 symbols, 20,000 wires and 2,200 devices. One run, on the shared VM described above (load average about 8 during the run):

```text
generate           65.9 ms
save              624.4 ms  (8827134 bytes)
load              485.8 ms  (200 pages, 22000 symbols, 20000 wires, 2200 devices)
analyse           344.5 ms  (netlist + cross-references + checks: 9992 nets, 0 errors, 0 warnings, 0 notes)
analysis json     788.2 ms  (3122678 bytes)
number all        253.6 ms  (20000 wires numbered, 20000 changed)
number again      337.8 ms  (0 changed: stable when 0)
render pages       41.1 ms
pdf               590.2 ms  (200 pages, 10775045 bytes)
dxf all pages    1039.8 ms  (15766644 bytes in total, not written except page 1)
reports csv       580.7 ms  (1912952 bytes, all five reports)
pdf re-read       717.7 ms  (200 pages, 87580 text strings)
real 0m6.545s
```

An earlier run of the same benchmark measured 9.5 s for the reports, because the terminal list scanned the whole project once per strip. Building the terminal rows in one pass fixed this; the run above is after that fix.

The editor was not measured with the 200-page project. The app sends the whole project to the core on every analysis, which for this size means about 9 MB of JSON in and 3 MB out. Expect noticeable delays per edit for very large projects.

## Not verified

- PDF and DXF exports have **not been verified in AutoCAD, BricsCAD, LibreCAD or any other CAD program**, nor in Acrobat. They were checked with the built-in readers, pdftotext/pdftoppm (poppler) and ezdxf only.
- No run on Windows or macOS. The core and CLI were type-checked for Windows; the Tauri crate was not. The CI workflow runs the tests and the native test on Windows.
- The symbol shapes and the reference designation handling were not reviewed by an electrical engineer.
- Accessibility was not checked with a screen reader.

## Limitations

- Wires are drawn orthogonally with at most one bend (vertical first, or horizontal first per wire). To get more complex routes, use junctions.
- A wire is a connection between two ends: a connection point or a free point. T-joints need a junction symbol.
- Contact counting needs a component on the device. Without one, a note is shown and the contacts are not counted.
- The title block layout is fixed. Its labels and values are editable.
- The CSV header uses stable column keys (`number,at,from,to,…`); the cells use the report language.
- Text widths in PDF and DXF use approximate Helvetica metrics. Other viewers may substitute fonts, so alignment can differ slightly.

## Security considerations

- The core never runs external programs. The desktop app has three commands:
  - `call` (the stateless core dispatcher);
  - two native file dialogs.
- File paths from the UI must be absolute. Files over 256 MiB are refused before parsing.
- Saving is atomic, with a `.bak` copy. Exports refuse to overwrite unless confirmed.
- The CSV formula-injection guard is on by default.
- Project files are treated as untrusted data:
  - format and version are checked;
  - unknown symbols, components and references become check findings, not crashes;
  - PDF and DXF strings are escaped or encoded.
- The Vite dev bridge (`/__bridge/call`) exists only in the dev server and only when `OPENSCHEMA_BRIDGE` is set. It is not part of the built app. It spawns the CLI `ipc` command and sends arguments on stdin.
- No network access, no telemetry, no custom cryptography.

## Layout

- `crates/openschema-core`: model, library data (`data/symbols.json`, `data/components.json`), analysis (netlist, cross-references, checks), numbering, rendering, reports, CSV, PDF and DXF writers and readers, storage, sample and generator, and the command dispatcher used by the CLI and the app.
- `crates/openschema-cli`: the `openschema` command line, including the hidden `ipc` command used by the browser test bridge.
- `app/`: React UI (`src/`), Tauri shell (`src-tauri/`), browser and native tests (`e2e/`).

## Build and test

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
cargo check --target x86_64-pc-windows-msvc -p openschema-core -p openschema-cli --all-targets
cd app && npm ci && npm run typecheck && npm test && npm run build
node e2e/ui.e2e.mjs                 # needs target/debug/openschema (or OPENSCHEMA_BIN); SHOTS=<dir> saves screenshots
npx tauri build --debug --no-bundle # rebuild after cargo test --workspace, which rebuilds the app without the frontend
xvfb-run -a -s "-screen 0 1280x800x24" node e2e/native.e2e.mjs   # NATIVE_APP=<binary> optional
npm run tauri dev                   # desktop app, Vite port 5230
```

The browser test starts Vite on port 5230 (override with `PORT`). The dev-only bridge runs inside that Vite server, so no separate bridge port is used. The native test drives the app through WebDriver on port 4560 (native driver on 4561).

## Screenshots

`docs/screenshots/`, all showing the synthetic sample project.

Browser screenshots (Chromium, from `SHOTS=<dir> node e2e/ui.e2e.mjs`):

- `openschema-light-1280.png`: control circuit with the coil selected and its contact mirror in the inspector;
- `openschema-de-light-1280.png`: German, power circuit;
- `openschema-dark-{1280,1920,2560,3440,3840}.png`.

Native app screenshot from the native test on Linux (Xvfb): `openschema-native-linux-xvfb.png`.

## Dependencies and licences

| Dependency | Use | Licence |
|---|---|---|
| serde, serde_json | JSON model and IPC | MIT OR Apache-2.0 |
| clap | command line | MIT OR Apache-2.0 |
| anyhow | CLI errors | MIT OR Apache-2.0 |
| tauri, tauri-build, tauri-plugin-dialog | desktop shell, file dialogs | MIT OR Apache-2.0 |
| tempfile (tests) | temporary folders | MIT OR Apache-2.0 |
| React, react-dom | UI | MIT |
| @tauri-apps/api, @tauri-apps/cli | IPC, build | MIT OR Apache-2.0 |
| Vite, @vitejs/plugin-react, Vitest | build and unit tests | MIT |
| TypeScript | type checking | Apache-2.0 |
| Playwright | browser tests | Apache-2.0 |
| OpenUI (`incubator/openui`) | shared UI components and tokens | see its README |
| ezdxf (optional, tests only, not bundled) | independent DXF check | MIT |
| poppler pdftotext (optional, tests only, not bundled) | independent PDF text check | GPL-2.0-or-later (run as a separate program) |

The PDF and DXF writers and readers are custom code; no PDF or DXF library is linked. Helvetica is not embedded: it is one of the PDF standard fonts, so viewers supply it.

## Licence

Apache-2.0, see `LICENSE`.
