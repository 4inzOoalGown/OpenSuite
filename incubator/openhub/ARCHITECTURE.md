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

This is a reduced form of the TUF ideas (threshold, expiry, monotonic version). It has no separate root/targets/snapshot/timestamp roles yet; key rotation is a manual client re-initialisation (see SECURITY.md).

## Data folder

```
<root>/
  config.json        sources, trusted keys, threshold, channel, platform
  state.json         highest accepted sequence, installed apps
  catalog.json       last verified signed catalogue (re-verified on every load)
  history.jsonl      append-only action log
  apps/<id>/<ver>/   unpacked versions (current + up to 2 previous)
  downloads/         verified installers (msi/nsis)
  staging/           temporary download and unpack area
```

## Install flow

1. `plan()` picks the release for the configured channel (`experimental` includes `stable`) and platform.
2. The artifact is streamed into `staging/`, counting bytes and hashing. If the size exceeds the declared size or the hash differs, the file is deleted and the action fails.
3. `zip`: unpacked into `staging/<id>-<ver>/` with path checks (`enclosed_name`), an entry limit (200 000) and a total size limit (16 GiB). The folder is then renamed to `apps/<id>/<ver>/` and `state.json` is written. Older versions beyond two are removed.
4. `msi`/`nsis`: the verified file is moved to `downloads/` and reported as ready. OpenHub does not run it.
5. Every action is appended to `history.jsonl`.

Rollback switches `state.json` back to the most recent kept version. Uninstall removes `apps/<id>/` after confirmation.

## Desktop application

The Tauri shell exposes a small set of commands (`get_status`, `setup`, `refresh`, `install`, `rollback`, `uninstall`, `launch`, `history`, `set_channel`) that call `openhub-core` directly. One action runs at a time. The UI is React with OpenUI styles; it renders a single `Overview` object produced by `openhub_core::view::overview`, which is also available as `openhub overview` for tests and scripts.

The **Ecosystem** view is read from `ecosystem/registry.json` at build time and shows development state only; it does not imply that releases exist.
