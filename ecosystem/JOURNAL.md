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

## 2026-12-09: Session 2

### Done
- OpenHub 0.2.0: data-folder lock, recovery journal, per-version integrity records, download cancel and retries, multi-key trust, shared service layer, native command tests on Tauri's mock runtime, fault-injection crash tests; zip 9 and ed25519-dalek 3 for seven RUSTSEC advisories.
- New: OpenSearch (A07), OpenClean (A03), OpenMonitor (A04) with desktop apps; OpenDisk (A02) as a CLI.
- `@openui/react` shared by all four desktop apps; LICENSE files; CI extended to 14 jobs.

### Verified
- CI run 48294634644 on 6ae9eb8: 14/14 jobs passed (Linux and Windows), including unsigned MSI/NSIS builds for four apps.
- Local: 207 tests and e2e checks pass; cargo audit and npm audit run (only unmaintained warnings left).

### Not verified
- Any installer on a real Windows desktop; native windows of the new apps; real hardware beyond the cloud VM; cold-cache performance.

Details: `ecosystem/handover/SESSION-2.md`.

## 2026-12-09: Session 3

### Done
- OpenClean: atomic quarantine journal with crash recovery, verified cross-volume copy, conservative selection; nine findings of an independent agent review fixed with tests.
- OpenHub: proxies, CA settings, resumable downloads, Start-menu entries, Authenticode status, TRUST.md; review fixes.
- OpenDisk desktop app and Windows storage queries; OpenSearch watcher, trigram and content index; OpenMonitor processes, GPU, alerts, recording.
- New: OpenRecover (A01), image-based file carving.
- Native GUI tests (tauri-driver + WebKitWebDriver under Xvfb) for all six apps; window check at five sizes; OpenUI visual regression tests.
- One CI workflow per app, weekly dependency audit; six private repositories filled with history on `claude/import-from-opensuite`.

### Verified
- CI on `8c5eb73`: all six apps pass on Linux and Windows, including native GUI tests on both and the Windows installer smoke (run IDs in `HANDOVER.md`, section F).
- Local: about 490 tests and checks pass on Linux.

### Not verified
- Any app on a real Windows desktop used by a person; real hardware; CI in the private standalone repositories (GitHub stopped starting jobs: spending limit or payment).

Details: `ecosystem/handover/SESSION-3.md`.

## 2026-12-09: Session 4

### Done
- New functional prototypes: OpenBackup (A08), OpenBench (A05), OpenGarage (G02), OpenParts (G07), OpenCalc (C05), OpenLearn (F05), OpenPrivacy (D07), OpenDriver (A06), OpenLauncher (E01).
- OpenClean: handle-based moves and removals, root and identity checks, file-by-file comparison after copies, safe partial-removal recovery, quarantine limits.
- OpenHub: TUF metadata through tough with 75 attack tests; code-signing plan; Authenticode check with a throw-away certificate in Windows CI.
- OpenRecover: MBR/GPT, FAT and NTFS listing and recovery from images. OpenDisk: drive health with sources. OpenMonitor: throttling, capped history, tray, measured memory and CPU.
- CI: MSI and NSIS smoke for every app, native window sizes at five resolutions and 2x scale, standard-user and Windows scale checks in the full regression, weekly audit for all 15 apps.
- Unsigned preview builds with SHA-256 collected as one CI artifact.

### Verified
- OpenSuite CI: all 15 apps pass on Linux and on the Windows runner (run IDs in `HANDOVER.md`, section F).
- Linux window sizes 1280x720 to 3840x2160 and 2x scale pass for all 15 apps.

### Not verified
- Any app on a physical Windows PC; Windows display scaling (runner display too small); real drives, GPUs and game stores; CI in the private standalone repositories (billing).

Details: `HANDOVER.md` and `ecosystem/handover/SESSION-4.md`.
