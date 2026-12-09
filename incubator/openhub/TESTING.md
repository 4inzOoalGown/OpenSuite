# OpenHub testing

| Suite | Command (from `incubator/openhub`) | Covers |
|---|---|---|
| Core integration | `cargo test -p openhub-core --test hub --test launch` | 32 tests in `hub.rs` on Linux (one more on Windows) and 1 Unix-only test in `launch.rs`, which starts real processes and runs in its own test binary: locking (busy error, 6 threads × 25 mixed operations without corruption), cancellation, recovery after interruption, reinstall backup restore, installed vs available integrity metadata surviving catalogue removal, 2-of-N threshold, trust add/remove validation, installer retention; plus signing, threshold, key ID check, expiry, rollback protection, tampering, size/hash mismatch, zip slip, missing entry, install/update/rollback/uninstall, kept versions, channels, history, entry path resolution, installer download only, URL scheme policy, tampered cached catalogue, overview view model, a second catalogue with the same sequence, key removal never lowering the threshold, launch failure reporting (Unix) |
| TUF | `cargo test -p openhub-core --test tuf` | 75 tests: 35 scenarios run once against a local folder repository (`file::`) and once against the local HTTPS server (`https::`), plus 5 HTTPS-only tests. One scenario per attack row in TRUST.md: wrong signature on targets, snapshot and timestamp; below threshold; expiry of each role and of the cached copy; rollback of each role (also with the datastore deleted); fast-forward recovered by timestamp and snapshot key rotation; mix-and-match with hashes, without hashes and with plain snapshots; oversized metadata and an over-long catalogue; malicious mirror; catalogue entries not matching the targets; swapped package; invalid metadata keeps the last verified state and recovers on retry; tampered local cache; root rotation chain and three rotation failures; migration with the legacy key, without it (explicit trust), and the legacy threshold; unknown CA (refresh and migration), CONNECT proxy, a non-TUF address. Repositories are generated per test with throw-away keys (`tuf::dev`) |
| HTTPS and proxies | `cargo test -p openhub-core --test net` | 17 tests against a local HTTPS server (harness in `tests/support`) with a CA generated per run (rcgen): private CA accepted; unknown CA, other CA, system store, wrong host name and expired certificate rejected before any request; redirect to HTTP refused; HTTP 404 named; HTTP CONNECT proxy and HTTPS proxy; proxy asking for credentials (407); unreachable proxy; interrupted download resumed with `Range`; partial file kept across a failed run; server without ranges; corrupted partial file; invalid proxy and CA settings |
| Windows only | `cargo test -p openhub-core --test windows` and the Windows test in `tests/hub.rs` | Start menu shortcut written and read back through the shell (IShellLinkW); Start menu entry follows install, update, rollback and uninstall; Authenticode: the unsigned test executable is reported unsigned; a signed system program is valid and a copy with one changed byte is not (skipped if no signed sample exists). Runs only on the Windows CI runner |
| CLI end-to-end | `cargo test -p openhub-cli` | keygen → sign → init → refresh → install → update → rollback through the real binary; a TUF test repository made with `openhub dev`, `trust tuf` migration with the catalogue key, update from TUF metadata, timestamp key rotation, `init --root-file`; a second process gets `busy` while the lock is held; `ipc` uses the shared service; `cancel` on stdin stops a 16 MB download cleanly |
| Crash recovery | `cargo test -p openhub-cli --features fault-injection` | the binary aborts itself at after-download, after-extract, after-move, after-state and uninstall-after-state; the next process recovers a consistent state |
| Native commands (mock runtime, not GUI) | `cargo test -p openhub-app` | 5 tests. Tauri commands through the real IPC handler on Tauri's mock runtime: setup (bad key, 1 key), refresh, install with progress events, update, rollback, uninstall, settings validation, launch (the started script writes a marker file), cancel reset, busy lock error, `use_tuf` (invalid root refused, migration, installs kept, trust state and per-source error in the overview), setup with a TUF root |
| Lint | `cargo clippy -j 2 --workspace --all-targets --features openhub-cli/fault-injection -- -D warnings` | |
| Windows type check | see below | Rust code of `openhub-core`, `openhub-cli` (with tests) and `openhub-app` for `x86_64-pc-windows-msvc` |
| UI unit | `cd app && npm test` | 13 tests: state model, filters, counts, Swiss/British size and date formats, translation completeness, TUF version text, Authenticode and publisher texts, root file inspection (version, expiry, SHA-256) |
| UI types | `cd app && npm run typecheck` | |
| UI end-to-end (browser) | `cargo build -p openhub-cli && cd app && npm ci && node e2e/ui.e2e.mjs` | 29 checks in Chromium against the real CLI through a development bridge (see below) |

## UI end-to-end test

`e2e/ui.e2e.mjs` creates a temporary key and a signed test catalogue (`e2e/fixture.mjs`), starts Vite with `OPENHUB_BRIDGE_ROOT` set, and drives the interface with Playwright. In this mode the Vite plugin in `vite.config.ts` forwards each UI command unchanged to `openhub ipc <command> <json>`, which calls the same `service::dispatch` the Tauri commands use. The bridge contains no logic of its own; `launch` is refused there and progress events are not forwarded, so the progress bar is only exercised natively. The bridge only exists in the development server when that variable is set; it is not part of production builds.

It checks setup and key validation, listing, the experimental-only label, zip install, MSI download without execution, update all, rollback and uninstall confirmations, the versions and integrity tabs, refusal of a tampered catalogue while the previously verified one stays usable, keyboard navigation, history, the ecosystem view, settings (installer retention, adding and removing a trusted key, threshold choices), stopping a running 96 MB download, switching to a TUF test repository accepted by the catalogue key (role table, test-repository warning, per-source status, status bar), installing from TUF metadata with the four checks shown separately, a broken timestamp reported for the source while the last verified state stays in use and a retry succeeding, the SHA-256 confirmation before trusting a root file, German trust table with Swiss dates, toasts staying inside the list panel, pane sizes surviving a reload, interface size 150 %, German and dark theme, untruncated summaries, absence of horizontal overflow at 1280×720, 1920×1080, 2560×1440, 3440×1440 and 3840×2160, and absence of console errors.

Set `SHOTS=<folder>` to save screenshots. Playwright 1.63.0 is a pinned dev dependency; its Chromium has to be installed once (`npx playwright install chromium`). These are browser tests on Linux, not tests of the native window.

## Native window test

`e2e/native.e2e.mjs` starts the built desktop program (`npx tauri build --debug --no-bundle`) through `tauri-driver` and drives the real window over WebDriver (client: `incubator/openui/tools/webdriver.mjs`). On Linux it runs in WebKitGTK under Xvfb (`webkit2gtk-driver`, `xvfb-run`); in CI on Windows the release build runs in WebView2 through msedgedriver. It uses real Tauri IPC, not the bridge: setup with a signed test catalogue, install with native progress events, start of the installed program (on Linux the test script runs and ends; on Windows the shell script cannot start and the failure has to be reported), the history entry for that start, and the switch to a TUF test repository. The WebDriver port is 4522 (`WEBDRIVER_PORT` overrides it; tauri-driver also uses the next port for the native driver).

```
xvfb-run -a -s "-screen 0 1280x800x24" node e2e/native.e2e.mjs
```

CI also installs the NSIS package silently on Windows, starts the installed program, checks for a window and a WebView2 child process, takes a screenshot, and uninstalls it again (`.github/scripts/windows-installer-smoke.ps1`).

## Windows type check from Linux

`ring` and `aws-lc-sys` compile C code in their build scripts, which needs the MSVC toolchain. A plain `cargo check --target x86_64-pc-windows-msvc -p openhub-core` therefore fails on Linux in the `aws-lc-sys` (and `ring`) build script. To type-check the Rust code anyway, the two build scripts can be replaced by cargo's `links` overrides; nothing is compiled from C and nothing is linked, so this checks only Rust code:

```bash
A=$(ls -d ~/.cargo/registry/src/*/aws-lc-sys-0.47.0); W=x86_64-pc-windows-msvc
cargo check -j 2 --target $W -p openhub-core -p openhub-cli -p openhub-app --tests \
  --config "target.$W.aws_lc_0_47_0.rustc-link-lib=[\"aws_lc_0_47_0_crypto\"]" \
  --config "target.$W.aws_lc_0_47_0.rustc-cfg=[\"x86_64_pc_windows_msvc\"]" \
  --config "target.$W.aws_lc_0_47_0.include=\"$A/include\"" \
  --config "target.$W.aws_lc_0_47_0.libcrypto=\"aws_lc_0_47_0_crypto\"" \
  --config "target.$W.ring_core_0_17_14_.rustc-link-lib=[\"ring_core_0_17_14_\"]"
```

The real Windows build and the Windows tests run on the Windows CI runner.

## Not covered

- Mock-runtime tests in `app/src-tauri/tests` run the real command handlers and IPC permission checks but no webview; they are not GUI tests. The native window test above covers one main path, not every screen.
- Native dialogs, DPI scaling on Windows and persistence of window state across an install/uninstall cycle are not checked automatically.
- HTTPS is tested against a local server only, not against a real CDN; SOCKS proxies, the Windows system proxy setting and proxy authentication with credentials are not tested.
- Windows-specific behaviour (paths, MSI handling, Authenticode publisher enforcement with a real signature) is tested only by the CI matrix, not locally. The CI test certificate steps in WINDOWS-CODE-SIGNING.md are not in the workflow yet.
- TUF is tested against repositories generated by `tuf::dev`, not against repositories made by other tools (`tuftool`, python-tuf). Delegated targets are not used or tested.
- Clock manipulation (a clock that went back) is handled by tough's datastore but not tested here.
