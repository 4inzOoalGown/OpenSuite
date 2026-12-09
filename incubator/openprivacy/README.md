# OpenPrivacy

Status: functional prototype, version 0.1.0. Licence: Apache-2.0.

OpenPrivacy is a **read-only** privacy inventory for Windows. For each item it shows where the value was read (registry path or query), the raw value, what the value means and how the user can change it in Windows Settings (as text).

**This version changes nothing on the system.** It has no fix buttons, makes no registry writes, does not change services or scheduled tasks, and never touches antivirus, firewall, Windows Update or any other protection. The same statement is shown in the window, in the About dialog and at the top of every exported report.

## What it reads (Windows)

| Item | Read from |
|---|---|
| Diagnostic data level | `HKLM\SOFTWARE\Policies\Microsoft\Windows\DataCollection\AllowTelemetry` (policy), `HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\DataCollection\AllowTelemetry` and `MaxTelemetryAllowed` (written by Settings) |
| Telemetry service DiagTrack | `HKLM\SYSTEM\CurrentControlSet\Services\DiagTrack\Start`, `DelayedAutostart` (stored start type only, not whether it runs now) |
| Advertising ID | `HKCU\…\AdvertisingInfo\Enabled`, policy `HKLM\SOFTWARE\Policies\Microsoft\Windows\AdvertisingInfo\DisabledByGroupPolicy` |
| Tailored experiences | `HKCU\…\Privacy\TailoredExperiencesWithDiagnosticDataEnabled`, policy `HKCU\Software\Policies\Microsoft\Windows\CloudContent\DisableTailoredExperiencesWithDiagnosticData` |
| Location, camera, microphone | `CapabilityAccessManager\ConsentStore\{location,webcam,microphone}` in HKLM (device) and HKCU (user), per-app subkeys, `NonPackaged` desktop apps with `LastUsedTimeStart/Stop`, policy `HKLM\SOFTWARE\Policies\Microsoft\Windows\AppPrivacy\LetAppsAccess*` |
| Activity history | policies `EnableActivityFeed`, `PublishUserActivities`, `UploadUserActivities` in `HKLM\SOFTWARE\Policies\Microsoft\Windows\System`. The per-user switch in Settings is **not** read in this version; the item says so. |
| Startup apps | `Run` and `RunOnce` in HKCU and HKLM, `HKLM\SOFTWARE\WOW6432Node\…\Run`, `Explorer\StartupApproved\{Run,Run32,StartupFolder}` (first byte 02 = enabled, 03 = disabled), the user and common Startup folders |
| Scheduled tasks (summary) | the read-only query `%SystemRoot%\System32\schtasks.exe /query /fo csv /nh` (started without a console window). Counts tasks under `\Microsoft\` and lists the others; status and next run time are shown as Windows reports them, in the Windows display language. |
| Default browser | `HKCU\Software\Microsoft\Windows\Shell\Associations\UrlAssociations\{https,http}\UserChoice\ProgId` (fallback `UserChoiceLatest`), name from a built-in ProgId table or `HKCR\<ProgId>\Application\ApplicationName` |

Registry keys are opened with `KEY_READ | KEY_WOW64_64KEY` through the `winreg` crate. A value that is missing is shown as "not present", a key that cannot be opened as "access denied" or with the error; nothing is guessed. A test (`crates/openprivacy-core/tests/safety.rs`) checks that the core source contains no registry write calls and starts no process other than the `schtasks /query` call.

## Linux

On Linux the window says: "Windows-only inventory; on Linux these checks are not available." It then shows two read-only Linux items, labelled as Linux:

- Autostart entries (XDG): `.desktop` files in `$XDG_CONFIG_HOME/autostart` (default `~/.config/autostart`) and `$XDG_CONFIG_DIRS/autostart` (default `/etc/xdg/autostart`), with `Hidden` and `X-GNOME-Autostart-enabled`; a user file replaces the system file of the same name.
- Default web browser (XDG): `x-scheme-handler/https` and `http` in `mimeapps.list`.

The button "Show synthetic Windows example" (also File > Synthetic Windows example) loads a built-in, hand-written Windows 11 fixture (`crates/openprivacy-core/fixtures/windows-11-synthetic.json`). It is labelled as fixture data in a banner, in the status bar and in exports; it is not read from a real computer. On the desktop app, File > Open fixture file… loads another fixture in the same format.

## Export

File > Export JSON… / Export HTML… (Ctrl+E). The default file is `<data>/exports/openprivacy-<UTC time>.<json|html>`. An existing file is never overwritten unless it was chosen in the desktop save dialog (which asks) or `--overwrite` is given on the command line. Files are written to a temporary name and renamed. The HTML report is self-contained and escapes all values.

## User interface

Menu bar, toolbar (refresh, export, data source, search, state filter), category navigation with counts, an items table, an entries table for the selected item (per-app permissions, startup entries, tasks) with its own filter, a detail pane (meaning, how to change it, every source with its raw value), status bar. Light/dark/system theme, English (en-GB formats) and German (de-CH formats, 03.12.2026, 1’234). Keyboard: F5 refresh, Ctrl+F search, Ctrl+E export, Ctrl+0…7 categories, arrow keys in tables, context menu "Copy value / Copy location".

## Command line

```
openprivacy inventory [--json]            # this computer
openprivacy --example inventory           # synthetic Windows fixture
openprivacy --fixture file.json --lang de inventory
openprivacy export --format html|json [--out FILE] [--overwrite]
```

`ipc <cmd> <json>` is hidden and used by the dev bridge.

## Build and test

```
export CARGO_TARGET_DIR=/home/user/cargo-target-new   # shared target of the new apps; CI uses ./target
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy --target x86_64-pc-windows-msvc -p openprivacy-core -p openprivacy-cli --all-targets -- -D warnings
cd app && npm ci && npm run typecheck && npm test && npm run build
node e2e/ui.e2e.mjs                                   # browser e2e (Vite 5206 + CLI bridge), SHOTS=<dir> for screenshots
npx tauri build --debug --no-bundle
xvfb-run -a -s "-screen 0 1280x800x24" node e2e/native.e2e.mjs   # native GUI test (WebDriver port 4512)
```

Results on the development container (Linux x86_64, 4 vCPU, Rust 1.97, Node 24, Playwright 1.63 Chromium, WebKitGTK via tauri-driver), 09.12.2026:

- Rust: 24 tests passed (core: 13 interpretation tests on fixtures, 4 Linux tests on temporary XDG folders, 1 safety test; CLI: 3; mock runtime: 3). One more test (`live_windows_inventory_reads_the_registry`) only runs on Windows and is not verified here.
- vitest: 8 passed.
- Browser e2e (Chromium, CLI bridge, not a GUI test): 11 passed.
- Native GUI test (real Tauri window in Xvfb via WebDriver): 5 passed on Linux. Windows: not verified here (runs in CI).
- `cargo clippy -D warnings` clean for Linux and for `x86_64-pc-windows-msvc` (core and CLI); `cargo check --target x86_64-pc-windows-msvc -p openprivacy-app` passes. Windows linking and running: not verified here.

## Screenshots

`docs/screenshots/openprivacy-browser-*.png` are **browser screenshots** (Chromium via the CLI bridge): Linux view, the synthetic Windows example in light (1280×720, also German) and dark at 1280×720, 1920×1080, 2560×1440, 3440×1440 and 3840×2160. `openprivacy-native-linux-*.png` come from the native GUI test (WebKitGTK in Xvfb). All Windows content in screenshots is the synthetic fixture.

## Limitations

- Windows values have been checked against the fixture only; no real Windows machine was used here. The Windows CI run is the first real read.
- The per-user activity history switch, the live running state of DiagTrack, scheduled task triggers/actions and the target of `.lnk` shortcuts are not read.
- Policies set through MDM (not registry policies) are not shown separately.
- `schtasks` output uses the OEM code page; non-ASCII task names may be shown with replacement characters.
- macOS: shows a "not available" notice and no items.

## CI verification

Last verified run before this section was written: [48395453508](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48395453508) on commit 4ddb047, conclusion success.

- Linux (ubuntu-latest): 24 Rust tests, 8 vitest tests, 11 browser end-to-end tests, 5 native GUI tests (tauri-driver, Xvfb)
- Windows (windows-latest runner): 25 Rust tests, 8 vitest tests, 5 native GUI tests (msedgedriver, WebView2); NSIS and MSI installers installed, started and uninstalled by the installer smoke test
- Rust counts include Tauri mock-runtime tests; those are not GUI tests.
- Windows was verified only on the GitHub runner (Windows Server, virtual hardware). Standard user: in full regression run [48407692138](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48407692138) a new local account in the Users group only installed the NSIS build per user (no administrator rights), the app ran for 20 s as that user with its WebView2 process, and the same user uninstalled it. Not verified: physical Windows 10/11 PCs, an interactive desktop session of a standard user, display scaling of 125-200 % (the runner display is 1024x768). See ecosystem/WINDOWS-MANUAL-TEST.md.
- Builds are unsigned development builds.

