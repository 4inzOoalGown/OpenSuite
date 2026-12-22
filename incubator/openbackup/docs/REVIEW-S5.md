# OpenBackup review (session 5)

**This review was written by an AI agent (Claude) on 2026-12-10 during an
automated development session. It is not a human or independent security
audit.** The agent that reviewed the code also wrote most of it and fixed the
findings below. Nobody else has checked these findings. There was no fuzzing.
The cryptographic crates (`chacha20poly1305`, `argon2`, `blake3`, `getrandom`)
were not reviewed; only the way OpenBackup uses them was. Until an
independent person reviews the format and the code, and it has been used for
real, **OpenBackup must not be anyone's only backup.**

Scope: [FORMAT.md](../FORMAT.md) and the code for these areas: repository
layout, chunk storage, snapshot metadata, encryption and decryption, the key
file and its Argon2id parameters, restore, forget/prune and locks.

Line numbers in the "Where" column refer to the code **before** this session
(commit `ae9a6ac`, the last commit that touched `incubator/openbackup`). The
"Fix" column names the code and tests as they are now.

## Findings

| # | Severity | Where (before) | Finding | Fix or reason it is not fixed |
|---|---|---|---|---|
| 1 | High | `repo.rs:280` (`(None, _) => Keys::plain()`), `service.rs:33-37`, `openbackup-cli/src/main.rs:170-175` | **Encryption downgrade.** `config.json` is not authenticated. If someone with write access to the destination set `"encryption": null`, the CLI asked for no password, and the app opened the repository as unencrypted even when it sent a password. New snapshots were then written **in plain text** into a repository the user believed was encrypted, with no warning. | Fixed. `Repo::open` refuses a config without encryption when a password is given ("…says it is not encrypted, but a password was given…"). Without a password it refuses when the first snapshot or index file is not plain JSON (`plain_metadata_check`). The CLI passes the password whenever `--password-file` or `OPENBACKUP_PASSWORD` is set. In the app, the session remembers which repositories were encrypted and refuses a plain config for them later. Tests: `security.rs::tampered_config_is_refused`, `cli.rs::password_given_for_an_unencrypted_config_is_refused`. Not covered: a downgraded repository that has no snapshots or index yet, opened for the first time without a password. Nothing distinguishes it from a real empty unencrypted repository. |
| 2 | High | `crypto.rs:118-120` (`kek`) | **Unbounded KDF parameters.** `m_cost`, `t_cost` and `p_cost` were taken from the untrusted config and passed to Argon2 unchecked. A crafted config could make unlocking allocate up to 4 TiB or run for hours (denial of service). | Fixed. `KdfParams::validate`: memory 8·p KiB to 1 GiB, at most 10 passes, at most 16 lanes, salt 16 to 64 bytes. It runs when the config is read, at `init` and in `kek`. Tests: `crypto::tests::kdf_parameters_from_an_untrusted_config_are_bounded` (a 64 GiB request is refused in under 500 ms), `security.rs::tampered_config_is_refused`. |
| 3 | High | `repo.rs:172-196` (`read_config`), `backup.rs:343-347,438` | **Config values not validated.** The FastCDC min/avg/max came straight from the config, so a crafted value could cause a huge allocation or a panic in the chunker. `pack_target` was unchecked. A plain `hash` in an encrypted repository was not rejected, so chunk ids would reveal content. `config.json` was read without a size limit. | Fixed. `validate_config` checks: at most 64 KiB, the id is 32 hex digits, the chunker is exactly the v1 values, hash and seeding match the encryption, and `pack_target` is 1 to 64 MiB. Test: `tampered_config_is_refused` (Argon2 memory, passes and lanes, chunker, pack size, plain hash in an encrypted repository, downgrade with and without a password, oversized file). |
| 4 | Medium | `repo.rs:336` (`read_meta`), `repo.rs:441` (verified markers), `repo.rs:483` (lock files), `pack.rs:184-188` (trailer), `repo.rs:607` (`BlobReader`) | **Untrusted sizes drive allocations.** Index, snapshot, marker and lock files were read whole. A pack trailer could claim any length up to the file size. A blob length from the index (unauthenticated without encryption) was allocated up to 4 GiB before reading. | Fixed. `fsutil::read_limited`: index 128 MiB, snapshot 1 GiB, small files 64 KiB, trailer 128 MiB. `BlobReader` refuses lengths above the maximum chunk plus AEAD overhead ("impossible length"). Test: `security.rs::oversized_metadata_and_blobs_are_refused_before_allocation`. |
| 5 | High | `repo.rs:497-508` (`lock` calls `remove_stale_locks`), `backup.rs:462` (only heartbeat refresh) | **Locks of running operations could be deleted automatically.** Every `lock()` deleted locks whose heartbeat was older than 15 minutes, on any computer. Only the backup chunk loop refreshed the heartbeat. A long scan, a run of unchanged files, or a verify, prune or restore on another computer that took more than 15 minutes therefore looked stale. Its lock was removed without asking. `prune` could then delete packs that a running backup on another computer was about to reference. | Fixed. Each lock has a heartbeat thread (every 60 s) for its whole lifetime. Nothing removes locks automatically. Any conflicting lock, stale or active, refuses the operation, and the message says whether it looks stale and how to remove it. Removal is explicit: `openbackup unlock` lists the locks and asks for confirmation (`--yes` without a terminal; `--all` for locks that look active). The app shows a dialog with the lock list, and the service refuses `unlock` without `confirm: true`. Tests: `reliability.rs::locks_block_prune_during_backup_and_stale_locks_need_explicit_removal`, `cli.rs::after_kill…`, `cli.rs::backup_and_prune_processes_exclude_each_other`, `cli.rs::concurrent_backup_processes_do_not_corrupt_the_repository` (3 processes), `security.rs::concurrent_backups_from_two_threads_do_not_corrupt_the_repository`, mock runtime `locks_are_only_removed_with_confirmation`, browser e2e "locks: …". Consequence: after a crash, the stale shared lock does not block the next backup, but it blocks verify, forget and prune until the user removes it. |
| 6 | Low | `repo.rs:624-637` | Damage messages named only the first 8 bytes of the chunk id. | Fixed (full 64-digit id). Test: `security.rs::corrupted_encrypted_chunk_is_rejected_with_its_id_and_restore_continues`. |
| 7 | Low | `crypto.rs:176-177` (`rewrap`) | The key record was decoded with `unwrap_or_default`, and the nonce and ciphertext lengths were not checked. A damaged record gave a misleading "wrong password" instead of "damaged". | Fixed: `wrapped_key` requires a 24-byte nonce and 48 bytes of ciphertext. |
| 8 | Low | `repo.rs:556-563` (`tmp_files`), `prune.rs:204-207` | `write_atomic` leaves hidden `.<name>.<random>.tmp` files in `index/` and `snapshots/` after a crash. They were not listed, reported or cleaned. `prune` also ignored a failure to delete leftovers in `tmp/`. | Fixed. These files are counted as temporary files: verify reports them and prune deletes them. A failed delete becomes a `temporary_file` warning. Test: `faults.rs::prune_failing_at_every_step_…` (the template contains such a leftover). |
| 9 | Medium | design, FORMAT.md "Layout" | **Repositories without encryption have no authentication.** Metadata files are named by their hash, which detects bit rot, but anyone with write access can replace files consistently. | Not fixed. This is inherent without a key. The README says to use encryption when the destination is not trusted. |
| 10 | Medium | design | **Rollback and deletion are not detected in encrypted repositories.** Each snapshot and index file is authenticated, but nothing authenticates the *set* of files. Deleting a snapshot file, or putting back an old snapshot that was forgotten, goes unnoticed. restic has the same property. | Not fixed. Fixing it needs an authenticated manifest or counter, which is a format change. Recorded as a known limit. |
| 11 | Low | `repo.rs:436-471` (verified markers) | `verified/*.json` markers are plain, unauthenticated JSON, even in encrypted repositories. A planted marker on a newer snapshot moves the "protected" status away from the snapshot that really was verified. `forget` could then remove that one. | Not fixed. It needs write access to the destination, which already allows deleting anything. A proper fix would seal the markers with the data key, which is a format change. Recorded as a known limit. |
| 12 | Low | `restore.rs:280-284` (`set_mode`) | Restore applies the stored Unix mode including setuid, setgid and sticky bits, taken from the (possibly unauthenticated) snapshot. | Not fixed. tar and restic behave the same way. Files belong to the restoring user, so this matters only when restoring as root. Possible later change: mask with `0o777` unless asked. |
| 13 | Info | `crypto.rs` `seal` | Nonces: XChaCha20-Poly1305 with a fresh 24-byte nonce from `getrandom` (OS CSPRNG) for every object. A collision is negligible at 192 bits. | Verified by test `crypto::tests::nonces_are_random_and_never_repeat`: the same 1 MiB chunk sealed twice gives different output, and 20 000 nonces are unique. |
| 14 | Info | `restore.rs`, `repo.rs` `BlobReader` | AEAD failure: a damaged encrypted chunk fails authentication. The error names the full chunk id and the file. Restore skips that file, restores the others, and ends as "damage found". | Verified: `corrupted_encrypted_chunk_is_rejected_with_its_id_and_restore_continues`. |
| 15 | Info | `repo.rs` `read_meta` | Modified encrypted metadata, even when stored under its new hash name, fails AEAD with the role AAD (`snapshot` or `index`). | Verified: `security.rs::modified_encrypted_metadata_is_detected_even_under_its_new_hash_name`. |
| 16 | Info | `service.rs` dispatch | A wrong password fails before anything is written. | Verified: `security.rs::wrong_password_fails_without_writing_anything`. Nine commands were sent with a wrong password. Afterwards the repository tree was byte-identical, no target folder existed, and there were no history entries. |
| 17 | Info | `backup.rs`, `pack.rs` | Write order: packs (tmp, fsync, rename), then index, then snapshot last. | Verified with the `fault-injection` feature. An IO error at each write step of a backup (14 and 13 steps in two runs; the count depends on the random chunker key), and a process abort at each of 16 steps, never left a damaged repository or harmed the previous snapshot (`faults.rs`). |
| 18 | Info | `prune.rs` | Prune order: forget snapshots, write repacked packs and their index durably, delete old index files, then delete packs. | Verified. An IO error at each of the 11 prune steps (pack-write ×4, pack-rename, write, rename, delete ×4) and a process abort at each of 6 write steps never removed the last verified snapshot. It stayed restorable with identical SHA-256 (`faults.rs`). A forget that fails while deleting never removes the protected snapshot. |
| 19 | Info | `restore.rs` | Restore never overwrites silently: `create_new`, `.part` files, move without replacing, and overwrite only after an explicit per-file decision. | Reviewed; existing tests `restore_never_overwrites_silently`, browser and native e2e. |
| 20 | Medium | new in this session: network destinations | A scheduled run checks the destination before it writes. With "network share" ticked, it also checks that the recorded mount point is still mounted with the recorded file system type. A manual backup does no such check. It cannot write into an unmounted, empty mount-point folder, because `Repo::open` needs `config.json` and fails before writing. Creating a *new* repository there is still possible on purpose. | Behaviour as designed; tested in `schedule.rs::an_unmounted_network_share_is_detected_and_never_written_to` (simulated mount table). Real SMB/NFS mounts and Windows UNC paths were **not** tested. |

## Should OpenBackup use an established engine?

What was measured on 2026-12-10 (scratch project, `cargo tree -e normal
--prefix none --target x86_64-unknown-linux-gnu | sort -u | wc -l`, root
crate included in both counts):

- `rustic_core = "=0.14.0"` (the newest version on crates.io according to
  `cargo search`): **167** crates, including `tokio 1.54.1`, `zstd 0.14.5`
  (bundles the C library), `aes 0.8.4`, `scrypt 0.12.0` and `rayon 1.12.0`.
- `openbackup-core`: **52** crates.

`rustic_core` was not built or run in this session. Everything below about
its behaviour comes from its documentation and from the restic design
document, not from tests here.

Comparison:

- **restic format via `rustic_core` (Rust):**
  - For: the format has been used for years by many restic users, and two
    independent implementations exist (restic in Go, rustic in Rust). Its
    design is documented, and it has compression (repository version 2),
    `check`, `repair` and many retention options. Its failure modes are known
    from real use, which OpenBackup's are not.
  - Against: the crate is 0.x, so its API can still change. It needs 3× the
    dependencies, among them an async runtime and C code. The crypto is
    AES-256-CTR + Poly1305-AES with scrypt, older choices than
    XChaCha20-Poly1305 and Argon2id, but reviewed. The app's progress,
    cancellation, free-space and fault-injection hooks would have to be
    mapped onto its backend and progress traits.
- **borg** (Python and C) and **kopia** (Go): these are not Rust libraries.
  Using them means bundling and driving another program, and parsing its
  output. That is a heavier and more fragile integration for a desktop app.
  The borg 2 format also differs from borg 1.
- **OpenBackup v1 (own format):** about 5 800 lines of Rust in
  `openbackup-core` now (4 300 before this session). It is small and fully
  controlled, and every guarantee has a test, including fault injection at
  every write step. But it was designed and reviewed only by AI agents, has
  never been used for real, and has the open format-level limits #9 to #11
  above.

**Recommendation.** For reliability, an established format beats a new one.
Plan to move **new** repositories to the restic format through `rustic_core`,
but only after a spike proves that the app's guarantees hold on top of it.
Until then, keep OpenBackup v1 and do not present it as a primary backup.

Reasons:

1. Data safety depends mostly on failure modes found in real use. restic's
   format has that history; OpenBackup's does not.
2. Format-level gaps (#10, #11) are already solved or documented in restic.
   Fixing them here means designing a v2 format, which is again unreviewed.
3. The UI, scheduling, destination checks and reports are OpenBackup's own
   value. They sit above the engine (`service::dispatch`) and can stay.

A migration path that keeps old repositories readable:

1. Leave the v1 code in place, unchanged, for reading and writing existing
   repositories. Tell the two kinds apart on disk: v1 has `config.json` with
   `"format": "openbackup-repository"`; a restic repository has `config` and
   `keys/`.
2. Add a second engine behind the same service commands, behind a cargo
   feature. Run the existing guarantee tests against it: interrupted backup,
   interrupted prune, no silent overwrite, lock behaviour, and corruption
   detection with `check --read-data`. Make it the default for new
   repositories only when they pass.
3. Offer an explicit "copy to a new repository" action, never automatic:
   - for each v1 snapshot, oldest first, restore into a temporary folder and
     back it up into the restic repository with the original time and paths
     (where `rustic_core` allows setting them; not verified);
   - compare the SHA-256 of every file;
   - leave the v1 repository untouched, and let the user delete it.
4. Keep v1 read support for as long as v1 repositories may exist.

If the spike shows that `rustic_core` cannot keep these guarantees, the
alternative is to keep the own format and pay for an outside review plus
fuzzing of every read path (`config.json`, index, snapshot, trailer, pack
blobs). In both cases the warning stays: no only-backup use before an
independent review and real-world validation.
