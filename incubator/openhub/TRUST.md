# OpenHub trust model

This document describes what OpenHub trusts, how update metadata is verified with The Update Framework (TUF), how existing installations move from the signed catalogue to TUF, and which test covers which attack. See SECURITY.md for the key ceremony and local data safety, and WINDOWS-CODE-SIGNING.md for Authenticode.

## Four separate checks

OpenHub keeps four checks apart in its data model, in the CLI output, in the desktop UI (Integrity tab, install messages) and in this document. None of them replaces another.

| Check | Question it answers | Where it is recorded | Enforced |
|---|---|---|---|
| Package checksum | Is the downloaded file exactly the one listed (size and SHA-256)? | `InstalledArtifact.size`, `sha256` | always; a mismatch deletes the file |
| Update metadata | Did the publishers list this file in metadata that passed all signature, threshold, expiry and rollback checks? Signed catalogue (format 1) or TUF (format 2) | `InstalledArtifact.sequence`, `key_ids`, and for TUF `metadata` (root, timestamp, snapshot and targets versions) | always |
| Executable signature (Authenticode) | Does the Windows `.exe`/`.msi` carry a valid Authenticode signature, and by whom? | `InstalledArtifact.authenticode` | shown; enforced only through the next row |
| Trusted publisher | Is the Authenticode signer the publisher the verified metadata names for this artifact (`publisher` field)? | `InstalledArtifact.publisher` | when the artifact names a publisher: a missing, invalid or different signature deletes the file and refuses the install. On Linux and macOS it is reported as not checked |

Records written by older versions have no `metadata`, `authenticode` or `publisher` fields; they stay valid and are shown as "not recorded".

## Formats

| | Format 1: signed catalogue | Format 2: TUF repository |
|---|---|---|
| Config | `"format": "signed"` (default when the field is missing) | `"format": "tuf"` |
| Trust anchor | `trusted_keys` and `threshold` in `config.json` | `tuf/root.json` (the newest verified root) |
| Source | `https://…/catalog.json` or a local file | `https://…/repository` or a local folder containing `metadata/` and `targets/` |
| Catalogue | Ed25519 envelope around a schema 1 catalogue with `sequence` and `expires` | TUF target `catalog.json`, schema 2, without `sequence` and `expires` |
| Catalogue sequence shown | `sequence` | version of `targets.json` |
| Catalogue expiry shown | `expires` | the earliest expiry of root, targets, snapshot and timestamp |

### Catalogue schema 2

```json
{ "schema": 2, "issued": "2026-12-09T00:00:00Z", "apps": [ … same app and release objects as schema 1 … ] }
```

Rules on top of schema 1 (`tuf::catalog_from`):

- A relative artifact `url` must be a plain target name (no `/` or `\`) that is listed in the verified `targets.json` with the same length and SHA-256; otherwise the whole refresh is refused. With consistent snapshots the download name is `<sha256>.<name>`.
- `https://` artifact URLs are allowed; they are covered by the catalogue's own SHA-256 only, not by a TUF target entry.
- An artifact may name `publisher` (the expected Authenticode signer, exact match).

## TUF implementation

### Library evaluation

| Crate | Version checked (crates.io, 2026-12-09) | Status | Verdict |
|---|---|---|---|
| `tough` (awslabs) | 0.24.1, released 2026-12-08; 0.24.0 2026-07-10, 0.23.0 2026-06-18, 0.22.0 2026-04-24; MIT OR Apache-2.0; about 3.4 million downloads | maintained by AWS for Bottlerocket, regular releases | **used** |
| `tuf` (rust-tuf) | 0.3.0-beta14, 2025-10-20 | still beta, few downloads | not used |
| `sigstore-tuf` | 0.18.0, 2026-12-03 | client for the Sigstore trust root | not used: tied to Sigstore's repository layout |
| `libdd-tuf`, `tuffet` | 0.3.1, 0.1.0 | small, single-purpose | not used |
| `tuftool` | 0.17.1 | command-line tool built on tough | not used in the client; publishing tooling candidate (see below) |

What fits in `tough` 0.24.1 (used with `default-features = false`, so its reqwest HTTP client is not built):

- Root, targets, snapshot and timestamp roles with thresholds; duplicate key IDs and duplicate signatures by one key are refused.
- Root rotation as a chain: version N+1 must be signed by a threshold of the keys in N and of the keys in N+1, and must be exactly N+1. `max_root_updates` limits the walk.
- Expiry of every role (system clock), refusal of a clock that went back since the last run (`latest_known_time.json` in the datastore).
- Rollback protection for timestamp and snapshot against its datastore, snapshot role versions never decreasing, targets version must equal the one pinned by snapshot.
- Fast-forward recovery (TUF 5.3.11): when the timestamp or snapshot keys change in a new root, the stored timestamp and snapshot are dropped.
- Consistent snapshots (`<version>.<role>.json`, `<sha256>.<target>`) and plain layouts.
- Size limits per role, hashes checked while streaming.
- A `Transport` trait: OpenHub plugs in its own transport, so the existing HTTPS rules stay in force (see Transport).
- Signing types (`SignedRole`, `KeySource`) used by the test repository generator; OpenHub contains no cryptography of its own. Verification and signing go through tough and aws-lc-rs; the legacy catalogue keeps ed25519-dalek.

What does not fit, and how OpenHub handles it:

| Gap | Handling |
|---|---|
| Pulls `aws-lc-rs` 1.19 / `aws-lc-sys` 0.47 (C code), `tokio` and `rustls` 0.23 with default features in addition to the `ring` provider OpenHub already uses | accepted; a dependency audit is still to do. The C build needs a C compiler for the target (MSVC on Windows). Without NASM on Windows x86_64 the prebuilt assembly objects shipped in `aws-lc-sys` are used (`prebuilt-nasm` feature, BUILD.md). A cross-check from Linux cannot compile the C part (TESTING.md) |
| Async API | `tuf::run` starts a current-thread tokio runtime on a scoped thread for each call, so it also works inside the async Tauri commands |
| Rollback state only in its datastore | OpenHub additionally keeps the last verified versions in `state.json` and refuses older ones, so deleting `tuf/datastore` does not allow a rollback (`check_progress`) |
| The root walk stops silently on any fetch error, not only "not found" | OpenHub's transport returns non-404 errors as a failing stream, so they reach the user instead of ending the walk early |
| No accessor for the raw bytes of the newest root | the transport records every `N.root.json` it fetched; the verified newest one becomes `tuf/root.json` |
| Expiry uses the system clock; no clock injection | tests produce expired metadata instead of moving the clock |
| Delegations (TAP 3) partly, TAP 4 (multiple repositories) not supported | not used: one targets role, mirrors are separate sources tried in order |

### Data layout

```
<data folder>/tuf/
  root.json          newest verified root (trust anchor for the next update)
  datastore/         tough's datastore: last timestamp, snapshot, latest known time
  current/metadata/  last verified timestamp, snapshot and targets
  current/targets/   last verified catalog.json
  work/              temporary; discarded after every update attempt
```

`state.json` gains `tuf` (versions, expiry, keys and threshold per role, root SHA-256, catalogue SHA-256 and length, targets signers, verification time, test-repository marker) and `sources` (per source: last attempt, last successful verification, last error, versions).

### Update

`Store::update` copies the datastore into `work/`, runs tough against the source with OpenHub's transport and limits (root 1 MiB, timestamp and snapshot 1 MiB, targets and the catalogue 16 MiB, at most 1024 root updates), reads `catalog.json` through tough (length and hash checked), compares all versions with `state.json`, validates schema 2 and every artifact against the targets entries, and only then replaces `datastore/`, `current/` and `root.json`. Any failure discards `work/`, leaves the previous verified state untouched, records the error for that source, and tries the next source. An interrupted replacement is completed or rolled back by the next process (`Store::recover`).

### Reading the cached metadata

Every read of the catalogue (`Hub::catalog`, used by list, plan and install) loads `current/` again through tough from `root.json`, offline, and refuses it if the versions, the catalogue hash or the root hash differ from `state.json`, or if any role has expired. An install never uses metadata that has not passed this check, and the plan is refused if the verified state changed between planning and installing.

### Transport

HTTPS is a second layer, not the trust anchor.

- Only `https://` sources and redirects; plain HTTP is refused, including in redirects. A TUF source may also be a local folder.
- Certificate validation is always on. There is no setting to disable it. Roots are Mozilla's bundled list (default), the operating system store, or exactly the CAs in a PEM file.
- Proxies: `system`, `off`, or an `http://`, `https://` or `socks5://` address. The TUF transport is the same `Network` client as the catalogue and package downloads, so these settings apply to metadata too.
- A 404 is "file not found" for tough (end of the root chain); every other HTTP or TLS error is reported with the address.
- Metadata files are capped at 16 MiB before tough's own per-role limits.

## Migration from the signed catalogue

Existing data folders keep working without change: `format` defaults to `signed`, and all new fields are optional.

To switch a data folder (CLI `openhub trust tuf --source <repository>`, or Settings, "Switch to a TUF repository"):

1. OpenHub fetches `1.root.json` from the repository.
2. It accepts it only if at least `threshold` of the currently trusted Ed25519 catalogue keys signed it (the publishers sign the first TUF root with their existing catalogue keys; an Ed25519 key is the same key in both formats).
3. If they did not, the switch is refused and nothing changes. The user can trust a root file explicitly instead (`--root-file root.json`, or "Choose root.json…"); the confirmation shows the root version, expiry and SHA-256 to compare with the publisher over another channel.
4. The repository is verified completely in a staging folder (`tuf.new/`), following the root chain from version 1. Only after success are `tuf/`, `config.json` (`format`, `sources`) and `state.json` updated, and a `trust` entry is written to the history.
5. Installed applications, kept versions and their integrity records are not touched. Rollback to a version installed from the signed catalogue keeps working.

A new data folder can start directly with TUF: `openhub init --source <repository> --root-file root.json`, or "TUF repository with a root file" in the setup screen.

Publishers: keep publishing the signed catalogue until all clients have switched; then the catalogue keys are only needed to sign new first roots for clients that have not switched yet.

## Attacks and tests

All tests in `crates/openhub-core/tests/tuf.rs` run twice: `file::<name>` against a local folder repository and `https::<name>` against the local HTTPS test server (`tests/support`, a CA generated per run, the same transport as production). The repositories are generated per test with throw-away keys (`tuf::dev`).

| Attack | Status | Tests |
|---|---|---|
| Arbitrary software installation (forged metadata) | protected: threshold signatures on every role | wrong_signature_on_targets, wrong_signature_on_snapshot, wrong_signature_on_timestamp |
| Key compromise below threshold | protected | targets_below_threshold (one of two required keys; the same key twice) |
| Indefinite freeze | protected: timestamp expires after 1 day by default, every role has an expiry, also for the cached copy | expired_timestamp, expired_snapshot, expired_targets, expired_root, expired_cache_is_not_used |
| Rollback | protected per role, by tough's datastore and again by `state.json` (also when the datastore is deleted) | rollback_of_timestamp, rollback_of_snapshot, rollback_of_targets, rollback_of_root |
| Fast-forward | protected; recovery by rotating the affected role's keys in a new root, no manual reset on clients | fast_forward_timestamp_recovers_after_key_rotation, fast_forward_snapshot_recovers_after_key_rotation |
| Mix-and-match | protected: snapshot pins targets by hash and version, timestamp pins snapshot | mix_and_match_targets, mix_and_match_without_hashes, mix_and_match_plain |
| Endless data | protected: per-role size limits, target length | oversized_metadata, catalogue_longer_than_signed |
| Malicious mirror | protected: the mirror is refused, the next source is used, the error is kept for that source | malicious_mirror_falls_back |
| Wrong software installation | protected: catalogue entries must match the signed target entries; the download must match the checksum | catalogue_entry_differs_from_targets, catalogue_entry_not_in_targets, swapped_package_fails_checksum |
| Invalid repository metadata | the last verified state stays usable, the error is reported per source, the next refresh can succeed; nothing is installed from unverified metadata | invalid_metadata_keeps_last_trusted, tampered_cache_is_refused |
| Root rotation | the chain is followed (1→2→3, also by a client that starts at 1); a root not signed by the old threshold, not signed by the new threshold, or with a skipped version is refused | root_rotation_chain, root_rotation_not_signed_by_old_root, root_rotation_not_signed_by_new_root, root_rotation_version_skip |
| Migration | the first root must be signed by the legacy threshold; otherwise explicit trust is needed and nothing changes; installs and rollback survive | migration_with_legacy_key, migration_without_legacy_signature_needs_explicit_trust, migration_enforces_legacy_threshold |
| TLS | unknown CA refused before any request, also during migration; CONNECT proxy works | https_with_an_unknown_ca_is_refused, migration_over_https_with_an_unknown_ca_is_refused, tuf_metadata_through_a_connect_proxy |
| Key compromise at or above threshold | not protected (as in TUF); recovery by root rotation | – |
| Slow retrieval | partly: connect and per-read timeouts (20 s and 60 s), no minimum transfer rate | – |
| Extraneous dependencies | not applicable | – |

The signed catalogue (format 1) keeps its own tests in `tests/hub.rs` and `tests/net.rs`: threshold, expiry, sequence rollback, same sequence with different content, tampered cache, size and hash mismatch, zip slip. For that format fast-forward recovery stays manual (remove the key, reset `seen_sequence` in `state.json`).

## Test repository tooling

`openhub_core::tuf::dev::DevRepo` and the hidden `openhub dev` commands (`tuf-init`, `tuf-publish`, `tuf-rotate`, `tuf-timestamp`) create TUF repositories with keys generated on the spot. They refuse to run unless `OPENHUB_DEV_TOOLS=1` is set. Every root they write carries `"x-openhub-test-repository": true`; clients show a warning for such a root (CLI `trust`, status bar, Settings). The keys are stored unencrypted in `dev-repo.json` next to the repository. They are for tests only and never for a real catalogue.

Production publishing tooling (offline root signing, hardware keys, online timestamp signer) is not part of this change. `tuftool` (tough's command-line tool) is the candidate; nothing has been published with it.

## Roles and thresholds (production plan)

| Role | Keys | Threshold | Storage | Expiry |
|---|---|---|---|---|
| root | 3 | 2 | hardware tokens, offline, different people and places | 1 year |
| targets | 3 | 2 | offline | 3 months |
| snapshot | 1 | 1 | release machine, online | 1 week |
| timestamp | 1 | 1 | online signer | 1 day |

The first `root.json` is either signed by the existing catalogue keys (migration) or shipped with the application installer, which is then pinned by the installer's own Authenticode signature (WINDOWS-CODE-SIGNING.md).

## Rotation, revocation, compromise and recovery (TUF)

- Rotation of any role: publish root N+1 listing the new keys, signed by the threshold of the old root keys and of the new root keys. Clients follow the chain on the next refresh.
- Compromise of the timestamp or snapshot key: rotate that role in a new root; this also undoes a fast-forward by that key.
- Compromise of targets keys below threshold: rotate targets keys; above threshold: rotate and re-sign targets, users should review what was installed in between (history and integrity records show the targets version of each install).
- Compromise of root keys below threshold: rotate root keys. At or above threshold: the attacker can rotate root; recovery needs users to trust a new root file explicitly (`openhub trust tuf --root-file`).
- Loss of the local metadata: refresh again; the versions in `state.json` still refuse rollbacks.

## Assumptions

- The user's computer and the OpenHub data folder are not compromised. A local administrator can change `config.json`, `state.json` and `tuf/`.
- At least the threshold of each role's keys stays secret.
- The clock is roughly right; a clock far in the past makes expired metadata look valid, a clock far in the future refuses valid metadata. tough refuses a clock that moved back since the last run.
- Development and tests use only keys generated during the test run. No production key is created, requested or stored by this project or its CI.

## Not covered

- No transparency log of published metadata.
- The OpenHub application binary itself is not code-signed yet (plan: WINDOWS-CODE-SIGNING.md).
- Authenticode revocation is not checked online.
- Proxy credentials are stored in plain text.
- Production TUF publishing has not been done; no real repository exists yet.
