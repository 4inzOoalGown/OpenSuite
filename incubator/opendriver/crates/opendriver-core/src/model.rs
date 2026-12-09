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
