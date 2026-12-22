# OpenTransfer (working name)

Private file transfer between devices that you paired yourself, on the local network. Files and folders go directly from one device to the other over an encrypted, mutually authenticated QUIC connection. There is no server, no account, no relay and no internet service involved.

Incubating inside OpenSuite; not released. Version 0.1.0. Command line plus a desktop app (Tauri 2 + React).

## What it does

- **Device identity.** On first start each device creates an Ed25519 key pair (`device-key.pem` in the app data folder, created with mode 0600 on Unix). The device is identified by the key fingerprint: BLAKE3 of the public key (SubjectPublicKeyInfo DER), 64 hex digits. A self-signed certificate for that key is created at every start; only the key counts, never names or certificate fields.
- **Pairing, explicitly on both devices.** Device A shows a pairing code (`OT1-…`, also as a QR code) that contains A's address, the first 96 bits of A's key fingerprint, a one-time token and a checksum. Device B enters the code and connects only if A presents a key that matches the fingerprint in the code. Both devices then show a six-digit verification code derived from both full fingerprints; both users compare it and both must press "Codes match" before anything is stored. "Codes differ" on either side, a timeout (5 minutes) or a broken connection store nothing.
  - A code works once and for 10 minutes. A wrong token is refused and logged; three wrong attempts close the code. A typing error is detected by the checksum before any connection is made.
  - Unpairing removes the device's key. Afterwards connections from or to it are refused at the TLS handshake (TLS session resumption is disabled on both sides, so an old session cannot bypass this).
- **Receiving is off by default.** The device listens only while "Receiving" is switched on (or while a pairing code is open). Only paired devices can complete the TLS handshake; unknown keys are refused and logged in the security log.
- **Every incoming transfer needs approval.** The recipient sees the paired device's name (and the name the sender gives itself, if different), its key fingerprint and verification code, the list of files with sizes and target names, the total size, the destination folder and the free space. Nothing is written before "Accept". Requests wait up to 10 minutes; "Later" keeps them in "Incoming requests".
- **Send a text or link.** "Send text" takes up to 64 KiB (UTF-8), typed or pasted with "From clipboard", and sends it over the same authenticated connection.
  - The request shows the sender, fingerprint, verification code and length. **The content is sent only after "Accept".** The approval is there so that a device cannot put anything on the recipient's screen unasked: a text can carry a misleading message, a phishing link or something that others in the room should not see. Showing it in the request would make the approval pointless. The request contains no preview, hash or hint of the content.
  - The received text is shown as plain text, never as HTML. Control, bidirectional and invisible formatting characters are shown as `[U+202E]`. "Copy" leaves them out and says so.
  - If the whole text is one `http` or `https` address, "Open link" asks first and shows the full address and the real host, with non-ASCII hosts in punycode (`xn--…`). The desktop app takes the address from the stored text, not from the user interface. Nothing is copied or opened automatically.
  - The content is kept in memory only: the last 50 received texts, until the app is closed or the history is cleared. The history and the log record the length, never the content. "Save as file" writes the exact text, hidden characters included, to the download folder with the same path rules as files; it never overwrites.
- **Several devices at once.** Files or a text can go to more than one paired device. Each recipient is an independent transfer with its own request, progress, cancel button and history entry; one that declines or fails does not affect the others. The files are hashed once for all.
- **Files and folders**, with progress, rate, remaining time, cancellation from both sides, a history (SQLite) and a configurable download folder.
- **Integrity.** The sender computes the BLAKE3 hash of every file before sending the request. Data travels in 1 MiB chunks, each with its own BLAKE3 hash that the recipient checks before writing; at the end the recipient hashes the whole file again and compares it with the sender's hash. Both sides show a final checksum for the transfer (BLAKE3 over the sorted list of `path` and file hash) and the hash of every file.
- **Resume.** An interrupted transfer keeps its partial data in `<download folder>/.opentransfer-partial/<key>.part`. When the same paired device sends the same file again (same relative path, size and BLAKE3 hash), the recipient continues at the last complete chunk after re-hashing the data already on disk. If the source file changed, the old partial data is discarded and the file starts from zero. Cancelling deletes partial data; files that were already verified stay.
- **Safe destination paths.** Names from the sender are checked before the request is shown: absolute paths, `..` and `.`, backslashes, drive prefixes, Windows reserved names (`CON`, `NUL`, `COM1`, … also with extensions), characters not allowed on Windows, control and bidirectional control characters, trailing dots or spaces, overlong names, too many levels, duplicate names (case-insensitive) and a file and a folder with the same name are all refused, and the request is refused with the reason (logged). While writing, every target is joined below the download folder, checked to stay inside it, and no symbolic link may exist on the way. Existing files are never overwritten: the new file gets a suffix (`report (1).pdf`, a top-level folder becomes `Album (1)`). The file is first written as `.part` and then linked into place without replacing anything. The free space is checked before asking (needed bytes plus 64 MiB).
- **Discovery (optional, off by default).** With discovery on, the device announces only its name and key fingerprint as an mDNS service (`_opentransfer._udp.local.`) on the local link, and lists other OpenTransfer devices under "Nearby". A device found this way is not trusted; for a paired device the found address can be applied with a click. Entering an address manually always works.
- **Security log.** Pairing attempts, wrong codes, refused unpaired devices, key mismatches, refused and declined requests, receiving on/off.

## What it does not do

- No relay, no NAT traversal, no internet transfer, no cloud, no accounts, no telemetry. Both devices must reach each other directly over IP (UDP).
- No automatic acceptance of anything, no "trusted folders", no background sync.
- No transfer to devices that were not paired. No groups and no broadcast: every recipient is chosen and approves separately.
- No clipboard synchronisation, no formatted text, no link previews. The sender keeps no copy of a sent text.
- It never executes received files.

## Threat model

Protected:

- **Content and file names** in transit: TLS 1.3 inside QUIC (`quinn` with `rustls`), mutual authentication with the pinned device keys. A passive listener on the network sees neither file names nor content.
- **Impersonation and man in the middle:** the client accepts a server certificate only if the fingerprint of its key starts with the pinned value (the full fingerprint after pairing, 96 bits from the pairing code during pairing); the server accepts a client certificate only from a paired key (or, while a pairing code is open, any key, which is then bound by the token and the verification code). Certificate signatures in the handshake are verified with the rustls/ring implementation. There is no other way to disable or skip the verification. A device at the stored address that presents a different key is refused and logged as "Wrong key presented".
- **Pairing with a leaked or guessed code:** the code works once, for 10 minutes, with three attempts, and the pairing is only stored when both users confirm the same six-digit verification code computed from both full key fingerprints. An attacker who knows the code but cannot make both users see the same verification code cannot pair.
- **Malicious paired device:** cannot write outside the download folder, cannot overwrite files, cannot follow symlinks, cannot fill the disk past the free-space check, and cannot write anything or show the content of a text without the user's approval. A text cannot be rendered as HTML, hide characters or open a link by itself.
- **Corruption:** per-chunk and per-file BLAKE3 checks; a mismatch fails the file and keeps nothing under the final name.

Not protected:

- **Metadata on the local network.** Anyone on the same network can see that two IP addresses exchange UDP traffic on the OpenTransfer port, when, and roughly how much. With discovery on, the device name and key fingerprint are announced to everybody on the local link.
- **A compromised device.** Whoever can read `device-key.pem` can act as that device. The key is protected only by file permissions (0600 on Unix; on Windows the default permissions of the user's local app data folder). The history database is not encrypted.
- **Users who confirm without comparing the codes.** The verification code is the protection against a man in the middle during pairing; it only works if both users really compare it.
- **Denial of service.** Anyone on the network can send packets to the port while receiving is on; QUIC and TLS refuse unknown keys early, but the device still has to process the handshakes.
- **Post-quantum attacks.** The ring provider of rustls offers X25519 key exchange without the post-quantum hybrid; recorded traffic could be decrypted by a future quantum computer.
- **Content of received files and texts.** They are verified to be what the sender sent, not that they are harmless. The link confirmation shows the host; it does not check whether the site is trustworthy.
- **Texts after they were copied or saved.** The system clipboard and saved files are readable by other programs of the user.

Use discovery and run the tests only on networks you are authorised to use. All automated tests in this repository use 127.0.0.1 only.

## Protocol (no custom cryptography)

QUIC (`quinn` 0.11) with TLS 1.3 (`rustls` 0.23, ring provider), ALPN `opentransfer/1` for transfers and `opentransfer-pair/1` for pairing, mutual TLS with the custom certificate verifiers in `crates/opentransfer-core/src/tls.rs` that only compare the key fingerprint with the pinned value and delegate signature verification to rustls. Control messages are length-prefixed JSON on one bidirectional stream (offer, accept with resume offsets, decline, cancel, per-file confirmation, done). File data goes on one unidirectional stream per file: a header (file index, offset), then chunks of `[length][BLAKE3 hash][data]`.

A text uses the same ALPN and connection: `text_offer` (id, name, size), then `accept` or `decline`, then `text` with the content, then `done`. The recipient checks that the length matches the offer. **Compatibility:** the file messages are unchanged, so files work between old and new versions in both directions. The first version closes the connection with the code for an unknown message when it gets a `text_offer`; the sender then shows "The other device needs a newer version of OpenTransfer to receive texts".

The verification code is `blake3::derive_key("opentransfer 2026 pairing verification v1", sorted fingerprints)`, reduced to six digits. Pairing tokens are compared by hash.

## Data

App data folder: `%LOCALAPPDATA%\org.openecosystem.opentransfer` on Windows, `$XDG_DATA_HOME` or `~/.local/share/org.openecosystem.opentransfer` on Linux; `OPENTRANSFER_DATA` or `--data` override it (the desktop app uses Tauri's local app data folder unless `OPENTRANSFER_DATA` is set).

- `device-key.pem`: the private device key (PKCS#8 PEM, mode 0600 on Unix).
- `opentransfer.db` (SQLite): settings, paired devices (name, fingerprint, address, paired on, last contact), transfer history with per-file hashes (for texts only the length), resume records, security log. Transfers that were running when the program ended are marked "Interrupted" at the next start. A database of the first version gets the column `transfers.kind` (`files` or `text`) when it is opened; existing entries are kept.

Defaults: device name = host name, download folder `~/Downloads/OpenTransfer`, listen address `0.0.0.0`, UDP port 47231, discovery off.

## Command line

```
opentransfer info | settings [--name …] [--download-dir …] [--listen …] [--port …] [--discovery on|off]
opentransfer invite [--address <ip>]      show a code, wait, compare the verification code (y/N)
opentransfer pair <code>                  enter a code, compare the verification code (y/N)
opentransfer peers | unpair <peer> | history | log
opentransfer receive                      listen; every request is shown and must be approved (y/N)
opentransfer send <peer> <paths…>         peer = name or fingerprint prefix
opentransfer send-text <peer> <text|->    - reads the text from standard input
                                          both: --also <peer> adds a recipient (repeatable)
```

## Build

```
cd app && npm ci
npx tauri build --debug --no-bundle       # desktop app (debug)
cargo build -p opentransfer-cli           # command line
```

## Verification

All results except the throughput were produced on 2026-12-22 (throughput: 2026-12-10) in a cloud VM (Linux 6.18, 4 vCPU Intel Xeon @ 2.10 GHz shared with other jobs, rustc 1.97.0, Node 22.24.0, Playwright 1.63.0 with Chromium, WebKitGTK through tauri-driver under Xvfb). All test data is synthetic and created in temporary folders that are deleted afterwards. All network tests use 127.0.0.1 with OS-assigned ports or ports 47150–47161.

| Suite | Command | Result |
|---|---|---|
| Core unit tests (identity file permissions, verification code, pairing code encoding and typo detection, path validation with a list of 34 attack names, symlinks, suffix naming, free space, database and its migration, protocol messages, hidden characters and links in texts) | `cargo test -p opentransfer-core --lib` | 20 passed |
| Transfer integration (two hosts in one process over 127.0.0.1: file and folder transfer with matching checksums, decline and withdraw, unpaired peer refused on both sides, wrong pinned key refused, man in the middle at the stored address refused, unpair, wrong code / wrong key / rejection in pairing, unsafe paths from a malicious raw QUIC client refused before asking) | `cargo test -p opentransfer-core --test transfer` | 5 passed |
| Fault injection (interrupted transfer resumes and verifies, changed source restarts, abort before a full chunk, cancel by receiver and by sender leave a safe state, corrupted chunk detected, files for several devices hashed once while one receiver breaks) | `cargo test -p opentransfer-core --features fault-injection --test faults` | 7 passed |
| Texts (no content before approval, in the state, history, log or data folder; decline, withdraw, length limit; malformed offers and unrequested content refused; saving never overwrites or follows symlinks; four recipients of which one accepts, one declines, one is off and one is cancelled; a peer that knows only the message set of the first version refuses a text clearly and still exchanges files both ways) | `cargo test -p opentransfer-core --test text` | 6 passed |
| Service (settings validation, discovery off by default, receive switch opens and closes the port, unsafe local names) | `cargo test -p opentransfer-core --test service` | 3 passed |
| CLI: two `opentransfer serve` processes pair and transfer | `cargo test -p opentransfer-cli` | 1 passed |
| Compatibility with a real build of the first version: a text ends with "needs a newer version", files work both ways | `OPENTRANSFER_OLD_BIN=<old opentransfer> cargo test -p opentransfer-cli -- --ignored` | 1 passed |
| Tauri commands with the Tauri mock runtime (not a GUI test), including that only a received web address can be opened | `cargo test -p opentransfer-app` | 3 passed |
| Frontend unit tests | `npm test` (vitest) | 15 passed |
| Browser end-to-end (Vite + Chromium, the UI's host is a real `opentransfer serve` process behind the dev bridge, the other devices are CLI processes) | `node e2e/ui.e2e.mjs` | 17 passed, 0 failed |
| Native GUI (built debug app, WebKitGTK, Xvfb): pairs with a CLI peer started by the test, receives a 2 MiB file after approval in the dialog, compares the file on disk byte by byte and the checksum shown with the sender's, receives a text, copies it, pastes it with "From clipboard" and sends it back | `xvfb-run -a -s "-screen 0 1280x800x24" node e2e/native.e2e.mjs` | 4 passed, 0 failed |
| Lint | `cargo clippy --locked --workspace --all-targets -- -D warnings` (also with `--features opentransfer-core/fault-injection`), `cargo fmt --all --check`, `npm run typecheck` | clean |

The browser test pairs through the UI (code shown in the browser, entered by the CLI peer, verification codes compared), checks that a typing error and "Codes differ" store nothing, receives a file and a folder after approval and compares the files on disk and the checksum with the sender's, declines a request (nothing written), sends a folder from the UI to the CLI peer, checks settings validation, unpairs and verifies that the old peer is then refused and the refusal is logged, and checks the German UI with Swiss formats. For texts it checks that the content is nowhere in the page before approval, that HTML and hidden characters appear as text, that nothing is copied, saved or opened without a click, the link confirmation with a look-alike host, sending from the clipboard to two devices of which one declines, and sending files to two devices of which one is cancelled.

### Measured throughput

Release build, one sender and one receiver host in the same process over 127.0.0.1, one synthetic 1 GiB file, `cargo test --release -p opentransfer-core --test throughput -- --ignored --nocapture` (raw output):

```
size 1073741824 bytes (1024 MiB)
sender hashing + offer 0.408 s (2509.0 MiB/s)
transfer after approval 4.949 s (206.9 MiB/s)
total 5.357 s (191.2 MiB/s)
independent re-hash 1.053 s
checksum 8cdd9cc593868c703156a526cab3edd6c0c90900c3882f5dfec37e28f8eada3d
```

One run only, on a shared 4-vCPU VM where the sender, receiver, encryption and disk writes compete for the same CPUs; loopback has no real network limits. Real LAN throughput was not measured.

Screenshots in `docs/screenshots/`: browser screenshots (Chromium via Playwright, the dev bridge with a CLI peer) in light at 1280×720 and dark at 1280×720, 1920×1080, 2560×1440, 3440×1440 and 3840×2160, and the text dialogs at 1280×720; `opentransfer-native-linux-xvfb.png` is from the native test.

## Not verified

- No run on Windows or macOS. `cargo check --target x86_64-pc-windows-msvc` could not run here because `ring` needs the MSVC tools (`lib.exe`) to build its C and assembly code. The CI workflow runs the tests and the native test on Windows.
- Opening a link in a real browser was not tested; the tests replace the program that opens it.
- Discovery (mDNS) was not tested: there is no automated test, and it was not tried on a real network, because the tests must stay on 127.0.0.1.
- Transfers between two real machines on a LAN, IPv6 addresses, and firewall prompts were not tested.
- The QR code was rendered but not scanned with a camera.
- Accessibility was not checked with a screen reader.

## Limitations

- Both devices must be able to reach each other's UDP port; there is no relay. On Windows the firewall may ask for permission the first time receiving is switched on.
- The address of a paired device is stored; if it changes (DHCP), use "Change address" or discovery.
- Resume works per file at 1 MiB granularity and only for the same sender, path, size and hash.
- Symbolic links and special files in sent folders are skipped (listed in the preview). Empty folders are created. File times and permissions are not transferred.
- At most 100,000 files per transfer.
- A text that contains more than one address, or an address and other words, has no "Open link" button. Addresses over 2000 characters have none either.
- An interrupted text is not resumed; send it again.
- With several recipients, all files are read once per recipient while sending; only the hashing before the request is shared.
- If the app is closed during a transfer, the transfer is marked interrupted and can be resumed by sending again.

## Layout

- `crates/opentransfer-core`: identity, pairing code, TLS verifiers, protocol, transfer engine, path safety, discovery, SQLite store, and the command dispatcher (`service.rs`) used by the CLI and the app. Feature `fault-injection` is only for tests.
- `crates/opentransfer-cli`: the `opentransfer` command; hidden `ipc <cmd> <json>` and `serve` (JSON lines) commands used by tests and the dev bridge.
- `app/src-tauri`: the desktop shell; `app/src`: React UI (`@openui/react`); `app/e2e`: browser and native tests and the dev bridge (`/__bridge/<cmd>`, only active when `OPENTRANSFER_BRIDGE_DATA` is set).

## Dependencies and licences

| Dependency | Version | Licence |
|---|---|---|
| quinn | 0.11.12 | MIT or Apache-2.0 |
| rustls | 0.23.48 | Apache-2.0 or ISC or MIT |
| ring | 0.17.14 | Apache-2.0 AND ISC |
| rcgen | 0.14.12 | MIT or Apache-2.0 |
| x509-parser | 0.18.1 | MIT or Apache-2.0 |
| blake3 | 1.8.9 | CC0-1.0 or Apache-2.0 or Apache-2.0 WITH LLVM-exception |
| rusqlite (bundled SQLite, public domain) | 0.43.0 | MIT |
| mdns-sd | 0.22.1 | MIT or Apache-2.0 |
| if-addrs | 0.16.0 | MIT or BSD-3-Clause |
| fs4 | 1.1.1 | MIT or Apache-2.0 |
| qrcode | 0.15.0 | MIT or Apache-2.0 |
| data-encoding | 2.11.1 | MIT |
| url | 2.5.9 | MIT or Apache-2.0 |
| tokio | 1.54.1 | MIT |
| serde, serde_json | 1.0 | MIT or Apache-2.0 |
| clap | 4.6.10 | MIT or Apache-2.0 |
| anyhow | 1.0.105 | MIT or Apache-2.0 |
| tauri, tauri-plugin-dialog | 2.13.0, 2.9.0 | MIT or Apache-2.0 |
| React, Vite | 19, 8 | MIT |
| OpenUI (`incubator/openui`) | | Apache-2.0 |

## Licence

Apache-2.0, see `LICENSE`.
