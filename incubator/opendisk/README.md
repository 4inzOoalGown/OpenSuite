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
- **Health values as the device reports them**: temperature, warning/critical limit, power-on hours, power cycles; NVMe critical warning (decoded bits), available spare, spare threshold, percentage used, media errors, data read/written, unsafe shutdowns, error log entries; ATA SMART attribute table (id, name, current, worst, threshold, raw). There is **no computed health percentage or score**. Each value is either `available` or `unavailable` with a reason and a reason code (`needs_root`, `needs_admin`, `not_nvme`, `write_handle`, …) that the app translates.
- **Raw parsers are platform independent** (`crates/opendisk-core/src/parse.rs`): `STORAGE_DEVICE_DESCRIPTOR`, `DISK_GEOMETRY_EX`, seek penalty and temperature descriptors, the protocol-specific query and its response envelope, the 512-byte NVMe health log, the 512-byte ATA SMART data and threshold pages (with checksum check), `DRIVE_LAYOUT_INFORMATION_EX`, `VOLUME_DISK_EXTENTS`. The Windows module only performs the IOCTLs. Its compile-time assertions check every offset the parsers use against the `windows` crate struct definitions (`offset_of!`/`size_of`), so a layout mismatch fails `cargo check --target x86_64-pc-windows-msvc`.
- **Diagnostic history**: every refresh in the app (service command `get_inventory`) appends one line per snapshot (time, source, per drive: temperature, power-on hours, power cycles, percentage used, spare, media errors, data read/written) to `history.jsonl` in the app data folder; the last 500 are kept. `history` returns them, filtered by source so fixture data never mixes with this computer's data.
- **Reports**: JSON, plain text or HTML (English). Desktop app: save dialog. Browser bridge: download. CLI: `--report <file>` (format from the extension). Report paths must end with the format's extension, must not be device paths (`/dev/…`, `\\.\…`, `\\?\…`) and must not be an existing non-file.
- **Source label**: every inventory says where it came from: `this computer` or `fixture: <path>`. The app shows it in the status bar.

## What it does not do

- No ATA SMART on Windows: `SMART_RCV_DRIVE_DATA` and `IOCTL_ATA_PASS_THROUGH` require a disk handle opened with write access. OpenDisk never requests write access, so the SMART table is reported unavailable with that reason (`write_handle`).
- No SMART or NVMe health log on Linux on a real machine: sysfs does not expose them and the ioctls need root. Reported unavailable (`needs_root`).
- No macOS drive details (volumes only).
- No partition operations, benchmarks, surface scans or firmware actions.
- The ATA SMART parser is used only with fixture data in this version (see below), because neither platform gives OpenDisk a read-only path to the SMART table.

## Fixture data

`opendisk --sysfs <dir>` (hidden option) and `OPENDISK_FIXTURE=<dir>` for the desktop app read a fixture tree instead of the real system: `block/…` (sysfs layout), optional `udev/b<major>:<minor>` (udev database entries), optional `raw/<device>/nvme-smart-log.bin`, `raw/<device>/ata-smart-data.bin`, `raw/<device>/ata-smart-thresholds.bin` (raw device responses fed to the same parsers) and optional `volumes.json`. Fixture inventories are labelled `fixture: <dir>` everywhere. Raw dumps are never read from the real `/sys`.

## Use

```bash
cargo run -p opendisk-cli --                       # table
cargo run -p opendisk-cli -- --json                # JSON: {"state":"available","value":…} or {"state":"unavailable","reason":…,"code":…}
cargo run -p opendisk-cli -- --report disk.html    # report (.json, .txt or .html)
cd app && npm ci && npm run tauri dev              # desktop app (Vite port 5178)
```

Keyboard: F5 refreshes. Settings: German (de-CH formats) / English, light/dark/system, interface size.

## Build and test

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
cargo check --target x86_64-pc-windows-msvc -p opendisk-core -p opendisk-cli
cd app && npm ci && npm run typecheck && npm test && npm run build
node e2e/ui.e2e.mjs                  # needs target/debug/opendisk; SHOTS=<dir> saves screenshots
```

Results on 2026-12-09 in the cloud VM (Linux 6.18, rustc 1.97.0, Node 22, Playwright 1.63.0 Chromium):

| Command | Result |
|---|---|
| `cargo test --locked --workspace` | core: parse 12, diagnostics 8, sysfs 5; CLI 4; Tauri mock runtime 2: all passed |
| `cargo clippy --locked --workspace --all-targets -- -D warnings` | no warnings |
| `cargo fmt --all --check` | clean |
| `cargo check --target x86_64-pc-windows-msvc -p opendisk-core` / `-p opendisk-cli`, and clippy for that target | passed (type check only; nothing was linked or run on Windows) |
| `npm run typecheck`, `npm test`, `npm run build` | passed; vitest 13 tests |
| `node e2e/ui.e2e.mjs` | 18 passed, 0 failed |

The existing tests (`crates/opendisk-core/tests/sysfs.rs`, `crates/opendisk-cli/tests/cli.rs`) were kept, but their assertions were adapted to the new model: temperature moved to `health.temperature_c`, the health test checks the individual values instead of one health string, the CLI JSON test checks `health.power_on_hours.state` and `health.smart.state`, and the fixture label is now `fixture: <path>`.

## What has been verified where

- **Fixtures (Linux, this VM)**: sysfs, udev, raw NVMe log and SMART pages, volume linking, history, reports, the service commands, the Tauri commands on the mock runtime, and the whole UI through the CLI bridge in Chromium.
- **Real hardware**: only the cloud VM below (virtio disks, no SMART, no udev database, no temperature sensors).
- **Windows**: the code compiles for `x86_64-pc-windows-msvc` and the struct offsets are checked at compile time. It has **not been run** on Windows; no physical NVMe, SATA or USB drive has been tested.

### Real run in the cloud VM

`cargo run -p opendisk-cli` on 2026-12-09, output unedited:

    source: this computer (linux)
    
    Volumes
      /                        ext4       270.6 GB total    47.3 GB free  82.5% used hdd
      /opt/claude-code         ext4       327.3 MB total    24.3 MB free  92.6% used hdd read-only
      /opt/env-runner          ext4        51.3 MB total    16.4 MB free  68.0% used hdd read-only
    
    Disks
      vda          274.9 GB  model unavailable  bus virtio  rotational true  temperature unavailable  partitions 0
                 health: unavailable (ATA SMART attributes are not exposed in sysfs; reading them needs root rights)
      vdb           10.2 MB  model unavailable  bus virtio  rotational true  temperature unavailable  partitions 0
                 health: unavailable (ATA SMART attributes are not exposed in sysfs; reading them needs root rights)
      vdc          328.4 MB  model unavailable  bus virtio  rotational true  temperature unavailable  partitions 0
                 health: unavailable (ATA SMART attributes are not exposed in sysfs; reading them needs root rights)
      vdd           52.3 MB  model unavailable  bus virtio  rotational true  temperature unavailable  partitions 0
                 health: unavailable (ATA SMART attributes are not exposed in sysfs; reading them needs root rights)
      vde            0.8 MB  model unavailable  bus virtio  rotational true  temperature unavailable  partitions 0
                 health: unavailable (ATA SMART attributes are not exposed in sysfs; reading them needs root rights)
      vdf            8.9 MB  model unavailable  bus virtio  rotational true  temperature unavailable  partitions 0
                 health: unavailable (ATA SMART attributes are not exposed in sysfs; reading them needs root rights)

The virtio disks report `rotational 1` and no model; OpenDisk shows that as the kernel reports it. Whole-disk file systems (`/dev/vda` on `/`) are linked to their disk.

## Screenshots

`docs/screenshots/` holds browser screenshots (Chromium, CLI bridge) of the desktop UI **with fixture data** (the drive names start with "Fixture"): `opendisk-light-1280.png` (English) and `opendisk-dark-{1280,1920,2560,3440,3840}.png` (German). They are produced by `SHOTS=../docs/screenshots node e2e/ui.e2e.mjs`.
