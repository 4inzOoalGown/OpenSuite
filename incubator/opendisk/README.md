# OpenDisk (working name)

Read-only disk inventory and diagnostics: physical drives, partitions, volumes, temperature and the health counters a drive reports. Incubating inside OpenSuite; not released. Command line plus a desktop app (Tauri 2 + React).

OpenDisk only reads. It does not create, change, format or wipe partitions, does not write to any disk, installs no driver and needs no administrator rights to start.

## What it does

- **Volumes** on every platform (through `sysinfo`): mount point, device, file system, total, used, free.
- **Physical drives on Linux** from sysfs: size, model, vendor, serial, firmware, bus, rotational flag, removable, read-only, logical sector size, partitions (number, offset, size), temperature where the kernel exposes an hwmon sensor. Partition table type, partition type GUID/MBR id, GPT name and file system come from the udev database (`/run/udev/data`) when it exists. Partitions and whole-disk file systems are linked to mounted volumes by device name.
- **Physical drives on Windows** (`crates/opendisk-core/src/windows.rs`): enumerates `\\.\PhysicalDriveN`, opened with **zero desired access** (no read or write right), and queries
  - `IOCTL_STORAGE_QUERY_PROPERTY` / `StorageDeviceProperty` (vendor, model, firmware, serial, bus type, removable),
  - `StorageDeviceSeekPenaltyProperty` (SSD/HDD), `StorageDeviceTemperatureProperty` (temperature, warning and critical limit),
  - `IOCTL_DISK_GET_DRIVE_GEOMETRY_EX` (size, sector size), `IOCTL_DISK_GET_DRIVE_LAYOUT_EX` (MBR/GPT, offsets, lengths, type, GPT name), `IOCTL_DISK_IS_WRITABLE`,
  - NVMe SMART/Health log page 0x02 through `StorageDeviceProtocolSpecificProperty` (first with the zero-access handle; if Windows answers "access denied", once more with a `GENERIC_READ` handle; if that is denied too, the values are reported unavailable with "needs administrator rights"),
  - `IOCTL_VOLUME_GET_VOLUME_DISK_EXTENTS` on `\\.\C:` etc. to map drive letters to partitions.
- **Drive health diagnostics** (details in "Health: what is read from where" below): Linux sysfs, `/sys/class/nvme`, hwmon temperature sensors, `smartctl --json` when it is installed; Windows storage IOCTLs plus WMI `MSFT_PhysicalDisk` and `MSFT_StorageReliabilityCounter`. Every value carries the source it was read from (`origins`), and every drive lists the sources that were tried and what each returned (`sources`).
- **Health values as the device reports them**: temperature, warning/critical limit, power-on hours, power cycles; NVMe critical warning (decoded bits), available spare, spare threshold, percentage used, media errors, data read/written, unsafe shutdowns, error log entries; ATA SMART attribute table (id, name, current, worst, threshold, raw). There is **no computed health percentage or score**. Each value is either `available` or `unavailable` with a reason and a reason code (`needs_root`, `needs_admin`, `not_nvme`, `write_handle`, …) that the app translates.
- **Raw parsers are platform independent** (`crates/opendisk-core/src/parse.rs`): `STORAGE_DEVICE_DESCRIPTOR`, `DISK_GEOMETRY_EX`, seek penalty and temperature descriptors, the protocol-specific query and its response envelope, the 512-byte NVMe health log, the 512-byte ATA SMART data and threshold pages (with checksum check), `DRIVE_LAYOUT_INFORMATION_EX`, `VOLUME_DISK_EXTENTS`. The Windows module only performs the IOCTLs. Its compile-time assertions check every offset the parsers use against the `windows` crate struct definitions (`offset_of!`/`size_of`), so a layout mismatch fails `cargo check --target x86_64-pc-windows-msvc`.
- **Assessment** ("Einschätzung"): one line per drive with a level (Good / Watch / Act now / Not assessable), the reasons in plain words and what to do. The rules are listed under "Assessment: rules and sources". It is shown in the drive list, the Overview and Health tabs, the health overview, all reports and the command line.
- **History** ("Verlauf"): charts per drive for temperature, percentage used, spare, media errors, reallocated / pending / offline uncorrectable sectors, uncorrected errors, power-on hours and data written per day, for 7 days, 30 days, 1 year or all, with a switch to a table and "data written per day on average". Details under "History file".
- **Reports**: JSON, CSV, plain text or printable HTML (English).
  - CSV: one row per value (`source,collected_utc,device,model,serial,section,item,value,unit,state,reason_code,reason,origin,current,worst,threshold`); unavailable values are rows with `state=unavailable` and the reason. For `section=source` the `origin` column holds the location that was read. Text cells that start with `=`, `+`, `-` or `@` get a leading `'` so spreadsheet programs do not run them as formulas. RFC 4180 quoting, CRLF line ends, UTF-8 without BOM.
  - The assessment is in every format. CSV: `section=assessment` with the rows `level`, one row per rule that applies (level in `value`, sentence in `reason`), `action`, and one unavailable row per value that was not checked. JSON: `assessment` on each drive.
  - HTML: summary table for all drives, then one section per drive (device, health values with "read from", temperature sensors, SMART table, partitions, sources read), volumes. `@media print` / `@page A4` styles: each drive starts on a new page, table headers repeat. Fixture reports carry a visible "Fixture data" note. Desktop app: save dialog. Browser bridge: download. CLI: `--report <file>` (format from the extension). Report paths must end with the format's extension, must not be device paths (`/dev/…`, `\\.\…`, `\\?\…`) and must not be an existing non-file.
- **Source label**: every inventory says where it came from: `this computer` or `fixture: <path>`. The app shows it in the status bar.

## Health: what is read from where

No value is computed or estimated. A value is either read from the device or operating system, or shown as unavailable with a reason code. There is no health score. The only derived thing is the assessment, which compares these values with the rules listed under "Assessment: rules and sources".

### Linux (no root needed for any of it)

| Value | Source | Notes |
|---|---|---|
| Model, serial, firmware, size, rotational, removable, read-only, sector size | `/sys/block/<dev>`, `/sys/block/<dev>/device`, for NVMe also `/sys/class/nvme/nvmeN` | as before |
| NVMe controller state and transport | `/sys/class/nvme/nvmeN/state`, `transport` | listed under "sources" |
| Kernel device state | `/sys/block/<dev>/device/state` (SCSI/SATA) or the NVMe controller `state` | |
| Temperature sensors | every `hwmonN` under the device (`device/hwmon/hwmonN`, `device/hwmonN`, `device/nvme*/hwmonN`, `/sys/class/nvme/nvmeN/hwmonN`): `tempK_input`, `tempK_label`, hwmon `name` | the first sensor is the drive temperature |
| Warning / critical limit, highest temperature | `temp1_max`, `temp1_crit`, `temp1_highest` of that hwmon | for the NVMe driver `temp1_max` is the over-temperature threshold and `temp1_crit` the critical composite temperature; for `drivetemp` they come from the drive's SCT data |
| I/O errors counted by the kernel since boot | `/sys/block/<dev>/device/ioerr_cnt` (SCSI/SATA/USB) | not a drive counter |
| SMART self-assessment, NVMe health log, ATA SMART table, ATA error log count, SCSI error counter log, power-on hours, power cycles, temperature | `smartctl --json=c --all --nocheck=standby /dev/<dev>`, only if `smartctl` is found in an absolute `PATH` entry or `/usr/sbin`, `/usr/local/sbin`, `/sbin` | 15 s timeout per drive. `--nocheck=standby` means a sleeping disk is not woken (reason `standby`). OpenDisk never passes self-test, set or enable options; a test checks the exact argument list. |

Without root, `smartctl` cannot open the device. OpenDisk recognises "Permission denied" / "Operation not permitted" in smartctl's JSON messages and shows the values as unavailable with reason `needs_admin` ("needs administrator rights") instead of failing. When smartctl is not installed the reason stays `needs_root` and the sources list says `not_installed`. "Unable to detect device type" (for example virtio disks) gives `unsupported`. Values that smartctl does not report for a drive become `not_reported`. Values from sysfs/hwmon take precedence; smartctl fills only what is still unavailable.

### Windows (no administrator rights requested)

| Value | Source | Needs admin? |
|---|---|---|
| Vendor, model, firmware, serial, bus, removable | `IOCTL_STORAGE_QUERY_PROPERTY` / `StorageDeviceProperty` (zero-access handle) | no |
| Temperature, warning and critical limit | `StorageDeviceTemperatureProperty` | no (driver dependent) |
| NVMe SMART/Health log (critical warning, spare, percentage used, data read/written, power-on hours, power cycles, unsafe shutdowns, media errors, error log entries, time above warning/critical temperature, temperature sensors 1–8) | `StorageDeviceProtocolSpecificProperty`, NVMe log page 02h; first zero-access handle, then once `GENERIC_READ` | often works without admin; "access denied" is shown as `needs_admin` |
| Windows health status and operational status | WMI `ROOT\Microsoft\Windows\Storage`, `MSFT_PhysicalDisk` (`HealthStatus`, `OperationalStatus`, `MediaType`), matched by `DeviceId` = N of `PhysicalDriveN` | usually readable without admin |
| Temperature, highest temperature, wear, power-on hours, start/stop cycles, read/write errors total/corrected/uncorrected | `MSFT_StorageReliabilityCounter` via `ASSOCIATORS OF {MSFT_PhysicalDisk.ObjectId=…} WHERE AssocClass = MSFT_PhysicalDiskToStorageReliabilityCounter` | usually needs admin; `WBEM_E_ACCESS_DENIED` / `E_ACCESSDENIED` are shown as `needs_admin` |
| ATA SMART table | not read (needs a write handle, reason `write_handle`) | — |

WMI runs on its own thread (the `wmi` crate, MTA) with a 20 s limit; a slow or missing provider gives `timeout` or `unsupported` for those values, the IOCTL values stay. A reliability `Temperature` or `TemperatureMax` of 0 is treated as "no reading", not as 0 °C. Precedence: IOCTL values first, WMI fills what is still unavailable.

### What was verified where

| | Linux (this VM) | Windows |
|---|---|---|
| sysfs, `/sys/class/nvme`, hwmon, `ioerr_cnt` readers | fixture trees in tests; real run on the VM (virtio disks: no hwmon, no `ioerr_cnt`, no NVMe) | — |
| smartctl parser | synthetic fixture JSON only (ATA, NVMe, SCSI, permission denied, standby, unknown device type) | — |
| smartctl process runner (arguments, timeout, empty output) | a test script standing in for smartctl (unix only); the real smartctl was **not run**: it is not installed on the VM and installing it was not possible in this session | — |
| real smartctl on real drives | **not verified** | **not verified** |
| WMI mapping (`storage_wmi.rs`) | synthetic fixture JSON in tests | — |
| WMI query code (`windows.rs`) | — | **type-checked only** (`cargo check` and `clippy --target x86_64-pc-windows-msvc`); not run. CI's Windows native test will run it on the runner's virtual disks |
| NVMe health log via IOCTL | parser tests | the earlier IOCTL code ran inside the Windows native test on a GitHub runner (see HANDOVER.md); whether that runner's disk returned an NVMe log is not recorded; the new fields (temperature sensors, time above limits) have not run on Windows |

### Test fixtures

All fixture files are synthetic, written to the smartctl 7.x JSON layout and the NVMe 1.4 health log layout; none is recorded from a real device. Their names start with `fixture-` and end with `-synthetic`, and each smartctl file says so in `build_info`:

- `crates/opendisk-core/tests/fixtures/fixture-smartctl-{ata,nvme,scsi,permission-denied,standby,no-device-type}-synthetic.json`
- `crates/opendisk-core/tests/fixtures/fixture-nvme-health-log-synthetic.bin` (512-byte NVMe log page 02h)
- `crates/opendisk-core/tests/fixtures/fixture-wmi-storage-synthetic.json` (`MSFT_PhysicalDisk` / `MSFT_StorageReliabilityCounter` properties)

Fixture trees may carry `raw/<dev>/smartctl.json`; it is fed to the same parser. In fixture mode smartctl is never started. The browser and native tests build their tree with `app/e2e/fixture.mjs`, which copies two of these files.

## Assessment: rules and sources

The table `RULES` in `crates/opendisk-core/src/assess.rs` is the only place that decides a level; the app, the reports and the command line all show its result. A test compares this README table and the app texts with the code.

| Rule | Level | When | Source |
|---|---|---|---|
| `nvme_spare` | Act now | NVMe critical warning bit 0 is set | NVM Express Base Specification, SMART / Health Information log (02h), Critical Warning |
| `nvme_temperature` | Watch | NVMe critical warning bit 1 is set | NVM Express Base Specification, SMART / Health Information log (02h), Critical Warning |
| `nvme_reliability` | Act now | NVMe critical warning bit 2 is set | NVM Express Base Specification, SMART / Health Information log (02h), Critical Warning |
| `nvme_read_only` | Act now | NVMe critical warning bit 3 is set | NVM Express Base Specification, SMART / Health Information log (02h), Critical Warning |
| `nvme_backup` | Act now | NVMe critical warning bit 4 is set | NVM Express Base Specification, SMART / Health Information log (02h), Critical Warning |
| `nvme_pmr` | Watch | NVMe critical warning bit 5 is set | NVM Express Base Specification, SMART / Health Information log (02h), Critical Warning |
| `nvme_other` | Watch | NVMe critical warning bit 6 or 7 is set (reserved in the specification) | NVM Express Base Specification, SMART / Health Information log (02h), Critical Warning |
| `spare_below` | Act now | available spare is below the drive's own threshold | NVM Express Base Specification, SMART / Health Information log (02h), Available Spare and Available Spare Threshold |
| `wear_90` | Watch | percentage used is 90 or more and below 100 | Early notice chosen by OpenDisk; the value is the drive's own Percentage Used |
| `wear_100` | Act now | percentage used is 100 or more | NVM Express Base Specification, SMART / Health Information log (02h), Percentage Used |
| `media_errors` | Watch | media errors above 0, not risen | NVM Express Base Specification, SMART / Health Information log (02h), Media and Data Integrity Errors |
| `media_errors_rising` | Act now | media errors above 0 and risen | NVM Express Base Specification, SMART / Health Information log (02h), Media and Data Integrity Errors |
| `status_failed` | Act now | SMART overall self-assessment failed (left out when smartctl only repeats a known NVMe warning bit) | ATA/ATAPI Command Set, SMART RETURN STATUS; SCSI informational exceptions; read through smartctl |
| `windows_warning` | Watch | Windows health status is Warning | Microsoft, MSFT_PhysicalDisk, HealthStatus |
| `windows_unhealthy` | Act now | Windows health status is Unhealthy | Microsoft, MSFT_PhysicalDisk, HealthStatus |
| `reallocated` | Watch | SMART 5 raw value above 0, not risen | Pinheiro, Weber, Barroso: Failure Trends in a Large Disk Drive Population, USENIX FAST 2007 |
| `reallocated_rising` | Act now | SMART 5 raw value above 0 and risen | Pinheiro, Weber, Barroso: Failure Trends in a Large Disk Drive Population, USENIX FAST 2007 |
| `pending` | Watch | SMART 197 raw value above 0, not risen | Pinheiro, Weber, Barroso: Failure Trends in a Large Disk Drive Population, USENIX FAST 2007 |
| `pending_rising` | Act now | SMART 197 raw value above 0 and risen | Pinheiro, Weber, Barroso: Failure Trends in a Large Disk Drive Population, USENIX FAST 2007 |
| `offline` | Watch | SMART 198 raw value above 0, not risen | Pinheiro, Weber, Barroso: Failure Trends in a Large Disk Drive Population, USENIX FAST 2007 |
| `offline_rising` | Act now | SMART 198 raw value above 0 and risen | Pinheiro, Weber, Barroso: Failure Trends in a Large Disk Drive Population, USENIX FAST 2007 |
| `uncorrected` | Watch | uncorrected read and write errors above 0, not risen | SCSI Primary Commands, error counter log pages; Microsoft, MSFT_StorageReliabilityCounter |
| `uncorrected_rising` | Act now | uncorrected read and write errors above 0 and risen | SCSI Primary Commands, error counter log pages; Microsoft, MSFT_StorageReliabilityCounter |
| `attribute_prefail` | Act now | a pre-failure SMART attribute is at or below its threshold (threshold 0 never triggers) | SFF-8035i, attribute value and threshold, pre-failure and advisory attributes |
| `attribute_old_age` | Watch | another SMART attribute is at or below its threshold (threshold 0 never triggers) | SFF-8035i, attribute value and threshold, pre-failure and advisory attributes |
| `temperature_warning` | Watch | temperature at or above the drive's warning limit and below its critical limit | Limit reported by the drive (NVMe WCTEMP / CCTEMP, ATA SCT, Windows storage temperature property) |
| `temperature_critical` | Act now | temperature at or above the drive's critical limit | Limit reported by the drive (NVMe WCTEMP / CCTEMP, ATA SCT, Windows storage temperature property) |

- The worst rule that applies sets the level. Without any match the level is Good, but only if the needed values were read. Otherwise it is **Not assessable** with the reason, never Good.
- Needed values: NVMe drives need critical warning, spare, spare threshold, percentage used and media errors. Drives with a SMART table need at least one threshold above 0 or a passed overall status. All other drives (SAS, or Windows storage counters only) need a passed or healthy status and both uncorrected error counters. "Healthy" from Windows alone is not enough.
- Values that were not checked are listed ("Not checked: …"), also when the level is Good. A drive whose SMART table has no attribute 5, 197 or 198 can be Good; the missing ones are listed.
- **Rising**: the current value is above the oldest stored reading of the last 30 days, or above the newest older one if there is none in that time. Without earlier readings the reason says that OpenDisk cannot tell whether the value is rising. The 30 days are OpenDisk's choice, not a published limit. The study cited for the sector counters found that drives with such errors fail more often; it gives no limit value.
- SMART raw values are used as the drive reports them. Some manufacturers pack several numbers into one raw value; such a value can be shown as very large and lead to Watch.
- smartctl reports an NVMe drive as failed as soon as any warning bit is set. When a known bit is set, only the rule of that bit counts, so a drive that is just too warm is not called defective.
- There is no health percentage, no score and no predicted end of life. Good is no guarantee: drives also fail without warning.

## History file

- Every refresh in the app appends one line to `history.jsonl` in the app data folder: time, source and per drive its key (device name and serial number), temperature, power-on hours, power cycles, percentage used, spare, media errors, data read and written, and new: reallocated, pending and offline uncorrectable sectors and uncorrected errors. Lines from earlier versions still load; the new values are then empty.
- **Thinning**: all lines of the last 7 days are kept. Older ones are reduced to the last line per UTC day, source and set of drives, and are removed after two years (730 days). This replaces the earlier limit of 500 lines.
- **Damaged lines** (invalid UTF-8, broken JSON, longer than 1 MiB) are skipped, counted and shown in the History tab. Thinning copies them unchanged and never removes them. If the last line was cut off, the next one starts on a new line. Only the newest 64 MiB of the file are read.
- **Gaps**: the line is interrupted and the area shaded where a value is missing or two readings are more than 2 days apart (more than 1/25 of the period for long periods, about 15 days for 1 year).
- **Data written per day** comes from the NVMe counter "data written": the difference between two readings at least 0.8 days apart, divided by the time between them. The average covers the whole measured time in the period, including gaps; a counter that goes backwards starts anew. SATA drives have no such value here, because the unit of SMART attribute 241 depends on the manufacturer.
- **Which drive is which**: the key is device name plus serial number, so a replaced drive starts a new history. Limits: if Linux gives a drive another name (`sda` becomes `sdb`), it also counts as a new drive. Without a readable serial number only the name counts, and a replacement under the same name continues the old history; "rising" can then be wrong.
- The command line reads the history for its reports but does not add to it. It uses `OPENDISK_DATA` or its own default folder, which can differ from the folder of the desktop app; without a history the rising rules say so.

## What it does not do

- No ATA SMART on Windows: `SMART_RCV_DRIVE_DATA` and `IOCTL_ATA_PASS_THROUGH` require a disk handle opened with write access. OpenDisk never requests write access, so the SMART table is reported unavailable with that reason (`write_handle`).
- No own SMART/NVMe ioctls on Linux: sysfs does not expose those logs and the ioctls need root. With `smartctl` installed and run with enough rights the values are read through it; otherwise they are unavailable (`needs_root`, `needs_admin`).
- No health score, no failure prediction and no end-of-life date.
- On Windows, SATA drives are usually "Not assessable", because their SMART table is not read and the Windows counters usually need administrator rights.
- No background recording: the history grows only when the app is started or refreshed.
- No SMART self-tests, no firmware commands, no partitioning, no writes. smartctl is started only with `--json=c --all --nocheck=standby`.
- No macOS drive details (volumes only).
- No partition operations, benchmarks, surface scans or firmware actions.
- The ATA SMART parser is used only with fixture data in this version (see below), because neither platform gives OpenDisk a read-only path to the SMART table.

## Fixture data

`opendisk --sysfs <dir>` (hidden option) and `OPENDISK_FIXTURE=<dir>` for the desktop app read a fixture tree instead of the real system: `block/…` (sysfs layout), optional `udev/b<major>:<minor>` (udev database entries), optional `raw/<device>/nvme-smart-log.bin`, `raw/<device>/ata-smart-data.bin`, `raw/<device>/ata-smart-thresholds.bin`, `raw/<device>/smartctl.json` (raw device responses and smartctl output fed to the same parsers), `class/nvme/<controller>` and hwmon directories in the sysfs layout and optional `volumes.json`. Fixture inventories are labelled `fixture: <dir>` everywhere. Raw dumps are never read from the real `/sys`.

## Use

```bash
cargo run -p opendisk-cli --                       # table
cargo run -p opendisk-cli -- --json                # JSON: {"state":"available","value":…} or {"state":"unavailable","reason":…,"code":…}
cargo run -p opendisk-cli -- --report disk.html    # report (.json, .csv, .txt or .html)
cd app && npm ci && npm run tauri dev              # desktop app (Vite port 5178)
```

Desktop app views: physical drives (tabs Overview, Health, Device information, History), Diagnostics → Health overview (all drives, assessment, reported status, temperature, hours, wear, spare, media and uncorrected errors, and the sources read for the selected drive; arrow keys move, Enter or double-click opens the drive's Health tab), Temperatures (drive temperature with limits and every sensor with location), All partitions (read-only list with type, type ID tooltip, file system, offset, size, mount, used, free; filter box), Volumes.

Keyboard: F5 refreshes, Ctrl+E exports the report in the selected format. Settings: German (de-CH formats) / English, light/dark/system, interface size.

## Build and test

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
cargo check --target x86_64-pc-windows-msvc -p opendisk-core -p opendisk-cli
cd app && npm ci && npm run typecheck && npm test && npm run build
node e2e/ui.e2e.mjs                  # needs target/debug/opendisk; SHOTS=<dir> saves screenshots
cd app && npx tauri build --debug --no-bundle
xvfb-run -a -s "-screen 0 1280x800x24" node e2e/native.e2e.mjs   # WebDriver ports 4526 (fixture) and 4528 (real system)
```

Results on 2026-12-09 in the cloud VM (Linux 6.18, rustc 1.97.0, Node 22, Playwright 1.63.0 Chromium, WebKitGTK via tauri-driver), after the health diagnostics work:

| Command | Result |
|---|---|
| `cargo test --locked --workspace` | core: diagnostics 8, health 12, parse 12, sysfs 5; CLI 5; Tauri mock runtime 2 (44 in total): all passed |
| `cargo clippy --locked --workspace --all-targets -- -D warnings` | no warnings |
| `cargo fmt --all --check` | clean |
| `cargo check` and `cargo clippy -- -D warnings` with `--target x86_64-pc-windows-msvc -p opendisk-core -p opendisk-cli` | passed (type check only, includes the `wmi` crate; nothing linked or run on Windows) |
| `npm run typecheck`, `npm test`, `npm run build` | passed; vitest 17 tests |
| `node e2e/ui.e2e.mjs` (browser, CLI bridge, fixture data) | 26 passed, 0 failed |
| `node e2e/native.e2e.mjs` (native GUI, Tauri + WebKitGTK under Xvfb) | 5 passed, 0 failed (3 fixture, 2 real system) |

Changes to existing tests: the fixture tree now has five drives (new: `nvme1n1` with the synthetic smartctl NVMe output, `sdc` with the synthetic smartctl permission-denied output) and hwmon limits on `nvme0n1`, so the drive count (3 → 5), the "Warning limit" expectation (unavailable → 82.0 °C) and the native drive count were updated. The text report now has a "Read from" column between label and value. The Tauri mock test also exports CSV.

Results on 2026-12-22 (Linux cloud VM), after the assessment and history work:

| Command | Result |
|---|---|
| `cargo test --locked --workspace` | core: assess 17, diagnostics 9, health 12, history 7, parse 12, sysfs 5; CLI 5; Tauri mock runtime 2 (69 in total): all passed |
| `cargo clippy --locked --workspace --all-targets -- -D warnings`, `cargo fmt --all --check` | clean |
| `cargo check --target x86_64-pc-windows-gnu -p opendisk-core -p opendisk-cli` | passed (type check only, nothing run on Windows) |
| `npx tsc --noEmit`, `npx vitest run` | passed; vitest 27 tests |
| `node e2e/ui.e2e.mjs` | 31 passed, 0 failed |
| `node e2e/native.e2e.mjs` | not run (tauri-driver was not installed) |

Every value in these tests comes from synthetic fixtures; the assessment has not been checked against a real failing drive.

Changes to existing tests: the history test that expected at most 10 of 12 lines now checks that all recent lines are kept, because the fixed limit was replaced by thinning. The tests of the former "attention" badge and of the former chart helpers moved to `tests/assess.rs` and `history.test.ts`. The browser test now expects the assessment texts and five charts instead of two, and opens the table through the new switch.

## What has been verified where

- **Fixtures (Linux, this VM)**: sysfs, `/sys/class/nvme`, hwmon, udev, raw NVMe log and SMART pages, smartctl JSON, WMI property sets, volume linking, history, reports, the service commands, the Tauri commands on the mock runtime, and the whole UI through the CLI bridge in Chromium.
- **Real hardware**: only the cloud VM below (virtio disks, no SMART, no udev database, no temperature sensors, smartctl not installed).
- **Windows**: the code compiles for `x86_64-pc-windows-msvc` and the struct offsets are checked at compile time. The earlier IOCTL code ran on a GitHub Windows runner (HANDOVER.md); this session's Windows changes (WMI, new NVMe log fields) have **not been run** on Windows; no physical NVMe, SATA or USB drive has been tested.

### Real run in the cloud VM

`./target/debug/opendisk` on 2026-12-09 19:05 UTC, first drive, output unedited (the other five virtio disks look the same):

    source: this computer (linux)

    Volumes
      /                        ext4       270.6 GB total     3.7 GB free  98.6% used hdd
      /opt/claude-code         ext4       327.3 MB total    24.3 MB free  92.6% used hdd read-only
      /opt/env-runner          ext4        51.3 MB total    16.4 MB free  68.0% used hdd read-only

    Disks
      vda          274.9 GB  model unavailable  bus virtio  rotational true  temperature unavailable  partitions 0
                 health: unavailable (ATA SMART attributes are not exposed in sysfs; reading them needs root rights)
                 sources: Linux sysfs read; Linux hwmon sensor unavailable (no temperature sensor exposed for this disk); udev database unavailable (the udev database is not available); ATA SMART data pages unavailable (ATA SMART attributes are not exposed in sysfs; reading them needs root rights); smartctl (smartmontools) unavailable (smartctl is not installed; without it the drive's own health data needs root rights)

`--report vm.csv` on the same VM wrote 286 lines (42 660 bytes); `--report vm.html` 39 076 bytes.

The virtio disks report `rotational 1` and no model; OpenDisk shows that as the kernel reports it. Whole-disk file systems (`/dev/vda` on `/`) are linked to their disk.

## Screenshots

`docs/screenshots/` holds browser screenshots (Chromium, CLI bridge) of the desktop UI **with fixture data** (the drive names start with "Fixture"), produced by `SHOTS=../docs/screenshots node e2e/ui.e2e.mjs`:
- `opendisk-light-1280.png` (drive overview, English), `opendisk-health-light-1280.png` (health overview), `opendisk-drive-health-light-1280.png` (Health tab with "Read from"), `opendisk-temperatures-light-1280.png`, `opendisk-history-light-1280.png`;
- `opendisk-dark-{1280,1920,2560,3440,3840}.png` (drive overview, German) and `opendisk-health-dark-{1280,1920,3840}.png` (health overview, German), `opendisk-history-dark-{1280,1920,3840}.png` and `opendisk-assessment-dark-{1280,1920,3840}.png` (German).

Native GUI screenshots, taken before the assessment and history work (Tauri + WebKitGTK, Xvfb), produced by `SHOTS=../docs/screenshots node e2e/native.e2e.mjs`: `opendisk-native-linux-webdriver.png`, `opendisk-native-linux-xvfb.png` (fixture), `opendisk-native-linux-system.png` and `opendisk-native-linux-health.png` (this VM's real virtio disks).

## CI verification

Last verified run before this section was written: [48395453461](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48395453461) on commit 4ddb047, conclusion success.

- Linux (ubuntu-latest): 44 Rust tests, 17 vitest tests, 26 browser end-to-end tests, 5 native GUI tests (tauri-driver, Xvfb)
- Windows (windows-latest runner): 42 Rust tests, 17 vitest tests, 2 native GUI tests (msedgedriver, WebView2); NSIS and MSI installers installed, started and uninstalled by the installer smoke test
- Rust counts include Tauri mock-runtime tests; those are not GUI tests.
- Windows was verified only on the GitHub runner (Windows Server, virtual hardware). Standard user: in full regression run [48407692138](https://github.com/4inzOoalGown/OpenSuite/actions/runs/48407692138) a new local account in the Users group only installed the NSIS build per user (no administrator rights), the app ran for 20 s as that user with its WebView2 process, and the same user uninstalled it. Not verified: physical Windows 10/11 PCs, an interactive desktop session of a standard user, display scaling of 125-200 % (the runner display is 1024x768). See ecosystem/WINDOWS-MANUAL-TEST.md.
- Builds are unsigned development builds.

