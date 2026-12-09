# Handover report: Open ecosystem, session 1 (2026-12-09)

This report is self-contained. It describes what was built, what was verified, what was not, and what should happen next. "Verified" means a command was actually run in this session and its output was read. Everything else is marked unverified, incomplete or blocked.

---

## 1. Current development status

### 1.1 Original assignment (summary)
The owner (GitHub user `4inzOoalGown`) asked an autonomous agent to build an open-source ecosystem of desktop applications ("54 applications"; the assignment's own ID list A01–H02 actually contains **59**) plus shared infrastructure, with **OpenSuite** as the central repository. Key requirements:

- Inspect existing repositories first (OpenSuite, OpenNull, OpenMesh, OpenShield, OpenVM, OpenDesk) and keep their functionality.
- Repository naming `https://github.com/4inzOoalGown/<Project>.git`; check existence first; if repositories cannot be created, develop locally and document the setup.
- Phase 0: machine-readable central registry and dashboard of all projects plus a journal.
- Phase 1: **OpenUI** (shared UI design system), **OpenHub** (central software manager, "Zentrale Softwareverwaltung" with categories System, Security, Engineering, Network), shared config/logging/i18n/release infrastructure, security guidelines, documentation templates.
- Phase 2 onwards: OpenSearch first, then OpenClean, OpenGarage, OpenParts, OpenAsset, OpenPrivacy, OpenCalc, OpenLearn, OpenOCR, OpenDisk; later phases up to Phase 10.
- UI: professional, compact desktop look; no AI-style cards, gradients or emoji; light and dark themes; checked at 1280×720, 1920×1080, 2560×1440, 3440×1440, 3840×2160; German and English; Swiss formats.
- Constraints: never overwrite projects, force-push or delete repositories; never fabricate test results, screenshots, benchmarks or build reports; defensive security only; never execute unverified downloads; signed, verified updates; established crypto libraries only; explicit approval for destructive operations; no reproduction of copyrighted standards (NIN/IEC/EN); no redistribution of proprietary software; no unpublished/unverified releases.
- Owner preferences: commits authored only as `4inzOoalGown <254850417+4inzOoalGown@users.noreply.github.com>`, one short plain commit message line, no Co-Authored-By or other trailers; no explanatory AI-style comments in code (at most a short label).

### 1.2 What was actually implemented
Only **Phase 0** and **Phase 1 (partially)** were done:

| Item | State |
|---|---|
| Ecosystem registry + dashboard + journal + ADRs | Done, verified by tests |
| OpenUI design system | Functional prototype, verified by tests and screenshots |
| OpenHub core library + CLI | Functional prototype, verified by tests on Linux |
| OpenHub desktop app (Tauri 2 + React) | Functional prototype; UI verified in Chromium via a test bridge; native window only smoke-started on Linux |
| CI workflow for the incubator | Written and pushed, **never observed running** |
| Shared config/logging/release infrastructure as separate libraries | **Not started** (OpenHub has its own config and history log only) |
| Documentation templates for all projects | **Not started** (OpenHub and OpenUI have real docs that could serve as a template) |
| Any Phase 2–10 application (OpenSearch etc.) | **Not started** |
| New GitHub repositories | **Blocked**: the session could not create repositories |

### 1.3 Projects
- **Started:** OpenHub (H01), OpenUI (H02), ecosystem registry tooling.
- **Functional (in tests on Linux):** OpenHub CLI and core; OpenHub UI in a browser against the CLI; OpenUI.
- **Incomplete:** OpenHub (no Windows build, no real release hosting, no key rotation, no file locking, no proxy support), OpenUI (not packaged, not adopted by any other app).
- **Not started:** all 57 other assignment projects. Their registry entries hold *proposed* stacks and licences only.
- **Existing repositories (inspected, not modified):** OpenSuite (Electron 45 + React 19, v0.9.0, GPL-3.0-or-later), OpenMesh (Rust libp2p + Tauri), OpenShield (Rust + Tauri), OpenVM (Tauri, QEMU/Hyper-V), OpenDesk (Rust QUIC/SPAKE2), OpenNull (Electron browser), OPENLUX (v0.6.0). Their state in the registry comes from reading their files, not from building them.

---

## 2. Technical implementation

### 2.1 Repository, branch, commits
- Repository: `https://github.com/4inzOoalGown/OpenSuite` (the old lowercase URL `.../opensuite` redirects; the session's clone used it)
- Branch: `claude/ecosystem-foundation` (based on `main` at `4889bcb`). **Not merged; no pull request opened.**
- Commits on the branch:
  - `790e3df` Ecosystem registry, OpenUI tokens and OpenHub core
  - `1afc6cf` OpenHub desktop app, docs, CI and registry update
  - `2e606ea` Handover report, HTTP timeouts and more core tests
  - later commits on the branch only correct this report
- No other repository was changed. No force pushes, no deletions.

### 2.2 Layout (all paths relative to the OpenSuite repository root)
```
HANDOVER.md                       this report
.github/workflows/incubator.yml   CI for ecosystem/ and incubator/ (new)
ecosystem/
  registry.json                   65 projects (59 assignment IDs + X01–X06 existing repos)
  DASHBOARD.md                    generated; includes list of repositories to create
  README.md                       stages, incubator policy, environment notes
  JOURNAL.md                      dated work log incl. verified / not verified
  adr/0001–0004                   architecture decisions
  tools/registry.mjs              validator + renderer (node ecosystem/tools/registry.mjs [render])
  tools/registry.test.mjs         5 tests
incubator/
  .gitignore                      target/, node_modules/, dist/ (except openui/dist), **/src-tauri/gen/
  openui/
    tokens/tokens.json            design tokens (fonts, sizes, spacing, radii, motion, light/dark colours, contrast pairs)
    tools/build.mjs               tokens -> dist/tokens.css, dist/openui.css, dist/tokens.json; WCAG contrast check
    tools/build.test.mjs          6 tests
    css/components.css            ou-* components
    js/openui.js                  setTheme, currentTheme, splitter, tabs, tree, sortableTable, menubar, toast, shortcuts
    docs/index.html               interactive component reference
    dist/                         committed build output (CI checks it is current)
    README.md
  openhub/
    Cargo.toml                    workspace: crates/openhub-core, crates/openhub-cli, app/src-tauri (default members: core, cli)
    crates/openhub-core/src/      catalog.rs (275 lines), hub.rs (443), view.rs (115), source.rs (85), digest.rs (42), error.rs (29), lib.rs
    crates/openhub-core/tests/hub.rs   18 integration tests
    crates/openhub-cli/src/main.rs     `openhub` binary (357 lines)
    crates/openhub-cli/tests/cli.rs    1 end-to-end test
    app/                          desktop app
      src/App.tsx, src/views/{Library,Ecosystem,Pages}.tsx, src/{api,model,i18n,ui}.ts(x), src/styles.css
      src/model.test.ts, src/i18n.test.ts   10 vitest tests
      src-tauri/src/lib.rs        Tauri commands (147 lines), src-tauri/tauri.conf.json, capabilities/, icons/
      e2e/ui.e2e.mjs              20 Playwright checks; e2e/bridge.mjs, fixture.mjs, zip.mjs
      vite.config.ts              includes a dev-only CLI bridge (active only if OPENHUB_BRIDGE_ROOT is set)
    docs/screenshots/*.png        5 screenshots (see section 3.3)
    README.md, ARCHITECTURE.md, SECURITY.md, TESTING.md, BUILD.md, ROADMAP.md, CHANGELOG.md
```

### 2.3 Technology stacks
- **Registry tooling:** Node.js ESM, no dependencies, `node:test`.
- **OpenUI:** JSON tokens → CSS custom properties `--ou-*`; plain CSS; vanilla JS; Node build script. Font stack: Segoe UI Variable / Segoe UI / system-ui; mono: Cascadia Mono / Consolas. Licence in registry/README: MIT (proposed).
- **OpenHub:** Rust 2021 edition, built with Rust 1.97.0; Tauri 2.13; React 19; TypeScript 5.9; Vite 8; vitest 5. Licence Apache-2.0 (proposed).
- Rust dependencies (workspace): ed25519-dalek 2 (rand_core), rand 0.8, sha2 0.10, base64 0.22, hex 0.4, serde/serde_json 1, semver 1, thiserror 2, zip 2 (deflate only), chrono 0.4 (clock, serde, std), ureq 2.12 (rustls TLS), clap 4 (derive, env), anyhow 1, tempfile 3 (tests). Desktop crate adds tauri 2, tauri-build 2.
- npm (app): @tauri-apps/api ^2.13.0, react/react-dom ^19.3, dev: @tauri-apps/cli ^2.13.0, @vitejs/plugin-react ^6.3.1, typescript ~5.9.3, vite ^8.4.2, vitest ^5.1.2. Playwright 1.63.0 is **not** a dependency; it was used from a global install (CI installs it with `npm install --no-save playwright@1.63.0`).

### 2.4 OpenHub architecture
- **Catalogue:** one JSON document `{schema:1, sequence, issued, expires, apps:[{id,name,category,summary,homepage,license,releases:[{version,channel(stable|experimental),published,notes,artifacts:[{platform,kind(zip|msi|nsis),url,size,sha256,entry?}]}]}]}`. Unknown fields rejected. URLs must be `https://` or relative. Platform string = `<os>-<arch>` from Rust (`windows-x86_64`, `linux-x86_64`).
- **Signed envelope:** `{payload: base64(exact catalogue bytes), signatures:[{key_id, sig}]}`. Ed25519 over the raw payload bytes (no canonicalisation needed). `key_id` = first 8 bytes of SHA-256(public key), hex. Verification requires ≥ threshold valid signatures from distinct trusted keys, `expires` in the future, `sequence` ≥ highest sequence previously accepted (stored in state.json), and a valid catalogue.
- **Data folder:** `config.json` (sources, trusted keys, threshold, channel, platform), `state.json` (seen_sequence, installed apps), `catalog.json` (cached signed catalogue, re-verified on every load), `history.jsonl`, `apps/<id>/<version>/`, `downloads/`, `staging/`.
- **Install flow:** plan (channel + platform) → stream download into `staging/` with size cap and SHA-256 → zip: extract with `enclosed_name()` path check, 200 000 entry limit, 16 GiB limit, then rename into `apps/<id>/<ver>/`; keep current + 2 previous versions → msi/nsis: move verified file to `downloads/`, **never execute** → append history.
- **Rollback** switches to the newest kept previous version. **Uninstall** removes `apps/<id>/`. **Launch** canonicalises the entry path and refuses paths outside the version folder.
- **Desktop app:** Tauri commands `get_status`, `setup(source, public_key, channel)`, `refresh`, `install(id, version?)` (emits `progress` events), `rollback`, `uninstall`, `launch`, `history`, `set_channel`. A mutex allows one action at a time. Data root: `OPENHUB_HOME`, else `OpenHub-Data/` next to the executable if a file named `portable` exists, else the OS app data folder. The UI renders a single `Overview` object (`openhub_core::view::overview`, also `openhub overview` on the CLI).
- **Ecosystem view** in the app reads `ecosystem/registry.json` **at build time** (Vite alias `@registry`). It shows development state only.
- **CLI commands:** init, keygen, sign, verify, hash, refresh, list, info, install, updates, update, rollback, uninstall, history, launch, channel, overview. Destructive commands refuse to run without a TTY confirmation or `--yes`.

### 2.5 Shared components
- OpenUI CSS (`incubator/openui/dist/openui.css`) is imported by the OpenHub app via a Vite alias. **No other application uses OpenUI yet.** OpenSuite itself still has its own, different design (RAL 7035/7016 greys, copper accent, Barlow font).
- The registry is consumed by the dashboard generator and the OpenHub ecosystem view.

---

## 3. User interface

### 3.1 Design and layout (OpenHub)
Classic three-pane desktop layout: toolbar (brand, search with Ctrl+F hint, Refresh) / left navigation (Library: All, Installed, Updates with counts; Categories with coloured markers; OpenHub: Ecosystem, History, Settings) / centre table (Name + summary, Category, Installed, Available, Size, Status, row action button) / right detail pane (title, category badge, summary, action buttons, tabs Overview / Versions / Integrity, property grid, release notes) / status bar (catalogue verification state, sequence, expiry, signing key IDs, channel, platform). Toasts bottom-right. Resizable panes (splitters). 28 px rows, 13 px text, flat surfaces, 1 px lines, one copper accent. Light and dark themes. German (de-CH formats, e.g. 03.12.2026) and English (en-GB, e.g. 3 Dec 2026).

### 3.2 Implemented interface functionality (verified in Chromium through the test bridge)
First-start setup with key validation; library with filters and search; install / update / update all / rollback / uninstall with confirmation dialogs; version picker; integrity tab (hash, signing key); MSI "downloaded and verified, start it yourself" message; experimental-only label; refusal banner when the catalogue is tampered while the last verified one stays usable; history table; settings (language, theme, channel); ecosystem tree of all 65 registry projects with stage badges and a detail pane; keyboard navigation (arrow keys in the table, Ctrl+F, F5); responsive column hiding (Category column hidden below 760 px pane width, Size below 600 px).

### 3.3 Screenshots (committed, `incubator/openhub/docs/screenshots/`)
| File | Content |
|---|---|
| `openhub-library-1280.png` | Library, light, English, 1280×720, Chromium + test bridge |
| `openhub-integrity-1280.png` | Integrity tab |
| `openhub-ecosystem-1280.png` | Ecosystem view |
| `openhub-library-dark-1920.png` | Dark theme, German, 1920×1080 |
| `openhub-native-linux-xvfb.png` | Native Tauri window on Linux under Xvfb. **Taken before the final table layout fix**, so it shows the older column layout |
Screenshots also exist for 3440×1440 in the session scratchpad, which is not persistent.

### 3.4 Known visual and usability problems
- Integrity tab: a row is labelled "sequence 2" (a value used as a label) and the tab always shows the **latest** release's hash and size, not the **installed** version's.
- At 1280 px the summary text next to app names is truncated to a few characters.
- Toasts overlay the right pane and can hide content (max 3, auto-dismiss 4.5 s / 9 s for errors).
- At 3440 px and 3840 px with device scale 1 the UI looks small. On Windows, OS display scaling should handle this, but that is unverified.
- No menu bar, no high-contrast theme, no screen-reader audit (only ARIA roles and labels in code).
- Setup accepts exactly one public key; threshold is fixed at 1 from the UI.
- Fonts: screenshots were rendered on Linux, where Segoe UI is missing and the fallback font was used; the Windows look is unverified.

### 3.5 UI/UX still required
Fix the Integrity tab; multi-key setup; a proper empty and offline state for a first catalogue that fails to download; download progress with cancel; a "what changed" view for updates; Windows-native visual check at 100/125/150/200 % scaling; accessibility audit; a decision on whether OpenSuite adopts OpenUI.

---

## 4. Testing and verification

### 4.1 Build results (Linux x86_64 container, Rust 1.97.0, Node 22.23)
| Build | Result |
|---|---|
| `cargo build` (core, CLI) | pass |
| `cargo build -p openhub-app` (Tauri desktop, debug) | pass (about 85 s clean, binary 242 MB debug, unstripped) |
| `cargo clippy --all-targets -D warnings` (core, CLI, desktop) | clean |
| `npm run typecheck` / `npm run build` (Vite) | pass; bundle 309 kB JS (89 kB gzip), 23 kB CSS |
| `node incubator/openui/tools/build.mjs` | pass, 54 contrast pairs |
| Windows build (`npx tauri build`, MSI/NSIS) | **not run** |
| Release build of any kind | **not run** |

### 4.2 Tests (final run in this session, all passing)
| Suite | Count | Passed | Failed |
|---|---|---|---|
| Registry (node:test) | 5 | 5 | 0 |
| OpenUI (node:test) | 6 | 6 | 0 |
| OpenHub core integration (cargo test) | 18 | 18 | 0 |
| OpenHub CLI end-to-end (cargo test) | 1 | 1 | 0 |
| OpenHub UI unit (vitest) | 10 | 10 | 0 |
| OpenHub UI end-to-end (Playwright, Chromium) | 20 checks | 20 | 0 |
| **Total** | **60** | **60** | **0** |

Core tests cover: sign/verify roundtrip, tampered payload, unknown key and threshold, key ID mismatch, expiry, sequence rollback, validation errors, install/update/rollback/uninstall with history, corrupted download, size mismatch, zip slip, missing entry, installer download-only, channels, keeping two previous versions, URL scheme policy, tampered cached catalogue, overview view model.

UI end-to-end runs against the **real `openhub` CLI** through a Vite development bridge, not through Tauri IPC. It checks setup, listing, zip install, MSI handling, update all, rollback, version picker, integrity tab, uninstall confirmation, tampered catalogue, keyboard, history, ecosystem view, German + dark, no page overflow and a minimum name-column width at 5 resolutions, and no console errors.

Native smoke test: the debug desktop binary started under Xvfb with a prepared data folder, called `get_status` through Tauri IPC and rendered the library (screenshot inspected). No interaction was performed in the native window.

### 4.3 Performance measurements
**None.** No benchmarks were run. The only numbers are incidental build times and bundle sizes above.

### 4.4 Security checks done
- Code-level design review by the author only (no independent review, no fuzzing, no `cargo audit`, no `npm audit` review).
- Tests for signature forgery, tampering, replay (sequence), expiry, hash/size mismatch, zip slip, URL scheme policy, entry path containment.
- `.github/workflows/incubator.yml` uses no untrusted event inputs in `run:` steps.

### 4.5 Not tested
Windows build, installer and runtime; real HTTPS downloads (all fixtures are local files; the HTTPS code path is compile-checked only); the Tauri command layer (`app/src-tauri/src/lib.rs`) has no automated tests; native window interaction; behaviour behind HTTP proxies; concurrent use of one data folder; large downloads; the CI workflow itself (pushed, but the run status could not be checked because the GitHub CLI token in the session was invalid); action versions used in the workflow (`actions/checkout@v7`, `actions/setup-node@v7` copied from the existing `pages.yml`; `actions/upload-artifact@v5`, `Swatinem/rust-cache@v2`, `dtolnay/rust-toolchain@stable` assumed).

### 4.6 Known bugs and limitations
- Integrity tab shows latest, not installed, artifact data (see 3.4).
- No file lock: the CLI and the desktop app (or two app instances) can modify the same data folder at once.
- No HTTP proxy support (ureq 2 is used without proxy configuration). Corporate networks may not work.
- HTTPS timeouts were added at the end of the session (connect 20 s, read 60 s); no test covers them.
- Interrupted downloads leave files in `staging/`; `downloads/` (installers) is never cleaned; uninstall does not remove downloaded installers.
- Zip symlink entries are extracted as regular files (safe, but apps that rely on symlinks break).
- Expiry and rollback checks depend on the local clock.
- The ecosystem view is frozen at build time.

---

## 5. Remaining development

### 5.1 Missing features
- OpenHub: Windows build and real-hardware verification, code signing of OpenHub itself, key rotation / root-of-trust document, multi-key threshold from the UI, file locking, proxy support, resumable downloads, cancel, Start-menu shortcuts for zip apps, self-update, cleanup of staging/downloads, a first real published catalogue.
- OpenUI: versioned package, adoption by other apps, high-contrast theme, visual regression tests.
- Shared infrastructure the assignment asked for: shared config, logging and release libraries; documentation templates; security guidelines document for all projects (only OpenHub's SECURITY.md exists).
- All 57 other applications, starting with OpenSearch.

### 5.2 Incomplete or placeholder implementations
- Registry entries for the 56 "Not started" projects contain **proposed** stacks, licences and notes. These are planning data, not decisions or implementations.
- Name-conflict flags for 37 projects come from general knowledge; none were checked against trademark registers.
- `launch` in the browser test bridge always throws "only in desktop app"; launching is only tested in the core library.

### 5.3 Technical debt
- The e2e bridge (`app/e2e/bridge.mjs`) re-implements the Tauri command mapping on top of the CLI and parses CLI text output with regular expressions for install/rollback results. It can drift from `src-tauri/src/lib.rs`.
- Playwright is not a declared dev dependency.
- Tauri crate dependencies are declared directly, not through workspace dependencies.
- `dist/` of OpenUI is committed (deliberate, but needs discipline; CI checks it).

### 5.4 Architecture problems / open decisions
- Incubating many projects inside OpenSuite will bloat that repository; the move to separate repositories must happen early.
- Threshold-1 single-key signing is a single point of compromise until a multi-key procedure is in place.
- No decision yet on whether OpenSuite (Electron, own design) should adopt OpenUI.

### 5.5 Dependency issues
- npm initially failed with an "edgesOut" error until versions were aligned with OpenMesh's lockfile; the current lockfile installs cleanly with `npm ci`.
- ureq 2 is in maintenance; ureq 3 has a different API.

### 5.6 Current blockers
- **GitHub repository creation** for all new projects (needs the owner, or a token with repo-create rights).
- **Windows verification** (needs CI to run or a Windows machine).
- **Release signing key** generation and custody (needs the owner, offline, see `incubator/openhub/SECURITY.md`).
- **Name decisions** for conflicting names (needs the owner).

---

## 6. Independent self-review

- **Scope versus assignment:** the assignment covered ~59 applications across 10 phases. This session delivered the registry, one design system and one application (OpenHub). Phase 2 was not started. The "shared config/logging/i18n/release infrastructure" was not built as reusable libraries; i18n exists only inside the OpenHub app.
- **Over-investment risk:** the registry has extensive planning data for projects that do not exist. It is useful for orientation but can look like progress. Treat everything with stage "Not started" as zero work.
- **Testing weakness:** the UI is tested through a CLI bridge, not through the real Tauri IPC. A bug in `lib.rs` (for example argument names or the progress event) would not be caught. No test touches real HTTPS.
- **Potential bugs:** concurrent access to the data folder; integrity tab data; very large catalogues are capped at 16 MiB (intended); a stalled download relied on missing timeouts until the last commit; Windows path and permission behaviour untested.
- **Security weaknesses:** threshold 1 by default; no key rotation; local clock trust; no proxy (may push users to unsafe workarounds); OpenHub binary unsigned; no dependency audit was run.
- **UI/UX decisions to question:** the Integrity tab layout; single-key setup; Ecosystem view mixing development status into an end-user software manager (it may confuse users who expect installable apps); summary text nearly invisible at 1280 px.
- **Needs further validation:** Windows build and installers, DPI scaling, fonts on Windows, the CI workflow, the security design by an independent reviewer.
- **Process note:** several UI layout bugs were found only by looking at screenshots; the e2e suite originally passed with a collapsed name column. A width assertion was added, but visual regression testing is still missing.

---

## 7. Recommended next steps

### P0: critical
1. Get the incubator CI green on GitHub, including the `windows-latest` jobs (`cargo test`, `npx tauri build`). Fix whatever the Windows job reports.
2. Add a file lock on the OpenHub data folder (CLI and app).
3. Fix the Integrity tab to show the installed version's artifact and correct labels.
4. Add automated tests for the Tauri command layer (`lib.rs`), or move the command logic into `openhub-core` so one tested function backs both CLI and app.
5. The owner creates empty repositories `OpenHub` and `OpenUI`; split them out of the incubator with `git subtree split` (see `ecosystem/README.md`).

### P1: important missing functionality
1. Multi-key setup and threshold in the UI; documented key rotation (root-of-trust document).
2. HTTP proxy support and a test against a local HTTPS server (self-signed CA in the test only).
3. Cleanup of `staging/` and `downloads/`; cancel and resume for downloads.
4. Start **OpenSearch** (Phase 2, ID A07) as the next application: Rust core + CLI + Tauri/OpenUI UI, Windows NTFS MFT/USN indexing with a portable directory-walk fallback, SQLite FTS5 content index, tests first; resolve the name conflict (OpenSearch is an AWS-led project) before publishing.
5. Publish a first real signed catalogue (static hosting, e.g. GitHub Releases or Pages) after the key ceremony.

### P2: quality and performance
1. Visual regression tests (screenshot comparison) for OpenHub and the OpenUI docs page.
2. `cargo audit` and `npm audit` in CI.
3. Declare Playwright as a dev dependency with a pinned version.
4. Measure release binary size, start-up time and install throughput on Windows.
5. Accessibility audit (keyboard-only, screen reader, high contrast).

### P3: optional
Self-update of OpenHub, delta updates, mirrors and offline bundles, organisation policies, OpenUI npm package, OpenSuite migration to OpenUI.

---

## 8. Information for the reviewer

### 8.1 How to reproduce everything (Linux)
```bash
git clone https://github.com/4inzOoalGown/OpenSuite && cd OpenSuite && git checkout claude/ecosystem-foundation
```
```bash
node --test ecosystem/tools/registry.test.mjs && node ecosystem/tools/registry.mjs
```
```bash
cd incubator/openui && node tools/build.mjs && node --test tools/build.test.mjs
```
```bash
cd incubator/openhub && cargo test && cargo clippy --all-targets -- -D warnings
```
```bash
cd incubator/openhub/app && npm ci && npm run typecheck && npm test && npm run build
```
```bash
cd incubator/openhub && cargo build -p openhub-cli && cd app && npm install --no-save playwright@1.63.0 && npx playwright install chromium && node e2e/ui.e2e.mjs
```
Desktop build on Linux needs `libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev`, then `cd incubator/openhub/app && npx tauri build --no-bundle`.

### 8.2 Environment facts from this session
- Work ran in a Linux x86_64 cloud container; no Windows machine was available.
- The agent could push to `4inzOoalGown/opensuite` but could not create repositories (`4inzOoalGown/opensuite`, which GitHub now redirects to `OpenSuite`); the GitHub CLI token was invalid, so CI results and repository metadata could not be read.
- Repository existence was checked with `git ls-remote` against public URLs (private repositories would look absent).
- The registry lists `updated: 2026-12-09`.

### 8.3 Constraints any follow-up prompt must keep
- Do not force-push, delete repositories or overwrite existing projects; work on branches.
- Never fabricate results; mark unverified work.
- Defensive security only; no execution of unverified downloads; established crypto libraries only.
- Commits as `4inzOoalGown <254850417+4inzOoalGown@users.noreply.github.com>`, one short plain message line, no trailers; no AI-style explanatory code comments.
- Professional compact desktop UI, no AI-style cards, gradients or emoji; light and dark; German and English with Swiss formats; check the five resolutions.

### 8.4 Suggested shape of the next prompt
Ask for: (1) P0 items 1–4 with evidence (CI run links, test output); (2) repository split once the owner has created the repositories; (3) OpenSearch MVP in `incubator/opensearch` following the OpenHub structure (core crate, CLI, Tauri app with OpenUI, tests, docs, registry update, screenshots), with Windows-specific indexing behind a trait and a portable fallback; (4) an updated handover report in the same format.
