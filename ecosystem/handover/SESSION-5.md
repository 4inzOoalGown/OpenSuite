OPEN ECOSYSTEM — SESSION 5 HANDOVER FOR CHATGPT

Date: 2026-12-10/11. Repository: https://github.com/4inzOoalGown/OpenSuite (public), branch `claude/ecosystem-foundation`, state `5e0f109` (this report is committed on top of it). Not merged; no pull request. Earlier reports: `ecosystem/handover/SESSION-1.md` to `SESSION-4.md`.

How to read this report:
- **Verified** means one of two things. Either a command ran in this session and its output was read, or a GitHub Actions result was fetched from the GitHub API and its log was read.
- **Implemented** means code exists and is covered by the tests named. **Partial** means part of the requested scope exists. **Blocked** means it cannot proceed without an owner action, hardware or access. **Not started** means no code.
- Numbers are copied from real runs. No test result, screenshot, benchmark or download is invented.
- "Windows" in a test result always means the GitHub `windows-latest` runner: Windows Server on a virtual machine, administrator account (the standard-user test uses a fresh non-administrator account). **No app has been used on a physical Windows 10/11 PC by a person.**
- All code was written by AI agents and the lead AI session. All reviews were AI reviews. **There was no human or independent security audit.**

Test kinds are kept apart:
- **Rust**: unit and integration tests (`cargo test`), including Tauri mock-runtime tests. Mock-runtime tests run the real command handlers and IPC permission checks without a webview; they are **not GUI tests**.
- **vitest**: UI unit tests.
- **browser e2e**: Playwright and Chromium drive the React UI against the real CLI through a dev-only bridge, without Tauri.
- **native GUI**: the real app binary in its own window, driven through WebDriver (Linux: WebKitGTK via tauri-driver under Xvfb; Windows: WebView2 via msedgedriver on the runner).

---

## A. Executive summary

Session 5 continued on the same branch from `0a9ea4e`. Nothing was restarted.

**33 desktop apps now build, test and package on Linux and Windows in OpenSuite CI** (15 from earlier sessions, 18 new). On the last integration commit every app workflow passed on Linux and on the Windows runner (runs on `4425d15`, plus OpenHub on `bcb1d63`, OpenMonitor on `096731c`, OpenParts on `560a984` and OpenMesh3D on `629cb14`; table in F). The full regression on `a438ab6` found two more defects (an OpenParts test timing problem and a cut-off OpenMesh3D toolbar); both are fixed and passed the same extended checks per app, but the full regression was not repeated on the final commit. Totals over the latest run per app, each test counted once per platform: Linux Rust 1713, vitest 493, browser e2e 662, native GUI 195; Windows runner Rust 1684, vitest 493, native GUI 191; **0 failed**.

**New functional prototypes (18; target was up to 12)**, all 0.1.0, Rust core + CLI + Tauri 2 desktop app with OpenUI, EN/DE (de-CH formats), light/dark, each with Rust, vitest, browser e2e, mock-runtime and native GUI tests and a Windows installer smoke test:

| ID | App | One line |
|---|---|---|
| E07 | OpenAsset | Local asset library: images, audio, 3D models; metadata, tags, FTS search, duplicates, thumbnails |
| D05 | OpenTransfer | Paired device-to-device file transfer over QUIC with mutual TLS 1.3; every transfer approved by the receiver |
| F04 | OpenOCR | OCR through a user-installed Tesseract; preprocessing, word boxes, corrections, searchable PDF |
| D04 | OpenSync | Two-way folder sync between paired devices; block reuse, version history, conflict copies, mass-deletion guard |
| D06 | OpenNet | Defensive network diagnostics inside a confirmed scope; rate limits enforced in the core |
| D01 | OpenDNS (working name) | Local filtering DNS resolver with DoT/DoH upstreams; loopback by default |
| E02 | OpenFPS | Live FPS/frame-time monitor with a user-installed PresentMon; PresentMon/MangoHud log analysis (tested with synthetic data only) |
| G01 | OpenOBD | Read-only OBD-II diagnostics through a command allowlist; clearing codes off by default; tested against simulators only |
| G03 | OpenPrint | 3D printer status and control for Moonraker, OctoPrint and PrusaLink with temperature limits and G-code checks; tested against loopback fakes |
| C04 | OpenSchema | Electrical schematic editor with devices, wires, cross-references, PDF/DXF export |
| D02 | OpenVault (working name) | Local password vault: Argon2id + XChaCha20-Poly1305 (RustCrypto crates, no custom crypto), TOTP, generator |
| C06 | OpenCable | Cable and tray routing with fill checks and schedules |
| C03 | OpenBIM | IFC reader, 3D viewer, model federation and checks with BCF issues (synthetic IFC only) |
| D09 | OpenAudit (working name) | Read-only security configuration review of the local computer; offline dependency advisories |
| F08 | OpenIndex | Local full-text index of text, PDF and office documents with citations and resumable incremental indexing |
| G05 | OpenMesh3D | Mesh inspection and repair (STL/OBJ/PLY/3MF), simplification, booleans for tested cases |
| B03 | OpenPhoto | Non-destructive photo editor with catalogue, colour-managed export (sRGB/Display P3) |
| F06 | OpenTranslate | Translation memory and glossary editor; local engines only on loopback; online engines off by default |

**Existing apps improved (details in D):** OpenClean (4 confirmed defects fixed, Windows rename by handle), OpenBackup (schedules, destination checks, 7 review findings fixed), OpenHub (sources, installed-file checks, download queue, offline states, error codes, controlled test catalogue; version settled at 0.3.0), OpenLearn (crash-safe exam answers, FSRS), OpenMonitor (**cause of the memory growth found and fixed**), OpenRecover (exFAT, ext2/3/4, NTFS attribute lists, imaging of image files), OpenPrivacy (first reversible changes), OpenParts, OpenGarage, OpenBench (statistical comparison rule), OpenLauncher, OpenCalc, OpenDriver (case duplicates), OpenUI (grid fix for all apps).

**Infrastructure:**
- Version check for all 33 apps (`ecosystem/tools/versions.mjs`, run in CI): Cargo, package.json, tauri.conf.json, registry, CHANGELOG, executable and installer names. Result: 33 of 33 consistent.
- Release pipeline: per-app preview packages and one combined package with SHA-256 (F); `release.yml` is the only workflow that asks for `contents: write` and stays blocked until the owner allows it.
- All 34 standalone repositories in C synchronised in this session by fast-forward merges, with the OpenSuite source commit recorded (C).

**Failed or not done:**
- OpenBench GPU benchmark (adapter detection, bounded compute test): **not started**.
- OpenDriver driver-package backup (inventory, export, manifest): **not started**; only the case-duplicate fix was done.
- Physical Windows desktop test: **not done** (needs the owner).
- Windows display scaling 125–200 %: **not tested** (runner display 1024×768).
- Independent or human security review of OpenBackup, OpenClean, OpenVault, OpenHub: **not done**.
- GitHub Releases: **blocked** (workflow token read-only; owner setting).
- CI in the private standalone repositories: **not run** (sync commits carry `[skip ci]`; session 4 found private Actions blocked by billing; not re-tested).

**Current blockers (owner):** physical Windows PC test; workflow write permission or manual release; standalone CI billing; licence decisions (C05, F05, G02, G07, A01); access to OpenLux (C02) and OpenNull (X06) repositories from this session (HTTP 403 "not enabled for this session").

## B. Complete project status

Generated by `python3 ecosystem/tools/handover-status.py --ci` from `ecosystem/registry.json` at the state of this report. "Latest CI" is the latest OpenSuite run of the app's own workflow on this branch.

| ID | Project | Stage | Version | Code location | Separate repository | Latest CI (OpenSuite) |
|---|---|---|---|---|---|---|
| A01 | OpenRecover | Functional prototype | 0.1.0 | OpenSuite/incubator/openrecover | [exists](https://github.com/4inzOoalGown/OpenRecover) | [48652766633](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48652766633) success (4425d15) |
| A02 | OpenDisk | Functional prototype | 0.1.0 | OpenSuite/incubator/opendisk | [exists](https://github.com/4inzOoalGown/OpenDisk) | [48652766744](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48652766744) success (4425d15) |
| A03 | OpenClean | Functional prototype | 0.1.0 | OpenSuite/incubator/openclean | [exists](https://github.com/4inzOoalGown/OpenClean) | [48652766755](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48652766755) success (4425d15) |
| A04 | OpenMonitor | Functional prototype | 0.1.0 | OpenSuite/incubator/openmonitor | [exists](https://github.com/4inzOoalGown/OpenMonitor) | [48664356642](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48664356642) success (096731c) |
| A05 | OpenBench | Functional prototype | 0.1.0 | OpenSuite/incubator/openbench | [exists](https://github.com/4inzOoalGown/OpenBench) | [48652766634](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48652766634) success (4425d15) |
| A06 | OpenDriver | Functional prototype | 0.1.0 | OpenSuite/incubator/opendriver | [exists](https://github.com/4inzOoalGown/OpenDriver) | [48652767023](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48652767023) success (4425d15) |
| A07 | OpenSearch | Functional prototype | 0.1.0 | OpenSuite/incubator/opensearch | [exists](https://github.com/4inzOoalGown/OpenSearch) | [48652766701](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48652766701) success (4425d15) |
| A08 | OpenBackup | Functional prototype | 0.1.0 | OpenSuite/incubator/openbackup | [exists](https://github.com/4inzOoalGown/OpenBackup) | [48652766678](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48652766678) success (4425d15) |
| A09 | OpenBoot | Not started | – | planned-repository | not found | – |
| A10 | OpenDeploy | Not started | – | planned-repository | not found | – |
| B01 | OpenCAD | Not started | – | planned-repository | not found | – |
| B02 | OpenServer | Not started | – | planned-repository | not found | – |
| B03 | OpenPhoto | Functional prototype | 0.1.0 | OpenSuite/incubator/openphoto | [exists](https://github.com/4inzOoalGown/OpenPhoto) | [48652767165](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48652767165) success (4425d15) |
| B04 | OpenStudio | Not started | – | planned-repository | not found | – |
| B05 | OpenScan | Not started | – | planned-repository | not found | – |
| C01 | OpenElec | Not started | – | planned-repository | not found | – |
| C02 | OpenLux | Alpha | 0.6.0 | own-repository | [exists](https://github.com/4inzOoalGown/OPENLUX) | – |
| C03 | OpenBIM | Functional prototype | 0.1.0 | OpenSuite/incubator/openbim | [exists](https://github.com/4inzOoalGown/OpenBIM) | [48652767073](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48652767073) success (4425d15) |
| C04 | OpenSchema | Functional prototype | 0.1.0 | OpenSuite/incubator/openschema | [exists](https://github.com/4inzOoalGown/OpenSchema) | [48652766763](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48652766763) success (4425d15) |
| C05 | OpenCalc | Functional prototype | 0.1.0 | OpenSuite/incubator/opencalc | [exists](https://github.com/4inzOoalGown/OpenCalc) | [48652767075](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48652767075) success (4425d15) |
| C06 | OpenCable | Functional prototype | 0.1.0 | OpenSuite/incubator/opencable | [exists](https://github.com/4inzOoalGown/OpenCable) | [48652767060](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48652767060) success (4425d15) |
| C07 | OpenPanel | Not started | – | planned-repository | not found | – |
| C08 | OpenKNX | Not started | – | planned-repository | not found | – |
| C09 | OpenTender | Not started | – | planned-repository | not found | – |
| C10 | OpenPCB | Not started | – | planned-repository | not found | – |
| D01 | OpenDNS | Functional prototype | 0.1.0 | OpenSuite/incubator/opendns | [exists](https://github.com/4inzOoalGown/OpenDNS) | [48652766771](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48652766771) success (4425d15) |
| D02 | OpenVault | Functional prototype | 0.1.0 | OpenSuite/incubator/openvault | [exists](https://github.com/4inzOoalGown/OpenVault) | [48652766669](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48652766669) success (4425d15) |
| D03 | OpenWall | Not started | – | planned-repository | not found | – |
| D04 | OpenSync | Functional prototype | 0.1.0 | OpenSuite/incubator/opensync | [exists](https://github.com/4inzOoalGown/OpenSync) | [48652766797](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48652766797) success (4425d15) |
| D05 | OpenTransfer | Functional prototype | 0.1.0 | OpenSuite/incubator/opentransfer | [exists](https://github.com/4inzOoalGown/OpenTransfer) | [48652766648](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48652766648) success (4425d15) |
| D06 | OpenNet | Functional prototype | 0.1.0 | OpenSuite/incubator/opennet | [exists](https://github.com/4inzOoalGown/OpenNet) | [48652767122](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48652767122) success (4425d15) |
| D07 | OpenPrivacy | Functional prototype | 0.1.0 | OpenSuite/incubator/openprivacy | [exists](https://github.com/4inzOoalGown/OpenPrivacy) | [48652766942](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48652766942) success (4425d15) |
| D08 | OpenSandbox | Not started | – | planned-repository | not found | – |
| D09 | OpenAudit | Functional prototype | 0.1.0 | OpenSuite/incubator/openaudit | [exists](https://github.com/4inzOoalGown/OpenAudit) | [48652766691](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48652766691) success (4425d15) |
| E01 | OpenLauncher | Functional prototype | 0.1.0 | OpenSuite/incubator/openlauncher | [exists](https://github.com/4inzOoalGown/OpenLauncher) | [48652767273](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48652767273) success (4425d15) |
| E02 | OpenFPS | Functional prototype | 0.1.0 | OpenSuite/incubator/openfps | [exists](https://github.com/4inzOoalGown/OpenFPS) | [48652766670](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48652766670) success (4425d15) |
| E03 | OpenReplay | Not started | – | planned-repository | not found | – |
| E04 | OpenHost | Not started | – | planned-repository | not found | – |
| E05 | OpenMod | Not started | – | planned-repository | not found | – |
| E06 | OpenEngine | Not started | – | planned-repository | not found | – |
| E07 | OpenAsset | Functional prototype | 0.1.0 | OpenSuite/incubator/openasset | [exists](https://github.com/4inzOoalGown/OpenAsset) | [48652766690](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48652766690) success (4425d15) |
| E08 | OpenVoice | Not started | – | planned-repository | not found | – |
| F01 | OpenAIHub | Not started | – | planned-repository | not found | – |
| F02 | OpenAgent | Not started | – | planned-repository | not found | – |
| F03 | OpenCode | Not started | – | planned-repository | not found | – |
| F04 | OpenOCR | Functional prototype | 0.1.0 | OpenSuite/incubator/openocr | [exists](https://github.com/4inzOoalGown/OpenOCR) | [48652766719](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48652766719) success (4425d15) |
| F05 | OpenLearn | Functional prototype | 0.1.0 | OpenSuite/incubator/openlearn | [exists](https://github.com/4inzOoalGown/OpenLearn) | [48652766699](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48652766699) success (4425d15) |
| F06 | OpenTranslate | Functional prototype | 0.1.0 | OpenSuite/incubator/opentranslate | [exists](https://github.com/4inzOoalGown/OpenTranslate) | [48652766627](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48652766627) success (4425d15) |
| F07 | OpenVoiceAI | Not started | – | planned-repository | not found | – |
| F08 | OpenIndex | Functional prototype | 0.1.0 | OpenSuite/incubator/openindex | [exists](https://github.com/4inzOoalGown/OpenIndex) | [48652767045](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48652767045) success (4425d15) |
| G01 | OpenOBD | Functional prototype | 0.1.0 | OpenSuite/incubator/openobd | [exists](https://github.com/4inzOoalGown/OpenOBD) | [48652766601](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48652766601) success (4425d15) |
| G02 | OpenGarage | Functional prototype | 0.1.0 | OpenSuite/incubator/opengarage | [exists](https://github.com/4inzOoalGown/OpenGarage) | [48652767087](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48652767087) success (4425d15) |
| G03 | OpenPrint | Functional prototype | 0.1.0 | OpenSuite/incubator/openprint | [exists](https://github.com/4inzOoalGown/OpenPrint) | [48652767069](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48652767069) success (4425d15) |
| G04 | OpenSlicer | Not started | – | planned-repository | not found | – |
| G05 | OpenMesh3D | Functional prototype | 0.1.0 | OpenSuite/incubator/openmesh3d | [exists](https://github.com/4inzOoalGown/OpenMesh3D) | [48676473558](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48676473558) success (629cb14) |
| G06 | OpenECU | Not started | – | planned-repository | not found | – |
| G07 | OpenParts | Functional prototype | 0.1.0 | OpenSuite/incubator/openparts | [exists](https://github.com/4inzOoalGown/OpenParts) | [48674649979](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48674649979) success (560a984) |
| H01 | OpenHub | Functional prototype | 0.3.0 | OpenSuite/incubator/openhub | [exists](https://github.com/4inzOoalGown/OpenHub) | [48658133959](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48658133959) success (bcb1d63) |
| H02 | OpenUI | Functional prototype | 0.1.0 | OpenSuite/incubator/openui | [exists](https://github.com/4inzOoalGown/OpenUI) | no run |

Projects: 59; with code: 35
Per stage: Not started: 24; Architecture defined: 0; Implementation in progress: 0; Functional prototype: 34; Alpha: 1; Beta: 0; Release candidate: 0; Stable: 0; Blocked: 0; Unverified: 0
Separate repositories: exists 35, not found 24

Counts are computed by the script. "With code" counts every stage except "Not started". The registry has no project in "Implementation in progress", "Beta", "Stable" or "Blocked". The Alpha project is OpenLux (C02), an existing repository not developed in these sessions.

Not started (24): A09, A10, B01, B02, B04, B05, C01, C07, C08, C09, C10, D03, D08, E03, E04, E05, E06, E08, F01, F02, F03, F07, G04, G06 (names in the table).

### Related existing repositories (not part of the 59)
X01 OpenSuite (public), X02 OpenMesh, X03 OpenShield, X04 OpenVM, X05 OpenDesk (private, not changed in this session); X06 OpenNull: HTTP 403 from this session.

## C. Repository status

Visibility and default branch read from the GitHub API in this session (`gh api repos/4inzOoalGown/<repo>`). Branch heads read with `git ls-remote` after the last push. No visibility was changed, nothing was force-pushed, no `main` branch was created or changed, no repository was deleted.

OpenSuite: public, default branch `main`; work branch `claude/ecosystem-foundation` at `5e0f109`.

| ID | Repository | Visibility (API) | Default branch | `claude/import-from-opensuite` head | OpenSuite source commit | App tree verified by OpenSuite CI on | Standalone CI |
|---|---|---|---|---|---|---|---|
| A01 | [OpenRecover](https://github.com/4inzOoalGown/OpenRecover) | private | `claude/import-from-opensuite` | `1b2dce7` | `bcb1d63` | see F | not run ([skip ci]) |
| A02 | [OpenDisk](https://github.com/4inzOoalGown/OpenDisk) | private | `claude/import-from-opensuite` | `d6b3ccb` | `bcb1d63` | see F | not run ([skip ci]) |
| A03 | [OpenClean](https://github.com/4inzOoalGown/OpenClean) | private | `claude/import-from-opensuite` | `0f20e6a` | `bcb1d63` | see F | not run ([skip ci]) |
| A04 | [OpenMonitor](https://github.com/4inzOoalGown/OpenMonitor) | private | `claude/import-from-opensuite` | `fdaa666` | `096731c` | see F | not run ([skip ci]) |
| A05 | [OpenBench](https://github.com/4inzOoalGown/OpenBench) | private | `claude/import-from-opensuite` | `f725661` | `bcb1d63` | see F | not run ([skip ci]) |
| A06 | [OpenDriver](https://github.com/4inzOoalGown/OpenDriver) | private | `claude/import-from-opensuite` | `5706a94` | `bcb1d63` | see F | not run ([skip ci]) |
| A07 | [OpenSearch](https://github.com/4inzOoalGown/OpenSearch) | private | `claude/import-from-opensuite` | `a9b3bcc` | `bcb1d63` | see F | not run ([skip ci]) |
| A08 | [OpenBackup](https://github.com/4inzOoalGown/OpenBackup) | private | `claude/import-from-opensuite` | `afa0a3c` | `bcb1d63` | see F | not run ([skip ci]) |
| B03 | [OpenPhoto](https://github.com/4inzOoalGown/OpenPhoto) | private | `main` | `25b07aa` | `bcb1d63` | see F | not run ([skip ci]) |
| C03 | [OpenBIM](https://github.com/4inzOoalGown/OpenBIM) | private | `claude/import-from-opensuite` | `d0773ac` | `bcb1d63` | see F | not run ([skip ci]) |
| C04 | [OpenSchema](https://github.com/4inzOoalGown/OpenSchema) | private | `claude/import-from-opensuite` | `06e20d4` | `bcb1d63` | see F | not run ([skip ci]) |
| C05 | [OpenCalc](https://github.com/4inzOoalGown/OpenCalc) | private | `claude/import-from-opensuite` | `aa83731` | `bcb1d63` | see F | not run ([skip ci]) |
| C06 | [OpenCable](https://github.com/4inzOoalGown/OpenCable) | private | `claude/import-from-opensuite` | `c06bf42` | `bcb1d63` | see F | not run ([skip ci]) |
| D01 | [OpenDNS](https://github.com/4inzOoalGown/OpenDNS) | private | `claude/import-from-opensuite` | `e5f907b` | `bcb1d63` | see F | not run ([skip ci]) |
| D02 | [OpenVault](https://github.com/4inzOoalGown/OpenVault) | private | `claude/import-from-opensuite` | `cd624e0` | `bcb1d63` | see F | not run ([skip ci]) |
| D04 | [OpenSync](https://github.com/4inzOoalGown/OpenSync) | private | `claude/import-from-opensuite` | `7124558` | `bcb1d63` | see F | not run ([skip ci]) |
| D05 | [OpenTransfer](https://github.com/4inzOoalGown/OpenTransfer) | private | `claude/import-from-opensuite` | `2655f0c` | `bcb1d63` | see F | not run ([skip ci]) |
| D06 | [OpenNet](https://github.com/4inzOoalGown/OpenNet) | private | `claude/import-from-opensuite` | `1fbd6f7` | `bcb1d63` | see F | not run ([skip ci]) |
| D07 | [OpenPrivacy](https://github.com/4inzOoalGown/OpenPrivacy) | private | `claude/import-from-opensuite` | `1cd5009` | `bcb1d63` | see F | not run ([skip ci]) |
| D09 | [OpenAudit](https://github.com/4inzOoalGown/OpenAudit) | private | `main` | `eb6fc3d` | `bcb1d63` | see F | not run ([skip ci]) |
| E01 | [OpenLauncher](https://github.com/4inzOoalGown/OpenLauncher) | private | `claude/import-from-opensuite` | `73cda11` | `bcb1d63` | see F | not run ([skip ci]) |
| E02 | [OpenFPS](https://github.com/4inzOoalGown/OpenFPS) | private | `claude/import-from-opensuite` | `86e282b` | `bcb1d63` | see F | not run ([skip ci]) |
| E07 | [OpenAsset](https://github.com/4inzOoalGown/OpenAsset) | private | `claude/import-from-opensuite` | `dd5d4b7` | `bcb1d63` | see F | not run ([skip ci]) |
| F04 | [OpenOCR](https://github.com/4inzOoalGown/OpenOCR) | private | `claude/import-from-opensuite` | `6ddb839` | `bcb1d63` | see F | not run ([skip ci]) |
| F05 | [OpenLearn](https://github.com/4inzOoalGown/OpenLearn) | private | `claude/import-from-opensuite` | `708c3a0` | `bcb1d63` | see F | not run ([skip ci]) |
| F06 | [OpenTranslate](https://github.com/4inzOoalGown/OpenTranslate) | private | `claude/import-from-opensuite` | `80973a1` | `bcb1d63` | see F | not run ([skip ci]) |
| F08 | [OpenIndex](https://github.com/4inzOoalGown/OpenIndex) | private | `claude/import-from-opensuite` | `5184b1f` | `bcb1d63` | see F | not run ([skip ci]) |
| G01 | [OpenOBD](https://github.com/4inzOoalGown/OpenOBD) | private | `claude/import-from-opensuite` | `607dc0b` | `bcb1d63` | see F | not run ([skip ci]) |
| G02 | [OpenGarage](https://github.com/4inzOoalGown/OpenGarage) | private | `claude/import-from-opensuite` | `1a7afba` | `bcb1d63` | see F | not run ([skip ci]) |
| G03 | [OpenPrint](https://github.com/4inzOoalGown/OpenPrint) | private | `claude/import-from-opensuite` | `38e2207` | `bcb1d63` | see F | not run ([skip ci]) |
| G05 | [OpenMesh3D](https://github.com/4inzOoalGown/OpenMesh3D) | private | `claude/import-from-opensuite` | `aaf1c0e` | `629cb14` | see F | not run ([skip ci]) |
| G07 | [OpenParts](https://github.com/4inzOoalGown/OpenParts) | private | `claude/import-from-opensuite` | `a87a73b` | `629cb14` | see F | not run ([skip ci]) |
| H01 | [OpenHub](https://github.com/4inzOoalGown/OpenHub) | private | `claude/import-from-opensuite` | `f70534b` | `a8318a6` | see F | not run ([skip ci]) |
| H02 | [OpenUI](https://github.com/4inzOoalGown/OpenUI) | private | `claude/import-from-opensuite` | `3f59a26` | `8cd8a5c` | see F | not run ([skip ci]) |

- **Synchronisation:** each standalone repository is updated on `claude/import-from-opensuite` by a merge of the app folder as extracted from OpenSuite (`ecosystem/tools/extract-app.sh`: app plus vendored OpenUI, its own workflow and generated files). Before every push the old remote head was checked to be an ancestor of the new head (no force-push needed or used). After the merge the app tree was compared with OpenSuite: identical except the generated `.gitignore`.
- **Verification basis:** an app was synchronised only after its OpenSuite CI run on a commit with the same app tree had passed on Linux and the Windows runner (F). OpenPhoto's repository was empty before; it was filled from OpenSuite `bcb1d63`.
- **Session-5 OpenUI change:** after the OpenUI grid fix (`4425d15`) passed in all 36 runs, it was propagated to 29 repositories whose only change was `vendor/openui/SOURCE` and `vendor/openui/dist/openui.css`.
- **Standalone CI:** not run. Sync commits carry `[skip ci]`; private-repository Actions were blocked by billing in session 4 and were not triggered again. **No standalone CI result is claimed.**
- **Access problems:** C02 OpenLux and X06 OpenNull: "GitHub access to this repository is not enabled for this session" (HTTP 403). Not changed.
- **Billing:** no spending limit or billing setting was changed.
- **Default branches:** for OpenPhoto and OpenAudit the API reports `main` as default branch, but `git ls-remote` shows no `main` branch; their only branch is `claude/import-from-opensuite`. The owner may want to set the default branch. Nothing was created or merged on `main`.

## D. Existing application improvements

Line counts are `git diff --shortstat 0a9ea4e HEAD -- incubator/<app>` without screenshots. CI result per app in F. "AI review" means a review by an AI agent or the lead AI session.

### D1. OpenClean (A03): residual safety defects
- **Changes (35 files, +2808/−365):** Windows rename through the checked handle with the destination folder handle (`SetFileInformationByHandle`, no path-based call; refused where unsupported); quarantine verification on demand and before every permanent delete; restore journal; destination checks (network, read-only, case-insensitive). Main files: `openclean-core/src/clean.rs`, `fsx.rs`, `tree.rs`, `tests/residual.rs`, `openclean-cli/tests/crash.rs`.
- **Fixed defects, each with a regression test (3 of the 4 tests fail on the session-4 code):** a file locked with `flock` was moved (Linux `/proc/locks` now checked); a file swapped in by name before `unlinkat` was deleted (removal now inside a private folder, entry checked right before `unlinkat`); a permanent delete removed a batch whose quarantine copy had changed; a protected folder under a root given by another spelling was listed.
- **Remaining:** residual TOCTOU windows listed in the README risk table; the Windows handle rename is type-checked and runs in Windows CI only. **The warning against use on real personal files stays. No claim of absolute protection against data loss.**

### D2. OpenBackup (A08): reliability and format review
- **Changes (54 files, +5138/−153):** scheduled backups and scheduled verification (full or random sample) while the app is open, missed-run handling, desktop notifications; destination checks before every scheduled run (repository id, writable probe, mounted network share with recorded mount point and file-system type; never writes into an empty mount-point folder). Files: `openbackup-core/src/schedule.rs`, `destination.rs`, `tests/schedule.rs`, `tests/security.rs`, `openbackup-cli/tests/faults.rs`.
- **Fixed after an AI-agent format and code review (`docs/REVIEW-S5.md`):** encryption downgrade through an unauthenticated config refused; Argon2 and FastCDC parameters from the config bounded; untrusted sizes capped before allocation; locks of running operations no longer deleted (heartbeats); damage messages name the full chunk id; leftover temp files listed and removed by prune; fault-injection tests.
- **Remaining:** scheduler runs only while the app is open (no system service); open format limits #9–#12 in the README; the review weighs moving to an established engine. **OpenBackup must not be the only backup.**

### D3. OpenHub (H01): production readiness
- **Version:** settled at **0.3.0** (Cargo, package.json, tauri.conf.json, CHANGELOG, registry, installer names), checked by `versions.mjs` in CI.
- **Changes (73 files, +6098/−268):** named catalogue sources (add/remove/enable/disable/test; one trust anchor per data folder); installed apps stay listed after removal from the catalogue; per-file record (size, SHA-256) with a file check (intact/changed/missing/added/unrecorded); read-only detection of same-name programs in the Windows uninstall registry; update badge and release details; offline freshness states; expired metadata blocks install and update (OH-EXPIRED); persistent sequential download queue (pause, cancel, retry; restored as interrupted only while the verified metadata is unchanged); install stages; 17 stable `OH-*` error codes with EN/DE explanations and a copyable report with credentials removed; per-application publisher key allowlist (OH-PUBLISHER); downloaded installers are stored and shown in their folder, never started; controlled test catalogue and a 127.0.0.1-only HTTPS test server behind `OPENHUB_DEV_TOOLS=1` with throw-away keys. Files: `openhub-core/src/{queue.rs,detect.rs,tuf/sample.rs,hub.rs,service.rs,error.rs}`, `openhub-cli/src/devserve.rs`, `tests/features.rs`, `app/src/views/Downloads.tsx`.
- **Review by the lead session:** checked the dev-tool gate, the loopback bind of the test server, that `open_folder` only opens the verified-installer folder, and that no download is executed.
- **Tests:** CI Linux Rust 174 (89 TUF attack/consistency tests, 14 feature tests, fault injection at 5 abort points), browser e2e 39, native GUI 8 (including the controlled catalogue over HTTPS); Windows runner Rust 180, native GUI 8.
- **Remaining:** no production catalogue, no production keys, no code signing; Windows uninstall-registry detection not verified at runtime; sources, publisher rules and the error dialog only in browser e2e; no TUF delegations; queue sequential; proxy credentials stored in plain text in the config file (never shown in errors, history or reports).

### D4. OpenMonitor (A04): memory growth — cause found and fixed
- **Cause (measured):** every number was formatted with `Number.prototype.toLocaleString`. In JavaScriptCore each call creates a new `Intl.NumberFormat` whose ICU memory lies on the glibc heap, outside the JS heap, so garbage collection did not see it. The Processes view formats about 120 numbers per render every 500 ms. Evidence: glibc `[heap]` of the web process 3.8 → 62–66 MB in 4 min; `malloc_stats` 40.4 MB in use; with one reused formatter injected into the unchanged build 3.8 MB in use; JS heap after collection 3.5–5.3 MB throughout. Ruled out: IPC payload, row order, DOM size (363 elements constant), retained React objects.
- **Fix (17 files, +923/−32):** cached formatters (bounded, 64 per kind), memoised process rows, and an unchanged process list answered with a 120-byte reply instead of about 5 KB. A vitest test bans `toLocale*String(` and `new Intl.` outside `model.ts`; e2e checks bound rows, DOM size and reply size.
- **Measured (same VM, debug builds, Processes view):** see H. Web-process anonymous memory 64.7–90.4 MB over minutes 32–64 of a 60-minute run, against 120–150 MB before.
- **Remaining:** one unexplained web-process peak (333 MB RSS once while the VM was compiling), not reproduced; debug builds only; WebView2 on Windows not measured.

### D5. OpenLearn (F05): exam persistence
- **Changes (62 files, +6085/−375):** every exam answer saved in SQLite on change (immediate transaction, revision counter); active-time timer from heartbeats; resume or abandon after a crash or close; idempotent submit; answers sent after the time limit ignored; FSRS-6 practice besides Leitner; schema migration v1→v3 in one transaction with a `VACUUM INTO` backup first; images and KaTeX with limits; PDF text import with source references. Files: `openlearn-core/src/{exam.rs,study.rs,srs.rs}`, `tests/features.rs`, `tests/upgrade.rs`; 9 fault-injection kill/resume tests.
- **Remaining:** the answer-field input fix was verified with programmatic WebDriver input only, not with real keystrokes; no FSRS parameter optimisation; no teacher-reviewed material.

### D6. OpenRecover (A01): file-system expansion
- **Changes (62 files, +4302/−107):** exFAT listing and recovery; ext2/3/4 listing (extents, block maps, htree, deleted names in directory slack, orphan inodes); NTFS `$ATTRIBUTE_LIST` and extension records; partition detection by signature; integrity levels verified / structure_valid / unverified / partial / fragmented_unknown (no file is called intact; only PNG with all CRCs and exact length can be "verified"); imaging of **image files** with source identity check, no overwrite, destination not the source, per-sector retry with bad-range map, read-back verification, SHA-256 sidecar, cancel and resume. Files: `openrecover-core/src/fs/{ext4.rs,exfat.rs}`, `imaging.rs`, `tests/filesystems.rs`, `tests/imaging.rs`.
- **Source protection:** sources opened read-only; no raw writes; **physical-device imaging stays disabled** with the reason shown. SSD TRIM and encryption limits are stated in the app and README.
- **Remaining:** no real damaged media; fragmented files only classified, not reassembled; ext4 `meta_bg` refused.

### D7. OpenPrivacy (D07): first controlled changes
- **Changes (47 files, +3275/−111):** three documented per-user HKCU preferences (website access to the language list, app-launch tracking, online speech recognition): plan with exact write and policy state, approval by plan id (stale plans refused), original value journalled atomically before the write, read-back verification, exact restore (type and bytes, or deletion of a value that did not exist), conflict check before restore; policy-managed settings refused. Nothing touches antivirus, firewall, updates or other protections.
- **Tests:** simulated registry and journal tests on Linux; on the Windows runner a real backend test on a **disposable HKCU fixture key** (`real_registry_backend_on_a_disposable_hkcu_fixture_key ... ok`). The three real settings were not changed on any machine.

### D8. OpenParts (G07)
- **Changes (62 files, +9425/−207):** purchase orders, suppliers, EAN-8/13 with checksum, Code128-B/C, label sheet templates, inventory reports, attachments, schema 2.
- **Defects found and fixed in review/CI:** (1) **security**: "Open" could hand any attached file, including executables, to the system opener — now an allowlist of document and image types, with unit and mock-runtime tests (an attached `setup.bat` is refused and the opener is never called); (2) backup restore with attachments failed on Windows with "Access is denied" (flush on a read-only handle; found by the Windows runner); (3) below about 1120 px (German) the status bar widened the whole window — the browser check now covers 960×640, 1280×720 and 3840×2160 and fails without the fix; (4) the keyboard-wedge and GTIN scan checks timed out intermittently (once in 5 local runs and once in the full regression). Cause: Playwright typed the code key by key, and one renderer stall of more than 100 ms split the scan into two bursts, so the app correctly treated it as typing. A probe measured a 4.4 ms gap between keys normally and 125.1 ms when the renderer was blocked once for 120 ms. Fix (`8550b0f`): the checks now dispatch the whole code as one key burst, like a scanner; slow typing is still tested with real keystrokes. 31/0 in 5 local runs. With the threshold set to an impossible value the check fails (2 failed), so it still tests the threshold.
- **Remaining:** set C, EAN and label sheets checked only by the tests' own decoders; scan timing is tested with synthetic key events, not with a real scanner; Enter in the label queue under WebKitGTK WebDriver.

### D9. OpenGarage (G02)
- **Changes (51 files, +5850/−310):** PDF report per vehicle and period; maintenance templates due by km or months; reminder states with lead time; document expiry; backup verification (archive and per-file SHA-256, SQLite `integrity_check` on a copy; a failed check does not replace the last verified backup); SVG cost charts; schema v3 with a copy before upgrading. Fixed: a file created between check and rename could be overwritten.

### D10. OpenBench (A05)
- **Changes (20 files, +707/−183):** comparison rule 2 (METHODOLOGY.md): a difference counts only if the 95 % Welch interval of Δ lies beyond ±3 % **and** the interquartile ranges do not overlap; otherwise "within noise"; warnings when conditions differ. Warm-up, repetitions, median, percentiles and CV existed and are kept. Fixed: the Tauri compare command took String arguments.
- **Not done:** GPU adapter detection and GPU compute benchmark. Validated on synthetic samples only.

### D11. Smaller fixes
- **OpenLauncher (E01):** sessions get an end record when the launcher closes ("launcher closed"); open sessions are closed at the next start with the last heartbeat ("estimated end"). Tested with the mock runtime and a fake spawner, not with a real game. The README line "These CI runs predate the session end records" is outdated (CI on `4425d15` includes them).
- **OpenCalc (C05):** a calculation continued on a new PDF page now repeats its heading.
- **OpenDriver (A06):** WMI classes differing only in case are one class; the reported spelling is kept per device. Driver-package backup not started.
- **OpenUI (H02):** `.ou-app` grid column limited to the window (`minmax(0, 1fr)`), found through an OpenPhoto Windows native failure (Export button outside the 1028 px window). Visual tests 28/28, node tests 6/6; every app CI ran with it.
- **OpenMesh3D (G05, new this session):** the native size check of the full regression found the German toolbar cut off at 1280×720 and 1920×1080 ("Analysieren", "Einstellungen" outside the window). The toolbar now hides its button labels (icons and tooltips stay) step by step only while they do not fit, and wraps to a second row as the last step (`ResizeObserver`, five levels). A new browser check covers 1024×768 to 3840×2160 and fails without the fix (17 passed / 1 failed at 1440×900). The first version (`560a984`, three levels) passed locally but failed on the CI runner at 1280×720 because the runner's fonts are wider ("Einstellungen" still outside); the second version passed locally with letter spacing forced wider (levels 3 and 4 reached at 1152 and 1024 px, no control outside the window), plus native sizes and GDK scale 2.
- **OpenDisk (A02), OpenSearch (A07):** no functional change; OpenUI update only.

## E. New applications

Generated from `ecosystem/registry.json` (kept in step with the READMEs) and the CI table in F. Every app has README, LICENSE (Apache-2.0, proposed), TESTING notes, known limitations and a security section in its README. Benchmarks are in each README; selected numbers are in H.

### E1. OpenAsset (E07), `incubator/openasset`, 0.1.0, Functional prototype

- **Implemented:** Background indexing of user library folders (resumable rescans by size/mtime and BLAKE3; originals never modified); Metadata: PNG/JPEG/WebP/TIFF with EXIF, WAV/MP3/FLAC, OBJ/MTL, STL, glTF/GLB (vertices, triangles, bounds, materials, textures); Tags, ratings, licence/source/attribution, collections, projects; FTS5 search with filters; duplicate groups by full hash; Thumbnail cache with LRU limit (images, audio waveform, CPU-rendered meshes); image, audio and three.js model preview; CLI and desktop app, EN/DE (de-CH), light/dark.
- **Architecture and dependencies:** Rust core + CLI + Tauri 2 (React/TS UI, OpenUI); SQLite/FTS5 catalogue, BLAKE3. Depends on: OpenUI. Licence Apache-2.0 (proposed).
- **User interface:** Tauri 2 desktop app with OpenUI, EN/DE, light/dark; 10 screenshots in `incubator/openasset/docs/screenshots/`.
- **Build and tests:** CI run [48652766690](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48652766690) on `4425d15`, success: Linux Rust 30, vitest 19, browser e2e 15, native GUI 7; Windows runner Rust 29, vitest 19, native GUI 7, NSIS and MSI install/start/uninstall smoke passed.
- **Known bugs:** Files up to 256 MiB are read into memory; 4 workers can reach about 1 GiB on very large files.
- **Missing / not verified:** XMP sidecars; Rename/move tracking; Physical Windows PC (only the CI runner); macOS; Real-world large libraries, cold-cache measurement.
- **Installer:** artifact `openasset-unsigned-preview` (see F).

### E2. OpenTransfer (D05), `incubator/opentransfer`, 0.1.0, Functional prototype

- **Implemented:** Pairing by one-time code or QR (address, key fingerprint prefix, token) with a six-digit verification code confirmed on both devices; Mutual TLS 1.3 over QUIC accepting only paired keys; TLS resumption disabled; unpair removes trust; Receiving off by default; every incoming transfer needs approval (sender, key, files, size, destination, free space); Files and folders with per-chunk and per-file BLAKE3 checks, resume via .part files, cancel on both sides, history; Destination path safety (no absolute paths, .., reserved names, symlinks, overwrite); optional mDNS discovery (off by default); CLI and desktop app, EN/DE (de-CH), light/dark.
- **Architecture and dependencies:** Rust core + CLI + Tauri 2 (React/TS UI, OpenUI); QUIC (quinn) + rustls TLS 1.3 with pinned Ed25519 keys; BLAKE3. Depends on: OpenMesh, OpenUI. Licence Apache-2.0 (proposed).
- **User interface:** Tauri 2 desktop app with OpenUI, EN/DE, light/dark; 13 screenshots in `incubator/opentransfer/docs/screenshots/`.
- **Build and tests:** CI run [48652766648](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48652766648) on `4425d15`, success: Linux Rust 53, vitest 13, browser e2e 11, native GUI 3; Windows runner Rust 51, vitest 13, native GUI 3, NSIS and MSI install/start/uninstall smoke passed.
- **Missing / not verified:** Relay for transfers across networks; Automated discovery test, IPv6 tests; File times and permissions; Physical Windows PC (only the CI runner) and macOS, transfers between two real machines.
- **Installer:** artifact `opentransfer-unsigned-preview` (see F).

### E3. OpenOCR (F04), `incubator/openocr`, 0.1.0, Functional prototype

- **Implemented:** Tesseract discovery (setting, PATH, standard folders) with version and language list; clear banner when missing, never invented text; Import of PNG, JPEG, multi-page TIFF, folders and scanned PDFs (DCT, Flate, LZW, RunLength, CCITT G4, indexed, CMYK images); Preprocessing: rotation, OSD auto-rotation, deskew, Otsu binarisation, despeckle; originals never modified; Background recognition with per-page progress and cancel; word and page confidence; low-confidence highlighting; Word box viewer, corrections with revert; export to searchable PDF (invisible text layer), TXT and JSON without overwriting; SQLite history with full-text search; CLI and desktop app, EN/DE (de-CH), light/dark.
- **Architecture and dependencies:** Rust core + CLI + Tauri 2 (React/TS UI, OpenUI); Tesseract (external, user-installed) via hOCR; lopdf. Depends on: OpenUI. Licence Apache-2.0 (proposed).
- **User interface:** Tauri 2 desktop app with OpenUI, EN/DE, light/dark; 10 screenshots in `incubator/openocr/docs/screenshots/`.
- **Build and tests:** CI run [48652766719](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48652766719) on `4425d15`, success: Linux Rust 48, vitest 12, browser e2e 17, native GUI 6; Windows runner Rust 48, vitest 12, native GUI 6, NSIS and MSI install/start/uninstall smoke passed.
- **Known bugs:** Recognising again discards corrections (the app warns first); Searchable PDF stores a re-encoded JPEG of the aligned image.
- **Missing / not verified:** Rendering of born-digital/vector PDF pages; JBIG2, JPX, CCITT G3; Real scans and photos; Physical Windows PC (only the CI runner); macOS.
- **Installer:** artifact `openocr-unsigned-preview` (see F).

### E4. OpenSync (D04), `incubator/opensync`, 0.1.0, Functional prototype

- **Implemented:** Device pairing by device ID (BLAKE3 of the public key) compared on both screens; unpaired devices refused in the TLS handshake and listed as requests; Two-way folder sync with 128 KiB block reuse, resume, atomic writes and per-block and per-file hash checks; Version history with retention and restore; conflicts kept as sync-conflict copies and resolved by the user; Selective sync (ignore patterns, subfolders per device), bandwidth limits per direction, transfer log and statistics; Mass-deletion guard that pauses the folder, missing-folder-marker guard, crash journal replay; CLI and desktop app, EN/DE (de-CH), light/dark.
- **Architecture and dependencies:** Rust core + CLI + Tauri 2 (React/TS UI, OpenUI); QUIC (quinn) + rustls TLS 1.3 with pinned Ed25519 device certificates; BLAKE3 blocks. Depends on: OpenUI. Licence MPL-2.0 (proposed).
- **User interface:** Tauri 2 desktop app with OpenUI, EN/DE, light/dark; 26 screenshots in `incubator/opensync/docs/screenshots/`.
- **Build and tests:** CI run [48652766797](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48652766797) on `4425d15`, success: Linux Rust 59, vitest 10, browser e2e 14, native GUI 4; Windows runner Rust 59, vitest 10, native GUI 4, NSIS and MSI install/start/uninstall smoke passed.
- **Known bugs:** Conflict winner depends on modification times (wrong clocks can pick the wrong one).
- **Missing / not verified:** Discovery and NAT traversal/relay; File watching (scan per session); Symlinks, empty folders, case-insensitive name clashes; Sync between real separate machines; physical Windows PC (only the CI runner); macOS.
- **Installer:** artifact `opensync-unsigned-preview` (see F).

### E5. OpenNet (D06), `incubator/opennet`, 0.1.0, Functional prototype

- **Implemented:** Explicit scope list that must be confirmed before any probe; public addresses only one at a time with their own confirmation; broadcast, multicast, unspecified and reserved ranges always refused; Rate limits enforced in the core (at most 10 probes/s, 4 in parallel, 250 ms per host); users can only lower them; Reachability by ICMP echo or TCP connect to listed ports, latency with jitter and loss, route trace (Linux UDP, Windows ICMP); DNS diagnostics against in-scope servers; read-only SNMP v2c/v3 GET/WALK (never SET), credentials not stored; Bandwidth only between two OpenNet endpoints with an access code; server closes after 5 wrong codes; Local interfaces, routes, resolvers and neighbour table; inferred topology view; availability history and monitoring; Markdown/HTML/JSON reports; CLI and desktop app, EN/DE (de-CH), light/dark.
- **Architecture and dependencies:** Rust core + CLI + Tauri 2 (React/TS UI, OpenUI); SQLite history; hickory-proto (DNS messages); snmp2 (read-only SNMP). Depends on: OpenUI. Licence Apache-2.0 (proposed).
- **User interface:** Tauri 2 desktop app with OpenUI, EN/DE, light/dark; 22 screenshots in `incubator/opennet/docs/screenshots/`.
- **Build and tests:** CI run [48652767122](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48652767122) on `4425d15`, success: Linux Rust 39, vitest 10, browser e2e 17, native GUI 8; Windows runner Rust 39, vitest 10, native GUI 8, NSIS and MSI install/start/uninstall smoke passed.
- **Known bugs:** Probe counter is per process; Loopback bandwidth mostly measures memory copies.
- **Missing / not verified:** Route trace on macOS and IPv6 trace on Windows; IPv6 neighbours on Linux; Real-network, ICMP, SNMP v3 and Windows/macOS runtime verification.
- **Installer:** artifact `opennet-unsigned-preview` (see F).

### E6. OpenDNS (D01), `incubator/opendns`, 0.1.0, Functional prototype

- **Implemented:** Local DNS resolver over UDP and TCP with LRU cache (TTL clamp, negative caching, no caching of SERVFAIL or truncated answers); DNS-over-TLS and DNS-over-HTTPS upstreams with certificate checks that cannot be turned off; failover order; Filter lists (hosts, plain domains, wildcards, AdBlock-style rules with exceptions), categories, own allow/block rules, CNAME inspection; block answer 0.0.0.0, NXDOMAIN or REFUSED; Local A/AAAA/CNAME records with PTR answers; client groups with their own filter settings; Query log off/anonymised/full with retention; hourly statistics; List updates only from https URLs the user enters, with size limit, ETag and last good copy; no third-party lists shipped; Exposure protection: default 127.0.0.1:5335, client ranges wider than /8 (/16 IPv6) refused, public or wildcard bind needs explicit confirmation, per-client rate limit, AXFR/IXFR refused; Headless serve mode and desktop app, EN/DE (de-CH), light/dark.
- **Architecture and dependencies:** Rust core + CLI + Tauri 2 (React/TS UI, OpenUI); hickory-proto; rustls (ring) for DoT/DoH upstreams; reqwest for list updates; SQLite log and statistics. Depends on: OpenUI. Licence AGPL-3.0-or-later (proposed).
- **User interface:** Tauri 2 desktop app with OpenUI, EN/DE, light/dark; 14 screenshots in `incubator/opendns/docs/screenshots/`.
- **Build and tests:** CI run [48652766771](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48652766771) on `4425d15`, success: Linux Rust 59, vitest 11, browser e2e 13, native GUI 4; Windows runner Rust 59, vitest 11, native GUI 4, NSIS and MSI install/start/uninstall smoke passed.
- **Known bugs:** Config changes from another process take up to 2 s; cached answers can be served meanwhile; Query log shows the group id, not its name.
- **Missing / not verified:** DNSSEC validation; DNS-over-QUIC; DoT/DoH server for clients; DHCP and MAC-based blocking; Real network, port 53 and Windows/macOS verification.
- **Installer:** artifact `opendns-unsigned-preview` (see F).

### E7. OpenFPS (E02), `incubator/openfps`, 0.1.0, Functional prototype

- **Implemented:** Live monitor: FPS, frame time, 1 % low, CPU per core, RAM, GPU load, VRAM and temperatures where a source exists; unavailable values shown with the reason; Frame sources: PresentMon installed by the user (exact command shown, never downloaded, never self-elevating; ETW access check with guidance), MangoHud log folder; Import of PresentMon 1.x/2.x CSV and MangoHud logs; statistics (average, 1 %/0.1 % low, percentiles, stutter count); Recording with delay and duration, history with notes, comparison, CSV/JSON/Markdown/HTML export; Overlay window (transparent, always on top, click-through) with position and content settings; EN/DE (de-CH), light/dark, keyboard shortcuts.
- **Architecture and dependencies:** Rust core + CLI + Tauri 2 (React/TS UI, OpenUI); sysinfo; NVML loaded at run time, amdgpu/i915 sysfs, DXGI/PDH; SQLite runs. Depends on: OpenUI. Licence Apache-2.0 (proposed).
- **User interface:** Tauri 2 desktop app with OpenUI, EN/DE, light/dark; 14 screenshots in `incubator/openfps/docs/screenshots/`.
- **Build and tests:** CI run [48652766670](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48652766670) on `4425d15`, success: Linux Rust 64, vitest 15, browser e2e 19, native GUI 6; Windows runner Rust 62, vitest 15, native GUI 6, NSIS and MSI install/start/uninstall smoke passed.
- **Known bugs:** Always-on-top of the overlay not verifiable under Xvfb.
- **Missing / not verified:** Global hotkey; Overlay over exclusive full-screen games; PresentMon display-based metrics; Any run with a real game, real PresentMon/MangoHud output or real GPU sensors; physical Windows PC (only the CI runner).
- **Installer:** artifact `openfps-unsigned-preview` (see F).

### E8. OpenOBD (G01), `incubator/openobd`, 0.1.0, Functional prototype

- **Implemented:** Read-only diagnostics through an allowlist of adapter and OBD commands (modes 01, 02, 03, 07, 09, 0A); no ECU programming, coding, immobiliser or security-access commands; Clearing trouble codes (mode 04): off by default; refused while the engine runs (checked before the dialog and again right before sending); consequences dialog with acknowledgement; single-use 2-minute token; sent once; logged; CAN 11/29-bit with ISO-TP, K-line/J1850 frames; supported-PID bitmaps, 46 mode 01 PIDs, readiness monitors, VIN/CALID/CVN/ECU name, freeze frame; Trouble code decoding P/C/B/U (no descriptions: no freely licensed source); VIN check digit, region and model year; Fuel consumption estimate (PID 5E, MAF or speed-density) with formula and assumptions, always labelled as estimate; Live data, graphs, logging with CSV export, reports (HTML/Markdown/JSON), vehicle profiles; ELM327 simulator (4 scenarios incl. errors) over TCP loopback or a Linux PTY; EN/DE (de-CH), light/dark.
- **Architecture and dependencies:** Rust core + CLI + Tauri 2 (React/TS UI, OpenUI); ELM327/STN11xx over serial (serialport) or TCP; SQLite logs; built-in ELM327 simulator. Depends on: OpenUI. Licence GPL-3.0-or-later (proposed).
- **User interface:** Tauri 2 desktop app with OpenUI, EN/DE, light/dark; 14 screenshots in `incubator/openobd/docs/screenshots/`.
- **Build and tests:** CI run [48652766601](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48652766601) on `4425d15`, success: Linux Rust 43, vitest 11, browser e2e 15, native GUI 6; Windows runner Rust 42, vitest 11, native GUI 5, NSIS and MSI install/start/uninstall smoke passed.
- **Known bugs:** Details-pane width remembered from the first window size.
- **Missing / not verified:** Trouble code descriptions and manufacturer (WMI) names; J1939, BLE, modes 05/06/08; Any test with a real adapter or vehicle; physical Windows PC (only the CI runner).
- **Installer:** artifact `openobd-unsigned-preview` (see F).

### E9. OpenPrint (G03), `incubator/openprint`, 0.1.0, Functional prototype

- **Implemented:** Printer list and detail for Moonraker, OctoPrint (API key) and PrusaLink (digest or API key): state, progress, temperatures, remaining time, offline reason; Pause/resume; cancel and emergency stop only with confirmation (emergency stop only where the API documents it); Temperature limit = lower of profile maximum and firmware maximum (Klipper configfile max_temp); values above the limit refused, values above a threshold need confirmation; G-code check before upload: firmware save/reset, PID/autotune, steps/motion limits, motor current, firmware update/restart, offsets/geometry, endstop disabling, cold extrusion and temperatures above the limit are reported with line numbers; a blocked file needs a per-file override bound to its SHA-256, re-checked at start; Queue per printer or any printer; every start needs the bed-clear confirmation; auto-start only opens that dialog; Printer files, filament spools with automatic deduction, profiles, SQLite history, notifications, maintenance intervals, mDNS discovery (off by default); Credentials in the OS keychain; plain-file fallback only after explicit consent with a permanent warning; TLS validation cannot be disabled; plain-HTTP printers marked; EN/DE (de-CH), light/dark.
- **Architecture and dependencies:** Rust core + CLI + Tauri 2 (React/TS UI, OpenUI); Moonraker, OctoPrint and PrusaLink HTTP APIs (documented endpoints only); rustls with platform verifier; SQLite; OS keychain via keyring; loopback fake printers for tests. Depends on: OpenSlicer, OpenUI. Licence GPL-3.0-or-later (proposed).
- **User interface:** Tauri 2 desktop app with OpenUI, EN/DE, light/dark; 12 screenshots in `incubator/openprint/docs/screenshots/`.
- **Build and tests:** CI run [48652767069](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48652767069) on `4425d15`, success: Linux Rust 26, vitest 12, browser e2e 23, native GUI 6; Windows runner Rust 26, vitest 12, native GUI 6, NSIS and MSI install/start/uninstall smoke passed.
- **Known bugs:** OctoPrint reports Ready after a cancel; the history entry records the cancel from OpenPrint's own action; Maintenance 'Last done' shows the counter start date for tasks never done; Files already on the printer are not read and therefore not checked (a warning is shown).
- **Missing / not verified:** Jog/home controls (deliberately excluded), Moonraker WebSocket (polling instead), multi-tool/chamber display; Bambu Lab (no published local API); Any test with a real printer; keychain round trip; physical Windows PC (only the CI runner).
- **Installer:** artifact `openprint-unsigned-preview` (see F).

### E10. OpenSchema (C04), `incubator/openschema`, 0.1.0, Functional prototype

- **Implemented:** Project with circuit, single-line, distribution, principle and terminal pages; symbols with connection points, wires, devices with identifiers in the style of IEC 81346, cables with cores; Netlist by union-find over wires, bridging symbols, page connectors and named potentials; cross-references /page.column with contact mirrors; Deterministic wire numbering (3 schemes, locked numbers kept, new-wires-only mode); 25 check kinds with location and jump (unconnected pins, duplicate identifiers, shorts between named potentials, contacts without main device, reused cable cores, unpaired page connectors and more); Reports (material, wire, terminal, cable, potential lists) as CSV with formula-injection guard; multi-page A3 PDF; DXF R12 per page; SVG editor with grid snap, place/wire/move/rotate/delete, undo/redo, inspector, library search; 24 symbols drawn in the style of IEC 60617 (not verified); EN/DE (de-CH), light/dark; atomic save with .bak.
- **Architecture and dependencies:** Rust core + CLI + Tauri 2 (React/TS SVG editor, OpenUI); versioned JSON project file; own PDF and DXF R12 writers. Depends on: OpenElec, OpenPanel, OpenUI. Licence GPL-3.0-or-later (proposed).
- **User interface:** Tauri 2 desktop app with OpenUI, EN/DE, light/dark; 8 screenshots in `incubator/openschema/docs/screenshots/`.
- **Build and tests:** CI run [48652766763](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48652766763) on `4425d15`, success: Linux Rust 31, vitest 19, browser e2e 15, native GUI 6; Windows runner Rust 31, vitest 19, native GUI 6, NSIS and MSI install/start/uninstall smoke passed.
- **Known bugs:** Wires have at most one bend; T-joints need a junction symbol; Large projects are slow in the editor because the whole project crosses IPC on every analysis.
- **Missing / not verified:** PLC I/O, macros/black boxes, revisions, free graphics/text, symbol editor, CAD import, electrical calculations; Review of symbols and identifiers by an electrical engineer; Physical Windows PC (only the CI runner); PDF/DXF opened in CAD or Acrobat.
- **Notes:** No conformance with IEC 60617, IEC 81346, EN 61082 or NIN is claimed or checked.
- **Installer:** artifact `openschema-unsigned-preview` (see F).

### E11. OpenVault (D02), `incubator/openvault`, 0.1.0, Functional prototype

- **Implemented:** Vault file: Argon2id (default 64 MiB, 3 passes; weaker values need confirmation), random vault key wrapped with XChaCha20-Poly1305, payload sealed with the full header as associated data, new random nonce on every save; distinct errors for wrong password and damaged file; password change re-wraps the key; Atomic save: temp file, fsync, read back and verify, .bak of the previous version, rename, directory fsync; refuses to overwrite a file changed by another program; Logins and secure notes, folders, tags, favourites, search, password history (5); Generator from the OS random source without modulo bias (characters or passphrase from an own 1,500-word list) with entropy; zxcvbn strength; local security report (weak, reused, old, http); no online breach lookup; TOTP (RFC 6238, tested with the RFC vectors); Auto-lock on inactivity, after sleep (clock jump) and on exit, keys zeroized; clipboard cleared after a set time only if it still holds the copied value; secrets reach the UI only on Show/Copy; Encrypted backup; plaintext CSV export only after explicit confirmation; CSV import (generic, Bitwarden, KeePassXC, KeePass 2) with preview; CLI (init, list, show, get, add, totp, generate, report, import, backup, export-csv, passwd, bench); EN/DE (de-CH), light/dark.
- **Architecture and dependencies:** Rust core + CLI + Tauri 2 (React/TS UI, OpenUI); Argon2id + XChaCha20-Poly1305 (RustCrypto), zeroize; single encrypted vault file with documented versioned format. Depends on: OpenUI, OpenHub. Licence GPL-3.0-or-later (proposed).
- **User interface:** Tauri 2 desktop app with OpenUI, EN/DE, light/dark; 19 screenshots in `incubator/openvault/docs/screenshots/`.
- **Build and tests:** CI run [48652766669](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48652766669) on `4425d15`, success: Linux Rust 64, vitest 14, browser e2e 16, native GUI 6; Windows runner Rust 63, vitest 14, native GUI 6, NSIS and MSI install/start/uninstall smoke passed.
- **Known bugs:** Whole vault is rewritten on every change: with 10,000 items a save takes about 2-3 s in a debug build; CSV export does not neutralise spreadsheet formulas (changing values would corrupt passwords); documented.
- **Missing / not verified:** KDBX import, browser integration, sync, screen-lock detection, QR codes, HOTP; Independent security audit (an AI-agent review is not an audit); Physical Windows PC (only the CI runner); release-build performance.
- **Installer:** artifact `openvault-unsigned-preview` (see F).

### E12. OpenCable (C06), `incubator/opencable`, 0.1.0, Functional prototype

- **Implemented:** Cable tray network (nodes, segments, compartments with allowed categories), equipment, cables with generic sample cable types (no manufacturer data); A* routing with category/compartment rules, separation by compartment or segment, capacity-aware first pass with over-capacity fallback, waypoints, reasons when no route exists; locked cables keep their route; Length = path + drops + reserves, shown broken down; fill by circle or square area with reserve, warning and overfill (limits are user settings); Renumbering from a pattern with preview, pulling list, materials (fittings marked as estimate), drum totals; Exports: CSV with formula neutralisation, XLSX, HTML/Markdown reports, IFC4 (not verified with authoring tools); IFC import with preview, node merging and GUID re-import; Plan with pan/zoom and route highlighting, virtualized cable schedule with inline edit, inspector, undo/redo; EN/DE (de-CH), light/dark; atomic save with .bak.
- **Architecture and dependencies:** Rust core + CLI + Tauri 2 (React/TS SVG plan, OpenUI); versioned JSON project file; own XLSX writer/reader; IFC4 STEP export and import. Depends on: OpenCalc, OpenElec, OpenBIM, OpenUI. Licence GPL-3.0-or-later (proposed).
- **User interface:** Tauri 2 desktop app with OpenUI, EN/DE, light/dark; 13 screenshots in `incubator/opencable/docs/screenshots/`.
- **Build and tests:** CI run [48652767060](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48652767060) on `4425d15`, success: Linux Rust 38, vitest 14, browser e2e 16, native GUI 6; Windows runner Rust 38, vitest 14, native GUI 6, NSIS and MSI install/start/uninstall smoke passed.
- **Known bugs:** At 20,000 cables every edit takes seconds in a debug build because all cables are rerouted; Equipment labels appear only above 18 px/m.
- **Missing / not verified:** Incremental rerouting (every edit reroutes all cables); Level of detail for large plans; Physical Windows PC (only the CI runner); IFC/XLSX opened in real BIM or spreadsheet tools; real BIM exports as input.
- **Notes:** Fill limits and separation rules are user settings; nothing is checked against EN 50174, IEC 60364 or NIN.
- **Installer:** artifact `opencable-unsigned-preview` (see F).

### E13. OpenBIM (C03), `incubator/openbim`, 0.1.0, Functional prototype

- **Implemented:** IFC reading: units, placements, spatial structure, property and quantity sets, materials, openings and fills, georeferencing (IfcMapConversion); parser limits nesting depth; Meshing of extrusions, faceted B-rep, surface models, polygonal/triangulated face sets, mapped items, swept disk solids; elements that fall back to a box or have no geometry are reported with the unsupported IFC types; Federation of several models with per-model view transforms; transformed copy exported only to a new file; 3D viewer with section planes, isolate/hide/ghost, colour modes, picking, measurement, storey tree; Clash detection (sweep-and-prune + triangle tests) with tolerance and clearance, opening/fill suppression, persistent statuses and grouping; revision comparison by GlobalId; BCF 2.1/3.0 import and export with snapshots (documented deviations); coordination report HTML/Markdown/JSON in EN or DE; EN/DE (de-CH), light/dark.
- **Architecture and dependencies:** Rust core + CLI + Tauri 2 (React/TS UI, three.js viewer, OpenUI); own STEP/IFC parser (IFC2x3, IFC4); BCF 2.1/3.0 zip+XML. Depends on: OpenUI, OpenHub. Licence MPL-2.0 (proposed).
- **User interface:** Tauri 2 desktop app with OpenUI, EN/DE, light/dark; 14 screenshots in `incubator/openbim/docs/screenshots/`.
- **Build and tests:** CI run [48652767073](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48652767073) on `4425d15`, success: Linux Rust 36, vitest 15, browser e2e 20, native GUI 6; Windows runner Rust 36, vitest 15, native GUI 6, NSIS and MSI install/start/uninstall smoke passed.
- **Known bugs:** At 3840x2160 the UI is correct but small at scale 1; the bottom panel has a fixed height; BCF status/priority values and IFC class names in clash issues are not translated.
- **Missing / not verified:** Opening cuts and boolean differences; revolved solids, advanced B-rep/NURBS, swept solids along curves, CSG primitives; Section capping; spaces and openings in the 3D view; BCF orthogonal cameras, lines, bitmaps; BCF API/server; Files from real authoring tools (Revit, ArchiCAD, Tekla); BCF exchange with other tools; physical Windows PC (only the CI runner).
- **Installer:** artifact `openbim-unsigned-preview` (see F).

### E14. OpenAudit (D09), `incubator/openaudit`, 0.1.0, Functional prototype

- **Implemented:** Read-only configuration review of this computer (Linux and Windows): updates, firewall, disk encryption, SSH server, RDP/NLA, SMB1, UAC, Defender, accounts and password policy, sudo rules, file permissions, world-writable and SUID files, kernel hardening sysctls, AppArmor/SELinux, Secure Boot, AutoRun, listening TCP ports; every value with its source and raw text, Unknown/Not checked with a reason instead of guesses; No elevation, no writes to system settings, no network scanning; /etc/shadow only stat'ed; commands without a shell, with timeouts and output limits; apt-get in simulation mode; Built-in baseline (75 rules, own text, no compliance claim) and user baselines: duplicate, edit, import/export JSON with validation, compare a stored run with another baseline; Documented risk formula (severity weight x exposure factor, listening-port aware) with the reason shown; score plus coverage; Software inventory (dpkg, rpm, Windows uninstall keys) with CSV export; Dependency advisories: lock files (Cargo, npm, PyPI pinned, poetry, Pipfile) matched offline against imported OSV/RustSec data (semver, PEP 440, CVSS v3 base score); never downloads; Reports HTML (no scripts, strict CSP), Markdown, JSON, CSV in EN/DE; run history with comparison (new, fixed, changed); fixture mode clearly labelled; CLI (run with --fail-on, findings, show, runs, compare, report, baseline, advisories, projects, deps, inventory, checks); EN/DE (de-CH), light/dark.
- **Architecture and dependencies:** Rust core + CLI + Tauri 2 (React/TS UI, OpenUI); checks and baselines as JSON data; offline OSV/RustSec advisory import. Depends on: OpenShield, OpenUI. Licence Apache-2.0 (proposed).
- **User interface:** Tauri 2 desktop app with OpenUI, EN/DE, light/dark; 14 screenshots in `incubator/openaudit/docs/screenshots/`.
- **Build and tests:** CI run [48652766691](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48652766691) on `4425d15`, success: Linux Rust 46, vitest 14, browser e2e 12, native GUI 4; Windows runner Rust 46, vitest 14, native GUI 4, NSIS and MSI install/start/uninstall smoke passed.
- **Known bugs:** net accounts and netsh output is parsed by English labels: on a German or other localised Windows these values are reported as unknown; sshd Match blocks are not evaluated (noted in the result).
- **Missing / not verified:** macOS checks; Evaluation of sshd Match blocks; Windows run on a real PC (only a synthetic fixture host and the CI runner); Localised Windows output parsing (net accounts and netsh rely on English labels); yarn/pnpm/go/composer lock files.
- **Installer:** artifact `openaudit-unsigned-preview` (see F).

### E15. OpenIndex (F08), `incubator/openindex`, 0.1.0, Functional prototype

- **Implemented:** Local document index of chosen folders: txt/md/csv/html, PDF text layer (own positional text pass), DOCX/XLSX/PPTX, ODT/ODS/ODP; citations to page/paragraph, sheet/row, slide or line; scanned, encrypted, legacy, unreadable and oversized files listed with the reason; Incremental indexing (size/mtime, then BLAKE3; rename detection), recovery after kill, pause/resume/cancel in the app; per-folder include/exclude patterns, size limit, hidden files; overlapping folders refused; Search: keyword (FTS5 BM25, phrases, exclusion), 'similar words' (lexical n-gram vectors, labelled not neural) and hybrid by rank fusion; filters by type, folder, date; snippets and preview of the cited page; Questions answered with a labelled extract (not generated) and numbered sources; optional generated answers off by default through a user-configured OpenAI-compatible endpoint: plain http only to loopback, https with platform certificate verification, no redirects, request-bound confirmation listing every passage for non-loopback endpoints, at most 8 passages / 8’000 characters sent; CLI and desktop app, EN/DE (de-CH), light/dark; no network use without an endpoint (strace test).
- **Architecture and dependencies:** Rust core + CLI + Tauri 2 (React/TS UI, OpenUI); SQLite FTS5 (BM25, EN/DE stemming), lexical character n-gram vectors (not neural); lopdf, zip + quick-xml extractors; optional OpenAI-compatible endpoint via ureq/rustls. Depends on: OpenSearch, OpenOCR, OpenUI. Licence Apache-2.0 (proposed).
- **User interface:** Tauri 2 desktop app with OpenUI, EN/DE, light/dark; 14 screenshots in `incubator/openindex/docs/screenshots/`.
- **Build and tests:** CI run [48652767045](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48652767045) on `4425d15`, success: Linux Rust 48, vitest 7, browser e2e 18, native GUI 7; Windows runner Rust 46, vitest 7, native GUI 7, NSIS and MSI install/start/uninstall smoke passed.
- **Known bugs:** XLSX dates appear as serial numbers; Folder overlap check is case-sensitive (matters on Windows); Unchanged files are not re-read after an extractor upgrade; Date filter inputs follow the web view's date format, not the app language.
- **Missing / not verified:** Neural embedding model (none testable offline); File watching; OCR (scanned PDFs are only listed); Index encryption (index holds document text; documented); Speaker notes; XLSX dates as dates.
- **Installer:** artifact `openindex-unsigned-preview` (see F).

### E16. OpenMesh3D (G05), `incubator/openmesh3d`, 0.1.0, Functional prototype

- **Implemented:** STL (ASCII/binary), OBJ (groups, material references kept), PLY (ASCII, binary LE/BE), 3MF core (relationships, unit, components, build transforms): import and export with size limits; more than 1000 truncated/corrupted variants tested; Indexed mesh with welding by tolerance; inspection: holes and boundary edges, non-manifold edges/vertices, flipped normals, degenerate faces, self-intersections (BVH, threaded triangle-triangle test), volume, area, thin-wall and small-feature heuristics; Repair with change report and undo/redo: fill holes, fix orientation, remove degenerate and duplicate faces, auto repair; QEM simplification, isotropic remeshing, Taubin smoothing; place on bed, centre, face to bed, numeric transforms, ICP alignment with RMS before/after; Booleans via boolmesh (claimed only for the tested cases: overlapping cubes, union of two spheres); Measurement (distance, angle, edge, wall thickness, cross-section with area and perimeter, overhang) and a heuristic printability check with settable thresholds; CLI (info, analyze, repair, convert, simplify, check, bench); EN/DE (de-CH), light/dark.
- **Architecture and dependencies:** Rust core + CLI + Tauri 2 (React/TS UI, OpenUI, three.js viewer with binary buffers from Rust); boolmesh 0.2.3 (MPL-2.0) for Booleans. Depends on: OpenUI. Licence GPL-3.0-or-later (proposed).
- **User interface:** Tauri 2 desktop app with OpenUI, EN/DE, light/dark; 13 screenshots in `incubator/openmesh3d/docs/screenshots/`.
- **Build and tests:** CI run [48676473558](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48676473558) on `629cb14`, success: Linux Rust 29, vitest 17, browser e2e 18, native GUI 5; Windows runner Rust 29, vitest 17, native GUI 5, NSIS and MSI install/start/uninstall smoke passed.
- **Known bugs:** The edge tool measures mesh edges, so on a cube it can pick a face diagonal; Thin-wall and small-feature checks are sampled heuristics; Overhang treats faces at the lowest Z as resting on the bed; No CLI integration test of its own (CLI paths covered through the browser e2e bridge); Fixed 2026-12-10: German toolbar was cut off at 1280x720 and 1920x1080 (found by the native size check); labels are now hidden step by step only when the toolbar overflows (wrapping as the last step), and a browser check at 1024x768 to 3840x2160 fails without the fix.
- **Missing / not verified:** Textures/UVs/normals (dropped on import), .mtl files, 3MF extensions (only reported); macOS; Rendering quality of overlays, x-ray and section clipping not checked visually in the native app; WebView rendering of 1M triangles not measured.
- **Installer:** artifact `openmesh3d-unsigned-preview` (see F).

### E17. OpenPhoto (B03), `incubator/openphoto`, 0.1.0, Functional prototype

- **Implemented:** Catalogue by reference (originals never written): folders, ratings, colour labels, flags, title, caption, keywords, collections, EXIF; search, filters, sorting; XMP sidecar only on request, replacing one needs confirmation; Non-destructive edit stack (JSON) with history, undo/redo, virtual copies, presets (save/apply/import/export), copy/paste of settings groups; lens correction from user-entered values (no lens profiles); CPU rendering in linear light, sRGB or Display P3 output with embedded ICC profile; histogram and clipping from the rendered preview; 'Auto' labelled as a heuristic, not AI; Export JPEG/PNG/TIFF (16-bit PNG/TIFF), resize, output sharpening, metadata options with 'remove location' on by default, name templates, batch with progress and cancel; conflicts checked first (skip, rename, overwrite); no catalogued original can be a target, compared as the same file; RAW decoding through rawler (only a synthetic DNG tested; no camera support claims); Library (grid/list, filmstrip, inspector), Develop (before/after/split, crop, white-balance picker, clipping overlay), EN/DE (de-CH), light/dark; Develop waits for the opened photo; an edit can no longer be stored on the previously selected photo when a photo is opened and edited quickly (found by the native CI test, regression check added).
- **Architecture and dependencies:** Rust core + CLI + Tauri 2 (React/TS UI, OpenUI); SQLite catalogue, CPU pipeline with rayon in linear light, kamadak-exif, image/png/tiff/jpeg encoders, rawler 0.8 (LGPL-2.1, optional cargo feature 'raw', on by default). Depends on: OpenUI, OpenHub. Licence GPL-3.0-or-later (proposed).
- **User interface:** Tauri 2 desktop app with OpenUI, EN/DE, light/dark; 15 screenshots in `incubator/openphoto/docs/screenshots/`.
- **Build and tests:** CI run [48652767165](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48652767165) on `4425d15`, success: Linux Rust 50, vitest 21, browser e2e 19, native GUI 5; Windows runner Rust 50, vitest 21, native GUI 5, NSIS and MSI install/start/uninstall smoke passed.
- **Known bugs:** Synthetic fixtures are small (about 90x60), so native screenshots show an upscaled preview; Intermittent test failures on 2026-12-10: the browser check for the opened photo routed a URL the bridge never uses, so it depended on timing (fixed: it now holds the real request); the browser keyboard rating/label/flag check timed out once in 4 runs and the native GUI test failed once in 9 runs on 'rating stored' (cause not found); Fixed 2026-12-10: a long catalogue path in the status bar widened the whole window grid, so Import, Export and Settings were pushed out of the window (seen on the Windows runner); the grid column is now limited and a browser check fakes a long path at 1024 px.
- **Missing / not verified:** GPU processing; Source ICC profiles other than sRGB; Local (masked) adjustments; highlights/shadows are global; EXIF in TIFF exports; keywords/ratings in exported files; reading XMP back; Real camera RAW files; macOS.
- **Installer:** artifact `openphoto-unsigned-preview` (see F).

### E18. OpenTranslate (F06), `incubator/opentranslate`, 0.1.0, Functional prototype

- **Implemented:** Text and document translation with a segment editor (approve, draft, tag and term checks), history, translation memory (exact and fuzzy matches, TMX import/export); Glossary per language pair (CSV/TBX import/export) and dictionaries (CSV import); batch translation into a folder (never overwrites); copy result, paste source; Formats: text, Markdown, HTML, SRT, VTT, PO, XLIFF 1.2/2.0, DOCX, each with a table of what is preserved; other formats refused; Built-in engine uses only memory, dictionaries and terms (not machine translation); untranslated segments are marked; Local engines: LibreTranslate only on loopback addresses (checked when saving and when translating, no redirects, no proxy); a local program run without a shell, with an argument list, stdin/stdout and a timeout; Online engines (DeepL, Google v2) off by default: every text request is confirmed, documents and batches are confirmed by a fingerprint of the content; keys in the OS keychain, a plain file only after explicit consent; keys and texts are not logged; 31 language codes; UI in English and German (de-CH formats), light/dark.
- **Architecture and dependencies:** Rust core + CLI + Tauri 2 (React/TS UI, OpenUI); SQLite (translation memory, glossary, history), ureq + rustls with platform certificate verification, keyring; no bundled machine-translation model. Depends on: OpenUI. Licence MPL-2.0 (proposed).
- **User interface:** Tauri 2 desktop app with OpenUI, EN/DE, light/dark; 12 screenshots in `incubator/opentranslate/docs/screenshots/`.
- **Build and tests:** CI run [48652766627](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48652766627) on `4425d15`, success: Linux Rust 46, vitest 11, browser e2e 19, native GUI 6; Windows runner Rust 43, vitest 11, native GUI 6, NSIS and MSI install/start/uninstall smoke passed.
- **Known bugs:** The online document confirmation counts characters that are later answered from the translation memory and not sent; Copy result includes untranslated segments in the source language; Fuzzy matching only considers the 5,000 most recently used memory entries per language pair.
- **Missing / not verified:** Bundled or tested local machine-translation model (CTranslate2/Bergamot not integrated); Splitting and joining segments; QA beyond tag and term checks; inflection-aware term matching; Tests against real LibreTranslate, DeepL or Google and the real OS keychain; Manual test on a physical Windows desktop.
- **Installer:** artifact `opentranslate-unsigned-preview` (see F).

## F. Verification and downloads

### Per-app CI (OpenSuite, latest run after the last change to each app)

| ID | App | Run | Commit | Result | Linux: Rust / vitest / browser e2e / native GUI | Windows runner: Rust / vitest / native GUI |
|---|---|---|---|---|---|---|
| A01 | OpenRecover | [48652766633](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48652766633) | `4425d15` | success | 60 / 19 / 27 / 7 | 59 / 19 / 7 |
| A02 | OpenDisk | [48652766744](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48652766744) | `4425d15` | success | 44 / 17 / 26 / 5 | 42 / 17 / 2 |
| A03 | OpenClean | [48652766755](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48652766755) | `4425d15` | success | 89 / 11 / 24 / 6 | 79 / 11 / 6 |
| A04 | OpenMonitor | [48664356642](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48664356642) | `096731c` | success | 46 / 16 / 29 / 4 | 44 / 16 / 4 |
| A05 | OpenBench | [48652766634](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48652766634) | `4425d15` | success | 48 / 13 / 20 / 5 | 47 / 13 / 5 |
| A06 | OpenDriver | [48652767023](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48652767023) | `4425d15` | success | 15 / 9 / 11 / 5 | 14 / 9 / 5 |
| A07 | OpenSearch | [48652766701](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48652766701) | `4425d15` | success | 38 / 10 / 25 / 3 | 35 / 10 / 3 |
| A08 | OpenBackup | [48652766678](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48652766678) | `4425d15` | success | 78 / 16 / 23 / 7 | 75 / 16 / 7 |
| B03 | OpenPhoto | [48652767165](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48652767165) | `4425d15` | success | 50 / 21 / 19 / 5 | 50 / 21 / 5 |
| C03 | OpenBIM | [48652767073](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48652767073) | `4425d15` | success | 36 / 15 / 20 / 6 | 36 / 15 / 6 |
| C04 | OpenSchema | [48652766763](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48652766763) | `4425d15` | success | 31 / 19 / 15 / 6 | 31 / 19 / 6 |
| C05 | OpenCalc | [48652767075](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48652767075) | `4425d15` | success | 65 / 16 / 27 / 6 | 65 / 16 / 6 |
| C06 | OpenCable | [48652767060](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48652767060) | `4425d15` | success | 38 / 14 / 16 / 6 | 38 / 14 / 6 |
| D01 | OpenDNS | [48652766771](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48652766771) | `4425d15` | success | 59 / 11 / 13 / 4 | 59 / 11 / 4 |
| D02 | OpenVault | [48652766669](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48652766669) | `4425d15` | success | 64 / 14 / 16 / 6 | 63 / 14 / 6 |
| D04 | OpenSync | [48652766797](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48652766797) | `4425d15` | success | 59 / 10 / 14 / 4 | 59 / 10 / 4 |
| D05 | OpenTransfer | [48652766648](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48652766648) | `4425d15` | success | 53 / 13 / 11 / 3 | 51 / 13 / 3 |
| D06 | OpenNet | [48652767122](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48652767122) | `4425d15` | success | 39 / 10 / 17 / 8 | 39 / 10 / 8 |
| D07 | OpenPrivacy | [48652766942](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48652766942) | `4425d15` | success | 44 / 12 / 18 / 6 | 44 / 12 / 6 |
| D09 | OpenAudit | [48652766691](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48652766691) | `4425d15` | success | 46 / 14 / 12 / 4 | 46 / 14 / 4 |
| E01 | OpenLauncher | [48652767273](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48652767273) | `4425d15` | success | 38 / 10 / 16 / 5 | 38 / 10 / 5 |
| E02 | OpenFPS | [48652766670](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48652766670) | `4425d15` | success | 64 / 15 / 19 / 6 | 62 / 15 / 6 |
| E07 | OpenAsset | [48652766690](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48652766690) | `4425d15` | success | 30 / 19 / 15 / 7 | 29 / 19 / 7 |
| F04 | OpenOCR | [48652766719](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48652766719) | `4425d15` | success | 48 / 12 / 17 / 6 | 48 / 12 / 6 |
| F05 | OpenLearn | [48652766699](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48652766699) | `4425d15` | success | 46 / 24 / 24 / 7 | 46 / 24 / 7 |
| F06 | OpenTranslate | [48652766627](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48652766627) | `4425d15` | success | 46 / 11 / 19 / 6 | 43 / 11 / 6 |
| F08 | OpenIndex | [48652767045](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48652767045) | `4425d15` | success | 48 / 7 / 18 / 7 | 46 / 7 / 7 |
| G01 | OpenOBD | [48652766601](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48652766601) | `4425d15` | success | 43 / 11 / 15 / 6 | 42 / 11 / 5 |
| G02 | OpenGarage | [48652767087](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48652767087) | `4425d15` | success | 56 / 27 / 25 / 10 | 56 / 27 / 10 |
| G03 | OpenPrint | [48652767069](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48652767069) | `4425d15` | success | 26 / 12 / 23 / 6 | 26 / 12 / 6 |
| G05 | OpenMesh3D | [48676473558](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48676473558) | `629cb14` | success | 29 / 17 / 18 / 5 | 29 / 17 / 5 |
| G07 | OpenParts | [48674649979](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48674649979) | `560a984` | success | 63 / 20 / 31 / 10 | 63 / 20 / 10 |
| H01 | OpenHub | [48658133959](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48658133959) | `bcb1d63` | success | 174 / 28 / 39 / 8 | 180 / 28 / 8 |

Totals over these 33 runs (each test counted once per platform): Linux Rust 1713, vitest 493, browser e2e 662, native GUI 195; Windows runner Rust 1684, vitest 493, native GUI 191. Failed: 0 in every job.

- Rust counts include mock-runtime tests (not GUI tests). The Windows column is the GitHub runner only. Each number is one execution of each test on that platform; repeated local runs are not counted.
- **Skipped:** one test is ignored by design in both jobs: `opentransfer-core` `large_file_throughput_on_loopback` (a 1 GiB benchmark run by hand with `--ignored`). No other ignored test.
- **Installer results:** every Windows job built the NSIS setup, the MSI and the executable, checked that the executable's ProductVersion and the installer names carry the version, then installed, started and uninstalled with NSIS and with MSI (`windows-installer-smoke.ps1`): passed for all 33 apps.
- **Native Windows GUI:** WebView2 + msedgedriver in a window of about 1012–1028 px on the 1024×768 runner display; passed for all 33 apps (counts above).
- **Failures during the session, all fixed before the final runs:** OpenPhoto Windows (ICC creation date made renders non-deterministic; Export button outside the window), OpenPrivacy Windows (CRLF in source checks), OpenParts Windows (flush on a read-only handle) and Linux (German layout overflow), OpenTranslate Linux (runner package mirror: `apt-get` could not locate packages; the failed job was re-run once and passed), OpenParts Linux (scan-check timing, fixed in `8550b0f`), OpenMesh3D Linux (toolbar cut off; the first fix `560a984` failed on the runner, the second `629cb14` passed), OpenTransfer Windows (runner drive D: vanished in the full regression; passed on re-run).

### Full regression

Full regression run [48666598281](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48666598281) on `a438ab6`: all 33 apps plus the registry check, Linux and Windows runner, with the extended checks. 67 jobs.

- **Attempt 1:** 64 jobs passed, 3 failed.
  - OpenParts Linux: the keyboard-wedge scan check timed out. The native size steps then failed only because `tauri-driver` was not installed after the failed browser step.
  - OpenTransfer Windows: the runner's drive D: disappeared during checkout (`os error 433`, `.git/config.lock`). This is a runner fault, not a test failure.
  - OpenMesh3D Linux: the native size check found a real defect: German toolbar controls outside the window at 1280×720 and 1920×1080.
- **Attempt 2:** the failed OpenTransfer job was re-run once, and GitHub re-ran all 67 jobs on the same commit. 65 passed. OpenTransfer passed on Linux and Windows. The same 2 failures came back on the old code: the OpenParts scan timeout, and OpenMesh3D "cut off: Einstellungen" / "Fläche aufs Bett, Analysieren, Einstellungen".
- **Fixes, verified per app with the same extended checks** (dispatch input `extended`, added to the OpenParts and OpenMesh3D workflows):

  | App | Fix commit | CI run | Result |
  |---|---|---|---|
  | OpenParts | `8550b0f` | [48674649979](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48674649979) on `560a984` | Success on Linux and Windows: browser e2e 31/0, native sizes, GDK scale 2, standard user |
  | OpenMesh3D, first version | `560a984` | [48674646686](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48674646686) | **Failed**: still "Einstellungen" at 1280×720 with the runner's fonts |
  | OpenMesh3D, second version | `629cb14` | [48676473558](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48676473558) | Success: browser e2e 18/0, native sizes, GDK scale 2, Windows standard user |

  The full regression itself was not repeated on the final commit.
- **Extended checks over the latest attempt, counted per app:**
  - Linux native window sizes (1280×720, 1920×1080, 2560×1440, 3440×1440, 3840×2160): 31 of 33 apps passed in the full regression. The other 2 passed in their per-app runs after the fixes.
  - GDK scale 2 (Linux): same counts.
  - Windows standard user (a new account in the Users group only; setup, start for 20 s with a WebView2 child process, uninstall): 33 of 33 passed.
- **Windows scale emulation tested nothing.** The step exits successfully but reports "not tested" for scales 1.25, 1.5 and 2. The runner's display is 1024×768, and `setres` cannot set 3840×2160 ("not supported by your video device"). This was read in the OpenHub log; every job uses the same runner image. Windows HiDPI therefore remains unverified.

### Hardware verification
None. No physical drive, GPU, printer, vehicle adapter, scanner, network device or physical Windows PC was used. Every hardware-facing feature was tested with fixtures, simulators or loopback fakes written in this project, which is not independent verification.

### Windows manual test
`ecosystem/WINDOWS-MANUAL-TEST.md` is extended for the new apps and the OpenHub changes. **Not executed** — it needs a person with a Windows PC. Separate records: CI compilation (done, runner), native CI GUI (done, runner), installer smoke (done, runner), standard-user CI (see full regression), physical desktop (not done), real hardware (not done), Windows DPI (not done).

### Dependency audit
Run [48658134074](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48658134074) on `bcb1d63`, success for all 33 apps: `npm audit` found 0 vulnerabilities in every app; `cargo audit` found no vulnerabilities, only "unmaintained" warnings, all for transitive crates with no fixed release: RUSTSEC-2026-0543 (chrono, through Tauri) in all 33 apps; RUSTSEC-2026-0370/0371/0372 (zvariant, zvariant_derive, zbus_names) in 6 apps (OpenBackup, OpenClean, OpenIndex, OpenPrint, OpenSearch, OpenTranslate); RUSTSEC-2026-0192 (ttf-parser) in OpenLearn (through lopdf) and OpenOCR (through owned_ttf_parser). Licences of shipped dependencies are listed per app by `ecosystem/tools/licences.py` (e.g. OpenHub: cargo 521 packages, 516 permissive, 5 weak copyleft; npm 85, 73 permissive, 12 weak copyleft); no strong copyleft.

### Downloads: unsigned development builds

Workflow "Preview builds", run [48678093047](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48678093047) on the commit that set `ecosystem/releases/preview.txt`. Each app package is collected from the app's own successful CI run (column "Run" in the CI table above), so the source commit is that run's commit (in the folder name).

- **Combined package:** artifact `unsigned-preview-builds` — https://github.com/4inzOoalGown/OpenSuite/actions/runs/48678093047/artifacts/16471380317 (zip, 400 MiB, kept until 2027-03-11; needs a signed-in GitHub account). Contains every app folder and `SHA256SUMS-all.txt`.
- **Individual packages:** one artifact per app, `<app>-unsigned-preview`:

| App package | Download | Size |
|---|---|---|
| `openasset-unsigned-preview` | https://github.com/4inzOoalGown/OpenSuite/actions/runs/48678093047/artifacts/16470119265 | 14 MiB |
| `openaudit-unsigned-preview` | https://github.com/4inzOoalGown/OpenSuite/actions/runs/48678093047/artifacts/16470104114 | 10 MiB |
| `openbackup-unsigned-preview` | https://github.com/4inzOoalGown/OpenSuite/actions/runs/48678093047/artifacts/16470826069 | 11 MiB |
| `openbench-unsigned-preview` | https://github.com/4inzOoalGown/OpenSuite/actions/runs/48678093047/artifacts/16469484936 | 8 MiB |
| `openbim-unsigned-preview` | https://github.com/4inzOoalGown/OpenSuite/actions/runs/48678093047/artifacts/16470386681 | 10 MiB |
| `opencable-unsigned-preview` | https://github.com/4inzOoalGown/OpenSuite/actions/runs/48678093047/artifacts/16470563367 | 9 MiB |
| `opencalc-unsigned-preview` | https://github.com/4inzOoalGown/OpenSuite/actions/runs/48678093047/artifacts/16470891409 | 12 MiB |
| `openclean-unsigned-preview` | https://github.com/4inzOoalGown/OpenSuite/actions/runs/48678093047/artifacts/16471240420 | 8 MiB |
| `opendisk-unsigned-preview` | https://github.com/4inzOoalGown/OpenSuite/actions/runs/48678093047/artifacts/16470368751 | 8 MiB |
| `opendns-unsigned-preview` | https://github.com/4inzOoalGown/OpenSuite/actions/runs/48678093047/artifacts/16471385258 | 15 MiB |
| `opendriver-unsigned-preview` | https://github.com/4inzOoalGown/OpenSuite/actions/runs/48678093047/artifacts/16469364093 | 8 MiB |
| `openfps-unsigned-preview` | https://github.com/4inzOoalGown/OpenSuite/actions/runs/48678093047/artifacts/16471350310 | 11 MiB |
| `opengarage-unsigned-preview` | https://github.com/4inzOoalGown/OpenSuite/actions/runs/48678093047/artifacts/16470986349 | 12 MiB |
| `openhub-unsigned-preview` | https://github.com/4inzOoalGown/OpenSuite/actions/runs/48678093047/artifacts/16469762391 | 17 MiB |
| `openindex-unsigned-preview` | https://github.com/4inzOoalGown/OpenSuite/actions/runs/48678093047/artifacts/16471051240 | 17 MiB |
| `openlauncher-unsigned-preview` | https://github.com/4inzOoalGown/OpenSuite/actions/runs/48678093047/artifacts/16471130661 | 8 MiB |
| `openlearn-unsigned-preview` | https://github.com/4inzOoalGown/OpenSuite/actions/runs/48678093047/artifacts/16470184071 | 16 MiB |
| `openmesh3d-unsigned-preview` | https://github.com/4inzOoalGown/OpenSuite/actions/runs/48678093047/artifacts/16469618773 | 10 MiB |
| `openmonitor-unsigned-preview` | https://github.com/4inzOoalGown/OpenSuite/actions/runs/48678093047/artifacts/16470866502 | 8 MiB |
| `opennet-unsigned-preview` | https://github.com/4inzOoalGown/OpenSuite/actions/runs/48678093047/artifacts/16469944554 | 11 MiB |
| `openobd-unsigned-preview` | https://github.com/4inzOoalGown/OpenSuite/actions/runs/48678093047/artifacts/16470318935 | 11 MiB |
| `openocr-unsigned-preview` | https://github.com/4inzOoalGown/OpenSuite/actions/runs/48678093047/artifacts/16470866506 | 13 MiB |
| `openparts-unsigned-preview` | https://github.com/4inzOoalGown/OpenSuite/actions/runs/48678093047/artifacts/16471410206 | 11 MiB |
| `openphoto-unsigned-preview` | https://github.com/4inzOoalGown/OpenSuite/actions/runs/48678093047/artifacts/16469984345 | 18 MiB |
| `openprint-unsigned-preview` | https://github.com/4inzOoalGown/OpenSuite/actions/runs/48678093047/artifacts/16470403880 | 15 MiB |
| `openprivacy-unsigned-preview` | https://github.com/4inzOoalGown/OpenSuite/actions/runs/48678093047/artifacts/16471315393 | 8 MiB |
| `openrecover-unsigned-preview` | https://github.com/4inzOoalGown/OpenSuite/actions/runs/48678093047/artifacts/16470836525 | 8 MiB |
| `openschema-unsigned-preview` | https://github.com/4inzOoalGown/OpenSuite/actions/runs/48678093047/artifacts/16471100941 | 8 MiB |
| `opensearch-unsigned-preview` | https://github.com/4inzOoalGown/OpenSuite/actions/runs/48678093047/artifacts/16469154296 | 12 MiB |
| `opensync-unsigned-preview` | https://github.com/4inzOoalGown/OpenSuite/actions/runs/48678093047/artifacts/16470596773 | 13 MiB |
| `opentransfer-unsigned-preview` | https://github.com/4inzOoalGown/OpenSuite/actions/runs/48678093047/artifacts/16471285490 | 15 MiB |
| `opentranslate-unsigned-preview` | https://github.com/4inzOoalGown/OpenSuite/actions/runs/48678093047/artifacts/16471032214 | 14 MiB |
| `openvault-unsigned-preview` | https://github.com/4inzOoalGown/OpenSuite/actions/runs/48678093047/artifacts/16471225502 | 11 MiB |

Each folder holds the NSIS setup (per-user, no administrator rights), the MSI (per-machine), a portable exe (needs the WebView2 runtime), `SHA256SUMS.txt`, `notes.md` (source commit, CI run, known limitations from the README) and the Windows screenshots from CI. **All are unsigned development builds**: SmartScreen will warn; compare the SHA-256 first. Folder names: `<app>-v<version>-preview.<commit>`. GitHub Releases were not created (see A).

SHA-256 of all 99 files, copied from the log of the `combined` job:

| File | SHA-256 |
|---|---|
| `openasset-v0.1.0-preview.4425d15/OpenAsset_0.1.0_x64-setup.exe` | `8965cad59f04b01f9c6b531c8700cbc3979161acf8eac81981864d9d53a6f6d8` |
| `openasset-v0.1.0-preview.4425d15/OpenAsset_0.1.0_x64_en-US.msi` | `c0ce53819be9cd07cf76c1351c9422c493da284528422d1b875dfc26e86944f7` |
| `openasset-v0.1.0-preview.4425d15/OpenAsset_0.1.0_x64_portable.exe` | `5a7bd1fa9e5abf951e21986f7c19cb9cf5c68b4bc4177555b9820fd1a97c60c6` |
| `openaudit-v0.1.0-preview.4425d15/OpenAudit_0.1.0_x64-setup.exe` | `2212709acb446be7784318e9b68cd091c06e9269bb051666d07d7f223580f40f` |
| `openaudit-v0.1.0-preview.4425d15/OpenAudit_0.1.0_x64_en-US.msi` | `d8311647a430ad6d90be56f22db3c545c76e20a1817f9b9d4eae01a38ae1bcba` |
| `openaudit-v0.1.0-preview.4425d15/OpenAudit_0.1.0_x64_portable.exe` | `2e431a241ea055d055b7ca8fd92bcd7a7a01d45f69a0ec92bb8c777ad5533a21` |
| `openbackup-v0.1.0-preview.4425d15/OpenBackup_0.1.0_x64-setup.exe` | `33ab200d800853c9e9d5f227a2bff0a7e4a2857f1ec02293bc4115be72636921` |
| `openbackup-v0.1.0-preview.4425d15/OpenBackup_0.1.0_x64_en-US.msi` | `4e9ffbb25783bc3144c72ea6a2a5372acff9b78450caf6f7a037c91deb24ff67` |
| `openbackup-v0.1.0-preview.4425d15/OpenBackup_0.1.0_x64_portable.exe` | `a8b756acf48da0bd220c1288ce3acc7c64e7e61b2c2e6d470ed19b4abd3ba357` |
| `openbench-v0.1.0-preview.4425d15/OpenBench_0.1.0_x64-setup.exe` | `222a2a4353cefec4f9b72ae56d205cf04bd52ba91e572161354325dfe1ae271f` |
| `openbench-v0.1.0-preview.4425d15/OpenBench_0.1.0_x64_en-US.msi` | `51a677d3d55a98f430dd2cc66b0af0bb7f99a586eca13441904a5ecf08eda8fa` |
| `openbench-v0.1.0-preview.4425d15/OpenBench_0.1.0_x64_portable.exe` | `8558937025468631bdcb465b747f6af821a011c6fb9953a360579cb71d0ece8c` |
| `openbim-v0.1.0-preview.4425d15/OpenBIM_0.1.0_x64-setup.exe` | `a5c716e61dfda82e430c2c07e6c75b913e775212602b3c5f99aacf459da0a8a8` |
| `openbim-v0.1.0-preview.4425d15/OpenBIM_0.1.0_x64_en-US.msi` | `f56bfd51a08bb224b450c5ef4f0e5e0b03dd50a174a9e8cf7fc3f2ca153e6c40` |
| `openbim-v0.1.0-preview.4425d15/OpenBIM_0.1.0_x64_portable.exe` | `2b94b1c4ee9f30415cb92dccd56ac334fbb18172d6d92007a38004ea2e09529c` |
| `opencable-v0.1.0-preview.4425d15/OpenCable_0.1.0_x64-setup.exe` | `a138aba7fe79ac17cb41605127e511ded174faefda63485b14691d05b832c3e6` |
| `opencable-v0.1.0-preview.4425d15/OpenCable_0.1.0_x64_en-US.msi` | `a7090e8df9ddf74334a94b25178e410b525ee25445218913ef3d44a9b08ca225` |
| `opencable-v0.1.0-preview.4425d15/OpenCable_0.1.0_x64_portable.exe` | `b9ff2a8a74e41504905973b67a3dee6adf590d449b3a781f66e69ef029a9be8f` |
| `opencalc-v0.1.0-preview.4425d15/OpenCalc_0.1.0_x64-setup.exe` | `b98c115a19c4aed83165c4d20adc1fcd25b055a020efdd477de66cbb18d517d8` |
| `opencalc-v0.1.0-preview.4425d15/OpenCalc_0.1.0_x64_en-US.msi` | `7fb158e1e9696ed0905faf52a1f855704022068e5c39f5c99a1a120a7a66c03e` |
| `opencalc-v0.1.0-preview.4425d15/OpenCalc_0.1.0_x64_portable.exe` | `e271fe2a9a2a23bddf20acfdc6567e0987413502230e805335c1c21fb8b91289` |
| `openclean-v0.1.0-preview.4425d15/OpenClean_0.1.0_x64-setup.exe` | `427f9ca31ee05fd88c202acc599d41530f056618555b92e16f1f6757577b29e6` |
| `openclean-v0.1.0-preview.4425d15/OpenClean_0.1.0_x64_en-US.msi` | `ecf86d1b14d7fd47cce8ff862e71e50eb36767957da69c75247607c416aca2ad` |
| `openclean-v0.1.0-preview.4425d15/OpenClean_0.1.0_x64_portable.exe` | `debfb0c2d304e459d8491e2ca1ea450eefc07c1f7530d346fa364ad39547c9ad` |
| `opendisk-v0.1.0-preview.4425d15/OpenDisk_0.1.0_x64-setup.exe` | `1d9e4cc5c6508ead75e30b367f9fb29ca4e7d2180ee818478ed97e024b67c94d` |
| `opendisk-v0.1.0-preview.4425d15/OpenDisk_0.1.0_x64_en-US.msi` | `94c9d1a9e9d93ddde11015fe1c0e6a967cf988813f16b67381fb017d9cd3286b` |
| `opendisk-v0.1.0-preview.4425d15/OpenDisk_0.1.0_x64_portable.exe` | `dd74b4708093b5b69cb3f10a462453666195090cc7e1010a12e773fb4c0abe88` |
| `opendns-v0.1.0-preview.4425d15/OpenDNS_0.1.0_x64-setup.exe` | `240d4155b74e9a48bb01a602e61637105a28ab2773ac14640c72d0afc4065062` |
| `opendns-v0.1.0-preview.4425d15/OpenDNS_0.1.0_x64_en-US.msi` | `669d3bd61bf3d9cd44e909770b4e20135369bcfcca61ea2405748fbfb009b782` |
| `opendns-v0.1.0-preview.4425d15/OpenDNS_0.1.0_x64_portable.exe` | `571b68b06f91912f888081c15c0bb2506ba483ef3b1fa20fa79a111882ddee3a` |
| `opendriver-v0.1.0-preview.4425d15/OpenDriver_0.1.0_x64-setup.exe` | `59276afe09cf27b9eec7d9032a5605da7533fc88cef5342d0e6ab0428ad73cbf` |
| `opendriver-v0.1.0-preview.4425d15/OpenDriver_0.1.0_x64_en-US.msi` | `9da29ee124db6bd9e4465b6847439944dbee5b107b93ad04035e5d752bd34c61` |
| `opendriver-v0.1.0-preview.4425d15/OpenDriver_0.1.0_x64_portable.exe` | `7f0d2c234114db715ba5e85e714731073fd2e3455edd3f39b8a1c5a89b69e065` |
| `openfps-v0.1.0-preview.4425d15/OpenFPS_0.1.0_x64-setup.exe` | `acba0ed40bb78e5eae3598c98b47a11714d9c1b02e818db8b55c8cc62417a64e` |
| `openfps-v0.1.0-preview.4425d15/OpenFPS_0.1.0_x64_en-US.msi` | `3106c8a2f7c9ca4755ff22d25ea819b3bda351302a90e0fb44f4c032d1e11647` |
| `openfps-v0.1.0-preview.4425d15/OpenFPS_0.1.0_x64_portable.exe` | `c428c722b181e831b002847a0f0992fb7361a1318d8bda5a01c853c37bebe63d` |
| `opengarage-v0.1.0-preview.4425d15/OpenGarage_0.1.0_x64-setup.exe` | `efb60ef1ad799e1ba28b4f5963fc8bbd72ba87f9d18a18a1ec9b3ad2706d6258` |
| `opengarage-v0.1.0-preview.4425d15/OpenGarage_0.1.0_x64_en-US.msi` | `01cf8dcb987e7c1680d054aa2c973ac9aeb30fa8c84c910f0509ba90c4f72a9b` |
| `opengarage-v0.1.0-preview.4425d15/OpenGarage_0.1.0_x64_portable.exe` | `f61cf890d6cf1795c999845d3092520c369c474a5a846c77d2fdce13bfcbaac4` |
| `openhub-v0.3.0-preview.bcb1d63/OpenHub_0.3.0_x64-setup.exe` | `59bacd7df866ce8c2686043b321ca3544b47b868524d883dc98b0a1ee5e19ac3` |
| `openhub-v0.3.0-preview.bcb1d63/OpenHub_0.3.0_x64_en-US.msi` | `155942394f8ad5ffa21bda203cddccfd34a8e99cccdfa33c9aca507ec301098b` |
| `openhub-v0.3.0-preview.bcb1d63/OpenHub_0.3.0_x64_portable.exe` | `7ad5f8c084b7a59ae1b5867e1cec6902df3f69ebcda530ebac0d102b98abf99a` |
| `openindex-v0.1.0-preview.4425d15/OpenIndex_0.1.0_x64-setup.exe` | `63bdf92eeb394279289e868bbbaf963ad722362cfe8155ba137f95b5c34f898a` |
| `openindex-v0.1.0-preview.4425d15/OpenIndex_0.1.0_x64_en-US.msi` | `57d2f8f9fc0187e55880c16ba7b98430711cb579a1093404c1c97a9364f646de` |
| `openindex-v0.1.0-preview.4425d15/OpenIndex_0.1.0_x64_portable.exe` | `778f255088a7bbf9e90f70ddfe132275c34320f9781c1acdc56d3763841a70da` |
| `openlauncher-v0.1.0-preview.4425d15/OpenLauncher_0.1.0_x64-setup.exe` | `f5d26856f8c7f62596a699492107c10f9c4963e4f5c39e107ba2ef8d3e88b6dd` |
| `openlauncher-v0.1.0-preview.4425d15/OpenLauncher_0.1.0_x64_en-US.msi` | `55384b3ee78758c56678f8da91fa9ab72b6066d8945220986a6cc620f0bc99b7` |
| `openlauncher-v0.1.0-preview.4425d15/OpenLauncher_0.1.0_x64_portable.exe` | `19efe553a12a366657bb6a33ee43b7bc393b5005eda2c9a70ecfa93858ce3b61` |
| `openlearn-v0.1.0-preview.4425d15/OpenLearn_0.1.0_x64-setup.exe` | `b23d420d3291f7e01a75cf3b6c11a94cd0003916859e138dca3f56657fb87e77` |
| `openlearn-v0.1.0-preview.4425d15/OpenLearn_0.1.0_x64_en-US.msi` | `6c1923664103a204971fdc3172cb37d36dae6d19ce0bb6b90c21c4b16c11c241` |
| `openlearn-v0.1.0-preview.4425d15/OpenLearn_0.1.0_x64_portable.exe` | `9507b50d0c90bafa210c8da8523b96c10d8f55e5b18b10065182cf210196bb09` |
| `openmesh3d-v0.1.0-preview.629cb14/OpenMesh3D_0.1.0_x64-setup.exe` | `a003af29e1625e54b0c9dffe18ad3fc985679266e47e54dfe1944becd9f68c0d` |
| `openmesh3d-v0.1.0-preview.629cb14/OpenMesh3D_0.1.0_x64_en-US.msi` | `3a55a9320e25eedf5df36668e0b2cbf0cb65de28cb9e5aaf0a33fc07a56f76fd` |
| `openmesh3d-v0.1.0-preview.629cb14/OpenMesh3D_0.1.0_x64_portable.exe` | `d51319232e32cdc7dc5a0b879e18f346af43f884d909d7f7fd39901544786e3b` |
| `openmonitor-v0.1.0-preview.096731c/OpenMonitor_0.1.0_x64-setup.exe` | `1eeeb5bbee9bf06cb80a406b3e654c35ebaa1a8b4296d3bca0734e872114cef6` |
| `openmonitor-v0.1.0-preview.096731c/OpenMonitor_0.1.0_x64_en-US.msi` | `d25eb5977afcbe8471b3523376e1e8dd903a2ad73edc4df1a49b7ccc04c5024e` |
| `openmonitor-v0.1.0-preview.096731c/OpenMonitor_0.1.0_x64_portable.exe` | `607ec2de58ba9d32ee31830b5e000f8daf8993cac5f635f5f0ad22aaa436554b` |
| `opennet-v0.1.0-preview.4425d15/OpenNet_0.1.0_x64-setup.exe` | `85c5f8226c994466ccfe27e2d63e845e5dee2c221189b1dcc70a76620243a1c2` |
| `opennet-v0.1.0-preview.4425d15/OpenNet_0.1.0_x64_en-US.msi` | `22e575f5193bd6c89c7ba34d4db1e6be87810faf558759ff6a8ea3f9a1391e86` |
| `opennet-v0.1.0-preview.4425d15/OpenNet_0.1.0_x64_portable.exe` | `3c369d4affbf649343f4338fa0adc0690d0bfa332bafb2d343ca436a6430f9b6` |
| `openobd-v0.1.0-preview.4425d15/OpenOBD_0.1.0_x64-setup.exe` | `6b00769f9110f0373f4b5ca5b0e2bf72470c7cb5a23644b9e3c738ffebe40642` |
| `openobd-v0.1.0-preview.4425d15/OpenOBD_0.1.0_x64_en-US.msi` | `579b48ab425689ab07a531d19dcb0b54b7ce496d19fd6a464d381783a16b550c` |
| `openobd-v0.1.0-preview.4425d15/OpenOBD_0.1.0_x64_portable.exe` | `72d085638571387270cbfa3bdfcb992e383bc0ca0dc3cb928c3105e766745125` |
| `openocr-v0.1.0-preview.4425d15/OpenOCR_0.1.0_x64-setup.exe` | `855dd9a428b94ef61f3b16c231037488d0644973fda037047700b6966bc5a54c` |
| `openocr-v0.1.0-preview.4425d15/OpenOCR_0.1.0_x64_en-US.msi` | `38efa1b2f95a562b00c00afd2e528bad04dd0eb3c9d37537d7be6c8246ce168a` |
| `openocr-v0.1.0-preview.4425d15/OpenOCR_0.1.0_x64_portable.exe` | `337be200e56ee25d812bfddf281f2ceb0aed863f9fa96ab9ac62e81bc3952839` |
| `openparts-v0.1.0-preview.560a984/OpenParts_0.1.0_x64-setup.exe` | `6cfac1be255985cd543039cc84734e29d59cb00e9194eb4a46c73143f92a965f` |
| `openparts-v0.1.0-preview.560a984/OpenParts_0.1.0_x64_en-US.msi` | `80c384eed57e0d67ba47216fce13b1e27f4dee66e3663017495af82b4280ee19` |
| `openparts-v0.1.0-preview.560a984/OpenParts_0.1.0_x64_portable.exe` | `6475aed728c7558caab3d589127a63750789b7f078b01243a9694f05d875315f` |
| `openphoto-v0.1.0-preview.4425d15/OpenPhoto_0.1.0_x64-setup.exe` | `25c31060c80b988bc1fb138b0fbdb6f2a547176729801766c60367691d4efa4b` |
| `openphoto-v0.1.0-preview.4425d15/OpenPhoto_0.1.0_x64_en-US.msi` | `58654da8f198157c4917c78013a26ba3e102ec672777b56b5b1c8528ce653e2b` |
| `openphoto-v0.1.0-preview.4425d15/OpenPhoto_0.1.0_x64_portable.exe` | `75b0b36dabd144348382aa7437c9e3b4e2e1cdc3450c9784fbfb7a175da425f9` |
| `openprint-v0.1.0-preview.4425d15/OpenPrint_0.1.0_x64-setup.exe` | `8c11ef0b40c2dd844e31019ae0f8183cb8b41d1a0fafbd94ac1840eb861a41cc` |
| `openprint-v0.1.0-preview.4425d15/OpenPrint_0.1.0_x64_en-US.msi` | `f0bcb3c052995cadb63056aa0689e7dcd3cc4f086eebda62ef3b91b307a5e697` |
| `openprint-v0.1.0-preview.4425d15/OpenPrint_0.1.0_x64_portable.exe` | `a9e5f1489573db67424fb9bc87dbc2fdff76323bf5ab341e6b7e484aeb18db5e` |
| `openprivacy-v0.1.0-preview.4425d15/OpenPrivacy_0.1.0_x64-setup.exe` | `18a2b43c4defb579760e1798eebf96ba43b04aadc787045cd7a0997a324159c5` |
| `openprivacy-v0.1.0-preview.4425d15/OpenPrivacy_0.1.0_x64_en-US.msi` | `13a56451328c4ed109fb19ced9a5e3fc58a6ebdd15ce5d48999a157798de7e3e` |
| `openprivacy-v0.1.0-preview.4425d15/OpenPrivacy_0.1.0_x64_portable.exe` | `9e3f50111a1d01474be790e48e06edfa4f7e3952c622e92536595f997dcb64bf` |
| `openrecover-v0.1.0-preview.4425d15/OpenRecover_0.1.0_x64-setup.exe` | `0b43e70cd8de06e40de50a6ce4fb2806017d6b0704b43029a8a4227fa5497650` |
| `openrecover-v0.1.0-preview.4425d15/OpenRecover_0.1.0_x64_en-US.msi` | `376b58cd451c4081abf214d6464355dbd87be55eabb551278b3a7ffa81b93804` |
| `openrecover-v0.1.0-preview.4425d15/OpenRecover_0.1.0_x64_portable.exe` | `c5f63a0d5354c09e652eab8509af5d350800a74ffaa910166af4d98e5636d102` |
| `openschema-v0.1.0-preview.4425d15/OpenSchema_0.1.0_x64-setup.exe` | `9050b60a5d5a1e96b253363e31140a95e9376cd810c4bd1618669d65df18f5de` |
| `openschema-v0.1.0-preview.4425d15/OpenSchema_0.1.0_x64_en-US.msi` | `829c411397e0986191ea361eb6bfe694c8afccdc4ad1c2d5078ea3c21d88a5d4` |
| `openschema-v0.1.0-preview.4425d15/OpenSchema_0.1.0_x64_portable.exe` | `0c6cdc26157d454d3d7688ab8dca4107cf065b6a3ef184bd431ee91814a9b17e` |
| `opensearch-v0.1.0-preview.4425d15/OpenSearch_0.1.0_x64-setup.exe` | `e663dd17ee0b2b4534542dcf9c55703a39f45bd1fd2a1a8bee3be4a3617dafba` |
| `opensearch-v0.1.0-preview.4425d15/OpenSearch_0.1.0_x64_en-US.msi` | `c0b1ca413af00ecdd1c2958650b6229298e2334c4ac92336d9ae70361c9678a5` |
| `opensearch-v0.1.0-preview.4425d15/OpenSearch_0.1.0_x64_portable.exe` | `c5b24a86b2c52a8befb6bcb2e74c5249e13c8b4a35f542530e35e2bf445a3cdb` |
| `opensync-v0.1.0-preview.4425d15/OpenSync_0.1.0_x64-setup.exe` | `e5bf58f60f60f2a945b3db61770da596a84d20999bb4604a544c5f566e34f374` |
| `opensync-v0.1.0-preview.4425d15/OpenSync_0.1.0_x64_en-US.msi` | `ead5081b85862e1264ef1ed21b548a3d25b2c737f94a51423a50f00907ff5d08` |
| `opensync-v0.1.0-preview.4425d15/OpenSync_0.1.0_x64_portable.exe` | `d7daacd98662e912b0d1d3cada3e329ab8bc50cde165d56c209c0a002fba29bf` |
| `opentransfer-v0.1.0-preview.4425d15/OpenTransfer_0.1.0_x64-setup.exe` | `0264a4f95858b5e5af3bb5551801446afa5124b0dac6c007652a8298ec5a5263` |
| `opentransfer-v0.1.0-preview.4425d15/OpenTransfer_0.1.0_x64_en-US.msi` | `0b4f24d9fe87a5700e2250d309fbaf7ef06e1974cc13b15f27d7f98541773942` |
| `opentransfer-v0.1.0-preview.4425d15/OpenTransfer_0.1.0_x64_portable.exe` | `56867011b9c0398ef123819e4e7382a16258fdbe906ebad9135833724b19bc82` |
| `opentranslate-v0.1.0-preview.4425d15/OpenTranslate_0.1.0_x64-setup.exe` | `20b737b82eb2cde88a6f5927467c6f6c8aa6ee452b7cb3aaaa1df544d4f6a5d2` |
| `opentranslate-v0.1.0-preview.4425d15/OpenTranslate_0.1.0_x64_en-US.msi` | `e079ee453125cb247a178c2f7be9e9b8ffc45af2c9ec4be895047c897aca2bdf` |
| `opentranslate-v0.1.0-preview.4425d15/OpenTranslate_0.1.0_x64_portable.exe` | `ba5ce1241774b67eac8f1e60563b05038a5ea58dcaa2ff603f234b43e4d3168a` |
| `openvault-v0.1.0-preview.4425d15/OpenVault_0.1.0_x64-setup.exe` | `900f3996180279aae8f4520f286bd389daa3759d39829502f5d4da859f80a18a` |
| `openvault-v0.1.0-preview.4425d15/OpenVault_0.1.0_x64_en-US.msi` | `77e82edbc8b0c1d3fde98ebccb15c3885ea41136eb615b0e24b7d24741c49b33` |
| `openvault-v0.1.0-preview.4425d15/OpenVault_0.1.0_x64_portable.exe` | `a9e5850477c0cdf3e6596597c5f1fac1f413d87e0f9a50b87ac1a354271347c5` |

## G. Safety and security

| # | Area | Finding / design | State |
|---|---|---|---|
| 1 | OpenBackup format | AI-agent review `docs/REVIEW-S5.md`: config downgrade, unbounded KDF/chunker parameters, unbounded allocations, lock deletion, temp files | 7 findings fixed with tests; format limits #9–#12 open; **not an independent audit**; must not be the only backup |
| 2 | OpenClean | 4 confirmed defects (lock, swap before unlink, changed quarantine copy, root spelling) | Fixed with regression tests; residual TOCTOU windows documented; **not for real personal files** |
| 3 | OpenHub trust | TUF metadata (tough 0.24.1): root rotation, threshold, expiry, rollback, freeze, consistent snapshots; per-app publisher keys; downloads never executed; dev tools gated and loopback-only | 89 TUF tests; no production catalogue, keys or signing; one trust anchor per data folder |
| 4 | OpenRecover | Read-only sources; no raw writes; imaging only from image files with identity check and read-back verification | Physical-device acquisition disabled |
| 5 | OpenParts | Attachments could launch executables through the system opener | **Fixed** (allowlist) in review |
| 6 | Network apps | OpenNet: confirmed scope, refused broadcast/reserved ranges, core-enforced rate limits, read-only SNMP. OpenDNS: 127.0.0.1:5335 default, wide client ranges refused, public bind needs confirmation, certificate checks cannot be disabled. OpenTransfer/OpenSync: paired keys only (mutual TLS), receiving off by default, approval per transfer. OpenTranslate: local engines loopback-only, online engines off by default with confirmation per request. OpenAudit: read-only, no elevation, no network scanning | Tested on loopback with own fakes only; no real network, no penetration test |
| 7 | OpenVault | Argon2id + XChaCha20-Poly1305 from RustCrypto crates, header as associated data, atomic save with read-back | AI review only; **no independent audit** |
| 8 | OpenPrivacy | Only 3 per-user settings; journal before write; policy-managed settings refused | Real writes only on a disposable fixture key on the runner |
| 9 | Dependencies | cargo/npm audit | No vulnerabilities; unmaintained transitive crates (F) |
| 10 | Unsigned builds | SmartScreen will warn | SHA-256 published; no signing keys requested, created or used |

**Unverified assumptions:** that the runner's Windows Server behaves like Windows 10/11 for these apps; that WebDriver input matches human keyboard input (OpenParts, OpenLearn workarounds documented); that the simulators (OpenOBD, OpenPrint, OpenFPS, OpenNet) match real devices; that synthetic fixtures (IFC, PDFs, scans, images) represent real files.

**Independent review status:** none. All reviews were by AI agents or the lead AI session. No credentials or private keys are in this report or the repository.

## H. Performance comparison

Environment for all numbers: shared cloud VM, 4 vCPU Intel Xeon 2.10–2.30 GHz, about 16 GB RAM, Linux 6.18, other build jobs often running. **No physical hardware.** Synthetic fixtures unless stated.

**Comparable before/after (same VM, same method):**

| Measurement | Session 4 | Session 5 | Notes |
|---|---|---|---|
| OpenMonitor, Processes view, web anon memory at 10 min | 119.0 MB (session-5 "before" build) | 79.2 MB | debug builds, same frontend bundle, runs one after the other |
| OpenMonitor, Processes view, total RSS at 10 min | 487.8 MB | 446.0 MB | as above |
| OpenMonitor, Processes view, active CPU min 5–10 | 4.67 % | 3.57 % | as above |
| OpenMonitor, 30–60 min, web anon | 132.5–147.4 MB (to 30 min) | 64.7–90.4 MB (min 32–64) | before and after ran at the same time |
| OpenMonitor, hidden window CPU | 0.10–0.12 % | 0.08–0.12 % | unchanged |

Session 4's release-build OpenMonitor table (overview 401.6 MB RSS, 3.32 % CPU) is **not comparable** with the session-5 debug builds. No other app was re-measured with the same method; OpenRecover (2 GiB image: 654.5 MiB/s cold, 930.5 MiB/s warm) and OpenBackup numbers are from session 4.

**New measurements (session 5, from the READMEs; indication only):**

| App | Build | Measurement |
|---|---|---|
| OpenAsset | debug | 2,020 synthetic files (267 MB): first scan 0.38 s, rescan 0.02 s, peak RSS 13 MB (warm cache) |
| OpenTransfer | release | 1 GiB over 127.0.0.1: hashing 2,509 MiB/s, transfer 206.9 MiB/s |
| OpenSync | debug | bandwidth limit 1,024 KiB/s → 902 KiB/s measured; 512 → 531 KiB/s (loopback) |
| OpenDNS | release | cache hit p50 55.8 µs, 18,278–51,500 q/s (1–16 clients, loopback fake upstream) |
| OpenFPS | debug | `stats` on 100,000 frames (12.4 MB CSV) 1.25–1.63 s, 31 MB RSS |
| OpenOBD | debug | scan against built-in simulator 63–75 ms |
| OpenPrint | debug | 1,000,005-line G-code check 4.90–5.32 s, 47.8 MB RSS |
| OpenSchema | debug | 200 pages / 22,000 symbols: save 624 ms, load 486 ms |
| OpenVault | debug + optimised crypto | Argon2id 64 MiB, t=3: key derivation 145–173 ms |
| OpenIndex | release | 10,000 text files + 200 PDFs (26.4 MiB): full index 9.3 s, unchanged re-index 0.04 s |
| OpenPhoto | release | 24 MP render, proxy 2000×1333: 43 ms |
| OpenTranslate | release | 2,000 segments with fuzzy search over 5,000 TM units: 4.5–7.2 s |
| OpenParts | debug | import of 10,000 articles with commit: 6.26 s |

Cold/warm: only OpenRecover (session 4) separates cold and warm cache; the others are warm-cache runs on the VM.

## I. Critical self-assessment

| Item from the assignment | State |
|---|---|
| OpenBackup reliability (6) | Implemented and tested; format reviewed by an AI agent only |
| OpenClean residual defects (7) | Implemented (4 defects); residual windows documented |
| OpenHub version and readiness (5, 8) | Implemented; no production catalogue (by rule) |
| OpenLearn exam persistence (9) | Implemented; human keyboard input not verified |
| OpenCalc (10) | Partial: PDF heading fix only |
| OpenMonitor memory (11) | Implemented: cause found, fix measured over 60 min on Linux |
| OpenBench reliability (12) | Partial: comparison rule done; **GPU benchmark not started** |
| OpenRecover expansion (13) | Implemented for image files; physical imaging disabled by design |
| OpenDriver (14) | Partial: case fix; **driver-package backup not started** |
| OpenPrivacy (15) | Implemented for 3 settings; real settings untested on Windows |
| OpenLauncher (16) | Implemented (session ends); library imports unchanged |
| OpenParts, OpenGarage (17) | Implemented |
| New apps (18–30) | 18 functional prototypes, including all 6 optional ones |
| Release infrastructure (5) | Implemented; GitHub Releases blocked by the owner setting |
| Windows manual test (35) | Checklist updated; **not executed** |

Weak points:
1. **Breadth over depth.** 33 apps are functional prototypes; none is Alpha. Every hardware-facing feature rests on simulators and fixtures written by the same AI developers.
2. **Windows is still only a CI runner.** No interactive desktop, no DPI scaling, no SmartScreen, no real user.
3. **Security-sensitive apps without independent review:** OpenVault, OpenBackup, OpenClean, OpenHub, OpenTransfer, OpenSync. They must not be presented as safe for real data.
4. **Duplication:** each app has its own copy of the dev bridge, e2e helpers, native-test harness and Tauri boilerplate; a shared harness package would reduce maintenance. 33 nearly identical workflow files call one template.
5. **Technical debt:** debug-build measurements in several READMEs; one README line about CI is outdated (OpenLauncher); proxy credentials in plain text (OpenHub).
6. **UI:** checked at 960×640 to 3840×2160 in the browser and at five sizes natively on Linux; the OpenPhoto/OpenParts/OpenMesh3D overflows showed that layouts were not checked well enough before this session. Windows HiDPI is unverified: the Windows scale step reports "not tested" for every scale because the runner display is 1024×768.
7. **Process:** an OpenUI change triggers all 33 app workflows (path filter), which used 36 runs for a 1-line CSS fix.
8. **Claims to watch:** "Windows: passed" means the runner only; "verified" PNGs in OpenRecover mean CRC-checked structure, not that the content is what the user lost.

## J. Proposed session 6 assignment

Same rules as before: no merge into `main` without approval, no force-push, no visibility change, no billing change, no production keys, nothing unverified executed, no invented results, mock-runtime tests are never GUI tests.

**P0 — Real use**
1. Owner runs `ecosystem/WINDOWS-MANUAL-TEST.md` on a physical Windows 10/11 PC for at least OpenHub, OpenBackup, OpenMonitor, OpenClean (test folder only) and OpenVault, at 100 % and 150 %, as a standard user. *Accepted when:* a written result from the owner; never marked done by an agent.
2. Independent (human or external) review of OpenVault, OpenBackup `FORMAT.md` and `openclean-core`. *Accepted when:* a review document with findings; each finding fixed with a regression test or accepted in writing.

**P1 — Maturity (move apps to Alpha)**
3. Define Alpha criteria in the registry (e.g. release-build benchmarks, a physical-PC test, no open high-severity finding, user documentation) and promote at most 5 apps that meet them. *Accepted when:* criteria committed and each promoted app links its evidence.
4. OpenBench GPU benchmark (adapter detection, bounded compute with result check, cancel, "unavailable" without hardware). *Accepted when:* tests pass on CI without a GPU and the app shows "unavailable" with the reason.
5. OpenDriver driver-package backup through supported Windows mechanisms (inventory, preview, export, manifest with SHA-256 and signature info; never install). *Accepted when:* tests on the Windows runner export a package from the runner's driver store and verify the manifest.
6. Shared test harness (dev bridge, e2e helpers, native runner) used by at least 10 apps without lowering test counts.

**P2 — Remaining projects**
7. Up to 8 of the 24 not-started projects, preferring those with clear local value (e.g. A09, A10, B01, B02, C01, E03, F01, G04), each with the same test layers. *Accepted when:* CI green on Linux and the Windows runner with installer smoke, and registry entries generated from facts.

**P3 — Distribution**
8. Owner decides: workflow write permission or manual releases; licence for C05, F05, G02, G07, A01; names before public branding (the registry flags a potential conflict for 37 entries, e.g. OpenSearch, OpenClean, OpenHub, OpenOCR, OpenDNS, OpenAudit; OpenDNS, OpenVault and OpenAudit are working names); standalone CI billing.

**Request to ChatGPT:** please review this handover independently — in particular the claims in A, E and G against the linked CI runs and the code — and generate the detailed session 6 development prompt.
