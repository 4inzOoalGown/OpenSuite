# OpenSync

Peer-to-peer folder synchronisation between devices you pair yourself. There is no account, no cloud service and no relay. Devices talk directly over QUIC with TLS 1.3, and each side accepts exactly one certificate per paired device.

Registry entry D04. Version 0.1.0, incubator prototype.

> **Name:** "OpenSync" is also the name of Plume's OpenSync middleware for Wi-Fi and broadband devices, and of other projects. No name check has been done.

> **Licence:** Apache-2.0 (file `LICENSE`). The registry proposes MPL-2.0. That has not been decided.

## What it does

- **Device pairing.** Each device makes its own Ed25519 key and a self-signed certificate on first start (`device-key.pem`, mode 0600 on Unix). The device ID is the BLAKE3 hash (derive-key mode) of the certificate's public key, written as 52 base32 characters in groups of four. Pairing works the way Syncthing does it: on both devices you enter the other device's full ID and compare the IDs shown on the two screens. A device whose ID was not added is refused during the TLS handshake. It then shows up under *Requests* with its address, and you can pair it from there.
- **Encrypted communication.** QUIC (`quinn`) with `rustls`, TLS 1.3 only, ALPN `opensync/1`. Server and client both check the peer certificate against the pinned device IDs and accept only an exact match. They never accept just any certificate. Handshake signatures are verified by rustls. OpenSync has no cryptography of its own.
- **Folder synchronisation.** You share a folder with chosen devices, and the other device accepts the offer with a local path. A session runs both ways over one connection: each side rescans its common folders, then pulls what it needs from the other side. Devices relay changes, so A → B → C works (tested).
- **Incremental transfer.** The index (`<folder>/.opensync/index.json`) stores each file's path, size, mtime, BLAKE3 hash, 128 KiB block hashes and a version vector. Only blocks the receiver does not have are requested. Blocks are reused from the old local file and from interrupted partial files.
- **Atomic writes and integrity.** Data is written to `.opensync/tmp/<hash>.part`. Every block and the whole file are verified against BLAKE3, then the file is fsync'd, gets its mtime set and is renamed into place, and the directory is fsync'd. The sender checks each block hash before sending. *Verify* rehashes every file and compares it with the index.
- **Version history.** Replaced and deleted files move into `.opensync/versions/<dir>/<name>~YYYYMMDD-HHMMSS.ext`. Retention is set per folder (default: 5 versions per file, 30 days). Versions can be restored from the UI (*Version history* tab) or with `opensync restore`. The current file is archived first.
- **Conflict resolution.** OpenSync never overwrites silently. When both sides changed a file, the newer one keeps the name (ties go to the larger device key) and the other is kept as `name.sync-conflict-YYYYMMDD-HHMMSS-<device>.ext`. Conflicts are listed in their own tab. The user keeps either side, and the other one goes into the version history. The decision then syncs like any other change.
- **Selective synchronisation.** Each folder has ignore patterns (glob syntax: `*.tmp`, `build/`, `/top-level.txt`) and an optional list of subfolders to take on this device. Each share can also limit which subfolders are sent to a particular device. Remote paths are validated: no `..`, no absolute paths, no characters or names that Windows does not allow, and nothing inside `.opensync`.
- **Bandwidth limits.** Separate token buckets for download and upload in KiB/s, shared by all sessions of the device.
- **Transfer statistics.** Each session records start, duration, direction, address, bytes in and out, blocks served, files received, deleted, conflicts, bytes reused locally or resumed, deletions held back and failures per folder (`data/transfers.jsonl`). The UI shows a transfer log with an inspector, the state of each folder and device, and live progress in the status bar.
- **Protection against mass deletion.** If a change set from another device would delete more than the folder's threshold (default: more than 50 % of at least 10 files, or more than 1,000 files), nothing is deleted. The folder pauses with *Deletions held back* and lists the files. *Apply deletions* moves them into the version history. *Keep files* re-announces them so the other devices get them back. Files that vanish locally are guarded the same way, so an emptied local folder does not spread its deletions. A folder whose `.opensync/folder.json` marker is missing, for example because a drive is not mounted, is not synchronised at all.
- **Protection against interrupted synchronisation.** Partial files are never visible under the real name. After each file, a journal record (`.opensync/journal.jsonl`, fsync'd) lets a restarted process restore the index state of files that finished before a crash. Partial downloads are resumed block by block. A per-folder lock file keeps two processes from working on the same folder at once. These paths are tested with the `fault-injection` feature, including killing the process mid-transfer (see Tests).

## What it does not do

- No device discovery: addresses are entered by hand (`host:port`), and a device learns a peer's address from incoming connections.
- No NAT traversal or relay. Both devices must reach each other's UDP port, or at least one must reach the other.
- No file-system watching: changes are found by scanning at each session (interval default 60 s, or *Sync now*).
- Symbolic links, empty folders, permissions, extended attributes and alternate streams are not synchronised. Symbolic links are reported as skipped.
- Names that differ only in case can collide on case-insensitive file systems. This is not detected.
- The index is one JSON file per folder. That is fine for tens of thousands of files but not tuned for millions.
- Conflict decisions compare modification times, so they depend on reasonably correct clocks.
- Not tested between separate machines, on Windows or on macOS (see *Not verified*).

## Layout

```
crates/opensync-core   identity, TLS pinning, index, planner, applier, journal, versions, guard, limits, node (QUIC), service dispatch
crates/opensync-cli    `opensync` command line, including `serve` and the hidden `ipc <cmd> <json>` used by the browser test bridge
app/                   Tauri 2 + React 19 + TypeScript + Vite desktop app using OpenUI
app/src-tauri          commands `call` (dispatch into opensync-core on a blocking thread) and `pick_folder`
app/e2e                bridge.mjs (dev-only), ui.e2e.mjs (Playwright), native.e2e.mjs (tauri-driver)
docs/screenshots       browser and native screenshots
```

Data folder: `%LOCALAPPDATA%\org.openecosystem.opensync` on Windows and `$XDG_DATA_HOME` or `~/.local/share/org.openecosystem.opensync` on Linux for the CLI. The desktop app uses Tauri's local app data folder. `OPENSYNC_DATA` or `--data` override it. The desktop app starts the background service and listens on the configured address (default `0.0.0.0:22700`, UDP). `OPENSYNC_LISTEN` overrides it.

## Using it

Desktop app: open *Add device* on both devices and enter the other ID. Then *Add folder* on one side, tick the device, and accept the offer under *Requests* on the other side. Keyboard: F5 or Ctrl+S to sync, Ctrl+N to add a folder, Ctrl+Shift+N to add a device, Ctrl+, for settings, Ctrl+F or / to search, 1–4 to switch folder tabs, arrow keys in tables. Right-click a row for its context menu. The panes can be resized. Language is English or German (de-CH formats: 10.12.2026, 2’048), and the theme is system, light or dark.

CLI:

```
opensync id
opensync serve --listen 0.0.0.0:22700
opensync device add <ID> --name Laptop --address 192.168.1.20:22700
opensync folder add ~/Documents --id docs --share <ID>
opensync folder accept docs --device <ID> --path ~/Documents --create
opensync sync [--device <ID>] [--folder docs]
opensync status | files docs | conflicts docs | versions docs | log | verify docs
opensync resolve docs <conflict-path> --keep conflict|original
opensync restore docs <version-id>
opensync deletions approve|reject docs
opensync folder select docs --ignore '*.tmp' --include photos
opensync set --down 2048 --up 512 --interval 60
```

## Build and test

All commands from `incubator/opensync`. The shared target directory used here was `CARGO_TARGET_DIR=/home/user/cargo-target-new`. Without it, binaries end up in `target/`, which is where the e2e scripts look by default (`OPENSYNC_BIN` and `NATIVE_APP` override this).

```
cargo test --workspace                                        # unit, integration, CLI, Tauri mock-runtime
cargo test -p opensync-core --features fault-injection        # adds the crash/interrupt tests
cargo clippy --workspace --all-targets --features opensync-core/fault-injection -- -D warnings
cargo fmt --all --check
cd app && npm ci && npm run typecheck && npm test && npm run build
cd app && node e2e/ui.e2e.mjs                                 # Playwright; needs the CLI binary; SHOTS=<dir> for screenshots
cd app && npx tauri build --debug --no-bundle && xvfb-run -a -s "-screen 0 1280x800x24" node e2e/native.e2e.mjs
```

All network tests use 127.0.0.1 with port 0, so the OS picks the ports.

### Results (Linux, 10.12.2026)

| Suite | Command | Result |
|---|---|---|
| Core unit tests | `cargo test -p opensync-core --lib` | 15 passed |
| Peer integration (two or three real `Host`s over QUIC on loopback, real folders) | `--test peers` | 11 passed |
| Fault injection | `--features fault-injection --test faults` | 3 tests + 1 helper (`child`, the re-executed process) passed |
| CLI (two separate `opensync` processes, one serving) | `-p opensync-cli` | 1 passed |
| Tauri mock runtime (IPC `call` against a real service and a second host) | `-p opensync-app` | 2 passed |
| Vitest (formats, i18n completeness, error/failure texts) | `npm test` | 10 passed |
| Browser e2e (Chromium via Playwright, Vite bridge spawns `opensync ipc`, a real `opensync serve` peer) | `node e2e/ui.e2e.mjs` | 14 passed |
| Native GUI (real Tauri app under Xvfb via tauri-driver/WebKitWebDriver, peer CLI daemon) | `node e2e/native.e2e.mjs` | 4 passed |

The browser e2e covers: pairing (an invalid ID is rejected, the full ID is compared), adding a folder, accepting it on the peer and checking file contents by SHA-256 on disk, the transfer log, an incoming change plus version restore, a conflict that is resolved and propagated, the mass-deletion guard where *Keep files* brings the files back on the peer, ignore patterns, accepting an offered folder, verify, keyboard/sort/context menu, and German with de-CH formats and the bandwidth limit. The native test covers: the app listening on loopback, an unpaired peer refused and paired from *Requests*, a folder synced to the peer, and a change pushed by the peer into the app through its listening socket.

The fault tests: (1) a transfer aborted after 5 blocks leaves no file under the real name, and the next session resumes from the `.part` file; (2) a child process killed with `abort()` during block transfer recovers on restart; (3) a process killed after 3 completed files replays the journal, so the finished files are not downloaded again and no extra versions are created, and the reverse sync then transfers nothing.

### Bandwidth limits (measured)

Raw output of `cargo test -p opensync-core --test peers bandwidth -- --nocapture` (debug build, loopback):

```
download limit 1024 KiB/s: 3145728 bytes in 3.41 s = 902 KiB/s
upload limit 512 KiB/s: 1572864 bytes in 2.89 s = 531 KiB/s
```

The time covers the whole session (handshake, scans, index exchange), and the bucket starts empty with a burst of a tenth of the rate, so the measured rate is close to the limit but not exactly equal. The test requires at most 110 % of the limit and at least 25 % (the lower bound only checks progress: under load from other builds the download measured 620 KiB/s once). Environment: Linux 6.18 x86_64, 4 shared vCPUs (other builds were running at the same time), rustc 1.97.0, debug profile. Unthrottled throughput was not benchmarked.

## Security considerations

- Trust is the exact device ID, nothing else. Anyone with a device's `device-key.pem` can act as that device. The key is protected only by file permissions (0600 on Unix; on Windows, the default ACL of the user's local app data folder). Config, index and versions are not encrypted at rest.
- Only TLS 1.3 is offered, with the `ring` provider of rustls. There is no post-quantum key exchange. `rustls::crypto::ring::default_provider` is marked deprecated in the version used, which is allowed explicitly in `tls.rs`.
- Unknown certificates are refused in the handshake and only recorded (ID, address, count) under *Requests*. Nothing they send is processed.
- A paired device can only read folders shared with it (and only the subfolders allowed for it), and can only request blocks of files listed in that session's index. All paths it sends are validated before anything touches the disk, and writes stay below the folder root.
- A paired device can still send unwanted content or mass changes. The deletion guard and version history limit the damage, but a malicious paired device is not otherwise contained.
- The default listen address is `0.0.0.0:22700` (UDP), so the port is reachable on every interface. Unpaired devices only reach the TLS handshake.
- Frames are length-prefixed JSON with a 256 MiB cap.

## Not verified

- Synchronisation between separate physical machines and across a real network (all tests use loopback on one machine).
- Windows and macOS runs. `cargo check --target x86_64-pc-windows-msvc` could not be run here: `ring` needs MSVC headers for its build script (also tried with clang-cl, which fails without the Windows SDK). The CI workflow runs the tests and the native test on Windows.
- Long-running use, very large folders, and the behaviour with clock skew between devices.
- Throughput without limits.

## Dependencies

Rust: quinn 0.11 (MIT/Apache-2.0), rustls 0.23 (Apache-2.0/MIT/ISC), ring 0.17 (Apache-2.0 AND ISC), rcgen 0.14 (MIT/Apache-2.0), x509-parser 0.18 (MIT/Apache-2.0), blake3 1.8 (CC0-1.0/Apache-2.0), data-encoding 2 (MIT), globset 0.4 (MIT/Unlicense), tokio 1 (MIT), serde/serde_json 1 (MIT/Apache-2.0), clap 4 (MIT/Apache-2.0), anyhow 1 (MIT/Apache-2.0), tauri 2 and tauri-plugin-dialog 2 (MIT/Apache-2.0), tempfile 3 (MIT/Apache-2.0, tests only).

Frontend: React 19 (MIT), @tauri-apps/api 2 (MIT/Apache-2.0), Vite 8, Vitest, TypeScript (Apache-2.0), Playwright 1.63.0 (Apache-2.0, tests only), OpenUI (this repository).

## Screenshots

Browser screenshots (Chromium via Playwright, browser preview without the background service, so the status bar says *Not listening*): `docs/screenshots/opensync-light-1280.png`, `opensync-dark-{1280,1920,2560,3440,3840}.png`, `opensync-pair-light-1280.png`, `opensync-log-light-1280.png`, `opensync-conflict-light-1280.png`, `opensync-guard-light-1280.png`, `opensync-requests-light-1280.png`, `opensync-de-light-1280.png`.

Native screenshots (real Tauri app, WebKitGTK under Xvfb): `docs/screenshots/opensync-native-linux-webdriver.png`, `opensync-native-linux-xvfb.png`.
