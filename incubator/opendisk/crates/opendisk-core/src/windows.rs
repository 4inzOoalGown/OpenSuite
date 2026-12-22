use crate::parse::{self, LayoutEntry};
use crate::storage_wmi::{self, PhysicalDisk, Query, Reliability};
use crate::{build_health, fail, Avail, Device, Fail, HealthInput, Partition, SourceRead};
use std::mem::{offset_of, size_of};
use std::time::Duration;
use windows::core::{Error, HRESULT, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE,
    IOCTL_VOLUME_GET_VOLUME_DISK_EXTENTS, OPEN_EXISTING,
};
use windows::Win32::System::Ioctl::{
    NVMeDataTypeLogPage, ProtocolTypeNvme, StorageDeviceProperty,
    StorageDeviceProtocolSpecificProperty, StorageDeviceSeekPenaltyProperty,
    StorageDeviceTemperatureProperty, DEVICE_SEEK_PENALTY_DESCRIPTOR, DISK_EXTENT, DISK_GEOMETRY,
    DISK_GEOMETRY_EX, DRIVE_LAYOUT_INFORMATION_EX, IOCTL_DISK_GET_DRIVE_GEOMETRY_EX,
    IOCTL_DISK_GET_DRIVE_LAYOUT_EX, IOCTL_DISK_IS_WRITABLE, IOCTL_STORAGE_QUERY_PROPERTY,
    PARTITION_INFORMATION_EX, PARTITION_INFORMATION_GPT, PARTITION_INFORMATION_MBR,
    STORAGE_DEVICE_DESCRIPTOR, STORAGE_PROPERTY_QUERY, STORAGE_PROTOCOL_DATA_DESCRIPTOR,
    STORAGE_PROTOCOL_SPECIFIC_DATA, STORAGE_TEMPERATURE_DATA_DESCRIPTOR, STORAGE_TEMPERATURE_INFO,
    VOLUME_DISK_EXTENTS,
};
use windows::Win32::System::IO::DeviceIoControl;

const _: () = {
    assert!(size_of::<PARTITION_INFORMATION_EX>() == parse::PARTITION_ENTRY);
    assert!(offset_of!(DRIVE_LAYOUT_INFORMATION_EX, PartitionEntry) == parse::LAYOUT_HEADER);
    assert!(offset_of!(DRIVE_LAYOUT_INFORMATION_EX, PartitionCount) == 4);
    assert!(offset_of!(PARTITION_INFORMATION_EX, StartingOffset) == 8);
    assert!(offset_of!(PARTITION_INFORMATION_EX, PartitionLength) == 16);
    assert!(offset_of!(PARTITION_INFORMATION_EX, PartitionNumber) == 24);
    assert!(offset_of!(PARTITION_INFORMATION_EX, Anonymous) == 32);
    assert!(offset_of!(PARTITION_INFORMATION_GPT, PartitionType) == 0);
    assert!(offset_of!(PARTITION_INFORMATION_GPT, Name) == 40);
    assert!(size_of::<PARTITION_INFORMATION_GPT>() == 112);
    assert!(offset_of!(PARTITION_INFORMATION_MBR, PartitionType) == 0);
    assert!(offset_of!(STORAGE_DEVICE_DESCRIPTOR, RemovableMedia) == 10);
    assert!(offset_of!(STORAGE_DEVICE_DESCRIPTOR, VendorIdOffset) == 12);
    assert!(offset_of!(STORAGE_DEVICE_DESCRIPTOR, ProductIdOffset) == 16);
    assert!(offset_of!(STORAGE_DEVICE_DESCRIPTOR, ProductRevisionOffset) == 20);
    assert!(offset_of!(STORAGE_DEVICE_DESCRIPTOR, SerialNumberOffset) == 24);
    assert!(offset_of!(STORAGE_DEVICE_DESCRIPTOR, BusType) == 28);
    assert!(offset_of!(STORAGE_DEVICE_DESCRIPTOR, RawDeviceProperties) == parse::DESCRIPTOR_FIXED);
    assert!(offset_of!(DISK_GEOMETRY_EX, DiskSize) == 24);
    assert!(offset_of!(DISK_GEOMETRY, BytesPerSector) == 20);
    assert!(offset_of!(DEVICE_SEEK_PENALTY_DESCRIPTOR, IncursSeekPenalty) == 8);
    assert!(offset_of!(STORAGE_TEMPERATURE_DATA_DESCRIPTOR, CriticalTemperature) == 8);
    assert!(offset_of!(STORAGE_TEMPERATURE_DATA_DESCRIPTOR, WarningTemperature) == 10);
    assert!(offset_of!(STORAGE_TEMPERATURE_DATA_DESCRIPTOR, InfoCount) == 12);
    assert!(offset_of!(STORAGE_TEMPERATURE_DATA_DESCRIPTOR, TemperatureInfo) == 24);
    assert!(size_of::<STORAGE_TEMPERATURE_INFO>() == 16);
    assert!(offset_of!(STORAGE_TEMPERATURE_INFO, Temperature) == 2);
    assert!(
        offset_of!(STORAGE_PROPERTY_QUERY, AdditionalParameters) == parse::PROPERTY_QUERY_HEADER
    );
    assert!(size_of::<STORAGE_PROTOCOL_SPECIFIC_DATA>() == parse::PROTOCOL_SPECIFIC_LEN);
    assert!(size_of::<STORAGE_PROTOCOL_DATA_DESCRIPTOR>() == parse::PROTOCOL_DESCRIPTOR_LEN);
    assert!(offset_of!(STORAGE_PROTOCOL_SPECIFIC_DATA, ProtocolDataRequestValue) == 8);
    assert!(offset_of!(STORAGE_PROTOCOL_SPECIFIC_DATA, ProtocolDataOffset) == 16);
    assert!(offset_of!(STORAGE_PROTOCOL_SPECIFIC_DATA, ProtocolDataLength) == 20);
    assert!(offset_of!(VOLUME_DISK_EXTENTS, Extents) == 8);
    assert!(size_of::<DISK_EXTENT>() == 24);
    assert!(offset_of!(DISK_EXTENT, StartingOffset) == 8);
    assert!(offset_of!(DISK_EXTENT, ExtentLength) == 16);
    assert!(StorageDeviceProtocolSpecificProperty.0 == 50);
    assert!(ProtocolTypeNvme.0 == 3);
    assert!(NVMeDataTypeLogPage.0 == 2);
};

const READ_ACCESS: u32 = 0x8000_0000;

struct Handle(HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

fn open(path: &str, access: u32) -> Result<Handle, Error> {
    let wide: Vec<u16> = path.encode_utf16().chain(Some(0)).collect();
    let h = unsafe {
        CreateFileW(
            PCWSTR(wide.as_ptr()),
            access,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            FILE_FLAGS_AND_ATTRIBUTES(0),
            None,
        )?
    };
    Ok(Handle(h))
}

fn ioctl(h: &Handle, code: u32, input: &[u8], out: usize) -> Result<Vec<u8>, Error> {
    let mut buf = vec![0u8; out];
    let mut got = 0u32;
    unsafe {
        DeviceIoControl(
            h.0,
            code,
            (!input.is_empty()).then_some(input.as_ptr().cast()),
            input.len() as u32,
            Some(buf.as_mut_ptr().cast()),
            out as u32,
            Some(&mut got),
            None,
        )?;
    }
    buf.truncate(got as usize);
    Ok(buf)
}

fn query(h: &Handle, id: i32, out: usize) -> Result<Vec<u8>, Error> {
    let mut q = [0u8; 12];
    q[..4].copy_from_slice(&id.to_le_bytes());
    ioctl(h, IOCTL_STORAGE_QUERY_PROPERTY, &q, out)
}

fn is(e: &Error, code: u32) -> bool {
    e.code() == HRESULT::from_win32(code)
}

fn os_fail(e: &Error, what: &str) -> Fail {
    if is(e, 5) {
        fail(
            "needs_admin",
            format!("{what}: access denied; this needs administrator rights on this system"),
        )
    } else if is(e, 1) || is(e, 50) || is(e, 87) {
        fail(
            "unsupported",
            format!(
                "{what}: not supported by the device or driver ({})",
                e.message()
            ),
        )
    } else {
        fail(
            "os_error",
            format!("{what}: {} (0x{:08X})", e.message(), e.code().0),
        )
    }
}

fn avail<T>(r: Result<T, Fail>) -> Avail<T> {
    match r {
        Ok(v) => Avail::ok(v),
        Err((c, m)) => Avail::coded(&c, m),
    }
}

fn nvme_log(h: &Handle, path: &str) -> Result<parse::NvmeLog, Fail> {
    let q = parse::nvme_log_query(parse::NVME_LOG_HEALTH);
    let out = q.len();
    let raw = match ioctl(h, IOCTL_STORAGE_QUERY_PROPERTY, &q, out) {
        Ok(b) => b,
        Err(e) if is(&e, 5) => {
            let h2 = open(path, READ_ACCESS).map_err(|e| os_fail(&e, "NVMe health log"))?;
            ioctl(&h2, IOCTL_STORAGE_QUERY_PROPERTY, &q, out)
                .map_err(|e| os_fail(&e, "NVMe health log"))?
        }
        Err(e) => return Err(os_fail(&e, "NVMe health log")),
    };
    let data = parse::protocol_data(&raw, parse::NVME_LOG_LEN)
        .map_err(|e| fail("invalid_data", format!("NVMe health log: {e}")))?;
    parse::nvme_health_log(data).map_err(|e| fail("invalid_data", format!("NVMe health log: {e}")))
}

fn partition(disk: u32, e: &LayoutEntry, style: &str) -> Partition {
    let mut p = Partition::new(
        format!("PhysicalDrive{disk}-{}", e.number),
        e.start,
        e.length,
    );
    p.number = Avail::ok(e.number);
    p.kind = match parse::partition_kind(&e.type_id) {
        Some(k) => Avail::ok(k.into()),
        None => Avail::coded("not_reported", "partition type not recognised"),
    };
    p.type_id = Avail::ok(e.type_id.clone());
    p.label = match (&e.name, style) {
        (Some(n), _) => Avail::ok(n.clone()),
        (None, "mbr") => Avail::coded("not_reported", "MBR partitions have no name"),
        (None, _) => Avail::coded("not_reported", "the partition has no name"),
    };
    p
}

fn device(n: u32, h: &Handle, path: &str) -> Device {
    let desc = query(h, StorageDeviceProperty.0, 4096)
        .map_err(|e| os_fail(&e, "device description"))
        .and_then(|b| {
            parse::device_descriptor(&b)
                .map_err(|e| fail("invalid_data", format!("device description: {e}")))
        });
    let text = |f: fn(&parse::DeviceDescriptor) -> Option<String>, what: &str| match &desc {
        Ok(d) => f(d).map(Avail::ok).unwrap_or_else(|| {
            Avail::coded("not_reported", format!("{what} not reported by the device"))
        }),
        Err((c, m)) => Avail::coded(c, m.clone()),
    };
    let bus = desc.as_ref().map(|d| d.bus).unwrap_or(0);
    let geometry = ioctl(h, IOCTL_DISK_GET_DRIVE_GEOMETRY_EX, &[], 256)
        .map_err(|e| os_fail(&e, "drive geometry"))
        .and_then(|b| {
            parse::geometry_ex(&b).map_err(|e| fail("invalid_data", format!("drive geometry: {e}")))
        });
    let layout = ioctl(h, IOCTL_DISK_GET_DRIVE_LAYOUT_EX, &[], 64 * 1024)
        .map_err(|e| os_fail(&e, "partition layout"))
        .and_then(|b| {
            parse::drive_layout(&b)
                .map_err(|e| fail("invalid_data", format!("partition layout: {e}")))
        });
    let rotational = query(h, StorageDeviceSeekPenaltyProperty.0, 64)
        .map_err(|e| os_fail(&e, "seek penalty"))
        .and_then(|b| {
            parse::seek_penalty(&b).map_err(|e| fail("invalid_data", format!("seek penalty: {e}")))
        });
    let temps = query(h, StorageDeviceTemperatureProperty.0, 1024)
        .map_err(|e| os_fail(&e, "temperature"))
        .and_then(|b| {
            parse::temperature(&b).map_err(|e| fail("unsupported", format!("temperature: {e}")))
        });
    let read_only = match ioctl(h, IOCTL_DISK_IS_WRITABLE, &[], 0) {
        Ok(_) => false,
        Err(e) => is(&e, 19),
    };
    let t = |f: fn(&parse::Temperatures) -> Option<f64>| match &temps {
        Ok(v) => f(v)
            .map(Avail::ok)
            .unwrap_or_else(|| Avail::coded("not_reported", "not reported by the device")),
        Err((c, m)) => Avail::coded(c, m.clone()),
    };
    let nvme = if bus == 17 {
        nvme_log(h, path)
    } else {
        Err(fail("not_nvme", "not an NVMe device"))
    };
    let mut sources = vec![
        SourceRead::new(
            "ioctl_storage",
            format!("{path}: IOCTL_STORAGE_QUERY_PROPERTY StorageDeviceProperty"),
            &desc,
            |_| "read".into(),
        ),
        SourceRead::new(
            "ioctl_temperature",
            format!("{path}: IOCTL_STORAGE_QUERY_PROPERTY StorageDeviceTemperatureProperty"),
            &temps,
            |_| "read".into(),
        ),
        SourceRead::new(
            "ioctl_layout",
            format!("{path}: IOCTL_DISK_GET_DRIVE_LAYOUT_EX"),
            &layout,
            |l| format!("{} partitions", l.entries.len()),
        ),
    ];
    if bus == 17 {
        sources.push(SourceRead::new(
            crate::NVME_LOG,
            format!("{path}: IOCTL_STORAGE_QUERY_PROPERTY StorageDeviceProtocolSpecificProperty, NVMe log page 02h"),
            &nvme,
            |_| "read".into(),
        ));
    }
    let smart = if bus == 17 {
        Err(fail(
            "not_ata",
            "NVMe devices have no ATA SMART attribute table; see the NVMe health log",
        ))
    } else {
        Err(fail(
            "write_handle",
            "Windows returns ATA SMART data only to a disk handle opened with write access; OpenDisk opens disks without write access",
        ))
    };
    let (style, partitions) = match &layout {
        Ok(l) => (
            Avail::ok(l.style.to_string()),
            l.entries.iter().map(|e| partition(n, e, l.style)).collect(),
        ),
        Err((c, m)) => (Avail::coded(c, m.clone()), vec![]),
    };
    Device {
        name: format!("PhysicalDrive{n}"),
        size: geometry.as_ref().map(|g| g.0).unwrap_or(0),
        model: text(|d| d.product.clone(), "model"),
        vendor: text(|d| d.vendor.clone(), "vendor"),
        serial: text(|d| d.serial.clone(), "serial number"),
        firmware: text(|d| d.revision.clone(), "firmware"),
        transport: match &desc {
            Ok(d) => parse::bus_name(d.bus)
                .map(|b| Avail::ok(b.to_string()))
                .unwrap_or_else(|| Avail::coded("not_reported", "bus not recognised")),
            Err((c, m)) => Avail::coded(c, m.clone()),
        },
        rotational: avail(rotational),
        removable: desc.as_ref().map(|d| d.removable).unwrap_or(false),
        read_only,
        sector_size: avail(geometry.map(|g| g.1)),
        partition_style: style,
        partitions,
        mounts: vec![],
        state: Avail::coded("not_reported", "not read on Windows"),
        health: build_health(HealthInput {
            sensor: t(|v| v.current),
            warning: t(|v| v.warning),
            critical: t(|v| v.critical),
            sensor_origin: "ioctl_temperature",
            nvme,
            smart,
        }),
        sources,
        assessment: None,
    }
}

fn wmi_fail(e: wmi::WMIError, what: &str) -> Fail {
    match e {
        wmi::WMIError::HResultError { hres } => storage_wmi::hresult_fail(hres, what),
        other => fail("os_error", format!("{what}: {other}")),
    }
}

fn wql(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

fn query_wmi() -> Query {
    let con = match wmi::WMIConnection::with_namespace_path(storage_wmi::NAMESPACE) {
        Ok(c) => c,
        Err(e) => {
            let f = wmi_fail(e, "WMI Storage Management");
            return Query {
                disks: Err(f.clone()),
                reliability: Err(f),
            };
        }
    };
    let disks: Result<Vec<PhysicalDisk>, Fail> = con
        .raw_query("SELECT ObjectId, DeviceId, FriendlyName, SerialNumber, MediaType, BusType, HealthStatus, OperationalStatus, Size, FirmwareVersion FROM MSFT_PhysicalDisk")
        .map_err(|e| wmi_fail(e, "MSFT_PhysicalDisk"));
    let reliability = disks.clone().map(|list| {
        list.iter()
            .filter_map(|d| Some((d.device_id.clone()?, d.object_id.clone()?)))
            .map(|(id, obj)| {
                let q = format!(
                    "ASSOCIATORS OF {{MSFT_PhysicalDisk.ObjectId=\"{}\"}} WHERE AssocClass = MSFT_PhysicalDiskToStorageReliabilityCounter",
                    wql(&obj)
                );
                let r = con
                    .raw_query::<Reliability>(q)
                    .map_err(|e| wmi_fail(e, "MSFT_StorageReliabilityCounter"))
                    .and_then(|l| {
                        l.into_iter().next().ok_or_else(|| {
                            fail(
                                "not_reported",
                                "Windows returned no reliability counter for this drive",
                            )
                        })
                    });
                (id, r)
            })
            .collect()
    });
    Query { disks, reliability }
}

pub fn storage_query(timeout: Duration) -> Query {
    let (tx, rx) = std::sync::mpsc::channel();
    let spawned = std::thread::Builder::new()
        .name("opendisk-wmi".into())
        .spawn(move || {
            let _ = tx.send(query_wmi());
        });
    let late = |what: String| {
        let f = fail("timeout", what);
        Query {
            disks: Err(f.clone()),
            reliability: Err(f),
        }
    };
    if let Err(e) = spawned {
        return late(format!("WMI query thread could not start: {e}"));
    }
    rx.recv_timeout(timeout).unwrap_or_else(|_| {
        late(format!(
            "WMI Storage Management did not answer within {} s",
            timeout.as_secs()
        ))
    })
}

pub fn devices() -> Vec<Device> {
    let mut out = vec![];
    for n in 0..64u32 {
        let path = format!("\\\\.\\PhysicalDrive{n}");
        if let Ok(h) = open(&path, 0) {
            out.push((n, device(n, &h, &path)));
        }
    }
    if out.is_empty() {
        return vec![];
    }
    let q = storage_query(Duration::from_secs(20));
    out.into_iter()
        .map(|(n, mut d)| {
            storage_wmi::apply(&mut d, &n.to_string(), &q);
            d
        })
        .collect()
}

pub fn volume_extent(mount: &str) -> Option<(String, u64)> {
    let b = mount.as_bytes();
    if b.len() < 2 || !b[0].is_ascii_alphabetic() || b[1] != b':' || b.len() > 3 {
        return None;
    }
    let h = open(&format!("\\\\.\\{}", &mount[..2]), 0).ok()?;
    let raw = ioctl(&h, IOCTL_VOLUME_GET_VOLUME_DISK_EXTENTS, &[], 1024).ok()?;
    let ext = parse::volume_extents(&raw).ok()?;
    let (disk, start, _) = ext.first()?;
    Some((format!("PhysicalDrive{disk}"), *start))
}
