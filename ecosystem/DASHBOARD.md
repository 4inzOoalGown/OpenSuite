# Ecosystem dashboard

Generated from [registry.json](registry.json) by `node ecosystem/tools/registry.mjs render`. Last registry update: 2026-12-09. Do not edit by hand.

| Stage | Projects |
|---|---|
| Not started | 51 |
| Functional prototype | 12 |
| Alpha | 1 |
| Beta | 1 |
| **Total** | **65** |

Repositories that exist: 13. Names with a potential conflict to resolve before public release: 37.

## System software and Windows utilities

| ID | Project | Phase | Stage | Version | Stack | Licence | Build | Tests | Repository | Next milestone |
|---|---|---|---|---|---|---|---|---|---|---|
| A01 | OpenRecover | 3 | Functional prototype | 0.1.0 | Rust + Tauri 2 (React/TS UI); signature carving from disk image files only (raw devices refused) | Apache-2.0 (proposed) | Linux and Windows in GitHub Actions (OpenRecover workflow); CI run 48329753842 on 8c5eb73 (success). Windows installer smoke (NSIS install, start, uninstall) passes. | Rust 30 (incl. 4 mock runtime), 14 vitest, 16 browser e2e, 5 native GUI on Linux; 5 native GUI on the Windows runner. CI run 48329753842 on 8c5eb73 (success). | `OpenSuite/incubator/openrecover` | Test with real camera cards and disk images; Windows run |
| A02 | OpenDisk | 2 | Functional prototype | 0.1.0 | Rust core + CLI (sysinfo for volumes, Linux sysfs for disks); Tauri UI planned | Apache-2.0 (proposed) | Linux and Windows in GitHub Actions; Windows storage IOCTLs run on the GitHub Windows runner (virtual NVMe), never on physical hardware. CI run 48329753741 on 8c5eb73 (success). Windows installer smoke (NSIS install, start, uninstall) passes. | Rust 31, 2 mock runtime, 13 vitest, 18 browser e2e, 3 native GUI on Linux (fixture and real VM); 1 native GUI on the Windows runner. CI run 48329753741 on 8c5eb73 (success). | [repo](https://github.com/4inzOoalGown/OpenDisk) | Run on real Windows and Linux hardware with SATA/NVMe/USB drives |
| A03 | OpenClean ⚠ | 2 | Functional prototype | 0.1.0 | Rust + Tauri 2 (React/TS UI) | Apache-2.0 (proposed) | Linux and Windows in GitHub Actions; unsigned MSI/NSIS. CI run 48329753840 on 8c5eb73 (success). Windows installer smoke (NSIS install, start, uninstall) passes. | Rust 41 (core safety 22, clean 14, unit 3, CLI 2) + 4 crash tests with fault-injection, 3 mock runtime, 7 vitest, 20 browser e2e, 4 native GUI on Linux; 4 native GUI on the Windows runner. CI run 48329753840 on 8c5eb73 (success). | [repo](https://github.com/4inzOoalGown/OpenClean) | Human safety review; handle-relative moves; Windows desktop test with a real profile |
| A04 | OpenMonitor | 3 | Functional prototype | 0.1.0 | Rust core + CLI (sysinfo) + Tauri 2 (React/TS UI); no kernel drivers | Apache-2.0 (proposed) | Linux and Windows in GitHub Actions; unsigned MSI/NSIS. CI run 48329753874 on 8c5eb73 (success). Windows installer smoke (NSIS install, start, uninstall) passes. | Rust 37, 2 mock runtime, 9 vitest, 26 browser e2e, 2 native GUI on Linux; 2 native GUI on the Windows runner. CI run 48329753874 on 8c5eb73 (success). | [repo](https://github.com/4inzOoalGown/OpenMonitor) | Measure on real hardware with a GPU and on Windows |
| A05 | OpenBench ⚠ | 3 | Not started | – | Rust + Tauri 2 (React/TS UI); wgpu for GPU workloads | Apache-2.0 (proposed) | none | none | not found | – |
| A06 | OpenDriver | 3 | Not started | – | C#/.NET 8 + Avalonia; SetupAPI, pnputil, Windows Update Agent API | Apache-2.0 (proposed) | none | none | not found | – |
| A07 | OpenSearch ⚠ | 2 | Functional prototype | 0.1.0 | Rust core (SQLite index, portable walker) + CLI + Tauri 2 (React/TS UI) | Apache-2.0 (proposed) | Linux and Windows in GitHub Actions; unsigned MSI/NSIS. CI run 48329753725 on 8c5eb73 (success). Windows installer smoke (NSIS install, start, uninstall) passes. | Rust 38, 4 mock runtime, 10 vitest, 25 browser e2e, 3 native GUI on Linux; 3 native GUI on the Windows runner. CI run 48329753725 on 8c5eb73 (success). | [repo](https://github.com/4inzOoalGown/OpenSearch) | Watcher on Windows and macOS; NTFS MFT/USN reader; new name |
| A08 | OpenBackup | 3 | Not started | – | Rust + Tauri 2 (React/TS UI); evaluate rustic_core (restic-compatible repo format) | Apache-2.0 (proposed) | none | none | not found | – |
| A09 | OpenBoot ⚠ | 3 | Not started | – | Rust (device prep) + GRUB2 bootloader; VM test harness (QEMU/OVMF) | GPL-3.0-or-later (proposed) | none | none | not found | – |
| A10 | OpenDeploy | 3 | Not started | – | C#/.NET 8 + Avalonia; winget, DISM, unattend.xml | Apache-2.0 (proposed) | none | none | not found | – |
| X04 | OpenVM ⚠ | 3 | Functional prototype | 0.1.0 | Tauri 2 + React/TS; drives QEMU/KVM/WHPX and Hyper-V | MIT OR Apache-2.0 | GitHub Actions | vitest + Rust tests (per repo) | [repo](https://github.com/4inzOoalGown/OpenVM) | See its STATUS.md |

## Professional applications

| ID | Project | Phase | Stage | Version | Stack | Licence | Build | Tests | Repository | Next milestone |
|---|---|---|---|---|---|---|---|---|---|---|
| B01 | OpenCAD ⚠ | 9 | Not started | – | C++20 + Open CASCADE (LGPL-2.1 with exception) + Qt 6 | LGPL-2.1-or-later (proposed) | none | none | not found | – |
| B02 | OpenServer ⚠ | 9 | Not started | – | Go (privileged agent + API) + React/TS web UI; SQLite | AGPL-3.0-or-later (proposed) | none | none | not found | – |
| B03 | OpenPhoto ⚠ | 9 | Not started | – | Rust + LibRaw (LGPL-2.1/CDDL) + wgpu; Tauri UI | GPL-3.0-or-later (proposed) | none | none | not found | – |
| B04 | OpenStudio ⚠ | 9 | Not started | – | C++20 + FFmpeg (LGPL build) + Qt 6 | GPL-3.0-or-later (proposed) | none | none | not found | – |
| B05 | OpenScan ⚠ | 9 | Not started | – | C++/Python; COLMAP + OpenMVS (already bundled in OpenSuite desktop build) | GPL-3.0-or-later (proposed) | none | none | not found | – |

## Electrical engineering and BIM

| ID | Project | Phase | Stage | Version | Stack | Licence | Build | Tests | Repository | Next milestone |
|---|---|---|---|---|---|---|---|---|---|---|
| C01 | OpenElec ⚠ | 5 | Not started | – | TypeScript + Canvas/WebGL 2D CAD core, Tauri shell; shared engineering data packages | GPL-3.0-or-later (proposed) | none | none | not found | – |
| C02 | OpenLux | 5 | Alpha | 0.6.0 | Electron + React/TS (existing OPENLUX repo) | GPL-3.0-or-later | see repository | calculation core tests (per its README, not re-run here) | [repo](https://github.com/4inzOoalGown/OPENLUX) | Share OpenUI tokens; publish via OpenHub |
| C03 | OpenBIM ⚠ | 5 | Not started | – | TypeScript + web-ifc + three.js (as in OpenSuite), Tauri shell; BCF 2.1/3.0 | MPL-2.0 (proposed) | none | none | not found | – |
| C04 | OpenSchema | 5 | Not started | – | TypeScript connectivity model + SVG/Canvas editor, Tauri shell | GPL-3.0-or-later (proposed) | none | none | not found | – |
| C05 | OpenCalc ⚠ | 2 | Not started | – | TypeScript calculation library (pure, unit-tested) + UI; reusable by OpenElec/OpenCable | GPL-3.0-or-later (proposed) | none | none | not found | – |
| C06 | OpenCable ⚠ | 5 | Not started | – | TypeScript + Tauri; shares route model with OpenSuite Trassenplaner | GPL-3.0-or-later (proposed) | none | none | not found | – |
| C07 | OpenPanel ⚠ | 5 | Not started | – | TypeScript + three.js + Tauri; STEP export via occt | GPL-3.0-or-later (proposed) | none | none | not found | – |
| C08 | OpenKNX ⚠ | 5 | Not started | – | TypeScript (KNXnet/IP) + Tauri | GPL-3.0-or-later (proposed) | none | none | not found | – |
| C09 | OpenTender ⚠ | 5 | Not started | – | TypeScript + SQLite + Tauri | AGPL-3.0-or-later (proposed) | none | none | not found | – |
| C10 | OpenPCB | 5 | Not started | – | Evaluate KiCad integration (GPL-3.0) vs. own Rust core; Gerber via gerber-types | GPL-3.0-or-later (proposed) | none | none | not found | – |

## Networking and privacy

| ID | Project | Phase | Stage | Version | Stack | Licence | Build | Tests | Repository | Next milestone |
|---|---|---|---|---|---|---|---|---|---|---|
| D01 | OpenDNS ⚠ | 4 | Not started | – | Go (miekg/dns), DoH/DoT, web admin (React/TS) | AGPL-3.0-or-later (proposed) | none | none | not found | – |
| D04 | OpenSync ⚠ | 4 | Not started | – | Rust; reuse OpenMesh libp2p node for transport | MPL-2.0 (proposed) | none | none | not found | – |
| D05 | OpenTransfer | 4 | Not started | – | Rust; reuse OpenMesh pairing/transfer crates | Apache-2.0 (proposed) | none | none | not found | – |
| D06 | OpenNet | 4 | Not started | – | Go or Rust + Tauri; explicit scan scopes, rate limits | Apache-2.0 (proposed) | none | none | not found | – |
| X02 | OpenMesh ⚠ | 4 | Functional prototype | 0.1.0 | Rust (libp2p 0.57) + Tauri 2 + React/TS | MIT OR Apache-2.0 | GitHub Actions (ci.yml, windows.yml) | Rust suite + browser E2E (per its README) | [repo](https://github.com/4inzOoalGown/OpenMesh) | See its STATUS.md |
| X05 | OpenDesk ⚠ | 6 | Functional prototype | 0.1.0 | Rust (QUIC, SPAKE2) + Tauri + React | Apache-2.0 | GitHub Actions (ci.yml, release.yml) | unit + 2 browser E2E (per its STATUS.md) | [repo](https://github.com/4inzOoalGown/OpenDesk) | See its STATUS.md |

## Security and privacy

| ID | Project | Phase | Stage | Version | Stack | Licence | Build | Tests | Repository | Next milestone |
|---|---|---|---|---|---|---|---|---|---|---|
| D02 | OpenVault | 4 | Not started | – | Rust (RustCrypto: XChaCha20-Poly1305, Argon2id) + Tauri | GPL-3.0-or-later (proposed) | none | none | not found | – |
| D03 | OpenWall ⚠ | 4 | Not started | – | C#/.NET 8 + Avalonia; Windows Filtering Platform / INetFwPolicy2 COM API | GPL-3.0-or-later (proposed) | none | none | not found | – |
| D07 | OpenPrivacy ⚠ | 2 | Not started | – | C#/.NET 8 + Avalonia (registry/Group Policy via documented keys), change journal | Apache-2.0 (proposed) | none | none | not found | – |
| D08 | OpenSandbox | 3 | Not started | – | C#/.NET 8; Windows Sandbox (.wsb), Hyper-V/OpenVM integration | Apache-2.0 (proposed) | none | none | not found | – |
| D09 | OpenAudit ⚠ | 4 | Not started | – | Rust CLI + Tauri; CIS-style checks expressed as data | Apache-2.0 (proposed) | none | none | not found | – |
| X03 | OpenShield | 4 | Functional prototype | – | Rust + Tauri 2 + React/TS; privileged Windows service | Apache-2.0 | GitHub Actions (ci.yml, release.yml) | per its STATUS.md | [repo](https://github.com/4inzOoalGown/OpenShield) | See its STATUS.md |
| X06 | OpenNull | 4 | Functional prototype | 0.1.0 | Electron (Chromium) + React/TS monorepo | – | see repository | 133 automated tests (per its README) | [repo](https://github.com/4inzOoalGown/OpenNull) | See its README |

## Gaming

| ID | Project | Phase | Stage | Version | Stack | Licence | Build | Tests | Repository | Next milestone |
|---|---|---|---|---|---|---|---|---|---|---|
| E01 | OpenLauncher | 6 | Not started | – | Rust + Tauri 2 (React/TS UI) | Apache-2.0 (proposed) | none | none | not found | – |
| E02 | OpenFPS | 6 | Not started | – | C++/Rust; PresentMon (MIT) ETW telemetry, out-of-process overlay | Apache-2.0 (proposed) | none | none | not found | – |
| E03 | OpenReplay ⚠ | 6 | Not started | – | C++ + libobs (GPL-2.0) or Windows Graphics Capture + Media Foundation | GPL-2.0-or-later (proposed) | none | none | not found | – |
| E04 | OpenHost | 6 | Not started | – | Go agent + React/TS web UI; Docker, SteamCMD | AGPL-3.0-or-later (proposed) | none | none | not found | – |
| E05 | OpenMod ⚠ | 6 | Not started | – | Rust + Tauri 2 (React/TS UI) | GPL-3.0-or-later (proposed) | none | none | not found | – |
| E06 | OpenEngine | 6 | Not started | – | Rust (wgpu, rapier, kira) or C++; 2D first | MIT OR Apache-2.0 (proposed) | none | none | not found | – |
| E07 | OpenAsset ⚠ | 2 | Not started | – | Rust + Tauri 2 (React/TS UI); SQLite catalogue | Apache-2.0 (proposed) | none | none | not found | – |
| E08 | OpenVoice ⚠ | 6 | Not started | – | Go/Rust SFU (LiveKit or mediasoup evaluation) + WebRTC client | AGPL-3.0-or-later (proposed) | none | none | not found | – |

## Artificial intelligence

| ID | Project | Phase | Stage | Version | Stack | Licence | Build | Tests | Repository | Next milestone |
|---|---|---|---|---|---|---|---|---|---|---|
| F01 | OpenAIHub ⚠ | 7 | Not started | – | Rust + Tauri 2 (React/TS UI); keys in OS keychain | Apache-2.0 (proposed) | none | none | not found | – |
| F02 | OpenAgent | 7 | Not started | – | Rust + Tauri; tool permission broker, action log | Apache-2.0 (proposed) | none | none | not found | – |
| F03 | OpenCode ⚠ | 7 | Not started | – | Fork/extend Code-OSS (MIT) or Tauri + Monaco + LSP | MIT (proposed) | none | none | not found | – |
| F04 | OpenOCR ⚠ | 2 | Not started | – | Rust/Python; Tesseract (Apache-2.0) and PaddleOCR evaluation, OCRmyPDF-style output | Apache-2.0 (proposed) | none | none | not found | – |
| F05 | OpenLearn ⚠ | 2 | Not started | – | React/TS + SQLite (Tauri); spaced repetition (FSRS) | GPL-3.0-or-later (proposed) | none | none | not found | – |
| F06 | OpenTranslate | 7 | Not started | – | Rust + CTranslate2/Bergamot (MPL-2.0) local models | MPL-2.0 (proposed) | none | none | not found | – |
| F07 | OpenVoiceAI | 7 | Not started | – | C++/Rust; whisper.cpp (MIT), Piper TTS (MIT) | MIT (proposed) | none | none | not found | – |
| F08 | OpenIndex | 7 | Not started | – | Rust + SQLite FTS5 + local embeddings (ONNX) | Apache-2.0 (proposed) | none | none | not found | – |

## Automotive, motorcycles and 3D printing

| ID | Project | Phase | Stage | Version | Stack | Licence | Build | Tests | Repository | Next milestone |
|---|---|---|---|---|---|---|---|---|---|---|
| G01 | OpenOBD | 8 | Not started | – | Rust or C#; ELM327/STN serial + SAE J1979 PIDs, read-only | GPL-3.0-or-later (proposed) | none | none | not found | – |
| G02 | OpenGarage ⚠ | 2 | Not started | – | React/TS + SQLite (Tauri) | GPL-3.0-or-later (proposed) | none | none | not found | – |
| G03 | OpenPrint | 8 | Not started | – | TypeScript; Moonraker, OctoPrint, PrusaLink, Bambu LAN (documented parts only) | GPL-3.0-or-later (proposed) | none | none | not found | – |
| G04 | OpenSlicer | 8 | Not started | – | Evaluate OrcaSlicer/PrusaSlicer (AGPL-3.0) core vs. own Rust slicer | AGPL-3.0-or-later (proposed) | none | none | not found | – |
| G05 | OpenMesh3D ⚠ | 8 | Not started | – | C++ (CGAL GPL / libigl MPL) or Rust + manifold-3d (Apache-2.0) | GPL-3.0-or-later (proposed) | none | none | not found | – |
| G06 | OpenECU ⚠ | 8 | Not started | – | Rust; CAN (SocketCAN/PCAN) read-only, time-series store | GPL-3.0-or-later (proposed) | none | none | not found | – |
| G07 | OpenParts | 2 | Not started | – | React/TS + SQLite (Tauri); barcode via zxing-cpp/wasm | GPL-3.0-or-later (proposed) | none | none | not found | – |

## Shared ecosystem infrastructure

| ID | Project | Phase | Stage | Version | Stack | Licence | Build | Tests | Repository | Next milestone |
|---|---|---|---|---|---|---|---|---|---|---|
| H01 | OpenHub ⚠ | 1 | Functional prototype | 0.2.0 | Rust core (signed manifests, Ed25519, SHA-256) + Tauri 2 UI | Apache-2.0 (proposed) | Linux and Windows in GitHub Actions (OpenHub workflow and standalone repository CI); unsigned MSI/NSIS. CI run 48329753948 on 8c5eb73 (success). Windows installer smoke (NSIS install, start, uninstall) passes. | Rust 58 (core 32, HTTPS/proxy 17, Windows, process, CLI) + 5 fault-injection, 3 mock runtime, 10 vitest, 25 browser e2e, 4 native GUI on Linux (WebKitGTK under Xvfb); 4 native GUI on the Windows runner. CI run 48329753948 on 8c5eb73 (success). | [repo](https://github.com/4inzOoalGown/OpenHub) | TUF metadata (tough) before any public catalogue; code signing; human Windows desktop test |
| H02 | OpenUI ⚠ | 1 | Functional prototype | 0.1.0 | Stack-agnostic design tokens (JSON to CSS variables) + plain CSS components + docs page | MIT (proposed) | node tools/build.mjs passes | 6 node:test tests; 28 Playwright visual regression screenshots (light and dark) in CI. CI run 48329753727 on 8c5eb73 (success). | [repo](https://github.com/4inzOoalGown/OpenUI) | Package as versioned release and adopt in the first Phase 2 application |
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
| 2 | `4inzOoalGown/OpenCalc.git`, `4inzOoalGown/OpenPrivacy.git`, `4inzOoalGown/OpenAsset.git`, `4inzOoalGown/OpenOCR.git`, `4inzOoalGown/OpenLearn.git`, `4inzOoalGown/OpenGarage.git`, `4inzOoalGown/OpenParts.git` |
| 3 | `4inzOoalGown/OpenRecover.git`, `4inzOoalGown/OpenBench.git`, `4inzOoalGown/OpenDriver.git`, `4inzOoalGown/OpenBackup.git`, `4inzOoalGown/OpenBoot.git`, `4inzOoalGown/OpenDeploy.git`, `4inzOoalGown/OpenSandbox.git` |
| 4 | `4inzOoalGown/OpenDNS.git`, `4inzOoalGown/OpenVault.git`, `4inzOoalGown/OpenWall.git`, `4inzOoalGown/OpenSync.git`, `4inzOoalGown/OpenTransfer.git`, `4inzOoalGown/OpenNet.git`, `4inzOoalGown/OpenAudit.git` |
| 5 | `4inzOoalGown/OpenElec.git`, `4inzOoalGown/OpenBIM.git`, `4inzOoalGown/OpenSchema.git`, `4inzOoalGown/OpenCable.git`, `4inzOoalGown/OpenPanel.git`, `4inzOoalGown/OpenKNX.git`, `4inzOoalGown/OpenTender.git`, `4inzOoalGown/OpenPCB.git` |
| 6 | `4inzOoalGown/OpenLauncher.git`, `4inzOoalGown/OpenFPS.git`, `4inzOoalGown/OpenReplay.git`, `4inzOoalGown/OpenHost.git`, `4inzOoalGown/OpenMod.git`, `4inzOoalGown/OpenEngine.git`, `4inzOoalGown/OpenVoice.git` |
| 7 | `4inzOoalGown/OpenAIHub.git`, `4inzOoalGown/OpenAgent.git`, `4inzOoalGown/OpenCode.git`, `4inzOoalGown/OpenTranslate.git`, `4inzOoalGown/OpenVoiceAI.git`, `4inzOoalGown/OpenIndex.git` |
| 8 | `4inzOoalGown/OpenOBD.git`, `4inzOoalGown/OpenPrint.git`, `4inzOoalGown/OpenSlicer.git`, `4inzOoalGown/OpenMesh3D.git`, `4inzOoalGown/OpenECU.git` |
| 9 | `4inzOoalGown/OpenCAD.git`, `4inzOoalGown/OpenServer.git`, `4inzOoalGown/OpenPhoto.git`, `4inzOoalGown/OpenStudio.git`, `4inzOoalGown/OpenScan.git` |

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
