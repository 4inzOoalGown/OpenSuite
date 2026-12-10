# Ecosystem dashboard

Generated from [registry.json](registry.json) by `node ecosystem/tools/registry.mjs render`. Last registry update: 2026-12-09. Do not edit by hand.

| Stage | Projects |
|---|---|
| Not started | 24 |
| Functional prototype | 39 |
| Alpha | 1 |
| Beta | 1 |
| **Total** | **65** |

Repositories that exist: 41. Names with a potential conflict to resolve before public release: 37.

## System software and Windows utilities

| ID | Project | Phase | Stage | Version | Stack | Licence | Build | Tests | Repository | Next milestone |
|---|---|---|---|---|---|---|---|---|---|---|
| A01 | OpenRecover | 3 | Functional prototype | 0.1.0 | Rust core + CLI + Tauri 2 (React/TS UI); works on disk image files only (raw devices refused): signature carving, MBR/GPT, FAT and NTFS listing | Apache-2.0 (proposed) | Linux and Windows in GitHub Actions; unsigned MSI/NSIS. CI run 48403408674 on bf8edd7 (success). Windows: built, tested and installer-smoke-tested (NSIS and MSI install, start, uninstall) on the GitHub windows-latest runner only; never on physical hardware, not at 125-200 % scaling; per-user install, start and uninstall as a standard (non-administrator) user passed on the runner in full regression run 48407692138. | Linux: rust 44, vitest 17, browser e2e 21, native GUI 6; Windows runner: rust 44, vitest 17, native GUI 6 (Rust counts include mock-runtime tests, which are not GUI tests). CI run 48403408674 on bf8edd7 (success). | [repo](https://github.com/4inzOoalGown/OpenRecover) | Test with real camera cards and disk images; Windows run |
| A02 | OpenDisk | 2 | Functional prototype | 0.1.0 | Rust core + CLI (sysinfo, Linux sysfs, smartctl JSON, NVMe log, WMI storage classes) + Tauri 2 (React/TS UI, OpenUI) | Apache-2.0 (proposed) | Linux and Windows in GitHub Actions; unsigned MSI/NSIS. CI run 48403408532 on bf8edd7 (success). Windows: built, tested and installer-smoke-tested (NSIS and MSI install, start, uninstall) on the GitHub windows-latest runner only; never on physical hardware, not at 125-200 % scaling; per-user install, start and uninstall as a standard (non-administrator) user passed on the runner in full regression run 48407692138. | Linux: rust 44, vitest 17, browser e2e 26, native GUI 5; Windows runner: rust 42, vitest 17, native GUI 2 (Rust counts include mock-runtime tests, which are not GUI tests). CI run 48403408532 on bf8edd7 (success). | [repo](https://github.com/4inzOoalGown/OpenDisk) | Run on real Windows and Linux hardware with SATA/NVMe/USB drives and smartctl installed |
| A03 | OpenClean ⚠ | 2 | Functional prototype | 0.1.0 | Rust + Tauri 2 (React/TS UI) | Apache-2.0 (proposed) | Linux and Windows in GitHub Actions; unsigned MSI/NSIS. CI run 48403408698 on bf8edd7 (success). Windows: built, tested and installer-smoke-tested (NSIS and MSI install, start, uninstall) on the GitHub windows-latest runner only; never on physical hardware, not at 125-200 % scaling; per-user install, start and uninstall as a standard (non-administrator) user passed on the runner in full regression run 48407692138. | Linux: rust 72, vitest 10, browser e2e 21, native GUI 5; Windows runner: rust 66, vitest 10, native GUI 5 (Rust counts include mock-runtime tests, which are not GUI tests). CI run 48403408698 on bf8edd7 (success). | [repo](https://github.com/4inzOoalGown/OpenClean) | Human or external safety review; Windows desktop test with a real profile, real antivirus and locked files |
| A04 | OpenMonitor | 3 | Functional prototype | 0.1.0 | Rust core + CLI (sysinfo) + Tauri 2 (React/TS UI); no kernel drivers | Apache-2.0 (proposed) | Linux and Windows in GitHub Actions; unsigned MSI/NSIS. CI run 48403408593 on bf8edd7 (success). Windows: built, tested and installer-smoke-tested (NSIS and MSI install, start, uninstall) on the GitHub windows-latest runner only; never on physical hardware, not at 125-200 % scaling; per-user install, start and uninstall as a standard (non-administrator) user passed on the runner in full regression run 48407692138. | Linux: rust 45, vitest 12, browser e2e 28, native GUI 3; Windows runner: rust 43, vitest 12, native GUI 3 (Rust counts include mock-runtime tests, which are not GUI tests). CI run 48403408593 on bf8edd7 (success). | [repo](https://github.com/4inzOoalGown/OpenMonitor) | Measure on real hardware with a GPU and on Windows |
| A05 | OpenBench ⚠ | 3 | Functional prototype | 0.1.0 | Rust core + CLI + Tauri 2 (React/TS UI, OpenUI) | Apache-2.0 (proposed) | Linux and Windows in GitHub Actions; unsigned MSI/NSIS. CI run 48403408570 on bf8edd7 (success). Windows: built, tested and installer-smoke-tested (NSIS and MSI install, start, uninstall) on the GitHub windows-latest runner only; never on physical hardware, not at 125-200 % scaling; per-user install, start and uninstall as a standard (non-administrator) user passed on the runner in full regression run 48407692138. | Session 5 Linux local: rust 48 (incl. 4 mock-runtime, not GUI tests), vitest 13, browser e2e 20 (3 consecutive runs after a test-timing fix), native GUI 5 (2 runs). Earlier CI: Linux: rust 42, vitest 13, browser e2e 19, native GUI 5; Windows runner: rust 41, vitest 13, native GUI 5 (Rust counts include mock-runtime tests, which are not GUI tests). CI run 48403408570 on bf8edd7 (success). | [repo](https://github.com/4inzOoalGown/OpenBench) | Measure on physical Windows/Linux machines; tighten the comparison rule |
| A06 | OpenDriver | 3 | Functional prototype | 0.1.0 | Rust core + CLI + Tauri 2 (React/TS UI, OpenUI); read-only WMI/registry | Apache-2.0 (proposed) | Linux and Windows in GitHub Actions; unsigned MSI/NSIS. CI run 48407678717 on ed5adf4 (success). Windows: built, tested and installer-smoke-tested (NSIS and MSI install, start, uninstall) on the GitHub windows-latest runner only; never on physical hardware, not at 125-200 % scaling; per-user install, start and uninstall as a standard (non-administrator) user passed on the runner in full regression run 48407692138. | Session 5 Linux local: rust 15 (incl. 3 mock-runtime, not GUI tests), vitest 9, browser e2e 11 (2 runs), native GUI 5 (2 runs). Earlier CI: Linux: rust 13, vitest 8, browser e2e 11, native GUI 5; Windows runner: rust 12, vitest 8, native GUI 5 (Rust counts include mock-runtime tests, which are not GUI tests). CI run 48407678717 on ed5adf4 (success). | [repo](https://github.com/4inzOoalGown/OpenDriver) | Run on real PCs with problem devices; design a safe, signed update-suggestion flow |
| A07 | OpenSearch ⚠ | 2 | Functional prototype | 0.1.0 | Rust core (SQLite index, portable walker) + CLI + Tauri 2 (React/TS UI) | Apache-2.0 (proposed) | Linux and Windows in GitHub Actions; unsigned MSI/NSIS. CI run 48403408645 on bf8edd7 (success). Windows: built, tested and installer-smoke-tested (NSIS and MSI install, start, uninstall) on the GitHub windows-latest runner only; never on physical hardware, not at 125-200 % scaling; per-user install, start and uninstall as a standard (non-administrator) user passed on the runner in full regression run 48407692138. | Linux: rust 38, vitest 10, browser e2e 25, native GUI 3; Windows runner: rust 35, vitest 10, native GUI 3 (Rust counts include mock-runtime tests, which are not GUI tests). CI run 48403408645 on bf8edd7 (success). | [repo](https://github.com/4inzOoalGown/OpenSearch) | Watcher on Windows and macOS; NTFS MFT/USN reader; new name |
| A08 | OpenBackup | 3 | Functional prototype | 0.1.0 | Rust core + CLI + Tauri 2 (React/TS UI, OpenUI) | Apache-2.0 (proposed) | Linux and Windows in GitHub Actions; unsigned MSI/NSIS. CI run 48403408608 on bf8edd7 (success). Windows: built, tested and installer-smoke-tested (NSIS and MSI install, start, uninstall) on the GitHub windows-latest runner only; never on physical hardware, not at 125-200 % scaling; per-user install, start and uninstall as a standard (non-administrator) user passed on the runner in full regression run 48407692138. | Linux: rust 40, vitest 11, browser e2e 20, native GUI 6; Windows runner: rust 38, vitest 11, native GUI 6 (Rust counts include mock-runtime tests, which are not GUI tests). CI run 48403408608 on bf8edd7 (success). | [repo](https://github.com/4inzOoalGown/OpenBackup) | Independent review of FORMAT.md and the key handling; scheduled backups; Windows run on real hardware |
| A09 | OpenBoot ⚠ | 3 | Not started | – | Rust (device prep) + GRUB2 bootloader; VM test harness (QEMU/OVMF) | GPL-3.0-or-later (proposed) | none | none | not found | – |
| A10 | OpenDeploy | 3 | Not started | – | C#/.NET 8 + Avalonia; winget, DISM, unattend.xml | Apache-2.0 (proposed) | none | none | not found | – |
| X04 | OpenVM ⚠ | 3 | Functional prototype | 0.1.0 | Tauri 2 + React/TS; drives QEMU/KVM/WHPX and Hyper-V | MIT OR Apache-2.0 | GitHub Actions | vitest + Rust tests (per repo) | [repo](https://github.com/4inzOoalGown/OpenVM) | See its STATUS.md |

## Professional applications

| ID | Project | Phase | Stage | Version | Stack | Licence | Build | Tests | Repository | Next milestone |
|---|---|---|---|---|---|---|---|---|---|---|
| B01 | OpenCAD ⚠ | 9 | Not started | – | C++20 + Open CASCADE (LGPL-2.1 with exception) + Qt 6 | LGPL-2.1-or-later (proposed) | none | none | not found | – |
| B02 | OpenServer ⚠ | 9 | Not started | – | Go (privileged agent + API) + React/TS web UI; SQLite | AGPL-3.0-or-later (proposed) | none | none | not found | – |
| B03 | OpenPhoto ⚠ | 9 | Functional prototype | 0.1.0 | Rust core + CLI + Tauri 2 (React/TS UI, OpenUI); SQLite catalogue, CPU pipeline with rayon in linear light, kamadak-exif, image/png/tiff/jpeg encoders, rawler 0.8 (LGPL-2.1, optional cargo feature 'raw', on by default) | GPL-3.0-or-later (proposed) | Linux local build and tests (session 5); CI pending | Linux local: rust 49 (13 unit, 20 pipeline, 2 raw, 9 service, 2 CLI, 3 Tauri mock-runtime, not GUI tests; core also passes without the raw feature), vitest 21, browser e2e 17 (2 consecutive runs), native GUI 5 (2 consecutive runs); originals checked byte-identical after import, edit, export and XMP. Benchmark 6000x4000 synthetic, release, shared VM: preview 175-280 ms, full-size typical edit 2.4-3.0 s | [repo](https://github.com/4inzOoalGown/OpenPhoto) | Licence decision for the RAW decoder (rawler LGPL-2.1, statically linked, optional); Windows CI; tests with real camera files |
| B04 | OpenStudio ⚠ | 9 | Not started | – | C++20 + FFmpeg (LGPL build) + Qt 6 | GPL-3.0-or-later (proposed) | none | none | not found | – |
| B05 | OpenScan ⚠ | 9 | Not started | – | C++/Python; COLMAP + OpenMVS (already bundled in OpenSuite desktop build) | GPL-3.0-or-later (proposed) | none | none | not found | – |

## Electrical engineering and BIM

| ID | Project | Phase | Stage | Version | Stack | Licence | Build | Tests | Repository | Next milestone |
|---|---|---|---|---|---|---|---|---|---|---|
| C01 | OpenElec ⚠ | 5 | Not started | – | TypeScript + Canvas/WebGL 2D CAD core, Tauri shell; shared engineering data packages | GPL-3.0-or-later (proposed) | none | none | not found | – |
| C02 | OpenLux | 5 | Alpha | 0.6.0 | Electron + React/TS (existing OPENLUX repo) | GPL-3.0-or-later | see repository | calculation core tests (per its README, not re-run here) | [repo](https://github.com/4inzOoalGown/OPENLUX) | Share OpenUI tokens; publish via OpenHub |
| C03 | OpenBIM ⚠ | 5 | Functional prototype | 0.1.0 | Rust core + CLI + Tauri 2 (React/TS UI, three.js viewer, OpenUI); own STEP/IFC parser (IFC2x3, IFC4); BCF 2.1/3.0 zip+XML | MPL-2.0 (proposed) | Linux local build and tests (session 5); CI pending | Linux local: rust 36 (incl. 2 mock-runtime, not GUI tests), vitest 15, browser e2e 20 (2 consecutive runs), native GUI 6; synthetic IFC fixtures only | [repo](https://github.com/4inzOoalGown/OpenBIM) | Test with exported models from real authoring tools and BCF round trips with another tool; Windows CI run; parser fuzzing |
| C04 | OpenSchema | 5 | Functional prototype | 0.1.0 | Rust core + CLI + Tauri 2 (React/TS SVG editor, OpenUI); versioned JSON project file; own PDF and DXF R12 writers | GPL-3.0-or-later (proposed) | Linux local build and tests (session 5); CI pending | Linux local: rust 31 (incl. 4 mock-runtime, not GUI tests; ezdxf/pdftotext checks only where the tools exist), vitest 19, browser e2e 15 (2 consecutive runs), native GUI 6 | [repo](https://github.com/4inzOoalGown/OpenSchema) | Open exported PDF/DXF in CAD tools; review by an electrical engineer; Windows CI run |
| C05 | OpenCalc ⚠ | 2 | Functional prototype | 0.1.0 | Rust core + CLI + Tauri 2 (React/TS UI, OpenUI) | Apache-2.0 (proposed) | Linux and Windows in GitHub Actions; unsigned MSI/NSIS. CI run 48403408491 on bf8edd7 (success). Windows: built, tested and installer-smoke-tested (NSIS and MSI install, start, uninstall) on the GitHub windows-latest runner only; never on physical hardware, not at 125-200 % scaling; per-user install, start and uninstall as a standard (non-administrator) user passed on the runner in full regression run 48407692138. | Session 5 Linux local: rust 65 (incl. 3 mock-runtime, not GUI tests), vitest 16, browser e2e 27 (2 runs), native GUI 6 (2 runs). Earlier CI: Linux: rust 64, vitest 16, browser e2e 27, native GUI 6; Windows runner: rust 64, vitest 16, native GUI 6 (Rust counts include mock-runtime tests, which are not GUI tests). CI run 48403408491 on bf8edd7 (success). | [repo](https://github.com/4inzOoalGown/OpenCalc) | Review by a qualified person; decide how standards tables can be licensed |
| C06 | OpenCable ⚠ | 5 | Functional prototype | 0.1.0 | Rust core + CLI + Tauri 2 (React/TS SVG plan, OpenUI); versioned JSON project file; own XLSX writer/reader; IFC4 STEP export and import | GPL-3.0-or-later (proposed) | Linux local build and tests (session 5); CI pending | Linux local: rust 38 (incl. 2 mock-runtime, not GUI tests), vitest 14, browser e2e 16 (2 consecutive runs), native GUI 6 | [repo](https://github.com/4inzOoalGown/OpenCable) | Incremental rerouting; IFC round trip with a real BIM tool; Windows CI run |
| C07 | OpenPanel ⚠ | 5 | Not started | – | TypeScript + three.js + Tauri; STEP export via occt | GPL-3.0-or-later (proposed) | none | none | not found | – |
| C08 | OpenKNX ⚠ | 5 | Not started | – | TypeScript (KNXnet/IP) + Tauri | GPL-3.0-or-later (proposed) | none | none | not found | – |
| C09 | OpenTender ⚠ | 5 | Not started | – | TypeScript + SQLite + Tauri | AGPL-3.0-or-later (proposed) | none | none | not found | – |
| C10 | OpenPCB | 5 | Not started | – | Evaluate KiCad integration (GPL-3.0) vs. own Rust core; Gerber via gerber-types | GPL-3.0-or-later (proposed) | none | none | not found | – |

## Networking and privacy

| ID | Project | Phase | Stage | Version | Stack | Licence | Build | Tests | Repository | Next milestone |
|---|---|---|---|---|---|---|---|---|---|---|
| D01 | OpenDNS ⚠ | 4 | Functional prototype | 0.1.0 | Rust core + CLI + Tauri 2 (React/TS UI, OpenUI); hickory-proto; rustls (ring) for DoT/DoH upstreams; reqwest for list updates; SQLite log and statistics | AGPL-3.0-or-later (proposed) | Linux local build and tests (session 5); CI pending | Linux local: rust 59 (unit 27, integration 26, CLI 4, mock-runtime 2 - not GUI tests), vitest 11, browser e2e 13, native GUI 4 | [repo](https://github.com/4inzOoalGown/OpenDNS) | Pick a new name; Windows CI run; test on a real LAN |
| D04 | OpenSync ⚠ | 4 | Functional prototype | 0.1.0 | Rust core + CLI + Tauri 2 (React/TS UI, OpenUI); QUIC (quinn) + rustls TLS 1.3 with pinned Ed25519 device certificates; BLAKE3 blocks | MPL-2.0 (proposed) | Linux local build and tests (session 5); CI pending | Linux local: rust 29 (incl. 2 mock-runtime, not GUI tests; 11 multi-peer loopback tests), fault injection 3, vitest 10, browser e2e 14, native GUI 4 | [repo](https://github.com/4inzOoalGown/OpenSync) | Windows CI run; sync between two real machines; file watching |
| D05 | OpenTransfer | 4 | Functional prototype | 0.1.0 | Rust core + CLI + Tauri 2 (React/TS UI, OpenUI); QUIC (quinn) + rustls TLS 1.3 with pinned Ed25519 keys; BLAKE3 | Apache-2.0 (proposed) | Linux local build and tests (session 5); CI pending | Linux local: rust 25 (incl. 2 mock-runtime, not GUI tests), fault injection 6, vitest 13, browser e2e 11, native GUI 3 | [repo](https://github.com/4inzOoalGown/OpenTransfer) | Windows CI run; test on two real machines; relay option |
| D06 | OpenNet | 4 | Functional prototype | 0.1.0 | Rust core + CLI + Tauri 2 (React/TS UI, OpenUI); SQLite history; hickory-proto (DNS messages); snmp2 (read-only SNMP) | Apache-2.0 (proposed) | Linux local build and tests (session 5); CI pending | Linux local: rust 39 (unit 21, integration 13, CLI 3, mock-runtime 2 - not GUI tests), vitest 10, browser e2e 17, native GUI 8; all on 127.0.0.1, ICMP path not run (unprivileged ICMP blocked in the container) | [repo](https://github.com/4inzOoalGown/OpenNet) | Windows CI run; tests on a real authorised LAN; ICMP path verification |
| X02 | OpenMesh ⚠ | 4 | Functional prototype | 0.1.0 | Rust (libp2p 0.57) + Tauri 2 + React/TS | MIT OR Apache-2.0 | GitHub Actions (ci.yml, windows.yml) | Rust suite + browser E2E (per its README) | [repo](https://github.com/4inzOoalGown/OpenMesh) | See its STATUS.md |
| X05 | OpenDesk ⚠ | 6 | Functional prototype | 0.1.0 | Rust (QUIC, SPAKE2) + Tauri + React | Apache-2.0 | GitHub Actions (ci.yml, release.yml) | unit + 2 browser E2E (per its STATUS.md) | [repo](https://github.com/4inzOoalGown/OpenDesk) | See its STATUS.md |

## Security and privacy

| ID | Project | Phase | Stage | Version | Stack | Licence | Build | Tests | Repository | Next milestone |
|---|---|---|---|---|---|---|---|---|---|---|
| D02 | OpenVault | 4 | Functional prototype | 0.1.0 | Rust core + CLI + Tauri 2 (React/TS UI, OpenUI); Argon2id + XChaCha20-Poly1305 (RustCrypto), zeroize; single encrypted vault file with documented versioned format | GPL-3.0-or-later (proposed) | Linux local build and tests (session 5); CI pending | Linux local: rust 64 (incl. 5 fault-injection save tests and 3 mock-runtime, not GUI tests), vitest 14, browser e2e 16 (3 consecutive runs), native GUI 6 | [repo](https://github.com/4inzOoalGown/OpenVault) | External security review of the file format and lock handling; Windows CI run; KDBX import decision |
| D03 | OpenWall ⚠ | 4 | Not started | – | C#/.NET 8 + Avalonia; Windows Filtering Platform / INetFwPolicy2 COM API | GPL-3.0-or-later (proposed) | none | none | not found | – |
| D07 | OpenPrivacy ⚠ | 2 | Functional prototype | 0.1.0 | Rust core + CLI + Tauri 2 (React/TS UI, OpenUI); read-only WMI/registry | Apache-2.0 (proposed) | Linux and Windows in GitHub Actions; unsigned MSI/NSIS. CI run 48403408636 on bf8edd7 (success). Windows: built, tested and installer-smoke-tested (NSIS and MSI install, start, uninstall) on the GitHub windows-latest runner only; never on physical hardware, not at 125-200 % scaling; per-user install, start and uninstall as a standard (non-administrator) user passed on the runner in full regression run 48407692138. | Linux: rust 24, vitest 8, browser e2e 11, native GUI 5; Windows runner: rust 25, vitest 8, native GUI 5 (Rust counts include mock-runtime tests, which are not GUI tests). CI run 48403408636 on bf8edd7 (success). | [repo](https://github.com/4inzOoalGown/OpenPrivacy) | Check against a real Windows 11 desktop with known settings |
| D08 | OpenSandbox | 3 | Not started | – | C#/.NET 8; Windows Sandbox (.wsb), Hyper-V/OpenVM integration | Apache-2.0 (proposed) | none | none | not found | – |
| D09 | OpenAudit ⚠ | 4 | Functional prototype | 0.1.0 | Rust core + CLI + Tauri 2 (React/TS UI, OpenUI); checks and baselines as JSON data; offline OSV/RustSec advisory import | Apache-2.0 (proposed) | Linux local build and tests (session 5); CI pending | Linux local: rust 46 (incl. 2 Tauri mock-runtime, not GUI tests), vitest 14, browser e2e 12 (2 consecutive runs), native GUI 4; clippy also for the Windows and macOS targets | [repo](https://github.com/4inzOoalGown/OpenAudit) | Windows CI run and a manual run on a real Windows PC; localised Windows parsing; macOS decision |
| X03 | OpenShield | 4 | Functional prototype | – | Rust + Tauri 2 + React/TS; privileged Windows service | Apache-2.0 | GitHub Actions (ci.yml, release.yml) | per its STATUS.md | [repo](https://github.com/4inzOoalGown/OpenShield) | See its STATUS.md |
| X06 | OpenNull | 4 | Functional prototype | 0.1.0 | Electron (Chromium) + React/TS monorepo | – | see repository | 133 automated tests (per its README) | [repo](https://github.com/4inzOoalGown/OpenNull) | See its README |

## Gaming

| ID | Project | Phase | Stage | Version | Stack | Licence | Build | Tests | Repository | Next milestone |
|---|---|---|---|---|---|---|---|---|---|---|
| E01 | OpenLauncher | 6 | Functional prototype | 0.1.0 | Rust core + CLI + Tauri 2 (React/TS UI, OpenUI) | Apache-2.0 (proposed) | Linux and Windows in GitHub Actions; unsigned MSI/NSIS. CI run 48403408550 on bf8edd7 (success). Windows: built, tested and installer-smoke-tested (NSIS and MSI install, start, uninstall) on the GitHub windows-latest runner only; never on physical hardware, not at 125-200 % scaling; per-user install, start and uninstall as a standard (non-administrator) user passed on the runner in full regression run 48407692138. | Session 5 Linux local: rust 38 (incl. 3 mock-runtime, not GUI tests), vitest 10, browser e2e 16 (2 runs), native GUI 5 (2 runs). Earlier CI: Linux: rust 32, vitest 10, browser e2e 15, native GUI 5; Windows runner: rust 32, vitest 10, native GUI 5 (Rust counts include mock-runtime tests, which are not GUI tests). CI run 48403408550 on bf8edd7 (success). | [repo](https://github.com/4inzOoalGown/OpenLauncher) | Verify against real Steam/Epic/GOG installs on Windows |
| E02 | OpenFPS | 6 | Functional prototype | 0.1.0 | Rust core + CLI + Tauri 2 (React/TS UI, OpenUI); sysinfo; NVML loaded at run time, amdgpu/i915 sysfs, DXGI/PDH; SQLite runs | Apache-2.0 (proposed) | Linux local build and tests (session 5); CI pending | Linux local: rust 60 (incl. 4 mock-runtime, not GUI tests), vitest 15, browser e2e 19, native GUI 6; synthetic frame data only | [repo](https://github.com/4inzOoalGown/OpenFPS) | Windows CI run; test with PresentMon and a real game on Windows hardware |
| E03 | OpenReplay ⚠ | 6 | Not started | – | C++ + libobs (GPL-2.0) or Windows Graphics Capture + Media Foundation | GPL-2.0-or-later (proposed) | none | none | not found | – |
| E04 | OpenHost | 6 | Not started | – | Go agent + React/TS web UI; Docker, SteamCMD | AGPL-3.0-or-later (proposed) | none | none | not found | – |
| E05 | OpenMod ⚠ | 6 | Not started | – | Rust + Tauri 2 (React/TS UI) | GPL-3.0-or-later (proposed) | none | none | not found | – |
| E06 | OpenEngine | 6 | Not started | – | Rust (wgpu, rapier, kira) or C++; 2D first | MIT OR Apache-2.0 (proposed) | none | none | not found | – |
| E07 | OpenAsset ⚠ | 2 | Functional prototype | 0.1.0 | Rust core + CLI + Tauri 2 (React/TS UI, OpenUI); SQLite/FTS5 catalogue, BLAKE3 | Apache-2.0 (proposed) | Linux local build and tests (session 5); CI pending | Linux local: rust 30 (incl. 1 mock-runtime, not a GUI test), vitest 19, browser e2e 15, native GUI 7 | [repo](https://github.com/4inzOoalGown/OpenAsset) | Windows CI run; XMP sidecars; rename tracking |
| E08 | OpenVoice ⚠ | 6 | Not started | – | Go/Rust SFU (LiveKit or mediasoup evaluation) + WebRTC client | AGPL-3.0-or-later (proposed) | none | none | not found | – |

## Artificial intelligence

| ID | Project | Phase | Stage | Version | Stack | Licence | Build | Tests | Repository | Next milestone |
|---|---|---|---|---|---|---|---|---|---|---|
| F01 | OpenAIHub ⚠ | 7 | Not started | – | Rust + Tauri 2 (React/TS UI); keys in OS keychain | Apache-2.0 (proposed) | none | none | not found | – |
| F02 | OpenAgent | 7 | Not started | – | Rust + Tauri; tool permission broker, action log | Apache-2.0 (proposed) | none | none | not found | – |
| F03 | OpenCode ⚠ | 7 | Not started | – | Fork/extend Code-OSS (MIT) or Tauri + Monaco + LSP | MIT (proposed) | none | none | not found | – |
| F04 | OpenOCR ⚠ | 2 | Functional prototype | 0.1.0 | Rust core + CLI + Tauri 2 (React/TS UI, OpenUI); Tesseract (external, user-installed) via hOCR; lopdf | Apache-2.0 (proposed) | Linux local build and tests (session 5) with Tesseract 5.3.4; CI pending (Windows installs Tesseract via the predefined tesseract dependency) | Linux local: rust 48 (incl. 3 mock-runtime, not GUI tests; 8 real-Tesseract integration tests), vitest 12, browser e2e 17, native GUI 6. Accuracy on 11 generated fixtures (not real scans): CER 0-0.0057 except noisy page 0.0397 | [repo](https://github.com/4inzOoalGown/OpenOCR) | Windows CI run with Tesseract; real scan test set; vector PDF rendering |
| F05 | OpenLearn ⚠ | 2 | Functional prototype | 0.1.0 | Rust core + CLI + Tauri 2 (React/TS UI, OpenUI) + SQLite | Apache-2.0 (proposed) | Session 5 changes: Linux local build and tests; CI pending. Earlier: CI run 48403408477 on bf8edd7 (success); Windows built and installer-smoke-tested on the GitHub windows-latest runner only. | Linux local (session 5): rust 37 (incl. 2 Tauri mock-runtime, not GUI tests) plus 9 fault-injection kill/resume tests, vitest 24, browser e2e 24 (2 consecutive runs), native GUI 7 (3 consecutive runs by the lead, 8 by the agent). Windows: CI pending | [repo](https://github.com/4inzOoalGown/OpenLearn) | Windows CI run of the exam persistence; teacher-reviewed question sets; fuzzing of the PDF import |
| F06 | OpenTranslate | 7 | Functional prototype | 0.1.0 | Rust core + CLI + Tauri 2 (React/TS UI, OpenUI); SQLite (translation memory, glossary, history), ureq + rustls with platform certificate verification, keyring; no bundled machine-translation model | MPL-2.0 (proposed) | Linux local build and tests (session 5); CI pending | Linux local: rust 46 (31 unit, 4 engine tests against loopback fakes, 8 service, 1 CLI, 2 Tauri mock-runtime, not GUI tests), vitest 11, browser e2e 19 (2 consecutive runs), native GUI 6 (2 consecutive runs). Agent benchmark (synthetic, release, shared VM): 2,000-paragraph Markdown against a 5,000-unit TM in 4.5-7.2 s | [repo](https://github.com/4inzOoalGown/OpenTranslate) | Windows CI; owner decision on the licence and on a local machine-translation engine; tests with a real local LibreTranslate |
| F07 | OpenVoiceAI | 7 | Not started | – | C++/Rust; whisper.cpp (MIT), Piper TTS (MIT) | MIT (proposed) | none | none | not found | – |
| F08 | OpenIndex | 7 | Functional prototype | 0.1.0 | Rust core + CLI + Tauri 2 (React/TS UI, OpenUI); SQLite FTS5 (BM25, EN/DE stemming), lexical character n-gram vectors (not neural); lopdf, zip + quick-xml extractors; optional OpenAI-compatible endpoint via ureq/rustls | Apache-2.0 (proposed) | Linux local build and tests (session 5); CI pending | Linux local: rust 48 (21 unit, 9 extraction, 12 service, 4 CLI incl. strace no-network and kill/resume with 3000 files, 2 Tauri mock-runtime, not GUI tests), vitest 7, browser e2e 18 (incl. Escape-cancels-pending-search regression check), native GUI 7 (2 consecutive runs) | [repo](https://github.com/4inzOoalGown/OpenIndex) | Windows CI run; folder overlap check case-insensitive on Windows; evaluate an offline neural embedding model |

## Automotive, motorcycles and 3D printing

| ID | Project | Phase | Stage | Version | Stack | Licence | Build | Tests | Repository | Next milestone |
|---|---|---|---|---|---|---|---|---|---|---|
| G01 | OpenOBD | 8 | Functional prototype | 0.1.0 | Rust core + CLI + Tauri 2 (React/TS UI, OpenUI); ELM327/STN11xx over serial (serialport) or TCP; SQLite logs; built-in ELM327 simulator | GPL-3.0-or-later (proposed) | Linux local build and tests (session 5); CI pending | Linux local: rust 43 (incl. 2 mock-runtime, not GUI tests), vitest 11, browser e2e 15, native GUI 6; simulator only (written by the same developer), no real adapter | [repo](https://github.com/4inzOoalGown/OpenOBD) | Test with a real ELM327 adapter on a vehicle; Windows CI run |
| G02 | OpenGarage ⚠ | 2 | Functional prototype | 0.1.0 | Rust core + CLI + Tauri 2 (React/TS UI, OpenUI) + SQLite; pdf-writer for PDF reports | Apache-2.0 (proposed) | Linux and Windows in GitHub Actions; unsigned MSI/NSIS. CI run 48403408469 on bf8edd7 (success). Windows: built, tested and installer-smoke-tested (NSIS and MSI install, start, uninstall) on the GitHub windows-latest runner only; never on physical hardware, not at 125-200 % scaling; per-user install, start and uninstall as a standard (non-administrator) user passed on the runner in full regression run 48407692138. | Session 5, Linux local: rust 56 (includes 4 Tauri mock-runtime tests, not GUI tests), vitest 27, browser e2e 25 (2 consecutive runs), native GUI 10 (2 consecutive runs); PDF text checked by parsing with lopdf. Earlier CI run 48403408469 on bf8edd7 (success); session 5 CI pending. | [repo](https://github.com/4inzOoalGown/OpenGarage) | Use with real vehicle records over several months; Windows run on real hardware |
| G03 | OpenPrint | 8 | Functional prototype | 0.1.0 | Rust core + CLI + Tauri 2 (React/TS UI, OpenUI); Moonraker, OctoPrint and PrusaLink HTTP APIs (documented endpoints only); rustls with platform verifier; SQLite; OS keychain via keyring; loopback fake printers for tests | GPL-3.0-or-later (proposed) | Linux local build and tests (session 5); CI pending | Linux local: rust 26 (incl. 3 mock-runtime, not GUI tests), vitest 12, browser e2e 22 (3 consecutive runs), native GUI 6; loopback fake printers only (written by the same developer from the documentation), no real printer | [repo](https://github.com/4inzOoalGown/OpenPrint) | Test against a real Klipper/Moonraker and an OctoPrint instance; Windows CI run |
| G04 | OpenSlicer | 8 | Not started | – | Evaluate OrcaSlicer/PrusaSlicer (AGPL-3.0) core vs. own Rust slicer | AGPL-3.0-or-later (proposed) | none | none | not found | – |
| G05 | OpenMesh3D ⚠ | 8 | Functional prototype | 0.1.0 | Rust core + CLI + Tauri 2 (React/TS UI, OpenUI, three.js viewer with binary buffers from Rust); boolmesh 0.2.3 (MPL-2.0) for Booleans | GPL-3.0-or-later (proposed) | Linux local build and tests (session 5); CI pending | Linux local: rust 29 (1 unit, 18 geometry, 8 formats incl. >1000 corrupted-file variants, 2 Tauri mock-runtime, not GUI tests), vitest 17, browser e2e 17 (2 consecutive runs), native GUI 5 (2 consecutive runs). Benchmark 1M-triangle torus (release, shared VM): load ~300 ms, analysis 2.5-3.0 s, peak RSS ~397 MB | [repo](https://github.com/4inzOoalGown/OpenMesh3D) | Windows CI run; real printed-part checks of the printability heuristics; texture/UV preservation |
| G06 | OpenECU ⚠ | 8 | Not started | – | Rust; CAN (SocketCAN/PCAN) read-only, time-series store | GPL-3.0-or-later (proposed) | none | none | not found | – |
| G07 | OpenParts | 2 | Functional prototype | 0.1.0 | Rust core + CLI + Tauri 2 (React/TS UI, OpenUI) + SQLite | Apache-2.0 (proposed) | Linux and Windows in GitHub Actions; unsigned MSI/NSIS. CI run 48403408531 on bf8edd7 (success). Windows: built, tested and installer-smoke-tested (NSIS and MSI install, start, uninstall) on the GitHub windows-latest runner only; never on physical hardware, not at 125-200 % scaling; per-user install, start and uninstall as a standard (non-administrator) user passed on the runner in full regression run 48407692138. | Session 5 Linux local: rust 38 (incl. 2 mock-runtime, not GUI tests), vitest 11, browser e2e 23 (2 runs), native GUI 6 (2 runs). Earlier CI: Linux: rust 30, vitest 11, browser e2e 22, native GUI 5; Windows runner: rust 30, vitest 11, native GUI 5 (Rust counts include mock-runtime tests, which are not GUI tests). CI run 48403408531 on bf8edd7 (success). | [repo](https://github.com/4inzOoalGown/OpenParts) | Code128 labels; test with a real scanner and printer |

## Shared ecosystem infrastructure

| ID | Project | Phase | Stage | Version | Stack | Licence | Build | Tests | Repository | Next milestone |
|---|---|---|---|---|---|---|---|---|---|---|
| H01 | OpenHub ⚠ | 1 | Functional prototype | 0.3.0 | Rust core (signed manifests, Ed25519, SHA-256) + Tauri 2 UI | Apache-2.0 (proposed) | Linux and Windows in GitHub Actions; unsigned MSI/NSIS. CI run 48403408433 on bf8edd7 (success). Windows: built, tested and installer-smoke-tested (NSIS and MSI install, start, uninstall) on the GitHub windows-latest runner only; never on physical hardware, not at 125-200 % scaling; per-user install, start and uninstall as a standard (non-administrator) user passed on the runner in full regression run 48407692138. | Linux: rust 143, vitest 13, browser e2e 29, native GUI 5; Windows runner: rust 149, vitest 13, native GUI 5 (Rust counts include mock-runtime tests, which are not GUI tests). CI run 48403408433 on bf8edd7 (success). | [repo](https://github.com/4inzOoalGown/OpenHub) | TUF metadata (tough) before any public catalogue; code signing; human Windows desktop test |
| H02 | OpenUI ⚠ | 1 | Functional prototype | 0.1.0 | Stack-agnostic design tokens (JSON to CSS variables) + plain CSS components + docs page | MIT (proposed) | node tools/build.mjs passes | 6 node:test tests; 28 Playwright visual regression screenshots (light and dark) in CI. CI run 48403408387 on bf8edd7 (success). | [repo](https://github.com/4inzOoalGown/OpenUI) | Package as versioned release and adopt in the first Phase 2 application |
| X01 | OpenSuite | 0 | Beta | 0.9.0 | Electron 45 + React 19 + TypeScript + Vite | GPL-3.0-or-later | local electron-builder; Pages workflow on main | selftest (electron . --selftest) | [repo](https://github.com/4inzOoalGown/OpenSuite) | Host the ecosystem registry, OpenUI and OpenHub incubators |

## Name checks

⚠ marks names that collide with an existing project or trademark known from general knowledge. None of these were checked against trademark registers in this session.

| Project | Possible conflict |
|---|---|
| OpenClean | OpenClean (Python data-cleaning library) |
| OpenBench | OpenBench (chess engine testing framework) |
| OpenSearch | OpenSearch (AWS/Linux Foundation search engine, registered trademark): rename before release |
| OpenBoot | OpenBoot (Sun/Oracle firmware) |
| OpenCAD | Historic OpenCAD products/consortium (IntelliCAD predecessor) |
| OpenServer | SCO/Xinuos OpenServer (trademark) |
| OpenPhoto | OpenPhoto/Trovebox (discontinued) |
| OpenStudio | OpenStudio (NREL building energy modelling) |
| OpenScan | OpenScan (open-source 3D scanner hardware, openscan.eu) |
| OpenElec | OpenELEC (Linux media-centre distribution) |
| OpenBIM | 'openBIM' is a buildingSMART term/mark |
| OpenCalc | Generic name, several small 'OpenCalc' projects |
| OpenCable | OpenCable (CableLabs trademark) |
| OpenPanel | OpenPanel (hosting control panel) |
| OpenKNX | OpenKNX (existing open-source KNX hardware/firmware community) |
| OpenTender | opentender.eu (EU procurement data portal) |
| OpenDNS | OpenDNS (Cisco trademark): rename required |
| OpenWall | Openwall Project (John the Ripper, Openwall GNU/*/Linux) |
| OpenSync | OpenSync (Plume Wi-Fi middleware) |
| OpenPrivacy | Open Privacy Research Society (Cwtch) |
| OpenAudit | Open-AudIT (FirstWave network auditing) |
| OpenReplay | OpenReplay (open-source web session replay) |
| OpenMod | OpenMod (Unturned plugin framework) |
| OpenAsset | OpenAsset (commercial DAM by Axomic) |
| OpenVoice | OpenVoice (MyShell voice-cloning model) |
| OpenAIHub | Contains 'OpenAI' (trademark of OpenAI): rename required before publication |
| OpenCode | opencode (sst/anomaly AI coding agent) |
| OpenOCR | openocr (several small projects) |
| OpenLearn | OpenLearn (The Open University) |
| OpenGarage | OpenGarage (OpenSprinkler garage door controller) |
| OpenMesh3D | OpenMesh (RWTH Aachen mesh library); also clashes with own OpenMesh repo |
| OpenECU | OpenECU (Pi Innovo commercial ECU platform) |
| OpenHub | Open Hub (Black Duck/Synopsys project directory, openhub.net) |
| OpenUI | Open UI (W3C Community Group, open-ui.org) |
| OpenMesh | OpenMesh (RWTH Aachen mesh library) |
| OpenVM | openvm (Axiom zkVM framework) |
| OpenDesk | openDesk (German public-sector office suite by ZenDiS) |

## Repositories to create

Not yet on GitHub. Create each empty (no README, licence or .gitignore) so incubated code can be pushed into it with its history.

| Phase | Repositories |
|---|---|
| 3 | `4inzOoalGown/OpenBoot.git`, `4inzOoalGown/OpenDeploy.git`, `4inzOoalGown/OpenSandbox.git` |
| 4 | `4inzOoalGown/OpenWall.git` |
| 5 | `4inzOoalGown/OpenElec.git`, `4inzOoalGown/OpenPanel.git`, `4inzOoalGown/OpenKNX.git`, `4inzOoalGown/OpenTender.git`, `4inzOoalGown/OpenPCB.git` |
| 6 | `4inzOoalGown/OpenReplay.git`, `4inzOoalGown/OpenHost.git`, `4inzOoalGown/OpenMod.git`, `4inzOoalGown/OpenEngine.git`, `4inzOoalGown/OpenVoice.git` |
| 7 | `4inzOoalGown/OpenAIHub.git`, `4inzOoalGown/OpenAgent.git`, `4inzOoalGown/OpenCode.git`, `4inzOoalGown/OpenVoiceAI.git` |
| 8 | `4inzOoalGown/OpenSlicer.git`, `4inzOoalGown/OpenECU.git` |
| 9 | `4inzOoalGown/OpenCAD.git`, `4inzOoalGown/OpenServer.git`, `4inzOoalGown/OpenStudio.git`, `4inzOoalGown/OpenScan.git` |

## Existing code that seeds a planned project

| Project | Seed |
|---|---|
| OpenMonitor | OpenSuite module 'PC-Analyse' (src/modules/system, electron/system.cjs) |
| OpenCAD | OpenSuite module 'Zeichnen' (2D CAD, src/modules/cad) |
| OpenScan | OpenSuite module '3D-Scanning' (src/modules/scan) |
| OpenBIM | OpenSuite module 'IFC-Modelle' (src/modules/bim) |
| OpenSchema | OpenSuite pages 'Schema-Generator' and 'Schaltungen' (circuit simulation) |
| OpenCalc | OpenSuite module 'Berechnungen' (src/modules/calc, NIN 2020 cable sizing, voltage drop, short circuit) |
| OpenCable | OpenSuite module 'Trassenplaner' (src/modules/route) |
| OpenPanel | OpenSuite page 'Schema-Generator' (DIN-rail layout) |
| OpenKNX | OpenSuite module 'KNX-Studio' (src/modules/knx, electron/knx.cjs) |
| OpenPCB | OpenSuite module 'Platinenhalter' (PCB holder, 3D only) |
| OpenVault | OpenSuite 'NAS & Daten' encrypted credential vault (src/modules/storage/vault.ts) |
| OpenNet | OpenSuite module 'Netzwerk' (src/modules/net, electron/net.cjs) |
| OpenLearn | OpenSuite module 'Prüfungstrainer' (src/modules/trainer) |
| OpenVoiceAI | OpenSuite module 'Sprache zu Text' (whisper.cpp, electron/speech.cjs) |
| OpenPrint | OpenSuite module '3D-Druck' (src/modules/print, part designer, not printer management) |
