# OpenDriver

Status: functional prototype, version 0.1.0. Licence: Apache-2.0.

OpenDriver is a **read-only** device and driver inventory for Windows and Linux. It lists devices with their driver, flags devices that have a problem code and drivers that are not signed, explains Windows Device Manager problem codes in English and German, and exports the list as CSV or JSON.

**OpenDriver does not install, update, replace or download drivers.** It has no "update driver", "scan for updates", "uninstall", "disable" or "rollback" functions, makes no network connections and starts no external programs. It only reads, and changes nothing on the computer. The same statement is shown in the window, in the About dialog and in every JSON export (`read_only`). A test (`crates/opendriver-core/tests/safety.rs`) checks that the core source contains no process start, no `pnputil`/`devcon`/SetupAPI install calls (`UpdateDriverForPlugAndPlayDevices`, `DiInstallDriver`, `SetupDiCallClassInstaller`, `SetupCopyOEMInf`), no `modprobe`/`insmod`/`rmmod`, no writes to sysfs `bind`/`unbind`/`new_id`/`remove_id` and no HTTP client or URLs. A browser test checks that no button or menu item is labelled install, update, replace, download, disable, remove and similar.

## What it reads

### Windows (WMI)

Two read-only WMI queries in `root\cimv2` through the `wmi` crate (`crates/opendriver-core/src/live.rs`):

| Query | Fields used |
|---|---|
| `Win32_PnPEntity` | `DeviceID`, `Name`, `PNPClass`, `Manufacturer`, `ConfigManagerErrorCode`, `Status`, `Service`, `Present` (retried without `Present` on older systems), `HardwareID` |
| `Win32_PnPSignedDriver` | `DeviceID`, `DeviceName`, `DeviceClass`, `DriverProviderName`, `DriverVersion`, `DriverDate`, `InfName`, `Signer`, `IsSigned`, `Manufacturer` |

Rows are joined on `DeviceID` (case-insensitive). A driver row without a matching device is still listed with status "unknown". Interpretation:

- `ConfigManagerErrorCode` 0 = OK; 45 = not present (device not connected, driver still installed); 28 = no driver; any other code = problem. The code is shown with the Device Manager meaning (table of codes 1–54 in `text.rs`, English and German).
- `IsSigned = false` = flagged as unsigned. If WMI does not report signing, the value is shown as "not reported by the source", not guessed.
- `DriverDate` (CIM datetime) is shown as a date only.

A WMI error (for example access denied) is shown as a read error in a banner; nothing is invented.

**Device classes.** `PNPClass` and `DeviceClass` do not always use the same spelling (for example `Net` from `Win32_PnPEntity` and `NET` from `Win32_PnPSignedDriver`). Classes that differ only in letter case (and surrounding spaces) are one class: the spelling used by most devices is shown; on a tie, the spelling seen first (device rows come before driver-only rows). A device whose reported spelling differs keeps it as "Class as reported" in the detail pane and as `class_reported` in the JSON export; the CSV export has the unified class. The same grouping is applied to the Linux list and, as a safeguard, in the class navigation of the app.

### Linux (sysfs and procfs)

- Devices: every entry in `/sys/bus/*/devices/` except internal buses (cpu, memory, node, clocksource, workqueue and similar). Name from `pci.ids`/`usb.ids` (from `/usr/share/hwdata`, `/usr/share/misc` or `/usr/share`) or from sysfs attributes; class from the PCI/USB class code.
- Driver: the `driver` symlink of the device; module from `driver/module`. A driver without a module is shown as built into the kernel.
- `modalias` and `uevent` for each device; PCI and USB IDs as hardware IDs.
- Loaded modules: `/proc/modules` (size, reference count, users, state, taint flags) and `/sys/module/<name>/{version,srcversion,taint}`.
- Flags: devices with a `modalias` but no driver are listed as "no driver"; they are only flagged on buses where a driver is expected (pci, usb, hid, scsi, virtio and others), not on ACPI or platform nodes. A module with taint flag `E` is marked unsigned; any taint (`P`, `O`, `E`, …) is marked "tainted" with the meaning of each letter.
- If `/proc/modules` cannot be read, the error is shown and the module list stays empty.

Environment variables for tests: `OPENDRIVER_SYS_ROOT`, `OPENDRIVER_PROC_MODULES` and `OPENDRIVER_IDS_DIR` point the Linux reader at a synthetic tree; the data is then labelled as fixture ("sysfs tree at …").

### Synthetic Windows example

File > Synthetic Windows example (or the Data selector) loads a hand-written WMI fixture (`crates/opendriver-core/fixtures/windows-wmi-synthetic.json`, 25 devices with problem codes 10, 22, 28, 31 and 45 and one unsigned driver). It is labelled as fixture data in a banner and in the status bar; it is not read from a real computer. In the desktop app, File > Open WMI fixture file… loads another file in the same format.

## Export

File > Export CSV… (Ctrl+E) / Export JSON…. CSV has one row per device (UTF-8 with BOM, CRLF, cells starting with `= + - @` are prefixed with `'` so spreadsheets do not run them as formulas). JSON contains the whole inventory: devices, modules, read errors, source, time and the read-only statement. The default file is `<data>/exports/opendriver-<UTC time>.<csv|json>`. An existing file is never overwritten unless it was chosen in the desktop save dialog (which asks) or `--overwrite` is given on the command line. Files are written to a temporary name and renamed.

## User interface

Menu bar, toolbar (refresh, export, data source, search, status filter), left navigation with counts (all devices, problem devices, unsigned drivers, no driver, not present on Windows; tainted drivers and loaded modules on Linux; device classes), a dense device table (problem rows marked, provider/bus columns hidden when the table is narrow), a module table on Linux, a detail pane (problem code and meaning, all properties, hardware IDs; for modules: taint meanings, users and bound devices), status bar. Light/dark/system theme, English (en-GB formats) and German (de-CH formats, 03.12.2026, 1’234.5). Keyboard: F5 refresh, Ctrl+F search, Ctrl+E export, Ctrl+1…7 views, arrow keys/Home/End in tables, context menu "Copy name / device ID / hardware ID / driver name". Panes are resizable.

## Command line

```
opendriver devices [--json] [--flagged]      # this computer
opendriver modules                           # Linux loaded modules
opendriver --example devices                 # synthetic Windows fixture
opendriver --fixture wmi.json --lang de devices
opendriver export --format csv|json [--out FILE] [--overwrite]
```

`ipc <cmd> <json>` is hidden and used by the dev bridge.

## Build and test

```
export CARGO_TARGET_DIR=/home/user/cargo-target-new   # shared target of the new apps; CI uses ./target
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy --target x86_64-pc-windows-msvc -p opendriver-core -p opendriver-cli --all-targets -- -D warnings
cd app && npm ci && npm run typecheck && npm test && npm run build
node e2e/ui.e2e.mjs                                   # browser e2e (Vite 5207 + CLI bridge), SHOTS=<dir> for screenshots
npx tauri build --debug --no-bundle
xvfb-run -a -s "-screen 0 1280x800x24" node e2e/native.e2e.mjs   # native GUI test (WebDriver port 4514)
```

Results on the development container (Linux x86_64, Rust 1.97, Node 24, Playwright 1.63 Chromium, WebKitGTK via tauri-driver), 09.12.2026; re-run on 10.12.2026 after the class grouping fix with `CARGO_TARGET_DIR=/home/user/cargo-target-new` (counts below are from the re-run):

- Rust: 15 tests passed (core: 2 unit tests of the case-insensitive class grouping with synthetic device lists, 4 Windows interpretation and export tests on the fixture (the fixture test now also checks that `Net`/`NET` form one class of 6 devices), 2 Linux tests on a synthetic sysfs tree in a temp folder, 1 safety test; CLI: 3; mock runtime: 3, not GUI tests). One more test (`live_wmi_inventory`) only runs on Windows and is not verified here.
- vitest: 9 passed (one new: class grouping and class filter on a synthetic device list with `Net`/`NET`/`net `, `USB`/`Usb`, `DISPLAY`/`Display`).
- Browser e2e (Chromium, CLI bridge with a synthetic sysfs tree and the Windows fixture, not a GUI test): 11 passed (the class check now expects no separate `NET` class, 6 devices under `Net`, and "Class as reported: NET" in the detail pane).
- Native GUI test (real Tauri window in Xvfb via WebDriver): 5 passed on Linux; the live part read 72 devices from the container's `/sys` (the container has no `/proc/modules`, shown as a read error). Windows: not verified here (runs in CI).
- `cargo clippy --workspace --all-targets -D warnings` and `cargo fmt --check` clean on Linux (10.12.2026). The `x86_64-pc-windows-msvc` clippy/check was run on 09.12.2026 only and not repeated after this change (the change has no platform-specific code). Windows linking and running: not verified here.

## Screenshots

`docs/screenshots/opendriver-browser-*.png` are **browser screenshots** (Chromium via the CLI bridge): Linux devices and modules from a synthetic sysfs tree, the synthetic Windows example in light (1280×720, also German) and dark at 1280×720, 1920×1080, 2560×1440, 3440×1440 and 3840×2160. `opendriver-native-linux-*.png` come from the native GUI test (WebKitGTK in Xvfb); `-live` shows the container's real `/sys`. All Windows content in screenshots is the synthetic fixture.

## Limitations

- Windows values have been checked against the fixture only; no real Windows machine was used here. The Windows CI run is the first real read.
- Windows: no driver files, driver store packages, driver rank or catalog details; "signed" is what `Win32_PnPSignedDriver.IsSigned` reports. Hidden/non-present devices depend on what WMI returns.
- Linux: signature state is only known through the module taint flag `E`; built-in drivers have no version. Device names depend on the installed `pci.ids`/`usb.ids`.
- macOS: shows a "not available" notice and no devices.
- Class grouping folds case with Unicode lower-casing; it was tested with synthetic device lists and the synthetic WMI fixture only, not with a real Windows inventory. Two genuinely different classes whose names differ only in case would be shown as one.

## CI verification

Last verified run before this section was written: [48395453144](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48395453144) on commit 4ddb047, conclusion success.

- (CI run before the class grouping fix; local re-run after it: 15 Rust, 9 vitest, 11 browser e2e, 5 native GUI; CI not yet re-run.)
- Linux (ubuntu-latest): 13 Rust tests, 8 vitest tests, 11 browser end-to-end tests, 5 native GUI tests (tauri-driver, Xvfb)
- Windows (windows-latest runner): 12 Rust tests, 8 vitest tests, 5 native GUI tests (msedgedriver, WebView2); NSIS and MSI installers installed, started and uninstalled by the installer smoke test
- Rust counts include Tauri mock-runtime tests; those are not GUI tests.
- Windows was verified only on the GitHub runner (Windows Server, virtual hardware). Standard user: in full regression run [48407692138](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48407692138) a new local account in the Users group only installed the NSIS build per user (no administrator rights), the app ran for 20 s as that user with its WebView2 process, and the same user uninstalled it. Not verified: physical Windows 10/11 PCs, an interactive desktop session of a standard user, display scaling of 125-200 % (the runner display is 1024x768). See ecosystem/WINDOWS-MANUAL-TEST.md.
- Builds are unsigned development builds.

