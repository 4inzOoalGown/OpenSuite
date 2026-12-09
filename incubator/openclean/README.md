# OpenClean (working name)

Finds temporary files, caches, large files and duplicates, and moves what you select into a quarantine you can restore from. Incubating inside OpenSuite; not released.

## Status

**Not recommended for real personal files yet.** The safety model below is implemented and tested on generated fixtures on Linux, type-checked for Windows and macOS, and unit-tested on Windows in CI. Nobody has run it on a real Windows desktop or on macOS, real cross-volume moves on Windows are unverified, and it has had no human or external review. Two automated reviews by AI agents (sessions 3 and 4) found defects that are fixed with regression tests (see the risk table). No set of checks protects absolutely against data loss: use it only on folders whose contents you can afford to lose.

## Safety model

- Analysis is read-only. Nothing is selected or changed without an explicit choice and a confirmation.
- Preselection is conservative. Only the OS temp folders and a short list of known caches (thumbnails, fontconfig, Mesa shader caches, pip, go-build, Windows crash dumps, D3D shader cache, error reports) are preselected, and only if they hold no personal files and no hard-linked files. Any other cache folder is shown as **application data** and is never preselected, in the core and in the app. Large files and duplicates are never preselected.
- Never listed or moved: system locations (`/usr`, `/etc`, `/var/lib`, `/dev`, `C:\Windows`, `Program Files`, `ProgramData`, …), credential and key stores (`.ssh`, `.gnupg`, `.aws`, `Microsoft\Credentials`, `Microsoft\Protect`, keyrings, password managers), browser and mail profiles, OpenClean's own data and quarantine folders. A folder that contains a protected or excluded entry is not offered as a whole.
- Links, junctions, reparse points and cloud placeholder files (OneDrive "online-only") are never followed, listed or moved. A temp or cache folder that holds one, a special file (pipe, socket, device), an unreadable folder or, on Linux and macOS, an entry owned by another user is not offered as a whole.
- Scope: the analysis records every root it read with its canonical path and its file identity. Before each item is moved, the root is resolved again and must be the same path and the same object; the item must lie inside it after canonicalisation, every part of its relative path must be a plain name, and the canonical path must not be protected. A root or parent replaced by a link or junction is refused, even when it points to identical files.
- Identity: right before the rename, the copy and every removal, the object is checked again: device and inode (volume serial and file index on Windows), file type, and for files size and modified time in nanoseconds. Anything that changed is skipped with a reason.
- Handle-based operations:
  - Linux and macOS: the path to the item's folder is opened one component at a time from `/` with `O_NOFOLLOW|O_DIRECTORY` (`O_PATH` on Linux), and the root component is compared with the recorded identity. The item is checked with `fstatat(AT_SYMLINK_NOFOLLOW)` and renamed with `renameat2(RENAME_NOREPLACE)` (`renameatx_np(RENAME_EXCL)` on macOS), both relative to that folder handle. Files are opened for copying with `O_NOFOLLOW` relative to their folder handle, and the open handle is checked against the expected identity. Removal uses `unlinkat`/`unlinkat(AT_REMOVEDIR)` relative to a folder handle that was itself verified.
  - Windows: each entry is opened without following reparse points; the identity is read from the handle (`GetFileInformationByHandle`, change time from `FileBasicInfo`). Removal is done through that same handle (`FileDispositionInfo`) after the identity check. Rename is `MoveFileExW` without the replace flag, with identity checks before and after.
  - After a rename the moved object is checked again (identity, and that the source folder is still the one that was verified). If it is not the expected object it is renamed back; if that also fails it stays in the quarantine and the entry is marked **attention**.
- Moving to another volume: the item is copied to a partial path while hashed with SHA-256, flushed, re-hashed, and renamed into place. A manifest of the copy (relative path, type, size, SHA-256, link target for every entry) is stored in the journal. Then the source is read again into a fresh manifest and must match the copy file by file; only then is the source removed, entry by entry, children first. Right before each removal the entry is checked again (identity, size, modified and change time). A copy stops if the item is larger than at the analysis.
- Partial failure: if a removal fails partway (permission, lock, read-only, a change), the entries already removed are put back from the verified copy, the item is compared again with the copy, and only if it is whole again is the copy discarded and the item reported as left in place. Otherwise both stay and the entry is marked **attention**.
- Errors: each item that fails is left in place with a reason (permission denied, in use by another program / sharing violation, the file is read-only, read-only file system, changed since the analysis, …). The batch goes on with the next item.
- Transient errors (Windows sharing violation, lock violation and access denied, which antivirus scanners often cause; `EBUSY` elsewhere) are retried 5 times with backoff 25, 50, 100, 200, 400 ms before the item fails.
- Duplicates: before any copy of a group is moved, the copies that stay are checked again (identity, size, time) and re-hashed; if no verified copy would remain, nothing of that group is moved. Each selected copy is re-hashed before it is moved. Hard links to the same file are not counted as copies. A copy also counts as removed when the same path is selected through another category.
- Capacity: the quarantine shows its size, item count, batch count and the free space of its volume (CLI `usage`, the Quarantine view and the status bar of the app). A clean is refused before anything moves if the quarantine would exceed its limit (none by default; set in the app's settings or with `openclean settings --limit-mib`), or if the bytes to copy from other volumes plus the free-space margin (1 GiB by default, `--margin-mib`) exceed the free space. If the free space cannot be measured, copies are refused. The app shows the quarantine size after the move in the confirmation and disables the move above the limit.
- Journal: every batch has a `manifest.json` that is written atomically (temp file, flush, rename, folder flush) before and after every step. Entries move through `pending → copied → moved` and `restoring → restored`. If OpenClean is killed or the machine stops, the next start reconciles every batch and never removes the only valid copy:
  - pending: original only → left in place; quarantine copy only → completed (marked attention if a renamed object does not have the recorded identity); both, and the copy is identical → the copy is discarded; anything else → both kept, **attention**;
  - copied: quarantine copy only → completed; original only → left in place; both → the copy is verified against the recorded digest; if it is damaged or incomplete the original is kept and the entry is marked attention; if the original is covered by the copy file by file it is removed with the same verified removal (put back on failure); otherwise both are kept, **attention**;
  - restoring: a partial restore is discarded and the entry is completed or kept in the quarantine, never overwritten; an identical copy at both places needs an exact two-way match.
- Restoring never overwrites: if something exists at the original path again, that item stays in the quarantine and is reported as a conflict.
- Space is reported separately: selected, moved into the quarantine (same volume and copied from other volumes), the estimate recoverable when the batch is deleted (hard-linked files excluded), and after a permanent delete the free space measured before and after. Moving into the quarantine on the same volume frees nothing until the batch is deleted.
- Every clean, restore, purge and recovery is recorded in `history.jsonl`. One operation at a time (`openclean.lock`). No registry cleaning, no drivers, no elevated rights.

### Residual risks

These windows remain. They are narrow, but they are not closed:

- **Linux and macOS, rename:** between the last `fstatat` and `renameat2`, another process with write access to the item's folder can replace the entry by name. Because the rename is relative to the verified folder handle, only a name inside that folder can be moved, and a link is moved as a link, never followed. The swap is detected afterwards by the identity check and undone; if the undo fails, the object stays in the quarantine marked attention.
- **Linux and macOS, removal after a copy:** POSIX has no unlink by handle. Between the per-entry check (identity, size, modified and change time) and `unlinkat`, an entry can still be replaced or written to. A write through a handle that was open before the comparison is detected if it happens before that check, not if it lands inside the window.
- **Windows, rename:** `MoveFileExW` is path-based. If a parent folder is swapped for a junction between the check and the move, an object from elsewhere can be moved into the quarantine for a moment; the check after the move detects this and moves it back (or keeps it marked attention). Folder listing is path-based too; every entry is opened without following reparse points.
- **Windows, removal:** done through the handle that was checked, so there is no window for a swap; a write between the comparison and the removal is caught by the change-time check.
- Retries cover short locks; a scanner that holds a file longer than about 0.8 s makes that item fail (it is left in place or put back).
- A cross-volume copy keeps contents, the modified time and the Unix permission bits, not ownership, ACLs, extended attributes or alternate data streams. Restoring such an item restores those parts only.
- Network drives, real antivirus products, real locked files on Windows and the protected-path list on a real Windows profile are not tested.

### Risk table

| # | Risk | State | Evidence |
|---|---|---|---|
| 1 | Check-to-rename window: a folder swapped for a link between the check and the rename moved an outside file (session 3 open risk; **confirmed defect**: the old code moved it) | Narrowed: handle-relative rename, identity check after the move with undo; residual window above | `guard.rs` `a_folder_swapped_for_a_link_between_check_and_rename_never_moves_the_outside_file`, `an_item_swapped_during_the_rename_is_put_back`, `a_swapped_object_that_cannot_be_put_back_stays_in_the_quarantine` |
| 2 | Root replaced by a link to another folder with the same file name was accepted (**confirmed defect**) | Fixed: canonical root path and identity recorded and compared | `a_root_replaced_by_a_link_is_refused_even_for_the_same_file`, `a_link_on_the_way_to_an_analysed_location_is_refused` |
| 3 | Folder content compared by totals, not file by file (session 3 open risk; **confirmed defect**: a changed file with equal totals was removed after the copy) | Fixed: file-by-file manifest with SHA-256 and link targets | `a_folder_changed_with_equal_totals_after_the_copy_is_left_in_place`, `a_file_changed_with_equal_size_and_time_after_the_copy_is_left_in_place`, `folders_are_compared_file_by_file_not_by_totals` |
| 4 | Write between the comparison and the removal | Narrowed: per-entry check before each removal, put back from the copy | `a_write_between_the_comparison_and_the_removal_keeps_every_version` |
| 5 | Recovery of a `copied` entry removed the original although the quarantine copy was missing or damaged (**confirmed defect**) | Fixed: the copy is verified against the journal digest first | `recovery_never_removes_the_original_when_the_quarantine_copy_is_missing`, `..._is_damaged` |
| 6 | Recovery of a `pending` entry discarded a quarantine copy that differed from the original (**confirmed defect**) | Fixed: discarded only if identical, otherwise attention | `pending_recovery_keeps_a_copy_that_differs_from_the_original`, `recovery_keeps_every_unique_copy_in_every_state` (19 cases), `recovery_of_a_single_file_in_every_state` |
| 7 | Locked files and permission errors | Per-item reason, item left in place or put back, batch goes on. Linux permission test run as an unprivileged user. Windows sharing-violation test exists but runs only in Windows CI | `a_partial_removal_failure_puts_the_item_back_and_the_batch_goes_on`, `a_removal_refused_at_the_first_entry_leaves_the_item`, `permission_errors_leave_items_in_place_with_a_reason`, `a_file_held_open_without_sharing_is_reported_and_left_in_place` (Windows, **not verified here**) |
| 8 | Antivirus interference, interruptions | Bounded retries; fault injection at the new steps. Real antivirus **not tested** | `transient_errors_are_retried`, `transient_errors_while_copying_are_retried`, `crash.rs` |
| 9 | Unknown application data auto-selected | Never preselected (core and app) | `unknown_application_data_is_never_preselected`, vitest `never preselects application data or personal files, even if marked` |
| 10 | Quarantine fills the disk | Limit and free-space margin, refused before anything moves | `the_quarantine_limit_and_the_free_space_margin_refuse_a_clean`, `the_default_margin_is_kept_free`, CLI test, mock runtime, browser e2e, native GUI |
| 11 | Protected-path list on a real Windows profile; network drives | **Open** | — |

The seven tests marked as confirmed defects were run against the session 3 code (with only two test hooks added) and all seven failed there: `0 passed; 7 failed`.

### Verification

| What | Where | How |
|---|---|---|
| Changed, replaced and re-linked items, protected resolution, duplicate groups, capacity, hard links, no-overwrite rename, restore conflicts, journal reconciliation | Linux, Windows CI | `crates/openclean-core/tests/safety.rs` (22), `clean.rs` (14) |
| Scope and identity, handle-based moves, file-by-file comparison, every journal state with one or both copies, partial failures and rollback, retries, permissions, capacity, preselection | Linux (also as an unprivileged user); Windows CI | `crates/openclean-core/tests/guard.rs` (22 on Linux, 1 more on Windows only) |
| Real cross-device move and restore | Linux only (disk ↔ `/dev/shm` tmpfs) | `safety.rs::real_cross_device_move_and_restore` |
| Process aborted at after-pending, after-rename, mid-copy, after-copied, before-source-removal, mid-source-removal, mid-rollback (with an injected removal failure), after-moved, restore-after-copy, restore-after-rename, and recovered by the next run; a removal failure without a crash; a folder swapped for a link during removal | Linux | `crates/openclean-cli/tests/crash.rs` (6), `--features fault-injection` |
| CLI `usage`, `settings` and a clean refused by the limit | Linux | `crates/openclean-cli/tests/cli.rs` (2) |
| Cross-volume moves on Windows, real locked files and antivirus, power loss, macOS, real Windows desktop | — | **not verified** |

## Quarantine capacity

```
openclean usage
openclean settings --limit-mib 20480 --margin-mib 2048
openclean settings --no-limit
```

`usage` prints the quarantine folder, items, batches, size, free space on its volume, the limit and the margin. The same values are shown in the app's Quarantine view and status bar; "Change limits…" opens the settings with the limit in GB and the margin in MB. A value that cannot be measured is shown as unavailable.

## What it does

- Temporary folders: top-level entries unchanged for at least N days (default 2), folders aggregated with file count and size
- Cache folders: top-level entries (Linux `~/.cache`, macOS `~/Library/Caches`, Windows crash dumps, shader cache and error reports under `%LOCALAPPDATA%`)
- Large files above a threshold in folders you choose
- Duplicates in folders you choose: size, then SHA-256 of the first 64 KiB, then the full SHA-256; hard links to the same file are not counted as copies
- Exclusions by name pattern or path; estimated savings per category (duplicates count every copy but one; large files and hard-linked files count nothing)
- Desktop app: categories, checkbox table, details with duplicate group and hash, "keep oldest" selection, confirmation with warnings and the quarantine size after the move, quarantine view with size, item count, free space, limit and margin, restore and permanent delete, history, German and English, light and dark theme

Not yet: Windows Recycle Bin integration (the own quarantine is used everywhere), browser cache cleaning (profiles are protected as a whole), application-specific cleaners, scheduled runs, cancelling a running clean from the browser test bridge, real Windows runs (CI builds and tests it on Windows; nobody has used it on a real Windows desktop).

## Layout

| Path | |
|---|---|
| `crates/openclean-core` | `analyze`, `protect`, `clean` (quarantine store and journal), `tree` (handle-based walk, copy, manifest, verified removal), `fsx`, `service` with `dispatch` |
| `crates/openclean-cli` | `openclean` binary: `analyze`, `items`, `clean --yes`, `quarantine`, `usage`, `settings`, `restore`, `purge --yes`, `history`, hidden `ipc` |
| `app/` | Tauri 2 + React desktop app using OpenUI |

## Build and test

```bash
cargo test -j 2
cargo test -j 2 -p openclean-cli --features fault-injection
cargo test -j 2 -p openclean-app
cargo clippy -j 2 --workspace --all-targets -- -D warnings
cargo check -j 2 --target x86_64-pc-windows-msvc -p openclean-core -p openclean-cli -p openclean-app
cd app && npm ci && npm test && npm run build
node e2e/ui.e2e.mjs
npx tauri build --debug --no-bundle
xvfb-run -a -s "-screen 0 1280x800x24" node e2e/native.e2e.mjs
```

`cargo test -p openclean-app` builds `target/debug/openclean-app` without the embedded frontend; run `npx tauri build --debug --no-bundle` again before the native test.

The permission test in `guard.rs` returns early when run as root. To run it as an unprivileged user on Linux: `setpriv --reuid=65534 --regid=65534 --clear-groups target/debug/deps/guard-<hash>`.

All tests use generated fixture folders in a temporary directory; none touch real user data. The browser end-to-end test drives the React UI in Chromium against the real `openclean` binary through `openclean ipc` and checks the files on disk after each step. The native test drives the built app through WebDriver (WebKitWebDriver on Linux, port 4520) and checks the files on disk.

## Screenshots

Browser screenshots (Chromium, generated fixtures) in `docs/screenshots/`: `openclean-light-1280.png`, `openclean-dark-{1280,1920,2560,3440,3840}.png`, `openclean-quarantine-light-1280.png` (quarantine usage), `openclean-settings-light-1280.png` (limit and margin), `openclean-limit-light-1280.png` (move refused above the limit). Native app screenshots on Linux: `openclean-native-linux-webdriver.png` and `openclean-native-linux-xvfb.png` (X screen grab after the limit check; it still shows the confirmation although the test had already found it closed in the page).

## Measured

`openclean analyze` (release build) over a generated tree of 20,000 files (about 1.6 GB) with duplicate and large-file search, warm page cache, 4 vCPU Xeon at 2.30 GHz, Linux 6.18: 706, 749 and 759 ms in three runs, 976 duplicate files in 488 groups found. Cold cache, spinning disks and Windows are not measured.

Verified cross-volume move (release build, same machine, shared with other jobs, load average about 2.2): 20 temp folders with 4,000 files (195.3 MiB of random data) from the disk into a quarantine on `/dev/shm`, each copied, hashed, re-hashed, compared file by file with the source and removed entry by entry; then restored to the disk. Three runs: clean 791, 1,696 and 4,391 ms; restore 2,196, 2,668 and 2,024 ms. The spread comes from the shared machine; these are single measurements, not a benchmark suite.
