# OpenClean (working name)

Finds temporary files, caches, large files and duplicates, and moves what you select into a quarantine you can restore from. Incubating inside OpenSuite; not released.

## Status

**Not recommended for real personal files yet.** The safety model below is implemented and tested on generated fixtures on Linux, and type-checked and unit-tested on Windows in CI. Nobody has run it on a real Windows desktop, real cross-volume moves on Windows are unverified, and it has had no human or external review: one automated code review by an AI agent (session 3) found two high and four medium issues, which are fixed with regression tests. Use it only on folders whose contents you can afford to lose.

## Safety model

- Analysis is read-only. Nothing is selected or changed without an explicit choice and a confirmation.
- Preselection is conservative. Only the OS temp folders and a short list of known caches (thumbnails, fontconfig, Mesa shader caches, pip, go-build, Windows crash dumps, D3D shader cache, error reports) are preselected, and only if they hold no personal files and no hard-linked files. Any other cache folder is shown as **application data** and is never preselected. Large files and duplicates are never preselected.
- Never listed or moved: system locations (`/usr`, `/etc`, `/var/lib`, `C:\Windows`, `Program Files`, `ProgramData`, …), credential and key stores (`.ssh`, `.gnupg`, `.aws`, `Microsoft\Credentials`, `Microsoft\Protect`, keyrings, password managers), browser and mail profiles, OpenClean's own data and quarantine folders. A folder that contains a protected or excluded entry is not offered as a whole. Roots are checked again after resolving links, so a scope that points into a protected place through a link is skipped.
- Links, junctions, reparse points and cloud placeholder files (OneDrive "online-only") are never followed, listed or moved. A temp or cache folder that holds one, a special file (pipe, socket, device), an unreadable folder or, on Linux and macOS, an entry owned by another user is not offered as a whole; entries owned by another user are not offered at all.
- Before each item is moved it is checked again against the analysis:
  - it is still inside the analysed location after resolving every parent (a parent folder replaced by a link or junction is refused);
  - it is not protected after resolution;
  - it is not a link, junction or placeholder now;
  - its file identity (device and inode, or volume serial and file index on Windows) is the same;
  - for files, the size and modified time (nanoseconds) are the same; for folders, the total size, file count and newest modified time are the same.
  Anything that fails is skipped with a reason.
- Duplicates: before any copy of a group is moved, the copies that stay are checked again (identity, size, time) and re-hashed; if no verified copy would remain, nothing of that group is moved. Each selected copy is re-hashed before it is moved. Hard links to the same file are not counted as copies. A copy also counts as removed when the same path is selected through another category (a large file, or a temp folder that contains it).
- Moving: on the same volume an item is renamed without overwriting (`renameat2(RENAME_NOREPLACE)` on Linux, `renamex_np(RENAME_EXCL)` on macOS, `MoveFileExW` without the replace flag on Windows). On another volume it is copied to a partial path while hashed with SHA-256, flushed, re-hashed, renamed into place, the source is checked again, and only then removed with a removal that never follows links, even if a folder inside is swapped for a link while it runs. A copy stops if the item is larger than at the analysis.
- Capacity: a cross-volume copy needs the item size plus 64 MiB free on the data volume; otherwise the item is skipped.
- Journal: every batch has a `manifest.json` that is written atomically (temp file, flush, rename, folder flush) before and after every step. Entries move through `pending → copied → moved` and `restoring → restored`. If OpenClean is killed or the machine stops, the next start reconciles every batch:
  - pending: a partial copy is discarded; if the original is still in place it is rolled back;
  - copied: if the original still matches the verified copy it is removed and the entry completes; if it changed, both are kept and the entry is marked **attention**;
  - restoring: a partial restore is discarded and the entry is completed or kept in the quarantine, never overwritten.
- Restoring never overwrites: if something exists at the original path again, that item stays in the quarantine and is reported as a conflict.
- Space is reported separately: selected, moved into the quarantine (same volume and copied from other volumes), the estimate recoverable when the batch is deleted (hard-linked files excluded), and after a permanent delete the free space measured before and after. Moving into the quarantine on the same volume frees nothing until the batch is deleted.
- Every clean, restore, purge and recovery is recorded in `history.jsonl`. One operation at a time (`openclean.lock`). No registry cleaning, no drivers, no elevated rights.

### Residual risks

- A short time-of-check to time-of-use window remains between the final check of an item and the rename. Closing it fully needs handle-relative operations (`openat`/`renameat`, `NtSetInformationFile` with a directory handle), which are not implemented.
- The check of folder contents compares totals (size, count, newest time), not every file. A change that keeps all three identical is not detected.
- A cross-volume copy keeps contents and the modified time, not ownership, ACLs, extended attributes or alternate data streams. Restoring such an item restores the contents only.
- Files held open by other programs, antivirus locks and network drives are not tested.

### Verification

| What | Where | How |
|---|---|---|
| Changed, replaced and re-linked items, protected resolution, duplicate groups changed after analysis, capacity, hard links, no-overwrite rename, restore conflicts, journal reconciliation | Linux, Windows CI | `crates/openclean-core/tests/safety.rs` (22), `clean.rs` (14) |
| Real cross-device move and restore | Linux only (`/dev/shm` tmpfs to the disk) | `safety.rs::real_cross_device_move_and_restore` |
| Termination at 10 points (rename, copy, mid-copy, after copy, mid source removal, restore) with the process aborted and recovered by the next run; a folder swapped for a link during removal | Linux | `crates/openclean-cli/tests/crash.rs`, `--features fault-injection` |
| Cross-volume moves on Windows, power loss, real Windows desktop | — | **not verified** |

## What it does

- Temporary folders: top-level entries unchanged for at least N days (default 2), folders aggregated with file count and size
- Cache folders: top-level entries (Linux `~/.cache`, macOS `~/Library/Caches`, Windows crash dumps, shader cache and error reports under `%LOCALAPPDATA%`)
- Large files above a threshold in folders you choose
- Duplicates in folders you choose: size, then SHA-256 of the first 64 KiB, then the full SHA-256; hard links to the same file are not counted as copies
- Exclusions by name pattern or path; estimated savings per category (duplicates count every copy but one; large files and hard-linked files count nothing)
- Desktop app: categories, checkbox table, details with duplicate group and hash, "keep oldest" selection, confirmation with warnings, quarantine view with restore and permanent delete, history, German and English, light and dark theme

Not yet: Windows Recycle Bin integration (the own quarantine is used everywhere), browser cache cleaning (profiles are protected as a whole), application-specific cleaners, scheduled runs, cancelling a running clean from the browser test bridge, real Windows runs (CI builds and tests it on Windows; nobody has used it on a real Windows desktop).

## Layout

| Path | |
|---|---|
| `crates/openclean-core` | `analyze`, `protect`, `clean` (quarantine store), `service` with `dispatch` |
| `crates/openclean-cli` | `openclean` binary: `analyze`, `items`, `clean --yes`, `quarantine`, `restore`, `purge --yes`, `history`, hidden `ipc` |
| `app/` | Tauri 2 + React desktop app using OpenUI |

## Build and test

```bash
cargo test --workspace
cargo test -p openclean-cli --features fault-injection
cd app && npm ci && npm test && npm run build
node e2e/ui.e2e.mjs
npx tauri build
```

All tests use generated fixture folders in a temporary directory; none touch real user data. The browser end-to-end test drives the React UI in Chromium against the real `openclean` binary through `openclean ipc` and checks the files on disk after each step.

## Measured

`openclean analyze` (release build) over a generated tree of 20,000 files (about 1.6 GB) with duplicate and large-file search, warm page cache, 4 vCPU Xeon at 2.30 GHz, Linux 6.18: 706, 749 and 759 ms in three runs, 976 duplicate files in 488 groups found. Cold cache, spinning disks and Windows are not measured.
