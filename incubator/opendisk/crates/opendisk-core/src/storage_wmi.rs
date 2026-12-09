use crate::{fail, Avail, Device, Fail, Health, ReportedStatus, SourceRead};
use serde::Deserialize;

pub const PHYSICAL_DISK: &str = "wmi_physical_disk";
pub const RELIABILITY: &str = "wmi_reliability";
pub const NAMESPACE: &str = "ROOT\\Microsoft\\Windows\\Storage";

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename = "MSFT_PhysicalDisk", rename_all = "PascalCase", default)]
pub struct PhysicalDisk {
    pub object_id: Option<String>,
    pub device_id: Option<String>,
    pub friendly_name: Option<String>,
    pub serial_number: Option<String>,
    pub media_type: Option<u16>,
    pub bus_type: Option<u16>,
    pub health_status: Option<u16>,
    pub operational_status: Option<Vec<u16>>,
    pub size: Option<u64>,
    pub firmware_version: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(
    rename = "MSFT_StorageReliabilityCounter",
    rename_all = "PascalCase",
    default
)]
pub struct Reliability {
    pub device_id: Option<String>,
    pub temperature: Option<u8>,
    pub temperature_max: Option<u8>,
    pub wear: Option<u8>,
    pub power_on_hours: Option<u32>,
    pub read_errors_total: Option<u64>,
    pub read_errors_corrected: Option<u64>,
    pub read_errors_uncorrected: Option<u64>,
    pub write_errors_total: Option<u64>,
    pub write_errors_corrected: Option<u64>,
    pub write_errors_uncorrected: Option<u64>,
    pub start_stop_cycle_count: Option<u32>,
    pub load_unload_cycle_count: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct Snapshot {
    pub disks: Vec<PhysicalDisk>,
    pub reliability: Vec<Reliability>,
}

pub type ReliabilityList = Vec<(String, Result<Reliability, Fail>)>;

pub struct Query {
    pub disks: Result<Vec<PhysicalDisk>, Fail>,
    pub reliability: Result<ReliabilityList, Fail>,
}

impl Query {
    pub fn from_snapshot(s: Snapshot) -> Query {
        let rel = s
            .reliability
            .into_iter()
            .filter_map(|r| r.device_id.clone().map(|id| (id, Ok(r))))
            .collect();
        Query {
            disks: Ok(s.disks),
            reliability: Ok(rel),
        }
    }
}

pub fn health_status(v: u16) -> &'static str {
    match v {
        0 => "healthy",
        1 => "warning",
        2 => "unhealthy",
        _ => "unknown",
    }
}

pub fn operational_status(v: u16) -> String {
    match v {
        0 => "Unknown",
        1 => "Other",
        2 => "OK",
        3 => "Degraded",
        4 => "Stressed",
        5 => "Predictive failure",
        6 => "Error",
        7 => "Non-recoverable error",
        8 => "Starting",
        9 => "Stopping",
        10 => "Stopped",
        11 => "In service",
        12 => "No contact",
        13 => "Lost communication",
        14 => "Aborted",
        15 => "Dormant",
        16 => "Supporting entity in error",
        17 => "Completed",
        18 => "Power mode",
        other => return format!("code {other}"),
    }
    .to_string()
}

pub fn hresult_fail(hres: i32, what: &str) -> Fail {
    let h = hres as u32;
    match h {
        0x8004_1003 | 0x8007_0005 => fail(
            "needs_admin",
            format!("{what}: access denied by WMI (0x{h:08X}); this needs administrator rights"),
        ),
        0x8004_100E | 0x8004_1010 => fail(
            "unsupported",
            format!("{what}: the Windows Storage Management provider is not available (0x{h:08X})"),
        ),
        _ => fail("os_error", format!("{what}: WMI error 0x{h:08X}")),
    }
}

fn apply_disk(h: &mut Health, d: &PhysicalDisk) {
    if let Some(s) = d.health_status {
        let ops: Vec<String> = d
            .operational_status
            .clone()
            .unwrap_or_default()
            .into_iter()
            .map(operational_status)
            .collect();
        if !h.reported_status.is_available() {
            h.reported_status = Avail::ok(ReportedStatus {
                status: health_status(s).into(),
                detail: (!ops.is_empty()).then(|| ops.join(", ")),
                origin: PHYSICAL_DISK.into(),
            });
            h.origins
                .insert("reported_status".into(), PHYSICAL_DISK.into());
        }
    }
}

fn apply_reliability(h: &mut Health, r: &Reliability) {
    const O: &str = RELIABILITY;
    let temp = r.temperature.filter(|&t| t > 0).map(f64::from);
    h.set("temperature_c", O, |h| &mut h.temperature_c, temp);
    h.set(
        "max_temperature_c",
        O,
        |h| &mut h.max_temperature_c,
        r.temperature_max.filter(|&t| t > 0).map(f64::from),
    );
    h.set("wear_percent", O, |h| &mut h.wear_percent, r.wear);
    h.set(
        "power_on_hours",
        O,
        |h| &mut h.power_on_hours,
        r.power_on_hours.map(u64::from),
    );
    h.set(
        "power_cycles",
        O,
        |h| &mut h.power_cycles,
        r.start_stop_cycle_count.map(u64::from),
    );
    let e = [
        ("errors.read_total", r.read_errors_total),
        ("errors.read_corrected", r.read_errors_corrected),
        ("errors.read_uncorrected", r.read_errors_uncorrected),
        ("errors.write_total", r.write_errors_total),
        ("errors.write_corrected", r.write_errors_corrected),
        ("errors.write_uncorrected", r.write_errors_uncorrected),
    ];
    h.set(e[0].0, O, |h| &mut h.errors.read_total, e[0].1);
    h.set(e[1].0, O, |h| &mut h.errors.read_corrected, e[1].1);
    h.set(e[2].0, O, |h| &mut h.errors.read_uncorrected, e[2].1);
    h.set(e[3].0, O, |h| &mut h.errors.write_total, e[3].1);
    h.set(e[4].0, O, |h| &mut h.errors.write_corrected, e[4].1);
    h.set(e[5].0, O, |h| &mut h.errors.write_uncorrected, e[5].1);
}

fn retag_missing<T>(a: &mut Avail<T>, why: &Fail) {
    if !a.is_available()
        && matches!(
            a.code(),
            Some("not_reported") | Some("write_handle") | Some("unsupported") | Some("os_error")
        )
    {
        *a = Avail::coded(&why.0, why.1.clone());
    }
}

pub fn apply(d: &mut Device, number: &str, q: &Query) {
    let loc = format!("{NAMESPACE}: MSFT_PhysicalDisk DeviceId {number}");
    let disk = q.disks.as_ref().map_err(Clone::clone).and_then(|l| {
        l.iter()
            .find(|x| x.device_id.as_deref() == Some(number))
            .cloned()
            .ok_or_else(|| {
                fail(
                    "not_reported",
                    "Windows lists no MSFT_PhysicalDisk for this drive",
                )
            })
    });
    d.sources
        .push(SourceRead::new(PHYSICAL_DISK, loc, &disk, |_| {
            "read".into()
        }));
    if let Ok(x) = &disk {
        apply_disk(&mut d.health, x);
        if !d.rotational.is_available() {
            match x.media_type {
                Some(3) => d.rotational = Avail::ok(true),
                Some(4) | Some(5) => d.rotational = Avail::ok(false),
                _ => {}
            }
        }
    }
    let rel = match &q.reliability {
        Err(f) => Err(f.clone()),
        Ok(list) => list
            .iter()
            .find(|(id, _)| id == number)
            .map(|(_, r)| r.clone())
            .unwrap_or_else(|| {
                Err(fail(
                    "not_reported",
                    "Windows returned no reliability counter for this drive",
                ))
            }),
    };
    d.sources.push(SourceRead::new(
        RELIABILITY,
        format!("{NAMESPACE}: MSFT_StorageReliabilityCounter of disk {number}"),
        &rel,
        |_| "read".into(),
    ));
    let why = match &rel {
        Ok(r) => {
            apply_reliability(&mut d.health, r);
            fail(
                "not_reported",
                "not reported in MSFT_StorageReliabilityCounter for this drive",
            )
        }
        Err(f) => f.clone(),
    };
    if rel.is_ok() || why.0 == "needs_admin" {
        let f = &why;
        {
            let h = &mut d.health;
            retag_missing(&mut h.temperature_c, f);
            retag_missing(&mut h.max_temperature_c, f);
            retag_missing(&mut h.wear_percent, f);
            retag_missing(&mut h.power_on_hours, f);
            retag_missing(&mut h.power_cycles, f);
            let e = &mut h.errors;
            for a in [
                &mut e.read_total,
                &mut e.read_corrected,
                &mut e.read_uncorrected,
                &mut e.write_total,
                &mut e.write_corrected,
                &mut e.write_uncorrected,
            ] {
                retag_missing(a, f);
            }
        }
    }
}
