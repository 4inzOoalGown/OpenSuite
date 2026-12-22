# OpenSearch (working name)

Finds files and folders by name on the folders you choose. Incubating inside OpenSuite; not released.

The name collides with Amazon's OpenSearch project, so it is a working name only and must change before any release (see the ecosystem registry name check).

## What it does

- Index chosen folders into a local SQLite database (WAL mode): names, folders, size, modified time, type
- Name search: several words must all match, `*`/`?` wildcards, `folder/part` matches the path, optional regular expressions and full-path matching
- Words of 3 or more characters use an FTS5 trigram index over the lower-cased name, and the original match is checked again on every candidate, so results are the same as the plain scan (checked by a randomised equivalence test). Shorter words, wildcard-only terms, regular expressions and very common words (more than 1 in 20 entries match the trigram query) use the scan instead, because it is faster there
- Filters: type, extensions, size ranges, modified date ranges, folder; sorting by name, folder, size, date, type
- Paging with a page size; a keyset cursor (`next` in the result) for the following pages, offset paging still works
- A newer search cancels the older one still running (request ids plus the SQLite interrupt handle); the cancelled one answers `cancelled`
- Automatic indexing: a watcher (`notify`, native change notifications, 400 ms debounce) applies create, modify, delete and rename events, including folder renames that update every entry below the folder. Each event is checked against the file system before it is written, exclusions apply, unreadable new folders are skipped and counted. A full reconcile rescan runs when watching starts, when the event queue overflows and after watcher errors; a folder that disappears is retried. Writes run on one writer thread in short transactions, so searches keep working while changes are applied
- Incremental re-indexing on request: only added, changed and removed entries are written
- Optional content search, per folder, off by default: text files (txt, md, json, xml, csv, rs, ts, tsx, js, py, c, h, cpp, cs, java, go, toml, yaml, yml, ini, sh, ps1) and documents (pdf, docx, xlsx, pptx, odt, ods, odp) are read. Text files above the size limit of the folder (default 1 MB, 1 KB to 64 MB) and text files that contain a NUL byte are skipped; text is read as lossy UTF-8, or as UTF-16 when the file starts with a byte order mark. Text is stored in an FTS5 `unicode61` table. Search with `content:<words>` in the search box (name words before it still apply) or the Contents button; results show a snippet with the match marked. Exclusions apply. Nothing is uploaded or sent anywhere
- Documents have their own fixed limits: files up to 50 MB, 128 MB unpacked (PDF: 64 MB per page and for packed objects, 8 million objects), 30 to 60 seconds, and the first 4 MB of text. Each document is read in its own thread, so a broken, password protected, oversized or panicking file is skipped and counted, and indexing goes on. Skipped documents are not tried again until they change. Footnotes, sheet names and PDFs that only restrict printing or copying are included
- Exclusions by name pattern (`node_modules`, `*.tmp`) or full path; matching entries are removed at once
- Unreadable folders are skipped and counted; symbolic links and Windows junctions are recorded but never followed; directory identity is tracked to stop loops
- Saved searches and recent searches
- Desktop app: watching starts automatically (can be turned off in Settings), watcher state in the status bar, content toggle with a Match column and a detail strip, results load while scrolling, virtualised result list, open, open containing folder, copy path/name, context menu and keyboard use, German and English, light and dark theme, interface size
- Opening is only allowed for paths that are in the index

Not done:
- Content search has no OCR: scanned PDF pages have no text. Not read either: old binary formats (doc, xls, ppt), macro-enabled files (docm, xlsm, pptm), speaker notes, comments in docx/xlsx/pptx, headers and footers in docx, PDF form fields, annotations and text inside PDF form objects (some stamps and watermarks). Dates in xlsx are found only as the stored number. UTF-16 files without a byte order mark are treated as binary
- The memory for one document is limited only indirectly: a PDF made for the purpose reached 1.2 GB before the limits applied
- Windows: files that are only in the cloud (OneDrive and similar) are recognised by their file attributes; their contents are not read, so nothing is downloaded. They are counted and read once they are on the computer. Not tested with a real OneDrive folder
- No previews
- A rescan (and the watcher's reconcile) holds the folder's known entries in memory: 25 MB peak for 100 000 entries measured, more for larger folders (see BENCHMARK.md)
- No NTFS MFT reader (the walker is behind the `Walker` trait for that)
- Non-UTF-8 path names are stored lossily
- The watcher on Windows (ReadDirectoryChangesW through `notify`) and macOS (FSEvents) has not been run; only Linux inotify and the polling backend are tested. Very large trees on Linux need enough inotify watches (`fs.inotify.max_user_watches`, one per folder); if setting up the watch fails the folder is reported and can be watched with `opensearch watch --poll <seconds>`

Database schema version 3; an index from an older version is migrated when it is opened and nothing is lost. For folders with content search on, documents and UTF-16 files that were already known are read at the next index run or when watching starts.

## Layout

| Path | |
|---|---|
| `crates/opensearch-core` | index, walker, query engine, watcher, content index, document text extraction (`extract/`), `service` layer with `dispatch` and `Service` |
| `crates/opensearch-cli` | `opensearch` binary: `roots` (lists; `add`, `remove`, `set <id> --content on\|off --max-size <bytes>`), `exclude`, `index`, `watch`, `search` (`--content`, `--all`, `--json`), `stats`, `bench`; hidden `ipc` and `serve` (JSON lines, used by the browser end-to-end test) |
| `app/` | Tauri 2 + React desktop app using OpenUI |

## Command line

```bash
opensearch roots add ~/Documents
opensearch roots set 1 --content on
opensearch index
opensearch search invoice 2026
opensearch search content:quarterly budget
opensearch search --all --json report > hits.jsonl
opensearch watch            # until Ctrl+C, prints each applied batch and the totals
```

## Build and test

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cd app && npm ci && npm run typecheck && npm test && npm run build
cargo build -p opensearch-cli && node e2e/ui.e2e.mjs
npx tauri build
```

`tests/documents.rs` in the core builds small files of every document format plus broken, encrypted and bomb-like ones, and checks search, limits, the migration of an older index and the watcher.

The browser end-to-end test drives the React UI in Chromium against the real `opensearch` binary through `opensearch serve`; opening files and the folder picker are desktop-only and are not covered there.

Minimum Rust version: 1.91 (needed by `notify-debouncer-full` 0.8).

Performance: see [BENCHMARK.md](BENCHMARK.md).
