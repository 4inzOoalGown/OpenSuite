# OpenBIM (working name)

A desktop BIM coordination tool. It loads several IFC2x3 and IFC4 models into one federated 3D view and lets you inspect properties, storeys and coordinate systems. You can align models to each other, run clash tests, compare revisions by GlobalId, manage issues as BCF 2.1 / 3.0, and write coordination reports as HTML, Markdown and JSON. It supports architectural, structural, electrical, HVAC and plumbing models.

Incubating inside OpenSuite and not released. It ships as a command line tool and a desktop app (Tauri 2 + React + three.js). The STEP parser, IFC interpretation, meshing and clash detection are written in Rust in `crates/openbim-core`. No IFC library is used.

Name note: "openBIM" is a buildingSMART term/mark (registry nameCheck), so the product name may have to change before any release.

## What it does

- **IFC reading.** Includes its own STEP (ISO 10303-21) tokenizer and parser with line numbers in its error messages. CRLF and LF files give the same result. It reads:
  - schema and header (authoring software, time stamp);
  - SI and conversion-based length units (for example millimetre files);
  - local placements;
  - the spatial tree: project › site › building › storey › space, with elements contained in or aggregated into it;
  - property sets and quantity sets, including type properties;
  - materials (layer, profile and constituent sets, lists);
  - openings and fillings;
  - `IfcMapConversion` / `IfcProjectedCRS` (IFC4) and the site reference latitude/longitude.
- **Own meshing**, element by element, with a report of what was not meshed exactly. It handles:
  - **Extrusions** (`IfcExtrudedAreaSolid`). Profiles: rectangle, rounded and hollow rectangle, circle and hollow circle, I, L, T, U, arbitrary closed with and without voids, derived profiles. Profile curves: polylines, indexed polycurves with arcs, composite curves.
  - **B-rep and surfaces:** `IfcFacetedBrep` (with voids), face- and shell-based surface models.
  - **Face sets:** `IfcPolygonalFaceSet` (with face voids), `IfcTriangulatedFaceSet`.
  - **Other items:** `IfcMappedItem` (type geometry), `IfcSweptDiskSolid`, and the first operand of `IfcBooleanResult` / `IfcBooleanClippingResult`.
  - **Fallbacks:**
    - An element with no supported body item but a bounding box (from `IfcBoundingBox` or the meshable part) is shown as a box.
    - Each element records its geometry kind (exact / box fallback / partly / none), the unsupported IFC types, and notes. Note codes include `box_representation_used`, `partial_body_replaced_by_box`, `boolean_difference_ignored`, `openings_not_subtracted`, `arc_tessellated`, `face_triangulation_fallback` and `no_body_representation`.
    - The model inspector, the element inspector and the report show these per model and per element.
- **Federation:**
  - Any number of models in one project (`project.json`).
  - The discipline is guessed from the element categories and can be changed (Architecture, Structure, HVAC, Electrical, Plumbing, Other).
  - Per-model visibility and a per-model transform: translation dx/dy/dz and rotation about Z.
  - **The transform is used only in the view, clash detection and viewpoints. It is never written into the IFC file.** "Export transformed copy" writes a new file with the transform applied to the root placements. The source file is refused as target.
- **Coordinate system inspection and alignment:**
  - Shows each model's map conversion (eastings, northings, height, rotation, scale), CRS name, length unit and site reference.
  - "Align" computes the transform that brings a model onto a reference model through both map conversions.
  - A model far from the origin is drawn relative to a shared origin offset, so the floating-point precision of the view stays usable.
- **3D viewer (three.js):**
  - One merged buffer per model (two draw calls for 50’460 elements in the benchmark).
  - Section planes along X/Y/Z that can be moved and flipped.
  - Isolate / hide / show all; ghosting of the context around a clash.
  - Colour by category, discipline or model.
  - Picking with its own ray test (bounding box, then triangles), which skips hidden, clipped and ghosted elements.
  - Fit to selection / to all; point-to-point measurement with labels.
  - Camera, section and colour state can be stored as a BCF viewpoint with a PNG snapshot.
- **Tree and inspector:**
  - Models › spatial structure › category groups › elements, as a virtualised keyboard tree with search (name, GlobalId, type, category) and context menus.
  - The inspector shows identity, location in the spatial tree, type, materials, property and quantity sets, geometry status, and openings/fills.
  - Unavailable values are shown with the reason (for example "not available: no IfcMapConversion in the file").
- **Clash detection (core, Rust):**
  - Set A against set B, by model and IFC category.
  - Sweep-and-prune broad phase on world AABBs, then a triangle–triangle narrow phase with a coplanar case and penetration depth estimated from the overlap region.
  - Tolerance: hard clashes with a smaller depth are ignored. Clearance: elements closer than this are reported as clearance clashes.
  - Clashes inside the box of an opening of the host, and host/fill pairs (wall–door), are suppressed and counted.
  - Results are grouped (category pair, storey or status) and given stable IDs.
  - Statuses: new / active / reviewed / approved / resolved. They are kept across re-runs.
  - A clash can be zoomed to, isolated or turned into an issue with a viewpoint.
- **Quantities:**
  - A table of number, length, area and volume, grouped by up to three of: storey, category, type, material, discipline, model or any property. It covers the visible models or one model.
  - Values from the quantity sets in the file come first (any set name; recognised quantity names in English, German, French, Italian, Spanish, Dutch and a few others; units of the file are respected).
  - Where the file has no value, it is calculated from the mesh, only if the element was meshed exactly and the mesh is closed. Length: linear elements and box-shaped walls. Area: one side of box-shaped walls, base area of slabs, roofs, plates and coverings, whole surface of linear elements. Volume: every closed body.
  - "From the file" and "calculated" are always separate columns with the number of elements behind each sum. The inspector shows the quantity name or method used, the reasons for missing values, and where openings are not deducted.
  - A click on a row selects its elements. Export as CSV or XLSX (with a sheet of all elements). Existing files are never replaced.
- **Rooms:**
  - A list of all `IfcSpace` with storey, number, name, usage, area, height, volume and the number of assigned elements, with search, storey filter and sums.
  - Values from the file come first; net floor area before gross. Wall and ceiling areas are never used as the floor area. Without a value they are calculated, marked with `*`: the volume from a closed, exactly meshed body, area and height only for rooms with vertical walls, a level floor and a level ceiling.
  - A click shows the room in the view. Export as CSV or XLSX (with a sheet of sums for each storey).
- **Compare versions by GlobalId:**
  - Added, removed and changed elements. Changes are separated into geometry (including openings), position, storey and properties, with old and new values.
  - The order of the file and the STEP numbers do not matter. Tolerances for lengths (default 1 mm) and for numbers (default 0.01 %) can be set.
  - Filter, search, colours in the view with a legend, CSV export, and an issue (BCF topic) from a change with viewpoint and old/new values.
- **Issues and BCF:**
  - Issue list with title, type, status, priority, labels, assignee, due date, stage, description, comments, and viewpoints with snapshot.
  - BCF 2.1 and 3.0 export.
  - BCF 2.1 and 3.0 import, which merges by topic GUID (new / updated). Import warnings are listed.
- **Coordination report.** HTML, Markdown and JSON in English or German: models (schema, discipline, geometry coverage, unsupported types, CRS, transform), clash tests (summary, groups, up to 500 rows each), issues, optional revision comparison, and notes on the limits of the geometry.
- **UI:**
  - Compact desktop layout: toolbar, tree, viewport, bottom tabs (clashes, issues, quantities, rooms, compare versions, measurements, sections), inspector and status bar, with resizable panes.
  - English and German with de-CH formats (`03.12.2026`, `1’234.50`); light, dark and system theme.
  - Shortcuts:

    | Key | Action |
    |---|---|
    | F | Fit |
    | I | Isolate |
    | H | Hide |
    | Shift+H | Show all |
    | M | Measure |
    | Esc | Cancel / clear |
    | Ctrl+O | Add model |
    | Ctrl+F or / | Search |
    | F5 | Reload |

  - If WebGL cannot start, the 3D view shows the reason and everything else keeps working.

## What it does not do

- **No geometry kernel:**
  - Openings are not cut out of walls or slabs.
  - Boolean differences are ignored (the first operand is shown).
  - Revolved solids, advanced B-rep / NURBS, swept area solids along curves, CSG primitives and fillets are not meshed. They appear as a box (if a bounding box is known) or not at all, and are listed as unsupported.
- **Not shown in the view:** opening elements. Spaces (`IfcSpace`) are only shown when a room is chosen in the room list.
- **No section caps.** Cut solids are open.
- **No model editing.** The only file written next to user files is the explicitly requested transformed copy or export.
- **No servers or cloud:** no IFC server, no BCF API (OpenCDE), no network access, no cloud.
- **No 4D/5D:** no scheduling and no costs.
- **Quantities, limits:**
  - Calculated values do not deduct openings and are marked. Curved, clipped, overlapping or open bodies get no calculated value.
  - Assemblies are counted as well as their parts (the number is shown). Two visible versions of a model are counted twice, with a warning.
  - Weights and counts from quantity sets are only shown in the element inspector.
- **Comparison, limits:** an element whose GlobalId was changed by the authoring software appears as removed and added. The shape of elements that are not meshed exactly is only partly compared; their number is shown.

## BCF deviations from the specifications

- Viewpoints store and read only `PerspectiveCamera`. `OrthogonalCamera`, `Lines` and `Bitmaps` are skipped on import, with a warning for each.
- Viewpoint coordinates are in OpenBIM's federation world coordinates: metres, with the per-model transforms applied and without the origin offset. Other tools that place the same models differently will see the camera somewhere else.
- Components are referenced by `IfcGuid` only (no `OriginatingSystem` / `AuthoringToolId`). Element GUIDs are the IFC GlobalIds.
- `DefaultVisibility` / `Exceptions` and `Coloring` are written. When a viewpoint is applied, OpenBIM ghosts everything outside the selection. That is OpenBIM behaviour; the BCF specification does not require it.
- BCF 3.0 `extensions.xml` is written from the values in use (topic types, statuses, priorities, labels, users). On import it is not read and values are taken as they are.
- Header `File` entries (IFC file names) are written and read. `DocumentReferences`, `RelatedTopics` and `BimSnippet` are neither written nor read.
- A file without `bcf.version` is read as 2.1. Unknown versions are read with the 2.1/3.0 rules, with a warning.
- No schema validation of imported XML. Unknown elements are ignored.

## Data

- **Data folder:**
  - `OPENBIM_DATA`, or the platform app-data folder (`project.json`, `issues.json`, `snapshots/`).
  - The project stores file paths, transforms, disciplines and clash tests (with the last results).
  - IFC files are only read.
- **Command line:** `openbim --help` lists the commands: `inspect`, `models`, `add`, `remove`, `align`, `clash`, `compare`, `bcf-export`, `bcf-import`, `report`, `export-copy`, `generate`, `bench`. The hidden `ipc <command> <json>` command is used by the browser test bridge. With `-` as the JSON argument it reads the arguments from stdin, so large viewpoint snapshots do not hit command-line length limits.

## Security

- Tauri capabilities: `core:default` only. Three app commands exist: `call` (the core dispatcher), `pick_file` and `pick_folder` (native dialogs).
- The CSP allows only `'self'`, inline styles and `data:` images.
- No network access, no shell execution, no downloaded code. Files are opened only at paths the user chose.
- The Vite bridge (`/__bridge/<cmd>`) exists only in the dev server and only when `OPENBIM_BRIDGE_DATA` is set (tests). It is not part of the built app.
- The IFC parser works on untrusted input. Errors are returned with line numbers and never panic in the tested cases. Lists may be nested at most 64 levels deep, so a crafted file cannot exhaust the stack; placement and geometry chains are depth-limited too. No fuzzing has been done (not verified).
- Snapshots are stored as PNG files in the data folder. BCF import writes only into the data folder.

## Verification

Commands run on 22.12.2026 in this environment:

- Linux container, kernel 6.18, 4 vCPU Intel Xeon @ 2.10 GHz, 15 GB RAM;
- rustc 1.97.0, Node 22.23.5, Playwright 1.63.0;
- WebKitGTK through tauri-driver and Xvfb.

| Suite | Command | Result |
|---|---|---|
| Rust unit (core) | `cargo test --workspace` | 29 passed |
| Rust integration (core fixtures, quantities, rooms and comparison) | same | 20 passed |
| Rust CLI integration | same | 3 passed |
| Tauri mock runtime (not GUI tests) | same, `app/src-tauri/tests/commands.rs` | 2 passed |
| vitest | `npm test` | 20 passed |
| Browser end-to-end (Chromium, Vite bridge) | `node e2e/ui.e2e.mjs` | 28 passed, 0 failed |
| Native GUI (Tauri app, WebKitGTK, tauri-driver, Xvfb) | `xvfb-run -a -s "-screen 0 1280x800x24" node e2e/native.e2e.mjs` | 8 passed, 0 failed |
| Native window sizes (shared tool) | `node ecosystem/tools/native-sizes.mjs <dir> openbim` | 5 of 5 sizes ok, 1280×720 to 3840×2160 (10.12.2026, not repeated since) |

Also run:

- `cargo clippy --workspace --all-targets -- -D warnings`: clean with clippy 1.97 and 1.100 (CI).
- `cargo fmt --all --check`.
- `npx tsc --noEmit`.
- On 10.12.2026, not repeated since: `cargo check --target x86_64-pc-windows-msvc -p openbim-core -p openbim-cli`.

The native test uses the same "typing workaround" as the other OpenSuite apps. It sets input values with the native value setter and an `input`/`change` event (`setValue` in `e2e/native.e2e.mjs`) instead of WebDriver key events, because WebDriver typing is unreliable across WebKitGTK and WebView2. It waits for real state (rows in the DOM, `project.json`, `issues.json`, exported files on disk). Windows: not run here. The test uses only temp folders and path-neutral code. CI runs it on windows-latest (not verified at the time of writing).

### Measured

Benchmark on a synthetic 50k-element model:

- Command: `openbim bench` (defaults: 10 storeys, 29 × 29 grid).
- Model: two IFC4 files (structure + MEP), generated into a temp folder and deleted after the run.
- **Debug build** (`cargo build`, unoptimised). Release builds were not allowed in this environment, so these are not release numbers.

```json
{
  "build": "debug",
  "elements": 50460,
  "entities": 353408,
  "file_bytes": 20219996,
  "triangles": 2119320,
  "generate_ms": 324.5,
  "parse_ms": 1130.1,
  "model_and_mesh_ms": 3063.5,
  "clash_ms": 3339.1,
  "clash_broad_ms": 2403.6,
  "clash_narrow_ms": 933.7,
  "clash_candidates": 3080,
  "clash_triangle_tests": 591360,
  "clashes": 3080,
  "clashes_expected_by_construction": 3080
}
```

`/usr/bin/time`: 8.30 s wall, 390’700 KB max RSS.

Quantities and comparison (22.12.2026, debug build, structure model with 33’640 elements):

| Step | Time |
|---|---|
| quantities of all elements, once per loaded model | 0.9 s |
| grouping by storey and category | 0.1 s |
| comparison with a second version (all lines shuffled, all STEP numbers changed, 200 beams removed, 1’000 columns renamed) | 1.4 s |

The comparison found exactly 200 removed and 1’000 changed elements. In the browser test bridge, which reads both files again for each call, the quantities of both versions (67’080 elements) took 11 s and the comparison 5.4 s.

Rendering was measured with `node e2e/perf.mjs`:

- **Renderer:** headless Chromium (Playwright 1.63.0) with the **software renderer** SwiftShader (`ANGLE (Google, Vulkan 1.3.0 (SwiftShader Device (Subzero)), SwiftShader driver)`). No GPU.
- **Scene:** the same 50’460 elements / 2’119’320 triangles, loaded through the dev bridge with the debug CLI.
- **Canvas:** 1178 × 694, inside a 1920 × 1080 viewport.
- **Method:** time of `renderer.render` plus a 1-pixel `readPixels` to force completion, taken with `performance.now` over 30 orbit frames.
- **Draw calls:** 2.

| Measurement | Value |
|---|---|
| frame median | 435.3 ms |
| frame min | 355.2 ms |
| frame max | 900.4 ms |
| structure model (13.4 MB): add → parse → mesh → JSON transfer → upload | 10’326 ms |
| MEP model (6.8 MB): add → parse → mesh → JSON transfer → upload | 15’297 ms |

These load times include the debug CLI, which is started once per bridge call and parses the file per call. They say nothing about a GPU or the desktop app; GPU frame times are not measured (not verified).

### Not verified

- Real authoring-tool files (Revit, ArchiCAD, Tekla, Allplan, Vectorworks, MagiCAD and others). **All tests use synthetic fixtures** written for this project (`crates/openbim-core/tests/fixtures`, generator `make.mjs`, and `openbim generate`). Geometry and property coverage of real files is unknown.
- BCF exchange with other BCF tools. Only round trips through OpenBIM itself are tested.
- Release-build performance, GPU rendering, large real models.
- Windows and macOS native runs (only the Windows cross-check `cargo check` was run here), HiDPI scaling.
- Quantities, rooms and comparison with files of real authoring tools.

## Layout

- `crates/openbim-core`:
  - `step.rs`: STEP parser;
  - `ifc.rs`: IFC model, placements, spatial tree, properties, CRS, geometry items;
  - `geom.rs`: meshing and triangulation;
  - `quantities.rs`: quantities, grouping and tables;
  - `rooms.rs`: room list;
  - `sheet.rs`: CSV and XLSX writer;
  - `clash.rs`, `compare.rs`, `bcf.rs`, `report.rs`, `export.rs`;
  - `project.rs` / `service.rs`: project data and the command dispatcher shared by the CLI and the app;
  - `synth.rs`: synthetic model generator.
- `crates/openbim-cli`: `openbim` command line.
- `app/`:
  - React UI (`src/`: `viewer.ts` is the three.js viewer);
  - Tauri shell (`src-tauri/`);
  - browser, native and performance scripts (`e2e/`).

## Build and test

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
cargo run -p openbim-cli -- --help
cd app && npm ci && npm run typecheck && npm test && npm run build
node e2e/ui.e2e.mjs                 # needs target/debug/openbim (or OPENBIM_BIN); SHOTS=<dir> saves screenshots
npx tauri build --debug --no-bundle
xvfb-run -a -s "-screen 0 1280x800x24" node e2e/native.e2e.mjs   # NATIVE_APP=<binary> optional, SHOTS=<dir>
node e2e/perf.mjs                   # PERF_SIZE=10x29x29, PERF_FRAMES=30
npm run tauri dev                   # desktop app
```

Ports:

- Vite dev server and browser tests: 5229. The browser test runs the bridge on the Vite server; it calls `openbim ipc <cmd> -` with the JSON on stdin.
- Bridge port reserved for this app: 5259 (unused; the bridge runs inside Vite).
- WebDriver (tauri-driver) for the native test: 4558.

`cargo test --workspace` rebuilds the shared debug app binary without the embedded frontend. Run `npx tauri build --debug --no-bundle` right before the native test.

## Screenshots

`docs/screenshots/`, all with synthetic models in temp folders.

**Browser screenshots** (Chromium, `SHOTS=<dir> node e2e/ui.e2e.mjs`):

- light, 1280×720: `openbim-federated-light-1280.png`, `openbim-properties-light-1280.png`, `openbim-measure-light-1280.png`, `openbim-section-light-1280.png`, `openbim-clashes-light-1280.png`, `openbim-issues-light-1280.png`, `openbim-quantities-light-1280.png`, `openbim-rooms-light-1280.png`, `openbim-compare-light-1280.png`;
- German: `openbim-clashes-de-light-1280.png`, `openbim-quantities-de-dark-1280.png`, `openbim-rooms-de-dark-1280.png`, `openbim-compare-de-dark-1280.png`;
- dark: `openbim-clashes-dark-{1280x720,1920x1080,2560x1440,3440x1440,3840x2160}.png`.

**Native app screenshot** (WebKitGTK under Xvfb, from the native test): `openbim-native-linux-webdriver.png`.

## Dependencies and licences

| Dependency | Use | Licence |
|---|---|---|
| serde, serde_json | data and IPC | MIT OR Apache-2.0 |
| zip 9 (deflate only) | BCF archives, XLSX | MIT |
| quick-xml 0.42 | BCF XML | MIT |
| base64 0.22 | mesh and snapshot transfer | MIT OR Apache-2.0 |
| clap 4, anyhow | CLI | MIT OR Apache-2.0 |
| tempfile (dev) | tests | MIT OR Apache-2.0 |
| tauri 2, tauri-plugin-dialog 2, @tauri-apps/api, @tauri-apps/cli | desktop shell | MIT OR Apache-2.0 |
| three 0.187 | 3D viewer | MIT |
| react 19, react-dom | UI | MIT |
| vite 8, @vitejs/plugin-react, typescript, vitest | build and tests | MIT / Apache-2.0 (typescript) |
| playwright 1.63.0 (dev) | browser tests | Apache-2.0 |
| OpenUI (`incubator/openui`) | shared CSS, icons, components, WebDriver helper | Apache-2.0 (OpenSuite) |

Licence data comes from the packages' own metadata as published. A full transitive licence audit was not run here.

## Licence

Apache-2.0, see `LICENSE`. The ecosystem registry proposes MPL-2.0 for this app. This is open for the lead to decide.
