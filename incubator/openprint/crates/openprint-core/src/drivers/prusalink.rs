use super::snapshot_reply;
use crate::net::{enc, enc_path, expect_ok, Body, Http};
use crate::printer::{
    num, Camera, Caps, Driver, Heater, Kind, RemoteFile, Snapshot, State, Status,
};
use crate::{Error, Result};
use serde_json::{json, Value};

pub struct PrusaLink {
    pub http: Http,
}

impl PrusaLink {
    fn storage(&self) -> Result<String> {
        let v = self.http.get_json("/api/v1/storage")?;
        v["storage_list"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|s| {
                s["available"].as_bool() != Some(false) && s["read_only"].as_bool() != Some(true)
            })
            .and_then(|s| s["path"].as_str())
            .map(|p| p.trim_matches('/').to_string())
            .ok_or_else(|| Error::new("no_storage", "the printer reports no writable storage"))
    }
    fn job_id(&self) -> Result<String> {
        let r = self.http.request("GET", "/api/v1/job", Body::Empty, &[])?;
        if r.status == 204 {
            return Err(Error::new("no_job", "the printer has no current job"));
        }
        expect_ok(&r, "job")?;
        let v = r.json()?;
        v["id"]
            .as_u64()
            .map(|i| i.to_string())
            .or_else(|| v["id"].as_str().map(str::to_string))
            .ok_or_else(|| Error::new("no_job", "the printer has no current job"))
    }
    fn job_action(&self, method: &str, suffix: &str) -> Result<()> {
        let id = self.job_id()?;
        let path = format!("/api/v1/job/{}{suffix}", enc(&id));
        let r = self.http.request(method, &path, Body::Empty, &[])?;
        expect_ok(&r, &path)
    }
    fn walk(
        &self,
        storage: &str,
        dir: &str,
        depth: usize,
        out: &mut Vec<RemoteFile>,
    ) -> Result<()> {
        let path = if dir.is_empty() {
            format!("/api/v1/files/{}", enc_path(storage))
        } else {
            format!("/api/v1/files/{}/{}", enc_path(storage), enc_path(dir))
        };
        let v = self.http.get_json(&path)?;
        for c in v["children"].as_array().into_iter().flatten() {
            let Some(name) = c["name"].as_str() else {
                continue;
            };
            let rel = if dir.is_empty() {
                name.to_string()
            } else {
                format!("{dir}/{name}")
            };
            match c["type"].as_str() {
                Some("FOLDER") if depth < 3 => self.walk(storage, &rel, depth + 1, out)?,
                Some("PRINT_FILE") => out.push(RemoteFile {
                    path: rel,
                    name: c["display_name"].as_str().unwrap_or(name).to_string(),
                    size: c["size"].as_u64(),
                    modified: c["m_timestamp"].as_i64().map(|t| t * 1000),
                    est_time_s: None,
                    filament_mm: None,
                }),
                _ => {}
            }
        }
        Ok(())
    }
}

impl Driver for PrusaLink {
    fn kind(&self) -> Kind {
        Kind::Prusalink
    }
    fn caps(&self) -> Caps {
        Caps {
            set_temperature: false,
            emergency_stop: false,
            firmware_limits: false,
            camera_stream: false,
            heaters: &["tool0", "bed"],
        }
    }
    fn version(&self) -> Result<Value> {
        let v = self.http.get_json("/api/version")?;
        Ok(
            json!({ "api": "prusalink", "server": v["server"], "text": v["text"], "hostname": v["hostname"] }),
        )
    }
    fn status(&self) -> Result<Status> {
        let v = self.http.get_json("/api/v1/status")?;
        let p = &v["printer"];
        let raw = p["state"].as_str().unwrap_or("");
        let state = match raw {
            "IDLE" | "READY" => State::Idle,
            "PRINTING" => State::Printing,
            "PAUSED" | "ATTENTION" => State::Paused,
            "FINISHED" => State::Finished,
            "STOPPED" => State::Cancelled,
            "ERROR" => State::Error,
            "BUSY" => State::Busy,
            _ => State::Unknown,
        };
        let j = &v["job"];
        let mut file = None;
        if j.is_object() {
            let r = self.http.request("GET", "/api/v1/job", Body::Empty, &[])?;
            if r.ok() && r.status != 204 {
                let jv = r.json()?;
                file = jv["file"]["display_name"]
                    .as_str()
                    .or(jv["file"]["name"].as_str())
                    .map(str::to_string);
            }
        }
        Ok(Status {
            state,
            message: (raw == "ATTENTION").then(|| "ATTENTION".to_string()),
            heaters: vec![
                Heater {
                    id: "tool0".into(),
                    actual: num(&p["temp_nozzle"]),
                    target: num(&p["target_nozzle"]),
                },
                Heater {
                    id: "bed".into(),
                    actual: num(&p["temp_bed"]),
                    target: num(&p["target_bed"]),
                },
            ],
            progress: num(&j["progress"]).map(|x| x / 100.0),
            file,
            elapsed_s: num(&j["time_printing"]),
            remaining_s: num(&j["time_remaining"]),
            remaining_estimated: true,
            filament_used_mm: None,
            job_id: j["id"].as_u64().map(|i| i.to_string()),
        })
    }
    fn files(&self) -> Result<Vec<RemoteFile>> {
        let storage = self.storage()?;
        let mut out = Vec::new();
        self.walk(&storage, "", 0, &mut out)?;
        Ok(out)
    }
    fn upload(&self, name: &str, data: &[u8]) -> Result<String> {
        let storage = self.storage()?;
        let path = format!("/api/v1/files/{}/{}", enc_path(&storage), enc_path(name));
        let r = self.http.request(
            "PUT",
            &path,
            Body::Bytes(data.to_vec(), "text/x.gcode".into()),
            &[("Print-After-Upload", "?0"), ("Overwrite", "?1")],
        )?;
        expect_ok(&r, "upload")?;
        Ok(name.to_string())
    }
    fn start(&self, path: &str) -> Result<()> {
        let storage = self.storage()?;
        let p = format!("/api/v1/files/{}/{}", enc_path(&storage), enc_path(path));
        let r = self.http.request("POST", &p, Body::Empty, &[])?;
        expect_ok(&r, "start")
    }
    fn pause(&self) -> Result<()> {
        self.job_action("PUT", "/pause")
    }
    fn resume(&self) -> Result<()> {
        self.job_action("PUT", "/resume")
    }
    fn cancel(&self) -> Result<()> {
        self.job_action("DELETE", "")
    }
    fn cameras(&self) -> Result<Vec<Camera>> {
        let r = self
            .http
            .request("GET", "/api/v1/cameras", Body::Empty, &[])?;
        if r.status == 404 || r.status == 204 {
            return Ok(vec![]);
        }
        expect_ok(&r, "cameras")?;
        let v = r.json()?;
        Ok(v["camera_list"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|c| c["connected"].as_bool() != Some(false))
            .take(1)
            .map(|c| Camera {
                id: c["camera_id"].as_str().unwrap_or("0").to_string(),
                name: c["config"]["name"].as_str().unwrap_or("Camera").to_string(),
                stream_url: None,
                snapshot_url: Some(self.http.url.join("/api/v1/cameras/snap")),
            })
            .collect())
    }
    fn snapshot(&self, _cam: &Camera) -> Result<Snapshot> {
        let r = self
            .http
            .request("GET", "/api/v1/cameras/snap", Body::Empty, &[])?;
        snapshot_reply(r, "snapshot")
    }
}
