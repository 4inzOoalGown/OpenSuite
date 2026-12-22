pub mod linux;
pub mod windows;

use crate::obs::Observation;
use crate::probe::{Os, Probe};
use serde::{Deserialize, Serialize};
use std::time::Instant;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SoftwareItem {
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub publisher: String,
    #[serde(default)]
    pub arch: String,
    pub source: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub installed: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GroupTiming {
    pub group: String,
    pub ms: u64,
}

#[derive(Debug, Default)]
pub struct Collected {
    pub observations: Vec<Observation>,
    pub software: Vec<SoftwareItem>,
    pub timings: Vec<GroupTiming>,
}

impl Collected {
    pub fn timed(&mut self, group: &str, f: impl FnOnce(&mut Collected)) {
        let t = Instant::now();
        f(self);
        self.timings.push(GroupTiming {
            group: group.into(),
            ms: t.elapsed().as_millis() as u64,
        });
    }
    pub fn push(&mut self, o: Observation) {
        self.observations.push(o);
    }
}

pub fn collect(p: &dyn Probe, progress: &dyn Fn(&str)) -> Collected {
    let mut c = Collected::default();
    match p.os() {
        Os::Linux => linux::collect(p, &mut c, progress),
        Os::Windows => windows::collect(p, &mut c, progress),
        os => c.push(Observation::unknown(
            "macos.not_implemented",
            "not_implemented",
            format!("Checks for {os:?} are not implemented in this version"),
            "OpenAudit",
        )),
    }
    c
}

pub fn collect_for(p: &dyn Probe, check: &str) -> Vec<Observation> {
    let mut c = Collected::default();
    match p.os() {
        Os::Linux => linux::collect_for(p, &mut c, check),
        Os::Windows => windows::collect_for(p, &mut c, check),
        _ => {}
    }
    c.observations.retain(|o| o.id == check);
    c.observations
}
