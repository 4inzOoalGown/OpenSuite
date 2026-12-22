OPEN ECOSYSTEM — SESSION 4 HANDOVER FOR CHATGPT

Date: 2026-12-09. Repository: https://github.com/4inzOoalGown/OpenSuite (public), branch `claude/ecosystem-foundation`, state `0a9ea4e` (this report is committed on top of it). Not merged; no pull request. Earlier reports: `ecosystem/handover/SESSION-1.md` to `SESSION-3.md`.

How to read this report:
- "Verified" means one of two things. Either a command ran in this session and its output was read, or a GitHub Actions result was fetched from the GitHub API and its log was read.
- Everything else is marked unverified, incomplete or blocked.
- Numbers are copied from real runs. No test result, screenshot, benchmark or download is invented.
- "Windows" in a test result always means the GitHub `windows-latest` runner: Windows Server on a virtual machine, administrator account (one test also uses a fresh non-administrator account). No app has been used on a physical Windows 10/11 PC by a person.

Test kinds are kept apart:
- **Rust**: unit and integration tests (`cargo test`), including Tauri mock-runtime tests. Mock-runtime tests run the real command handlers and IPC permission checks without a webview; they are **not GUI tests**.
- **vitest**: UI unit tests.
- **browser e2e**: Playwright and Chromium drive the React UI against the real CLI through a dev-only bridge, without Tauri.
- **native GUI**: the real app binary in its own window, driven through WebDriver (Linux: WebKitGTK via tauri-driver under Xvfb; Windows: WebView2 via msedgedriver on the runner).

---

## A. Executive summary

Session 4 continued on the same branch from `21400d2`. Nothing was restarted.

**Fifteen desktop apps now build, test and package on Linux and Windows in OpenSuite CI** (6 from earlier sessions plus 9 new ones). Every app has its own workflow with Rust, vitest, browser e2e and native GUI tests on Linux, and Rust, vitest, native GUI tests and an NSIS + MSI install/start/uninstall smoke test on the Windows runner. Results per app are in F.

New apps (all "Functional prototype", 0.1.0, Rust core + CLI + Tauri 2 desktop app with OpenUI, EN/DE):
1. **OpenBackup** (A08): deduplicated, encrypted (XChaCha20-Poly1305, Argon2id; no custom crypto) backups with verify, restore without silent overwrite, and forget/prune that refuse to remove the last verified snapshot.
2. **OpenBench** (A05): CPU, memory and storage benchmarks with repetitions, spread, history and comparison.
3. **OpenGarage** (G02): vehicles, odometer rules, fuel/charging, services, reminders, costs, documents, backup.
4. **OpenParts** (G07): parts inventory with transactional stock (negative stock refused), CSV import/export, QR labels, backup.
5. **OpenCalc** (C05): 14 general electrical calculations with formula, steps and assumptions; PDF with disclaimer; no NIN/IEC tables and no claim of standards compliance.
6. **OpenLearn** (F05): question bank, Leitner practice, weighted exams with Swiss grades, origin of every question shown.
7. **OpenPrivacy** (D07): read-only Windows privacy settings inventory (registry read with `KEY_READ` only); no fix buttons.
8. **OpenDriver** (A06): read-only device and driver inventory (WMI on Windows, sysfs on Linux); never installs or replaces drivers.
9. **OpenLauncher** (E01): local game library across Steam, Epic, GOG, Heroic and Lutris; launches only after the exact command is shown and confirmed.

Existing apps:
- **OpenClean** (A03): handle-based moves and removals, root and identity checks before every step, file-by-file comparison after cross-volume copies, safe recovery of partial removals, retries for locks, quarantine limits. 7 regression tests that fail on the session 3 code. **Still not recommended for real personal files.**
- **OpenHub** (H01): TUF update metadata through `tough` 0.24.1 with 75 attack tests; code-signing plan; CI now signs a copy with a throw-away certificate and checks that it is refused untrusted and accepted only when that test root is trusted.
- **OpenRecover** (A01): MBR/GPT, FAT12/16/32 and NTFS deleted-file listing and recovery, from disk images only.
- **OpenDisk** (A02): drive health from sysfs, smartctl JSON, NVMe health log and WMI, each value with its source; nothing invented when a value is unavailable.
- **OpenMonitor** (A04): throttled sampling, capped history, tray; measured on the same VM: overview after 10 min 651.6 → 401.6 MB RSS, 8.02 % → 3.32 % CPU; hidden window 1.53 % → 0.18 % CPU.
- **OpenUI** (H02): used by all 15 apps; small component additions.

Releases: **unsigned development builds for 15 apps** (NSIS setup, MSI, portable exe; 45 files) with SHA-256 are in one CI artifact (see F). They are not GitHub Releases: the workflow token is not allowed to create releases in this repository (HTTP 403), and repository settings were not changed.

Windows checks beyond the smoke test, and what is still open (details in H and I):
- Standard-user install test: **passed for all 15 apps** on the Windows runner (per-user install, 20 s run with WebView2, uninstall, as a fresh non-administrator account; run 48407692138). Not an interactive desktop session.
- Windows display scaling (125–200 %): **not tested**; the runner's display is 1024×768. Linux 2× scaling and five resolutions up to 3840×2160 pass for all 15 apps.
- No physical Windows hardware, no real drives for SMART, no human test.
- Standalone repositories: code synchronised (see C), but their CI cannot start (billing of private repositories); repositories for the 10 newer apps are not accessible from this session.

## B. Status of all 59 projects

Stages: Not started / Implementation in progress / Functional prototype / Alpha / Beta. "Not started" means that no code exists. Generated from `ecosystem/registry.json` at `0a9ea4e` (`node ecosystem/tools/registry.mjs` reports "ok: 65 projects valid, dashboard current").

| ID | Project | Stage | Version | Code location | Separate repository | Latest CI (OpenSuite) |
|---|---|---|---|---|---|---|
| A01 | OpenRecover | Functional prototype | 0.1.0 | OpenSuite/incubator/openrecover | not accessible / not created | [48403408674](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48403408674) success |
| A02 | OpenDisk | Functional prototype | 0.1.0 | OpenSuite/incubator/opendisk | [private](https://github.com/4inzOoalGown/OpenDisk) | [48403408532](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48403408532) success |
| A03 | OpenClean | Functional prototype | 0.1.0 | OpenSuite/incubator/openclean | [private](https://github.com/4inzOoalGown/OpenClean) | [48403408698](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48403408698) success |
| A04 | OpenMonitor | Functional prototype | 0.1.0 | OpenSuite/incubator/openmonitor | [private](https://github.com/4inzOoalGown/OpenMonitor) | [48403408593](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48403408593) success |
| A05 | OpenBench | Functional prototype | 0.1.0 | OpenSuite/incubator/openbench | not accessible / not created | [48403408570](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48403408570) success |
| A06 | OpenDriver | Functional prototype | 0.1.0 | OpenSuite/incubator/opendriver | not accessible / not created | [48407678717](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48407678717) success |
| A07 | OpenSearch | Functional prototype | 0.1.0 | OpenSuite/incubator/opensearch | [private](https://github.com/4inzOoalGown/OpenSearch) | [48403408645](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48403408645) success |
| A08 | OpenBackup | Functional prototype | 0.1.0 | OpenSuite/incubator/openbackup | not accessible / not created | [48403408608](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48403408608) success |
| A09 | OpenBoot | Not started | – | – | not accessible / not created | – |
| A10 | OpenDeploy | Not started | – | – | not accessible / not created | – |
| B01 | OpenCAD | Not started | – | – | not accessible / not created | – |
| B02 | OpenServer | Not started | – | – | not accessible / not created | – |
| B03 | OpenPhoto | Not started | – | – | not accessible / not created | – |
| B04 | OpenStudio | Not started | – | – | not accessible / not created | – |
| B05 | OpenScan | Not started | – | – | not accessible / not created | – |
| C01 | OpenElec | Not started | – | – | not accessible / not created | – |
| C02 | OpenLux | Alpha | 0.6.0 | OPENLUX repository | exists | own repository, not rebuilt |
| C03 | OpenBIM | Not started | – | – | not accessible / not created | – |
| C04 | OpenSchema | Not started | – | – | not accessible / not created | – |
| C05 | OpenCalc | Functional prototype | 0.1.0 | OpenSuite/incubator/opencalc | not accessible / not created | [48403408491](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48403408491) success |
| C06 | OpenCable | Not started | – | – | not accessible / not created | – |
| C07 | OpenPanel | Not started | – | – | not accessible / not created | – |
| C08 | OpenKNX | Not started | – | – | not accessible / not created | – |
| C09 | OpenTender | Not started | – | – | not accessible / not created | – |
| C10 | OpenPCB | Not started | – | – | not accessible / not created | – |
| D01 | OpenDNS | Not started | – | – | not accessible / not created | – |
| D02 | OpenVault | Not started | – | – | not accessible / not created | – |
| D03 | OpenWall | Not started | – | – | not accessible / not created | – |
| D04 | OpenSync | Not started | – | – | not accessible / not created | – |
| D05 | OpenTransfer | Not started | – | – | not accessible / not created | – |
| D06 | OpenNet | Not started | – | – | not accessible / not created | – |
| D07 | OpenPrivacy | Functional prototype | 0.1.0 | OpenSuite/incubator/openprivacy | not accessible / not created | [48403408636](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48403408636) success |
| D08 | OpenSandbox | Not started | – | – | not accessible / not created | – |
| D09 | OpenAudit | Not started | – | – | not accessible / not created | – |
| E01 | OpenLauncher | Functional prototype | 0.1.0 | OpenSuite/incubator/openlauncher | not accessible / not created | [48403408550](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48403408550) success |
| E02 | OpenFPS | Not started | – | – | not accessible / not created | – |
| E03 | OpenReplay | Not started | – | – | not accessible / not created | – |
| E04 | OpenHost | Not started | – | – | not accessible / not created | – |
| E05 | OpenMod | Not started | – | – | not accessible / not created | – |
| E06 | OpenEngine | Not started | – | – | not accessible / not created | – |
| E07 | OpenAsset | Not started | – | – | not accessible / not created | – |
| E08 | OpenVoice | Not started | – | – | not accessible / not created | – |
| F01 | OpenAIHub | Not started | – | – | not accessible / not created | – |
| F02 | OpenAgent | Not started | – | – | not accessible / not created | – |
| F03 | OpenCode | Not started | – | – | not accessible / not created | – |
| F04 | OpenOCR | Not started | – | – | not accessible / not created | – |
| F05 | OpenLearn | Functional prototype | 0.1.0 | OpenSuite/incubator/openlearn | not accessible / not created | [48403408477](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48403408477) success |
| F06 | OpenTranslate | Not started | – | – | not accessible / not created | – |
| F07 | OpenVoiceAI | Not started | – | – | not accessible / not created | – |
| F08 | OpenIndex | Not started | – | – | not accessible / not created | – |
| G01 | OpenOBD | Not started | – | – | not accessible / not created | – |
| G02 | OpenGarage | Functional prototype | 0.1.0 | OpenSuite/incubator/opengarage | not accessible / not created | [48403408469](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48403408469) success |
| G03 | OpenPrint | Not started | – | – | not accessible / not created | – |
| G04 | OpenSlicer | Not started | – | – | not accessible / not created | – |
| G05 | OpenMesh3D | Not started | – | – | not accessible / not created | – |
| G06 | OpenECU | Not started | – | – | not accessible / not created | – |
| G07 | OpenParts | Functional prototype | 0.1.0 | OpenSuite/incubator/openparts | not accessible / not created | [48403408531](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48403408531) success |
| H01 | OpenHub | Functional prototype | 0.2.0 | OpenSuite/incubator/openhub | [private](https://github.com/4inzOoalGown/OpenHub) | [48403408433](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48403408433) success |
| H02 | OpenUI | Functional prototype | 0.1.0 | OpenSuite/incubator/openui | [private](https://github.com/4inzOoalGown/OpenUI) | [48403408387](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48403408387) success |

Counts (computed from the registry): 59 projects: Not started 42, Functional prototype 16, Alpha 1.

### Related existing repositories (not part of the 59)

X01 OpenSuite (Beta 0.9.0, hosts the incubator), X02 OpenMesh, X03 OpenShield, X04 OpenVM, X05 OpenDesk, X06 OpenNull and OPENLUX (counts as C02). None of them was changed in session 4.

## C. Repository status

**OpenSuite** (https://github.com/4inzOoalGown/OpenSuite, public, visibility unchanged)
- `main` unchanged. All work is on `claude/ecosystem-foundation`; no pull request; no force-push.
- Session 4 commits (newest first):

  - `0a9ea4e` Handover: OpenHub version mismatch
  - `0e97e36` Session 4 handover
  - `ae9a6ac` Standard-user install, start and uninstall pass on the Windows runner for all apps
  - `1981ba2` Preview builds for all 15 apps from their latest green CI runs
  - `6514a60` Registry, dashboard and journal for session 4
  - `174baba` Windows manual checklist: steps for the session 4 apps
  - `ed5adf4` OpenDriver native e2e: wait until the live inventory has arrived
  - `bf8edd7` Keep the session 3 handover
  - `637631b` App READMEs: CI verification and what is not verified on Windows
  - `0d8a9bd` Standard-user test: give the child processes the user's own profile environment
  - `f8ae988` extract-app: per-app CI steps and the OpenHub signing script
  - `4effa78` OpenHub CI: Authenticode check with a throw-away test certificate
  - `1e56ef9` Preview builds as one artifact with SHA-256 sums (the workflow token cannot create releases)
  - `81282dd` Preview releases for the apps with green Linux and Windows CI
  - `9f9a266` Full regression covers the session 4 apps
  - `9f823ce` Native sizes cover all desktop apps; workflow for unsigned preview releases
  - `b251327` OpenMonitor: bounded configurable history, background throttling, optional tray, WebKit compositing off on Linux; memory measurements
  - `10da19c` Native e2e: enter a path as a paste when WebView2 typing keeps dropping a key
  - `4ddb047` Standard-user check: wait for the per-user install and report where it went
  - `34a5dd4` OpenUI: pencil icon, visible disabled primary button, toast close label
  - `d69830c` Check typed paths in native e2e and retype when WebDriver drops a key
  - `956a081` Add OpenLauncher: local game library across stores
  - `c497c04` Log UI state and typed values in native e2e failures
  - `ae09a9f` Add OpenDriver: read-only driver and device inventory
  - `93c0e9f` Add OpenPrivacy: read-only privacy settings inventory
  - `6df15a4` Print UI messages when a native e2e step times out
  - `7886c80` OpenDisk: accept Windows paths in the hwmon test
  - `1247a77` OpenLearn: question bank, Leitner practice, exams with Swiss grading, import/export
  - `812dd18` OpenParts: parts inventory with transactional stock, CSV import/export, QR labels, backup
  - `cb6b3ac` OpenRecover: MBR/GPT, FAT and NTFS deleted-file listing and recovery from images
  - `ea7d9e5` OpenDisk: drive health from sysfs, smartctl, NVMe log and WMI with sources, temperatures, reports
  - `5efb2ab` OpenBackup: avoid deprecated filetime call
  - `1380212` OpenBackup: deduplicated, optionally encrypted backups with verify, restore and prune
  - `fb2b627` OpenGarage: vehicles, odometer, fuel, costs, reminders, documents, backup and restore
  - `096a199` OpenBench: use as_chunks for the newer clippy lint
  - `32e3779` OpenBench: CPU, memory and storage benchmarks with repetitions and export
  - `4ed8be3` OpenCalc: electrical calculations with steps, projects and PDF export
  - `9a10ae2` OpenHub: accept Windows paths in the plain snapshot test
  - `d790618` OpenHub: TUF update metadata with migration from the signed catalogue
  - `991dffd` OpenClean: handle-based moves, identity and scope checks, verified copies, safe recovery, quarantine limits
  - `e0d808b` CI: Linux HiDPI size check, more detail from the standard-user test
  - `3531456` CI: find MSI install folder from the log, skip Windows checks when the build failed, portable exe artifact
  - `e44d2b2` Pre-release script for unsigned preview builds
  - `835e490` Full regression also runs when full.yml changes on a claude branch
  - `4c8460b` CI: MSI and NSIS smoke, standard-user and scale checks, native sizes at 1280x720 to 3840x2160, audit all apps
  - (and the commit that adds this report)

**Standalone repositories** (private before and after; visibility not changed; branch `claude/import-from-opensuite`, fast-forward only, no force-push)

| Repository | Before | After (= OpenSuite `ae9a6ac`) | Change | CI after push |
|---|---|---|---|---|
| [OpenHub](https://github.com/4inzOoalGown/OpenHub) | `28f4f94` | `c0ac851` | 69 files, +5426 −684 | [48412300786](https://github.com/4inzOoalGown/OpenHub/actions/runs/48412300786) failure, not started (0 steps, no runner) |
| [OpenClean](https://github.com/4inzOoalGown/OpenClean) | `005057f` | `4d827c0` | 41 files, +3148 −358 | [48412311419](https://github.com/4inzOoalGown/OpenClean/actions/runs/48412311419) failure, not started (0 steps, no runner) |
| [OpenDisk](https://github.com/4inzOoalGown/OpenDisk) | `f14e304` | `10a7f54` | 55 files, +3786 −249 | [48412321745](https://github.com/4inzOoalGown/OpenDisk/actions/runs/48412321745) failure, not started (0 steps, no runner) |
| [OpenMonitor](https://github.com/4inzOoalGown/OpenMonitor) | `ae04d52` | `89a79c4` | 32 files, +1533 −136 | [48412327756](https://github.com/4inzOoalGown/OpenMonitor/actions/runs/48412327756) failure, not started (0 steps, no runner) |
| [OpenSearch](https://github.com/4inzOoalGown/OpenSearch) | `1042dc1` | `7eaf04e` | 7 files, +83 −42 | [48412335170](https://github.com/4inzOoalGown/OpenSearch/actions/runs/48412335170) failure, not started (0 steps, no runner) |
| [OpenUI](https://github.com/4inzOoalGown/OpenUI) | `6db57cc` | `fd6fb4c` | 3 files, +5 −2 | [48412345640](https://github.com/4inzOoalGown/OpenUI/actions/runs/48412345640) failure, not started (0 steps, no runner) |

Before pushing, the files of each repository were compared with `OpenSuite/incubator/<app>` at `ae9a6ac`: same file list and identical content (apart from `vendor/`, `.github/` and `.gitignore`, which the extraction adds). Each push was a fast-forward of the remote head that was checked just before.

- The synchronisation checks that each remote branch head equals the local clone before it starts, regenerates the tree with `ecosystem/tools/extract-app.sh` from the OpenSuite commit named in each commit message, and merges it as a normal commit on top of the existing history.
- Standalone CI: GitHub does not start jobs in these private repositories (Actions spending limit or failed payment, as in session 3). No run was triggered again and no billing setting was touched. **No standalone CI result exists; only OpenSuite CI verifies this code.**
- Repositories for OpenRecover, OpenBackup, OpenBench, OpenGarage, OpenParts, OpenCalc, OpenLearn, OpenPrivacy, OpenDriver and OpenLauncher: "GitHub access to this repository is not enabled for this session". They may not exist. These apps live only in `OpenSuite/incubator/<app>`.

## D. Improvements to existing apps

### D1. OpenClean (A03), safety
- Linux/macOS: the item's folder is opened component by component with `O_NOFOLLOW|O_DIRECTORY`, the item is checked with `fstatat(AT_SYMLINK_NOFOLLOW)` and moved with `renameat2(RENAME_NOREPLACE)` (`renameatx_np(RENAME_EXCL)` on macOS) relative to that handle; removal with `unlinkat` relative to a verified handle.
- Windows: entries opened without following reparse points; identity from the handle; removal through the same handle (`FileDispositionInfo`); `MoveFileExW` without replace, with identity checks before and after.
- Root path and identity recorded at analysis and compared before each item; a root or parent replaced by a link is refused.
- Cross-volume: SHA-256 manifest of every entry; source compared file by file before removal; on partial failure, entries are put back from the verified copy.
- Retries (5, 25–400 ms) for sharing violations and `EBUSY`; quarantine size limit and free-space margin.
- Risk table with 11 rows in `incubator/openclean/README.md`. 4 confirmed defects of the session 3 code are fixed; the 7 tests for them failed on the old code (`0 passed; 7 failed`) and pass now.
- Remaining windows (documented): path-based rename on Windows; POSIX removal after a copy has no unlink-by-handle. Real antivirus, real locked files, network drives and a real Windows profile are **not tested**. No human or external review.

### D2. OpenHub (H01)
- TUF format 2 through `tough` 0.24.1: root rotation chain, thresholds, expiry, rollback and freeze protection, consistent and plain snapshots, size limits, migration from the signed catalogue (installed apps kept). 75 TUF tests (35 scenarios against a local folder and against a local HTTPS server, plus 5 HTTPS-only), one per attack row in TRUST.md.
- `WINDOWS-CODE-SIGNING.md`: plan with no keys in the repository.
- CI (Windows runner, run in F): a copy of the app is signed with a 1-day self-signed certificate `CN=OpenHub CI Test`. Untrusted, OpenHub reports "not trusted (0x800B0109)" and refuses the publisher; with that root in LocalMachine\Root it reports "valid, signed by OpenHub CI Test" and accepts only that publisher. The certificate is removed from all stores afterwards. No production key exists or was requested.

### D3. OpenDisk (A02), hardware diagnostics
- Health from sysfs, `/sys/class/nvme`, hwmon, `smartctl --json` (if installed), NVMe health log page 0x02 and WMI `MSFT_PhysicalDisk` / `MSFT_StorageReliabilityCounter`. Every value carries its source; unavailable values carry a reason.
- Health history (last 500 readings); reports as JSON, CSV, text and HTML.
- On the Windows runner the NVMe log and both WMI classes were read from virtual disks. **Not run on a physical drive; smartctl path not run against a real drive.**

### D4. OpenMonitor (A04), memory and CPU
- Sampling throttled to what is visible; process table only when shown; history capped by memory (3,600 samples ≈ 6.94 MB RSS); tray with show/hide; WebKit compositing off on Linux.
- Measurements (same VM, raw files in `incubator/openmonitor/docs/measurements/`):

| Scenario | Before | After |
|---|---|---|
| Overview, after 10 min | 651.6 MB RSS / 484.3 MB PSS, 8.02 % CPU | 401.6 MB RSS / 252.0 MB PSS, 3.32 % CPU |
| Window hidden | 1.53 % CPU | 0.18 % CPU |
| Processes view, after 10 min | 706.5 MB RSS | 505.8 MB RSS |

- Open problem: in the processes view, the web process still grows from 43.5 to 146.9 MB anonymous RSS over 10 min; cause not found. Not measured on Windows.

### D5. OpenRecover (A01), file systems
- MBR and GPT; FAT12/16/32 and NTFS: list deleted and existing files with names, sizes and times; recover from authorised disk images only (never from a live device, never writing to the source).
- Cross-checked with images made by `mkfs.fat`/`mkntfs` and with `ntfsundelete`.
- exFAT and ext4 detected and reported as not supported; fragmented FAT files recovered from the first cluster only (assumed contiguous); NTFS attribute lists not tested.

### D6. OpenSearch (A07), OpenUI (H02)
- OpenSearch: no functional change in session 4; CI green on Linux and Windows.
- OpenUI: pencil icon, `Toasts closeLabel` (translatable), visible disabled state of primary buttons; 6 node tests and 28 visual tests green.

## E. New apps

### E1. OpenBackup (A08), `incubator/openbackup`, 0.1.0, Functional prototype

Implemented:
- Encrypted deduplicating repository: FastCDC chunking, BLAKE3 ids, XChaCha20-Poly1305, Argon2id key file (no custom crypto)
- Profiles with sources and exclusions, backup, verify (re-reads every chunk), restore with plan, conflict handling (skip/rename/ask) and free-space check, prune and forget
- forget refuses the last verified snapshot; restore never overwrites silently; .part files and no-overwrite rename
- History and JSON reports, CLI with --password-file, desktop app (snapshots, restore browser, search, history), EN/DE, light/dark

Missing / not verified:
- Repository format has had no independent review (FORMAT.md)
- Scheduling and notifications
- Network and cloud destinations
- Power-loss testing
- Manual test on a physical Windows desktop; Windows high-DPI test (125-200 %)

Security notes:
- MVP: not recommended as the only backup; crypto composition reviewed by one AI agent only

CI: [48403408608](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48403408608) on `bf8edd7`, success — Linux: rust 40, vitest 11, browser e2e 20, native GUI 6; Windows runner: rust 38, vitest 11, native GUI 6 (Rust counts include mock-runtime tests, which are not GUI tests). Licence file: Apache-2.0.

### E2. OpenBench (A05), `incubator/openbench`, 0.1.0, Functional prototype

Implemented:
- CPU single- and multi-core (integer sort, f64 matrix multiply, DEFLATE, SHA-256, BLAKE3) with checksum validation, memory (sequential read/write/copy, latency by pointer chasing) and storage (sequential and random 4 KiB with p50/p95/p99, direct I/O with fallback)
- Quick/Standard/Custom profiles, repetitions with mean, median and CV, history, comparison of two runs with methodology warnings, export
- Thermal safeguard and bounded durations; storage tests only in a chosen folder with a size limit and cleanup
- CLI and desktop app, EN/DE, light/dark

Missing / not verified:
- GPU workloads (wgpu)
- Multi-thread memory and queue-depth storage tests
- Real temperature sensor test
- Physical hardware results
- Manual test on a physical Windows desktop; Windows high-DPI test (125-200 %)

Known bugs:
- Cross-run spread up to 31 % on the shared CI VM; the comparison noise rule is too permissive

CI: [48403408570](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48403408570) on `bf8edd7`, success — Linux: rust 42, vitest 13, browser e2e 19, native GUI 5; Windows runner: rust 41, vitest 13, native GUI 5 (Rust counts include mock-runtime tests, which are not GUI tests). Licence file: Apache-2.0.

### E3. OpenGarage (G02), `incubator/opengarage`, 0.1.0, Functional prototype

Implemented:
- Vehicles with VIN check, odometer rules (never decreasing, replaced odometer), fuel and charging with full-to-full consumption, services, parts, maintenance intervals and reminders by date and km, costs per currency, documents stored by SHA-256
- Cost per km, formula-safe CSV exports, printable HTML report, zip backup with manifest and SHA-256, SQLite storage
- CLI and desktop app, EN/DE, CHF/EUR, light/dark

Missing / not verified:
- Notifications outside the app
- Import from other apps
- PDF export of its own
- Encryption of the data folder
- Manual test on a physical Windows desktop; Windows high-DPI test (125-200 %)

CI: [48403408469](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48403408469) on `bf8edd7`, success — Linux: rust 34, vitest 18, browser e2e 18, native GUI 7; Windows runner: rust 34, vitest 18, native GUI 7 (Rust counts include mock-runtime tests, which are not GUI tests). Licence file: Apache-2.0 (registry had proposed another licence; owner to decide).

### E4. OpenParts (G07), `incubator/openparts`, 0.1.0, Functional prototype

Implemented:
- Articles, locations, stock bookings in transactions; negative stock refused in code and by a CHECK constraint
- Receipts, issues, adjustments and transfers; journal of all movements with a check, low-stock list, per-article history, stock value in CHF/EUR
- CSV import with preview and per-row errors (all rows or none) and export, QR labels as SVG/PNG, keyboard-wedge scanning
- Backup and verified restore, CLI and desktop app, EN/DE

Missing / not verified:
- Code128/EAN barcodes
- Purchase orders
- Users and permissions
- Tests with real scanners and label printers
- Manual test on a physical Windows desktop; Windows high-DPI test (125-200 %)

CI: [48403408531](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48403408531) on `bf8edd7`, success — Linux: rust 30, vitest 11, browser e2e 22, native GUI 5; Windows runner: rust 30, vitest 11, native GUI 5 (Rust counts include mock-runtime tests, which are not GUI tests). Licence file: Apache-2.0 (registry had proposed another licence; owner to decide).

### E5. OpenCalc (C05), `incubator/opencalc`, 0.1.0, Functional prototype

Implemented:
- 14 general electrical calculations in four groups (basics, AC circuits, installation: conductor resistance, voltage drop, simplified short-circuit current; energy and cost), each with formula, steps, assumptions and reference examples
- Projects, PDF export with fixed disclaimer on every page, CLI and desktop app, EN/DE
- Cable sizing and protective device coordination shown as not available; no NIN/IEC tables or limits

Missing / not verified:
- Cable sizing and protective device coordination (needs licensed standards data)
- Review of formulas by a qualified electrician
- Physical Windows test
- Manual test on a physical Windows desktop; Windows high-DPI test (125-200 %)

Known bugs:
- A calculation continued on a new PDF page has no heading

CI: [48403408491](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48403408491) on `bf8edd7`, success — Linux: rust 64, vitest 16, browser e2e 27, native GUI 6; Windows runner: rust 64, vitest 16, native GUI 6 (Rust counts include mock-runtime tests, which are not GUI tests). Licence file: Apache-2.0 (registry had proposed another licence; owner to decide).

### E6. OpenLearn (F05), `incubator/openlearn`, 0.1.0, Functional prototype

Implemented:
- Question bank (subjects, topics with exam weights) with single choice, multiple choice, true/false, numeric with tolerance and short text; origin of every question (authored, imported, AI-generated with model and date) always shown
- Leitner practice with 5 boxes, weighted exams of 25 questions, Swiss grade 1 + 5*P/M, weak topics, history and statistics, JSON import/export
- SQLite storage, CLI and desktop app, EN/DE with de-CH formats; example set marked as AI-generated

Missing / not verified:
- FSRS scheduling
- Images and formulas in questions
- Sync
- Real study material
- Manual test on a physical Windows desktop; Windows high-DPI test (125-200 %)

Known bugs:
- Answers of an exam still open are lost when the app is closed (the exam can be resumed)

CI: [48403408477](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48403408477) on `bf8edd7`, success — Linux: rust 24, vitest 15, browser e2e 17, native GUI 4; Windows runner: rust 24, vitest 15, native GUI 4 (Rust counts include mock-runtime tests, which are not GUI tests). Licence file: Apache-2.0 (registry had proposed another licence; owner to decide).

### E7. OpenPrivacy (D07), `incubator/openprivacy`, 0.1.0, Functional prototype

Implemented:
- Read-only Windows inventory: telemetry policy, DiagTrack start type, advertising ID, tailored experiences, location/camera/microphone consent store with last use, activity history policies, startup apps, scheduled tasks summary, default browser
- Each item with source path, raw value, meaning and how to change it in Windows Settings (EN/DE)
- JSON and HTML export; no fix buttons and no writes; Linux shows XDG autostart and default browser only
- Live registry read verified on the GitHub Windows runner (CI test live_windows_inventory_reads_the_registry)

Missing / not verified:
- Per-user activity history switch
- Whether DiagTrack is running now
- Task triggers/actions and .lnk targets
- Any change function (by design for now)
- Manual test on a physical Windows desktop; Windows high-DPI test (125-200 %)

CI: [48403408636](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48403408636) on `bf8edd7`, success — Linux: rust 24, vitest 8, browser e2e 11, native GUI 5; Windows runner: rust 25, vitest 8, native GUI 5 (Rust counts include mock-runtime tests, which are not GUI tests). Licence file: Apache-2.0.

### E8. OpenDriver (A06), `incubator/opendriver`, 0.1.0, Functional prototype

Implemented:
- Read-only Windows inventory from WMI Win32_PnPEntity and Win32_PnPSignedDriver: status, problem code with Device Manager meaning, provider, version, date, INF, signer
- Flags problem devices, missing drivers, not-present devices and unsigned drivers
- Linux: devices from /sys/bus with bound driver and module, names from pci.ids/usb.ids, loaded modules with taint flags
- CSV (formula-safe) and JSON export without overwrite; never installs, updates, replaces or downloads drivers
- Live WMI read verified on the GitHub Windows runner (67 devices)

Missing / not verified:
- Driver update suggestions from trusted sources
- Driver backup
- Tests on hardware with real problem devices
- Manual test on a physical Windows desktop; Windows high-DPI test (125-200 %)

Known bugs:
- WMI class names that differ only in case (Net/NET) are listed as two classes

CI: [48407678717](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48407678717) on `ed5adf4`, success — Linux: rust 13, vitest 8, browser e2e 11, native GUI 5; Windows runner: rust 12, vitest 8, native GUI 5 (Rust counts include mock-runtime tests, which are not GUI tests). Licence file: Apache-2.0.

### E9. OpenLauncher (E01), `incubator/openlauncher`, 0.1.0, Functional prototype

Implemented:
- Read-only detection of Steam, Epic, GOG, Heroic and Lutris libraries with every searched path shown
- Own entries (program or shortcut), tags, favourites, recently played, play time for programs it starts
- Launch only on explicit action; store games through validated store URLs; programs run without a shell after the exact command was confirmed
- JSON export/import (check then commit, no overwrite), CLI and desktop app, EN/DE

Missing / not verified:
- Binary Steam VDF, GOG Galaxy and Lutris databases
- Play time for store-launched games
- Tests with real store installs
- Manual test on a physical Windows desktop; Windows high-DPI test (125-200 %)

Known bugs:
- A session has no end record if the app is closed while the game runs

CI: [48403408550](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48403408550) on `bf8edd7`, success — Linux: rust 32, vitest 10, browser e2e 15, native GUI 5; Windows runner: rust 32, vitest 10, native GUI 5 (Rust counts include mock-runtime tests, which are not GUI tests). Licence file: Apache-2.0.


Not started, on purpose (optional items, not reached): OpenAsset (E07), OpenOCR (F04), OpenTransfer (D05). No empty projects were created.

## F. Builds, tests, downloads and benchmarks

### Per-app CI (OpenSuite, latest run after the last change to each app)

| App | Run | Commit | Result | Linux: Rust / vitest / browser e2e / native GUI | Windows runner: Rust / vitest / native GUI |
|---|---|---|---|---|---|
| openhub | [48403408433](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48403408433) | `bf8edd7` | success | 143 / 13 / 29 / 5 | 149 / 13 / 5 |
| openclean | [48403408698](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48403408698) | `bf8edd7` | success | 72 / 10 / 21 / 5 | 66 / 10 / 5 |
| opendisk | [48403408532](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48403408532) | `bf8edd7` | success | 44 / 17 / 26 / 5 | 42 / 17 / 2 |
| openmonitor | [48403408593](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48403408593) | `bf8edd7` | success | 45 / 12 / 28 / 3 | 43 / 12 / 3 |
| opensearch | [48403408645](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48403408645) | `bf8edd7` | success | 38 / 10 / 25 / 3 | 35 / 10 / 3 |
| openrecover | [48403408674](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48403408674) | `bf8edd7` | success | 44 / 17 / 21 / 6 | 44 / 17 / 6 |
| openbackup | [48403408608](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48403408608) | `bf8edd7` | success | 40 / 11 / 20 / 6 | 38 / 11 / 6 |
| openbench | [48403408570](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48403408570) | `bf8edd7` | success | 42 / 13 / 19 / 5 | 41 / 13 / 5 |
| opengarage | [48403408469](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48403408469) | `bf8edd7` | success | 34 / 18 / 18 / 7 | 34 / 18 / 7 |
| openparts | [48403408531](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48403408531) | `bf8edd7` | success | 30 / 11 / 22 / 5 | 30 / 11 / 5 |
| opencalc | [48403408491](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48403408491) | `bf8edd7` | success | 64 / 16 / 27 / 6 | 64 / 16 / 6 |
| openlearn | [48403408477](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48403408477) | `bf8edd7` | success | 24 / 15 / 17 / 4 | 24 / 15 / 4 |
| openprivacy | [48403408636](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48403408636) | `bf8edd7` | success | 24 / 8 / 11 / 5 | 25 / 8 / 5 |
| opendriver | [48407678717](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48407678717) | `ed5adf4` | success | 13 / 8 / 11 / 5 | 12 / 8 / 5 |
| openlauncher | [48403408550](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48403408550) | `bf8edd7` | success | 32 / 10 / 15 / 5 | 32 / 10 / 5 |
| registry + OpenUI | [48403408387](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48403408387) | `bf8edd7` | success | 6 node tests, 28 visual tests, registry tests | – |

Totals over these runs: Linux vitest 189, Linux rust 689, Linux browser e2e 310, Linux native GUI 75, Windows vitest 189, Windows rust 679, Windows native GUI 72. The OpenHub Windows count includes the Authenticode test run twice (untrusted and trusted).

Rust counts include mock-runtime tests (not GUI tests). The Windows column is the GitHub runner only.

After `ae9a6ac` (README and registry changes only), the workflows of the 11 apps whose README changed and the registry workflow ran again on that commit: all 12 **success** (OpenBackup [48412142630](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48412142630), OpenBench [48412144330](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48412144330), OpenCalc [48412142608](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48412142608), OpenDisk [48412142642](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48412142642), OpenDriver [48412142685](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48412142685), OpenGarage [48412142741](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48412142741), OpenLauncher [48412142600](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48412142600), OpenLearn [48412142964](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48412142964), OpenParts [48412143029](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48412143029), OpenPrivacy [48412142627](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48412142627), OpenRecover [48412142695](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48412142695), registry + OpenUI [48412142565](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48412142565)).

### Full regression and extended checks

Run [48407692138](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48407692138) (manually started once, on `ed5adf4`): **success, 31 of 31 jobs** (registry + 15 apps × Linux and Windows). In addition to the per-app checks:

| Check | Result |
|---|---|
| Native window at 1280×720, 1920×1080, 2560×1440, 3440×1440, 3840×2160 (Linux, Xvfb), plus 1280×720 and 1920×1080 at GDK scale 2 | 7 of 7 ok for each of the 15 apps (app rendered, window has the requested size, no horizontal scroll, nothing cut off) |
| Standard (non-administrator) user on the Windows runner: new local account in the Users group only; NSIS per-user install; app runs 20 s as that user; uninstall as that user | **passed for all 15 apps**: installed to `C:\Users\osstd…\AppData\Local\<App>\<app>-app.exe`, 1 WebView2 child process running as the user, uninstall exit 0 |
| Windows display scaling 125 %, 150 %, 200 % | **not tested**: the runner display is 1024×768, so no requested size fits; the script says so in each log |

The previous full regression ([48396373074](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48396373074), `9f9a266`) failed only in the standard-user step for all 15 apps: the installer returned 0 but nothing was installed in the user's profile. Cause: processes started with `Start-Process -Credential` inherited the administrator's environment (TEMP, LOCALAPPDATA). Fix `0d8a9bd`: the profile is created first and the child processes get the standard user's own profile environment. No app code was changed for this.

OpenHub Authenticode test (per-app run [48403408433](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48403408433), Windows job): signed with a throw-away certificate (1 day), untrusted → "not trusted … (0x800B0109)", test passed; trusted in LocalMachine\Root → "valid, signed by OpenHub CI Test", test passed; certificate removed from the stores.

### Dependency audit

Run [48396373067](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48396373067) on `9f9a266`, success for all 15 apps: `cargo audit` found no vulnerabilities, only "unmaintained" warnings (RUSTSEC-2026-0543 chrono in all apps; zbus/zvariant crates in 2 apps, all through Tauri); `npm audit` found 0 vulnerabilities in every app.

### Downloads: unsigned development builds

All in one artifact: **`unsigned-preview-builds`** of run [48409488135](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48409488135) — download: https://github.com/4inzOoalGown/OpenSuite/actions/runs/48409488135/artifacts/16335479383 (signed-in GitHub account needed; zip of 156 MB; kept until 2027-03-09).

Each app folder holds the NSIS setup (per-user, no administrator rights), the MSI (per-machine), a portable exe (needs the WebView2 runtime), `SHA256SUMS.txt`, `notes.md` and the Windows screenshots from CI. **All are unsigned development builds**: SmartScreen will warn; compare the SHA-256 first. Folder names: `<app>-v0.1.0-preview.<commit>`.

| File | SHA-256 |
|---|---|
| `openbackup-v0.1.0-preview.bf8edd7/OpenBackup_0.1.0_x64-setup.exe` | `09ef817bac5c4d19717e8139d73923bdb4c1cce084d8df08aaa8329d52ced75d` |
| `openbackup-v0.1.0-preview.bf8edd7/OpenBackup_0.1.0_x64_en-US.msi` | `88f97e29c6d0f89ec7e6517d8d294eed7761cba310b921238058c062142adf02` |
| `openbackup-v0.1.0-preview.bf8edd7/OpenBackup_0.1.0_x64_portable.exe` | `18275a48badcbe8fc17a717d26024ece6b0936af8f2655f4d766bda3033e3cad` |
| `openbench-v0.1.0-preview.bf8edd7/OpenBench_0.1.0_x64-setup.exe` | `f7d942fb2c15b2e449a1a49be6ac888ab0fd0a3726728b06af6528dd17c11036` |
| `openbench-v0.1.0-preview.bf8edd7/OpenBench_0.1.0_x64_en-US.msi` | `50e74144053ad7a28bda8293cc26f72a6436ce7d06c88fa90d97a221c721f279` |
| `openbench-v0.1.0-preview.bf8edd7/OpenBench_0.1.0_x64_portable.exe` | `92b51211b0c1b627618f59ed8c66c9b969823809561267a25f2f4a38fe9a0c30` |
| `opencalc-v0.1.0-preview.bf8edd7/OpenCalc_0.1.0_x64-setup.exe` | `1e47b25a3eb668649b4d12cb70cf808a5108a8736a14623b9498922893d614cf` |
| `opencalc-v0.1.0-preview.bf8edd7/OpenCalc_0.1.0_x64_en-US.msi` | `9dd0a212e30ad4b95007d600ae23e620c81b314d1c303e4542c2ae0d1dfa582c` |
| `opencalc-v0.1.0-preview.bf8edd7/OpenCalc_0.1.0_x64_portable.exe` | `ba81c17b19afc293c5b2a1ee5462f8f458e51502b1bf151b3476d9908e628464` |
| `openclean-v0.1.0-preview.bf8edd7/OpenClean_0.1.0_x64-setup.exe` | `369bb43c9e2d5afe638e9cd9141ce83b1ab506bfea274a7520f59f75b584ba8b` |
| `openclean-v0.1.0-preview.bf8edd7/OpenClean_0.1.0_x64_en-US.msi` | `2a9c7d6f74e29f703690f7e04a5a9083c227efdd1b0879d4f0b806a1b209713e` |
| `openclean-v0.1.0-preview.bf8edd7/OpenClean_0.1.0_x64_portable.exe` | `3b501f255a8b98a2e92897244256e0348184e6ae760e40b32b4de2bc83396945` |
| `opendisk-v0.1.0-preview.bf8edd7/OpenDisk_0.1.0_x64-setup.exe` | `61e64d9a6b292e117e61ac037c3350c91f65d6995d640d53cdbdb942cb248734` |
| `opendisk-v0.1.0-preview.bf8edd7/OpenDisk_0.1.0_x64_en-US.msi` | `4236b5ef3cc1d87f43ca2d474d688df0217157ef63071838c6ebe8eb738c34b8` |
| `opendisk-v0.1.0-preview.bf8edd7/OpenDisk_0.1.0_x64_portable.exe` | `2911feaf61dd4ea055e8c5c8986379c98fdc15cd1661fe75bb01db1974a47c7d` |
| `opendriver-v0.1.0-preview.ed5adf4/OpenDriver_0.1.0_x64-setup.exe` | `9066f8a060434db867a94a2c1de7b9ea1c0f8cfa0a09b8e20535b57272ce8cbf` |
| `opendriver-v0.1.0-preview.ed5adf4/OpenDriver_0.1.0_x64_en-US.msi` | `4beb8c4932641e61e1c8b79f82f0bfb9bf42c634ef3d76b7c58431e513c77abb` |
| `opendriver-v0.1.0-preview.ed5adf4/OpenDriver_0.1.0_x64_portable.exe` | `d11a692bf07f0b6006faac13553e6f8a7931523e030c90f5b5336cc3312c0ad8` |
| `opengarage-v0.1.0-preview.bf8edd7/OpenGarage_0.1.0_x64-setup.exe` | `324c75b7e0b5af990083525fd2cbb0aa70791adf3a26903a0864fde66de30f0e` |
| `opengarage-v0.1.0-preview.bf8edd7/OpenGarage_0.1.0_x64_en-US.msi` | `0600a2ee6862fa743f888a0faa46b1932a7d3c20b00ba7d20fe55549cbc5457e` |
| `opengarage-v0.1.0-preview.bf8edd7/OpenGarage_0.1.0_x64_portable.exe` | `77cf5db7fa6ac1658171909458d099a92702d87be4edd7f3daf3bb1487fe6fb3` |
| `openhub-v0.1.0-preview.bf8edd7/OpenHub_0.1.0_x64-setup.exe` | `68097687d8fa8f5bf3ee163c6fbd6a5985e3af065666c8ddabd0beb57ffb57da` |
| `openhub-v0.1.0-preview.bf8edd7/OpenHub_0.1.0_x64_en-US.msi` | `5909d580a3b462595af218668ea3c1de671f77bc2edd41dd912d3699adfbb4fe` |
| `openhub-v0.1.0-preview.bf8edd7/OpenHub_0.1.0_x64_portable.exe` | `08e1247901630421e4c0d68ad74652ff1c1ecbc5705cece3525d49d69f8ccd56` |
| `openlauncher-v0.1.0-preview.bf8edd7/OpenLauncher_0.1.0_x64-setup.exe` | `efe10cd1634d84edfedebf0845ee13608143d63ecef9f48cd4fa04c6667dcf88` |
| `openlauncher-v0.1.0-preview.bf8edd7/OpenLauncher_0.1.0_x64_en-US.msi` | `86c2467fcbb188cc57a2e3647d958c47503eb020ff68c284898595d9506f0f81` |
| `openlauncher-v0.1.0-preview.bf8edd7/OpenLauncher_0.1.0_x64_portable.exe` | `b9aa2c1ce907d500c4d50132d7b67c204067501cbc51f6a72676517141c6f63e` |
| `openlearn-v0.1.0-preview.bf8edd7/OpenLearn_0.1.0_x64-setup.exe` | `bbb74716302d7713d224c8ff59196a1cd52bce58cd0bc6ea6ca26ef412811a8c` |
| `openlearn-v0.1.0-preview.bf8edd7/OpenLearn_0.1.0_x64_en-US.msi` | `87b3034a54be9161dc8b1dda6129fb70586a92f8905477cc53afb230981e6737` |
| `openlearn-v0.1.0-preview.bf8edd7/OpenLearn_0.1.0_x64_portable.exe` | `38eb90e719ea728f4a5b0e9d8e260fd85e58ec38c1e0e346817cc1fcd8cace23` |
| `openmonitor-v0.1.0-preview.bf8edd7/OpenMonitor_0.1.0_x64-setup.exe` | `987471fe282a902d2f246b1bf170d72bf3c6279926680c8485b2f5c4cb8682a7` |
| `openmonitor-v0.1.0-preview.bf8edd7/OpenMonitor_0.1.0_x64_en-US.msi` | `67434c7daa219770a6e062e026e851ddeae48faa086d68214a559bfc83acc628` |
| `openmonitor-v0.1.0-preview.bf8edd7/OpenMonitor_0.1.0_x64_portable.exe` | `64b6c1c867df827fbce3fa492896b516718e83944617d7d97f604e4bb39202d4` |
| `openparts-v0.1.0-preview.bf8edd7/OpenParts_0.1.0_x64-setup.exe` | `947eabd9f14b26522853dd48a0cbe724bfc726f0cdfba9d4d42226b4cc331b95` |
| `openparts-v0.1.0-preview.bf8edd7/OpenParts_0.1.0_x64_en-US.msi` | `5f34a2359ca6006a01b5d50865c0a7f1634fd0522352ef29e20603d91c528143` |
| `openparts-v0.1.0-preview.bf8edd7/OpenParts_0.1.0_x64_portable.exe` | `d06e19afba7b394e9d3939e1341eef03ca8dc5b9866ad0d4d2e929836732b794` |
| `openprivacy-v0.1.0-preview.bf8edd7/OpenPrivacy_0.1.0_x64-setup.exe` | `6b7685f04f45786c9a92ff07ca08fab09d30c60e2c7ae18e8de041072d98f7a6` |
| `openprivacy-v0.1.0-preview.bf8edd7/OpenPrivacy_0.1.0_x64_en-US.msi` | `a802659a85263ce884dadcdb09d3aeb63dd683600cb749fa1ffdc87e8022df2d` |
| `openprivacy-v0.1.0-preview.bf8edd7/OpenPrivacy_0.1.0_x64_portable.exe` | `d45a55e9e65568a126c0b200e7904dad29a92db544f2dbf09b1bc4b59203dc19` |
| `openrecover-v0.1.0-preview.bf8edd7/OpenRecover_0.1.0_x64-setup.exe` | `e455d6e52f33fbcd71d5dbbaaa04813dfc020fc9c591b39251589407b2c5bedb` |
| `openrecover-v0.1.0-preview.bf8edd7/OpenRecover_0.1.0_x64_en-US.msi` | `453694a44aeee014b81b4718ad093d6acb5e602f8d0787f7b95a385d2e89ca59` |
| `openrecover-v0.1.0-preview.bf8edd7/OpenRecover_0.1.0_x64_portable.exe` | `26c975205c283828eeabda1a330771cfa062d3ee0d6d097c4d21cf3c8671a3a5` |
| `opensearch-v0.1.0-preview.bf8edd7/OpenSearch_0.1.0_x64-setup.exe` | `cb37f3e8acdd85ddd75a1a0f3e7e0f0aad4605dbb47e5bc9cff704ca97c6b3d9` |
| `opensearch-v0.1.0-preview.bf8edd7/OpenSearch_0.1.0_x64_en-US.msi` | `de1734e541df22351ddfe1484701bb108be608f3e1f6e892bb5baf83a0c3bccf` |
| `opensearch-v0.1.0-preview.bf8edd7/OpenSearch_0.1.0_x64_portable.exe` | `ee8e25dc6182f3e286f339094d7efee7af42b6383a9aac0538e51928969f6583` |

### Benchmarks (cloud VM, 4 vCPU Xeon 2.30 GHz, shared; Linux; from the app READMEs)

| App | Measurement |
|---|---|
| OpenBackup | 1 GiB first backup 3.51 s (292 MiB/s); unchanged incremental 0.15 s, 0 new bytes; verify 679 MiB/s; restore 186 MiB/s; peak RSS 68 MiB (Argon2 64 MiB) |
| OpenRecover | 2 GiB image: 654.5 MiB/s cold, 930.5 MiB/s warm |
| OpenBench | Quick profile spread up to 38 % (float multi-core) between runs on the shared VM; not usable as a hardware result |
| OpenGarage | IPC calls 3–117 ms (debug build) |
| OpenParts | 200 bookings 35.4 s (≈177 ms each, with fsync per transaction) |
| OpenCalc | CLI calculation 4.3–4.8 ms |
| OpenLauncher | list of 2,000 manifests 60–87 ms; size of 50,000 files 63–74 ms |
| OpenMonitor | see D4 |

Not measured: Windows, macOS, physical drives, real user data.

## G. Safety and security

| # | App | Finding | State |
|---|---|---|---|
| 1 | OpenClean | Folder swapped for a link between check and rename moved an outside file (session 3 code) | Fixed and narrowed (handle-relative rename, check after the move with undo); regression tests |
| 2 | OpenClean | Root replaced by a link with the same name accepted | Fixed; regression tests |
| 3 | OpenClean | Folder content compared by totals only after a copy | Fixed (file-by-file manifest); regression tests |
| 4 | OpenClean | Recovery removed the original although the quarantine copy was missing or damaged | Fixed; regression tests |
| 5 | OpenClean | Recovery discarded a quarantine copy that differed from the original | Fixed; regression tests |
| 6 | OpenClean | Residual rename window on Windows (path-based `MoveFileExW`) and POSIX removal after copy | Open, documented, detected afterwards |
| 7 | OpenHub | Authenticode check only tested with unsigned and system files | Now tested in CI with a throw-away certificate, untrusted and trusted |
| 8 | OpenBackup | Repository format and key handling reviewed by one AI agent only | Open: needs independent review before use as the only backup |
| 9 | OpenLauncher | Launch of store IDs and programs | Reviewed: IDs validated per store (Steam digits only, whitelist, URL encoding, Lutris slug), programs started without a shell after confirmation |
| 10 | OpenPrivacy / OpenDriver | Must never change the system | Reviewed: registry opened with `KEY_READ` only; `schtasks` by absolute path with `/query`; no driver install APIs used; CSV formula-safe; HTML escaped |
| 11 | All | Dependencies | `cargo audit`/`npm audit`: no vulnerabilities; unmaintained warnings through Tauri |
| 12 | All | Unsigned installers | SmartScreen will warn; SHA-256 published; no signing keys requested or created |

All reviews were done by AI agents (one wrote, another reviewed). There was no human or external security review.

## H. Known bugs and limitations

- **Standard-user test**: passed on the Windows runner for all 15 apps (F). Not covered: an interactive desktop session of a standard user, the MSI as a standard user (per-machine, needs administrator rights by design), a physical PC.
- **Display scaling on Windows**: not tested (runner display 1024×768; `--force-device-scale-factor` emulation only possible up to the display size). Linux: 1280×720, 1920×1080, 2560×1440, 3440×1440, 3840×2160 at 1× and 1280×720, 1920×1080 at 2× pass for all 15 apps (no horizontal scroll, nothing cut off).
- **WebView2 typing on the runner**: msedgedriver dropped one typed character in the OpenBackup restore target and the OpenParts import path in every run (always the same position). The tests retype and then set the value through an input event and log it. Unknown whether real keyboard input is affected; listed in the manual checklist.
- **OpenDriver native test race** (fixed in `ed5adf4`): the test read the status bar before the WMI inventory had arrived.
- OpenHub version numbers disagree: Cargo, package.json and the installers say 0.1.0, the registry says 0.2.0, CHANGELOG.md says "0.3.0 (unreleased)". Not changed in this session; decide the version before any release.
- OpenBench: comparison noise rule too permissive (spread up to 31–38 % on the shared VM).
- OpenCalc: a calculation continued on a new PDF page has no heading; no cable sizing or protective device coordination.
- OpenLearn: answers of an open exam are lost when the app is closed (the exam can be resumed).
- OpenLauncher: no end record for a session if the app is closed while the game runs.
- OpenDriver: WMI class names that differ only in case are listed twice.
- OpenMonitor: web process growth in the processes view (D4).
- OpenRecover: no exFAT/ext4 listing; fragmented FAT files; no real damaged media.
- Registry licence mismatches: C05, F05, G02, G07 were proposed as GPL in the registry, the LICENSE files are Apache-2.0. Recorded in the registry notes; **owner to decide**.
- No physical Windows hardware, no human test, no macOS run.

## I. Critical self-assessment

| Item from the assignment | State |
|---|---|
| OpenClean safety (P0) | Done for every defect found; not externally reviewed; still not for real personal files |
| OpenHub TUF (P0) | Done, 75 tests; real TUF repository with offline root keys not set up |
| Windows MSI/NSIS smoke (P0) | Done for 15 apps on the runner |
| Standard-user, DPI (P0) | Standard user **done on the runner** (all 15 apps, after one failed run and a fix to the test). Interactive desktop session not covered. DPI on Windows **not done** (runner limit) |
| Manual checklist (P0) | Written (`ecosystem/WINDOWS-MANUAL-TEST.md`), extended for all apps; **not executed** — needs a person with a Windows PC |
| New apps | OpenBackup, OpenBench, OpenGarage, OpenParts, OpenCalc, OpenLearn, OpenPrivacy, OpenDriver done as functional prototypes; OpenLauncher (optional) too; OpenAsset, OpenOCR, OpenTransfer not started |
| OpenRecover FS phase A, OpenDisk SMART, OpenMonitor memory | Done as described in D; hardware not available |
| Releases | Unsigned builds with SHA-256 as a CI artifact; not GitHub Releases (token permission) |
| Standalone sync | 6 repositories updated; their CI blocked by billing |

Weak points:
1. **Windows is still only a CI runner.** Everything Windows-related was verified on a virtual Windows Server, mostly with an administrator account; only the install test used a standard account.
2. **Agent-written and agent-reviewed.** About 15 apps' worth of code was written by AI agents; reviews were by other agents. OpenBackup's crypto composition and OpenClean's safety code need a human review before real use.
3. **Benchmarks** come from a shared VM; they show the method works, not what a PC achieves.
4. **Release distribution** depends on the owner: GitHub Releases need "Read and write permissions" for workflows (Settings → Actions → General) or a release made by the owner.
5. **Repository layout** is unresolved: OpenSuite incubator is the working copy; six private repositories follow it; ten apps have no accessible repository.

## J. Session 5 priorities

Same rules as before: no merge into `main` without approval, no force-push, no visibility change, no billing change, no production keys, nothing unverified executed, no invented results, mock-runtime tests are never GUI tests.

**P0 — Windows with a person**
1. Owner runs `ecosystem/WINDOWS-MANUAL-TEST.md` on a physical Windows 10/11 PC for at least OpenClean (test folder only), OpenBackup, OpenDisk, OpenMonitor and OpenHub, at 100 % and 150 % scaling, as a standard user. *Accepted when:* a written result from the owner; never marked done by an agent.
2. Standard user on a physical PC as part of item 1 (the runner test does not cover an interactive desktop session, Start menu use or SmartScreen).
3. Windows scaling: a runner or VM with a display large enough for 125–200 % (or a real PC from item 1).

**P0 — Safety reviews**
4. Human or external review of `openclean-core` and of OpenBackup's `FORMAT.md` and key handling. *Accepted when:* a review document with findings and fixes.

**P1 — Distribution and repositories (owner decisions)**
5. Allow workflow write access or publish releases by hand from the `unsigned-preview-builds` artifact; keep "unsigned development build" in the title.
6. Decide the source of truth per app; create `main` in the six private repositories; create or grant access to repositories for the ten newer apps; fix or accept standalone CI billing.
7. Decide the licence for C05, F05, G02, G07 and the name conflicts (OpenSearch, OpenClean).

**P1 — Hardware**
8. OpenDisk with smartctl on real SATA/NVMe/USB drives; OpenBench on two physical machines; OpenRecover with a real camera-card image; OpenDriver on a PC with a problem device.

**P2 — Apps**
9. OpenMonitor: find the web-process growth in the processes view; measure on Windows.
10. OpenBackup scheduling; OpenParts Code128; OpenLearn FSRS; OpenCalc reviewed by a qualified electrician.
11. Optional new apps only with real function and tests: OpenTransfer, OpenOCR, OpenAsset.

**P3**
12. Registry, DASHBOARD.md, JOURNAL.md and the session 5 handover in the same A–J format.
