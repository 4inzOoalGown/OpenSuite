# OpenClean (working name)

Finds temporary files, caches, large files and duplicates, and moves what you select into a quarantine you can restore from. Incubating inside OpenSuite; not released.

## Safety rules

- Analysis is read-only. Nothing is selected or changed without an explicit choice and a confirmation.
- Cleaning moves items into OpenClean's quarantine (`<data>/quarantine/<batch>/`, with a `manifest.json`). Nothing is deleted until you delete a batch permanently, which asks again.
- Before an item is moved, its type, size and modified time are checked against the analysis; anything that changed is skipped and reported.
- Never listed or moved: system locations (`/usr`, `/etc`, `/var/lib`, `C:\Windows`, `Program Files`, `ProgramData`, …), credential and key stores (`.ssh`, `.gnupg`, `.aws`, `Microsoft\Credentials`, `Microsoft\Protect`, keyrings, password managers), browser and mail profiles (Chrome, Edge, Brave, Vivaldi, Firefox, Thunderbird, Opera). Symbolic links are never followed or moved.
- Only temporary and cache entries without personal files (documents, pictures, media, keys by extension) are preselected. Large files and duplicates are never preselected.
- Every copy of a duplicate group cannot be removed: at least one copy always stays (checked in the core, not only in the UI).
- Restoring never overwrites: if something exists at the original path again, that item stays in the quarantine.
- Every clean, restore and purge is recorded in `history.jsonl`.
- One operation at a time (`openclean.lock`).
- No registry cleaning, no drivers, no elevated rights.

## What it does

- Temporary folders: top-level entries unchanged for at least N days (default 2), folders aggregated with file count and size
- Cache folders: top-level entries (Linux `~/.cache`, macOS `~/Library/Caches`, Windows crash dumps, shader cache and error reports under `%LOCALAPPDATA%`)
- Large files above a threshold in folders you choose
- Duplicates in folders you choose: size, then SHA-256 of the first 64 KiB, then the full SHA-256; hard links to the same file are not counted as copies
- Exclusions by name pattern or path; estimated savings per category (duplicates count every copy but one; large files count nothing)
- Desktop app: categories, checkbox table, details with duplicate group and hash, "keep oldest" selection, confirmation with warnings, quarantine view with restore and permanent delete, history, German and English, light and dark theme

Not yet: Windows Recycle Bin integration (the own quarantine is used everywhere), browser cache cleaning (profiles are protected as a whole), application-specific cleaners, scheduled runs, cancelling a running clean from the browser test bridge, real Windows runs (CI builds and tests it on Windows; nobody has used it on a real Windows desktop).

Moving into the quarantine is a rename on the same volume. Items on another volume are copied and then removed, which needs free space on the data volume.

## Layout

| Path | |
|---|---|
| `crates/openclean-core` | `analyze`, `protect`, `clean` (quarantine store), `service` with `dispatch` |
| `crates/openclean-cli` | `openclean` binary: `analyze`, `items`, `clean --yes`, `quarantine`, `restore`, `purge --yes`, `history`, hidden `ipc` |
| `app/` | Tauri 2 + React desktop app using OpenUI |

## Build and test

```bash
cargo test --workspace
cd app && npm ci && npm test && npm run build
node e2e/ui.e2e.mjs
npx tauri build
```

All tests use generated fixture folders in a temporary directory; none touch real user data. The browser end-to-end test drives the React UI in Chromium against the real `openclean` binary through `openclean ipc` and checks the files on disk after each step.

## Measured

`openclean analyze` (release build) over a generated tree of 20,000 files (about 1.6 GB) with duplicate and large-file search, warm page cache, 4 vCPU Xeon at 2.30 GHz, Linux 6.18: 706, 749 and 759 ms in three runs, 976 duplicate files in 488 groups found. Cold cache, spinning disks and Windows are not measured.
