use super::snapshot_reply;
use crate::net::{enc_path, expect_ok, Body, Http};
use crate::printer::{
    multipart, num, Camera, Caps, Driver, Heater, Kind, RemoteFile, Snapshot, State, Status,
};
use crate::{Error, Result};
use serde_json::{json, Value};

pub struct OctoPrint {
    pub http: Http,
}

fn flatten(items: &Value, out: &mut Vec<RemoteFile>) {
    for f in items.as_array().into_iter().flatten() {
        if f["type"] == "folder" {
            flatten(&f["children"], out);
            continue;
        }
        if f["type"] != "machinecode" || f["origin"].as_str().unwrap_or("local") != "local" {
            continue;
        }
        let Some(path) = f["path"].as_str() else {
            continue;
        };
        out.push(RemoteFile {
            path: path.into(),
            name: f["display"]
                .as_str()
                .or(f["name"].as_str())
                .unwrap_or(path)
                .into(),
            size: f["size"].as_u64(),
            modified: f["date"].as_i64().map(|d| d * 1000),
            est_time_s: num(&f["gcodeAnalysis"]["estimatedPrintTime"]),
            filament_mm: f["gcodeAnalysis"]["filament"]
                .as_object()
                .map(|m| m.values().filter_map(|t| num(&t["length"])).sum()),
        });
    }
}

impl Driver for OctoPrint {
    fn kind(&self) -> Kind {
        Kind::Octoprint
    }
    fn caps(&self) -> Caps {
        Caps {
            set_temperature: true,
            emergency_stop: true,
            firmware_limits: false,
            camera_stream: true,
            heaters: &["tool0", "bed"],
        }
    }
    fn version(&self) -> Result<Value> {
        let v = self.http.get_json("/api/version")?;
        Ok(json!({ "api": "octoprint", "server": v["server"], "text": v["text"] }))
    }
    fn status(&self) -> Result<Status> {
        let r = self
            .http
            .request("GET", "/api/printer?exclude=sd,system", Body::Empty, &[])?;
        if r.status == 409 {
            return Ok(Status::offline("OctoPrint is not connected to the printer"));
        }
        expect_ok(&r, "printer state")?;
        let p = r.json()?;
        let j = self.http.get_json("/api/job")?;
        let f = &p["state"]["flags"];
        let flag = |k: &str| f[k].as_bool().unwrap_or(false);
        let state = if flag("printing") {
            State::Printing
        } else if flag("paused") || flag("pausing") {
            State::Paused
        } else if flag("cancelling") {
            State::Busy
        } else if flag("error") || flag("closedOrError") {
            State::Error
        } else if flag("ready") && flag("operational") {
            State::Idle
        } else {
            State::Busy
        };
        let t = &p["temperature"];
        let mut heaters = vec![];
        for id in ["tool0", "bed", "chamber"] {
            if t[id].is_object() {
                heaters.push(Heater {
                    id: id.into(),
                    actual: num(&t[id]["actual"]),
                    target: num(&t[id]["target"]),
                });
            }
        }
        let file = j["job"]["file"]["path"].as_str().map(str::to_string);
        Ok(Status {
            state,
            message: p["state"]["text"].as_str().map(str::to_string),
            heaters,
            progress: num(&j["progress"]["completion"]).map(|c| c / 100.0),
            job_id: file.clone(),
            file,
            elapsed_s: num(&j["progress"]["printTime"]),
            remaining_s: num(&j["progress"]["printTimeLeft"]),
            remaining_estimated: true,
            filament_used_mm: None,
        })
    }
    fn files(&self) -> Result<Vec<RemoteFile>> {
        let v = self.http.get_json("/api/files?recursive=true")?;
        let mut out = Vec::new();
        flatten(&v["files"], &mut out);
        Ok(out)
    }
    fn upload(&self, name: &str, data: &[u8]) -> Result<String> {
        let (ct, body) = multipart(
            &[("select", "false"), ("print", "false")],
            "file",
            name,
            data,
        );
        let r = self
            .http
            .request("POST", "/api/files/local", Body::Bytes(body, ct), &[])?;
        expect_ok(&r, "upload")?;
        Ok(r.json()?["files"]["local"]["path"]
            .as_str()
            .unwrap_or(name)
            .to_string())
    }
    fn start(&self, path: &str) -> Result<()> {
        self.http
            .post_json(
                &format!("/api/files/local/{}", enc_path(path)),
                json!({ "command": "select", "print": true }),
            )
            .map(|_| ())
    }
    fn pause(&self) -> Result<()> {
        self.http
            .post_json("/api/job", json!({ "command": "pause", "action": "pause" }))
            .map(|_| ())
    }
    fn resume(&self) -> Result<()> {
        self.http
            .post_json(
                "/api/job",
                json!({ "command": "pause", "action": "resume" }),
            )
            .map(|_| ())
    }
    fn cancel(&self) -> Result<()> {
        self.http
            .post_json("/api/job", json!({ "command": "cancel" }))
            .map(|_| ())
    }
    fn emergency_stop(&self) -> Result<()> {
        self.http
            .post_json("/api/printer/command", json!({ "commands": ["M112"] }))
            .map(|_| ())
    }
    fn set_target(&self, heater: &str, target: f64) -> Result<()> {
        let t = target.round();
        let (path, body) = match heater {
            "tool0" => (
                "/api/printer/tool",
                json!({ "command": "target", "targets": { "tool0": t } }),
            ),
            "bed" => (
                "/api/printer/bed",
                json!({ "command": "target", "target": t }),
            ),
            _ => return Err(Error::invalid("heater", "unknown heater")),
        };
        self.http.post_json(path, body).map(|_| ())
    }
    fn cameras(&self) -> Result<Vec<Camera>> {
        let v = self.http.get_json("/api/settings")?;
        let w = &v["webcam"];
        if w["webcamEnabled"].as_bool() == Some(false) {
            return Ok(vec![]);
        }
        let url = |k: &str| {
            w[k].as_str()
                .filter(|s| !s.is_empty())
                .map(|u| self.http.url.resolve_media(u))
        };
        let (stream, snap) = (url("streamUrl"), url("snapshotUrl"));
        if stream.is_none() && snap.is_none() {
            return Ok(vec![]);
        }
        Ok(vec![Camera {
            id: "0".into(),
            name: "Webcam".into(),
            stream_url: stream,
            snapshot_url: snap,
        }])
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
