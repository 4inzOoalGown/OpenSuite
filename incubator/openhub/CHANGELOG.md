# Changelog

## 0.2.0 (unreleased)

- Process-wide OS file lock with owner information and `busy` errors; operation journal and recovery of interrupted installs, rollbacks and uninstalls
- Download cancellation, retries with backoff for network errors, installer retention setting
- Per-version integrity record of the installed package (size, SHA-256, platform, catalogue sequence, signing keys, verification time), kept when the version leaves the catalogue
- Trust management: several keys, threshold, add/remove with validation (`openhub trust`, `openhub config`)
- Shared service layer used by the CLI (`openhub ipc`) and the desktop commands; native command tests on Tauri's mock runtime
- Desktop: Integrity tab compares installed and available package, Stop button for downloads, trust and retention settings, setup with several keys, interface size setting, persistent pane sizes, toasts inside the list panel, two-line names in narrow layouts

## 0.1.0 (unreleased)

- Catalogue format, Ed25519 signing and verification with threshold, expiry and sequence checks
- Streaming SHA-256 verification with size limit; HTTPS-only network sources
- Zip installation with path and size limits, two kept versions for rollback
- MSI/NSIS artifacts downloaded and verified without execution
- `openhub` CLI: init, keygen, sign, verify, hash, refresh, list, info, install, updates, update, rollback, uninstall, history, launch, channel, overview
- Desktop application: library, details with versions and integrity, ecosystem view, history, settings, setup; German and English; light and dark theme
