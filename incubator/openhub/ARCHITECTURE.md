# OpenHub architecture

## Catalogue

A catalogue is one JSON document listing applications, releases and per-platform artifacts. Publishers sign it; clients refuse anything unsigned, expired, older than what they have seen, or malformed.

```json
{
  "schema": 1,
  "sequence": 7,
  "issued": "2026-12-09T00:00:00Z",
  "expires": "2027-01-08T00:00:00Z",
  "apps": [{
    "id": "opensearch",
    "name": "OpenSearch",
    "category": "system",
    "summary": "Local file search",
    "homepage": "https://github.com/4inzOoalGown/OpenSearch",
    "license": "Apache-2.0",
    "releases": [{
      "version": "0.4.0",
      "channel": "stable",
      "published": "2026-12-08T00:00:00Z",
      "notes": "Faster indexing",
      "artifacts": [{
        "platform": "windows-x86_64",
        "kind": "zip",
        "url": "https://example.org/opensearch-0.4.0-win64.zip",
        "size": 12345678,
        "sha256": "…64 lowercase hex…",
        "entry": "OpenSearch.exe"
      }]
    }]
  }]
}
```

Rules enforced by `Catalog::validate`:

- `schema` must be 1; unknown fields are rejected everywhere.
- `id` is lowercase `[a-z0-9-]`, unique. Versions are SemVer, unique per app.
- `url` is `https://` or a relative path (resolved against the catalogue location). `http://`, `file://` and other schemes are refused.
- `sha256` is 64 lowercase hex characters; `size` is the exact byte count.
- `entry` is a relative path without `..`, absolute or drive components.
- `kind` is `zip` (unpacked and managed by OpenHub), `msi` or `nsis` (downloaded and verified, **never executed by OpenHub**; the user starts the installer).
- `platform` is `<os>-<arch>` as reported by Rust (`windows-x86_64`, `linux-x86_64`, `macos-aarch64`).

### Signed envelope

```json
{ "payload": "<base64 of the exact catalogue bytes>", "signatures": [{ "key_id": "3e4d63d082bd3b0d", "sig": "<base64 Ed25519>" }] }
```

The signature covers the raw payload bytes, so no JSON canonicalisation is needed. `key_id` is the first 8 bytes of SHA-256 of the public key, hex. Verification (`SignedCatalog::verify`) requires:

1. at least `threshold` valid signatures from distinct trusted keys (one key counts once),
2. `expires` in the future,
3. `sequence` ≥ the highest sequence this client has accepted (rollback/freeze protection),
4. a valid catalogue as above.

This format (format 1, `"format": "signed"`) is a reduced form of the TUF ideas (threshold, expiry, monotonic version) with manual key rotation.

### TUF repository (format 2)

With `"format": "tuf"` the source is a TUF repository (`metadata/`, `targets/`). `openhub_core::tuf` verifies root, targets, snapshot and timestamp with `tough` through OpenHub's own HTTPS transport, follows root rotations, and reads the target `catalog.json` (schema 2: `schema`, `issued`, `apps`; no `sequence` or `expires`). Relative artifact URLs must be targets listed with the same length and SHA-256. The targets version is used as the catalogue sequence, the earliest role expiry as the catalogue expiry. Details, migration and tests: TRUST.md.

## Data folder

```
<root>/
  config.json        format, sources (name, address, enabled), trusted keys, threshold,
                     allowed signing keys per application, channel, platform, network
  state.json         highest accepted sequence, installed apps with integrity records,
                     TUF state (versions, expiry, keys), per-source status, last refresh
  catalog.json       last verified signed catalogue (format 1, re-verified on every load)
  tuf/root.json      newest verified TUF root (format 2)
  tuf/datastore/     tough's rollback and clock state
  tuf/current/       last verified TUF metadata and catalog.json (re-verified offline on every load)
  history.jsonl      append-only action log (details redacted)
  integrity/<id>/<ver>.json  file list of an installed zip (path, size, SHA-256)
  queue.json, queue.lock     download queue and its lock
  openhub.lock, pending.json data-folder lock and the journal of an unfinished action
  apps/<id>/<ver>/   unpacked versions (current + up to 2 previous)
  downloads/         verified installers (msi/nsis)
  staging/           temporary download and unpack area
```

## Install flow

1. `plan()` picks the release for the configured channel (`experimental` includes `stable`) and platform.
2. The artifact is streamed into `staging/<id>-<ver>-<sha256 prefix>.part`, counting bytes and hashing. If the size exceeds the declared size or the hash differs, the file is deleted and the action fails. After a network failure the partial file is kept: the next attempt (up to `network.attempts`, default 3, in the same run, or a later run within 7 days) hashes the partial file again and asks the server for the rest with a `Range` request. A server that ignores the range sends the whole file again. A partial file that turns out wrong at the end is discarded and downloaded once more from the start. Cancelling deletes the partial file.
3. `zip`: unpacked into `staging/<id>-<ver>/` with path checks (`enclosed_name`), an entry limit (200 000) and a total size limit (16 GiB), hashing every file on the way. The file list is written to `integrity/<id>/<ver>.json`, the folder is renamed to `apps/<id>/<ver>/` and `state.json` is written with the SHA-256 of the file list. Older versions beyond two are removed with their file lists.
4. `msi`/`nsis`: the verified file is moved to `downloads/` and reported as ready. OpenHub does not run it.
5. On Windows with `start_menu` enabled, a Start menu entry `OpenHub\<name>.lnk` points to the entry program; it follows updates and rollbacks and is removed on uninstall.
6. Every action is appended to `history.jsonl`, including starts of applications: a program that exits with an error within 1.5 seconds is reported as failed with its exit code (and the meaning of common Windows codes such as a missing DLL).

Rollback switches `state.json` back to the most recent kept version. Uninstall removes `apps/<id>/` after confirmation.

Before step 2 the allowed signing keys for the application are checked (TRUST.md). Progress is reported in four stages (`Stage`: download, verify, extract, commit) with bytes done and total; the CLI prints them, Tauri emits `progress` events, `openhub ipc` writes them as JSON lines on stderr, and the queue stores them in `queue.json`.

The download queue (`openhub_core::queue`) runs these same steps for one item at a time (TRUST.md, "Download queue and interrupted operations").

## Desktop application

The Tauri shell exposes a small set of commands (`get_status`, `setup_hub`, `refresh`, `install`, `cancel`, `rollback`, `uninstall`, `launch`, `history`, `configure`, `use_tuf`, `test_source`, `verify_files`, `open_folder`, `queue_list`, `queue_add`, `queue_cancel`, `queue_retry`, `queue_clear`, `queue_pause`, `queue_restore`, `queue_run`) that call `openhub-core` through `service::dispatch`. Errors are returned as `ErrorInfo` objects (code, message, retryable). `open_folder` opens only `<root>/downloads` in the system file manager; nothing downloaded is ever started. One action runs at a time. The UI is React with OpenUI styles; it renders a single `Overview` object produced by `openhub_core::view::overview`, which is also available as `openhub overview` for tests and scripts.

The **Ecosystem** view is read from `ecosystem/registry.json` at build time and shows development state only; it does not imply that releases exist.
