# Ecosystem journal

## 2026-12-09: Foundation (Phase 0 and Phase 1)

### Inspected
OpenSuite 0.9.0 (Electron + React, GPL-3.0-or-later, 26 modules), OpenMesh, OpenShield, OpenVM, OpenDesk, OpenNull, OPENLUX. No other planned project has a public repository.

### Done
- `ecosystem/registry.json`: 65 entries (the 59 IDs A01–H02 from the assignment, which says 54, plus six existing repositories X01–X06), validator, generated dashboard, 5 tests.
- OpenUI (`incubator/openui`): tokens, light and dark themes, contrast check (54 pairs), CSS components, behaviours, docs page, 6 tests.
- OpenHub (`incubator/openhub`): signed catalogue core, CLI, Tauri desktop app.
- CI workflow `.github/workflows/incubator.yml` (not yet run on GitHub).
- ADRs 0001–0004.

### Verified in this session (Linux x86_64)
- `cargo test`: 18 core integration tests and 1 CLI end-to-end test pass. `cargo clippy -D warnings` clean for core, CLI and desktop crate.
- UI: `tsc` clean, 10 vitest tests pass, `vite build` passes, 20 Playwright checks pass (setup, install, MSI handling, update, rollback, uninstall, tampered catalogue, keyboard, German, dark, five resolutions, no console errors).
- Desktop: `cargo build -p openhub-app` compiles; the native window started under Xvfb, read state through Tauri IPC and showed the verified catalogue and an installed app (screenshot inspected).
- Layout problems found by screenshots and fixed: name column collapsing at 1280 px, columns drifting apart at 3440 px, misaligned name cell, overflowing values in the detail pane, toast pile-up. A table-width check was added to the e2e test.

### Not verified
- Any Windows build, installer, or run of OpenHub on Windows.
- Downloads over real HTTPS (tests use local files).
- Native window interactions beyond start-up (install from the native UI, launch).
- The CI workflow itself.
- Name conflicts (from general knowledge only).

### Next
Run CI on GitHub, fix what the Windows job reports, create the OpenHub and OpenUI repositories and split them out, then start Phase 2 with OpenSearch.

### Late additions (same day)
- HTTPS connect (20 s) and read (60 s) timeouts in `openhub-core` (no test covers them).
- Two core tests: tampered cached catalogue, overview view model (core suite now 18).
- Screenshots committed under `incubator/openhub/docs/screenshots/`.
- `HANDOVER.md` written at the repository root for external review.
