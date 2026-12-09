OPEN ECOSYSTEM — SESSION 3 HANDOVER FOR CHATGPT

Date: 2026-12-09. Repository: https://github.com/4inzOoalGown/OpenSuite, branch `claude/ecosystem-foundation`. Not merged; no pull request. Earlier reports: `ecosystem/handover/SESSION-1.md`, `ecosystem/handover/SESSION-2.md`.

How to read this report:
- "Verified" means one of two things. Either a command ran in this session and its output was read, or a GitHub Actions result was fetched from the GitHub API.
- Everything else is marked unverified, incomplete or blocked.
- Numbers are copied from real runs. No test result, screenshot or benchmark is invented.

Test kinds are kept apart throughout:
- **unit**: Rust and vitest tests of single functions.
- **integration**: Rust tests over real files, processes or a local HTTPS server.
- **browser e2e**: Playwright and Chromium drive the React UI. The UI talks to the real CLI through a dev-only Vite bridge, with no Tauri runtime.
- **mock runtime**: Tauri's mock runtime runs the real command handlers and IPC permission checks. There is no webview, so these are **not GUI tests**.
- **native GUI**: the real app binary in its own window, driven through WebDriver:
  - on Linux, a WebKitGTK window through tauri-driver and WebKitWebDriver under Xvfb;
  - on Windows, a WebView2 window through msedgedriver on a GitHub Windows runner.

**All six apps pass their native GUI tests on Linux and Windows in CI (commit `8c5eb73`, see F).** Windows here means a GitHub runner, not a desktop used by a person.

---

## A. Executive summary

Session 3 continued on the same branch from `6ae9eb8`. Nothing was restarted.

Done and verified:

1. **OpenClean safety (P0).** In session 3:
   - quarantine journal with crash recovery;
   - verified cross-volume copy;
   - conservative preselection;
   - junction tests on Windows CI.

   An independent code review by a separate AI agent then found 2 high and 4 medium issues. All six are fixed, and each has a regression test that fails on the old code:
   - removal could follow a folder swapped for a link;
   - restore recovery could discard the only copy;
   - "keep one copy" could be bypassed through a second category;
   - size overflow;
   - pipes and links inside temp folders;
   - files of other users.

   OpenClean is **still not recommended for real personal files**.
2. **OpenHub (P0):**
   - HTTP and HTTPS proxies;
   - CA modes (bundled, system, private file);
   - resumable downloads;
   - Start-menu entries on Windows;
   - Authenticode status;
   - `TRUST.md` threat model;
   - 17 HTTPS and proxy tests against a local TLS server.

   Review fixes:
   - a bad mirror no longer stops the next source;
   - a stray file no longer blocks recovery;
   - a plan made from an older catalogue is refused.
3. **Native GUI tests (P0).** Every desktop app (six) has a WebDriver test that drives its real window. They pass locally on Linux (WebKitGTK, Xvfb) and in CI on Linux and Windows.

   On Windows they drive the WebView2 window through msedgedriver:
   - The first attempts failed with "DevToolsActivePort file doesn't exist".
   - The fix was to drive msedgedriver directly, and to let the app use the WebView2 user data folder and browser arguments that the driver passes (only when they are set).
   - Running on Windows found one real bug in OpenClean and one in OpenMonitor; both are fixed with tests (D1, D4).

   Two more checks:
   - A Windows installer smoke step passes for all six apps: silent NSIS install, Start-menu entry, window, WebView2 process, uninstall.
   - All apps were run at five window sizes.
4. **OpenDisk:**
   - desktop app;
   - Windows storage queries through documented IOCTLs (run on a GitHub Windows runner inside the native test; never on physical hardware).
5. **OpenSearch:**
   - file-system watcher;
   - FTS5 trigram name index;
   - optional plain-text content index;
   - keyset paging;
   - benchmark at 100 000 and 1 000 000 entries.
6. **OpenMonitor:**
   - process list;
   - per-disk and per-interface rates;
   - graphics providers (NVML, amdgpu, i915/xe, PDH; none present here);
   - alerts;
   - CSV recording;
   - full process names.
7. **OpenUI:**
   - visual regression tests: 28 screenshots, light and dark, fixed font configuration;
   - passing in CI.
8. **OpenRecover (A01), new:**
   - signature carving from **disk image files only**; raw devices are refused;
   - desktop app, CLI and tests;
   - 2 GiB benchmark.
9. **Repository separation (P3).** OpenHub, OpenClean, OpenDisk, OpenMonitor and OpenSearch were moved to their private repositories with history, on branch `claude/import-from-opensuite`. Each gets a vendored OpenUI and its own CI. OpenUI went to its own repository earlier in this session. The incubator copies are kept.
10. **CI:**
    - one workflow per app (path-filtered, Linux and Windows);
    - a weekly dependency audit;
    - registry and OpenUI checks.

Not done or blocked:
- No Windows desktop test by a person (only GitHub runners).
- CI in the private standalone repositories stopped: GitHub does not start jobs there because of the account's Actions spending limit or a failed payment (see F).
- No code signing.
- No shared Rust crate. This was decided against (see D7).
- OpenBackup, OpenBench, OpenPrivacy and OpenDriver were not started.
- 53 of the 59 projects are still "Not started".

## B. Status of all 59 projects

Stages: Not started / Implementation in progress / Functional prototype / Alpha / Beta. "Not started" means that no code exists.

| ID | Project | Stage | Version | Code location | Separate repository | Build / tests |
|---|---|---|---|---|---|---|
| A01 | OpenRecover | Functional prototype | 0.1.0 | OpenSuite/incubator/openrecover | not accessible / not created | CI Linux+Windows incl. native GUI and installer smoke, see F |
| A02 | OpenDisk | Functional prototype | 0.1.0 | OpenSuite/incubator/opendisk | private, exists | CI Linux+Windows incl. native GUI and installer smoke, see F |
| A03 | OpenClean | Functional prototype | 0.1.0 | OpenSuite/incubator/openclean | private, exists | CI Linux+Windows incl. native GUI and installer smoke; unsigned MSI/NSIS, see F |
| A04 | OpenMonitor | Functional prototype | 0.1.0 | OpenSuite/incubator/openmonitor | private, exists | same as A03 |
| A05 | OpenBench | Not started | – | – | not accessible / not created | – |
| A06 | OpenDriver | Not started | – | – | not accessible / not created | – |
| A07 | OpenSearch | Functional prototype | 0.1.0 | OpenSuite/incubator/opensearch | private, exists | same as A03 |
| A08 | OpenBackup | Not started | – | – | not accessible / not created | – |
| A09 | OpenBoot | Not started | – | – | not accessible / not created | – |
| A10 | OpenDeploy | Not started | – | – | not accessible / not created | – |
| B01 | OpenCAD | Not started | – | – | not accessible / not created | – |
| B02 | OpenServer | Not started | – | – | not accessible / not created | – |
| B03 | OpenPhoto | Not started | – | – | not accessible / not created | – |
| B04 | OpenStudio | Not started | – | – | not accessible / not created | – |
| B05 | OpenScan | Not started | – | – | not accessible / not created | – |
| C01 | OpenElec | Not started | – | – | not accessible / not created | – |
| C02 | OpenLux | Alpha | 0.6.0 | OPENLUX repository | exists (OPENLUX, visibility not checked) | own repo, not rebuilt |
| C03 | OpenBIM | Not started | – | – | not accessible / not created | – |
| C04 | OpenSchema | Not started | – | – | not accessible / not created | – |
| C05 | OpenCalc | Not started | – | – | not accessible / not created | – |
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
| D07 | OpenPrivacy | Not started | – | – | not accessible / not created | – |
| D08 | OpenSandbox | Not started | – | – | not accessible / not created | – |
| D09 | OpenAudit | Not started | – | – | not accessible / not created | – |
| E01 | OpenLauncher | Not started | – | – | not accessible / not created | – |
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
| F05 | OpenLearn | Not started | – | – | not accessible / not created | – |
| F06 | OpenTranslate | Not started | – | – | not accessible / not created | – |
| F07 | OpenVoiceAI | Not started | – | – | not accessible / not created | – |
| F08 | OpenIndex | Not started | – | – | not accessible / not created | – |
| G01 | OpenOBD | Not started | – | – | not accessible / not created | – |
| G02 | OpenGarage | Not started | – | – | not accessible / not created | – |
| G03 | OpenPrint | Not started | – | – | not accessible / not created | – |
| G04 | OpenSlicer | Not started | – | – | not accessible / not created | – |
| G05 | OpenMesh3D | Not started | – | – | not accessible / not created | – |
| G06 | OpenECU | Not started | – | – | not accessible / not created | – |
| G07 | OpenParts | Not started | – | – | not accessible / not created | – |
| H01 | OpenHub | Functional prototype | 0.2.0 | OpenSuite/incubator/openhub | private, exists | same as A03; standalone repo CI stopped (billing), see C |
| H02 | OpenUI | Functional prototype | 0.1.0 | OpenSuite/incubator/openui | private, exists | node tests + 28 visual tests in OpenSuite CI; standalone repo CI stopped (billing) |

### Related existing repositories (not part of the 59)

| ID | Repository | Stage (from reading its files) | Changed in session 3 |
|---|---|---|---|
| X01 | OpenSuite | Beta 0.9.0 (the suite itself; hosts this incubator) | only this branch |
| X02 | OpenMesh | Functional prototype 0.1.0 | no |
| X03 | OpenShield | Functional prototype | no |
| X04 | OpenVM | Functional prototype 0.1.0 | no |
| X05 | OpenDesk | Functional prototype 0.1.0 | no |
| X06 | OpenNull | Functional prototype 0.1.0 | no |
| C02 | OPENLUX (counts as C02 OpenLux) | Alpha 0.6.0 | no |

None of these was rebuilt or modified in session 3.

## C. Repository status

**OpenSuite** (https://github.com/4inzOoalGown/OpenSuite, public, as before)
- `main` is unchanged at `4889bcb`.
- All work is on `claude/ecosystem-foundation`. There is no pull request.
- Session 3 commits (oldest last):
  - `8c5eb73` WebDriver start: wait up to 30 s and try IPv4 and IPv6 loopback
  - `d7caeaf` Handover: Windows results so far
  - `4ab3528` Fix lost list removals in OpenClean and the order of process sampling calls in OpenMonitor; native tests that also hold on Windows
  - `0409792` Registry, dashboard and journal for session 3; handover draft
  - `ce54e07` OpenMonitor: sampling test waits for samples instead of a fixed time
  - `ffc318f` Windows WebDriver: msedgedriver directly with a log, WebView2 data folder and arguments from the driver; installer smoke before the native test; OpenRecover in the audit
  - `229926d` Add OpenRecover (image-based file carving); CI uses an msedgedriver that matches the WebView2 runtime; OpenMonitor temperature test waits for the view
  - `2efd595` Native window check at five sizes for all desktop apps
  - `33cacc8` OpenHub review fixes: try every source, stray files in app folders, refuse plans from an older catalogue
  - `8ff5f3f` OpenClean review fixes: link-safe removal, exact restore check, kept copies across categories, held-back folders, size limits; OpenDisk native test on Windows
  - `2df3502` OpenUI visual tests: fixed font configuration for stable rendering
  - `9302e36` OpenUI visual regression tests for every component in light and dark theme
  - `d074d9c` OpenSearch: tests that hold for non-root users and second-granular times
  - `03eca07` CI: WebKit driver package on Ubuntu 26.04; fix Windows-only test assumptions in OpenHub and OpenMonitor
  - `6123082` OpenSearch watcher, trigram index, content search, paging; native test; app extraction script
  - `f9a21fc` Resolve OpenUI and the registry from vendor/ when an app is built on its own
  - `5ddf2c9` Native WebDriver tests, Windows installer smoke, OpenMonitor processes/GPU/alerts/recording, shortcut and layout fixes
  - `76a79ba` OpenDisk desktop app and Windows storage queries; per-app CI workflows and weekly audit; OpenClean junction tests
  - `05a1046` OpenHub: proxies, CA settings, resumable downloads, Start menu, Authenticode status, trust model
  - `2322fff` OpenClean: verified quarantine journal, crash recovery, conservative selection
  - `4092312` Session 2 handover
  - (and the commit that adds this report, with the registry update)

**Standalone repositories**
- All six are **private** and were already private before. Their visibility was not changed.
- They were empty and filled by `ecosystem/tools/extract-app.sh`, which does a `git subtree split` and so keeps the incubator history. It also adds:
  - a vendored copy of OpenUI (and the registry for OpenHub);
  - a CI workflow generated from `incubator-app.yml`.
- Each one was pushed to `claude/import-from-opensuite`.
- No force-push was used, and nothing that existed was overwritten.

| Repository | Branch head (= OpenSuite `8c5eb73`) | Default branch (GitHub API) | Latest CI run on that head |
|---|---|---|---|
| [OpenUI](https://github.com/4inzOoalGown/OpenUI) (private) | `6db57cc` | `claude/import-from-opensuite` | 48330065395 failure |
| [OpenHub](https://github.com/4inzOoalGown/OpenHub) (private) | `28f4f94` | `claude/import-from-opensuite` | 48329978477 failure |
| [OpenClean](https://github.com/4inzOoalGown/OpenClean) (private) | `005057f` | `claude/import-from-opensuite` | 48329988022 failure |
| [OpenDisk](https://github.com/4inzOoalGown/OpenDisk) (private) | `f14e304` | `claude/import-from-opensuite` | 48329996295 failure |
| [OpenMonitor](https://github.com/4inzOoalGown/OpenMonitor) (private) | `ae04d52` | `claude/import-from-opensuite` | 48330002272 failure |
| [OpenSearch](https://github.com/4inzOoalGown/OpenSearch) (private) | `1042dc1` | `claude/import-from-opensuite` | 48330009729 failure |

**Notes**
- The default branch is the import branch, because the repositories had no commits before. The owner should create `main` after review (session 4, item 11).
- "failure" in the CI column: GitHub did not start these jobs, because of the account's Actions spending limit or a failed payment (see F). It is not a test result.
- `4inzOoalGown/OpenRecover`: this session has no access (HTTP 403). So OpenRecover lives only in `OpenSuite/incubator/openrecover`.
- The other 52 repositories in the registry were not created by this session. Their `repositoryStatus` stays `not-found`, which means not accessible from this session. The registry was updated in `ecosystem/registry.json` and `ecosystem/DASHBOARD.md`.

## D. Improvements to existing apps

### D1. OpenClean (A03), safety work

| Area | Change | Evidence |
|---|---|---|
| Quarantine journal | `manifest.json` written atomically before and after every step. Entries move through `pending → copied → moved` and `restoring → restored`. Recovery on the next start finishes or rolls back each state. | `safety.rs` `recovery_finishes_or_rolls_back_journal_states`. CLI crash tests abort the process at 10 points. |
| Cross-volume moves | Copy to a `.partial` path while hashing, flush, re-hash, rename without overwrite, check the source again, then remove it. 64 MiB space margin. | `real_cross_device_move_and_restore` (tmpfs ↔ ext4), `copy_path_verifies_and_restores` |
| Preselection | Only OS temp folders and a fixed list of known caches. Other cache folders are shown as "application data" and never preselected. | `only_known_locations_are_recommended` |
| Links | Links, junctions and placeholders are never followed. Roots that resolve into protected places are refused. | Linux and Windows junction tests (Windows CI) |
| **Review fix H1** | Source removal used path strings after a walk, so a folder swapped for a link mid-removal led outside the selection. Removal now uses `std::fs::remove_dir_all`, which does not follow links. | `crash.rs` `a_folder_swapped_for_a_link_during_removal_never_reaches_the_target` fails on the old code. |
| **Review fix H2** | Restore recovery treated an empty folder at the original place as "same content" and deleted the quarantine copy. Recovery now requires an exact two-way match. | `an_empty_folder_at_the_original_place_never_discards_the_quarantine_copy` fails on the old code. |
| **Review fix M3** | The last copy of a duplicate could leave through a Large-file item for the same path, or through a selected temp folder that contained it. Kept copies are now computed by path and folder containment across every selected item. | `the_last_copy_cannot_leave_through_another_item_for_the_same_path` fails on the old code. |
| **Review fix M4** | Sizes are added with saturation. A copy stops when the source grows beyond the analysed size. | `a_copy_stops_when_the_source_is_larger_than_analysed`. Overflow itself cannot be produced on ext4 (file size limit), so it is untested. |
| **Review fix L** | Temp folders that hold links, pipes, sockets, devices, unreadable folders or (Unix) entries of another user are held back. These are checked again before the move; another user's top-level entries are not listed. A pipe in a cross-volume copy is refused instead of hanging. | `temp_folders_holding_links_special_files_or_other_users_files_are_held_back` (the other-user part runs only as root) |
| **Fix found by the Windows native test** | Removing several folders from a scope list in quick succession removed only one of them, because each removal started from the same old list. On Windows the cache list has four default entries, so the test analysed real shader caches of the runner. Scope lists are now changed with functional updates. | Browser e2e `several entries removed in one go are all removed` fails on the old code. |

Counts: core unit and integration 3 + 14 + 22, CLI 2 (+4 crash tests with `fault-injection`), mock runtime 3, vitest 7, browser e2e 20, native GUI 4.

Remaining risks are in G.

### D2. OpenHub (H01)

| Area | Change | Evidence |
|---|---|---|
| Network | HTTP CONNECT and HTTPS proxies, or `system`, or `off`. CA modes: Mozilla bundle, OS store, or exactly a private CA file. Certificate validation cannot be disabled. HTTP and downgrade redirects are refused. | `tests/net.rs`: 17 tests against a local HTTPS server with a CA generated per run (rcgen). |
| Resume | Interrupted downloads resume with `Range`. Partial files are kept for a limited time and verified. Corrupt partial files are discarded. | `net.rs` resume tests |
| Windows | Start-menu shortcut for zip apps (IShellLink, path normalisation for `\\?\`). Authenticode status of installers is shown, not enforced. | `tests/windows.rs` on Windows CI |
| Trust model | `TRUST.md`: root of trust, threats against the TUF attack list. Decision: adopt TUF (candidate `tough`) before any public catalogue. | document |
| **Review fix M5** | `refresh` returned on the first source with a bad signature, rollback or expiry, so a bad mirror blocked good sources. It now tries every source; the security error is reported only if none works. | `a_bad_mirror_does_not_stop_the_next_source` |
| **Review fix M6** | A stray file in an app folder (`.DS_Store`) made recovery fail on every start. Files and folders are now removed correctly. Recovery failures are logged and no longer lock the hub. | `a_stray_file_in_the_app_folder_does_not_block_recovery` |
| **Review fix L** | `execute` did not check that the catalogue was unchanged under the lock. A plan made from an older catalogue is now refused. | `a_plan_from_an_older_catalogue_is_not_executed` |

Counts: Rust 58 (core 32 + 17 net + windows/process/CLI), +5 with `fault-injection`; mock runtime 3; vitest 10; browser e2e 25; native GUI 4.

### D3. OpenDisk (A02)

The CLI became a desktop app (Tauri + OpenUI, read-only):
- drives;
- volumes;
- health tab with NVMe/ATA values from fixtures;
- history;
- reports.

On Windows, it queries `IOCTL_STORAGE_QUERY_PROPERTY` (device, adapter, seek penalty, temperature) and `IOCTL_DISK_GET_DRIVE_GEOMETRY_EX`, without write access. SMART on Windows is reported unavailable, because Windows needs a write handle for it.

Verification:
- type-checked for `x86_64-pc-windows-msvc`;
- run once on a GitHub Windows runner (Azure VM) inside the native GUI test: it listed `Virtual_Disk NVME Premium` (161.1 GB) and `Microsoft NVMe Direct Disk v2` (236.2 GB) through these IOCTLs (run 48324471600);
- **never run on physical Windows hardware**;
- Linux: real run only in this VM (virtio disks).

Counts: Rust 31, mock runtime 2, vitest 13, browser e2e 18, native GUI 3 on Linux (fixture and real system), 1 on Windows (real system).

### D4. OpenMonitor (A04)

New features:
- process list (top N, sorting, filter, virtual rows);
- per-disk and per-interface tables and charts;
- graphics providers: NVML, amdgpu, i915/xe sysfs, Windows PDH/DXGI;
- RAPL power;
- alert rules with in-app notices;
- rotating CSV recording;
- statistics window.

Review fixes:
- process names were cut at 15 characters on Linux;
- a test assumed GNU coreutils;
- a Windows test used `:` in a path;
- switching the process sampler on and off sent the calls at the same time, so a late "off" could win and the list stayed empty. This is the likely cause of an intermittent CI failure in the processes test. The calls are now sent one after another; the vitest `process sampling on and off reach the service in the order they were asked` fails on the old code.

Not verified: no GPU or powercap in this VM or on the runners.

Counts: Rust 37, mock runtime 2, vitest 9, browser e2e 26, native GUI 2 (CPU samples, process list).

### D5. OpenSearch (A07)

New features:
- `notify` watcher (400 ms debounce, reconcile rescans);
- FTS5 trigram name index with a plan choice: scan for common words, trigram for rare ones;
- randomised equivalence test against the scan;
- optional content index for 22 plain-text extensions (size limit, NUL check);
- keyset paging;
- cancellation of older searches.

The benchmark is in F.

The watcher test also passes on the Windows runner. Not verified: macOS, and cold cache. The name still conflicts with Amazon OpenSearch.

Counts: Rust 38, mock runtime 4, vitest 10, browser e2e 25, native GUI 3 (index, search, watcher).

### D6. OpenUI (H02)

New in session 3:
- `tools/webdriver.mjs`: a shared client for the native tests;
- thin scrollbars and accent colour;
- visual regression tests: 14 sections × light/dark = 28 baselines, Playwright `toHaveScreenshot` with a 0.2 % tolerance.

The first CI run failed: about 1 % of pixels differed because of font hinting. That was fixed with a pinned fontconfig file (DejaVu, no hinting, greyscale antialiasing) and Chromium flags.

A deliberate CSS change was confirmed to fail exactly the expected tests.

### D7. Shared infrastructure: decision

What is shared:
- OpenUI CSS;
- `@openui/react`;
- `webdriver.mjs`;
- the extraction script;
- the CI template `incubator-app.yml`;
- the installer smoke script.

There is no shared Rust crate. Each app has about 30 lines of atomic-write and JSONL helpers. As private standalone repositories, a shared crate would need private git dependencies and credentials in every CI. Recommended: publish a small `open-ecosystem-core` crate once one repository can be public.

## E. New apps

### E1. OpenRecover (A01), `incubator/openrecover`, 0.1.0, Functional prototype

Safety:
- It reads **disk image files only**. Raw devices are refused by path (`/dev`, `/proc`, `/sys`, `\\.\`, `\\?\` other than drive/UNC), by canonical path and by the opened handle (block/char device). The refusal tells the user to make an image with ddrescue or dd first.
- The image is opened read-only and read with positional reads. A test checks that the hash and mtime are unchanged.
- Output goes into a new `recovered-YYYYMMDD-HHMMSS` folder. Files are written with `create_new` to `.part`, then linked or renamed without overwriting. The output may not be the image itself. Free space is checked before each file (64 MiB margin).
- Every file has a SHA-256. A manifest is written as JSON and CSV, and every run is recorded in `history.jsonl`.

Formats are parsed by structure, not only by header:
- JPEG (marker walk);
- PNG (CRC);
- GIF (blocks);
- PDF (`%%EOF`/`startxref`);
- ZIP (EOCD and central directory);
- BMP and WAV (length fields).

Each file is marked complete or truncated, together with how its end was found.

Desktop app:
- type selection;
- progress with speed;
- runs;
- results with filters;
- details with hex and image preview;
- settings (EN/DE, light/dark, size caps).

Tests (local, Linux): Rust 30 (incl. mock runtime 4), vitest 14, browser e2e 16, native GUI 5. In CI they pass on Linux, and the native GUI tests also pass on Windows (F).

Benchmark: release CLI, generated 2 GiB image, same virtio disk, every output file fsynced.

| Run | Time | Speed | Peak memory |
|---|---|---|---|
| Cold (`drop_caches` inside the VM; the host may still cache the disk) | 3.1 s | 654.5 MiB/s | 12 MiB |
| Warm | 2.2 s | 930.5 MiB/s | 12 MiB |

256 files were found (224 complete, 32 truncated), exactly the files placed in the image.

Not verified:
- Windows beyond the CI runner (there, the native test passes, including the refusal of `\\.\PhysicalDrive0`);
- real camera images or disk images;
- the hard-link fallback;
- a non-writable output folder (tests run as root);
- ZIP64.

Fragmentation is detected structurally only. A gap that keeps the structure valid (zeros in JPEG scan data, any gap in BMP pixels or WAV samples) is still reported complete.

### E2. Not started, on purpose

OpenBackup, OpenBench, OpenPrivacy and OpenDriver were not started. The assignment says to avoid empty apps, and the P0/P1 work and the review fixes took priority.

## F. Builds, tests and benchmarks

All runs are in https://github.com/4inzOoalGown/OpenSuite/actions (public repository). Results were read from the GitHub API, and the Windows native and installer lines below were copied from the job logs.

**What each app workflow runs** (`incubator-app.yml`, on `ubuntu-latest` and `windows-latest`):
- npm typecheck;
- vitest;
- vite build;
- `cargo test --workspace` (unit, integration and mock runtime);
- fault-injection crash tests where present;
- clippy with `-D warnings`;
- rustfmt (Linux);
- a CLI smoke test;
- Linux:
  - browser e2e (Playwright and Chromium, through the dev-only bridge);
  - native GUI tests (tauri-driver with WebKitWebDriver under Xvfb);
- Windows:
  - unsigned MSI and NSIS build;
  - installer smoke: silent NSIS install, Start-menu entry, window found, WebView2 child process, screenshot, uninstall;
  - native GUI tests (msedgedriver with the WebView2 runtime of the runner, the same tests as on Linux).

**Final state, commit `8c5eb73`** (Linux job and Windows job for each app):

| App | Run | Linux job | Windows job |
|---|---|---|---|
| OpenHub | [48329753948](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48329753948) | success: Rust 64, vitest 10, browser e2e 25/25, native GUI 4/4 | success: Rust 67, installer smoke, native GUI 4/4 |
| OpenClean | [48329753840](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48329753840) | success: Rust 47, vitest 7, browser e2e 20/20, native GUI 4/4 | success: Rust 42, installer smoke, native GUI 4/4 |
| OpenDisk | [48329753741](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48329753741) | success: Rust 31, vitest 13, browser e2e 18/18, native GUI 3/3 | success: Rust 30, installer smoke, native GUI 1/1 (real drives; the fixture test is Linux-only) |
| OpenMonitor | [48329753874](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48329753874) | success: Rust 37, vitest 9, browser e2e 26/26, native GUI 2/2 | success: Rust 35, installer smoke, native GUI 2/2 |
| OpenSearch | [48329753725](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48329753725) | success: Rust 38, vitest 10, browser e2e 25/25, native GUI 3/3 | success: Rust 35, installer smoke, native GUI 3/3 |
| OpenRecover | [48329753842](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48329753842) | success: Rust 30, vitest 14, browser e2e 16/16, native GUI 5/5 | success: Rust 30, installer smoke, native GUI 5/5 |
| Registry and OpenUI | [48329753727](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48329753727) | success (registry, dashboard, OpenUI node tests, 28 visual tests) | – |

The Rust numbers add up the "test result" lines of each job, crash tests with `fault-injection` included. They differ between Linux and Windows because some tests exist on only one platform. Every Windows installer smoke log shows one Start-menu entry and one WebView2 child process.

**How the Windows native test came to pass** (same commits, same tests):

| Commit | Windows native GUI | Run IDs |
|---|---|---|
| `229926d` | all 6 failed: WebDriver session not created ("DevToolsActivePort file doesn't exist"), although driver and runtime were both 158.0.4370.45. OpenRecover also failed clippy on Windows (`unused_mut`; fixed). | 48320713548, 48320713606, 48320713493, 48320713444, 48320713498, 48320713811 |
| `ffc318f` | Fix: msedgedriver is driven directly, and the app takes the WebView2 user data folder and browser arguments that the driver passes, only when it runs under WebDriver. **OpenDisk, OpenSearch, OpenHub, OpenRecover passed.** OpenClean failed 2 of 4 tests: a real bug, see D1. OpenMonitor run was superseded. | 48324471600, 48324471577, 48324471746, 48324471957, 48324472073 |
| `ce54e07` | OpenMonitor: Windows failed because the test looked for its own process among the visible rows only (test fixed). Linux browser e2e had an intermittent empty process list (fixed in the app, see D4). | 48324602961 |
| `4ab3528` | **OpenClean, OpenMonitor, OpenSearch, OpenHub, OpenRecover passed on Linux and Windows.** OpenDisk Windows failed because msedgedriver did not answer within 10 s (the start wait is now 30 s and also tries `[::1]`). | 48327662168, 48327662156, 48327662155, 48327662130, 48327662972, 48327662923 |

The Windows native tests check the following through the real WebView2 window:
- OpenHub: setup with a signed test catalogue, install with progress events, and a failing start (a `.sh` file on Windows) recorded as an error.
- OpenClean: analysis, quarantine and restore of a test folder.
- OpenDisk: the real drives of the runner.
- OpenMonitor: CPU samples and the process list.
- OpenSearch: index a folder, search by name, and the watcher picking up a new file.
- OpenRecover: raw device refused (`\\.\PhysicalDrive0`), recovery with hashes, preview, image unchanged.

Installer smoke (NSIS, from the Windows job logs of `8c5eb73`) for each app:
- installed silently into a temporary folder;
- one Start-menu entry;
- the window found by title;
- one or more WebView2 child processes;
- uninstalled, with the program and the Start-menu entry removed.

This is a GitHub runner (Windows Server, Azure VM), not a desktop, and no person has used any app on Windows.

**Other runs:**
- `Registry and OpenUI` (registry validation, dashboard up to date, OpenUI node tests, 28 visual tests): success on `ffc318f` (48324471877) and `0409792` (48325434217).
- Standalone repositories:
  - OpenUI CI passed (48313538926).
  - On their first import, the Linux job passed for OpenHub (48320833424), OpenClean (48320798097), OpenDisk (48320810216), OpenMonitor (48320818520) and OpenSearch (48320828505). Their Windows jobs failed (the WebDriver problem above) or were cancelled.
  - The update runs on 2026-12-09 were **not started by GitHub**: "recent account payments have failed or your spending limit needs to be increased" (for example OpenSearch 48325721161, OpenHub 48325690210). Private repositories use paid Actions minutes, and Windows minutes count double. The public OpenSuite repository is not affected.
  - The standalone code was updated anyway (fast-forward, same commits as OpenSuite `8c5eb73`), and checked locally with typecheck and vitest for OpenClean and OpenMonitor.

### Local test totals (Linux, this session, after the last code change)

| App | Rust unit + integration | of which mock runtime | vitest | browser e2e | native GUI (Linux) |
|---|---|---|---|---|---|
| OpenHub | 58 (+5 fault-injection) | 3 | 10 | 25 | 4 |
| OpenClean | 41 (+4 fault-injection) | 3 | 7 | 20 | 4 |
| OpenDisk | 31 | 2 | 13 | 18 | 3 |
| OpenMonitor | 37 | 2 | 9 | 26 | 2 |
| OpenSearch | 38 | 4 | 10 | 25 | 3 |
| OpenRecover | 30 | 4 | 14 | 16 | 5 |
| OpenUI | – | – | – | 28 visual | – |

Native window check at five sizes (1024×768, 1280×800, 1366×768, 1920×1080, 2560×1440): 25/25 for OpenHub, OpenClean, OpenDisk, OpenMonitor and OpenSearch. It checks that the app rendered, that there is no horizontal scroll and that no control is cut off. Results and contact sheets are in `ecosystem/native-sizes/`. At 2560×1440 without OS scaling the UI is very small; DPI scaling was not tested.

Mistake found by this check: a binary rebuilt by `cargo test` loads the dev-server URL and shows "Could not connect to localhost". The first run of the size check reported "ok" for such a window, so the check now requires the app to have rendered. Native tests must run after `npx tauri build --debug --no-bundle`.

### Benchmarks (cloud VM, 4 vCPU Xeon 2.30 GHz, shared with other jobs; warm cache unless stated)

| App | Measure | Result |
|---|---|---|
| OpenSearch | 100 000 entries: full index / unchanged rescan | 1.43–2.22 s / 0.25–0.27 s (session 2: 0.95 s / 0.23 s; slower because the trigram index is built too) |
| OpenSearch | 100 000: rare two-word search / 1-hit search / regex | 2.15 ms / 1.71 ms / 59.7 ms (session 2: 9.79 ms / – / 59.96 ms) |
| OpenSearch | 1 000 000 entries: full index, selective searches, regex, peak memory | 17.08 s, 1.2–5.1 ms, 853 ms, 365.7 MB |
| OpenSearch | watcher latency, file created → searchable | 405–852 ms |
| OpenMonitor | core sample / process list per call | 0.8 ms / about 3.1 ms; desktop app RSS 563 MB, of which WebKit about 360 MB |
| OpenClean | analysis of 20 000 files (1.6 GB) with duplicates | 706–759 ms |
| OpenRecover | 2 GiB image | 654.5 MiB/s cold, 930.5 MiB/s warm, 12 MiB peak |

Not measured: Windows, macOS, real user folders, spinning disks, cold cache except OpenRecover.

### Audits

The weekly `Dependency audit` workflow runs `cargo audit` and `npm audit` for every app. It is also triggered on lockfile changes. Latest run: 48324471591 on `ffc318f`, success for all six apps, OpenRecover included (earlier: 48320713500 on `229926d`, success). Remaining warnings: RUSTSEC-2026-0543 (chrono unmaintained) and the zbus-related unmaintained crates, both pulled in by Tauri. There are no vulnerabilities.

## G. Safety and security review

Findings 1–9 come from a review by a separate AI agent that had no part in writing the code. It read OpenClean and OpenHub and built reproductions in a scratch folder. It was not a human or external audit. Findings 10–11 were found by the Windows CI runs.

| # | Severity | App | Finding | State |
|---|---|---|---|---|
| 1 | High | OpenClean | Removal after a cross-volume copy followed a folder swapped for a link | Fixed, test |
| 2 | High | OpenClean | Restore recovery discarded the quarantine copy when an empty folder stood at the original place | Fixed, test |
| 3 | Medium | OpenClean | "Keep one copy" bypassed through a second category for the same path | Fixed, test |
| 4 | Medium | OpenClean | Size sums could overflow; a copy could write more than analysed | Fixed (saturating, budget); overflow untestable on ext4 |
| 5 | Medium | OpenHub | First bad source stopped `refresh` | Fixed, test |
| 6 | Medium | OpenHub | Stray file in an app folder locked recovery | Fixed, test |
| 7 | Low | OpenClean | Pipe in a cross-volume copy hangs | Fixed (refused) |
| 8 | Low | OpenClean | Links and placeholders inside folders did not hold the folder back | Fixed, test |
| 9 | Low | OpenHub | `execute` did not re-check the catalogue under the lock | Fixed, test |
| 10 | Medium | OpenClean | Removing several scope entries quickly kept all but one, so more folders were analysed than the user left in the list (found by the Windows native test). Selection still needed confirmation, so nothing was moved unasked. | Fixed, browser e2e test |
| 11 | Low | OpenMonitor | Process sampler on/off calls could arrive out of order, leaving the process list empty | Fixed, vitest |

Areas the reviewer found sound:
- OpenClean: no-overwrite rename, item re-check, durable writes, Pending and Copied recovery, restore never overwrites.
- OpenHub: signature over exact bytes, threshold, rollback and equivocation checks, expiry, resume, HTTPS-only, zip extraction limits, entry-path containment.

Open risks:
- **OpenClean:**
  - a short check-to-rename window remains (no handle-relative rename);
  - folder content is compared by totals, not file by file;
  - the protected-path list has never met a real Windows profile;
  - locked files, antivirus and network drives are untested.

  **Not recommended for real personal files.**
- **OpenHub:**
  - no TUF, so no root rotation;
  - fast-forward attacks are not protected;
  - no published catalogue, key ceremony or code signing;
  - Authenticode status is shown, not enforced.
- **OpenRecover:**
  - refuses raw devices by design;
  - a `kill -9` can leave a `.part` file behind.
- **CI:**
  - msedgedriver is downloaded from Microsoft only when its version differs from the WebView2 runtime, and only after its Microsoft Authenticode signature is checked (`Get-AuthenticodeSignature`);
  - certificate validation is never disabled;
  - no production keys exist in the repositories; test keys are generated per run.

## H. Comparison of sessions 1, 2 and 3

| | Session 1 | Session 2 | Session 3 |
|---|---|---|---|
| Apps with code | OpenHub 0.1 + OpenUI | OpenHub 0.2, OpenSearch, OpenClean, OpenMonitor, OpenDisk (CLI) + OpenUI | the same six, OpenDisk with UI, + OpenRecover |
| Rust, vitest and e2e tests | 60 | 207 | about 490 (Rust 235 + 9 fault-injection, vitest 63, browser e2e 130, native GUI 21, visual 28) |
| Native GUI | none | none (mock runtime only) | 6 apps on Linux and Windows, in CI (21 tests on Linux, 19 on Windows) |
| Windows | never built | tests and unsigned installers on CI | same, plus install/start/uninstall smoke and native GUI tests passing on the runner; Windows storage queries run there |
| Review | none | none | independent agent review, 9 findings fixed; 2 more bugs found by the Windows tests |
| Repositories | OpenSuite only | OpenSuite only | 6 private repositories filled with history |
| CI | 1 workflow, never observed | 14 jobs | 1 workflow per app, weekly audit, visual tests |
| Benchmarks | none | 3 apps | 4 apps, OpenSearch compared with session 2 |

## I. Critical self-assessment

| Priority | Item | State |
|---|---|---|
| P0 | OpenClean data-loss safety | Done for everything found. An outside review is still needed before real use. |
| P0 | OpenHub trust, network, install | Done except TUF and signing |
| P0 | Native verification | Done on Linux and Windows CI runners; no human desktop test |
| P0 | Critical defects | 9 review findings and 2 Windows findings fixed |
| P1 | OpenDisk desktop | Done (Linux and Windows runner) |
| P1 | OpenSearch watcher, trigram, content, benchmark | Done (benchmark on Linux only) |
| P1 | OpenMonitor | Done (no GPU to test) |
| P1 | Shared infrastructure | JS/CSS/CI shared; Rust deliberately not (D7) |
| P1 | OpenUI visual tests | Done, in CI |
| P2 | New apps | 1 of 5 (OpenRecover) |
| P3 | Repository separation | Done for 6, on a non-default branch name; see C |
| P3 | Documentation | READMEs, TESTING, TRUST, BENCHMARK, registry, this report |

Weak points:
1. **Windows is only a CI runner.** All six apps install, start, uninstall and pass their native GUI tests on `windows-latest`. That runner is Windows Server on an Azure VM with an administrator account. Nobody has used an app on a Windows 10/11 desktop, with a normal user account, DPI scaling, antivirus or a real user profile. The installers are unsigned, so SmartScreen will warn.
2. **Self-review.** All code was written by agents and reviewed by an agent. About 28 000 lines were added this session.
3. **Test environment.** All tests run as root in this VM. CI runs as a normal user, and it found three tests that only worked as root or with GNU coreutils. More such assumptions may remain on paths that CI does not cover.
4. **Dev-binary trap.** `cargo test` overwrites the debug app binary with one that needs the dev server. This misled the five-size check once (see F).
5. **Repository default branch.** The new repositories had no commits, so `claude/import-from-opensuite` became their default branch. The owner should create `main` from it after review.
6. **OpenRecover** is image-only and was tested on generated images only.
7. **Name conflicts** (OpenSearch, OpenClean) are not resolved.
8. **Standalone CI stopped.** GitHub no longer starts jobs in the private repositories (Actions spending limit or failed payment). Their code matches OpenSuite `8c5eb73`, but only OpenSuite's public CI verifies it now.

## J. Session 4 assignment

Branch: continue on `claude/ecosystem-foundation`. Do not merge into `main` without the owner's approval. Same rules as before:
- no force-push;
- no change of repository visibility;
- certificate validation never disabled;
- no production keys;
- nothing unverified is executed;
- no invented results;
- mock-runtime tests are never called GUI tests.

**P0 — Windows beyond the CI runner**
1. Keep the six Windows native GUI tests and the installer smoke green in OpenSuite CI. Add the MSI installer to the smoke test (only NSIS is installed now). Keep the Windows screenshots as artifacts.
   - *Accepted when:* six green Windows jobs with run URLs, with MSI and NSIS both installed and removed.
2. Run the installers and native tests as a **standard (non-administrator) user** and with **150 % DPI scaling** on a Windows runner.
   - *Accepted when:* results logged for both; failures fixed or listed.
3. Ask the owner for a human test on a real Windows 10/11 desktop (OpenClean on a test profile only, OpenDisk, OpenMonitor).
   - *Accepted when:* a written result from the owner, or the item stays open; it is never marked done by an agent.
4. Standalone repositories: tell the owner that GitHub stopped starting jobs in the private repositories (spending limit or payment). With the owner, decide whether their CI runs on Linux only, on demand, or after billing is fixed.
   - *Accepted when:* one green run in each standalone repository, or an owner decision written down.

**P0 — OpenClean before any real use**
5. Close the check-to-rename window: handle-relative operations (`openat`/`renameat2` with `RENAME_NOREPLACE` on Linux; `NtSetInformationFile` with a handle on Windows), or document why not.
   - *Accepted when:* a race test that swaps a folder between check and rename fails on the old code and passes on the new.
6. Compare folder contents file by file before removal after a cross-volume copy.
   - *Accepted when:* a test with equal totals but different files.
7. A real Windows user-profile run in a throw-away VM or runner: analysis only, then quarantine plus restore of a synthetic folder.
   - *Accepted when:* the log shows no protected path selected.
8. A human or external review of `openclean-core` (`clean.rs`, `fsx.rs`, `analyze.rs`).
   - *Accepted when:* a review document with findings and fixes.
   - Until then the README keeps "not for real personal files".

**P1 — OpenHub trust**
9. Replace the own catalogue format with TUF metadata through the `tough` crate. Cover root rotation, snapshot, timestamp and fast-forward protection, with tests for each attack in TRUST.md.
   - *Accepted when:* the TRUST.md table has a test per row.
10. A code-signing plan: who holds which key, test certificate in CI only, Authenticode enforced for installs when a publisher is configured.
   - *Accepted when:* written plan plus CI using a throw-away test certificate.

**P1 — Repositories**
11. With the owner's approval, create `main` in the six private repositories from `claude/import-from-opensuite` and make it the default branch.
    - Do not delete the import branch.
    - Decide with the owner whether the incubator copies in OpenSuite are removed, kept as mirrors or kept as the working copy.
    - *Accepted when:* one documented source of truth per app.
12. OpenRecover repository: ask the owner to create it or grant access, then extract it with `ecosystem/tools/extract-app.sh`.
    - *Accepted when:* CI green in the new repository.
13. Resolve the name conflicts for OpenSearch and OpenClean (registry `nameCheck`) and the OpenRecover licence (LICENSE file Apache-2.0, registry proposal GPL-3.0-or-later).

**P2 — New apps (each only with real function and tests, no empty shells)**
14. OpenBackup (A08): versioned, deduplicated, encrypted backups using an audited library (for example restic's format through an existing crate, or age), restore test, interruption test.
15. OpenBench (A05): CPU, memory and disk benchmarks with repeatable results, a fixed method description and result export.
16. OpenPrivacy (D07) or OpenDriver (A06): only if 14–15 are done.
    - *Accepted for each:* Functional prototype with the same test layers as the other apps (unit, integration, browser e2e, mock runtime, native GUI on Linux), own CI workflow, README with limits.

**P2 — Hardware and scale**
17. OpenDisk on real SATA, NVMe and USB drives (Linux and Windows); OpenMonitor with a real GPU; OpenRecover with a real camera card image.
    - *Accepted when:* results with hardware named, or marked as not possible.
18. DPI scaling (125 %, 150 %, 200 %) in the five-size window check, on Linux and Windows.

**P3**
19. Update the registry, DASHBOARD.md and JOURNAL.md, and write the session 4 handover in the same format A–J.
