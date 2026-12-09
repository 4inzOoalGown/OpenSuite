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
- **native GUI**: the real app binary in its own WebKitGTK window, driven through tauri-driver and WebKitWebDriver under Xvfb on Linux.

**On Windows the native GUI tests do not pass yet; see F and I.**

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
3. **Native GUI tests (P0).** Every desktop app (six) has a WebDriver test that drives its real window on Linux (WebKitGTK, Xvfb). They pass locally and in CI on Linux.

   A separate check ran all apps at five window sizes. A Windows installer smoke script is written (silent install, start, WebView2 child process, screenshot, uninstall). **Not done on Windows:**
   - the Windows WebDriver session fails with "DevToolsActivePort file doesn't exist";
   - the installer smoke step had not been reached in any CI run when this report was written (see F).
4. **OpenDisk:**
   - desktop app;
   - Windows storage queries through documented IOCTLs (type-checked; never run on Windows).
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
- No Windows desktop test by a person; the Windows WebDriver test is not passing.
- No code signing.
- No shared Rust crate. This was decided against (see D7).
- OpenBackup, OpenBench, OpenPrivacy and OpenDriver were not started.
- 53 of the 59 projects are still "Not started".

## B. Status of all 59 projects

Stages: Not started / Implementation in progress / Functional prototype / Alpha / Beta. "Not started" means that no code exists.

@@STATUS_TABLE@@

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

@@REPO_STATUS@@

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
| **Fix found by the Windows native test** | Removing several folders from a scope list in quick succession kept all but the last one, because each removal started from the same old list. On Windows the cache list has four default entries, so the test analysed real shader caches of the runner. Scope lists are now changed with functional updates. | Browser e2e `several entries removed in one go are all removed` fails on the old code. |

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

Counts: Rust 31, mock runtime 2, vitest 13, browser e2e 18, native GUI 3 (Linux fixture and real system).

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

Not verified: watcher on Windows (ReadDirectoryChangesW) and macOS; cold cache. The name still conflicts with Amazon OpenSearch.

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

Tests (all Linux): Rust 30 (incl. mock runtime 4), vitest 14, browser e2e 16, native GUI 5.

Benchmark: release CLI, generated 2 GiB image, same virtio disk, every output file fsynced.

| Run | Time | Speed | Peak memory |
|---|---|---|---|
| Cold (`drop_caches` inside the VM; the host may still cache the disk) | 3.1 s | 654.5 MiB/s | 12 MiB |
| Warm | 2.2 s | 930.5 MiB/s | 12 MiB |

256 files were found (224 complete, 32 truncated), exactly the files placed in the image.

Not verified:
- Windows;
- real camera images or disk images;
- the hard-link fallback;
- a non-writable output folder (tests run as root);
- ZIP64.

Fragmentation is detected structurally only. A gap that keeps the structure valid (zeros in JPEG scan data, any gap in BMP pixels or WAV samples) is still reported complete.

### E2. Not started, on purpose

OpenBackup, OpenBench, OpenPrivacy and OpenDriver were not started. The assignment says to avoid empty apps, and the P0/P1 work and the review fixes took priority.

## F. Builds, tests and benchmarks

@@CI_SECTION@@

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

The weekly `Dependency audit` workflow runs `cargo audit` and `npm audit` for every app. It is also triggered on lockfile changes. @@AUDIT@@ Remaining warnings: RUSTSEC-2026-0543 (chrono unmaintained) and the zbus-related unmaintained crates, both pulled in by Tauri. There are no vulnerabilities.

## G. Safety and security review

The review was done by a separate AI agent that had no part in writing the code. It read OpenClean and OpenHub and built reproductions in a scratch folder. It was not a human or external audit.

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
| Native GUI | none | none (mock runtime only) | 6 apps on Linux, in CI; Windows not passing |
| Windows | never built | tests and unsigned installers on CI | same, plus Start menu, Windows storage queries and an installer smoke script (see F for results) |
| Review | none | none | independent agent review, 9 findings fixed |
| Repositories | OpenSuite only | OpenSuite only | 6 private repositories filled with history |
| CI | 1 workflow, never observed | 14 jobs | 1 workflow per app, weekly audit, visual tests |
| Benchmarks | none | 3 apps | 4 apps, OpenSearch compared with session 2 |

## I. Critical self-assessment

| Priority | Item | State |
|---|---|---|
| P0 | OpenClean data-loss safety | Done for everything found. An outside review is still needed before real use. |
| P0 | OpenHub trust, network, install | Done except TUF and signing |
| P0 | Native verification | **Linux: done. Windows: not passing.** |
| P0 | Critical defects | 9 review findings fixed |
| P1 | OpenDisk desktop | Done (Linux verified, Windows type-checked) |
| P1 | OpenSearch watcher, trigram, content, benchmark | Done (Linux) |
| P1 | OpenMonitor | Done (no GPU to test) |
| P1 | Shared infrastructure | JS/CSS/CI shared; Rust deliberately not (D7) |
| P1 | OpenUI visual tests | Done, in CI |
| P2 | New apps | 1 of 5 (OpenRecover) |
| P3 | Repository separation | Done for 6, on a non-default branch name; see C |
| P3 | Documentation | READMEs, TESTING, TRUST, BENCHMARK, registry, this report |

Weak points:
1. **Windows GUI.** No app window was ever driven on Windows, and nobody has started an installer on a real desktop. Two attempts to make the WebDriver session start on CI failed. The first used the runner's driver as is. The second checked that the driver and WebView2 versions match; they do (158.0.4370.45). The third attempt is pushed (see F). It drives msedgedriver directly with a verbose log, and on Windows, only under WebDriver, the app uses the user data folder and browser arguments that the driver asks for.
2. **Self-review.** All code was written by agents and reviewed by an agent. About 28 000 lines were added this session.
3. **Test environment.** All tests run as root in this VM. CI runs as a normal user, and it found three tests that only worked as root or with GNU coreutils. More such assumptions may remain on paths that CI does not cover.
4. **Dev-binary trap.** `cargo test` overwrites the debug app binary with one that needs the dev server. This misled the five-size check once (see F).
5. **Repository default branch.** The new repositories had no commits, so `claude/import-from-opensuite` became their default branch. The owner should create `main` from it after review.
6. **OpenRecover** is image-only and was tested on generated images only.
7. **Name conflicts** (OpenSearch, OpenClean) are not resolved.

## J. Session 4 assignment

@@SESSION4@@
