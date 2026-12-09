# OpenRecover (working name)

Recovers files from a disk image file by signature carving: it finds file headers in the raw bytes, works out where each file ends, and copies it into a new folder with a SHA-256 hash and a manifest. Incubating inside OpenSuite; not released. Command line plus a desktop app (Tauri 2 + React).

## Status

**MVP, not recommended for real recovery work yet.** The carving engine and the safety rules below are implemented and tested on generated images on Linux. The core is type-checked for Windows but has not run there. It has not been used on images of real cameras, phones or disks, and it has had no independent review. If the data matters, work on a copy of the image and keep the original untouched.

## Safety model

- **The source is only read.** The image is opened with `File::open` (read-only) and read with positional reads (`pread` / `seek_read`). No code path opens the source for writing.
- **Image files only.** Only regular files are accepted (for example `.img`, `.dd`, `.raw`, `.bin`). Raw devices are refused with the message "… is a raw device. OpenRecover only reads disk image files. Make an image first with a separate tool (for example ddrescue or dd), then open the image file.": paths under `/dev/`, `/proc/`, `/sys/`, `\\.\…` (`\\.\PhysicalDrive0`, `\\.\C:`), `//./…`, `\\?\` paths that are not `\\?\X:\…` or `\\?\UNC\…`, block and character devices, and links that resolve to one. The check runs on the path, again on the canonical path, and once more on the opened handle.
- **Output folder.** It must exist, be a folder, not be the image itself, and be writable. Each run creates a new subfolder `recovered-YYYYMMDD-HHMMSS` (UTC; `-2`, `-3`, … if it exists), so earlier runs are never touched.
- **Never overwrite.** Each file is written to `<name>.part` (`create_new`), synced, and then moved to its final name without replacing anything (hard link plus removal of the `.part`; where hard links are not supported, the final name is first reserved with `create_new` and the `.part` renamed onto that reservation). If the final name exists, the file is refused. Recovered files are named `<offset as 12 hex digits>.<ext>`, for example `00000001118e.jpg`.
- **No partial files.** On cancel, error or a full disk, the `.part` of the file being written is deleted. Files finished before that point stay and are listed in the manifest.
- **Free space.** Before the run and before every file, the free space of the output folder is checked; a file is only written if its size plus a 64 MiB margin is free. Otherwise the run stops with "not enough free space in the output folder: … needed (including a 64.0 MiB safety margin), … available".
- **Hashes and manifest.** Every recovered file is hashed with SHA-256 (the `sha2` crate) while it is copied. `manifest.json` and `manifest.csv` list offset, length, type, status, how the end was found, SHA-256 and the file name; the JSON also has the source, the options, the outcome and timings. Runs are recorded in `history.jsonl` in the app data folder.
- **One run at a time** in the desktop app.

## Carving

The image is read in 8 MiB chunks; each read carries 64 bytes more, so a header that crosses a chunk boundary is found (and a header is only taken from the chunk where it starts). Memory use does not depend on the image size (12 MiB peak RSS on a 2 GiB image, see below). For every header a quick plausibility check on the header fields runs first; only then the format parser reads on from the image.

| Type | Header | End and validation |
|---|---|---|
| JPEG | `FF D8 FF` | Marker walk: segment lengths, valid marker codes, entropy-coded data with byte stuffing and restart markers, up to `FF D9`. Any invalid marker ends the file as truncated. |
| PNG | signature + `IHDR` | Chunk walk with CRC-32 check of every chunk, up to `IEND`. A CRC mismatch ends the file as truncated. |
| GIF | `GIF87a` / `GIF89a` | Block walk (colour tables, extensions, image descriptors, LZW sub-blocks) up to the `3B` trailer. |
| PDF | `%PDF-x.y` | Last `%%EOF` within the maximum size and before the next `%PDF-` header. Complete only if the `startxref` offset points to `xref` or an `n n obj` inside the carved data. |
| ZIP | `PK 03 04` | End of central directory record whose offsets match this start, then every central directory entry must point to a matching local header. Without such a record the local headers are walked as far as possible. ZIP64 is not supported. |
| BMP | `BM` | Size field, sanity-checked (reserved fields, header size, planes, bits per pixel, compression, dimensions, pixel offset). |
| WAV/RIFF | `RIFF` + `WAVE` / `AVI ` / `WEBP` | Size field; the chunk walk must fill the declared size exactly (WAVE needs `fmt ` before `data`). |

**Status.** `complete` means the end marker was found and the structure walk passed (or, for BMP and WAV/RIFF, the header is consistent and the declared length is present). Everything else is `truncated` (shown as "Truncated / unverified"). Complete does **not** prove the content is undamaged: the app and README say so.

**How the end was found** (`end` in the manifest): `footer` (end marker or structure end), `length_field`, `max_size` (per-type cap reached), `end_of_image`, `invalid_data` (the structure broke; the valid part is written), `next_header` (PDF only: the next PDF started first).

**Per-type maximum size** (configurable in the app and with `--max-size`): JPEG 64 MiB, PNG 64 MiB, GIF 32 MiB, PDF 128 MiB, ZIP 256 MiB, BMP 128 MiB, WAV/RIFF 512 MiB.

**Overlaps.** Bytes of a complete file (and the validated part of a broken JPEG/PNG/GIF/ZIP) are not searched again, so EXIF thumbnails inside a complete JPEG and the members of a complete ZIP are not reported twice. Inside a file that was cut at its maximum size they are reported.

The parsers were written for this project from the public format descriptions; no third-party carving code is used.

## Verification

| What | Where | How |
|---|---|---|
| Every type recovered with exact length, hash and end; headers split across chunk boundaries (4 KiB chunks, signatures crossing the boundary at 1 to 7 bytes); files at image start and end | Linux | `crates/openrecover-core/tests/carving.rs` |
| Truncated files (cut by image end, broken CRC, no `%%EOF` within the cap); declared size beyond the image; 13 false-positive headers in 4 MiB of random data produce nothing; fragmented JPEG, PNG, ZIP, PDF and GIF (20 KB of random data inserted) are never reported complete; thumbnails and ZIP members not reported twice; type selection and caps; PDF end before the next PDF | Linux | `carving.rs` (10 tests) |
| Source unchanged (SHA-256, mtime and size before and after, source set to mode 0444), no overwrite (`write_new`, `copy_out`, `finalize` on an existing name; two runs into the same folder), cancel during a copy and in the middle of a 6 MiB copy leaves no `.part` and only fully listed files, cancel before scanning, free space below the margin refused before anything is written, free space running out mid-run stops cleanly with a manifest, raw device paths (`/dev/sda`, `/dev/null`, `\\.\PhysicalDrive0`, `//./PhysicalDrive1`, `\\.\C:`, `\\?\GLOBALROOT\…`, a link to `/dev/null`) refused, output folder checks, manifest JSON and CSV contents, service commands (history, load, hex preview, thumbnail), offsets beyond 4 GiB in a sparse 4 GiB+ image | Linux | `crates/openrecover-core/tests/safety.rs` (11 tests) |
| CLI: scan, JSON output, history, raw devices refused, unknown type, simulated full disk (`--fake-free-space`), `ipc` with cancel through stdin on a 3 GiB sparse image | Linux | `crates/openrecover-cli/tests/cli.rs` (4) |
| Tauri commands on the mock runtime: recovery, history, preview, thumbnail, device and output refusal, no space, stale cancel | Linux | `app/src-tauri/tests/commands.rs` (4) |
| Whole UI in Chromium through the CLI bridge: refusal of `/dev/sda`, recovery of a 1.2 MiB image with a real JPEG (from a canvas), PNG, GIF, PDF, ZIP, BMP, WAV and a cut PNG, every hash checked on disk, filters, hex preview, thumbnails decoded by the browser, history, cancel of a 40 GiB sparse image, image unchanged, German and dark theme, no overflow at 1280×720, 1920×1080, 2560×1440, 3440×1440, 3840×2160, no console errors | Linux, Chromium | `app/e2e/ui.e2e.mjs` (16) |
| Native app through WebDriver (WebKitGTK): Tauri IPC, raw device refusal, recovery, hashes on disk, history in `OPENRECOVER_DATA`, hex preview, PNG thumbnail, image unchanged | Linux, Xvfb | `app/e2e/native.e2e.mjs` (5) |
| Windows | — | `cargo check --target x86_64-pc-windows-msvc -p openrecover-core` only |

### Results on 2026-12-09 (cloud VM, Linux 6.18, 4 vCPU Xeon 2.30 GHz, rustc 1.97.0, Node 22.23, Playwright 1.63.0)

| Command | Result |
|---|---|
| `cargo test --workspace` | core unit 1, carving 10, safety 11, CLI 4, Tauri mock runtime 4: 30 passed |
| `cargo clippy --workspace --all-targets -- -D warnings` | no warnings |
| `cargo fmt --check` | clean |
| `cargo check --target x86_64-pc-windows-msvc -p openrecover-core` | passed (type check only; also `-p openrecover-cli` and clippy for core on that target) |
| `npm install`, `npm run typecheck`, `npm test`, `npm run build` | passed; vitest 14 tests |
| `node e2e/ui.e2e.mjs` | 16 passed, 0 failed |
| `npx tauri build --debug --no-bundle` then `xvfb-run -a -s "-screen 0 1280x800x24" node e2e/native.e2e.mjs` | built; 5 passed, 0 failed |

### Measured throughput

Release build, `openrecover scan` on a generated 2 GiB image (32 blocks of 64 MiB, each random bytes plus the 1.2 MiB e2e fixture with 8 embedded files), output on the same virtio disk, every file fsynced:

| Run | Time | Throughput | Found |
|---|---|---|---|
| Cold page cache (`echo 3 > /proc/sys/vm/drop_caches` before; buff/cache fell from 772 to 397 MB) | 3.1 s | 654.5 MiB/s | 256 files, 224 complete, 32 truncated |
| Warm cache, run 2 | 2.2 s | 930.5 MiB/s | same |
| Warm cache, run 3 | 2.2 s | 919.6 MiB/s | same |

Peak RSS 12 MiB in all three runs. 256 = 32 × 8 placed files, so the 2 GiB of random data produced no false positives in this run. The image was deleted afterwards. "Cold" is cold for this VM's page cache; the virtual disk may be cached by the host, so this is not the speed of a physical disk. Spinning disks, USB media, real camera cards and Windows were not measured.

## Not verified

- Real images of SD cards, phones, USB sticks or disks; real JPEGs from cameras with large EXIF or MPF blocks; progressive JPEGs (handled by the marker walk, not tested); real ZIP-based documents (DOCX, XLSX, JAR are reported as `.zip`).
- Windows: not run at all, only type-checked. The no-overwrite finalisation (hard link, or reservation plus rename) and the free-space query (`fs4`) are untested there, as are FAT/exFAT output drives where hard links fail.
- The "not writable" output check is only tested when not running as root; this VM runs as root, so that branch did not run.
- Fragmentation detection is structural. A fragment gap that happens to keep the structure valid (for example zeros inside JPEG scan data, or any gap inside BMP pixels or WAV samples) is not detected, and such a file is still reported complete. GIF detection is probabilistic.
- Power loss during a run (a `.part` file can remain after a crash or kill; the CLI handles Ctrl+C as cancel).
- Images larger than 4 GiB were tested only as sparse files; the 2 GiB benchmark is the largest real-data run.

Not implemented yet: raw devices (by design in this MVP), live result rows during the scan (the table fills when the scan ends; progress shows the count), ZIP64, other formats (MP4/MOV, HEIC, DOCX detection, RAW photo formats), file system aware recovery, opening the output folder from the app.

## Layout

| Path | |
|---|---|
| `crates/openrecover-core` | `source` (read-only access, device refusal), `formats` (signatures and parsers), `carve` (scan engine), `output` (no-overwrite writer, free space), `manifest`, `history`, `service` with `dispatch` |
| `crates/openrecover-cli` | `openrecover` binary: `scan IMAGE --out DIR [--types jpeg,png,…] [--max-size jpeg=16M] [--json]`, `history`, hidden `ipc <cmd> <json>` |
| `app/` | Tauri 2 + React 19 desktop app with OpenUI (`incubator/openui`) |

## Build and test

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --check
cargo check --target x86_64-pc-windows-msvc -p openrecover-core
cd app && npm ci && npm run typecheck && npm test && npm run build
node e2e/ui.e2e.mjs                       # needs target/debug/openrecover; SHOTS=<dir> saves screenshots
npx tauri build --debug --no-bundle
xvfb-run -a -s "-screen 0 1280x800x24" node e2e/native.e2e.mjs   # NATIVE_APP=<binary>, OPENRECOVER_DATA=<dir> optional
npm run tauri dev                          # desktop app, Vite port 5179
```

The browser test starts Vite on port 5196 with a dev-only bridge (`/__bridge/<cmd>`, active only when `OPENRECOVER_BRIDGE_DATA` is set) that runs `openrecover ipc` for every call. All tests use generated images in temporary folders and delete them afterwards (`KEEP=1` keeps them).

## Screenshots

`docs/screenshots/` (generated fixture data): `openrecover-light-1280.png` (English), `openrecover-dark-{1280,1920,2560,3440,3840}.png` and `openrecover-settings-de.png` (German, dark) from `SHOTS=../docs/screenshots node e2e/ui.e2e.mjs`; `openrecover-native-linux-webdriver.png` and `openrecover-native-linux-xvfb.png` from the native test.

## Licence

Apache-2.0, see `LICENSE`.
