use md5::{Digest, Md5};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use tiny_http::{Header, Method, Request, Response, Server};

pub const SNAPSHOT_PNG: &[u8] = include_bytes!("snapshot.png");
pub const REALM: &str = "Printer API";
pub const NONCE: &str = "6b1f3c2e9a7d4e10";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Moonraker,
    OctoPrint,
    PrusaLink,
}

#[derive(Debug, Clone)]
pub enum Auth {
    None,
    ApiKey(String),
    Digest { user: String, password: String },
}

#[derive(Debug, Clone)]
pub struct FakeFile {
    pub name: String,
    pub data: Vec<u8>,
    pub modified: f64,
}

#[derive(Debug, Clone)]
pub struct State {
    pub state: String,
    pub connected: bool,
    pub file: Option<String>,
    pub progress: f64,
    pub step: f64,
    pub print_time: f64,
    pub job_id: u64,
    pub nozzle: (f64, f64),
    pub bed: (f64, f64),
    pub nozzle_max: f64,
    pub bed_max: f64,
    pub files: Vec<FakeFile>,
    pub log: Vec<String>,
    pub scripts: Vec<String>,
    pub commands: Vec<String>,
    pub emergency: bool,
    pub message: String,
}

impl State {
    fn new(step: f64) -> State {
        State {
            state: "idle".into(),
            connected: true,
            file: None,
            progress: 0.0,
            step,
            print_time: 0.0,
            job_id: 0,
            nozzle: (24.0, 0.0),
            bed: (23.5, 0.0),
            nozzle_max: 285.0,
            bed_max: 120.0,
            files: vec![FakeFile {
                name: "calibration-cube.gcode".into(),
                data: b"; SYNTHETIC FIXTURE\nG28\nM104 S200\nG1 X10 Y10\n".to_vec(),
                modified: 1_765_000_000.0,
            }],
            log: Vec::new(),
            scripts: Vec::new(),
            commands: Vec::new(),
            emergency: false,
            message: String::new(),
        }
    }
    fn tick(&mut self) {
        let approach = |p: &mut (f64, f64)| {
            let goal = if p.1 > 0.0 { p.1 } else { 23.0 };
            p.0 += (goal - p.0) * 0.5;
            p.0 = (p.0 * 10.0).round() / 10.0;
        };
        approach(&mut self.nozzle);
        approach(&mut self.bed);
        if self.state == "printing" {
            self.progress = (self.progress + self.step).min(1.0);
            self.print_time += 60.0;
            if self.progress >= 1.0 {
                self.state = "finished".into();
                self.nozzle.1 = 0.0;
                self.bed.1 = 0.0;
            }
        }
    }
    pub fn start(&mut self, name: &str) -> bool {
        if !matches!(self.state.as_str(), "idle" | "finished" | "cancelled") {
            return false;
        }
        if !self.files.iter().any(|f| f.name == name) {
            return false;
        }
        self.state = "printing".into();
        self.nozzle.1 = 215.0;
        self.bed.1 = 60.0;
        self.file = Some(name.into());
        self.progress = 0.0;
        self.print_time = 0.0;
        self.job_id += 1;
        true
    }
}

pub struct Fake {
    pub kind: Kind,
    pub url: String,
    pub port: u16,
    state: Arc<Mutex<State>>,
    server: Arc<Server>,
    thread: Option<JoinHandle<()>>,
}

impl Fake {
    pub fn start(kind: Kind, port: u16, auth: Auth, step: f64) -> std::io::Result<Fake> {
        let server = Server::http(("127.0.0.1", port)).map_err(std::io::Error::other)?;
        let port = server
            .server_addr()
            .to_ip()
            .map(|a| a.port())
            .unwrap_or(port);
        let server = Arc::new(server);
        let state = Arc::new(Mutex::new(State::new(step)));
        let (s2, st2) = (server.clone(), state.clone());
        let thread = std::thread::spawn(move || {
            for req in s2.incoming_requests() {
                handle(kind, &auth, port, &st2, req);
            }
        });
        Ok(Fake {
            kind,
            url: format!("http://127.0.0.1:{port}"),
            port,
            state,
            server,
            thread: Some(thread),
        })
    }
    pub fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl Drop for Fake {
    fn drop(&mut self) {
        self.server.unblock();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

type Reply = (u16, &'static str, Vec<u8>);

fn json_reply(code: u16, v: Value) -> Reply {
    (code, "application/json", v.to_string().into_bytes())
}

fn empty(code: u16) -> Reply {
    (code, "text/plain", Vec::new())
}

fn md5hex(s: &str) -> String {
    let mut h = Md5::new();
    h.update(s.as_bytes());
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

fn digest_params(h: &str) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let rest = h.trim_start_matches("Digest").trim();
    let mut cur = String::new();
    let mut quoted = false;
    let mut parts = Vec::new();
    for c in rest.chars() {
        match c {
            '"' => quoted = !quoted,
            ',' if !quoted => parts.push(std::mem::take(&mut cur)),
            _ => cur.push(c),
        }
    }
    parts.push(cur);
    for p in parts {
        if let Some((k, v)) = p.split_once('=') {
            out.insert(k.trim().to_string(), v.trim().to_string());
        }
    }
    out
}

fn authorized(auth: &Auth, req: &Request) -> bool {
    let header = |n: &str| {
        req.headers()
            .iter()
            .find(|h| h.field.as_str().as_str().eq_ignore_ascii_case(n))
            .map(|h| h.value.as_str().to_string())
    };
    match auth {
        Auth::None => true,
        Auth::ApiKey(k) => header("X-Api-Key").as_deref() == Some(k.as_str()),
        Auth::Digest { user, password } => {
            if header("X-Api-Key").is_some() {
                return false;
            }
            let Some(h) = header("Authorization") else {
                return false;
            };
            let p = digest_params(&h);
            let get = |k: &str| p.get(k).cloned().unwrap_or_default();
            if get("username") != *user || get("nonce") != NONCE || get("realm") != REALM {
                return false;
            }
            let ha1 = md5hex(&format!("{user}:{REALM}:{password}"));
            let ha2 = md5hex(&format!("{}:{}", req.method().as_str(), get("uri")));
            let expect = if get("qop").is_empty() {
                md5hex(&format!("{ha1}:{NONCE}:{ha2}"))
            } else {
                md5hex(&format!(
                    "{ha1}:{NONCE}:{}:{}:{}:{ha2}",
                    get("nc"),
                    get("cnonce"),
                    get("qop")
                ))
            };
            get("uri") == req.url() && get("response") == expect
        }
    }
}

fn query(url: &str) -> (String, BTreeMap<String, String>) {
    let (path, q) = url.split_once('?').unwrap_or((url, ""));
    let mut m = BTreeMap::new();
    for part in q.split('&').filter(|s| !s.is_empty()) {
        let (k, v) = part.split_once('=').unwrap_or((part, ""));
        m.insert(decode(k), decode(v));
    }
    (decode(path), m)
}

fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(if b[i] == b'+' { b' ' } else { b[i] });
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn multipart(content_type: &str, body: &[u8]) -> BTreeMap<String, (Option<String>, Vec<u8>)> {
    let mut out = BTreeMap::new();
    let Some(b) = content_type.split("boundary=").nth(1) else {
        return out;
    };
    let delim = format!("--{}", b.trim_matches('"'));
    let d = delim.as_bytes();
    let mut starts = Vec::new();
    let mut i = 0;
    while i + d.len() <= body.len() {
        if &body[i..i + d.len()] == d {
            starts.push(i);
            i += d.len();
        } else {
            i += 1;
        }
    }
    for w in starts.windows(2) {
        let part = &body[w[0] + d.len()..w[1]];
        let part = part.strip_prefix(b"\r\n").unwrap_or(part);
        let Some(sep) = part.windows(4).position(|x| x == b"\r\n\r\n") else {
            continue;
        };
        let head = String::from_utf8_lossy(&part[..sep]).to_string();
        let mut data = part[sep + 4..].to_vec();
        if data.ends_with(b"\r\n") {
            data.truncate(data.len() - 2);
        }
        let field = |k: &str| {
            head.split(';')
                .map(str::trim)
                .find_map(|p| p.strip_prefix(&format!("{k}=")))
                .map(|v| {
                    v.split("\r\n")
                        .next()
                        .unwrap_or(v)
                        .trim_matches('"')
                        .to_string()
                })
        };
        if let Some(name) = field("name") {
            out.insert(name, (field("filename"), data));
        }
    }
    out
}

fn handle(kind: Kind, auth: &Auth, port: u16, st: &Arc<Mutex<State>>, mut req: Request) {
    let mut body = Vec::new();
    let _ = req.as_reader().read_to_end(&mut body);
    let method = req.method().clone();
    let url = req.url().to_string();
    let ctype = req
        .headers()
        .iter()
        .find(|h| h.field.equiv("Content-Type"))
        .map(|h| h.value.as_str().to_string())
        .unwrap_or_default();
    let hdr = |n: &str| {
        req.headers()
            .iter()
            .find(|h| h.field.as_str().as_str().eq_ignore_ascii_case(n))
            .map(|h| h.value.as_str().to_string())
    };
    let (path, q) = query(&url);
    let reply: Reply = if path == "/__fake/state" {
        control(st, &method, &body)
    } else if path.starts_with("/webcam/") && kind != Kind::PrusaLink {
        (200, "image/png", SNAPSHOT_PNG.to_vec())
    } else if !authorized(auth, &req) {
        let mut s = st.lock().unwrap_or_else(|e| e.into_inner());
        s.log.push(format!("{} {} 401", method.as_str(), path));
        drop(s);
        let mut r = Response::from_data(b"Unauthorized".to_vec()).with_status_code(401);
        if matches!(auth, Auth::Digest { .. }) {
            r.add_header(
                Header::from_bytes(
                    "WWW-Authenticate",
                    format!("Digest realm=\"{REALM}\", nonce=\"{NONCE}\", qop=\"auth\""),
                )
                .unwrap(),
            );
        }
        let _ = req.respond(r);
        return;
    } else {
        let mut s = st.lock().unwrap_or_else(|e| e.into_inner());
        s.log.push(format!("{} {}", method.as_str(), path));
        let extra = |k: &str| hdr(k);
        match kind {
            Kind::Moonraker => moonraker(&mut s, &method, &path, &q, &ctype, &body),
            Kind::OctoPrint => octoprint(&mut s, &method, &path, &ctype, &body, port),
            Kind::PrusaLink => prusalink(&mut s, &method, &path, &body, &extra),
        }
    };
    let (code, ct, data) = reply;
    let r = Response::from_data(data)
        .with_status_code(code)
        .with_header(Header::from_bytes("Content-Type", ct).unwrap());
    let _ = req.respond(r);
}

fn control(st: &Arc<Mutex<State>>, method: &Method, body: &[u8]) -> Reply {
    let mut s = st.lock().unwrap_or_else(|e| e.into_inner());
    if *method == Method::Post {
        let v: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
        if let Some(x) = v["state"].as_str() {
            s.state = x.into();
        }
        if let Some(x) = v["step"].as_f64() {
            s.step = x;
        }
        if let Some(x) = v["progress"].as_f64() {
            s.progress = x;
        }
        if let Some(x) = v["connected"].as_bool() {
            s.connected = x;
        }
        if let Some(x) = v["emergency"].as_bool() {
            s.emergency = x;
        }
    }
    json_reply(
        200,
        json!({
            "state": s.state, "file": s.file, "progress": s.progress, "nozzle": [s.nozzle.0, s.nozzle.1],
            "bed": [s.bed.0, s.bed.1], "files": s.files.iter().map(|f| f.name.clone()).collect::<Vec<_>>(),
            "log": s.log, "scripts": s.scripts, "commands": s.commands, "emergency": s.emergency,
        }),
    )
}

fn heater_target(s: &mut State, heater: &str, v: f64) -> bool {
    match heater {
        "extruder" | "tool0" | "nozzle" if v <= s.nozzle_max => s.nozzle.1 = v,
        "heater_bed" | "bed" if v <= s.bed_max => s.bed.1 = v,
        _ => return false,
    }
    true
}

fn save_upload(s: &mut State, ctype: &str, body: &[u8]) -> Option<String> {
    let parts = multipart(ctype, body);
    let (name, data) = parts.get("file").map(|(n, d)| (n.clone(), d.clone()))?;
    let name = name?;
    s.files.retain(|f| f.name != name);
    s.files.push(FakeFile {
        name: name.clone(),
        data,
        modified: 1_765_100_000.0,
    });
    Some(name)
}

fn moonraker(
    s: &mut State,
    m: &Method,
    path: &str,
    q: &BTreeMap<String, String>,
    ctype: &str,
    body: &[u8],
) -> Reply {
    let ok = |v: Value| json_reply(200, json!({ "result": v }));
    let err = |code: u16, msg: &str| {
        json_reply(
            code,
            json!({ "error": { "code": code, "message": msg, "traceback": "" } }),
        )
    };
    match (m, path) {
        (Method::Get, "/server/info") => ok(json!({
            "klippy_connected": true, "klippy_state": if s.emergency { "shutdown" } else { "ready" },
            "moonraker_version": "v0.9.3-fake", "api_version": [1, 5, 0], "components": ["file_manager", "webcam", "history"],
        })),
        (Method::Get, "/printer/info") => ok(json!({
            "state": if s.emergency { "shutdown" } else { "ready" }, "state_message": s.message,
            "hostname": "fake-voron", "software_version": "v0.12.0-fake",
        })),
        (Method::Get, "/printer/objects/query") => {
            if q.contains_key("print_stats") {
                s.tick();
            }
            let mut st = serde_json::Map::new();
            for k in q.keys() {
                let v = match k.as_str() {
                    "webhooks" => json!({
                        "state": if s.emergency { "shutdown" } else { "ready" },
                        "state_message": if s.emergency { "Shutdown due to M112 command" } else { "Printer is ready" },
                    }),
                    "print_stats" => json!({
                        "state": match s.state.as_str() { "idle" => "standby", "finished" => "complete", "cancelled" => "cancelled", x => x },
                        "filename": s.file.clone().unwrap_or_default(), "print_duration": s.print_time,
                        "total_duration": s.print_time + 30.0, "filament_used": s.progress * 2400.0, "message": "",
                    }),
                    "virtual_sdcard" => json!({ "progress": s.progress, "is_active": s.state == "printing", "file_path": s.file }),
                    "display_status" => json!({ "progress": s.progress, "message": null }),
                    "extruder" => json!({ "temperature": s.nozzle.0, "target": s.nozzle.1, "power": 0.0 }),
                    "heater_bed" => json!({ "temperature": s.bed.0, "target": s.bed.1, "power": 0.0 }),
                    "configfile" => json!({ "settings": {
                        "extruder": { "max_temp": s.nozzle_max, "min_temp": 0.0 },
                        "heater_bed": { "max_temp": s.bed_max, "min_temp": 0.0 },
                    }}),
                    _ => continue,
                };
                st.insert(k.clone(), v);
            }
            ok(json!({ "eventtime": 1234.5, "status": st }))
        }
        (Method::Get, "/server/files/list") => ok(Value::Array(
            s.files
                .iter()
                .map(|f| json!({ "path": f.name, "modified": f.modified, "size": f.data.len(), "permissions": "rw" }))
                .collect(),
        )),
        (Method::Post, "/server/files/upload") => match save_upload(s, ctype, body) {
            Some(n) => json_reply(
                201,
                json!({ "result": { "item": { "path": n, "root": "gcodes" }, "print_started": false, "action": "create_file" } }),
            ),
            None => err(400, "No file"),
        },
        (Method::Post, "/printer/print/start") => {
            let f = q.get("filename").cloned().unwrap_or_default();
            if s.start(&f) {
                ok(json!("ok"))
            } else {
                err(400, "Cannot start")
            }
        }
        (Method::Post, "/printer/print/pause") if s.state == "printing" => {
            s.state = "paused".into();
            ok(json!("ok"))
        }
        (Method::Post, "/printer/print/resume") if s.state == "paused" => {
            s.state = "printing".into();
            ok(json!("ok"))
        }
        (Method::Post, "/printer/print/cancel") if matches!(s.state.as_str(), "printing" | "paused") => {
            s.state = "cancelled".into();
            ok(json!("ok"))
        }
        (Method::Post, "/printer/emergency_stop") => {
            s.emergency = true;
            s.state = "error".into();
            s.nozzle.1 = 0.0;
            s.bed.1 = 0.0;
            ok(json!("ok"))
        }
        (Method::Post, "/printer/gcode/script") => {
            let script = q.get("script").cloned().unwrap_or_default();
            s.scripts.push(script.clone());
            let mut heater = String::new();
            let mut target = None;
            for w in script.split_whitespace().skip(1) {
                if let Some(v) = w.strip_prefix("HEATER=") {
                    heater = v.into();
                }
                if let Some(v) = w.strip_prefix("TARGET=") {
                    target = v.parse::<f64>().ok();
                }
            }
            match (script.split_whitespace().next(), target) {
                (Some("SET_HEATER_TEMPERATURE"), Some(t)) if heater_target(s, &heater, t) => {
                    ok(json!("ok"))
                }
                _ => err(400, "Rejected by fake"),
            }
        }
        (Method::Get, "/server/webcams/list") => ok(json!({ "webcams": [{
            "name": "Chamber", "enabled": true, "service": "mjpegstreamer",
            "stream_url": "/webcam/?action=stream", "snapshot_url": "/webcam/?action=snapshot",
        }]})),
        _ => err(404, "Not Found"),
    }
}

fn octoprint(s: &mut State, m: &Method, path: &str, ctype: &str, body: &[u8], port: u16) -> Reply {
    let v: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    let operational = s.connected && !s.emergency;
    match (m, path) {
        (Method::Get, "/api/version") => json_reply(
            200,
            json!({ "api": "0.1", "server": "1.10.2", "text": "OctoPrint 1.10.2 (fake)" }),
        ),
        (Method::Get, "/api/printer") => {
            if !operational {
                return (409, "text/plain", b"Printer is not operational".to_vec());
            }
            s.tick();
            let printing = s.state == "printing";
            let paused = s.state == "paused";
            json_reply(
                200,
                json!({
                    "temperature": {
                        "tool0": { "actual": s.nozzle.0, "target": s.nozzle.1, "offset": 0 },
                        "bed": { "actual": s.bed.0, "target": s.bed.1, "offset": 0 },
                    },
                    "state": {
                        "text": if printing { "Printing" } else if paused { "Paused" } else { "Operational" },
                        "flags": {
                            "operational": true, "paused": paused, "printing": printing, "pausing": false,
                            "cancelling": false, "sdReady": false, "error": false, "ready": !printing && !paused,
                            "closedOrError": false,
                        }
                    }
                }),
            )
        }
        (Method::Get, "/api/job") => {
            let done = s.file.is_some();
            json_reply(
                200,
                json!({
                    "job": {
                        "file": { "name": s.file, "path": s.file, "origin": "local", "size": null, "date": null },
                        "estimatedPrintTime": if done { json!(3600.0) } else { Value::Null },
                        "filament": null,
                    },
                    "progress": {
                        "completion": if done { json!(s.progress * 100.0) } else { Value::Null },
                        "printTime": if done { json!(s.print_time) } else { Value::Null },
                        "printTimeLeft": if done { json!((1.0 - s.progress) * 3600.0) } else { Value::Null },
                        "filepos": null,
                    },
                    "state": if !operational { "Offline" } else if s.state == "printing" { "Printing" } else if s.state == "paused" { "Paused" } else { "Operational" },
                }),
            )
        }
        (Method::Get, "/api/files") => json_reply(
            200,
            json!({ "files": s.files.iter().map(|f| json!({
                "name": f.name, "path": f.name, "display": f.name, "type": "machinecode", "typePath": ["machinecode", "gcode"],
                "origin": "local", "size": f.data.len(), "date": f.modified as i64,
                "gcodeAnalysis": { "estimatedPrintTime": 3600.0, "filament": { "tool0": { "length": 2400.0, "volume": 5.8 } } },
                "refs": { "resource": format!("http://127.0.0.1:{port}/api/files/local/{}", f.name) },
            })).collect::<Vec<_>>(), "free": 1_000_000_000u64, "total": 2_000_000_000u64 }),
        ),
        (Method::Post, "/api/files/local") => match save_upload(s, ctype, body) {
            Some(n) => json_reply(
                201,
                json!({ "files": { "local": { "name": n, "path": n, "origin": "local" } }, "done": true }),
            ),
            None => empty(400),
        },
        (Method::Post, p) if p.starts_with("/api/files/local/") => {
            let name = &p["/api/files/local/".len()..];
            if v["command"] == "select" && v["print"] == true {
                if !operational {
                    return empty(409);
                }
                if s.start(name) {
                    empty(204)
                } else {
                    empty(409)
                }
            } else {
                empty(400)
            }
        }
        (Method::Post, "/api/job") => match (v["command"].as_str(), v["action"].as_str()) {
            (Some("pause"), Some("pause")) if s.state == "printing" => {
                s.state = "paused".into();
                empty(204)
            }
            (Some("pause"), Some("resume")) if s.state == "paused" => {
                s.state = "printing".into();
                empty(204)
            }
            (Some("cancel"), _) if matches!(s.state.as_str(), "printing" | "paused") => {
                s.state = "cancelled".into();
                empty(204)
            }
            _ => empty(409),
        },
        (Method::Post, "/api/printer/tool") => {
            let t = v["targets"]["tool0"].as_f64();
            match (v["command"].as_str(), t) {
                (Some("target"), Some(t)) if operational && heater_target(s, "tool0", t) => {
                    empty(204)
                }
                _ => empty(400),
            }
        }
        (Method::Post, "/api/printer/bed") => {
            let t = v["target"].as_f64();
            match (v["command"].as_str(), t) {
                (Some("target"), Some(t)) if operational && heater_target(s, "bed", t) => {
                    empty(204)
                }
                _ => empty(400),
            }
        }
        (Method::Post, "/api/printer/command") => {
            for c in v["commands"].as_array().into_iter().flatten() {
                let c = c.as_str().unwrap_or_default().to_string();
                if c == "M112" {
                    s.emergency = true;
                    s.state = "error".into();
                }
                s.commands.push(c);
            }
            empty(204)
        }
        (Method::Get, "/api/settings") => json_reply(
            200,
            json!({ "webcam": {
                "webcamEnabled": true, "streamUrl": "/webcam/?action=stream",
                "snapshotUrl": format!("http://127.0.0.1:{port}/webcam/?action=snapshot"),
            }}),
        ),
        _ => empty(404),
    }
}

fn prusalink(
    s: &mut State,
    m: &Method,
    path: &str,
    body: &[u8],
    hdr: &dyn Fn(&str) -> Option<String>,
) -> Reply {
    let state = match s.state.as_str() {
        "idle" => "IDLE",
        "printing" => "PRINTING",
        "paused" => "PAUSED",
        "finished" => "FINISHED",
        "cancelled" => "STOPPED",
        _ => "ERROR",
    };
    let job_path = format!("/api/v1/job/{}", s.job_id);
    let active = matches!(s.state.as_str(), "printing" | "paused");
    match (m, path) {
        (Method::Get, "/api/version") => json_reply(
            200,
            json!({ "api": "2.0.0", "server": "2.1.2", "nozzle_diameter": 0.4, "text": "PrusaLink", "hostname": "fake-mk4", "capabilities": { "upload-by-put": true } }),
        ),
        (Method::Get, "/api/v1/info") => json_reply(
            200,
            json!({ "nozzle_diameter": 0.4, "mmu": false, "serial": "SYNTHETIC-0001", "hostname": "fake-mk4", "min_extrusion_temp": 170 }),
        ),
        (Method::Get, "/api/v1/status") => {
            s.tick();
            let mut v = json!({
                "storage": { "path": "/usb/", "name": "usb", "read_only": false },
                "printer": {
                    "state": match s.state.as_str() { "idle" => "IDLE", "printing" => "PRINTING", "paused" => "PAUSED", "finished" => "FINISHED", "cancelled" => "STOPPED", _ => "ERROR" },
                    "temp_nozzle": s.nozzle.0, "target_nozzle": s.nozzle.1, "temp_bed": s.bed.0, "target_bed": s.bed.1,
                    "axis_z": 0.2, "flow": 100, "speed": 100, "fan_hotend": 0, "fan_print": 0,
                }
            });
            if s.file.is_some() {
                v["job"] = json!({ "id": s.job_id, "progress": (s.progress * 100.0).round(), "time_remaining": ((1.0 - s.progress) * 3600.0).round(), "time_printing": s.print_time });
            }
            json_reply(200, v)
        }
        (Method::Get, "/api/v1/job") => match &s.file {
            None => empty(204),
            Some(f) => json_reply(
                200,
                json!({
                    "id": s.job_id, "state": state, "progress": (s.progress * 100.0).round(),
                    "time_remaining": ((1.0 - s.progress) * 3600.0).round(), "time_printing": s.print_time,
                    "file": { "name": f, "display_name": f, "path": "/usb", "size": 100, "m_timestamp": 1765000000 },
                }),
            ),
        },
        (Method::Put, p) if p == format!("{job_path}/pause") && s.state == "printing" => {
            s.state = "paused".into();
            empty(204)
        }
        (Method::Put, p) if p == format!("{job_path}/resume") && s.state == "paused" => {
            s.state = "printing".into();
            empty(204)
        }
        (Method::Delete, p) if p == job_path && active => {
            s.state = "cancelled".into();
            empty(204)
        }
        (Method::Get, "/api/v1/storage") => json_reply(
            200,
            json!({ "storage_list": [{ "type": "USB", "path": "/usb", "name": "usb", "read_only": false, "available": true }] }),
        ),
        (Method::Get, "/api/v1/files/usb") => json_reply(
            200,
            json!({ "type": "FOLDER", "name": "usb", "ro": false, "m_timestamp": 1765000000, "children": s.files.iter().map(|f| json!({
                "name": f.name, "display_name": f.name, "type": "PRINT_FILE", "size": f.data.len(), "m_timestamp": f.modified as i64, "ro": false,
            })).collect::<Vec<_>>() }),
        ),
        (Method::Put, p) if p.starts_with("/api/v1/files/usb/") => {
            let name = p["/api/v1/files/usb/".len()..].to_string();
            if hdr("Print-After-Upload").as_deref() != Some("?0") {
                return empty(400);
            }
            if s.files.iter().any(|f| f.name == name) && hdr("Overwrite").as_deref() != Some("?1") {
                return empty(409);
            }
            s.files.retain(|f| f.name != name);
            s.files.push(FakeFile {
                name,
                data: body.to_vec(),
                modified: 1_765_100_000.0,
            });
            empty(201)
        }
        (Method::Post, p) if p.starts_with("/api/v1/files/usb/") => {
            let name = &p["/api/v1/files/usb/".len()..];
            if s.start(name) {
                empty(204)
            } else {
                empty(409)
            }
        }
        (Method::Get, "/api/v1/cameras") => json_reply(
            200,
            json!({ "camera_list": [{ "camera_id": "fake-cam", "config": { "name": "Buddy3D (synthetic)" }, "connected": true, "registered": false }] }),
        ),
        (Method::Get, "/api/v1/cameras/snap") => (200, "image/png", SNAPSHOT_PNG.to_vec()),
        _ => empty(404),
    }
}
