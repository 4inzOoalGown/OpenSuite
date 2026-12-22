# OpenClean (working name)

Finds temporary files, caches, large files and duplicates, and moves what you select into a quarantine you can restore from. Incubating inside OpenSuite; not released.

## Status

**Not recommended for real personal files yet.** The safety model below is implemented and tested on generated fixtures on Linux, type-checked for Windows and macOS, and unit-tested on Windows in CI. Nobody has run it on a real Windows desktop or on macOS, real cross-volume moves on Windows are unverified, and it has had no human or external review. Two automated reviews by AI agents (sessions 3 and 4) found defects that are fixed with regression tests; session 5 worked on the residual file-system defects from the owner's list (see the risk table). The new Windows rename by handle is type-checked here and runs only in Windows CI. No set of checks protects absolutely against data loss: use it only on folders whose contents you can afford to lose.

## Safety model

- Analysis is read-only. Nothing is selected or changed without an explicit choice and a confirmation.
- Preselection is conservative. Only the OS temp folders and a short list of known caches (thumbnails, fontconfig, Mesa shader caches, pip, go-build, Windows crash dumps, D3D shader cache, error reports) are preselected, and only if they hold no personal files and no hard-linked files. Any other cache folder is shown as **application data** and is never preselected, in the core and in the app. Large files and duplicates are never preselected.
- Never listed or moved: system locations (`/usr`, `/etc`, `/var/lib`, `/dev`, `C:\Windows`, `Program Files`, `ProgramData`, …), credential and key stores (`.ssh`, `.gnupg`, `.aws`, `Microsoft\Credentials`, `Microsoft\Protect`, keyrings, password managers), browser and mail profiles, OpenClean's own data and quarantine folders. A folder that contains a protected or excluded entry is not offered as a whole. Each entry is checked both under the root as given and under the root's canonical path, so a root given through a link or, on Windows, an 8.3 short name (`C:\Users\RUNNER~1\…`) cannot hide a protected folder.
- Links, junctions, reparse points and cloud placeholder files (OneDrive "online-only") are never followed, listed or moved. A temp or cache folder that holds one, a special file (pipe, socket, device), an unreadable folder or, on Linux and macOS, an entry owned by another user is not offered as a whole.
- Scope: the analysis records every root it read with its canonical path and its file identity. Before each item is moved, the root is resolved again and must be the same path and the same object; the item must lie inside it after canonicalisation, every part of its relative path must be a plain name, and the canonical path must not be protected. A root or parent replaced by a link or junction is refused, even when it points to identical files.
- Identity: right before the rename, the copy and every removal, the object is checked again: device and inode (volume serial and file index on Windows), file type, and for files size and modified time in nanoseconds. Anything that changed is skipped with a reason.
- Handle-based operations:
  - Linux and macOS: the path to the item's folder is opened one component at a time from `/` with `O_NOFOLLOW|O_DIRECTORY` (`O_PATH` on Linux), and the root component is compared with the recorded identity. The item is checked with `fstatat(AT_SYMLINK_NOFOLLOW)` and renamed with `renameat2(RENAME_NOREPLACE)` (`renameatx_np(RENAME_EXCL)` on macOS), both relative to that folder handle. Files are opened for copying with `O_NOFOLLOW` relative to their folder handle, and the open handle is checked against the expected identity. Removal uses `unlinkat`/`unlinkat(AT_REMOVEDIR)` relative to a folder handle that was itself verified.
  - Windows: each entry is opened without following reparse points; the identity is read from the handle (`GetFileInformationByHandle`, change time from `FileBasicInfo`). Removal is done through that same handle (`FileDispositionInfo`) after the identity check. Rename is done through the handle as well: the item is opened with `FILE_FLAG_OPEN_REPARSE_POINT` and `DELETE` access, its identity is checked on that handle, the destination folder is opened, must be a folder that is not a reparse point and must have the expected identity, and the item is renamed with `NtSetInformationFile` (`FileRenameInformationEx`, otherwise `FileRenameInformation`) with `RootDirectory` set to the destination folder handle and no replace flag. If the volume supports neither, the move is refused with "this volume does not support moving an opened file by its handle; nothing was moved". There is no path-based fallback; `MoveFileExW` is no longer used.
  - After a rename the moved object is checked again (identity, and that the source folder is still the one that was verified). If it is not the expected object it is renamed back; if that also fails it stays in the quarantine and the entry is marked **attention**.
- Moving to another volume: the item is copied to a partial path while hashed with SHA-256, flushed, re-hashed, and renamed into place. A manifest of the copy (relative path, type, size, SHA-256, link target for every entry) is stored in the journal. A copy stops if the item is larger than at the analysis. Removing the source:
  - Linux and macOS: the journal entry is marked `removing` and flushed. A new private folder `.openclean-removing-<batch>-<n>` (mode 0700, checked to be the created object, owned by the user, no group or other access) is created next to the item with `mkdirat`, and the item is renamed into it relative to the verified parent handle, with its identity checked right before. In that folder the item is read again into a fresh manifest; it must match the copy file by file and the top object must still have the analysed identity. Only then is it removed entry by entry, children first, with `unlinkat` relative to verified folder handles, each entry checked (`fstatat`: identity, size, modified and change time) right before its `unlinkat`. On any mismatch the item is moved back to its place and the copy is discarded ("changed while it was copied … left in place"). Finally the empty private folder is removed.
  - Windows: the item is compared in place and removed through the checked handles as before.
- Partial failure: if a removal fails partway (permission, lock, read-only, a change), the entries already removed are put back from the verified copy, the item is compared again with the copy, and only if it is whole again is the copy discarded and the item reported as left in place. Otherwise both stay and the entry is marked **attention**.
- Errors: each item that fails is left in place with a reason (permission denied, in use by another program / sharing violation, the file is read-only, read-only file system, changed since the analysis, …). The batch goes on with the next item.
- Locked files: on Linux, `/proc/locks` is read before the move; an item whose inode, or the inode of any file inside it, holds a `flock`, POSIX or OFD lock is left in place ("in use: another program holds a lock on it or on a file inside it"). Locks are matched by inode number only, so an unrelated file with the same inode number on another volume also keeps an item in place. On macOS advisory locks are not detected. On Windows, a file opened by another program without `FILE_SHARE_DELETE` makes the handle open or the rename fail with a sharing violation; this is retried and then reported and left in place. Byte-range locks (`LockFileEx`) do not block a rename and are not detected: such a file is moved, and the program keeps its handle to the file in the quarantine.
- File systems: every analysed root records its volume (Linux `statfs` type and `statvfs` read-only flag, macOS `statfs` type name, `MNT_LOCAL` and `MNT_RDONLY`, Windows `GetDriveTypeW` and `FILE_READ_ONLY_VOLUME`). NFS, SMB/CIFS, AFS, Ceph, 9p, Lustre, GPFS and Windows network drives are **network**; FUSE is **user-space**; an unrecognised type is **unknown**. Items on these are not recommended, and a clean is refused before anything moves unless the user confirms explicitly (CLI `clean --allow-network`, a checkbox in the app's confirmation; IPC `confirm.network`). The same applies to the quarantine folder itself. A read-only quarantine is refused; items on a read-only volume are reported and left. When the quarantine volume does not tell upper and lower case apart (tested by creating a probe file), a folder that holds names differing only in case is not copied there and is reported.
- Quarantine verification: on demand (CLI `verify [batch]`, the app's "Verify" button) and before every permanent delete, each entry is checked against its record: copied entries are re-hashed against the SHA-256 manifest of the verified copy; renamed entries are compared with a metadata digest taken right after the move (names, types, sizes, modified times, file identities, link targets) and, for files with a recorded hash, re-hashed. A permanent delete is refused if any entry changed ("… no longer match their record and nothing was deleted"); the user can delete anyway with `purge --even-if-changed` or a second confirmation in the app. Entries without a record (older batches) are counted as unverifiable.
- Transient errors (Windows sharing violation, lock violation and access denied, which antivirus scanners often cause; `EBUSY` elsewhere) are retried 5 times with backoff 25, 50, 100, 200, 400 ms before the item fails.
- Duplicates: before any copy of a group is moved, the copies that stay are checked again (identity, size, time) and re-hashed; if no verified copy would remain, nothing of that group is moved. Each selected copy is re-hashed before it is moved. Hard links to the same file are not counted as copies. A copy also counts as removed when the same path is selected through another category.
- Capacity: the quarantine shows its size, item count, batch count and the free space of its volume (CLI `usage`, the Quarantine view and the status bar of the app). A clean is refused before anything moves if the quarantine would exceed its limit (none by default; set in the app's settings or with `openclean settings --limit-mib`), or if the bytes to copy from other volumes plus the free-space margin (1 GiB by default, `--margin-mib`) exceed the free space. If the free space cannot be measured, copies are refused. The app shows the quarantine size after the move in the confirmation and disables the move above the limit.
- Journal: every batch has a `manifest.json` that is written atomically (temp file, flush, rename, folder flush) before and after every step. Entries move through `pending → copied → moved` and `restoring → restored`. If OpenClean is killed or the machine stops, the next start reconciles every batch and never removes the only valid copy:
  - pending: original only → left in place; quarantine copy only → completed (marked attention if a renamed object does not have the recorded identity); both, and the copy is identical → the copy is discarded; anything else → both kept, **attention**;
  - copied: quarantine copy only → completed; original only → left in place; both → the copy is verified against the recorded digest; if it is damaged or incomplete the original is kept and the entry is marked attention; if the original is covered by the copy file by file it is removed with the same verified removal (put back on failure); otherwise both are kept, **attention**;
  - restoring: a partial restore is discarded and the entry is completed or kept in the quarantine, never overwritten; an identical copy at both places needs an exact two-way match.
  - removing (Linux and macOS): an item left in its private folder is moved back to its place, compared with the copy, and the copy is discarded only if it matches; otherwise both stay.
- Restore journal: before a restore starts, the list of entries to restore is written into the batch manifest and flushed; after each entry its restored location (identity, size, modified time, parent folder identity) is recorded. If the restore is interrupted, the next start reports it (CLI note on stderr with both commands, a banner in the app with "Resume restore" and "Undo restore"). Resume (`openclean restore <batch>`) finishes it; undo (`openclean restore <batch> --rollback`) moves the restored items back into the quarantine with the same checks as a clean, but only items whose parent folder, identity, size and time still match the record; an item changed after the restore stays where it is. A permanent delete is refused while a restore is unfinished.
- Restoring never overwrites: if something exists at the original path again, that item stays in the quarantine and is reported as a conflict.
- Space is reported separately: selected, moved into the quarantine (same volume and copied from other volumes), the estimate recoverable when the batch is deleted (hard-linked files excluded), and after a permanent delete the free space measured before and after. Moving into the quarantine on the same volume frees nothing until the batch is deleted.
- Every clean, restore, purge and recovery is recorded in `history.jsonl`. One operation at a time (`openclean.lock`). No registry cleaning, no drivers, no elevated rights.

### Residual risks

These windows remain. They are narrow, but they are not closed:

- **Linux and macOS, rename:** between the last `fstatat` and `renameat2`, another process with write access to the item's folder can replace the entry by name. Because the rename is relative to the verified folder handle, only a name inside that folder can be moved, and a link is moved as a link, never followed. The swap is detected afterwards by the identity check and undone; if the undo fails, the object stays in the quarantine marked attention.
- **Linux and macOS, removal after a copy:** POSIX has no unlink by handle. The item is first moved into a private 0700 folder, so other users and programs that find it by its old path can no longer reach it. A process running as the same user (or as root) can still reach it there, and so can any process that already holds a handle inside the item (an open folder or working directory). For those, a window remains between the per-entry `fstatat` and `unlinkat`: an entry replaced by name inside it is not deleted if it is replaced before the check (tested), but a write through an already open file handle inside the window is not detected. The metadata check uses size, modified and change time, not content.
- **Windows, rename:** now by handle with the destination folder handle as root. Not run on a real Windows machine here; the Windows test runs in Windows CI. Which volumes accept `FileRenameInformationEx` or `FileRenameInformation` with a `RootDirectory` handle (for example FAT, exFAT, network redirectors) is not verified; on a volume that accepts neither, nothing is moved. Folder listing is still path-based; every entry is opened without following reparse points.
- **Verification of renamed entries** compares metadata (names, sizes, modified times, identities); a change in the quarantine that keeps size and modified time of a file inside a folder is not detected. Copied entries and single files with a recorded hash are re-hashed.
- **Locks** are checked once, before the move; a lock taken after the check is not seen. Programs that write without taking a lock are caught only by the identity, size and time checks.
- **File-system type** is detected, not trusted beyond that: a network or FUSE volume that reports a local type is treated as local. A FUSE driver for a local disk (for example `ntfs-3g`) needs the same confirmation as a network share.
- **Windows, removal:** done through the handle that was checked, so there is no window for a swap; a write between the comparison and the removal is caught by the change-time check.
- Retries cover short locks; a scanner that holds a file longer than about 0.8 s makes that item fail (it is left in place or put back).
- A cross-volume copy keeps contents, the modified time and the Unix permission bits, not ownership, ACLs, extended attributes or alternate data streams. Restoring such an item restores those parts only.
- Disk usage of cloud placeholders, junctions, whole Windows drives and macOS volumes is not tested; the code for Windows is type-checked only.
- Real network shares, real FUSE mounts, real antivirus products, real locked files on Windows and the protected-path list on a real Windows profile are not tested. The network and read-only paths are tested with an injected volume class.

### Risk table

| # | Risk | State | Evidence |
|---|---|---|---|
| 1 | Check-to-rename window: a folder swapped for a link between the check and the rename moved an outside file (session 3 open risk; **confirmed defect**: the old code moved it) | Narrowed on Linux and macOS: handle-relative rename, identity check right before and after the move with undo; residual window above. Windows (session 5): rename through the checked handle with the destination folder handle, no path-based call, refused where unsupported | `guard.rs` `a_folder_swapped_for_a_link_between_check_and_rename_never_moves_the_outside_file`, `an_item_swapped_during_the_rename_is_put_back`, `a_swapped_object_that_cannot_be_put_back_stays_in_the_quarantine`; `residual.rs` `a_folder_swapped_for_a_link_during_the_rename_never_moves_the_outside_file` (passes on Linux before and after; the Windows run is **not verified here**) |
| 2 | Root replaced by a link to another folder with the same file name was accepted (**confirmed defect**) | Fixed: canonical root path and identity recorded and compared | `a_root_replaced_by_a_link_is_refused_even_for_the_same_file`, `a_link_on_the_way_to_an_analysed_location_is_refused` |
| 2a | A protected folder under a root given by another spelling (a link, or an 8.3 short name on Windows) was listed by the analysis; the move itself was already refused (session 5 follow-up, **confirmed defect**) | Fixed: protection checked under the canonical root as well | `residual.rs` `a_protected_folder_is_not_listed_when_the_root_is_given_by_another_spelling` (Linux, with a link) |
| 3 | Folder content compared by totals, not file by file (session 3 open risk; **confirmed defect**: a changed file with equal totals was removed after the copy) | Fixed: file-by-file manifest with SHA-256 and link targets | `a_folder_changed_with_equal_totals_after_the_copy_is_left_in_place`, `a_file_changed_with_equal_size_and_time_after_the_copy_is_left_in_place`, `folders_are_compared_file_by_file_not_by_totals` |
| 4 | Write between the comparison and the removal | Narrowed: on Linux and macOS the item is compared again after it is moved into a private folder; on a mismatch it is moved back and the copy discarded (before session 5 both were kept, marked attention). Per-entry check before each removal | `a_write_between_the_comparison_and_the_removal_keeps_every_version` (expectation changed in session 5: item left in place, no batch) |
| 4a | Entry replaced by name between the last check and `unlinkat` deleted the new file (session 5, **confirmed defect**) | Fixed for that case: removal happens inside the private folder, each entry checked right before `unlinkat`; residual window above | `residual.rs` `a_file_replaced_by_name_between_the_last_check_and_the_unlink_is_never_deleted`, `crash.rs` `interrupted_while_removing_through_the_private_folder` |
| 5 | Recovery of a `copied` entry removed the original although the quarantine copy was missing or damaged (**confirmed defect**) | Fixed: the copy is verified against the journal digest first | `recovery_never_removes_the_original_when_the_quarantine_copy_is_missing`, `..._is_damaged` |
| 6 | Recovery of a `pending` entry discarded a quarantine copy that differed from the original (**confirmed defect**) | Fixed: discarded only if identical, otherwise attention | `pending_recovery_keeps_a_copy_that_differs_from_the_original`, `recovery_keeps_every_unique_copy_in_every_state` (19 cases), `recovery_of_a_single_file_in_every_state` |
| 7 | Locked files and permission errors; on Linux a file locked with `flock` was moved (session 5, **confirmed defect**) | Per-item reason, item left in place or put back, batch goes on. Linux: `/proc/locks` checked before the move. macOS: advisory locks not detected. Windows: sharing violations retried and reported; byte-range locks not detected. Linux permission test run as an unprivileged user. Windows sharing-violation test runs only in Windows CI | `a_partial_removal_failure_puts_the_item_back_and_the_batch_goes_on`, `a_removal_refused_at_the_first_entry_leaves_the_item`, `permission_errors_leave_items_in_place_with_a_reason`, `residual.rs` `a_file_locked_by_another_program_is_left_in_place` (Linux), `a_file_held_open_without_sharing_is_reported_and_left_in_place` (Windows, **not verified here**) |
| 8 | Antivirus interference, interruptions | Bounded retries; fault injection at the new steps. Real antivirus **not tested** | `transient_errors_are_retried`, `transient_errors_while_copying_are_retried`, `crash.rs` |
| 8a | Interrupted restore could only be finished, not undone, and was not reported | Restore journal; resume or roll back from the CLI and the app; process aborted at every restore and rollback step and recovered | `crash.rs` `an_interrupted_restore_is_offered_and_can_be_resumed_at_every_step`, `an_interrupted_restore_can_be_rolled_back_at_every_step`, `an_interrupted_rollback_is_recovered_at_every_step`, `a_rollback_leaves_an_item_that_changed_after_the_restore`; browser e2e |
| 8b | Permanent delete of a batch whose quarantine copy had changed (session 5, **confirmed defect**) | Fixed: every entry verified before deletion; refused unless confirmed again; on-demand verification | `residual.rs` `purge_refuses_a_batch_whose_quarantine_copy_changed`, `the_quarantine_is_verified_on_demand_and_before_a_permanent_delete`, `crash.rs` `verify_and_purge_from_the_command_line`, mock runtime, browser e2e, native GUI |
| 9 | Unknown application data auto-selected | Never preselected (core and app) | `unknown_application_data_is_never_preselected`, vitest `never preselects application data or personal files, even if marked` |
| 10 | Quarantine fills the disk | Limit and free-space margin, refused before anything moves | `the_quarantine_limit_and_the_free_space_margin_refuse_a_clean`, `the_default_margin_is_kept_free`, CLI test, mock runtime, browser e2e, native GUI |
| 11 | Network drives and FUSE | Detected and refused without explicit confirmation (also for the quarantine folder); real shares **not tested** (injected volume class only) | `residual.rs` `items_on_network_and_user_space_file_systems_need_an_explicit_confirmation`, `a_quarantine_on_a_network_file_system_needs_an_explicit_confirmation`, `the_real_volume_of_a_temporary_folder_is_local_and_writable`; `crash.rs` `a_clean_on_a_network_file_system_needs_allow_network`; vitest; browser e2e |
| 12 | Read-only volumes, names differing only in case on a case-insensitive quarantine | Reported per item and left; read-only quarantine refused. Real read-only mounts and real case-insensitive volumes **not tested** (injected); the case test skips itself on Windows, where the source folder cannot hold both names | `items_on_a_read_only_file_system_are_reported_and_left`, `names_that_differ_only_in_case_are_refused_for_a_case_insensitive_quarantine` |
| 13 | Protected-path list on a real Windows profile | **Open** | — |

The seven tests marked as confirmed defects in sessions 3 and 4 were run against the session 3 code (with only two test hooks added) and all seven failed there: `0 passed; 7 failed`. The four `residual.rs` tests written first in session 5 were run against the session 4 code (with one test hook added, the probe before `unlinkat`): `1 passed; 3 failed` (the locked file was moved, the file swapped in before `unlinkat` was deleted, the changed copy was deleted permanently; the folder-swap rename test passes on Linux because that defect was Windows-only).

### Verification

| What | Where | How |
|---|---|---|
| Changed, replaced and re-linked items, protected resolution, duplicate groups, capacity, hard links, no-overwrite rename, restore conflicts, journal reconciliation | Linux, Windows CI | `crates/openclean-core/tests/safety.rs` (22), `clean.rs` (14) |
| Scope and identity, handle-based moves, file-by-file comparison, every journal state with one or both copies, partial failures and rollback, retries, permissions, capacity, preselection | Linux (also as an unprivileged user); Windows CI | `crates/openclean-core/tests/guard.rs` (22 on Linux, 1 more on Windows only) |
| Replacement before `unlinkat`, folder swap during the rename, locks, purge verification, network, user-space and read-only volumes, case collisions | Linux; Windows CI | `crates/openclean-core/tests/residual.rs` (11 on Linux; 8 on Windows) |
| Real cross-device move and restore | Linux only (disk ↔ `/dev/shm` tmpfs) | `safety.rs::real_cross_device_move_and_restore` |
| Process aborted at after-pending, after-rename, mid-copy, after-copied, before-source-removal, before-private-move, after-private-move, mid-source-removal, before-private-rmdir, mid-rollback (with an injected removal failure), after-moved, and at every restore step (restore-journal, restore-after-restoring, mid-copy, restore-after-copy, restore-after-rename, restore-after-entry) and rollback step, then resumed or rolled back by the next run; a removal failure without a crash; a folder swapped for a link during removal; `--allow-network`; `verify` and `purge --even-if-changed` | Linux | `crates/openclean-cli/tests/crash.rs` (12), `--features fault-injection` |
| CLI `usage`, `settings` and a clean refused by the limit; `usage-tree` | Linux | `crates/openclean-cli/tests/cli.rs` (3) |
| Disk usage: sums per level, hard links, links and special files, other volumes, unreadable folders, limits, cancel, damaged result file, files and analysis unchanged, a measurement refused by `clean` | Linux (the test for unreadable folders as an unprivileged user) | `crates/openclean-core/tests/disk.rs` (18), `app/src-tauri/tests/commands.rs`, browser e2e |
| Cross-volume moves on Windows, the Windows rename by handle on real volumes, real locked files and antivirus, real network, FUSE and read-only mounts, power loss, macOS at run time, real Windows desktop | — | **not verified** |

## Quarantine capacity

```
openclean usage
openclean settings --limit-mib 20480 --margin-mib 2048
openclean settings --no-limit
```

`usage` prints the quarantine folder, items, batches, size, free space on its volume, the limit and the margin. The same values are shown in the app's Quarantine view and status bar; "Change limits…" opens the settings with the limit in GB and the margin in MB. A value that cannot be measured is shown as unavailable.

## Disk usage

The view "Disk usage" and `openclean usage-tree <folder>` show what takes up space below a folder or drive:

```
openclean usage-tree /home/me --top 20 --largest 10
openclean usage-tree D:\ --json
```

- The folders and files of one level, largest first, with size, share of the level, number of files and last change; click into a folder and go back up through the path. Also the 100 largest files and a table by file type (pictures, videos, music, documents, archives, programs, other; by extension only).
- It only measures. The view has no checkbox and no move or delete button, and its result is a separate data type without item numbers: `clean` accepts only items of the last analysis and refuses the number of a measurement. Because nothing can be cleaned from here, system folders, credentials and browser profiles are measured where they are readable; they are marked "protected". Only names, sizes and dates are read, never file contents.
- "Look for large files here" only adds the folder to "Search for large files in". It selects nothing and starts nothing, and it is disabled for protected locations, which the analysis leaves out anyway. "Open containing folder" (desktop app) accepts paths of the analysis and of the last measurement.
- Sizes are file sizes (apparent size), as everywhere else in OpenClean, not the space occupied on the drive: sparse and compressed files count with their full size, and folders themselves count nothing. A file with several names (hard links) counts once, under the name found first.
- Links, junctions and other reparse points are never followed; cloud placeholders are not counted. Both are shown as a number. Folders are opened with the same handle-based, link-refusing calls as a move. The measurement stays on the volume of the chosen folder; other volumes mounted below it are listed and can be measured separately.
- Nothing is missing silently: unreadable entries, other volumes and entries beyond the limits are counted, listed with the reason (the first 1,000), and marked on every folder above them.
- Memory: one record per folder, not per file; files are only added up. Individual files are kept only for the 100 largest and for hard-linked files (identity only). At most 500,000 folders are kept one by one; further folders are added to the nearest kept folder and shown as "Folders not broken down". At most 500,000 hard-linked files are remembered (the view says so when there are more), at most 1,000,000 folders beyond the first limit wait to be read, and folders nested more than 1,000 deep are reported. The files of a level are read from the folder when the level is opened; at most 500 rows are shown and the rest is summed. If the folder changed since the measurement, the view says so.
- The app keeps the last measurement in `disk-usage.json` in its data folder, so it is there on the next start; a damaged file is ignored. The command line version writes nothing.

## What it does

- Temporary folders: top-level entries unchanged for at least N days (default 2), folders aggregated with file count and size
- Cache folders: top-level entries (Linux `~/.cache`, macOS `~/Library/Caches`, Windows crash dumps, shader cache and error reports under `%LOCALAPPDATA%`)
- Large files above a threshold in folders you choose
- Duplicates in folders you choose: size, then SHA-256 of the first 64 KiB, then the full SHA-256; hard links to the same file are not counted as copies
- Exclusions by name pattern or path; estimated savings per category (duplicates count every copy but one; large files and hard-linked files count nothing)
- Disk usage: what takes up space below a folder or drive, read-only (see above)
- Desktop app: categories, checkbox table, details with duplicate group and hash, "keep oldest" selection, confirmation with warnings, the quarantine size after the move and an explicit confirmation for network and user-space file systems, quarantine view with size, item count, free space, limit and margin, verification, restore and permanent delete (asked again when an entry changed), a banner to resume or undo an interrupted restore, history, German and English, light and dark theme

Not yet: Windows Recycle Bin integration (the own quarantine is used everywhere), browser cache cleaning (profiles are protected as a whole), application-specific cleaners, scheduled runs, cancelling a running clean from the browser test bridge, real Windows runs (CI builds and tests it on Windows; nobody has used it on a real Windows desktop).

## Layout

| Path | |
|---|---|
| `crates/openclean-core` | `analyze`, `disk` (disk usage), `protect`, `clean` (quarantine store and journal), `tree` (handle-based walk, copy, manifest, verified removal), `fsx`, `service` with `dispatch` |
| `crates/openclean-cli` | `openclean` binary: `analyze`, `items`, `clean --yes [--allow-network]`, `quarantine`, `usage`, `usage-tree`, `settings`, `restore [--rollback]`, `verify`, `purge --yes [--even-if-changed]`, `history`, hidden `ipc` |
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

The permission tests in `guard.rs` and `disk.rs` return early when run as root. To run them as an unprivileged user on Linux: `setpriv --reuid=65534 --regid=65534 --clear-groups target/debug/deps/guard-<hash>` (or `disk-<hash>`).

All tests use generated fixture folders in a temporary directory; none touch real user data. The browser end-to-end test drives the React UI in Chromium against the real `openclean` binary through `openclean ipc` and checks the files on disk after each step. The native test drives the built app through WebDriver (WebKitWebDriver on Linux, port 4520) and checks the files on disk.

## Screenshots

Browser screenshots (Chromium, generated fixtures) in `docs/screenshots/`: `openclean-light-1280.png`, `openclean-dark-{1280,1920,2560,3440,3840}.png`, `openclean-quarantine-light-1280.png` (quarantine usage), `openclean-settings-light-1280.png` (limit and margin), `openclean-limit-light-1280.png` (move refused above the limit), `openclean-interrupted-light-1280.png` (interrupted restore offered on start), `openclean-network-light-1280.png` (confirmation for an item on a network file system, injected volume class), `openclean-disk-light-1280.png` and `openclean-disk-dark-1280.png` (disk usage; the unmeasured entries in the light one are injected). Native app screenshots on Linux: `openclean-native-linux-webdriver.png` and `openclean-native-linux-xvfb.png` (X screen grab after the limit check).

## Measured

`openclean analyze` (release build) over a generated tree of 20,000 files (about 1.6 GB) with duplicate and large-file search, warm page cache, 4 vCPU Xeon at 2.30 GHz, Linux 6.18: 706, 749 and 759 ms in three runs, 976 duplicate files in 488 groups found. Cold cache, spinning disks and Windows are not measured.

`openclean usage-tree` (release build, 4 vCPU shared with other jobs, Linux 6.18, warm cache, three runs each), generated trees:

| Tree | Time | Peak memory of the process |
|---|---|---|
| 200,000 files in 21,020 folders | 627, 642 and 674 ms | below 10 MiB |
| 200,000 files in one folder | 316, 335 and 360 ms | below 10 MiB |
| 520,520 empty folders (above the limit of 500,000) | 2,679, 2,740 and 2,904 ms | 57 MiB |

The result file of the app is 1.0 MiB for the first tree and 16.1 MiB for the last one. The app's own memory was not measured.

Verified cross-volume move (release build, same machine, shared with other jobs, load average about 2.2): 20 temp folders with 4,000 files (195.3 MiB of random data) from the disk into a quarantine on `/dev/shm`, each copied, hashed, re-hashed, compared file by file with the source and removed entry by entry; then restored to the disk. Three runs: clean 791, 1,696 and 4,391 ms; restore 2,196, 2,668 and 2,024 ms. The spread comes from the shared machine; these are single measurements, not a benchmark suite.
