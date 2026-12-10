use super::snapshot_reply;
use crate::net::{enc, expect_ok, Body, Http};
use crate::printer::{
    multipart, num, Camera, Caps, Driver, FirmwareLimits, Heater, Kind, RemoteFile, Snapshot,
    State, Status,
};
use crate::{Error, Result};
use serde_json::Value;

pub struct Moonraker {
    pub http: Http,
}

const STATUS: &str =
    "/printer/objects/query?webhooks&print_stats&virtual_sdcard&extruder&heater_bed";

fn heater_name(id: &str) -> Option<&'static str> {
    match id {
        "tool0" => Some("extruder"),
        "bed" => Some("heater_bed"),
        _ => None,
    }
}

impl Moonraker {
    fn result(&self, path: &str) -> Result<Value> {
        Ok(self.http.get_json(path)?["result"].take())
    }
    fn post(&self, path: &str) -> Result<()> {
        let r = self.http.request("POST", path, Body::Empty, &[])?;
        expect_ok(&r, path)
    }
}

impl Driver for Moonraker {
    fn kind(&self) -> Kind {
        Kind::Moonraker
    }
    fn caps(&self) -> Caps {
        Caps {
            set_temperature: true,
            emergency_stop: true,
            firmware_limits: true,
            camera_stream: true,
            heaters: &["tool0", "bed"],
        }
    }
    fn version(&self) -> Result<Value> {
        let r = self.result("/server/info")?;
        Ok(serde_json::json!({
            "api": "moonraker",
            "server": r["moonraker_version"],
            "firmware_state": r["klippy_state"],
        }))
    }
    fn status(&self) -> Result<Status> {
        let reply = self.http.request("GET", STATUS, Body::Empty, &[])?;
        if !reply.ok() {
            let info = self.result("/server/info")?;
            let st = info["klippy_state"].as_str().unwrap_or("unknown");
            return Ok(Status {
                state: if st == "startup" {
                    State::Busy
                } else {
                    State::Error
                },
                message: Some(format!("Klipper: {st}")),
                ..Status::default()
            });
        }
        let v = reply.json()?;
        let s = &v["result"]["status"];
        let wh = s["webhooks"]["state"].as_str().unwrap_or("ready");
        let ps = &s["print_stats"];
        let mut state = match ps["state"].as_str().unwrap_or("") {
            "standby" => State::Idle,
            "printing" => State::Printing,
            "paused" => State::Paused,
            "complete" => State::Finished,
            "cancelled" => State::Cancelled,
            "error" => State::Error,
            _ => State::Unknown,
        };
        let mut message = ps["message"]
            .as_str()
            .filter(|m| !m.is_empty())
            .map(str::to_string);
        if wh != "ready" {
            state = if wh == "startup" {
                State::Busy
            } else {
                State::Error
            };
            message = s["webhooks"]["state_message"].as_str().map(str::to_string);
        }
        let progress = num(&s["virtual_sdcard"]["progress"]);
        let elapsed = num(&ps["print_duration"]);
        let remaining = match (progress, elapsed) {
            (Some(p), Some(e)) if p > 0.01 && state.active() => Some(e / p - e),
            _ => None,
        };
        let file = ps["filename"]
            .as_str()
            .filter(|f| !f.is_empty())
            .map(str::to_string);
        let heater = |id: &str, k: &str| Heater {
            id: id.into(),
            actual: num(&s[k]["temperature"]),
            target: num(&s[k]["target"]),
        };
        Ok(Status {
            state,
            message,
            heaters: vec![heater("tool0", "extruder"), heater("bed", "heater_bed")],
            progress,
            job_id: file.clone(),
            file,
            elapsed_s: elapsed,
            remaining_s: remaining,
            remaining_estimated: remaining.is_some(),
            filament_used_mm: num(&ps["filament_used"]),
        })
    }
    fn files(&self) -> Result<Vec<RemoteFile>> {
        let r = self.result("/server/files/list?root=gcodes")?;
        Ok(r.as_array()
            .into_iter()
            .flatten()
            .filter_map(|f| {
                let p = f["path"].as_str()?.to_string();
                Some(RemoteFile {
                    name: p.rsplit('/').next().unwrap_or(&p).to_string(),
                    path: p,
                    size: f["size"].as_u64(),
                    modified: num(&f["modified"]).map(|m| (m * 1000.0) as i64),
                    est_time_s: None,
                    filament_mm: None,
                })
            })
            .collect())
    }
    fn upload(&self, name: &str, data: &[u8]) -> Result<String> {
        let (ct, body) = multipart(
            &[("root", "gcodes"), ("print", "false")],
            "file",
            name,
            data,
        );
        let r = self
            .http
            .request("POST", "/server/files/upload", Body::Bytes(body, ct), &[])?;
        expect_ok(&r, "upload")?;
        Ok(r.json()?["result"]["item"]["path"]
            .as_str()
            .unwrap_or(name)
            .to_string())
    }
    fn start(&self, path: &str) -> Result<()> {
        self.post(&format!("/printer/print/start?filename={}", enc(path)))
    }
    fn pause(&self) -> Result<()> {
        self.post("/printer/print/pause")
    }
    fn resume(&self) -> Result<()> {
        self.post("/printer/print/resume")
    }
    fn cancel(&self) -> Result<()> {
        self.post("/printer/print/cancel")
    }
    fn emergency_stop(&self) -> Result<()> {
        self.post("/printer/emergency_stop")
    }
    fn set_target(&self, heater: &str, target: f64) -> Result<()> {
        let h = heater_name(heater).ok_or_else(|| Error::invalid("heater", "unknown heater"))?;
        let script = format!("SET_HEATER_TEMPERATURE HEATER={h} TARGET={target}");
        self.post(&format!("/printer/gcode/script?script={}", enc(&script)))
    }
    fn limits(&self) -> Result<FirmwareLimits> {
        let r = self.result("/printer/objects/query?configfile=settings")?;
        let st = &r["status"]["configfile"]["settings"];
        Ok(FirmwareLimits {
            nozzle_max: num(&st["extruder"]["max_temp"]),
            bed_max: num(&st["heater_bed"]["max_temp"]),
            chamber_max: None,
            source: Some("Klipper configfile max_temp".into()),
        })
    }
    fn cameras(&self) -> Result<Vec<Camera>> {
        let r = self.result("/server/webcams/list")?;
        Ok(r["webcams"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|c| c["enabled"].as_bool() != Some(false))
            .enumerate()
            .map(|(i, c)| Camera {
                id: i.to_string(),
                name: c["name"].as_str().unwrap_or("Camera").to_string(),
                stream_url: c["stream_url"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .map(|u| self.http.url.resolve_media(u)),
                snapshot_url: c["snapshot_url"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .map(|u| self.http.url.resolve_media(u)),
            })
            .collect())
    }
    fn snapshot(&self, cam: &Camera) -> Result<Snapshot> {
        let url = cam
            .snapshot_url
            .as_deref()
            .ok_or_else(|| Error::new("no_snapshot", "this camera has no snapshot address"))?;
        let same = url.starts_with(&format!("{}/", self.http.url.origin));
        let r = self.http.request_url("GET", url, Body::Empty, &[], same)?;
        snapshot_reply(r, "snapshot")
    }
}
