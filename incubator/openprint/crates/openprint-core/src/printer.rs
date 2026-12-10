use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Moonraker,
    Octoprint,
    Prusalink,
}

impl Kind {
    pub fn parse(s: &str) -> Result<Kind> {
        match s {
            "moonraker" => Ok(Kind::Moonraker),
            "octoprint" => Ok(Kind::Octoprint),
            "prusalink" => Ok(Kind::Prusalink),
            "bambu" => Err(Error::new(
                "bambu_unsupported",
                "Bambu Lab printers are not supported: there is no published local API specification",
            )),
            _ => Err(Error::invalid("kind", format!("unknown printer API {s}"))),
        }
    }
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Moonraker => "moonraker",
            Kind::Octoprint => "octoprint",
            Kind::Prusalink => "prusalink",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum State {
    #[default]
    Unknown,
    Offline,
    Idle,
    Printing,
    Paused,
    Finished,
    Cancelled,
    Error,
    Busy,
}

impl State {
    pub fn startable(self) -> bool {
        matches!(self, State::Idle | State::Finished | State::Cancelled)
    }
    pub fn active(self) -> bool {
        matches!(self, State::Printing | State::Paused)
    }
    pub fn as_str(self) -> &'static str {
        match self {
            State::Unknown => "unknown",
            State::Offline => "offline",
            State::Idle => "idle",
            State::Printing => "printing",
            State::Paused => "paused",
            State::Finished => "finished",
            State::Cancelled => "cancelled",
            State::Error => "error",
            State::Busy => "busy",
        }
    }
    pub fn parse(s: &str) -> State {
        serde_json::from_value(Value::String(s.into())).unwrap_or_default()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Heater {
    pub id: String,
    pub actual: Option<f64>,
    pub target: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct Status {
    pub state: State,
    pub message: Option<String>,
    pub heaters: Vec<Heater>,
    pub progress: Option<f64>,
    pub file: Option<String>,
    pub elapsed_s: Option<f64>,
    pub remaining_s: Option<f64>,
    pub remaining_estimated: bool,
    pub filament_used_mm: Option<f64>,
    pub job_id: Option<String>,
}

impl Status {
    pub fn offline(message: impl Into<String>) -> Status {
        Status {
            state: State::Offline,
            message: Some(message.into()),
            ..Status::default()
        }
    }
    pub fn heater(&self, id: &str) -> Option<&Heater> {
        self.heaters.iter().find(|h| h.id == id)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct FirmwareLimits {
    pub nozzle_max: Option<f64>,
    pub bed_max: Option<f64>,
    pub chamber_max: Option<f64>,
    pub source: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RemoteFile {
    pub path: String,
    pub name: String,
    pub size: Option<u64>,
    pub modified: Option<i64>,
    pub est_time_s: Option<f64>,
    pub filament_mm: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Camera {
    pub id: String,
    pub name: String,
    pub stream_url: Option<String>,
    pub snapshot_url: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct Caps {
    pub set_temperature: bool,
    pub emergency_stop: bool,
    pub firmware_limits: bool,
    pub camera_stream: bool,
    pub heaters: &'static [&'static str],
}

#[derive(Debug, Clone, Serialize)]
pub struct Snapshot {
    pub mime: String,
    pub data: Vec<u8>,
}

pub trait Driver: Send + Sync {
    fn kind(&self) -> Kind;
    fn caps(&self) -> Caps;
    fn version(&self) -> Result<Value>;
    fn status(&self) -> Result<Status>;
    fn files(&self) -> Result<Vec<RemoteFile>>;
    fn upload(&self, name: &str, data: &[u8]) -> Result<String>;
    fn start(&self, path: &str) -> Result<()>;
    fn pause(&self) -> Result<()>;
    fn resume(&self) -> Result<()>;
    fn cancel(&self) -> Result<()>;
    fn emergency_stop(&self) -> Result<()> {
        Err(Error::unsupported("emergency_stop", "no_api"))
    }
    fn set_target(&self, _heater: &str, _target: f64) -> Result<()> {
        Err(Error::unsupported("set_temperature", "no_api"))
    }
    fn limits(&self) -> Result<FirmwareLimits> {
        Ok(FirmwareLimits::default())
    }
    fn cameras(&self) -> Result<Vec<Camera>>;
    fn snapshot(&self, cam: &Camera) -> Result<Snapshot>;
}

pub fn safe_name(name: &str) -> Result<String> {
    let base = name
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("")
        .trim()
        .to_string();
    let ext_ok = base
        .rsplit_once('.')
        .map(|(_, e)| crate::gcode::EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
        .unwrap_or(false);
    if base.is_empty()
        || base.starts_with('.')
        || base.len() > 120
        || !base
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | ' ' | '+'))
    {
        return Err(Error::invalid(
            "file",
            "file names may only contain letters, digits, space, . _ - +",
        ));
    }
    if !ext_ok {
        return Err(Error::new(
            "not_gcode",
            "only plain-text G-code files (.gcode, .gco, .g) can be sent",
        ));
    }
    Ok(base)
}

pub fn multipart(
    fields: &[(&str, &str)],
    file_field: &str,
    name: &str,
    data: &[u8],
) -> (String, Vec<u8>) {
    let boundary = format!("----OpenPrint{}", &crate::gcode::sha256(data)[..24]);
    let mut b = Vec::with_capacity(data.len() + 512);
    for (k, v) in fields {
        b.extend_from_slice(
            format!("--{boundary}\r\nContent-Disposition: form-data; name=\"{k}\"\r\n\r\n{v}\r\n")
                .as_bytes(),
        );
    }
    b.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"{file_field}\"; filename=\"{name}\"\r\nContent-Type: application/octet-stream\r\n\r\n"
        )
        .as_bytes(),
    );
    b.extend_from_slice(data);
    b.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    (format!("multipart/form-data; boundary={boundary}"), b)
}

pub fn num(v: &Value) -> Option<f64> {
    v.as_f64().filter(|x| x.is_finite())
}
