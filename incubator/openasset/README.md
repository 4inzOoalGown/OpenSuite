# OpenAsset (working name)

A local digital asset catalogue for images, audio and 3D models. You add folders; OpenAsset indexes the files in them, makes thumbnails and previews, and lets you search, tag, rate, group and licence-annotate the assets, find exact duplicates and images that look similar, and recognises files that were moved. Everything stays on this computer.

Incubating inside OpenSuite (registry id E07); not released. Command line plus a desktop app (Tauri 2 + React).

## What it does

- **Library folders.** Any number of folders, added by absolute path (or the folder picker in the desktop app). Folders that overlap each other or the data folder are refused. Subfolders are walked; symbolic links are not followed.
- **Read-only.** Originals are only opened for reading. There is no code path that writes, renames, moves or deletes a file inside a library folder. The tests compare a hash and modification time of every library file before and after indexing, thumbnails, previews, edits and removing a library.
- **Background indexing.** A worker thread lists the files, then up to 4 worker threads (available parallelism, at least 1) hash and parse them while one writer thread stores the results in batches. Progress (files, bytes, current file) is shown in the status bar; indexing can be cancelled. A cancelled run marks nothing as missing.
- **Incremental rescan.** A file whose size and modification time are unchanged is skipped without reading it. Otherwise it is hashed again; if the BLAKE3 hash equals the stored one, only size and time are updated, else the metadata is extracted again.
- **Errors are per file.** A file that cannot be opened (permission denied), a folder that cannot be listed and a file that cannot be parsed are recorded as problems with the reason; the scan continues. A library folder that is not reachable (unplugged drive) is reported and nothing in it is marked missing.
- **Missing files** stay in the catalogue with their tags, rating, licence and groups, shown as missing, until you remove them (Missing view, Delete key, `openasset prune-missing`). A file that comes back at the same path gets its old entry back.
- **Moved files.** A renamed or moved file keeps its tags, rating, licence, texture mark, collections and projects, also when it went to another library folder.
  - After all folders of a scan are done, a missing entry and a new file with the same full BLAKE3 hash are joined, but only if there is exactly one of each. "New" means: first seen in a later scan run than the last one that still saw the missing file. All folders of one run count as the same moment, so their order does not matter. The status bar and a message say how many files were recognised again.
  - Before joining, OpenAsset checks on disk that the old path is really gone and the new file is there with the indexed size.
  - Everything else is listed under "Moved files" with the reason, and "This is the same file" joins two entries by hand: several missing or new files with this content, a copy that was already in the catalogue, two entries with different ratings, licences or texture marks, and empty files. Tags and groups of both are kept; if both have a rating or licence, that of the missing entry stays. Only files with the same hash can be joined. Joining cannot be undone.
  - The last joins are listed with old and new path (at most 1,000 are kept).
- **Similar images.** Finds images that look similar, for example resized, saved again in another format or slightly changed. Everything is computed on this computer from the decoded picture, without AI.
  - During indexing each image gets a 63-bit frequency hash (DCT of a 32×32 brightness grid, small values count as zero), an 8×8 colour grid and its aspect ratio. Two images look similar if all of them are close enough. The strictness (strict, normal, loose) sets the limits.
  - Groups are shown side by side with format, dimensions and size, the image with the most pixels first. Every image in a group looks similar to that first one. "Find similar" does it for one image.
  - Exact copies are not a group here; they count once and stay under Duplicates. Images with almost only one colour are never compared.
  - An existing catalogue gets the values at the next scan, which has to read and decode every image once. A cancelled scan goes on where it stopped.
- **Colours.** Up to five main colours per image with their share, shown as swatches; a click copies the hex value. Search with `color:blue` (also `colour:`, `farbe:blau`) or the colour filter: red, orange, brown, yellow, green, cyan, blue, purple, pink, black, grey, white. A colour counts from 4 % of the picture.
- **Formats and metadata** (real parsers, no guessing from the file name):

  | Kind | Formats | Metadata |
  |---|---|---|
  | Image | PNG, JPEG, WebP, TIFF (`image`) | width, height, colour type; EXIF (camera make and model, date taken, exposure, focal length, orientation, GPS present yes/no) via `kamadak-exif`; content checked against the extension |
  | Audio | WAV, MP3, FLAC (`symphonia`) | duration, sample rate, channels, bits per sample, codec; tags (title, artist, album, genre, date, …) |
  | 3D model | OBJ (+ MTL), STL ASCII and binary, glTF 2.0 and GLB (`gltf`) | vertices, triangles, bounding box (node transforms applied for glTF), materials, referenced textures and buffers with "found / not found / outside the folder" |

  OBJ and STL are parsed by our own code (`crates/openasset-core/src/meta/mesh.rs`). glTF external buffers and images are only read if their relative path stays inside the model's folder (no absolute paths, no `..`, percent-decoding applied first).
- **Textures** are images whose folder name is one of a list (default `texture, textures, tex, materials, maps`) or whose name ends with `_<suffix>` (default `albedo, basecolor, normal, roughness, metallic, ao, height, …`). Both lists are editable in Settings; each image can be marked as texture or not by hand, which overrides the rule.
- **Catalogue** in SQLite (`rusqlite`, bundled SQLite with FTS5, WAL mode): path, folder, name, type, format, size, modification time, BLAKE3 hash of the full file, status, error, dimensions, duration, sample rate, channels, mesh counts, metadata JSON, tags, rating 0–5, licence, source URL (http/https only), attribution, collections, projects, scan history and problems. A catalogue written by a newer OpenAsset is refused instead of being changed. An older one (database version 1) is upgraded when it is opened; nothing is removed, but older OpenAsset versions can no longer open it.
- **Thumbnails** (256 px, PNG) in a cache folder with a size limit (default 256 MB, 16–100,000 MB in Settings). The least recently used thumbnails are deleted when the cache is larger than the limit. Images are scaled (EXIF orientation applied, small images not enlarged), audio gets a waveform image (decoded peaks), 3D models are rendered by our own CPU rasteriser (`crates/openasset-core/src/raster.rs`: z-buffer, flat two-sided shading, 2× supersampling). Thumbnails are keyed by content hash, so duplicates share one. If a thumbnail fails, a placeholder is shown, the reason is stored and shown as a tooltip and in the inspector, and a line is appended to `openasset.log` (visible in Settings).
- **Search** over name, folder path, tags and extracted metadata (FTS5 prefix search, all words must match), plus `tag:<tag>`, `type:image|audio|model|texture`, `ext:<ext>`, `color:<colour>`; filters for format, colour, minimum width and height, size range and minimum rating; sorting by name, date, size, rating, type, dimensions, folder.
- **Organising:** tags (case-insensitive), ratings 0–5, collections, projects (assets linked to a project), licence with source URL and attribution, multi-selection edits.
- **Duplicates** are files with the same BLAKE3 hash of their full content (not name or size). A duplicate group can be verified: every file is hashed again and the result is shown.
- **Previews:** image viewer with fit, 100 %, zoom (buttons, wheel) and pan; audio player (the file is handed to the web view as a data URL; formats the web view cannot play show the reason); 3D viewer (three.js OBJ/STL/GLTF loaders, orbit controls; a glTF with external buffers and textures is inlined by the core so it renders); TIFF and other images the web view cannot show are converted to PNG for the preview. Files over 8 MiB are previewed only after a click; the core refuses previews of images and audio over 32 MiB and models over 64 MiB with a reason.

## What it does not do

- No network access, no cloud sync, no accounts, no AI tagging, no face recognition.
- It never edits, converts, moves, renames or deletes original files (no "move to trash" for duplicates).
- No video, PSD, EXR, RAW camera formats, FBX, Blend or USD.
- Mesh metadata and model thumbnails are not made for models over 256 MiB (shown as a problem with that reason). glTF animations, skins and morph targets are ignored; the thumbnail shows the static node hierarchy.
- Similar images are not found if they are mirrored, rotated or strongly cropped, and a colour picture is usually not matched with its black and white version. It is a suggestion to look at, not proof.
- No XMP sidecar files are written or read.

## Interface

Toolbar (search `Ctrl+F`, filters, add folder `Ctrl+O`, rescan `F5`, cancel, grid `Ctrl+1` / list `Ctrl+2`, settings `Ctrl+,`), navigation on the left (catalogue views with counts, library folder tree, collections, projects, tags), grid or dense list in the middle, inspector on the right (preview, rating, tags, properties, EXIF, audio tags, materials and referenced textures, collections, projects, licence, duplicates), status bar with indexing progress and totals. Panes are resizable. Context menus on assets, folders and groups. In the asset area: arrow keys, Shift for ranges, `Ctrl+A`, `0`–`5` set the rating, Space/Enter opens the large preview, Delete removes selected missing entries (after confirmation). Light, dark or system theme; German (de-CH: 03.12.2026, 1’234.50) and English (en-GB). Every string is translated; error codes from the core are translated with their parameters.

## Data

Stored in the app data folder (`%LOCALAPPDATA%\org.openecosystem.openasset` on Windows, `~/.local/share/org.openecosystem.openasset` on Linux; `OPENASSET_DATA` or `--data` override it):

- `openasset.db` (+ WAL files): the catalogue.
- `thumbs/`: thumbnail cache (`<hash>-v1.png`), limited in size.
- `openasset.log`: preview and thumbnail failures, one line each.

## Command line

```
openasset [--data <folder>] libraries | add <folder> | remove <id> | scan [--library <id>]
openasset search [<text>] [--json] [--limit n] | show <id> | tag <id> <tag>… [--remove]
openasset similar [<id>] [--level strict|normal|loose] | moved | same <missing id> <present id>
openasset duplicates | verify <hash> | issues | thumb <id> <out.png> | prune-missing
```

## Verification

All results below were measured on 2026-12-10 (the rows marked with * and the part "50,000 images" on 2026-12-22) in a cloud VM (Linux 6.18, 4 vCPU Intel Xeon 2.1 GHz shared, 15 GB RAM, rustc 1.97.0, Node 22.23, Playwright 1.63.0 with Chromium, WebKitGTK through tauri-driver under Xvfb). All test data is synthetic and is generated in temporary folders that are deleted afterwards (`KEEP=1` keeps them for the e2e tests). The only checked-in media files are two short synthetic tones (`crates/openasset-core/tests/fixtures`, see its README.txt).

| Suite | Command | Result |
|---|---|---|
| Core unit tests (format table, texture rules, rasteriser, plain images, colours, grouping of 50,500 synthetic hashes) * | `cargo test -p openasset-core --lib` | 8 passed |
| Format tests: PNG/JPEG+EXIF/WebP/TIFF, WAV/FLAC/MP3, OBJ/STL/glTF/GLB metadata, corrupt and truncated files, previews, unsafe glTF paths | `cargo test -p openasset-core --test formats` | 7 passed |
| Indexing: counts, originals unchanged, incremental rescan, missing and returning files, unreachable library, permission denied, duplicates and verification, search and filters, persistence across restart, texture rules, validation, background progress and cancel, newer catalogue refused | `cargo test -p openasset-core --test index` | 13 passed |
| Moved files: rename, other library in every scan order, deleted copies, ambiguous cases, joining by hand, unplugged library, upgrade of a catalogue written by the version before * | `cargo test -p openasset-core --test moves` | 8 passed |
| Similar images and colours: resized, JPEG, WebP and marked versions, one-colour images, undecodable and oversized images, transparency, colour search * | `cargo test -p openasset-core --test similar` | 5 passed |
| Thumbnail cache: LRU eviction with files deleted, regeneration, failure placeholder and log, previews | `cargo test -p openasset-core --test cache` | 4 passed |
| CLI integration * | `cargo test -p openasset-cli` | 2 passed |
| Tauri commands with the Tauri mock runtime (not a GUI test) | `cargo test -p openasset-app` | 1 passed |
| Frontend unit tests (formats, query building, selection, every UI key and core error code translated) * | `npm test` (vitest) | 21 passed |
| Browser end-to-end (Vite + Chromium, real CLI through the dev bridge) * | `node e2e/ui.e2e.mjs` | 19 passed, 0 failed |
| Native GUI (built debug app, WebKitGTK, Xvfb) | `xvfb-run -a -s "-screen 0 1280x800x24" node e2e/native.e2e.mjs` | 7 passed, 0 failed |
| Lint | `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all --check`, `npm run typecheck` | clean |
| Windows type-check | `cargo check --target x86_64-pc-windows-msvc -p openasset-core -p openasset-cli` and `-p openasset-app` | clean, but only with a stub C compiler for the bundled SQLite (no Windows SDK headers here), so the C code was not compiled for Windows |

The permission test (`chmod 000` on a file and a folder) only works for a non-root user. The VM runs as root, where it prints `SKIPPED` and passes; it was also run as the unprivileged user `nobody` (`setpriv --reuid=65534 …/index-* permission_denied`), where it exercised the denied file and folder and passed.

The browser test adds a generated library folder (15 assets: PNG, WAV, OBJ+MTL, STL, GLB, one exact duplicate, three broken files), waits for "Indexing finished" in the status bar, checks counts, thumbnails (error placeholder with reason), image zoom, audio duration in the player, the WebGL 3D preview, problem reasons, search and filters, tag/rating/collection/licence persistence after a page reload, the duplicate group and its verification, texture override, a deleted file shown as missing and removed, German formats in the list, settings, unchanged originals and no console errors. With two more library folders it checks the groups of similar images against exact copies and one-colour images, "Find similar", the colour swatches with the clipboard and the colour filter, a moved file that keeps its tags, one that is joined by hand, and that the new pages fit at 960 px in German.

The native test starts the built app with an empty data folder, adds the library folder by typing its path, waits for "Indexing finished" in the status bar, searches, tags an asset, restarts the app (new WebDriver session, new process) and checks the tag is still there, opens the duplicate group and verifies it, and checks the originals are unchanged. WebDriver typing did not drop characters in this run; the test has a fallback that sets the value through an input event and logs it if typing ever gives a different value.

### Measured

Indexing benchmark: `node app/e2e/genbench.mjs <folder>` writes 2,020 synthetic files (267 MB on disk): 1,150 PNG (64–448 px wide), 50 exact copies, 100 textures, 300 WAV (0.5–3 s), 150 OBJ and 150 binary STL (2,048 triangles each), 100 GLB, 20 broken PNG. Release build of the CLI, files freshly written (page cache warm), one run each, wall time and peak RSS from `getrusage` of the child process:

```
first scan:      done: 2020 files, 2020 new, 0 changed, 0 unchanged, 0 missing, 20 problems in 0.38 s
                 exit=0 wall_s=0.40 user_s=0.39 sys_s=0.07 peak_rss_kib=13420
rescan:          done: 2020 files, 0 new, 0 changed, 2020 unchanged, 0 missing, 20 problems in 0.02 s
                 exit=0 wall_s=0.03 user_s=0.01 sys_s=0.00 peak_rss_kib=13260
search "sphere": exit=0 wall_s=0.00 user_s=0.00 sys_s=0.00 peak_rss_kib=13448
thumbnails for all 2020 assets (11 `openasset ipc thumbs` calls of 200 ids):
                 exit=0 wall_s=5.90 user_s=4.73 sys_s=0.75 peak_rss_kib=35356
                 cache: 1950 thumbnails, 74,411,041 bytes, 20 failures (50 duplicates share a thumbnail)
same again, all cached:
                 exit=0 wall_s=0.98 user_s=0.64 sys_s=0.14 peak_rss_kib=35104
catalogue size after indexing: 1.4 MB
```

The block above is from the version before similar images existed; a first scan now decodes every image and takes longer.

50,000 images (2026-12-22, same kind of VM shared with other work, release CLI, one run each): 45,454 different synthetic PNG of 160×120 pixels and 4,546 smaller JPEG copies.

```
upgrade scan of a catalogue made by the previous version (50,000 hashes computed, 650 files moved before): 15.8 s,
                 650 recognised again; ids, tags, ratings and collections identical before and after
rescan without changes: 0.60 s
similar groups:  strict 0.31 s, normal 0.40 s, loose 1.09 s   (4,533 / 4,534 / 4,697 groups)
                 50,000 two-colour gradients, many of them alike: 0.8 to 1.7 s
find similar for one image: 0.14 s;  color:blue: 0.11 s;  catalogue size: 27 MB before, 85 MB after
```

Decoding decides how long the first scan takes: 60 synthetic 12-megapixel JPEGs (page cache warm) took 0.95 s on 4 threads, 0.04 s with the previous version (debug build), which only read the headers.

Not measured: cold page cache (the cache could not be dropped in this VM), spinning disks or network drives, large photos (the generated images are small), debug builds, the desktop app's memory use.

## Not verified

- No run on Windows or macOS. The Windows build is type-checked only (see above); the CI workflow builds and tests on Windows, including the native GUI test.
- Audio playback in WebKitGTK and WebView2 was not checked; the browser test checks WAV playback in Chromium. MP3 and FLAC playback depend on the web view's codecs; when it cannot play a format, the reason is shown.
- The WebGL 3D preview was checked in Chromium (browser test). In the native test (WebKitGTK under Xvfb) the 3D preview was not checked.
- Similar images were tried with 6 photos, their quarters and 400 synthetic pictures in 10 versions each, not with a large real photo library. Real camera JPEGs, very large TIFFs, multi-gigabyte libraries and network drives were not tested.
- Accessibility was not checked with a screen reader.

## Limitations

- Files up to 256 MiB are read into memory once for hashing and parsing; with 4 worker threads this can mean up to about 1 GiB of memory for very large files. Larger files are hashed as a stream; mesh metadata is not read for them.
- Image thumbnails decode the full image (images that need more than 512 MiB when decoded are refused).
- The duplicate check uses the hash stored at the last scan; "Verify contents" hashes the files again.
- Modification time plus size decides whether a file is read again; a file changed without changing either is only noticed after a full rehash (remove and add the library).
- Search is word-prefix based (FTS5); there is no fuzzy matching.
- A file that was moved and edited before the next scan is one missing and one new asset. If a new file took the old name, the old entry stays with that name.
- If a whole library folder was renamed, its files do not count as missing (it could be an unplugged drive), so nothing is joined. Create an empty folder at the old place and rescan; then they are recognised.
- If only one library folder is rescanned, a further copy in another folder is not known yet.
- Copies made while a folder is not scanned look like moved files if the originals are deleted before the next scan.
- Images over 256 MiB, or over 512 MiB when decoded, are not compared and get no colours.

## Security

- No network code; the content security policy allows no remote hosts.
- Library files are opened read-only; parsers run inside `catch_unwind`, so a panic in a parser becomes a per-file error.
- glTF URIs are restricted to relative paths inside the model's folder; data URIs are decoded in memory.
- Source URLs are accepted only with `http://` or `https://` and are never opened by the app.
- No custom cryptography: BLAKE3 (`blake3` crate) is used only for content identity.

## Layout

- `crates/openasset-core`: catalogue (`db.rs`), indexing (`scan.rs`), joining of moved files (`moves.rs`), format parsers (`meta/`), similar images and colours (`similar.rs`), thumbnails and cache (`thumbs.rs`), rasteriser (`raster.rs`) and the command dispatcher used by the CLI and the app (`service.rs`).
- `crates/openasset-cli`: `openasset` command line, including the hidden `ipc` command used by the browser test bridge.
- `app/`: React UI (`src/`), Tauri shell (`src-tauri/`), browser and native tests and the benchmark generator (`e2e/`).

## Build and test

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
cargo check --target x86_64-pc-windows-msvc -p openasset-core -p openasset-cli
cd app && npm ci && npm run typecheck && npm test && npm run build
node e2e/ui.e2e.mjs                       # needs target/debug/openasset (or OPENASSET_BIN); SHOTS=<dir> saves screenshots
npx tauri build --debug --no-bundle         # again after cargo test: it rebuilds the debug app without the bundled UI
xvfb-run -a -s "-screen 0 1280x800x24" node e2e/native.e2e.mjs   # NATIVE_APP=<binary> optional
npm run tauri dev                          # desktop app, Vite port 5221
```

The browser test starts Vite on port 5251 with a dev-only bridge (`/__bridge/call`, active only when `OPENASSET_BRIDGE_DATA` is set) that runs `openasset ipc` for every call. The native test drives the app through WebDriver on port 4542 (native driver on 4543).

## Screenshots

`docs/screenshots/`, all with synthetic files. Browser screenshots (Chromium, from `SHOTS=<dir> node e2e/ui.e2e.mjs`): `openasset-light-1280.png` (grid and inspector), `openasset-duplicates-light-1280.png` (verified duplicate group), `openasset-de-list-light-1280.png` (German, list view, Swiss formats), `openasset-de-dark-similar-1280.png` (Find similar and main colours), `openasset-dark-{1280,1920,2560,3440,3840}.png` (3D preview in the inspector). Native app screenshots from the native test on Linux: `openasset-native-linux-webdriver.png` and `openasset-native-linux-xvfb.png`.

## Dependencies

| Component | Licence |
|---|---|
| rusqlite 0.43, libsqlite3-sys 0.40 (bundled SQLite, public domain) | MIT |
| blake3 1.8 | CC0-1.0 OR Apache-2.0 OR Apache-2.0 WITH LLVM-exception |
| image 0.25 (png, zune-jpeg, image-webp, tiff) | MIT OR Apache-2.0 (tiff: MIT; zune-jpeg: MIT OR Apache-2.0 OR Zlib) |
| kamadak-exif 0.6 | BSD-2-Clause |
| symphonia 0.5 (WAV, MP3, FLAC) | MPL-2.0 |
| gltf 1.4 | MIT OR Apache-2.0 |
| serde, serde_json, base64, clap | MIT OR Apache-2.0 |
| tauri 2.13, tauri-plugin-dialog 2.9, @tauri-apps/api | Apache-2.0 OR MIT |
| React 19, three.js 0.187 | MIT |
| hound 3.5 (tests only), tempfile (tests only) | Apache-2.0; MIT OR Apache-2.0 |
| OpenUI (`incubator/openui`) | Apache-2.0 |

## Licence

Apache-2.0, see `LICENSE`.
