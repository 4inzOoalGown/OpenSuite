# OpenPhoto (working name)

A local photo catalogue and non-destructive editor. It adds folders of photos to a catalogue by reference, keeps ratings, labels, keywords and edit settings in its own SQLite database, renders edits on the CPU in linear light and exports edited copies. The original files are only ever read.

Incubating inside OpenSuite; not released. Command line plus a desktop app (Tauri 2 + React). Version 0.1.0.

## What it does

- **Catalogue by reference.** Import a folder (optionally with subfolders). Files are opened read-only; they are never moved, renamed or changed. The catalogue (`catalog.sqlite`) and the thumbnail cache (`thumbs/<id>.jpg`, 400 px, rendered with the current edit) live in the app data folder, not next to the photos. Supported: JPEG, PNG, TIFF (8 and 16 bit) and RAW through rawler (see "RAW").
- **EXIF** is read with kamadak-exif: camera, lens, capture time, shutter, aperture, ISO, focal length, GPS, artist, copyright, description, orientation, plus the full field list in the inspector. Missing values are shown as "not available".
- **Catalogue data:** rating 0–5, colour label (red, yellow, green, blue, purple), pick/reject flag, title, caption, keywords, collections. Filters: search (name, title, caption, keyword, camera), minimum rating, colour label, picks, rejects, edited, RAW, folder, collection, keyword; sorting by capture time, name, rating, import or edit time.
- **XMP sidecar, only on request.** "Write XMP sidecar" creates `<name>.xmp` next to the original (Adobe naming) with `xmp:Rating` (−1 for rejects), `xmp:Label`, `dc:title`, `dc:description`, `dc:subject`. A rejected photo also gets its stars in an own field (`openphoto:Rating`), so nothing is lost when the file is read again. An existing sidecar is only replaced after a confirmation. Virtual copies are skipped (a sidecar belongs to the original). The original image file is never written.
- **Reading XMP sidecars.** The import (option, on by default) fills rating, colour label, title, caption and keywords from `<name>.xmp`, or else from `<name>.<ext>.xmp` (darktable naming); if both exist, `<name>.xmp` counts. Rating −1 means rejected and leaves the stars as they are. Labels are taken in English or German, from darktable also as `darktable:colorlabels` (the first one). For photos already in the catalogue, "Read XMP sidecar" shows how many of the selected photos would change and which fields, and replaces values only after a confirmation; catalogue fields have no undo. A field missing in the sidecar stays as it is in the catalogue, except in sidecars written by OpenPhoto, where missing means empty. Unknown labels, ratings outside −1 to 5, texts over 2000 characters, keywords over 100 characters and lists of more than 1000 keywords are left out and reported, as is a damaged file. Edit settings from other programs are ignored.
- **Non-destructive edit stack** stored as JSON per photo: white balance (temperature/tint and picker), exposure, contrast, highlights, shadows, whites, blacks, tone curve (points), HSL for 8 bands, saturation, vibrance, crop with aspect presets, 90° rotation, flip, straighten, sharpening, noise reduction (luminance and colour), vignette, lens correction (distortion, lens vignetting, lateral chromatic aberration) with values the user enters. No lens profiles are included.
- **History** with undo/redo and jumping to any step, **virtual copies** (share the file, own edit and catalogue data), **presets** (save the chosen settings groups, apply, delete, export as `<name>.openphoto-preset.json`, import), **copy/paste settings** by group to all selected photos.
- **Develop view:** large canvas with before, after and split view, crop overlay with handles, white balance picker, clipping overlay, RGB + luminance histogram with clipped-pixel percentages taken from the rendered preview, EXIF summary, render time in the status bar.
- **Auto (heuristic, not AI):** a suggestion from image statistics only. White balance: grey world over pixels between the 5th and 95th luminance percentile, then the temperature/tint that neutralises that average. Exposure: `log2(0.18 / median luminance)`, limited so the 99.5th percentile does not clip, clamped to ±3 EV, rounded to 0.05 EV. The suggestion is shown and only applied when you click Apply. Nothing is downloaded and nothing leaves the computer.
- **Export:** JPEG (8 bit, quality 1–100), PNG (8/16 bit), TIFF (8/16 bit); sRGB or Display P3 with the ICC profile embedded; full size, long edge or fit in a box; output sharpening (none/low/standard/high); metadata all/copyright only/none with "remove location" on by default; with "all", JPEG and PNG also carry rating, label, title, caption and keywords as an XMP packet (APP1 or iTXt); file name templates `{name} {seq} {seq:N} {date} {rating} {label} {copy} {id}`; batch export with progress and cancel. Before writing, the targets are checked: existing files, duplicate names inside the batch and the original itself are reported, and you choose skip, add a number (`name (2).jpg`) or overwrite. No original in the catalogue can be a target, even with "overwrite": an existing target is compared with every catalogued original as the same file (resolved path), so a different spelling of the path or another photo's original is refused too. New files are created with create-new semantics; overwrites go through a temporary file and rename.
- **Slideshow** (Ctrl+Enter) in the full window for the selected photos (two or more) or the current view, starting at the active photo: 2 to 30 seconds per photo, pause, next/previous, optional line with title and caption. It uses the same rendered previews as Develop (at most 2048 px), loads the next photo in advance and changes only when that photo is decoded. After the last photo it starts again.
- **Library view:** grid (adjustable size) or dense list, filmstrip, navigation (catalogue views, folders, collections, keywords), inspector with editable catalogue fields, file data and EXIF. Menu bar, context menus, resizable panes, keyboard shortcuts, dark and light theme, English (en-GB) and German (de-CH, for example 03.12.2026 and 1’234.50).

## What it does not do

- No GPU processing. All processing is on the CPU with rayon; the status bar says "GPU not used".
- No AI, no cloud, no account, no network access at all.
- No lens or camera profile database; lens correction values are entered by hand.
- Embedded ICC profiles of source files other than sRGB are ignored (the file is treated as sRGB).
- Highlights/shadows are global tone operators (luminance-dependent gain), not local (no edge-aware masks).
- TIFF exports carry the ICC profile but no EXIF and no XMP (the encoder used cannot write these tags). Exported EXIF is rebuilt from the catalogue fields (camera, lens, capture time, artist, copyright, caption, GPS when allowed); other original EXIF tags are not copied. If title, caption and keywords are too long for a JPEG segment (64 KiB), the JPEG is written without XMP and the export result says so.
- Sidecars are read only on import or on request, not watched for changes. The pick flag is not written to XMP (no standard field). XMP embedded in the photos themselves is not read. Control characters that XML does not allow are lost in a sidecar.
- No printing, maps, face recognition, HDR or panorama merge, local brushes or masks, healing.

## RAW

RAW decoding uses [rawler](https://github.com/dnglab/dnglab) 0.8 (LGPL-2.1), behind the cargo feature `raw` (on by default). Steps used: rawler's decoder, black/white level, demosaic, camera white balance from the file, camera-to-XYZ matrix to linear Rec. 709; the sRGB transfer step of rawler is not used, OpenPhoto's own pipeline takes over in linear light. Decoding runs inside `catch_unwind`; a damaged file is reported as "could not be read" and never crashes the app.

The file extensions accepted for RAW are those rawler has decoders for (`dng cr2 cr3 crw nef nrw arw srw raf orf rw2 pef erf mef mos kdc dcr dcs iiq 3fr mrw`). **Only a synthetic DNG has been tested** (a hand-written 16-bit RGGB DNG with black level 512, white level 16383, `ColorMatrix1` and `AsShotNeutral`, created by `crates/openphoto-core/src/synth.rs`). No real camera file was used; support for any specific camera is not verified. Build without RAW: `cargo build --no-default-features -p openphoto-core` (then RAW files are reported as "this build has no RAW support").

## Colour pipeline

1. **Decode.** 8/16-bit sRGB-encoded files are converted to linear light with lookup tables. Working space: linear, scene-referred Rec. 709/sRGB primaries, D65 white, 32-bit float per channel, unclamped (values above 1 and below 0 are kept until output). EXIF orientation is applied at decode.
2. **Geometry** (inverse mapping, bilinear sampling): each output pixel → crop rectangle → straighten (rotation about the frame centre with an automatic zoom `z = cos a + aspect·|sin a|` so no empty corners appear) → 90° steps and flip → lens distortion `p · fill · (1 + k·r²)` with `k = distortion/100 · 0.3` and `fill` solved by Newton iteration so the corners stay filled → lateral CA by scaling the red/blue sample position by `1 ± 0.005 · amount/100` → lens vignetting gain `1 + v·r²`. For previews the source is first box-downscaled by an integer factor.
3. **White balance and exposure:** temperature/tint relative to D65 (6504 K, tint 0). The illuminant is placed on the Planckian locus (Kim et al. cubic approximation, 1667–25000 K) and moved along the locus normal in CIE 1960 uv by `tint × 10⁻⁴` (positive = magenta correction). Von Kries-style multipliers in linear RGB, normalised to keep luminance. Exposure multiplies by `2^EV`. The picker inverts this model: it searches the temperature/tint that makes a 5×5 pixel average neutral.
4. **Whites/blacks:** linear levels, black point `−blacks/100 · 0.03`, white point `1 − whites/100 · 0.4`.
5. **Noise reduction:** luminance = bilateral filter on the sRGB-encoded luminance (σ spatial = 1.5 px at full size, scaled for previews; σ range = `amount/100 · 0.12`; range weights from a 1024-entry lookup table), colour = Gaussian blur of the R−Y and B−Y differences (σ = `amount/100 · 4` px, scaled). Luminance-only filtering keeps hue; edges are kept because the range weight drops across them.
6. **Highlights/shadows:** luminance-dependent gain of up to ±1.5 EV with smoothstep masks in log2 luminance around middle grey (0.18).
7. **Contrast:** power function on luminance around 0.18, exponent `1 + contrast/100 · 0.5`, applied as a ratio to keep hue.
8. **Saturation/vibrance:** linear mix around luminance; vibrance is weighted by `1 − current saturation`.
9. **HSL:** 8 bands centred at 0, 30, 60, 120, 180, 240, 270 and 300° with linear weights between neighbours, applied in sRGB-encoded HSL; hue shifts up to ±30°.
10. **Tone curve:** Fritsch–Carlson monotone cubic on the encoded values per channel; an identity curve is skipped (bit-exact).
11. **Vignette (creative):** smoothstep falloff from `midpoint` with `feather` width, ±2 EV at the corners.
12. **Sharpening:** unsharp mask on encoded luminance, σ = `radius` px (scaled for previews), threshold on the difference.
13. **Output:** clip to 0–1, optional Rec. 709 → Display P3 matrix (linear), sRGB transfer curve (Display P3 uses the same curve), quantise to 8 or 16 bit, embed the ICC profile (built with moxcms).

Preview: Develop renders from a cached proxy (long edge 2048 px, 4 photos kept) to at most 1600 px (scaled to the canvas and device pixel ratio). Histogram and clipping percentages are computed from the 8-bit preview that is shown. Export always renders from the full-size decode; size-dependent radii (sharpening, noise reduction) are scaled so that preview and export match, but the preview is an approximation of the full-size result.

## Keyboard

| Key | Action |
|---|---|
| G / D | Library / Develop |
| 0–5 | Rating |
| 6–9 | Colour label red, yellow, green, blue (again: remove) |
| P / X / U | Pick / reject / unflag |
| Arrow keys, Home, End | Move selection |
| Ctrl+click, Shift+click, Ctrl+A | Multiple selection |
| Enter | Open in Develop |
| Ctrl+Z / Ctrl+Y | Undo / redo (Develop) |
| \\ / Y | Before/after / split |
| R / W / J | Crop / white balance picker / clipping |
| Ctrl+Shift+C / Ctrl+Shift+V | Copy / paste settings |
| Ctrl+' | Virtual copy |
| Ctrl+E / Ctrl+Shift+I | Export / import |
| Ctrl+F | Search |
| Ctrl+Enter | Slideshow (Space pause, arrow keys next/previous, Esc end) |
| Delete | Remove from catalogue (asks; files stay on disk) |
| Double-click slider label | Reset the slider |

## Command line

```
openphoto [--data DIR] import <folder> [--flat] [--no-xmp]
openphoto [--data DIR] list [--q TEXT] [--rating N] [--json]
openphoto [--data DIR] show <id>
openphoto [--data DIR] export <ids…> --dir DIR [--format jpeg|png|tiff] [--bits 8|16] [--long-edge N] [--template T] [--on-conflict ask|skip|rename|overwrite] [--keep-location]
openphoto [--data DIR] xmp <ids…> [--overwrite]
openphoto [--data DIR] read-xmp <ids…> [--apply]
openphoto bench [--width 6000 --height 4000 --runs 3]
```

The data folder defaults to `%LOCALAPPDATA%\org.openecosystem.openphoto` (Windows) or `$XDG_DATA_HOME/org.openecosystem.openphoto` (`~/.local/share/…`); `OPENPHOTO_DATA` overrides it for the CLI and the desktop app.

## Build and test

All commands from `incubator/openphoto` unless noted.

```
cargo build
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
cd app && npm ci && npm run typecheck && npm test && npm run build
cd app && node e2e/ui.e2e.mjs                       # browser e2e (Chromium + Vite bridge to the CLI); SHOTS=<dir> saves screenshots
cd app && npx tauri build --debug --no-bundle
cd app && xvfb-run -a -s "-screen 0 1280x800x24" node e2e/native.e2e.mjs   # native GUI test (tauri-driver + WebKitWebDriver)
```

The browser e2e looks for the CLI at `$OPENPHOTO_BIN`, else `$CARGO_TARGET_DIR/debug/openphoto`, else `../target/debug/openphoto`. The native test uses `NATIVE_APP` (default `../target/debug/openphoto-app`) and the CLI next to it or in `../target/debug` to create the synthetic fixtures. Ports: Vite dev 5236, browser e2e 5266, WebDriver 4572.

The browser e2e talks to the real core through a development-only Vite middleware (`/__bridge/<cmd>`, active only when `OPENPHOTO_BRIDGE_DATA` is set) that runs `openphoto --data <dir> ipc <cmd> <json>`. Folder/file pickers are not available there (desktop only). The native test types into inputs by setting the value and dispatching an input event, because WebDriver typing into React-controlled inputs is not reliable in WebKitWebDriver.

`[profile.dev.package]` in `Cargo.toml` builds `openphoto-core`, `image`, `zune-jpeg` and `rawler` with `opt-level = 2` even in debug builds, so a debug app is usable for editing. Debug numbers below were measured with that setting.

### Test results (run on 2026-12-22; native GUI on 2026-12-10, before XMP reading and the slideshow)

| Suite | Command | Result |
|---|---|---|
| Core unit tests | `cargo test --workspace` (lib) | 14 passed |
| Pipeline (numeric checks per adjustment on synthetic images) | `tests/pipeline.rs` | 20 passed |
| RAW (synthetic DNG) | `tests/raw.rs` | 2 passed |
| Catalogue, import, export round trip, XMP, presets | `tests/service.rs` | 9 passed |
| XMP: reading (attribute and element form, darktable, limits, entities, truncated and damaged files), import, preview and apply, lossless round trip, packet in JPEG and PNG | `tests/xmp.rs` | 7 passed |
| CLI | `crates/openphoto-cli/tests/cli.rs` | 2 passed |
| Tauri mock runtime (IPC commands, progress events; not a GUI test) | `app/src-tauri/tests/commands.rs` | 3 passed |
| Core without RAW feature | `cargo test -p openphoto-core --no-default-features` | 51 passed |
| Frontend unit (vitest) | `npm test` | 23 passed |
| Browser e2e (Chromium, Playwright 1.63.0) | `node e2e/ui.e2e.mjs` | 21 passed |
| Native GUI (Linux, WebKitGTK via tauri-driver, Xvfb) | `node e2e/native.e2e.mjs` | 5 passed |
| Windows | `cargo check --target x86_64-pc-windows-msvc` | not verified: the bundled SQLite C code needs the MSVC tools (`lib.exe`), which are not available for cross-compilation here. The Windows CI job builds and runs the native test. |

The pipeline tests check, for example: +1 EV doubles linear values; the default edit and the identity curve are lossless; the picker neutralises a known cast; contrast keeps middle grey; HSL changes only the selected band; crop/rotate/flip map known pixels; straighten leaves no empty corners; lens distortion and CA follow the formula above; vignette darkens corners only; sharpening adds edge contrast but not noise on flat areas; bilateral NR keeps a step edge while reducing noise; sRGB and Display P3 output values match the matrices; histogram and clipping counts match the rendered pixels; a preview equals a downscaled full render within tolerance. The slideshow e2e samples every frame while photos change and expects exactly one decoded photo in each. The browser e2e and the native test check that the originals are byte-identical after import, editing, export and XMP writing.

### Render time (measured 2026-12-10)

`openphoto bench --runs 3` renders a synthetic 6000×4000 (24 MP) image held in memory (no file decoding). "Typical edit": temperature 5600 K, tint +8, exposure +0.4, contrast +20, highlights −40, shadows +30, saturation +10, vibrance +20, a 4-point tone curve, two HSL changes, vignette −20. Environment: Linux VM (kernel 6.18), Intel Xeon @ 2.30 GHz, 4 vCPUs (rayon: 4 threads), 15 GB RAM, rustc 1.97.0. The machine was shared with other build jobs (load average about 5 during the runs), so the numbers vary between runs.

Release build (`cargo build --release`, thin LTO):

```
profile: release  threads: 4  image: 6000x4000 (24.0 MP, f32 linear RGB)  generate: 103 ms
proxy 2000x1333 (long edge 2048): 43 ms
preview 1600 px from the proxy, typical edit (what the Develop view does per change): runs (ms): 265, 280, 175
preview 1600 px from the full image, typical edit: output 1600x1067  runs (ms): 207, 260, 257
full size, default edit: output 6000x4000  runs (ms): 428, 407, 407
full size, typical edit: output 6000x4000  runs (ms): 2371, 3012, 2888
full size, typical edit + sharpen + luminance NR: output 6000x4000  runs (ms): 8042, 4653, 4532
JPEG encode full size q90: 861 ms (897064 bytes)
```

Debug build (with the `opt-level = 2` package overrides above), same session:

```
profile: debug  threads: 4  image: 6000x4000 (24.0 MP, f32 linear RGB)  generate: 80 ms
proxy 2000x1333 (long edge 2048): 43 ms
preview 1600 px from the proxy, typical edit (what the Develop view does per change): runs (ms): 200, 214, 185
preview 1600 px from the full image, typical edit: output 1600x1067  runs (ms): 237, 229, 202
full size, default edit: output 6000x4000  runs (ms): 443, 379, 419
full size, typical edit: output 6000x4000  runs (ms): 2606, 2145, 2129
full size, typical edit + sharpen + luminance NR: output 6000x4000  runs (ms): 6572, 7536, 6043
JPEG encode full size q90: 836 ms (897064 bytes)
```

Release and debug are in the same range because the hot crates are optimised in both and the machine load dominated the variation. Without the overrides (pure debug, measured earlier the same day with `--runs 1`) the typical full-size edit took 7672 ms and the 1600 px preview 1268 ms. Decoding real files is not included in these numbers. No GPU path exists.

## Screenshots

Browser screenshots (Chromium via Playwright, real core through the CLI bridge, synthetic images) in `docs/screenshots/`:

- light, 1280×720: `openphoto-library-light-1280.png`, `openphoto-develop-light-1280.png`, `openphoto-export-light-1280.png`
- dark: `openphoto-library-dark-{1280,1920,2560,3440,3840}.png`, `openphoto-develop-dark-{1280,1920,2560,3440,3840}.png`

Native screenshots from the Linux GUI test (WebKitGTK under Xvfb): `openphoto-native-linux-webdriver.png` (WebDriver capture) and `openphoto-native-linux-xvfb.png` (X screen grab).

## Security considerations

- Original files are opened read-only. The only files OpenPhoto writes outside its data folder are XMP sidecars (on explicit request, with confirmation before replacing) and exports into the folder you choose (never over the original, never over an existing file without your choice).
- Input files are untrusted: image decoders are the Rust crates `image`, `zune-jpeg`, `png`, `tiff` and `rawler`. RAW decoding runs inside `catch_unwind`; preset files are limited to 1 MiB and validated (format name, version, value ranges).
- XMP sidecars are untrusted XML: at most 8 MiB and 64 levels, UTF-8 only, no DOCTYPE and so no own or external entities; parsed as a stream with quick-xml.
- The catalogue is refused (not modified) if it was written by a newer OpenPhoto schema.
- No network code, no telemetry, no downloads, no execution of external programs. The desktop app's content security policy allows only its own assets and `data:`/`blob:` images.
- The browser bridge is a development tool for tests; it is only enabled when `OPENPHOTO_BRIDGE_DATA` is set and is not part of the desktop app.

## Dependencies and licences

| Component | Version | Licence |
|---|---|---|
| rusqlite (+ bundled SQLite via libsqlite3-sys) | 0.43 | MIT (SQLite: public domain) |
| image | 0.25.10 | MIT OR Apache-2.0 |
| zune-jpeg, png, tiff (via image) | 0.5 / 0.18 / 0.11 | MIT/Apache-2.0/Zlib, MIT OR Apache-2.0, MIT |
| kamadak-exif | 0.6.2 | BSD-2-Clause |
| quick-xml | 0.42 | MIT |
| rayon | 1.12 | MIT OR Apache-2.0 |
| moxcms | 0.8.1 | BSD-3-Clause OR Apache-2.0 |
| rawler (optional feature `raw`, default on) | 0.8.0 | **LGPL-2.1** |
| base64 | 0.22 | MIT OR Apache-2.0 |
| serde, serde_json, clap, anyhow, tempfile | 1 / 1 / 4 / 1 / 3 | MIT OR Apache-2.0 |
| tauri, tauri-plugin-dialog | 2.13 / 2.9 | Apache-2.0 OR MIT |
| React, React DOM | 19.3 | MIT |
| @tauri-apps/api | 2.13 | Apache-2.0 OR MIT |
| Vite, Vitest | 8.4 / 5.1 | MIT |
| TypeScript, Playwright (dev) | 5.9 / 1.63.0 | Apache-2.0 |
| OpenUI (shared CSS and React helpers) | in repository | see `incubator/openui` |

All 158 crates in the core's dependency tree are permissively licensed except rawler (LGPL-2.1) and r-efi (MIT OR Apache-2.0 OR LGPL-2.1-or-later, used under MIT/Apache-2.0). rawler is linked statically; its complete source is available from crates.io and upstream. Distributing binaries with the `raw` feature therefore carries LGPL-2.1 obligations (allow relinking with a modified rawler, for example by providing the object files or the source of OpenPhoto). Build with `--no-default-features` for a binary without LGPL code.

OpenPhoto itself: Apache-2.0 (see `LICENSE`).
