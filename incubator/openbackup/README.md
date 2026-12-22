# OpenBackup (working name)

Versioned, deduplicated and optionally encrypted backups of folders to a local
or mounted destination folder. Each backup is a snapshot that can be browsed and
restored, completely or file by file. Incubating inside OpenSuite and not
released. It has a command line and a desktop app (Tauri 2 + React).

## Status

**This is an MVP. Do not use it as your only backup yet.** The engine and the
safety rules below are implemented and tested on Linux with generated data. The
core, CLI and app are type-checked for Windows, but they have never run there.
The repository format is new and has had no independent review, see
[FORMAT.md](FORMAT.md). Keep another backup made with an established tool.

[docs/REVIEW-S5.md](docs/REVIEW-S5.md) is a review of the format and the
code, written by an AI agent (not a human or independent audit). It lists the
findings, which were fixed and which were not, and it weighs moving to an
established engine.

## What it does

- **Profiles:** name, source folder, destination (repository) folder,
  exclusion rules, schedule and destination type. The desktop app stores
  profiles in `profiles.json` in the app data folder.
- **Scheduled backups** (desktop app):
  - per profile: every hour, day or week, or every N minutes (1 to 40 320);
  - the next run is shown in the Schedule view and the status bar;
  - a run that was missed while the app was closed runs once when the app
    starts. This can be switched off; then the missed run is only reported.
  - optional scheduled verification, full or of a random sample of the
    packs (1 to 100 %), with its own interval;
  - desktop notifications (Tauri notification plugin) for success, failure
    or unavailable destination, and missed runs. Each kind can be switched
    off per profile.
  - **The scheduler runs only while the app is open.** There is no system
    service or OS task yet.
  - Encrypted repositories need their password once per app session before
    scheduled runs can use them. The key stays in memory only.
- **Destination checks before every scheduled run:**
  - the folder exists, is the expected repository (by id), and is writable
    (a probe file is created and removed);
  - for a profile marked "network share" (a NAS/SMB/NFS share mounted by
    the operating system, or a Windows UNC path `\\server\share\…`), the
    share must still be mounted at the recorded mount point with the
    recorded file system type. OpenBackup never writes into an empty
    mount-point folder.
  - an unavailable destination is reported as "destination unavailable" and
    retried at the next interval;
  - OpenBackup has no SMB client of its own.
- **Repository:** created in an empty or new folder, with or without a
  password.
  - With a password, data and metadata are encrypted with XChaCha20-Poly1305.
    The key is derived with Argon2id (64 MiB, 3 passes).
  - There is no password recovery.
- **Backups:**
  - Files are split with content-defined chunking (FastCDC, 256 KiB / 1 MiB /
    4 MiB) and addressed by BLAKE3. A chunk that is already stored is never
    stored again, whether it comes from another file, an earlier snapshot or a
    moved file.
  - *Incremental* (the default) does not read a file again if its size,
    modification time and inode are unchanged.
  - *Full* re-reads every file.
- **Exclusions** are globs, one per line, with `#` for comments:
  - `*.tmp` matches at any depth;
  - `node_modules/` matches only folders;
  - `/build` is anchored at the source folder.

  Defaults for new profiles: `*.tmp`, `~$*`, `.DS_Store`, `Thumbs.db`,
  `node_modules/`, `.cache/`.
- **Restore:** a whole snapshot or selected files and folders, into a folder you
  choose. Existing files are handled by a policy:
  - **skip** (the default) keeps the existing file;
  - **rename** writes `name (restored N).ext`;
  - **ask** lists each conflict, and you choose skip, rename or overwrite per
    file. Nothing is overwritten without that choice.
- **Verify:** re-reads and re-hashes every chunk of the selected snapshots
  (or only checks metadata, or a random sample of the packs with
  `--sample PERCENT`). It also checks pack directories against the
  index and the hash of each file. A clean full result marks the snapshots
  as verified; a sampled check never does.
- **Locks:** concurrent backups are allowed. Verify, forget and prune need
  the repository to themselves. Locks are never removed automatically. A
  lock that looks stale (no sign of life for 15 minutes, or a dead process on
  this computer) is listed, and the user removes it after confirming
  (`openbackup unlock`, or "Remove stale locks…" in the app).
- **Remove snapshots / clean up:**
  - `forget` removes snapshots. It refuses to remove the last verified
    snapshot, or the newest readable snapshot if none is verified.
  - `prune` deletes unused data. It repacks packs that are less than 70 %
    used.
- **Reports:** every operation writes a JSON and a text report plus a line in
  `history.jsonl` in the app data folder. The app shows them under History
  and Verification, with tabs for statistics, text and JSON.
- **Find a file** (desktop app): searches all snapshots of the repository by
  name or part of the path. Upper and lower case are treated alike; `*` and `?`
  are wildcards.
  - Without `/`, a pattern such as `*.docx` must match the whole file name.
    With `/` it may start at any folder (`letters/2026-*`).
  - Results are grouped per path, with every version (size, modified time,
    first and last snapshot that holds it), newest first.
  - "Deleted since …" marks files that the newest snapshot of the same
    profile, computer and source folder no longer holds. They may also have
    been moved, excluded or unreadable.
  - "Restore this version…" opens the normal restore with that one file
    selected; the conflict rules above apply.
- **Compare snapshots** (desktop app): two snapshots of the same profile, by
  default a snapshot with its predecessor.
  - Lists new, removed, changed and renamed/moved files with totals, a filter
    by kind and text, and grouping by folder.
  - A file counts as renamed or moved only if its content is identical and
    occurs exactly once in both snapshots. Empty files never do.
  - Files with only another time or other permissions are counted, not listed.
  - CSV export of the filtered changes into a folder you choose: never
    overwrites (`… (2).csv`), never into the repository, and cells that a
    spreadsheet could read as a formula get a leading `'`. It is refused for
    encrypted repositories, because it would store file names unencrypted.
- **Backup health:** the Profiles view shows one line per profile with the last
  successful backup and its age, the last verification of the repository and
  its result, and a warning when the last success is older than a limit
  (default 7 days, per profile, can be switched off). It reads the existing
  `history.jsonl`; there is no background check and no notification.
- **Progress and cancellation:** for backup, restore, verify, prune, search and
  compare.
- **Desktop UI:**
  - toolbar, left navigation, dense tables, inspector and status bar;
  - views for profiles, repository overview, snapshots, restore (folder tree,
    file table with selection, search in snapshot, conflict check),
    history, verification, schedule, file search, comparison and settings;
  - English and German with en-GB and de-CH formats (`03.12.2026`,
    `1’234.50`), light and dark theme;
  - shortcuts: Ctrl+B back up, Ctrl+1…9 views, F5 refresh, Ctrl+, settings;
  - context menu on snapshots.
  - Values that cannot be shown say why, for example "unavailable: unlock
    the repository to read the snapshots".

## Guarantees and how they are tested

| Guarantee | How | Test |
|---|---|---|
| An interrupted backup never invalidates earlier snapshots | Packs are written in `tmp/`, fsynced and renamed. Index files and the snapshot are written atomically, with the snapshot last. A crash leaves at most unused packs, which the next backup reuses or `prune` deletes. | `killed_backup_leaves_previous_snapshots_valid` (process killed after the first pack), `backups_killed_at_random_moments_never_damage_the_repository` (`--full` backups of 24 MiB killed at fractions of the measured run time; in the last run it took 144 ms and 5 of 6 runs were killed before finishing; on a fast CI runner fewer runs may still be running at the kill time, so the test only requires one interrupted run), `destination_io_error_mid_backup_keeps_previous_snapshot_valid`. After each kill: full verify, a restore of the earlier snapshot checked by SHA-256, and a further backup. |
| An interrupted restore leaves no half-written files | Each file is written to a hidden `.<name>.obk-<hex>.part` (`create_new`). Every chunk id and the whole-file BLAKE3 are checked, then the file is fsynced and moved into place without overwriting (hard link + remove; fallback: rename after an existence check). Leftover `.part` files from a killed run are removed and reported the next time. | `killed_restore_leaves_no_half_written_target_file` (CLI killed mid-file), `interrupted_restore_leaves_no_half_written_files` (cancel mid-file, then completed restore) |
| Destination IO errors are reported | Every write error names the file and the operation; the run ends as *Failed*, earlier snapshots stay valid | `destination_io_error_mid_backup_keeps_previous_snapshot_valid` (injected EIO), `destination_folder_disappearing_is_reported` |
| Disk space is checked before and handled during operations | Backup needs 64 MiB plus a pack free before each pack. Restore checks the total size plus 64 MiB before it starts. ENOSPC or a quota error during writing ends the run as *Stopped: destination full*, and the partial pack is removed. | `disk_full_is_checked_before_and_handled_during_backup`, `restore_checks_free_space_first`, mock-runtime `too_little_free_space_stops_the_backup_before_writing` |
| Corruption is detected by verify and by restore | Chunk ids are re-hashed; with encryption the Poly1305 tag is checked as well. Metadata files are named by their own hash. Verify reports the affected files and removes the verified mark. Restore refuses the damaged file and restores the rest. | `corrupted_chunk_is_detected_by_verify_and_restore`, `corrupted_metadata_is_detected`, `encrypted_and_truncated_corruption_is_detected` |
| Files changed during backup are detected | Size and mtime are compared before and after reading, together with the bytes actually read. The entry is marked `changed` and reported as a warning. | `file_changed_during_backup_is_detected_and_reported` |
| Per-file permission errors do not abort the backup | The file is reported as *No permission* and the backup continues with outcome *Completed with warnings* | `unreadable_files_do_not_abort_the_backup` (see "Not verified": run as root, so the error was injected) |
| Symlinks are stored as links | Never followed during backup. They are restored as links, last. Restore refuses target paths that run through a symlink. | `symlinks_are_stored_as_links_and_never_followed`, `restore_does_not_follow_symlinks_in_the_target` |
| Large files and many small files work | Streaming chunker, bounded memory | `large_file_streams_and_many_small_files` (48 MiB file + 2000 small files), benchmarks below (1 GiB, 10 000 files) |
| The last verified snapshot is never deleted | `forget` refuses it. `prune` refuses to run when an index or snapshot cannot be read. | `last_verified_snapshot_is_never_deleted_and_prune_keeps_data_consistent`, browser e2e (button disabled) |
| Restore never silently overwrites | skip / rename / ask, default skip | `restore_never_overwrites_silently`, browser e2e, native e2e |
| Snapshot paths cannot escape the target | `..`, absolute paths, `\`, drive prefixes refused | `crafted_snapshot_paths_cannot_escape_the_target` |
| Concurrent operations do not interfere | Backups take a shared lock. Verify and forget/prune take an exclusive lock. Restore takes a shared lock if the destination is writable. Every lock holder refreshes its heartbeat every 60 s. Locks are never removed automatically; a stale lock is removed only after an explicit confirmation. | `locks_block_prune_during_backup_and_stale_locks_need_explicit_removal`, `concurrent_backup_processes_do_not_corrupt_the_repository` (3 CLI processes), `concurrent_backups_from_two_threads_do_not_corrupt_the_repository`, `backup_and_prune_processes_exclude_each_other`, mock-runtime `locks_are_only_removed_with_confirmation`, browser e2e |
| An interrupted backup or prune never destroys the last verified snapshot (fault injection at every step) | Cargo feature `fault-injection` (crate `openbackup-cli`, passed through to `openbackup-core`). Writes, renames and deletes in the core count steps; a test either returns an IO error at step N or aborts the process at step N (`OPENBACKUP_FAULT=abort@N`). | `faults.rs`: backup with an IO error at each of its write steps (14 and 13 steps in the last two runs; the count depends on the random chunker key of the encrypted test repository); prune with an IO error at each of its 11 steps; forget failing while deleting; CLI backup aborted at each of 16 steps and prune at each of 6. After each: verify, the last verified snapshot is listed and restores with identical SHA-256. |
| A hostile or damaged repository cannot exhaust memory or CPU, or downgrade the encryption | Argon2id parameters are bounded (≤ 1 GiB, ≤ 10 passes, ≤ 16 lanes); `config.json` is validated; untrusted metadata has size limits; a config that claims "no encryption" is refused when a password is given or the metadata is not plain JSON. | `tampered_config_is_refused`, `kdf_parameters_from_an_untrusted_config_are_bounded`, `oversized_metadata_and_blobs_are_refused_before_allocation`, `password_given_for_an_unencrypted_config_is_refused` |
| Damaged encrypted data is rejected and named | AEAD (XChaCha20-Poly1305) failure names the full chunk id and file. Restore of other files continues; the run ends as *Damage found*. Changed encrypted metadata fails authentication even under its new hash name. | `corrupted_encrypted_chunk_is_rejected_with_its_id_and_restore_continues`, `modified_encrypted_metadata_is_detected_even_under_its_new_hash_name` |
| A wrong password fails safely | Nothing is written: no lock, no temporary file, no target folder, no history entry | `wrong_password_fails_without_writing_anything` (9 commands) |
| Nonces never repeat | A fresh 24-byte nonce from the OS random generator for every encryption | `nonces_are_random_and_never_repeat` (the same chunk encrypted twice differs; 20 000 nonces unique) |
| Scheduled runs follow the interval and never write to an unavailable destination | The scheduler takes an injectable clock. Before each run it checks the destination: missing folder, read-only folder, another repository, and an unmounted network share (simulated mount table; Unix only, on Windows the drive root or UNC share is checked instead). | `schedule.rs` (11 tests, 10 on Windows), mock-runtime `scheduler_runs_a_due_backup_and_sends_localized_notices`, native e2e (a 1-minute schedule runs a real backup in the app process) |
| Search and compare only read the repository, and keep no index | Snapshots are read one at a time through the existing checked and decrypting reader. Results stay in memory. Nothing is written to the repository or the app data folder. | `real_backups_can_be_searched_compared_and_restored_from_a_version`, `search_survives_damaged_and_hostile_snapshots_and_can_be_cancelled`, `csv_export_never_overwrites_and_is_refused_for_encrypted_repositories`, mock-runtime `search_compare_and_health_through_ipc` |

## Test results

Run on 2026-12-22 (native GUI and MSVC type check: 2026-12-10, before file
search, comparison and health were added) on a cloud VM (Linux 6.18, 4 vCPU,
ext4) as root, rustc 1.97.0, Node 22.24.0, Playwright 1.63.0. All tests use generated data in
temporary folders.

| Kind | Command | Result |
|---|---|---|
| Unit (core) | `cargo test -p openbackup-core --lib` | 15 passed |
| Search, compare, CSV and health (core) | `cargo test -p openbackup-core --test browse` | 8 passed |
| Integration (core) | `cargo test -p openbackup-core --test roundtrip` | 4 passed |
| Reliability (core, injected IO errors, kills, locks) | `cargo test -p openbackup-core --test reliability` | 16 passed |
| Security (core: AEAD failures, tampered config, limits, wrong password, concurrent backups) | `cargo test -p openbackup-core --test security` | 6 passed |
| Scheduling and destinations (core, injected clock) | `cargo test -p openbackup-core --test schedule` | 11 passed |
| CLI integration incl. process kills and concurrent processes | `cargo test -p openbackup-cli` | 9 passed |
| Fault injection at every step (CLI crate with feature) | `cargo test -p openbackup-cli --features fault-injection` | 9 + 4 passed |
| Tauri commands and scheduler on the mock runtime (not a GUI test) | `cargo test -p openbackup-app --test commands` | 7 passed |
| Frontend unit (vitest) | `npm test` | 22 passed (4 files) |
| Browser e2e (Chromium via Playwright, Vite + CLI bridge, not the native app) | `node e2e/ui.e2e.mjs` | 27 passed, 0 failed |
| Native GUI (the built Tauri app, WebKitGTK through tauri-driver, Xvfb) | `npx tauri build --debug --no-bundle` then `xvfb-run -a -s "-screen 0 1280x800x24" node e2e/native.e2e.mjs` | 7 passed, 0 failed (2026-12-10, not run again) |
| Lint | `cargo clippy --locked --workspace --all-targets -- -D warnings`, the same with `--features openbackup-cli/fault-injection`, `cargo fmt --all --check`, `npm run typecheck` | clean |
| Windows type check | `CARGO_FEATURE_PURE=1 cargo check --target x86_64-pc-windows-msvc -p openbackup-core -p openbackup-cli -p openbackup-app --all-targets` (with and without `--features openbackup-cli/fault-injection`) | passed on 2026-12-10. On 2026-12-22 only core and CLI were checked, with `x86_64-pc-windows-gnu`: passed. `CARGO_FEATURE_PURE=1` makes blake3's build script skip its C/assembly code, which cannot be cross-compiled here without MSVC. A real Windows build uses the normal blake3 build. |

`cargo test --workspace` runs 76 Rust tests; with the fault-injection
feature, `openbackup-cli` adds the 4 tests in `tests/faults.rs`. Output of
the fault-injection run (`-- --nocapture`):

```
backup: injected an IO error at each of 13 write steps
backup: process aborted at each of 16 write steps
prune: process aborted at each of 6 write steps
prune: injected an IO error at each of 11 steps: ["pack-write", "pack-write", "pack-write", "pack-write", "pack-rename", "write", "rename", "delete", "delete", "delete", "delete"]
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 33.90s
```

The read-only destination test made a real read-only folder here
(`chattr +i`, because root ignores `chmod 555`); where neither works, the
write error is injected and the test says so.

The browser e2e test covers:

- profile creation and an encrypted repository;
- backup with Ctrl+B, then an unchanged second backup that adds 0 bytes;
- full verification;
- restore of selected files and of the whole snapshot, compared by SHA-256;
- conflicts with skip and with ask (overwrite one file, rename one, skip one);
- search, protected-snapshot handling, and removing a snapshot;
- a schedule with a custom interval (an invalid one blocks saving) and
  sampled verification, saved in `profiles.json` and shown with its next run
  in the Schedule view and status bar;
- the destination check for a reachable folder and a missing folder, and a
  local folder marked as network share being refused;
- the lock dialog: a stale lock is removed only after confirming, and an
  active one only with the extra box;
- cancelling a backup of a 24 GiB sparse file, then verifying again;
- the repository overview;
- after a page reload, a wrong password is rejected and the right one accepted;
- German with dark theme and Swiss formats;
- the health lines: age, verification, the warning for a 9-day-old backup, an
  invalid limit that blocks saving, and switching the warning off;
- file search: versions, a deleted file, and restoring an old version next to
  an existing file that is kept;
- comparison: totals, a unique rename, filters, folder grouping, no CSV for the
  encrypted repository, and two CSV files for an unencrypted one;
- no page overflow at 1280×720, 1920×1080, 2560×1440, 3440×1440 and
  3840×2160;
- no console errors.

The native test covers:

- Tauri IPC is present;
- profile creation and an encrypted repository with the real Argon2 cost;
- two backups (the second adds 0 bytes);
- verify;
- full restore compared by SHA-256 with no `.part` files left;
- a second restore that keeps a locally changed file;
- the scheduler in the app process: a 1-minute schedule runs a real backup
  of the encrypted repository with the key from the session (62 s after
  saving in the last run), shows "Scheduled run started/finished" and
  records the run in `schedule-state.json`.

## Benchmarks

Script: `bench/bench.py`, run as
`python3 -I bench/bench.py target/release/openbackup <temp dir>`.

Setup:

- release build, encrypted repository (Argon2id m=64 MiB t=3 p=1);
- source, repository and restore target on the same virtio ext4 disk;
- the page cache was warm, because the data had just been generated. This is
  not the speed of a physical disk.

Peak RSS is `ru_maxrss` of the `openbackup` process, measured from a small
launcher process.

The mixed 1 GiB data set has 3071 files, 1 073 741 824 bytes:

- three 128 MiB random files plus a copy of one of them;
- two 160 MiB "disk images" that differ in 20 places of 4 KiB;
- 64 text files of 1 MiB;
- 3000 random files of 8 to 40 KiB;
- 58 MiB of zeros.

The small-file set is 10 000 random files of 0.5 to 8 KiB (41.3 MiB).

| Step | Wall time | Peak RSS | Result |
|---|---|---|---|
| Unlock (Argon2id) + list snapshots | 0.14 s | 68.4 MiB | |
| First backup, 1 GiB mixed | 3.51 s | 68.3 MiB | 292 MiB/s; 3524 new chunks, 746 943 513 bytes new (dedup removed the copy, the shared parts of the two images and the zeros) |
| Second backup, unchanged (incremental) | 0.15 s | 68.2 MiB | 0 files read, **0 new bytes**, 0 bytes added to the repository |
| Third backup, unchanged, `--full` | 2.11 s | 68.3 MiB | 1 GiB re-read at 485 MiB/s, 0 new bytes |
| Repository size after three backups | | | 750 639 891 bytes (715.9 MiB) for 1024 MiB of source data |
| Verify all (re-read + re-hash every chunk) | 1.05 s | 68.3 MiB | 3524 chunks, 0 damaged, 679 MiB/s |
| Restore 1 GiB | 5.52 s | 68.3 MiB | 186 MiB/s, every file fsynced; SHA-256 of all 3071 files identical |
| First backup, 1 GiB, repository without encryption | 2.78 s | 20.2 MiB | 368 MiB/s |
| First backup, 10 000 small files | 2.17 s | 68.3 MiB | 4611 files/s, 3 packs |
| Second backup, 10 000 small files, unchanged | 0.21 s | 68.2 MiB | 0 new bytes |
| Restore 10 000 small files | 4.43 s | 68.1 MiB | 2255 files/s; SHA-256 of all files identical |

The peak RSS of encrypted runs is dominated by the 64 MiB Argon2 memory. The
same backup without encryption peaks at 20.2 MiB. In the two runs of the
final script, the first 1 GiB backup took 5.06 s and 3.51 s; the table shows
the second run.

Raw output of the run above:

```
environment: {"cpu": ["Intel(R) Xeon(R) Processor @ 2.30GHz"], "cpus": 4, "mem_gib": 15.7, "kernel": "6.18.44-fc-v1422", "fs": "ext4", "binary": "/home/user/cargo-target-new/release/openbackup"}
dataset mixed: 3071 files, 1073741824 bytes (1024.0 MiB), generated in 3.1s
[init encrypted (argon2id m=64MiB t=3 p=1)] exit=0 wall=0.17s peak_rss=68.3MiB user=0.13s sys=0.04s
[unlock + list snapshots (empty)] exit=0 wall=0.14s peak_rss=68.4MiB user=0.11s sys=0.02s
[backup 1 GiB mixed, first] exit=0 wall=3.51s peak_rss=68.3MiB user=2.58s sys=0.70s
  files=3071 bytes=1073741824 new_chunks=3524 new_bytes=746943513 stored_bytes_added=747529618 throughput=292 MiB/s
[backup 1 GiB mixed, second, unchanged (incremental)] exit=0 wall=0.15s peak_rss=68.2MiB user=0.11s sys=0.05s
  files_read=0 files_unchanged=3071 new_chunks=0 new_bytes=0 stored_bytes_added=0
[backup 1 GiB mixed, third, unchanged, --full (re-read everything)] exit=0 wall=2.11s peak_rss=68.3MiB user=1.79s sys=0.26s
  files_read=3071 bytes_read=1073741824 new_chunks=0 new_bytes=0 stored_bytes_added=0 throughput=485 MiB/s
  repository size on disk after three backups: 750639891 bytes (715.9 MiB) for 1024.0 MiB of source data
[verify all (re-read and re-hash every chunk)] exit=0 wall=1.05s peak_rss=68.3MiB user=0.89s sys=0.14s
  chunks_checked=3524 bytes_checked=747084473 damaged=0 throughput=679 MiB/s
[restore latest snapshot (1 GiB)] exit=0 wall=5.52s peak_rss=68.3MiB user=1.66s sys=1.77s
  files_restored=3071 bytes_restored=1073741824 throughput=186 MiB/s
  sha256 compare: 3071 source files, 3071 restored files, mismatches=0 (1.8s)
[init without encryption] exit=0 wall=0.01s peak_rss=12.9MiB user=0.00s sys=0.00s
[backup 1 GiB mixed, first, repository without encryption] exit=0 wall=2.78s peak_rss=20.2MiB user=1.76s sys=0.55s
  new_bytes=739642968 stored_bytes_added=740091453 throughput=368 MiB/s
dataset small: 10000 files, 43331348 bytes (41.3 MiB)
[init encrypted] exit=0 wall=0.13s peak_rss=68.0MiB user=0.10s sys=0.03s
[backup 10'000 small files, first] exit=0 wall=2.17s peak_rss=68.3MiB user=1.86s sys=0.24s
  files=10000 new_chunks=10000 packs_written=3 files/s=4611
[backup 10'000 small files, second, unchanged] exit=0 wall=0.21s peak_rss=68.2MiB user=0.14s sys=0.06s
  files_read=0 new_bytes=0 stored_bytes_added=0
[restore 10'000 small files] exit=0 wall=4.43s peak_rss=68.1MiB user=0.36s sys=1.83s
  files_restored=10000 files/s=2255
  sha256 compare: 10000 source files, 10000 restored files, mismatches=0
```

### Search and compare

`python3 -I bench/search.py target/release/openbackup <temp dir>` generates 50
snapshots of 20 000 files, with 200 files edited before each further snapshot
(261.5 MiB of snapshot files). Release build, warm page cache, 2026-12-22:

| Step | Not encrypted | Encrypted (includes the Argon2id unlock) |
|---|---|---|
| Open the repository only | 0.00 s, 13.0 MiB peak RSS | 0.13 s, 68.9 MiB |
| Search all 50 snapshots (5 patterns) | 0.71–0.87 s, 15.5–16.5 MiB | 1.07–1.31 s, 68.8–69.1 MiB |
| Compare the first with the last | 0.07 s, 40.1 MiB | 0.19 s, 68.7 MiB |
| Cancel a running search | after 5 ms | after 10 ms |

## Limits and not verified

- **Windows has not been run at all; it is only type-checked.** The following
  are untested there:
  - the no-overwrite move (hard links on NTFS, and the fallback on FAT/exFAT);
  - directory fsync (a no-op on Windows);
  - free-space queries;
  - lock staleness, which is only age-based on Windows;
  - the native GUI test on WebView2.
- macOS has not been built or run.
- **Permission errors:** this VM runs as root, so `chmod 000` does not block
  reads and the permission error in the test was injected through a hook. The
  real-chmod branch did not run.
- **Power loss** was not tested. Process kills and injected IO errors were.
  Durability relies on fsync of files and directories, as reported by the
  file system.
- **Destinations:** only local folders were tested. Real network shares
  (SMB, NFS, Windows UNC paths), USB drives with FAT/exFAT, and cloud
  destinations were not tested. The unmounted-share check was tested with a
  simulated mount table (Linux `/proc/self/mountinfo` format); on Windows a
  network share is checked only by reaching the share root. On macOS mounts
  are compared by device number, not verified. There are no remote backends.
- **Scheduling:**
  - runs only while the app is open; there is no system service, so closed
    or sleeping computers miss runs (reported as missed at the next start);
  - desktop notifications were sent by the app in the native test under Xvfb,
    but no notification daemon was running there. Whether they appear on a
    real Linux, Windows or macOS desktop is **not verified**.
  - In the browser setup (Vite bridge) there is no scheduler; the Schedule
    view shows the saved schedule and state only.
- **Search and compare:**
  - every snapshot file holds its complete file list and shares no folder data
    with other snapshots, so a search has to read every snapshot in full.
    Only one snapshot file is in memory at a time (at most 1 GiB each);
    identical versions are kept once.
  - a search returns at most 1000 paths and 20 000 versions, the first ones in
    name order, and says when it stopped there. It finds files and links, not
    folders.
  - a comparison reads at most 2 000 000 entries per snapshot and lists at most
    50 000 changes; totals and the CSV file are complete.
  - they run one at a time with backups and the other operations of the app. A
    scheduled backup that is due meanwhile starts afterwards.
  - they are not available on the command line.
- **Backup health** uses the history of this computer. Backups made elsewhere,
  or by the CLI without the profile, do not count, and a renamed profile starts
  again at "no successful backup yet".
- **Not implemented:**
  - compression;
  - scheduling as an OS service or task (scheduled runs need the app open);
  - retention policies beyond "keep the newest N";
  - restoring permissions on Windows, and owners/ACLs/extended attributes;
  - hard-link detection (hard-linked files are stored once by deduplication
    but restored as separate files);
  - reading the repository with other tools;
  - a repair command (damaged data is reported but not rebuilt from the pack
    trailers);
  - mounting snapshots.
- Files are read while other programs may write to them. There is no snapshot
  of the source file system (VSS/LVM). Changed files are detected and marked,
  not prevented.
- Backend messages, such as OS error texts inside problem messages, are in
  English. Problem types, statistics, phases and all UI text are translated.
- The password is kept in memory while the app runs, and it is passed to the
  CLI bridge only in the browser test setup. The unlocked key of each
  encrypted repository is also kept in memory for scheduled runs until the
  app closes. Nothing is written to a keyring or to disk.
- Known format limits from the review ([docs/REVIEW-S5.md](docs/REVIEW-S5.md)):
  - a repository without encryption has no authentication;
  - deleting or re-inserting whole snapshot files in an encrypted repository
    is not detected;
  - verified markers are not authenticated.

## Layout

| Path | |
|---|---|
| `crates/openbackup-core` | `repo` (layout, metadata, locks, index), `pack` (pack writer, trailer), `crypto`, `backup`, `restore`, `verify`, `prune`, `snapshot`, `report`, `profiles`, `scan` (streams the entries of a snapshot), `search`, `compare` (with CSV export), `health`, `schedule` (intervals, missed runs, scheduler tick), `destination` (availability and mount checks), `fault` (fault injection, feature `fault-injection`), `fsutil`, `service::dispatch` |
| `crates/openbackup-cli` | `openbackup` binary: `init [--encrypt]`, `backup SOURCE [--exclude … --exclude-file … --full]`, `snapshots`, `ls`, `restore SNAPSHOT --target DIR [--path …] [--conflict skip\|rename\|ask] [--dry-run]`, `verify [--snapshot …] [--metadata-only] [--sample PERCENT]`, `forget [--keep-last N] [IDS]`, `prune`, `unlock [--all] [--yes]`, `info`, `passwd`, `history`, `report`, hidden `ipc` |
| `app/` | Tauri 2 + React 19 desktop app with OpenUI (`incubator/openui`) |
| `bench/bench.py`, `bench/search.py` | benchmark scripts (backup and restore; search and compare) |
| [FORMAT.md](FORMAT.md) | repository format, cryptography, limits, locks, and why an own format |
| [docs/REVIEW-S5.md](docs/REVIEW-S5.md) | review of format and code by an AI agent, engine evaluation |

The CLI exits with 0 when the run completed, 3 for warnings, 4 when damage is
found, and 1 otherwise. The password comes from `--password-file`,
`OPENBACKUP_PASSWORD` or a prompt; the repository comes from `--repo` or
`OPENBACKUP_REPO`.

## Build and test

```bash
cargo test --workspace
cargo test -p openbackup-cli --features fault-injection          # fault injection at every write step
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy --workspace --all-targets --features openbackup-cli/fault-injection -- -D warnings
cargo fmt --all --check
CARGO_FEATURE_PURE=1 cargo check --target x86_64-pc-windows-msvc -p openbackup-core -p openbackup-cli
cd app && npm ci && npm run typecheck && npm test && npm run build
node e2e/ui.e2e.mjs                 # needs target/debug/openbackup (OPENBACKUP_BIN=<path>); SHOTS=<dir> saves screenshots
npx tauri build --debug --no-bundle
xvfb-run -a -s "-screen 0 1280x800x24" node e2e/native.e2e.mjs   # NATIVE_APP=<binary>, OPENBACKUP_DATA=<dir> optional
npm run tauri dev                   # desktop app, Vite port 5180
```

The browser test starts Vite on port 5200 with a dev-only bridge
(`/__bridge/<cmd>`). The bridge is active only when `OPENBACKUP_BRIDGE_DATA`
is set, and it runs `openbackup ipc` for every call. The native test uses
tauri-driver on port 4500 and sets `OPENBACKUP_SCHEDULER_TICK_MS=1000` so the
scheduler checks every second (default 30 s). Temporary folders are deleted
afterwards; `KEEP=1` keeps them.

## Screenshots

These are browser screenshots (Chromium through the e2e bridge, generated
data), from `SHOTS=../docs/screenshots node e2e/ui.e2e.mjs`:

- English, light, 1280×720: `openbackup-light-1280.png` (snapshots),
  `openbackup-restore-light-1280.png` (restore with conflict check),
  `openbackup-repository-light-1280.png`,
  `openbackup-verification-light-1280.png`,
  `openbackup-profile-schedule-light-1280.png` (profile with schedule),
  `openbackup-schedule-light-1280.png` (Schedule view),
  `openbackup-locks-light-1280.png` (lock removal dialog);
- German, dark: `openbackup-search-de.png` (Find a file),
  `openbackup-compare-de.png` (Compare snapshots),
  `openbackup-health-de.png` (health lines), `openbackup-settings-de.png`, and
  `openbackup-dark-{1280,1920,2560,3440,3840}.png` (restore view at
  1280×720, 1920×1080, 2560×1440, 3440×1440 and 3840×2160).

From the native test (WebKitGTK under Xvfb, 1280×800):
`openbackup-native-linux-webdriver.png` and `openbackup-native-linux-xvfb.png`.

## CI verification

The CI results below are from before session 5 (scheduling, locks, fault
injection, review fixes). The session 5 changes have not run in CI yet.

Last verified run before this section was written: [48395660217](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48395660217) on commit 10da19c, conclusion success.

- Linux (ubuntu-latest): 40 Rust tests, 11 vitest tests, 20 browser end-to-end tests, 6 native GUI tests (tauri-driver, Xvfb)
- Windows (windows-latest runner): 38 Rust tests, 11 vitest tests, 6 native GUI tests (msedgedriver, WebView2); NSIS and MSI installers installed, started and uninstalled by the installer smoke test
- Rust counts include Tauri mock-runtime tests; those are not GUI tests.
- Windows was verified only on the GitHub runner (Windows Server, virtual hardware). Standard user: in full regression run [48407692138](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48407692138) a new local account in the Users group only installed the NSIS build per user (no administrator rights), the app ran for 20 s as that user with its WebView2 process, and the same user uninstalled it. Not verified: physical Windows 10/11 PCs, an interactive desktop session of a standard user, display scaling of 125-200 % (the runner display is 1024x768). See ecosystem/WINDOWS-MANUAL-TEST.md.
- Builds are unsigned development builds.

On the Windows runner, msedgedriver (WebDriver for WebView2) dropped one typed character in the restore target field in every run, always at the same position ("openbackup-natie" instead of "openbackup-native"). The native test now types again and, if that also fails, sets the value through the input event and says so in the log. Whether a person typing on a real keyboard is affected is not known; not reproduced on Linux.

## Licence

Apache-2.0, see `LICENSE`.
