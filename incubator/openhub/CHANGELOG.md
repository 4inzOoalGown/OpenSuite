# Changelog

## 0.3.0 (unreleased)

- "On this PC": lists the Open ecosystem apps installed on this Windows computer (uninstall list, exact names, program inside its install folder) and starts them on request; marked as not installed or checked by OpenHub; starts and refusals are written to the history
- Version numbers aligned at 0.3.0 in Cargo, package.json, tauri.conf.json, installers and the ecosystem registry; the session 4 preview builds were named 0.1.0 although they already contained these changes
- TUF update metadata (format 2) with `tough` 0.24.1: root, targets, snapshot and timestamp roles, thresholds, expiry, root rotation chain, rollback protection in tough's datastore and in `state.json`, fast-forward recovery by key rotation, consistent and plain snapshots, size limits, OpenHub's HTTPS transport (TLS validation, proxy and CA settings unchanged)
- Catalogue schema 2 as the TUF target `catalog.json`; artifacts must match the signed target entries
- Recovery from invalid repository metadata: the last verified state stays usable, the error is stored per source, nothing is installed from unverified metadata
- Migration: `openhub trust tuf` and Settings accept a first root signed by the trusted catalogue keys, or a root file trusted explicitly; installed applications and integrity records are kept
- `init --root-file`, setup screen option for a TUF repository
- Integrity records and UI separate package checksum, update metadata, executable signature (Authenticode) and trusted publisher; optional `publisher` per artifact, enforced when named
- Settings: trust state per source (format, role versions, expiry, thresholds, root SHA-256, last attempt, last verification, last error), switch to TUF, trust another root file
- Test-only `openhub dev tuf-init|tuf-publish|tuf-rotate|tuf-timestamp` (requires `OPENHUB_DEV_TOOLS=1`, marks roots as test repositories)
- 75 TUF tests against a local folder and the local HTTPS server; WINDOWS-CODE-SIGNING.md

- Session 5: structured error codes (`OH-*`) with English and German explanations, a details dialog with copy button, and redaction of credentials in addresses and parameters
- Sources with name, address and enabled flag, validation with clear messages, connection test that saves nothing (`openhub sources`, Settings)
- Allowed signing keys per application (`publisher_keys`, `openhub trust publisher`), checked before any download
- File list per installed zip version, quick check in every overview, full SHA-256 check (`openhub verify-files`, "Check installed files")
- Download queue with pause, cancel (also across processes), retry, clear and restart rules (`openhub queue`, Downloads view); install progress in four stages
- Freshness of the update metadata (current, offline, refresh failed, expired) with age and expiry in a banner and the status bar; installs blocked on expired metadata; cached TUF expiry reported as `OH-EXPIRED`
- Update badge and line with installed → available version, release information block (version, date, size, SHA-256, signers, notes), installed applications kept in the list when they leave the catalogue
- Three trust items in the details pane: package verification, catalogue trust, executable publisher trust
- Read-only detection of other installations in the Windows uninstall list (current user and machine), marked "not installed by OpenHub"; not available on Linux and macOS
- Controlled test catalogue with five test packages (`openhub dev test-catalogue`, `test-catalogue-update`, `test-catalogue-expire`) and a loopback HTTPS server with a throw-away CA (`openhub dev serve`) for tests and demos
- "Open folder" for verified installers; OpenHub still never starts them

## 0.2.0 (development milestone, not released)

- Process-wide OS file lock with owner information and `busy` errors; operation journal and recovery of interrupted installs, rollbacks and uninstalls
- Download cancellation, retries with backoff for network errors, installer retention setting
- Per-version integrity record of the installed package (size, SHA-256, platform, catalogue sequence, signing keys, verification time), kept when the version leaves the catalogue
- Trust management: several keys, threshold, add/remove with validation (`openhub trust`, `openhub config`)
- Shared service layer used by the CLI (`openhub ipc`) and the desktop commands; native command tests on Tauri's mock runtime
- Desktop: Integrity tab compares installed and available package, Stop button for downloads, trust and retention settings, setup with several keys, interface size setting, persistent pane sizes, toasts inside the list panel, two-line names in narrow layouts

## 0.1.0 (development milestone, not released)

- Catalogue format, Ed25519 signing and verification with threshold, expiry and sequence checks
- Streaming SHA-256 verification with size limit; HTTPS-only network sources
- Zip installation with path and size limits, two kept versions for rollback
- MSI/NSIS artifacts downloaded and verified without execution
- `openhub` CLI: init, keygen, sign, verify, hash, refresh, list, info, install, updates, update, rollback, uninstall, history, launch, channel, overview
- Desktop application: library, details with versions and integrity, ecosystem view, history, settings, setup; German and English; light and dark theme
