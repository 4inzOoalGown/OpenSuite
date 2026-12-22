# OpenDriver

Status: functional prototype, version 0.1.0. Licence: Apache-2.0.

OpenDriver is a **read-only** device and driver inventory for Windows and Linux. It lists devices with their driver, flags devices that have a problem code and drivers that are not signed, explains Windows Device Manager problem codes in English and German, exports the list as CSV or JSON, shows what changed since an earlier snapshot, and gives a compact overview of the computer that can be copied as text.

**OpenDriver does not install, update, replace or download drivers.** It has no "update driver", "scan for updates", "uninstall", "disable" or "rollback" functions, makes no network connections and starts no external programs. It only reads, and changes nothing on the computer; it writes only its own snapshots and the exports you ask for. The same statement is shown in the window, in the About dialog and in every JSON export (`read_only`). A test (`crates/opendriver-core/tests/safety.rs`) checks that the core source contains no process start, no `pnputil`/`devcon`/SetupAPI install calls (`UpdateDriverForPlugAndPlayDevices`, `DiInstallDriver`, `SetupDiCallClassInstaller`, `SetupCopyOEMInf`), no `modprobe`/`insmod`/`rmmod`, no writes to sysfs `bind`/`unbind`/`new_id`/`remove_id` and no HTTP client or URLs. A browser test checks that no button or menu item is labelled install, update, replace, download, disable, remove and similar.

## What it reads

### Windows (WMI)

The device list comes from two read-only WMI queries in `root\cimv2` through the `wmi` crate (`crates/opendriver-core/src/live.rs`):

| Query | Fields used |
|---|---|
| `Win32_PnPEntity` | `DeviceID`, `Name`, `PNPClass`, `Manufacturer`, `ConfigManagerErrorCode`, `Status`, `Service`, `Present` (retried without `Present` on older systems), `HardwareID` |
| `Win32_PnPSignedDriver` | `DeviceID`, `DeviceName`, `DeviceClass`, `DriverProviderName`, `DriverVersion`, `DriverDate`, `InfName`, `Signer`, `IsSigned`, `Manufacturer`, `Location` (only to notice a changed USB port; retried without it) |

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

## What changed

The page "What changed" (German "Was hat sich geändert") compares two snapshots, or a snapshot with now (`crates/opendriver-core/src/snapshot.rs`).

- **Snapshots** are saved with "Save snapshot", and automatically once per start if something differs from the newest readable one. The automatic one is only for this computer, not for the example or a fixture file, and is skipped if no devices were read or if WMI reported an error.
- **Limit:** 50 per data source. The oldest automatic ones go first. Snapshots saved by hand are never dropped automatically; with 50 of them, nothing more is saved until you discard one ("Snapshots…" > "Discard…", asks first).
- **Files:** `<data>/snapshots/<source>/<UTC time>-<auto|manual>.json`, JSON with `format` and `version` (now 1), written to a temporary name and renamed, at most 16 MiB and 20,000 devices. A damaged, too large or newer file is listed as unreadable with the reason and cannot be selected. Each source has its own folder (`live`, `example`, `file-…`, `sysfs-…`) and the source is also stored in the file, so fixture data is never compared with real data.
- **Shown changes:** devices added and removed, moved, driver (service, version, date, provider, INF), status and problem code, signature (signed, signer). Grouped by device class, with a filter by kind of change and the search field; the detail pane shows every value before and after.
- **Matching** is by device ID, not case-sensitive. "Moved" is only shown when it is certain:
  - Windows: the same device ID with a USB serial number, and a different port number in `Location`. A different hub number alone is not reported, because hub numbers may be given out again.
  - Linux: the same USB vendor, product and serial number under another port, and only one such device before and after. The serial number is kept only as a hash. Filler such as `00000000` does not count.
  - Everything else is shown as removed and added. The same Linux port with another device in it is also removed and added.
- **Export:** Ctrl+E or File > Export changes as CSV… writes `<data>/exports/opendriver-changes-<UTC time>.csv` with one row per changed value (one row per added or removed device), with the same rules as the inventory export. It contains all changes of the comparison, not only the filtered ones; "now" is read again.

Snapshots contain device IDs. On Windows these can include USB serial numbers and Bluetooth addresses. They stay in the data folder.

## This computer

The page "This computer" (German "Dieser Computer") shows manufacturer and model, mainboard, BIOS/UEFI version and date, operating system, processor, memory, graphics cards with driver version and date, disks and network adapters. The text for a support request is shown next to it and copied with "Copy as text" (`crates/opendriver-core/src/computer.rs`).

**Not read for this page:** serial numbers, asset tags, UUIDs, computer name, user name, MAC and IP addresses. The page and the copied text say so. Tests check the queries and that such values in the test data do not reach the text.

| | Source |
|---|---|
| Windows | `Win32_ComputerSystem`, `Win32_BaseBoard`, `Win32_BIOS`, `Win32_OperatingSystem`, `Win32_Processor`, `Win32_PhysicalMemory`, `Win32_VideoController`, `Win32_NetworkAdapter` (physical only), `MSFT_PhysicalDisk` (`root\Microsoft\Windows\Storage`) or, if it returns nothing, `Win32_DiskDrive`; only the named columns |
| Linux | `/sys/class/dmi/id`, `/sys/firmware`, `/sys/block`, `/sys/class/net` (which device, not the interface name), the PCI list, `/proc/cpuinfo`, `/proc/meminfo`, `/proc/sys/kernel/osrelease`, `/etc/os-release` |

Missing values are shown as not available with the reason. On Linux, the memory modules can only be read by root, so only the usable memory is shown. Linux drivers have no date; drivers without their own version show the kernel version. Placeholders such as "To be filled by O.E.M." count as not reported.

## Export

File > Export CSV… (Ctrl+E) / Export JSON…. CSV has one row per device (UTF-8 with BOM, CRLF, cells starting with `= + - @` are prefixed with `'` so spreadsheets do not run them as formulas). JSON contains the whole inventory: devices, modules, read errors, source, time and the read-only statement. The default file is `<data>/exports/opendriver-<UTC time>.<csv|json>`. An existing file is never overwritten unless it was chosen in the desktop save dialog (which asks) or `--overwrite` is given on the command line. Files are written to a temporary name and renamed.

## User interface

Menu bar, toolbar (refresh, export, data source, search, status filter), left navigation with the pages "What changed" and "This computer" and with counts (all devices, problem devices, unsigned drivers, no driver, not present on Windows; tainted drivers and loaded modules on Linux; device classes), a dense device table (problem rows marked, provider/bus columns hidden when the table is narrow), a module table on Linux, a detail pane (problem code and meaning, all properties, hardware IDs; for modules: taint meanings, users and bound devices), status bar. Light/dark/system theme, English (en-GB formats) and German (de-CH formats, 03.12.2026, 1’234.5). Keyboard: F5 refresh, Ctrl+F search, Ctrl+E export, Ctrl+1…7 views, Ctrl+8 What changed, Ctrl+9 This computer, arrow keys/Home/End in tables, context menu "Copy name / device ID / hardware ID / driver name". Panes are resizable.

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

To test the overview on Linux, `OPENDRIVER_SYS_ROOT=<dir>/sys` also makes it read `<dir>/proc` and `<dir>/etc` instead of the real files.

Results on the development container (Linux x86_64, Rust 1.97, Node 24, Playwright 1.63 Chromium, WebKitGTK via tauri-driver), 09.12.2026; re-run on 10.12.2026 after the class grouping fix with `CARGO_TARGET_DIR=/home/user/cargo-target-new` (counts below are from the re-run):

- Rust: 15 tests passed (core: 2 unit tests of the case-insensitive class grouping with synthetic device lists, 4 Windows interpretation and export tests on the fixture (the fixture test now also checks that `Net`/`NET` form one class of 6 devices), 2 Linux tests on a synthetic sysfs tree in a temp folder, 1 safety test; CLI: 3; mock runtime: 3, not GUI tests). Two more tests (`live_wmi_inventory`, `live_wmi_computer`) only run on Windows and are not verified here.
- vitest: 9 passed (one new: class grouping and class filter on a synthetic device list with `Net`/`NET`/`net `, `USB`/`Usb`, `DISPLAY`/`Display`).
- Browser e2e (Chromium, CLI bridge with a synthetic sysfs tree and the Windows fixture, not a GUI test): 11 passed (the class check now expects no separate `NET` class, 6 devices under `Net`, and "Class as reported: NET" in the detail pane).
- 22.12.2026, with "What changed" and "This computer": 33 Rust tests passed (core: 2 unit, 8 overview, 8 snapshot and comparison, 4 Windows interpretation, 3 Linux tree, 1 safety; CLI: 4; mock runtime: 3), 10 vitest, 18 browser e2e, 6 native GUI tests on Linux. `clippy -D warnings` clean on Linux and, for core and CLI, also for `x86_64-pc-windows-gnu` (checked only, not linked or run).
- Native GUI test (real Tauri window in Xvfb via WebDriver): 5 passed on Linux; the live part read 72 devices from the container's `/sys` (the container has no `/proc/modules`, shown as a read error). Windows: not verified here (runs in CI).
- `cargo clippy --workspace --all-targets -D warnings` and `cargo fmt --check` clean on Linux (10.12.2026). The `x86_64-pc-windows-msvc` clippy/check was run on 09.12.2026 only and not repeated after this change (the change has no platform-specific code). Windows linking and running: not verified here.

## Screenshots

`docs/screenshots/opendriver-browser-*.png` are **browser screenshots** (Chromium via the CLI bridge): Linux devices and modules from a synthetic sysfs tree, the synthetic Windows example in light (1280×720, also German) and dark at 1280×720, 1920×1080, 2560×1440, 3440×1440 and 3840×2160. `opendriver-browser-changes-*` and `-computer-*` show the two new pages with the example; the changes in them come from a snapshot edited by the test. `opendriver-native-linux-*.png` come from the native GUI test (WebKitGTK in Xvfb); `-live` shows the container's real `/sys`. All Windows content in screenshots is the synthetic fixture.

## Limitations

- Windows values have been checked against the fixture only; no real Windows machine was used here. The Windows CI run is the first real read.
- Windows: no driver files, driver store packages, driver rank or catalog details; "signed" is what `Win32_PnPSignedDriver.IsSigned` reports. Hidden/non-present devices depend on what WMI returns.
- Linux: signature state is only known through the module taint flag `E`; built-in drivers have no version. Device names depend on the installed `pci.ids`/`usb.ids`.
- "What changed" and "This computer" on Windows were checked with the synthetic fixture only: the new WMI columns and the `Port_#…` form of `Location` have not been seen on a real Windows computer. The overview shows the version as `10.0.<build>`, not the release name (such as 23H2) or the update revision.
- Linux: HID devices get a new number each time they are plugged in, so they are shown as removed and added. Graphics cards that are not on the PCI bus are not listed in the overview.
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

