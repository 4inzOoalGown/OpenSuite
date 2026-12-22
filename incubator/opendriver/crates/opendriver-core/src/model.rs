use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Platform {
    Windows,
    Linux,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    Live,
    Fixture,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Problem,
    NoDriver,
    NotPresent,
    Ok,
    Unknown,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Flag {
    Problem,
    Unsigned,
    NoDriver,
    NotPresent,
    Tainted,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Problem {
    pub code: u32,
    pub meaning: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub class: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub class_reported: Option<String>,
    pub bus: Option<String>,
    pub manufacturer: Option<String>,
    pub driver: Option<String>,
    pub provider: Option<String>,
    pub version: Option<String>,
    pub date: Option<String>,
    pub inf: Option<String>,
    pub signer: Option<String>,
    pub signed: Option<bool>,
    pub status: Option<Status>,
    pub status_text: Option<String>,
    pub problem: Option<Problem>,
    pub module: Option<String>,
    pub builtin: Option<bool>,
    pub modalias: Option<String>,
    pub hardware_ids: Vec<String>,
    pub path: Option<String>,
    pub taint: Option<String>,
    pub flags: Vec<Flag>,
    #[serde(skip)]
    pub track: Track,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Track {
    pub hw: Option<String>,
    pub serial: Option<String>,
    pub location: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct Module {
    pub name: String,
    pub size: Option<u64>,
    pub refcount: Option<i64>,
    pub used_by: Vec<String>,
    pub state: Option<String>,
    pub version: Option<String>,
    pub srcversion: Option<String>,
    pub taint: Option<String>,
    pub taint_meaning: Vec<String>,
    pub devices: usize,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Inventory {
    pub app: String,
    pub version: String,
    pub lang: String,
    pub host_os: String,
    pub platform: Option<Platform>,
    pub origin: Origin,
    pub fixture: Option<String>,
    pub source: String,
    pub collected_at: i64,
    pub read_only: String,
    pub notice: Option<String>,
    pub errors: Vec<String>,
    pub devices: Vec<Device>,
    pub modules: Vec<Module>,
}

pub fn fnv(s: &str) -> u64 {
    s.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

pub fn unify_classes(devices: &mut [Device]) {
    use std::collections::HashMap;
    let mut counts: HashMap<String, Vec<(String, usize, usize)>> = HashMap::new();
    for (i, d) in devices.iter_mut().enumerate() {
        d.class = d
            .class
            .as_deref()
            .map(str::trim)
            .filter(|c| !c.is_empty())
            .map(str::to_string);
        if let Some(c) = &d.class {
            let v = counts.entry(c.to_lowercase()).or_default();
            match v.iter_mut().find(|(s, _, _)| s == c) {
                Some(e) => e.1 += 1,
                None => v.push((c.clone(), 1, i)),
            }
        }
    }
    let chosen: HashMap<String, String> = counts
        .into_iter()
        .filter_map(|(k, v)| {
            v.into_iter()
                .min_by(|a, b| b.1.cmp(&a.1).then(a.2.cmp(&b.2)))
                .map(|(s, _, _)| (k, s))
        })
        .collect();
    for d in devices.iter_mut() {
        if let Some(c) = d.class.clone() {
            let best = &chosen[&c.to_lowercase()];
            if *best != c {
                d.class = Some(best.clone());
                d.class_reported = Some(c);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dev(name: &str, class: Option<&str>) -> Device {
        Device {
            id: name.into(),
            name: name.into(),
            class: class.map(str::to_string),
            ..Device::default()
        }
    }

    fn classes(d: &[Device]) -> Vec<Option<&str>> {
        d.iter().map(|d| d.class.as_deref()).collect()
    }

    #[test]
    fn classes_differing_only_in_case_are_one_class() {
        let mut d = vec![
            dev("wifi", Some("Net")),
            dev("eth", Some("Net")),
            dev("wan1", Some("NET")),
            dev("wan2", Some("NET")),
            dev("vpn", Some("Net")),
            dev("gpu", Some("Display")),
            dev("odd", Some("display")),
            dev("none", None),
            dev("blank", Some("  ")),
        ];
        unify_classes(&mut d);
        assert_eq!(
            classes(&d),
            [
                Some("Net"),
                Some("Net"),
                Some("Net"),
                Some("Net"),
                Some("Net"),
                Some("Display"),
                Some("Display"),
                None,
                None
            ]
        );
        assert_eq!(d[2].class_reported.as_deref(), Some("NET"));
        assert_eq!(d[0].class_reported, None);
        assert_eq!(d[6].class_reported.as_deref(), Some("display"));
    }

    #[test]
    fn most_common_spelling_wins_then_first_seen() {
        let mut d = vec![
            dev("a", Some("USB")),
            dev("b", Some("USB")),
            dev("c", Some("Usb")),
        ];
        unify_classes(&mut d);
        assert_eq!(classes(&d), [Some("USB"); 3]);
        assert_eq!(d[2].class_reported.as_deref(), Some("Usb"));

        let mut tie = vec![dev("a", Some("Net")), dev("b", Some("NET"))];
        unify_classes(&mut tie);
        assert_eq!(classes(&tie), [Some("Net"); 2]);
        let mut tie2 = vec![dev("a", Some("NET")), dev("b", Some("Net"))];
        unify_classes(&mut tie2);
        assert_eq!(classes(&tie2), [Some("NET"); 2]);
        assert_eq!(tie2[1].class_reported.as_deref(), Some("Net"));

        let mut one = vec![dev("a", Some("MEDIA"))];
        unify_classes(&mut one);
        assert_eq!(classes(&one), [Some("MEDIA")]);
        assert_eq!(one[0].class_reported, None);
    }
}
