use crate::model::{Device, Flag, Problem, Status};
use crate::text::{problem_meaning, Lang};
use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize, Debug, Clone, Default)]
#[serde(rename = "Win32_PnPEntity", rename_all = "PascalCase")]
pub struct PnpEntity {
    #[serde(rename = "DeviceID")]
    pub device_id: Option<String>,
    pub name: Option<String>,
    #[serde(rename = "PNPClass")]
    pub pnp_class: Option<String>,
    pub manufacturer: Option<String>,
    pub config_manager_error_code: Option<u32>,
    pub status: Option<String>,
    pub service: Option<String>,
    pub present: Option<bool>,
    #[serde(rename = "HardwareID")]
    pub hardware_id: Option<Vec<String>>,
}

#[derive(Deserialize, Serialize, Debug, Clone, Default)]
#[serde(rename = "Win32_PnPSignedDriver", rename_all = "PascalCase")]
pub struct SignedDriver {
    #[serde(rename = "DeviceID")]
    pub device_id: Option<String>,
    pub device_name: Option<String>,
    pub device_class: Option<String>,
    pub driver_provider_name: Option<String>,
    pub driver_version: Option<String>,
    pub driver_date: Option<String>,
    pub inf_name: Option<String>,
    pub signer: Option<String>,
    pub is_signed: Option<bool>,
    pub manufacturer: Option<String>,
    pub location: Option<String>,
}

#[derive(Deserialize, Serialize, Debug, Clone, Default)]
pub struct WmiSnapshot {
    pub description: Option<String>,
    #[serde(default)]
    pub entities: Vec<PnpEntity>,
    #[serde(default)]
    pub drivers: Vec<SignedDriver>,
    #[serde(default)]
    pub errors: Vec<String>,
}

pub fn cim_date(s: &str) -> Option<String> {
    let d = s.get(..8)?;
    if !d.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let (y, m, day) = (&d[..4], &d[4..6], &d[6..8]);
    let (mi, di): (u32, u32) = (m.parse().ok()?, day.parse().ok()?);
    if !(1..=12).contains(&mi) || !(1..=31).contains(&di) {
        return None;
    }
    Some(format!("{y}-{m}-{day}"))
}

pub(crate) fn clean(s: &Option<String>) -> Option<String> {
    s.as_ref()
        .map(|x| x.trim().to_string())
        .filter(|x| !x.is_empty())
}

fn merge_driver(d: &mut Device, s: &SignedDriver) {
    d.provider = clean(&s.driver_provider_name);
    d.version = clean(&s.driver_version);
    d.date = s.driver_date.as_deref().and_then(cim_date);
    d.inf = clean(&s.inf_name);
    d.signer = clean(&s.signer);
    d.signed = s.is_signed;
    d.track.location = clean(&s.location);
    if d.class.is_none() {
        d.class = clean(&s.device_class);
    }
    if d.manufacturer.is_none() {
        d.manufacturer = clean(&s.manufacturer);
    }
}

pub fn finish(d: &mut Device, code: Option<u32>, lang: Lang) {
    d.flags.clear();
    match code {
        Some(0) => d.status = Some(Status::Ok),
        Some(45) => {
            d.status = Some(Status::NotPresent);
            d.flags.push(Flag::NotPresent);
        }
        Some(c) => {
            d.status = Some(if c == 28 {
                Status::NoDriver
            } else {
                Status::Problem
            });
            d.flags.push(Flag::Problem);
            if c == 28 {
                d.flags.push(Flag::NoDriver);
            }
            d.problem = Some(Problem {
                code: c,
                meaning: problem_meaning(c, lang),
            });
        }
        None => d.status = Some(Status::Unknown),
    }
    if d.signed == Some(false) {
        d.flags.push(Flag::Unsigned);
    }
}

pub fn devices(snap: &WmiSnapshot, lang: Lang) -> Vec<Device> {
    let mut out: Vec<Device> = Vec::new();
    for e in &snap.entities {
        let Some(id) = clean(&e.device_id) else {
            continue;
        };
        let mut d = Device {
            name: clean(&e.name).unwrap_or_else(|| id.clone()),
            class: clean(&e.pnp_class),
            bus: id.split('\\').next().map(str::to_string),
            manufacturer: clean(&e.manufacturer),
            driver: clean(&e.service),
            status_text: clean(&e.status),
            hardware_ids: e.hardware_id.clone().unwrap_or_default(),
            id,
            ..Device::default()
        };
        if let Some(s) = snap.drivers.iter().find(|s| {
            s.device_id
                .as_deref()
                .is_some_and(|x| x.eq_ignore_ascii_case(&d.id))
        }) {
            merge_driver(&mut d, s);
        }
        let code = match (e.config_manager_error_code, e.present) {
            (Some(0) | None, Some(false)) => Some(45),
            (c, _) => c,
        };
        finish(&mut d, code, lang);
        out.push(d);
    }
    for s in &snap.drivers {
        let Some(id) = clean(&s.device_id) else {
            continue;
        };
        if out.iter().any(|d| d.id.eq_ignore_ascii_case(&id)) {
            continue;
        }
        let mut d = Device {
            name: clean(&s.device_name).unwrap_or_else(|| id.clone()),
            bus: id.split('\\').next().map(str::to_string),
            id,
            ..Device::default()
        };
        merge_driver(&mut d, s);
        finish(&mut d, None, lang);
        out.push(d);
    }
    crate::model::unify_classes(&mut out);
    out.sort_by(|a, b| {
        (
            a.class.as_deref().unwrap_or("~").to_lowercase(),
            a.name.to_lowercase(),
        )
            .cmp(&(
                b.class.as_deref().unwrap_or("~").to_lowercase(),
                b.name.to_lowercase(),
            ))
    });
    out
}
