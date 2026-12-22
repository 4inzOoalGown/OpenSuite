# OpenVault

**Unreviewed prototype. Do not store real passwords in OpenVault until an independent security review has been done.**
The code was written and tested by an AI agent. An AI-agent review is not a security audit, and no such audit has taken place.

OpenVault is a local-first password manager: one encrypted vault file on your computer, a desktop app (Tauri 2 + React) and a command-line tool (`openvault`). Version 0.1.0, licence Apache-2.0.

![Item list with details (browser screenshot, light, 1280×720)](docs/screenshots/openvault-light-1280.png)

## What it does

- **Encrypted vault**: one file, Argon2id key derivation, XChaCha20-Poly1305 authenticated encryption (format below). Atomic saves with a `.bak` copy of the previous version.
- **Logins and secure notes**: title, username, password, several addresses, notes, TOTP secret, folder, tags, favourite. The last 5 replaced passwords of a login are kept (password history).
- **Organisation**: folders (create, rename, delete, move items), tags, favourites, search over title, username, address, folder and tags, sortable columns.
- **Password generator**: characters (lower, upper, digits, symbols, avoid look-alikes, 4–128 characters) or passphrases (3–20 words from a 1’500-word list, separator, capitalisation, optional digit). Entropy is shown.
- **Strength analysis**: zxcvbn estimate while typing and per item; a local security report lists weak (score ≤ 2), reused, older than 365 days and `http://` logins. There is **no online breach lookup**; nothing leaves the computer.
- **TOTP (RFC 6238)**: SHA1/SHA256/SHA512, 6–8 digits, period 1–300 s. Codes with countdown in the item details and in a TOTP view. Secrets are entered by pasting an `otpauth://totp/…` address or a base32 secret, or from a QR code: a PNG or JPEG file the user picks, or an image pasted with Ctrl+V in the item editor. The secret then stands in the TOTP field and is saved only with the item.
- **Automatic locking**: after inactivity (1–720 min, default 5), after sleep/resume (see below), when the app closes, and manually (Ctrl+L). Locking drops and zeroizes the keys and decrypted items.
- **Clipboard**: copied values are cleared after a configurable time (5–600 s, default 30), but only if the clipboard still holds the copied value. Locking also clears it under the same condition.
- **Encrypted backups**: a copy of the vault in the same format and with the same master password, written to a new file (existing files are never overwritten).
- **User-authorised imports**: CSV files the user chooses (Chrome/Edge/Brave/Opera, Firefox, Safari/Apple Passwords, Bitwarden, KeePassXC, KeePass 2 and generic column names), with a preview that names the detected format and lists every problem row before anything is written. Duplicates (same title, username and host) can be skipped. A help text says where each browser has its export. After the import a message stays until it is closed: the CSV file is still unprotected on the disk and should be deleted. OpenVault does not delete it.
- **Plaintext CSV export**: only after an explicit "I understand that this file is not protected" confirmation in the app, or `--i-understand-plaintext` in the CLI.
- **Master password change**: re-wraps the vault key with a new salt and optionally new Argon2id parameters.
- **UI**: lock screen, item list, details pane, generator, TOTP view, security report, settings, import/export dialogs with warnings; English and German (Swiss formats: 03.12.2026, 1’234.50); light, dark or system theme; resizable panes; context menus; keyboard shortcuts.

## What it does not do

- It **never reads other applications** (browsers, password managers, key rings) by itself. Import works only on a file the user selects.
- **No KDBX import.** I did not find a maintained Rust crate whose KDBX 4 support I could verify within this work, so KDBX is skipped. Export a CSV from KeePass/KeePassXC instead.
- **No browser integration** (not implemented; design note below).
- **No synchronisation** (not implemented; design note below). The vault file can be placed in a folder that some other tool syncs, but concurrent changes are refused, not merged.
- No online breach checks, no cloud account, no telemetry, no network access at all.
- No QR codes from the camera or the screen, no QR codes with HOTP or an authenticator export (`otpauth-migration://`), no image with several different codes, no light-on-dark codes; such images are refused with a message.
- No HOTP (counter-based) codes, no attachments, no passkeys.
- Screen locking is not detected (see "Automatic locking").

## Browser exports

| Browser | Recognised by the header | Mapping |
| --- | --- | --- |
| Chrome, Edge, Brave, Opera | exactly `name,url,username,password`, optionally `note` | as named; an empty name becomes the host |
| Firefox | `url,username,password,httpRealm,formActionOrigin,…` | title from the host; `timePasswordChanged` becomes the date of the password; the other columns are not imported |
| Safari, Apple Passwords | `Title,URL,Username,Password,Notes,OTPAuth` | `OTPAuth` becomes the TOTP secret; a value that is not valid is listed and the login is imported without it |

Rows whose address starts with `chrome://` (such as `chrome://FirefoxAccounts`), `about:`, `resource://` or `moz-extension://` are browser-internal; they are skipped and listed. Firefox logins have no title of their own, so two logins with the same host and username count as duplicates; clear "Skip items that already exist" to import both.

## Building and running

Requirements: Rust 1.89+ (tested with 1.97.0), Node.js 22 (tested with 22.23.5), and on Linux the Tauri 2 system libraries (`libwebkit2gtk-4.1-dev`, `librsvg2-dev`).

```sh
cd incubator/openvault
cargo build -p openvault-cli            # CLI: target/debug/openvault
cd app && npm ci
npm run tauri dev                       # desktop app with Vite on port 5232
npx tauri build --debug --no-bundle     # debug desktop binary: target/debug/openvault-app
```

The vault is stored in `vault.ovault` inside the app data folder: `%LOCALAPPDATA%\org.openecosystem.openvault` on Windows, `$XDG_DATA_HOME/org.openecosystem.openvault` or `~/.local/share/org.openecosystem.openvault` on Linux. `OPENVAULT_VAULT=<file>` (or `--vault <file>` in the CLI) uses another file.

CLI examples (the master password is read from the terminal without echo, or as lines from standard input with `--password-stdin`):

```sh
openvault init                                   # Argon2id 64 MiB, 3 passes, 1 lane
openvault add "Example mail" --username anna@example.test --url https://mail.example.test
openvault list
openvault get <id> --field password              # prints the secret; use with care
openvault totp <id>
openvault generate --words 6
openvault report
openvault import export.csv                      # preview only
openvault import export.csv --commit
openvault backup /media/usb/vault-copy.ovault
openvault export-csv out.csv --i-understand-plaintext
openvault passwd
openvault bench --items 10000                    # synthetic data in a temporary folder
```

## Tests

All test data is synthetic and created in temporary folders.

```sh
cargo test --workspace                           # unit, integration, CLI and mock-runtime tests
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
cd app
npm run typecheck && npm test && npm run build   # TypeScript and vitest
node e2e/ui.e2e.mjs                              # browser e2e (Playwright, dev bridge on port 5262; SHOTS=<dir> for screenshots)
npx tauri build --debug --no-bundle
xvfb-run -a -s "-screen 0 1280x800x24" node e2e/native.e2e.mjs   # native GUI via tauri-driver (port 4564)
```

Results of the last local run (Linux, 2026-12-22; the native GUI test was last run on 2026-12-10, before browser exports and QR codes were added):

| Suite | Command | Result |
| --- | --- | --- |
| Core unit tests | `cargo test -p openvault-core --lib` | 21 passed |
| Vault format (round trip, every header byte, ciphertext, tag, truncation, payload swap, password change, wrong password) | `tests/format.rs` | 10 passed |
| Atomic write fault injection (crash after every step, failed write, backup, changed-on-disk, file mode 0600) | `tests/atomic.rs` | 5 passed |
| Service (locking, sleep detection, clipboard clearing, items, folders, import including browser exports, TOTP from a QR image, export, settings, errors without secrets) | `tests/service.rs` | 18 passed |
| QR images (PNG/JPEG pixel formats, refused codes, several codes, size limits, damaged files, image full of finder patterns) | `tests/qr.rs` | 7 passed |
| Generator (chi-square uniformity, sets, passphrases) | `tests/generator.rs` | 6 passed |
| CLI | `crates/openvault-cli/tests/cli.rs` | 5 passed |
| Mock-runtime tests (Tauri IPC with `tauri::test`; not GUI tests) | `app/src-tauri/tests/commands.rs` | 3 passed |
| vitest (i18n completeness incl. every core error code, formats, filtering, sorting) | `npm test` | 14 passed |
| Browser e2e (Chromium via Playwright, real CLI service through the dev bridge) | `node e2e/ui.e2e.mjs` | 18 passed |
| Native GUI (WebKitGTK via tauri-driver under Xvfb) | `node e2e/native.e2e.mjs` | 6 passed |

Not run locally: the Windows native GUI test and Windows `cargo test` (the CI workflow runs them); `cargo check --target x86_64-pc-windows-msvc -p openvault-core -p openvault-cli --all-targets` passed, the app crate was not cross-checked.

The RFC 4226 and RFC 6238 test vectors (SHA1, SHA256, SHA512) are unit tests in `totp.rs`; the browser e2e test additionally computes the expected code with Node's HMAC and compares it with the UI.

## Measured performance

Environment: 4 vCPU Intel Xeon @ 2.10 GHz (virtual machine), 15 GiB RAM, Linux 6.18, rustc 1.97.0. **Debug build** (`cargo build`) with `opt-level = 3` only for the crypto crates, zxcvbn and its regex dependencies (see `Cargo.toml`); release builds were not measured because of disk limits. Raw output of `openvault bench --items 10000`:

```
kdf argon2id m=65536 KiB t=3 p=1: create empty vault 146 ms
key derivation only, run 1: 173 ms
key derivation only, run 2: 145 ms
key derivation only, run 3: 164 ms
import 10000 items (CSV parse, strength scoring, encrypt, atomic save): 7252 ms
vault file: 3879997 bytes
unlock run 1: total 1255 ms (read file excluded; key derivation + decrypt + parse 1249 ms)
save run 1 (10000 items, change check + encrypt + verify + backup + atomic replace): 2327 ms
list run 1: 10000 items in 67 ms
unlock run 2: total 1138 ms (read file excluded; key derivation + decrypt + parse 1133 ms)
save run 2 (10000 items, change check + encrypt + verify + backup + atomic replace): 2918 ms
list run 2: 10000 items in 99 ms
unlock run 3: total 1048 ms (read file excluded; key derivation + decrypt + parse 1044 ms)
save run 3 (10000 items, change check + encrypt + verify + backup + atomic replace): 2106 ms
list run 3: 10000 items in 81 ms
```

In two runs the native GUI test printed "create + first unlock in the UI" 274 ms and 634 ms, and "unlock in the UI" 467 ms and 505 ms, for a one-item vault (debug app, WebKitGTK under Xvfb; these times include UI polling). With 10’000 items, unlocking (about 1.0–1.3 s) and saving (about 2.1–2.9 s) are dominated by JSON (de)serialisation in the unoptimised debug build; a release build should be faster, but this was not measured. Every change rewrites the whole vault file.

## Security design

### Cryptography

No custom cryptography. The building blocks are RustCrypto and related crates that are widely used and maintained. **Their audit status was not verified for this work** (I cannot name an audit that covers the exact versions used).

| Purpose | Crate (version) | Licence |
| --- | --- | --- |
| Key derivation: Argon2id v1.3 | `argon2` 0.6.0 | MIT OR Apache-2.0 |
| Authenticated encryption: XChaCha20-Poly1305 | `chacha20poly1305` 0.11.0 | Apache-2.0 OR MIT |
| Random numbers (OS CSPRNG) | `getrandom` 0.4.4, `rand` 0.10.5 (`SysRng`, `unbiased`) | MIT OR Apache-2.0 |
| Zeroizing secrets | `zeroize` 1.9.2 | Apache-2.0 OR MIT |
| Constant-time comparison | `subtle` 2.6.1 | BSD-3-Clause |
| QR code images (not cryptography): decode PNG/JPEG, find and read codes | `image` 0.25.10 (only `png` and `jpeg`), `rqrr` 0.11.0 | MIT OR Apache-2.0; `rqrr`: (MIT OR Apache-2.0) AND ISC |
| TOTP HMAC | `hmac` 0.13.0, `sha1` 0.11.0, `sha2` 0.11.3 | MIT OR Apache-2.0 |

### Key derivation parameters

Argon2id with a random 32-byte salt per vault (new salt on every master password change). Default: **64 MiB memory, 3 passes, 1 lane**, 32-byte output. Accepted range: memory 8–1024 MiB (and at least 8 × lanes), passes 1–20, lanes 1–8. Values below 64 MiB or a single pass count as weak: the app and CLI refuse them unless the user confirms explicitly (`--allow-weak-kdf`). The settings dialog can calibrate the number of passes so that one derivation with the chosen memory takes about one second on the current computer (`calibrate`); it never suggests fewer than 3 passes. Parameters read from a file are checked against the same bounds before any derivation, so a tampered file cannot request gigabytes of memory.

### Vault file format (version 1)

All integers little-endian. Header (169 bytes):

| Offset | Size | Field |
| --- | --- | --- |
| 0 | 8 | magic `OVLT\r\n\x1a\n` |
| 8 | 2 | format version = 1 |
| 10 | 1 | KDF id = 1 (Argon2id v0x13) |
| 11 | 4 | memory in KiB |
| 15 | 4 | passes |
| 19 | 4 | lanes |
| 23 | 1 | salt length = 32 |
| 24 | 32 | salt |
| 56 | 1 | cipher id = 1 (XChaCha20-Poly1305) |
| 57 | 16 | random vault id |
| 73 | 24 | nonce of the wrapped key |
| 97 | 48 | vault key (32 bytes) encrypted with the password-derived key, plus tag |
| 145 | 24 | nonce of the payload |

Then the payload ciphertext and its 16-byte tag. The vault key is random (OS CSPRNG) and wrapped with the Argon2id output; the associated data of the key wrap is header bytes 0–72, the associated data of the payload is the whole 169-byte header, so every header byte is authenticated (tested byte by byte). The payload is JSON (`format`, `created`, `items`, `folders`, `settings`). A fresh payload nonce is drawn for every save; random 192-bit nonces make reuse negligible.

Error handling: an unknown magic gives "not an OpenVault vault", an unknown version or algorithm id gives a clear "unsupported" error, a failed key unwrap gives "wrong master password, or the vault file is damaged" (the two cannot be distinguished cryptographically), and a failed payload authentication after a successful key unwrap gives "damaged or modified". Changing the master password re-wraps the same vault key; the payload is re-encrypted with a new nonce.

### Saving

Every change is written to a temporary file next to the vault (mode 0600 on Unix), flushed with `fsync`, read back, compared and decrypted again. Then the previous vault is copied to `vault.ovault.bak` (also via temporary file and `fsync`), the temporary file is renamed over the vault, and the folder is synced on Unix. If anything fails before the rename, the old vault stays untouched and the in-memory state is restored from disk. Fault injection after every step is tested. Before each save OpenVault compares the file with the version it loaded; if another program changed it, nothing is written ("changed on disk").

### Secrets in memory, logs and the UI

- Keys, passwords, notes and TOTP secrets are held in `Zeroizing`/`ZeroizeOnDrop` types and wiped when the vault is locked or dropped. This is best effort: copies made by `serde_json`, the OS, the WebView's JavaScript engine and the clipboard are outside this control.
- Error messages never contain secrets (tested); file errors contain only the path and error kind.
- The list view and item details receive metadata only (`has_password`, length, strength). A secret reaches the WebView only when the user clicks Show or Copy; shown values are hidden again after 30 s, on selection change and on lock. Copying passes the secret from the Rust side directly to the clipboard.
- The clipboard is written with "exclude from history" hints where `arboard` supports them: Windows clipboard history and cloud clipboard, the KDE `x-kde-passwordManagerHint` on Linux, and the `arboard` history exclusion on macOS. Other clipboard managers may still record the value.
- CSV import files are read into zeroizing buffers; the app reminds the user to delete the plaintext file.
- QR images are decoded in the Rust core, never written to disk or logged, and only while the vault is unlocked. Limits: 10 MiB, 10’000 pixels per side, 24 megapixels, 256 MiB decoder memory, 10 s of search. The file bytes, the pixels and the decoded text are in zeroizing buffers; working memory inside the `image` and `rqrr` crates is not wiped. A picked file is read by the core and does not pass through the WebView; a pasted image does, and it also stays on the system clipboard. As with a pasted address, the secret then is in the TOTP field of the editor.
- The desktop app wipes the arguments of every command after it has run; copies made by the IPC layer are outside this control.

### Automatic locking per operating system

- **Inactivity**: the UI reports key, pointer and wheel events (at most every 10 s); every non-passive command counts as activity. A ticker thread in the Rust process checks every second. Works the same on all systems.
- **Sleep/resume**: detected when the wall clock jumps by more than 30 s between two ticks of that one-second ticker (the process was suspended). This works on Windows, Linux and macOS without system hooks but can also trigger if the process was stopped for other reasons. It can be turned off in the settings.
- **Screen lock**: not detected in this version on any system (it would need `WTSRegisterSessionNotification` on Windows, logind/D-Bus on Linux and distributed notifications on macOS).
- **App exit**: the vault is locked on `ExitRequested`/`Exit`.

### Test hooks

`OPENVAULT_TEST_MODE=1` enables two extra commands used by the automated tests: `clipboard_test` (returns the current clipboard text) and `test_idle` (overrides the inactivity time). `OPENVAULT_TEST_IDLE_MS` sets the override at start. These hooks are honoured by every build, so whoever can set environment variables for the app can read the clipboard through them; do not set them outside tests. The Vite dev bridge (`app/e2e/bridge.mjs`, only active when `OPENVAULT_BRIDGE_VAULT` is set) runs `openvault ipc-serve` with an in-memory clipboard for browser tests.

### Known limitations

- Unreviewed prototype; see the warning at the top.
- CSV export does not neutralise spreadsheet formulas (cells starting with `=`, `+`, `-`, `@`).
- Import column mappings (browsers, Bitwarden, KeePassXC, KeePass 2) are based on the public export formats, not verified against all versions. The menu paths in the help text can differ between browser versions.
- The passphrase word list (`crates/openvault-core/src/words.txt`, 1’500 common English words) was written for this project and is covered by the project licence.
- The whole vault is re-encrypted and rewritten on every change; very large vaults are slow in debug builds (see measurements).
- Memory zeroization is best effort (see above); the WebView keeps JavaScript strings until garbage collection.
- The status bar and lock screen show the vault path; the security report and TOTP view show titles and usernames (not secrets).

## Design notes for features that are not implemented

**Browser integration (not implemented).** A possible design is a WebExtension talking to a native messaging host (`openvault native-host`) registered per browser. The host would only answer for an unlocked vault, only return a credential after an explicit user confirmation in the desktop app for the exact origin, match on the registrable domain of stored addresses, and never offer autofill on `http://` or in cross-origin frames. The extension would get no list access. All of this needs its own review.

**User-controlled synchronisation (not implemented).** The format is prepared for it: each vault has an id and each item has `rev` and `updated`. A design would be a user-chosen folder or WebDAV target holding the encrypted file, a three-way merge per item id on the decrypted payloads (last-writer-wins per field with conflict copies), and no server that ever sees plaintext. Until then the vault refuses to overwrite a file changed by another program.

## Screenshots

Browser screenshots (Chromium via the dev bridge, synthetic data) are in `docs/screenshots/`: `openvault-light-1280.png`, `openvault-dark-1280.png`, `-1920`, `-2560`, `-3440`, `-3840`, and light 1280×720 views of the lock screen, item dialog, details, generator, import, report, export, settings and German UI; `openvault-qr-de-dark-1280.png` and `openvault-import-firefox-de-dark-1280.png` show the QR code and browser import in German. `openvault-native-linux-*.png` were taken from the native app (WebKitGTK, Xvfb) by the native GUI test.

## Licences

OpenVault is licensed under Apache-2.0 (see `LICENSE`). Main dependencies besides the crypto crates above: Tauri 2.13 and `tauri-plugin-dialog` 2.9 (Apache-2.0 OR MIT), `arboard` 3.7.0 (MIT OR Apache-2.0), `zxcvbn` 3.1.2 (MIT), `csv` 1.4.0 (Unlicense OR MIT), `data-encoding` 2.11.1 (MIT), `image` 0.25.10 (MIT OR Apache-2.0), `rqrr` 0.11.0 ((MIT OR Apache-2.0) AND ISC), `qrcode` 0.15.0 (MIT OR Apache-2.0, tests only), `serde`/`serde_json` (MIT OR Apache-2.0), `clap` 4.6 (MIT OR Apache-2.0), `anyhow` (MIT OR Apache-2.0), `rpassword` 7.5.5 (Apache-2.0), `tempfile` (MIT OR Apache-2.0), React 19 (MIT), Vite (MIT), Playwright (Apache-2.0, tests only), OpenUI (shared UI kit of this repository).
