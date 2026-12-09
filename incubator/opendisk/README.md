# OpenDisk (working name)

Read-only inventory of volumes and physical disks. Incubating inside OpenSuite; not released. Command line only in this version; there is no desktop app yet.

## What it does

- Volumes on every platform (through the `sysinfo` crate): mount point, file system, total, free, used, SSD/HDD as reported, removable, read-only
- Physical disks on Linux from sysfs: size, model, vendor, serial, firmware, bus (NVMe, SATA, SCSI, USB, virtio, MMC), rotational flag, removable, read-only, partitions with start and size, temperature where the kernel exposes an hwmon sensor
- Every value that cannot be read is reported as `unavailable` with a reason; nothing is estimated or invented
- Loop, RAM, zram, optical, device-mapper and RAID devices are not listed as physical disks

Not done, on purpose or not yet:

- No health percentage and no SMART or NVMe health log. Reading them needs administrator rights and a vendor-neutral parser. `health` is always `unavailable` with that reason.
- No partition changes, formatting, wiping or any other write. OpenDisk opens nothing for writing.
- Physical disks on Windows and macOS are reported as unavailable (only volumes are listed there).
- No desktop app, no history of values.

## Use

```bash
cargo run -p opendisk-cli --          # table
cargo run -p opendisk-cli -- --json   # JSON, values as {"state":"available","value":…} or {"state":"unavailable","reason":…}
cargo test
```

## Fixture tests and real hardware

`crates/opendisk-core/tests/sysfs.rs` builds a fake sysfs tree (an NVMe disk with two partitions and a temperature sensor, a SATA disk without model, a loop device, an empty device, a USB disk) and checks what is read from it. These tests say nothing about real hardware.

The only real-hardware run so far was in the cloud VM where this was written (Linux 6.18, virtio disks, no SMART access). Its output, unedited:

    source: this computer (linux)
    
    Volumes
      /                        ext4       270.6 GB total    31.8 GB free  88.3% used hdd
      /opt/claude-code         ext4         0.3 GB total     0.0 GB free  92.6% used hdd read-only
      /opt/env-runner          ext4         0.1 GB total     0.0 GB free  68.0% used hdd read-only
    
    Disks
      vda          274.9 GB  model unavailable  bus virtio  rotational true  temperature unavailable  partitions 0
                 health: unavailable (SMART and NVMe health logs need administrator rights and a vendor-neutral reader; this version does not read them)
      vdb            0.0 GB  model unavailable  bus virtio  rotational true  temperature unavailable  partitions 0
                 health: unavailable (SMART and NVMe health logs need administrator rights and a vendor-neutral reader; this version does not read them)
    …

The virtio disks report `rotational 1` and no model; OpenDisk shows that as the kernel reports it. No physical PC, NVMe drive or Windows system has been tested.
