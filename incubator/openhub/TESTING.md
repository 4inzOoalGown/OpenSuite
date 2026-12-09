# OpenHub testing

| Suite | Command (from `incubator/openhub`) | Covers |
|---|---|---|
| Core integration | `cargo test -p openhub-core --test hub --test launch` | 29 tests in `hub.rs` (30 on Windows) and 1 Unix-only test in `launch.rs`, which starts real processes and runs in its own test binary: locking (busy error, 6 threads × 25 mixed operations without corruption), cancellation, recovery after interruption, reinstall backup restore, installed vs available integrity metadata surviving catalogue removal, 2-of-N threshold, trust add/remove validation, installer retention; plus signing, threshold, key ID check, expiry, rollback protection, tampering, size/hash mismatch, zip slip, missing entry, install/update/rollback/uninstall, kept versions, channels, history, entry path resolution, installer download only, URL scheme policy, tampered cached catalogue, overview view model, a second catalogue with the same sequence, key removal never lowering the threshold, launch failure reporting (Unix) |
| HTTPS and proxies | `cargo test -p openhub-core --test net` | 17 tests against a local HTTPS server with a CA generated per run (rcgen): private CA accepted; unknown CA, other CA, system store, wrong host name and expired certificate rejected before any request; redirect to HTTP refused; HTTP 404 named; HTTP CONNECT proxy and HTTPS proxy; proxy asking for credentials (407); unreachable proxy; interrupted download resumed with `Range`; partial file kept across a failed run; server without ranges; corrupted partial file; invalid proxy and CA settings |
| Windows only | `cargo test -p openhub-core --test windows` and the Windows test in `tests/hub.rs` | Start menu shortcut written and read back through the shell (IShellLinkW); Start menu entry follows install, update, rollback and uninstall; Authenticode: the unsigned test executable is reported unsigned; a signed system program is valid and a copy with one changed byte is not (skipped if no signed sample exists). Runs only on the Windows CI runner |
| CLI end-to-end | `cargo test -p openhub-cli` | keygen → sign → init → refresh → install → update → rollback through the real binary; a second process gets `busy` while the lock is held; `ipc` uses the shared service; `cancel` on stdin stops a 16 MB download cleanly |
| Crash recovery | `cargo test -p openhub-cli --features fault-injection` | the binary aborts itself at after-download, after-extract, after-move, after-state and uninstall-after-state; the next process recovers a consistent state |
| Native commands | `cargo test -p openhub-app` | Tauri commands through the real IPC handler on Tauri's mock runtime: setup (bad key, 1 key), refresh, install with progress events, update, rollback, uninstall, settings validation, launch (the started script writes a marker file), cancel reset, busy lock error |
| Lint | `cargo clippy --all-targets -- -D warnings` | |
| UI unit | `cd app && npm test` | state model, filters, counts, Swiss/British size and date formats, translation completeness |
| UI types | `cd app && npm run typecheck` | |
| UI end-to-end (browser) | `cargo build -p openhub-cli && cd app && npm ci && node e2e/ui.e2e.mjs` | 25 checks in Chromium against the real CLI through a development bridge (see below) |

## UI end-to-end test

`e2e/ui.e2e.mjs` creates a temporary key and a signed test catalogue (`e2e/fixture.mjs`), starts Vite with `OPENHUB_BRIDGE_ROOT` set, and drives the interface with Playwright. In this mode the Vite plugin in `vite.config.ts` forwards each UI command unchanged to `openhub ipc <command> <json>`, which calls the same `service::dispatch` the Tauri commands use. The bridge contains no logic of its own; `launch` is refused there and progress events are not forwarded, so the progress bar is only exercised natively. The bridge only exists in the development server when that variable is set; it is not part of production builds.

It checks setup and key validation, listing, the experimental-only label, zip install, MSI download without execution, update all, rollback and uninstall confirmations, the versions and integrity tabs, refusal of a tampered catalogue while the previously verified one stays usable, keyboard navigation, history, the ecosystem view, settings (installer retention, adding and removing a trusted key, threshold choices), stopping a running 96 MB download, toasts staying inside the list panel, pane sizes surviving a reload, interface size 150 %, German and dark theme, untruncated summaries, absence of horizontal overflow at 1280×720, 1920×1080, 2560×1440, 3440×1440 and 3840×2160, and absence of console errors.

Set `SHOTS=<folder>` to save screenshots. Playwright 1.63.0 is a pinned dev dependency; its Chromium has to be installed once (`npx playwright install chromium`). These are browser tests on Linux, not tests of the native window.

## Not covered

- The native window itself (WebView2/WebKitGTK rendering) is not driven by automated tests; commands are tested on Tauri's mock runtime, which runs the real command handlers and IPC permission checks but no webview.
- HTTPS is tested against a local server only, not against a real CDN; SOCKS proxies, the Windows system proxy setting and proxy authentication with credentials are not tested.
- Windows-specific behaviour (paths, MSI handling) is tested only by the CI matrix, not locally.
