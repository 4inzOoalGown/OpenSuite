use crate::dtc;
use crate::elm::{is_can, Elm, Msg};
use crate::pids::{self, bitmap_pids};
use crate::vin::{self, VinInfo};
use crate::Result;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Supported {
    pub all: BTreeSet<u8>,
    pub per_ecu: BTreeMap<String, BTreeSet<u8>>,
}

fn hex(b: &[u8]) -> String {
    b.iter()
        .map(|x| format!("{x:02X}"))
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn supported(elm: &mut Elm, mode: u8) -> Result<Supported> {
    let mut s = Supported::default();
    let mut base = 0u8;
    loop {
        let req: Vec<u8> = if mode == 2 {
            vec![2, base, 0]
        } else {
            vec![mode, base]
        };
        let msgs = match elm.obd(&req) {
            Ok(m) => m,
            Err(e) if base == 0 => return Err(e),
            Err(_) => break,
        };
        let off = if mode == 2 { 3 } else { 2 };
        for m in msgs
            .iter()
            .filter(|m| m.data.len() >= off + 4 && m.data[0] == mode + 0x40 && m.data[1] == base)
        {
            let p = bitmap_pids(base, &m.data[off..off + 4]);
            s.per_ecu
                .entry(m.ecu.clone())
                .or_default()
                .extend(p.iter().copied());
            s.all.extend(p);
        }
        let next = base.wrapping_add(0x20);
        if base >= 0xC0 || !s.all.contains(&next) {
            break;
        }
        base = next;
    }
    Ok(s)
}

pub fn read_pid(elm: &mut Elm, pid: u8) -> Result<Vec<(String, Vec<u8>)>> {
    Ok(elm
        .obd(&[1, pid])?
        .into_iter()
        .filter(|m| m.data.len() > 2 && m.data[0] == 0x41 && m.data[1] == pid)
        .map(|m| (m.ecu, m.data[2..].to_vec()))
        .collect())
}

pub fn read_value(elm: &mut Elm, pid: u8) -> Result<Option<(String, f64)>> {
    let Some(d) = pids::def(pid) else {
        return Ok(None);
    };
    Ok(read_pid(elm, pid)?
        .into_iter()
        .find_map(|(e, b)| d.decode(&b).map(|v| (e, v))))
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Monitor {
    pub key: String,
    pub available: bool,
    pub complete: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Readiness {
    pub ecu: String,
    pub mil: bool,
    pub dtc_count: u8,
    pub compression: bool,
    pub monitors: Vec<Monitor>,
}

const SPARK: [&str; 8] = [
    "catalyst",
    "heated_catalyst",
    "evap",
    "secondary_air",
    "ac_refrigerant",
    "o2_sensor",
    "o2_heater",
    "egr",
];
const COMPRESSION: [&str; 8] = [
    "nmhc_catalyst",
    "nox_scr",
    "",
    "boost_pressure",
    "",
    "exhaust_gas_sensor",
    "pm_filter",
    "egr_vvt",
];

pub fn readiness(ecu: &str, d: &[u8]) -> Option<Readiness> {
    if d.len() < 4 {
        return None;
    }
    let (a, b, c, dd) = (d[0], d[1], d[2], d[3]);
    let compression = b & 0x08 != 0;
    let mut monitors = vec![];
    for (i, k) in ["misfire", "fuel_system", "components"].iter().enumerate() {
        monitors.push(Monitor {
            key: k.to_string(),
            available: b & (1 << i) != 0,
            complete: b & (1 << (i + 4)) == 0,
        });
    }
    let names = if compression { COMPRESSION } else { SPARK };
    for (i, k) in names.iter().enumerate() {
        if k.is_empty() {
            continue;
        }
        monitors.push(Monitor {
            key: k.to_string(),
            available: c & (1 << i) != 0,
            complete: dd & (1 << i) == 0,
        });
    }
    Some(Readiness {
        ecu: ecu.to_string(),
        mil: a & 0x80 != 0,
        dtc_count: a & 0x7F,
        compression,
        monitors,
    })
}

pub fn read_dtcs(elm: &mut Elm, mode: u8) -> Result<Vec<(String, String)>> {
    let can = is_can(elm.protocol);
    let mut out = vec![];
    for m in elm.obd(&[mode])? {
        if m.data.first() == Some(&(mode + 0x40)) {
            for c in dtc::parse_list(&m.data[1..], can) {
                if !out.iter().any(|(e, x)| *e == m.ecu && *x == c) {
                    out.push((m.ecu.clone(), c));
                }
            }
        }
    }
    Ok(out)
}

pub fn mode9(elm: &mut Elm, pid: u8) -> Result<BTreeMap<String, Vec<u8>>> {
    let can = is_can(elm.protocol);
    let msgs: Vec<Msg> = elm
        .obd(&[9, pid])?
        .into_iter()
        .filter(|m| m.data.len() >= 3 && m.data[0] == 0x49 && m.data[1] == pid)
        .collect();
    let mut out: BTreeMap<String, Vec<(u8, Vec<u8>)>> = BTreeMap::new();
    for m in msgs {
        if can {
            out.entry(m.ecu)
                .or_default()
                .push((0, m.data[3..].to_vec()));
        } else {
            out.entry(m.ecu)
                .or_default()
                .push((m.data[2], m.data[3..].to_vec()));
        }
    }
    Ok(out
        .into_iter()
        .map(|(e, mut v)| {
            v.sort_by_key(|x| x.0);
            (e, v.into_iter().flat_map(|x| x.1).collect())
        })
        .collect())
}

fn ascii(b: &[u8]) -> String {
    b.iter()
        .filter(|c| c.is_ascii_graphic() || **c == b' ')
        .map(|c| *c as char)
        .collect::<String>()
        .trim()
        .to_string()
}

pub fn vin_from(b: &[u8]) -> Option<String> {
    let s: String = b
        .iter()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| *c as char)
        .collect();
    if s.len() >= 17 {
        Some(s[s.len() - 17..].to_string())
    } else {
        None
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct EcuInfo {
    pub id: String,
    pub name: Option<String>,
    pub calibration_ids: Vec<String>,
    pub cvns: Vec<String>,
    pub pids: usize,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct VehicleInfo {
    pub vin: Option<String>,
    pub vin_info: Option<VinInfo>,
    pub ecus: Vec<EcuInfo>,
    pub obd_standard: Option<u8>,
    pub obd_standard_name: Option<String>,
    pub fuel_type: Option<u8>,
    pub fuel_type_key: Option<String>,
    pub fuel_system: Option<String>,
    pub readiness: Vec<Readiness>,
    pub mil: bool,
    pub distance_mil_km: Option<f64>,
    pub distance_since_clear_km: Option<f64>,
    pub warmups_since_clear: Option<f64>,
    pub time_since_clear_min: Option<f64>,
    pub odometer_km: Option<f64>,
    pub mode9_supported: Vec<u8>,
}

pub fn vehicle(elm: &mut Elm, sup: &Supported) -> Result<VehicleInfo> {
    let mut v = VehicleInfo::default();
    let m9 = supported(elm, 9).unwrap_or_default();
    v.mode9_supported = m9.all.iter().copied().collect();
    let mut ecus: BTreeMap<String, EcuInfo> = sup
        .per_ecu
        .iter()
        .map(|(e, p)| {
            (
                e.clone(),
                EcuInfo {
                    id: e.clone(),
                    pids: p.len(),
                    ..EcuInfo::default()
                },
            )
        })
        .collect();
    if m9.all.contains(&0x02) {
        for (e, b) in mode9(elm, 0x02)? {
            if v.vin.is_none() {
                v.vin = vin_from(&b);
            }
            ecus.entry(e.clone()).or_insert_with(|| EcuInfo {
                id: e,
                ..EcuInfo::default()
            });
        }
    }
    if m9.all.contains(&0x04) {
        for (e, b) in mode9(elm, 0x04)? {
            let ids: Vec<String> = b.chunks(16).map(ascii).filter(|s| !s.is_empty()).collect();
            ecus.entry(e.clone())
                .or_insert_with(|| EcuInfo {
                    id: e,
                    ..EcuInfo::default()
                })
                .calibration_ids = ids;
        }
    }
    if m9.all.contains(&0x06) {
        for (e, b) in mode9(elm, 0x06)? {
            let c: Vec<String> = b
                .as_chunks::<4>()
                .0
                .iter()
                .map(|c| c.iter().map(|x| format!("{x:02X}")).collect())
                .collect();
            ecus.entry(e.clone())
                .or_insert_with(|| EcuInfo {
                    id: e,
                    ..EcuInfo::default()
                })
                .cvns = c;
        }
    }
    if m9.all.contains(&0x0A) {
        for (e, b) in mode9(elm, 0x0A)? {
            let n = ascii(&b);
            ecus.entry(e.clone())
                .or_insert_with(|| EcuInfo {
                    id: e,
                    ..EcuInfo::default()
                })
                .name = (!n.is_empty()).then_some(n);
        }
    }
    v.ecus = ecus.into_values().collect();
    v.vin_info = v.vin.as_deref().map(vin::decode);
    if sup.all.contains(&0x01) {
        for (e, d) in read_pid(elm, 0x01)? {
            if let Some(r) = readiness(&e, &d) {
                v.mil |= r.mil;
                v.readiness.push(r);
            }
        }
    }
    if sup.all.contains(&0x1C) {
        v.obd_standard = read_pid(elm, 0x1C)?
            .first()
            .and_then(|x| x.1.first().copied());
        v.obd_standard_name = v
            .obd_standard
            .and_then(pids::obd_standard)
            .map(String::from);
    }
    if sup.all.contains(&0x51) {
        v.fuel_type = read_pid(elm, 0x51)?
            .first()
            .and_then(|x| x.1.first().copied());
        v.fuel_type_key = v.fuel_type.and_then(pids::fuel_type).map(String::from);
    }
    if sup.all.contains(&0x03) {
        v.fuel_system = read_pid(elm, 0x03)?
            .first()
            .and_then(|x| x.1.first().copied())
            .and_then(pids::fuel_system)
            .map(String::from);
    }
    let num = |elm: &mut Elm, pid: u8| -> Result<Option<f64>> {
        if sup.all.contains(&pid) {
            Ok(read_value(elm, pid)?.map(|x| x.1))
        } else {
            Ok(None)
        }
    };
    v.distance_mil_km = num(elm, 0x21)?;
    v.distance_since_clear_km = num(elm, 0x31)?;
    v.warmups_since_clear = num(elm, 0x30)?;
    v.time_since_clear_min = num(elm, 0x4E)?;
    v.odometer_km = num(elm, 0xA6)?;
    Ok(v)
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DtcEntry {
    pub code: String,
    pub kind: String,
    pub ecu: String,
    pub system: String,
    pub scope: String,
    pub group: Option<String>,
    pub description: Option<String>,
    pub raw: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FreezeValue {
    pub pid: u8,
    pub key: String,
    pub value: f64,
    pub unit: String,
    pub raw: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Freeze {
    pub ecu: String,
    pub dtc: String,
    pub values: Vec<FreezeValue>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct DtcScan {
    pub at: i64,
    pub dtcs: Vec<DtcEntry>,
    pub freeze: Vec<Freeze>,
    pub unsupported: Vec<String>,
}

pub fn scan_dtcs(elm: &mut Elm) -> Result<DtcScan> {
    let mut s = DtcScan {
        at: crate::now_ms(),
        ..DtcScan::default()
    };
    for (mode, kind) in [(0x03u8, "stored"), (0x07, "pending"), (0x0A, "permanent")] {
        match read_dtcs(elm, mode) {
            Ok(list) => {
                for (ecu, code) in list {
                    let d = dtc::describe(&code);
                    let raw = dtc::raw(&code)
                        .map(|(a, b)| hex(&[a, b]))
                        .unwrap_or_default();
                    s.dtcs.push(DtcEntry {
                        code: d.code,
                        kind: kind.into(),
                        ecu,
                        system: d.system.into(),
                        scope: d.scope.into(),
                        group: d.group.map(String::from),
                        description: d.description,
                        raw,
                    });
                }
            }
            Err(e) if e.code == "timeout" || e.code == "unknown_command" => {
                s.unsupported.push(kind.into())
            }
            Err(e) => return Err(e),
        }
    }
    s.freeze = freeze_frames(elm)?;
    Ok(s)
}

pub fn freeze_frames(elm: &mut Elm) -> Result<Vec<Freeze>> {
    let mut out = vec![];
    let causes: Vec<(String, String)> = elm
        .obd(&[2, 2, 0])?
        .into_iter()
        .filter(|m| {
            m.data.len() >= 5
                && m.data[0] == 0x42
                && m.data[1] == 0x02
                && (m.data[3] != 0 || m.data[4] != 0)
        })
        .map(|m| (m.ecu, dtc::code(m.data[3], m.data[4])))
        .collect();
    if causes.is_empty() {
        return Ok(out);
    }
    let sup = supported(elm, 2).unwrap_or_default();
    for (ecu, code) in causes {
        let mut f = Freeze {
            ecu: ecu.clone(),
            dtc: code,
            values: vec![],
        };
        let list: Vec<u8> = sup
            .per_ecu
            .get(&ecu)
            .map(|s| s.iter().copied().collect())
            .unwrap_or_default();
        for pid in list {
            let Some(d) = pids::def(pid) else { continue };
            for m in elm.obd(&[2, pid, 0])? {
                if m.ecu == ecu && m.data.len() > 3 && m.data[0] == 0x42 && m.data[1] == pid {
                    if let Some(v) = d.decode(&m.data[3..]) {
                        f.values.push(FreezeValue {
                            pid,
                            key: d.key.into(),
                            value: v,
                            unit: d.unit.into(),
                            raw: hex(&m.data[3..3 + d.len().min(m.data.len() - 3)]),
                        });
                    }
                }
            }
        }
        out.push(f);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn readiness_spark() {
        let r = readiness("7E8", &[0x82, 0x07, 0x65, 0x04]).unwrap();
        assert!(r.mil);
        assert_eq!(r.dtc_count, 2);
        assert!(!r.compression);
        let evap = r.monitors.iter().find(|m| m.key == "evap").unwrap();
        assert!(evap.available && !evap.complete);
        let cat = r.monitors.iter().find(|m| m.key == "catalyst").unwrap();
        assert!(cat.available && cat.complete);
        assert!(
            !r.monitors
                .iter()
                .find(|m| m.key == "egr")
                .unwrap()
                .available
        );
        let d = readiness("10", &[0, 0x0F, 0xEB, 0xEB]).unwrap();
        assert!(d.compression);
        assert!(d
            .monitors
            .iter()
            .any(|m| m.key == "pm_filter" && m.available && !m.complete));
        assert!(readiness("x", &[1, 2]).is_none());
    }

    #[test]
    fn vin_bytes() {
        assert_eq!(
            vin_from(b"\0\0\x001X9TSTV00T5000001").as_deref(),
            Some("1X9TSTV00T5000001")
        );
        assert_eq!(vin_from(b"SHORT"), None);
    }
}
