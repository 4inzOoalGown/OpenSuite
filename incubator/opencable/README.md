# OpenCable (working name)

A planning tool for cables and cable trays. It covers the cable schedule, routing of cables on a tray network, route lengths, fill ratios with reserve, separation rules, pulling lists, material quantities, a 2D plan, a subset of IFC import and export, and CSV/XLSX/HTML/Markdown exports.

Incubating inside OpenSuite; not released. It has a command line and a desktop app (Tauri 2 + React).

**No compliance check.** OpenCable checks only the limits and rules you enter. It does not check compliance with EN 50174, IEC 60364, NIN/SN 411000 or any other standard. The defaults are starting values chosen for the program, not values taken from a standard:

- maximum fill 40 %
- warning from 30 %
- 1 m reserve per cable end
- two example separation rules

## What it does

- **Project file.** One versioned JSON file per project (`"format": "opencable-project"`, version 1 or 2).
  - A project is saved as version 2 only when it holds drums or installation records. Without them it is saved as version 1, as before. Older OpenCable versions refuse version 2 files instead of losing the new data.
  - Saving goes to a temporary file in the same folder, which is flushed and then renamed over the project file.
  - The previous version is kept as `<file>.bak`.
  - Files from a newer format version, foreign JSON and damaged references (duplicate IDs, segments pointing at missing nodes) are refused with a message. Such files are never overwritten.
  - Files over 512 MiB are refused.
- **Cable schedule.** A virtualized table (28 px rows) with:
  - search, filters by status and route state, and sorting by every column
  - inline editing (double-click or F2; Tab moves to the next editable cell; invalid numbers are marked and not saved)
  - add, duplicate, delete, and set status from the context menu
  - renumbering from a pattern (`{sys}`, `{cat}`, `{from}`, `{to}`, `{type}`, `{n}`, `{n:03}`) with a live preview
  - Tags must be unique. Renumbering changes only planned cables.
- **Cable types and equipment.** Editable tables.
  - The sample cable types are generic values named "Sample …" and marked as sample data. They are not manufacturer data. Editing a value removes the mark.
  - Equipment is the source or destination of a cable, with coordinates. It can be tied to a network node; otherwise the nearest node is used.
- **Tray network.** Nodes and segments (tray, ladder, mesh, trunking, conduit) with:
  - width and height (a conduit has a diameter)
  - an optional per-segment maximum fill
  - allowed cable categories per segment
  - optional compartments, each with its own width and allowed categories
  - Nodes and segments are drawn on the plan, edited in the tables or the inspector, or imported from IFC.
- **Routing.** A* search (Euclidean heuristic) on the node/segment graph for every planned cable, in natural tag order, with these rules:
  - **Allowed categories.** Each segment and compartment can restrict which categories it takes.
  - **Separation.** `Separate compartment` means two categories may share a segment but not a compartment. `Separate segment` means they may not share a segment at all. Planned cables are routed around such conflicts.
  - **Full segments.** With "Avoid full segments" on, a first pass only uses compartments with free capacity. If that finds nothing, a second pass ignores capacity and marks the cable "over capacity".
  - **When no route is found,** a third, unconstrained search only decides the reason shown to the user: either "only blocked by allowed categories or separation rules" or "not connected by the network".
  - **Waypoints.** Each leg between waypoints is routed in turn.
  - **Compartment choice.** The compartment with the most free area is used.
  - **Locked cables.** Pulled and connected cables keep their stored route and are placed first. If the network changes under them, they are reported as "route invalid".
  - **Recalculation.** Every change recalculates all routes. The status bar shows how many cables changed route or length ("Last change: n cables affected"); `opencable route` lists them.
- **Length.** The cable length is made up of:
  - the path in trays
  - the drop at each end (horizontal distance plus height difference between the equipment and its attach node)
  - the reserve per end ×2
  - the cable's extra reserve

  The inspector shows each part.
- **Fill and reserve.**
  - Cable area is `π·d²/4` by default, or `d²` if you choose the square method.
  - Usable area is width × height of the compartment. For a conduit it is the inner circle.
  - Fill = sum of cable areas ÷ usable area. Reserve = the area left up to the maximum.
  - States: empty, OK, above warning, overfilled.
  - Separation conflicts of locked cables are reported per segment and compartment.
- **Plan (2D).** An SVG view with the following:
  - **Navigation.** Pan with drag, zoom with the wheel or `+` / `-`, fit with `F`.
  - **Drawing tools.**
    - `N` adds a node (0.5 m snap).
    - `S` adds a segment between two nodes, using the dimensions of the selected or last segment.
    - In select mode, nodes can be dragged.
  - **What is drawn.**
    - Segments are coloured by fill state; line width follows the tray width.
    - Conduits are dashed and vertical segments are dotted.
    - Separation conflicts are marked with a red circle.
    - The selected cable's route is drawn as a dashed line from source to destination.
  - **Overlays.** A legend and the scale are shown.
- **Inspector.** Shows the details of the selection:
  - **Cable:** fields, waypoints, length breakdown, and the segments and compartments on its route
  - **Segment:** fields, allowed categories, a fill bar per compartment against the maximum, reserve, a compartment editor, and the cables in the segment
  - **Node and equipment:** their fields and connections
  - **Nothing selected:** project totals
- **Pulling list.** Routed cables sorted by drum and route, with length, route, minimum bend radius (bend factor × outer diameter, shown as unavailable when the type has no bend factor) and weight.
- **Materials.** All quantities come from the routed network:
  - tray length by kind and size, with pieces and supports as estimates from your piece length and support spacing
  - fittings, labelled as an estimate: bends, tees and crosses counted from the angles and branches at nodes
  - cable length and weight per type
  - drum totals
- **Drums and cutting list.**
  - You enter drums with cable type, length and number. OpenCable has no drum sizes of its own.
  - "Assign cables" puts every planned, routed cable on a drum of its type. The length is the cable length described above.
  - Method: best fit decreasing. The longest cable comes first and goes onto the drum with the smallest rest that is long enough. The result is not claimed to be optimal; another split may need fewer drums.
  - A drum never gets more than it holds. A drum typed or chosen by hand is fixed and stays, also when it is too short; this is then shown.
  - Pulled and connected cables are not moved. If a measured length is entered, it counts instead of the planned one.
  - Shown are the rest of each drum, the cuts, cables without a drum, and what is still to order per type. The number of drums to order is based on the longest drum you entered for that type.
- **Installation progress.**
  - Four steps per cable: pulled, connected at A (from), connected at B (to), tested. Each can have a date and a name that you type.
  - The status follows the steps, and changing the status sets the steps. There is no second status.
  - A later step also marks the cable as pulled. Going back to planned asks first when records would be lost.
  - The measured length is compared with the planned length.
  - Progress in total, by system and by category; filters for open work; one step can be marked for all cables in the filtered list.
- **Labels.**
  - Two labels per cable, one for each end, with tag, from, to and type. The own end is bold. A QR code with the tag is optional.
  - Sheet size, columns, rows, margins, gaps and start position can be set. The preview shows the first sheet.
  - Order by cable, or as a walking order: from place to place, always to the nearest next one in a straight line. This is not a route along corridors.
  - Text that does not fit is shortened, and the number of such labels is shown after the export.
  - CSV for label printers, with an option to write tags unchanged.
- **Issues.** No route, invalid route, not allowed, over capacity, overfill, and separation conflicts. Each issue links to the plan.
- **Exports.**
  - **CSV** (cables, pulling list, segments, materials, issues, cutting list, progress, labels):
    - UTF-8 with BOM and CRLF line ends
    - delimiter `,` `;` or tab
    - cells starting with `= + - @` get a leading `'` so that spreadsheets do not run them as formulas
  - **XLSX** (one sheet per list):
    - written by OpenCable's own writer on the `zip` crate, with a bold frozen header, autofilter and column widths
    - the tests read it back with OpenCable's own reader
  - **PDF** (cutting list, labels): written by OpenCable's own writer with the standard font Helvetica. Characters outside Western European text are printed as `?`, and the number is shown.
  - **HTML and Markdown reports.** Both include the note that no compliance check was made.
  - **Language.** Headers can be written in English or German.
- **IFC import** (a subset of IFC2x3/IFC4 STEP, own parser):
  - **What is read:**
    - `IfcCableCarrierSegment` geometry, from an `Axis` polyline or an `IfcExtrudedAreaSolid` with a rectangle or circle profile
    - `IfcCableCarrierFitting` and `IfcDistributionElement` (and subtypes such as boards and outlets) as equipment
    - placements by following `IfcLocalPlacement` chains (axis/ref direction, location)
    - SI and conversion-based length units
    - width and height from property sets
    - the kind from `PredefinedType` or `IfcRelDefinesByType`
    - space and storey names from `IfcRelContainedInSpatialStructure`
  - **Preview first.** You see the schema, unit, counts and skipped elements (with reasons) before anything changes.
  - **Applying the import:**
    - Segment ends within the merge tolerance become one node.
    - A segment that starts in the middle of another splits it (T-junction).
    - On re-import, segments with a known GUID are replaced and equipment is matched by GUID.
    - The whole import is one undo step.
- **IFC4 export** (experimental):
  - one `IfcCableCarrierSegment` per segment and one `IfcCableSegment` per routed cable, along its route as an `Axis` polyline
  - all contained in one storey
  - deterministic GUIDs
  - the header states "not verified with BIM authoring tools"
- **UI.**
  - **Layout.** Toolbar, left navigation, main view, resizable inspector and status bar.
  - **Languages.** English (en-GB formats) and German (de-CH formats: `1’234.50`, `03.12.2026`). Every string is translated, including error messages.
  - **Themes.** Light, dark or system.
  - **Undo and redo.** 50 steps; Ctrl+Z / Ctrl+Y.
  - **Keyboard shortcuts.** F1 lists them all.
  - **Unsaved changes.** New and Open require an explicit "discard unsaved changes" tick.

## What it does not do

- **Standards.** No compliance check against any standard, regulation or manufacturer instruction. No calculation of voltage drop, current-carrying capacity, short-circuit or derating.
- **Manufacturer data.** None. There is no product catalogue and no download of catalogues.
- **Drums.** No optimal split, no drum weights, no stock over several projects, no ordering.
- **Progress.** Dates and names are plain text entries, not signatures. There are no test values and no test reports.
- **Labels.** No direct printing to label printers and no list of label products.
- **Routing.** No 3D clash detection. Routing uses only the network you define: cables do not leave trays, and drops are straight lines.
- **Fittings.** The fitting count is a rough estimate from the network geometry, not a fitting list.
- **IFC.** The parser covers only the entities listed above:
  - no IFC-XML, ifcZIP or IFC4.3-specific entities
  - no Boolean or mapped geometry
  - no property set export beyond names
  - the IFC export has not been opened in any BIM authoring tool
- **Collaboration.** No multi-user editing, no network access, no cloud.

## Command line

```
opencable new <file> [--name …] [--sample] [--force]
opencable info <file> [--json]
opencable route <file> [--write]          # lists cables whose route or length changed
opencable check <file>                     # exit code 2 if there are errors
opencable export <file> --kind csv_cables|csv_pulling|csv_segments|csv_materials|csv_issues|xlsx|html|md|ifc
                 |pdf_cutting|csv_cutting|xlsx_cutting|csv_progress|pdf_labels|csv_labels
                 --out <path> [--lang en|de] [--delimiter , | ; | tab] [--sheet '{"cols":2,"rows":8}']
opencable import-ifc <file> <ifc> [--tolerance 0.05] [--commit]
opencable generate <file> [--cables N] [--segments N] [--seed N]
opencable bench --dir <folder> [--cables 20000] [--segments 5000] [--keep]
```

`--data <folder>` (or `OPENCABLE_DATA`) sets the folder for the list of recent projects. Two hidden commands exist for the test bridge: `ipc <cmd> <json>` and `serve` (JSON lines on stdin/stdout).

## Data and security

- **Where files live.** Projects are saved where you choose. App data (only `recent.json`) goes to the app data folder (`~/.local/share/org.openecosystem.opencable` on Linux, `%LOCALAPPDATA%\org.openecosystem.opencable` on Windows), or to `OPENCABLE_DATA`.
- **No network.** OpenCable makes no network connections and downloads nothing. It starts no external programs (the native file dialogs come from `tauri-plugin-dialog`). There is no custom cryptography.
- **Size limits.** IFC files over 256 MiB and project files over 512 MiB are refused.
- **Malformed input.** Text fields are length-limited and refuse control characters. The IFC parser reports syntax errors with a byte offset and does not recurse without limit on malformed input.
- **CSV formulas.** CSV exports neutralise formula-like cells.
- **Overwriting the project.** An export that would overwrite the open project file is refused.
- **Desktop window.** The Tauri app uses the same CSP as the other OpenSuite apps. It creates its window in code (`"create": false`) so that it can set the size and position.

## Verification

The tests were last run on 2026-12-22, the native test and the cross-check on 2026-12-10, in a cloud VM with:

- Linux 6.18, 4 vCPU (Intel Xeon @ 2.10 GHz), 15 GiB RAM
- rustc 1.97.0, Node 22.23.5
- Playwright 1.63.0 with Chromium
- WebKitGTK through tauri-driver under Xvfb

All test data is synthetic: the sample floor, the generated grid projects, and a hand-written IFC fixture in `crates/opencable-core/tests/fixtures` (see its README.txt). Tests run in temporary folders that are deleted afterwards (`KEEP=1` keeps the e2e folders).

| Suite | Command | Result |
|---|---|---|
| Core unit tests | `cargo test -p opencable-core --lib` | 12 passed |
| Planning (routing, lengths, waypoints, fill, capacity detour, separation, locked cables, numbering, materials) | `cargo test -p opencable-core --test planning` | 12 passed |
| Exchange (IFC fixture read and import, IFC export round trip, XLSX/CSV/HTML/MD, broken IFC) | `cargo test -p opencable-core --test exchange` | 5 passed |
| Service (commands, undo/redo, save/backup, dirty guard, recent list) | `cargo test -p opencable-core --test service` | 5 passed |
| Site (drums against a plain best fit decreasing, steps and status, labels with QR codes read back by a decoder, files of the previous version) | `cargo test -p opencable-core --test site` | 10 passed |
| CLI integration | `cargo test -p opencable-cli` | 5 passed |
| Tauri commands with the Tauri mock runtime (**not a GUI test**) | `cargo test -p opencable-app --test commands` | 2 passed |
| Frontend unit tests | `npm test` (vitest) | 19 passed |
| Browser end-to-end (Vite + Chromium, real CLI through the dev bridge) | `node e2e/ui.e2e.mjs` | 22 passed, 0 failed |
| Native GUI (debug app, WebKitGTK, Xvfb) | `xvfb-run -a -s "-screen 0 1280x800x24" node e2e/native.e2e.mjs` | 6 passed, 0 failed |
| Lint | `cargo clippy --locked --workspace --all-targets -- -D warnings`, `cargo fmt --all --check`, `npm run typecheck` | clean |
| Cross-check | `cargo clippy --locked --target x86_64-pc-windows-msvc -p opencable-core -p opencable-cli --all-targets -- -D warnings` | clean |

**Browser end-to-end test.** It drives the UI only and checks the resulting state:

- creates the sample project and checks the routed counts
- search, sort and filters
- inline edit with undo and redo
- the route and length breakdown on the plan
- fill bars in the segment inspector
- rejection of an invalid number
- a lowered maximum fill producing overfill issues
- two locked cables plus a stricter rule producing a conflict marker on the plan
- adding a node and a segment with the plan tools
- save as, then save again with a `.bak`
- CSV and XLSX files written
- German UI with `1’557.0` and a `dd.mm.yyyy` date
- IFC import of the fixture (4 segments after the T-junction split) and undo
- the unsaved-changes guard when opening a file
- drums: enter, assign, fix by hand, leftover, order; cutting list as PDF, XLSX and CSV
- installation steps with date and name, measured length, filters, saving and opening again
- label sheet, start position, walking order, PDF and CSV
- the new pages at 960 px in German without overflow

**Native test.** It runs the same main flows through the real Tauri IPC:

- sample project
- route on the plan
- save with backup
- XLSX export
- IFC import

### Measured

`opencable bench --cables 20000 --segments 5000 --dir <tmp>` on a **debug build** of the CLI (no release build was made; release numbers are not verified).

The synthetic project has:

- a 51 × 51 node grid with 5,000 tray segments, each with 3 compartments
- 5,000 pieces of equipment
- 20,000 cables of 8 sample types

Only the compartment separation rule is active. The network is deliberately overloaded.

Result of one run (wall time 58 s, peak RSS 1.5 GB):

| Step | ms |
|---|---|
| generate project | 34.8 |
| route all cables, first time | 8,812.5 |
| route all again (no change) | 9,493.0 |
| fill recalculation from stored routes (all cables locked) | 1,752.8 |
| remove one segment and reroute (1,266 cables affected) | 7,859.0 |
| build all tables | 2,834.9 |
| CSV cables (2.1 MB) | 137.5 |
| XLSX write (6.4 MB, 56,342 rows) / read back | 6,991.7 / 2,815.9 |
| IFC export (60.8 MB) / read back | 4,090.7 / 6,396.6 |
| project save (83.4 MB) / load | 2,985.2 / 2,936.5 |

New commands on a **release build**, 2026-12-22, synthetic projects with 3,000 and 8,000 cables (ms):

| Step | 3,000 | 8,000 |
|---|---|---|
| assign drums | 5 | 26 |
| drum plan | 20 | 65 |
| progress | 32 | 86 |
| mark 1,000 cables as pulled | 47 | 271 |
| cutting list PDF | 48 | 109 |
| labels PDF with QR codes (6,000 / 16,000 labels) | 550 | 1,603 |

Outcome of the bench run: 19,846 routed, 154 without route, 7,503 routed over capacity, 3,816 segments overfilled. Checks in the run:

- a reroute without changes gives identical routes
- the IFC read-back finds 5,000 carrier segments and 19,846 cable segments

In the app, every edit triggers a full routing run, so with this size each edit takes several seconds in a debug build. Routing on the sample floor (48 cables) takes about 0.3–1 ms (status bar).

## Not verified

- **Other platforms.**
  - Not run on Windows or macOS. The core and CLI are clippy-checked for Windows only.
  - The CI workflow runs the tests, the installer smoke test and the native test on Windows; that has not run yet for this app.
- **Release build.** Only the new commands above were measured in a release build.
- **Labels.** Not printed on real label sheets and not scanned from paper.
- **IFC import with real files.** It was tested only with the hand-written fixture, not with files from Revit, ArchiCAD, Plancal nova, DDS-CAD or other tools.
- **IFC export.** It has not been opened in any viewer or authoring tool.
- **XLSX.** It was checked by OpenCable's own reader and by its zip structure, not by opening it in Excel or LibreOffice.
- **Accessibility.** Not checked with a screen reader.

## Limitations

- **Routing.** It is per cable in tag order (greedy), not a global optimisation. With capacity routing, the order affects which cables detour.
- **Recalculation.** Every change reroutes every planned cable. Large projects therefore get slow (see the measurements).
- **Fill.** It uses cable cross-section areas only. It does not model cable arrangement, layer limits or the weight load of trays.
- **Drops.** Drops are straight (horizontal distance plus height difference) and do not follow walls.
- **Estimates.** Fitting counts and support counts are estimates.
- **Plan scaling.** Equipment labels appear only above about 18 px/m to avoid overlap. Large networks are drawn as SVG without level-of-detail, which gets slow above a few thousand segments.

## Layout

- `crates/opencable-core`: model and validation, drums, installation steps, labels, the PDF writer, routing and fill analysis, numbering, reports, the XLSX writer and reader, the IFC reader and writer, the sample data, the JSON store and the service dispatcher (`service::Host::dispatch`) shared by the CLI and the app.
- `crates/opencable-cli`: the `opencable` command line.
- `app/`: React UI (`src/`), Tauri shell (`src-tauri/`), and browser and native tests (`e2e/`). `e2e/bridge.mjs` is the dev-only bridge.

## Build and test

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
cd app && npm ci && npm run typecheck && npm test && npm run build
node e2e/ui.e2e.mjs                       # needs target/debug/opencable (or OPENCABLE_BIN); SHOTS=<dir> saves screenshots
npx tauri build --debug --no-bundle
xvfb-run -a -s "-screen 0 1280x800x24" node e2e/native.e2e.mjs   # NATIVE_APP=<binary> optional
npm run tauri dev                          # desktop app, Vite port 5231
```

- **Browser test.** It starts Vite on port 5261 with a dev-only bridge (`/__bridge/call`). The bridge is active only when `OPENCABLE_BRIDGE_DATA` is set. It keeps one `opencable serve` process, so the session survives between requests.
- **Native test.** It drives the app through WebDriver on port 4562.
- **Build order.** `cargo test --workspace` rebuilds the shared debug app binary without the embedded frontend, so run `npx tauri build --debug --no-bundle` before the native test.

## Screenshots

`docs/screenshots/`, all with the synthetic sample data.

**Browser screenshots** (Chromium, from `SHOTS=<dir> node e2e/ui.e2e.mjs`):

- `opencable-plan-light-1280.png`: plan with the route of WD-005
- `opencable-cables-light-1280.png`: cable schedule
- `opencable-network-light-1280.png`: segments and fill inspector
- `opencable-materials-light-1280.png`
- `opencable-conflict-light-1280.png`: separation conflict marker
- `opencable-de-light-1280.png`: German, Swiss formats
- `opencable-de-dark-960-drums.png`, `opencable-de-dark-960-progress.png`, `opencable-de-dark-960-labels.png`: German, dark, 960 px
- `opencable-dark-{1280,1920,2560,3440,3840}.png`

**Native app screenshots** (from the native test on Linux): `opencable-native-linux-webdriver.png` and `opencable-native-linux-xvfb.png`.

## Dependencies

| Component | Licence |
|---|---|
| serde, serde_json, anyhow, clap, tempfile (tests) | MIT or Apache-2.0 |
| zip 9 (deflate only), with flate2, miniz_oxide, crc32fast, zopfli | MIT / Apache-2.0 / Zlib (zopfli: Apache-2.0) |
| flate2 (PDF compression) | MIT or Apache-2.0 |
| qrcode (QR codes) | MIT or Apache-2.0 |
| rqrr (tests only, reads the QR codes), with g2p, g2gen, g2poly, lru | MIT or Apache-2.0; rqrr also ISC, lru MIT |
| tauri 2, tauri-plugin-dialog, @tauri-apps/api, @tauri-apps/cli | MIT or Apache-2.0 |
| React, React DOM, Vite, @vitejs/plugin-react, Vitest | MIT |
| TypeScript, Playwright | Apache-2.0 |
| OpenUI (`incubator/openui`) | Apache-2.0 (OpenSuite) |

## Licence

Apache-2.0, see `LICENSE`.
