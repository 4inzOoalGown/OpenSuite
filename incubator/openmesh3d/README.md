# OpenMesh3D (working name)

Inspection, repair and preparation of triangle meshes for 3D printing and CAD exchange: STL, OBJ, PLY and 3MF. Command line plus a desktop app (Tauri 2 + React + three.js).

Incubating inside OpenSuite; not released. Version 0.1.0.

## What it does

- **Formats.** Import and export of STL (ASCII and binary), OBJ (groups `g`/`o`, `usemtl`/`mtllib` kept as references), PLY (ASCII, binary little and big endian; any scalar type, list faces) and 3MF core (model part found through `_rels/.rels`, `unit`, mesh objects, components with transforms, build items with transforms). Input files are only read.
- **Indexed mesh core.** Triangles over shared vertices, per-face group (part) index, welding of identical or near vertices by tolerance.
- **Inspection.** Vertex, triangle and edge counts, bounding box, surface area, signed volume (only flagged as reliable for closed, consistently oriented meshes), unit, shells, boundary edges and holes (loops), non-manifold edges and vertices, inconsistent winding, inward shells, degenerate and duplicate triangles, self-intersections (BVH plus triangle–triangle test) and a sampled thin-wall estimate. Every defect class can be highlighted on the model.
- **Repair.** Weld, remove degenerate triangles, remove duplicates, unify winding, orient normals outward, fill holes (ear clipping for nearly planar loops, minimum-area triangulation otherwise), remove small shells, make manifold, recompute normals, and an automatic sequence. Each operation returns a change report (vertices merged/split/removed, triangles removed/added/flipped, holes filled, holes not filled with the reason, shells removed, orientation conflicts) and can be undone.
- **Modify.** Quadric-error simplification (target triangle count and/or maximum error, boundaries kept), isotropic remeshing (split, collapse, flip, tangential relaxation, projection to the input, feature edges kept), Taubin smoothing, normal recomputation.
- **Alignment.** Place on bed, centre on bed, chosen face to bed, numeric move/rotate/scale, ICP (point-to-point, Horn quaternion fit) with RMS before and after.
- **Booleans.** Union, difference and intersection of closed, manifold, outward-oriented meshes through the `boolmesh` crate (a Rust port of the Manifold algorithm). Inputs are checked first; failures are reported, never silently returned as a wrong mesh.
- **Split** (tab Modify). Cuts a closed, manifold, outward-oriented mesh with the section plane (X, Y, Z or a free direction) into two closed parts. The caps are triangulated from the existing outline points and may have holes and several loops. Optional pins and matching holes (number, diameter, length, clearance per side) are added with the booleans; positions are chosen so that at least the minimum wall from the print settings stays around each hole. “Split to fit my printer” proposes evenly spaced X/Y/Z cuts for the build volume (pin length included, at most 64 parts), lists them and runs them on request. The parts replace the original in the list; undo brings it back.
- **Checks when splitting.** Every part must be closed, manifold and consistently oriented, and the part volumes must add up to the original within one millionth of the volume (plus the rounding band below times twice the cap areas). The added pin and removed hole volumes must match the expected values within 1 %. Otherwise nothing is changed and the reason is shown. The interface shows the measured volume difference (before pins).
- **Arrange on the bed** (tab Print). Places the visible objects, each with a chosen number, side by side with a settable gap inside the build volume, by their bounding rectangles, optionally turned by 90°. The bed is centred on X/Y 0 and drawn in the viewer. What is too large or has no room is named with its number; an object with no place at all is put beside the bed. Objects in other units are converted to the unit of the first one.
- **Material estimate** (tab Print). Volume and weight for PLA (1.24 g/cm³), PETG (1.27), ABS (1.04), TPU (1.21) or an own density: solid, and with infill as wall thickness × surface plus the infill share of the rest. Open meshes are not counted and this is said.
- **Measurement.** Point-to-point distance with ΔX/ΔY/ΔZ, edge length, three-point angle, wall thickness at a clicked point (ray along the inward normal), cross-section with area, perimeter and loop count, overhang analysis by angle.
- **Printability check** with settable thresholds (minimum wall, overhang angle and allowed overhang share, minimum feature, build volume): watertight, orientation, self-intersections, degenerate/duplicate, minimum wall (~), small features (~), overhang (~), build volume, on the bed. Items marked ~ are heuristics.
- **Viewer.** WebGL (three.js): orbit, pan, zoom, view presets, shaded/wireframe/X-ray, back faces drawn in orange, defect overlays with legend, section plane with clipping and section outline, measurement markers with labels. Mesh data comes from Rust as a binary buffer (see below), not as JSON.
- **UI.** Object list (left, filter, visibility, context menu), canvas (centre), inspector with tabs Object, Analysis, Repair, Modify, Measure, Print (right), status bar. Resizable panes, light and dark theme, English (en-GB) and German (de-CH: `1’234.50`, `03.12.2026`). Unavailable values are shown as unavailable with the reason.

## What it does not do

- Splitting: vertices closer to the plane than 1e-7 of the bounding-box diagonal count as lying on it. Meshes whose outline crosses itself at the plane are refused. Bodies that overlap inside one mesh stay overlapping in the parts. Pins are plain cylinders (48 sides) placed by sampling, so a narrow spot with room can be missed; if only some pins fit, this is reported. Material groups are lost in parts that get pins or holes, unless the mesh has only one group. “Split to fit my printer” does not turn the object and does not look for the best-looking cut.
- Arranging uses bounding rectangles, not outlines, so it does not nest shapes. At most 500 objects and 20 million triangles per run.
- The weight with infill is a rough estimate; supports, skirts, waste and the real extrusion of the slicer are not included.

- No textures, UV coordinates, vertex colours or per-vertex normals are kept (OBJ `vt`/`vn` and PLY normals are read and dropped; this is reported as an import note). Polygons are fan-triangulated.
- Materials are kept as names and library references only; `.mtl` files are not read.
- 3MF: no materials/colour groups, no beam lattice, slice, production or other extensions; required extensions are reported and the core geometry is read anyway. Export writes one object per mesh with the chosen unit.
- PLY export writes `float` binary little endian or ASCII doubles; other property layouts are not reproduced.
- No slicing, no support generation, no G-code.
- Boolean robustness is only claimed for the cases in the tests: two overlapping cubes (union, difference and intersection with exact volumes, closed and free of self-intersections), the union of two overlapping icospheres, and refusal of an open mesh. Other inputs, especially coplanar coincident faces, are untested.
- The thin-wall and small-feature checks are sampled heuristics and can miss thin areas or over-report at sharp concave corners.
- The overhang check treats downward faces at the lowest Z of the object (within 1e-6 of the bounding-box diagonal) as resting on the bed, even when the object is lifted; the separate "On the bed" item reports the lift.
- Self-intersection: triangles that share a vertex or edge are not tested against each other; touching at an edge is not counted, coincident coplanar overlap is counted.
- Undo keeps up to 30 snapshots or 768 MiB per object, whichever is smaller. Split and arrange are one step for all objects involved; if one of them was changed later, that change has to be undone first. Removing an object still cannot be undone.

## Command line

```
openmesh3d info
openmesh3d analyze model.stl [--json] [--fast]
openmesh3d repair in.obj out.3mf [--op weld --op fill_holes ...]   # default: auto
openmesh3d convert in.ply out.stl [--ascii]
openmesh3d simplify in.stl out.stl --target 50000
openmesh3d check model.3mf
openmesh3d bench --triangles 1000000 [--dir <folder>]
```

`--data <folder>` sets the folder for `settings.json` (default `%LOCALAPPDATA%\org.openecosystem.openmesh3d` or `~/.local/share/org.openecosystem.openmesh3d`; the desktop app also honours `OPENMESH3D_DATA`).

## Limits and malformed input

- Files over 2 GiB, more than 50 million triangles or vertices, and 3MF zip entries over 4 GiB are refused with an error that names the limit. Size fields in headers are checked against the file length before anything is allocated.
- Index bounds, non-finite numbers, truncated binary data, bad UTF-8 and bad XML give errors or import notes, never panics. The format tests feed more than 1000 truncated and randomly corrupted variants of valid STL, OBJ, PLY and 3MF files to the importers.
- 3MF component nesting is limited to 16 levels.

## Binary mesh transfer

`mesh_buffer` returns `OM3D`, u32 version 1, u32 vertex count, u32 triangle count, u32 revision, u32 padding, 3×f64 origin (bounding box centre), then f32 positions relative to the origin and u32 indices, all little endian. `overlay` returns `OMOV`, u32 edge flag (1: pairs of vertex indices, 0: triangle indices, or vertex indices for non-manifold vertices), u32 count, u32 revision, then u32 data. The desktop app receives these as raw bytes through `tauri::ipc::Response`; the browser test bridge base64-encodes them over the CLI and decodes them back to bytes.

## Build and test

Rust 1.89 or newer, Node 22.

```
cargo build -p openmesh3d-cli
cargo test --workspace                 # core unit + geometry + format tests, mock-runtime app tests
cargo clippy --workspace --all-targets -- -D warnings
cd app
npm ci
npm run typecheck && npm test           # vitest
npm run build
node e2e/ui.e2e.mjs                     # Playwright, Vite dev server with CLI bridge on port 5267; SHOTS=<dir> writes screenshots
npx tauri build --debug --no-bundle
xvfb-run -a -s "-screen 0 1280x800x24" node e2e/native.e2e.mjs   # tauri-driver/WebKitWebDriver on port 4574; NATIVE_APP=<binary>
```

The browser e2e test starts `openmesh3d ipc-serve` (one long-running process holding the workspace) behind the dev-only `/__bridge/*` route, which is only installed when `OPENMESH3D_BRIDGE_DATA` is set. `crates/openmesh3d-core/tests/prepare.rs` covers split (caps with holes and several loops, planes through vertices and coplanar faces, 120 planes through single-precision meshes), pins, printer fit, arranging, material, undo and old settings files. The German split, arrange and material views are also checked at 960 px width. Test meshes are synthetic (cubes, boxes, spheres, tori, grids) and are written to temporary folders that are deleted afterwards.

The toolbar hides its button labels (icons and tooltips stay) step by step only when they do not fit, and wraps to a second row as the last step. The browser test checks the German toolbar at 1024x768 to 3840x2160 for horizontal scrolling and cut-off controls; the native size check (`ecosystem/tools/native-sizes.mjs`) found the cut-off at 1280x720 and 1920x1080 in session 5 before this was fixed.

## Measured numbers

See the section "Benchmark" at the end; all numbers come from `openmesh3d bench` runs listed there with their environment.

## Security

- No network access, no telemetry, no downloads. The app only reads the files you open and writes the files you export (written to a temporary file in the target folder, then renamed).
- No custom cryptography. No admin rights needed. No external programs are started.
- The Tauri content security policy allows only the app itself plus `blob:` for the canvas.
- The browser bridge used by the tests exists only in the Vite dev server and only when its environment variable is set.

## Dependencies and licences

Rust: `serde`, `serde_json` (MIT/Apache-2.0), `zip` 9 (MIT, deflate via `flate2`/`zlib-rs` (Zlib), `zopfli` (Apache-2.0), `crc32fast`), `quick-xml` 0.42 (MIT), `boolmesh` 0.2.3 (MPL-2.0; used unmodified as a library, file-level copyleft only applies to its own files) with `glam` (MIT/Apache-2.0), `clap` 4, `anyhow`, `base64` (MIT/Apache-2.0), `tempfile` (tests; MIT/Apache-2.0), Tauri 2 and `tauri-plugin-dialog` (MIT/Apache-2.0).

JavaScript: React 19 (MIT), three.js 0.187 (MIT, including `OrbitControls` from its examples), `@tauri-apps/api` (MIT/Apache-2.0); development only: Vite, Vitest, TypeScript, Playwright (Apache-2.0), `@tauri-apps/cli`. UI styles and components from `incubator/openui`.

OpenMesh3D itself: Apache-2.0 (see `LICENSE`).

## Screenshots

`docs/screenshots/` holds browser screenshots taken by `e2e/ui.e2e.mjs` (Chromium via Playwright, Vite dev server with the CLI bridge): light at 1280×720 (`openmesh3d-*-light-1280x720.png`, German `openmesh3d-analysis-de-light-1280x720.png`) and dark at 1280×720, 1920×1080, 2560×1440, 3440×1440 and 3840×2160 (`openmesh3d-analysis-dark-*.png`). `openmesh3d-native-linux-*.png` come from the native test (WebKitGTK under Xvfb).

## Benchmark

`openmesh3d bench --triangles 1000000` builds a closed torus with 1,000,000 triangles and 500,000 vertices, writes it as binary STL (50,000,084 bytes) to a temporary folder, then times open (read + weld), full analysis (topology, checks, BVH, self-intersection test, thin-wall sampling), auto repair and creation of the binary mesh buffer; the file is deleted afterwards. Release build (`cargo build --release -p openmesh3d-cli`, thin LTO).

Environment: shared cloud VM, 4 vCPU Intel Xeon @ 2.30 GHz, 15 GiB RAM, Linux 6.18, rustc 1.97.0; other build jobs were running on the same machine, so expect noise. Measured on 10.12.2026, two consecutive runs:

| Step | Run 1 | Run 2 |
|---|---|---|
| Load binary STL (open, weld) | 301 ms | 296 ms |
| Analysis total | 2,510 ms | 3,037 ms |
| – topology | 181 ms | 188 ms |
| – checks (degenerate, duplicate, shells, volume) | 211 ms | 204 ms |
| – BVH build | 309 ms | 287 ms |
| – self-intersection test (4 threads) | 1,698 ms | 2,240 ms |
| – thin-wall sampling | 56 ms | 63 ms |
| Auto repair (no defects, nothing changed) | 2,537 ms | 2,675 ms |
| Binary mesh buffer (18,000,048 bytes) | 19 ms | 29 ms |
| Whole process, wall clock (`/usr/bin/time`) | 5.69 s | 6.15 s |
| Peak resident memory | 396,576 KiB | 396,564 KiB |

The same command also times the preparation steps on the 1M-triangle torus. Measured on 22.12.2026 on the same kind of VM, again with other jobs running, two consecutive runs:

| Step | Run 1 | Run 2 |
|---|---|---|
| Split with a tilted plane, two parts | 472 ms | 502 ms |
| Split with 2 pins and holes | 4,783 ms | 4,763 ms |
| Split to fit 80×80×80 mm, 4 parts, 8 pins | 6,183 ms | 7,104 ms |
| Arrange 4 copies | 160 ms | 173 ms |
| Material estimate | 207 ms | 214 ms |

The volume difference of the parts was below 1e-13 of the original in every split. Peak resident memory of the whole run was 952,792 KiB (the bench keeps original and parts in memory at the same time).

Not measured: rendering time of a 1M-triangle mesh in the WebView, and repair of a mesh with many defects at this size.
