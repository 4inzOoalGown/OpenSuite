# OpenSearch (working name)

Finds files and folders by name on the folders you choose. Incubating inside OpenSuite; not released.

The name collides with Amazon's OpenSearch project, so it is a working name only and must change before any release (see the ecosystem registry name check).

## What it does

- Index chosen folders into a local SQLite database (names, folders, size, modified time, type; no file contents)
- Instant name search: several words must all match, `*`/`?` wildcards, `folder/part` matches the path, optional regular expressions and full-path matching
- Filters: type, extensions, size ranges, modified date ranges, folder; sorting by name, folder, size, date, type
- Incremental re-indexing: only added, changed and removed entries are written; renames are a removal plus an addition
- Exclusions by name pattern (`node_modules`, `*.tmp`) or full path; matching entries are removed at once
- Unreadable folders are skipped and counted; symbolic links and Windows junctions are recorded but never followed; directory identity is tracked to stop loops
- Saved searches and recent searches
- Desktop app: virtualised result list, open, open containing folder, copy path/name, context menu and keyboard use, German and English, light and dark theme, interface size
- Opening is only allowed for paths that are in the index

Not yet: file-system watching (re-index runs on request), content search (FTS5), previews, an NTFS MFT reader (the walker is behind the `Walker` trait for that), non-UTF-8 path names are stored lossily.

## Layout

| Path | |
|---|---|
| `crates/opensearch-core` | index, walker, query engine, `service` layer with `dispatch` |
| `crates/opensearch-cli` | `opensearch` binary: `roots`, `exclude`, `index`, `search`, `stats`, `bench`, hidden `ipc` |
| `app/` | Tauri 2 + React desktop app using OpenUI |

## Build and test

```bash
cargo test
cargo test -p opensearch-app
cd app && npm ci && npm test && npm run build
cargo build -p opensearch-cli && node e2e/ui.e2e.mjs
npx tauri build
```

The browser end-to-end test drives the React UI in Chromium against the real `opensearch` binary through `opensearch ipc`; opening files and the folder picker are desktop-only and are not covered there.

Performance: see [BENCHMARK.md](BENCHMARK.md).
