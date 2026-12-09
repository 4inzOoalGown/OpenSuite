# OpenHub testing

| Suite | Command (from `incubator/openhub`) | Covers |
|---|---|---|
| Core integration | `cargo test -p openhub-core` | 18 tests: signing, threshold, key ID check, expiry, rollback protection, tampering, size/hash mismatch, zip slip, missing entry, install/update/rollback/uninstall, kept versions, channels, history, entry path resolution, installer download only, URL scheme policy, tampered cached catalogue, overview view model |
| CLI end-to-end | `cargo test -p openhub-cli` | keygen → sign → init → refresh → install → update → rollback through the real binary |
| Lint | `cargo clippy --all-targets -- -D warnings` | |
| UI unit | `cd app && npm test` | state model, filters, counts, Swiss/British size and date formats, translation completeness |
| UI types | `cd app && npm run typecheck` | |
| UI end-to-end | `cargo build -p openhub-cli && cd app && node e2e/ui.e2e.mjs` | 20 checks in Chromium against the real CLI through a development bridge (see below) |

## UI end-to-end test

`e2e/ui.e2e.mjs` creates a temporary key and a signed test catalogue (`e2e/fixture.mjs`), starts Vite with `OPENHUB_BRIDGE_ROOT` set, and drives the interface with Playwright. In this mode the Vite plugin in `vite.config.ts` forwards each UI command to the `openhub` CLI, so the UI is tested against the same core code the desktop shell uses. The bridge only exists in the development server when that variable is set; it is not part of production builds.

It checks setup and key validation, listing, the experimental-only label, zip install, MSI download without execution, update all, rollback and uninstall confirmations, the versions and integrity tabs, refusal of a tampered catalogue while the previously verified one stays usable, keyboard navigation, history, the ecosystem view, German and dark theme, absence of horizontal overflow at 1280×720, 1920×1080, 2560×1440, 3440×1440 and 3840×2160, and absence of console errors.

Set `SHOTS=<folder>` to save screenshots. Playwright must be resolvable (`npm install --no-save playwright` or a global install with `NODE_PATH`).

## Not covered

- The native Tauri window and its IPC are not exercised by automated tests. `launch` is only tested in the core library.
- Real HTTPS downloads are not exercised in tests (all fixtures are local). The HTTPS client code path is covered only by compilation and URL policy tests.
- Windows-specific behaviour (paths, MSI handling) is tested only by the CI matrix, not locally.
