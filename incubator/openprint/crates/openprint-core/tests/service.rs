mod common;

use common::{MemKeychain, SLICED, T};
use openprint_fake::{Auth, Fake, Kind};
use serde_json::{json, Value};

fn printer(v: &Value, id: i64) -> Value {
    v["printers"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == id)
        .unwrap()
        .clone()
}

fn spool(t: &T, total: f64) -> i64 {
    t.ok(
        "save_spool",
        json!({ "spool": { "name": "Galaxy black", "material": "PLA", "colour": "#202020", "vendor": "Synthetic", "diameter": 1.75, "density": 1.24, "total_g": total, "remaining_g": total } }),
    )["id"]
        .as_i64()
        .unwrap()
}

#[test]
fn moonraker_status_and_temperature_limits() {
    let f = Fake::start(Kind::Moonraker, 0, Auth::None, 0.25).unwrap();
    let t = T::new();
    let id = t.add("Voron", "moonraker", &f.url, "none", None, None);
    let v = t.ok("poll", json!({}));
    let p = printer(&v, id);
    assert_eq!(p["phase"], "idle");
    assert_eq!(p["encrypted"], false);
    assert_eq!(p["status"]["heaters"][0]["id"], "tool0");
    assert!(p["status"]["heaters"][0]["actual"].as_f64().unwrap() > 0.0);

    let e = t.err(
        "set_temperature",
        json!({ "id": id, "heater": "tool0", "target": 270 }),
    );
    assert_eq!(
        (e.code, e.params["limit"].as_f64()),
        ("above_limit", Some(260.0))
    );
    let e = t.err(
        "set_temperature",
        json!({ "id": id, "heater": "tool0", "target": 245 }),
    );
    assert_eq!(
        (e.code, e.params["threshold"].as_f64()),
        ("confirm_required", Some(240.0))
    );
    t.ok(
        "set_temperature",
        json!({ "id": id, "heater": "tool0", "target": 245, "confirm": true }),
    );
    t.ok(
        "set_temperature",
        json!({ "id": id, "heater": "bed", "target": 60 }),
    );
    assert_eq!(
        f.state().scripts,
        vec![
            "SET_HEATER_TEMPERATURE HEATER=extruder TARGET=245",
            "SET_HEATER_TEMPERATURE HEATER=heater_bed TARGET=60"
        ]
    );
    assert_eq!(f.state().nozzle.1, 245.0);
    let e = t.err(
        "set_temperature",
        json!({ "id": id, "heater": "tool0", "target": -5 }),
    );
    assert_eq!(e.code, "invalid");

    let prof = t.ok("profiles", json!({}))[0].clone();
    let mut p2 = prof.clone();
    p2["nozzle_max"] = json!(320);
    p2["nozzle_confirm"] = json!(300);
    t.ok("save_profile", json!({ "profile": p2 }));
    let d = t.ok("printer_detail", json!({ "id": id }));
    assert_eq!(d["limits"]["nozzle"]["max"], 285.0);
    assert_eq!(d["limits"]["nozzle"]["firmware_max"], 285.0);
    assert_eq!(d["limits"]["nozzle"]["profile_max"], 320.0);
    assert_eq!(d["limits"]["nozzle"]["confirm_above"], 285.0);
    let e = t.err(
        "set_temperature",
        json!({ "id": id, "heater": "tool0", "target": 290, "confirm": true }),
    );
    assert_eq!(
        (e.code, e.params["limit"].as_f64()),
        ("above_limit", Some(285.0))
    );
    assert!(!d["temps"].as_array().unwrap().is_empty());
    assert_eq!(
        f.state().scripts.len(),
        2,
        "nothing sent for refused set-points"
    );
}

#[test]
fn moonraker_queue_print_history_filament_and_maintenance() {
    let f = Fake::start(Kind::Moonraker, 0, Auth::None, 0.5).unwrap();
    let t = T::new();
    let id = t.add("Voron", "moonraker", &f.url, "none", None, None);
    let sp = spool(&t, 1000.0);
    t.ok("load_spool", json!({ "printer_id": id, "spool_id": sp }));
    let path = t.gcode("cube.gcode", SLICED);
    let job = t.ok("queue_add", json!({ "path": path }));
    assert_eq!(job["meta"]["filament_g"], 9.55);
    let jid = job["id"].as_i64().unwrap();
    let e = t.err("queue_start", json!({ "id": jid, "printer_id": id }));
    assert_eq!(e.code, "bed_clear_required");
    assert!(
        f.state().files.iter().all(|x| x.name != "cube.gcode"),
        "nothing uploaded before confirmation"
    );
    let j = t.ok(
        "queue_start",
        json!({ "id": jid, "printer_id": id, "bed_clear": true }),
    );
    assert_eq!(j["state"], "printing");
    assert_eq!(f.state().state, "printing");
    assert_eq!(f.state().file.as_deref(), Some("cube.gcode"));
    let uploaded = f
        .state()
        .files
        .iter()
        .find(|x| x.name == "cube.gcode")
        .unwrap()
        .data
        .clone();
    assert_eq!(uploaded, std::fs::read(&path).unwrap());

    t.poll_until(id, "finished", 6);
    let h = t.ok("history", json!({}));
    assert_eq!(h.as_array().unwrap().len(), 1);
    assert_eq!(h[0]["state"], "finished");
    assert_eq!(h[0]["source"], "app");
    assert_eq!(h[0]["filament_source"], "reported");
    let g = h[0]["filament_g"].as_f64().unwrap();
    assert!((g - 2400.0 / 1000.0 * 2.9825).abs() < 0.05, "{g}");
    let s = t.ok("spools", json!({}));
    assert!((s[0]["remaining_g"].as_f64().unwrap() - (1000.0 - g)).abs() < 1e-6);
    assert_eq!(t.ok("queue", json!({}))[0]["state"], "done");
    let ev = t.ok("events", json!({}));
    let kinds: Vec<&str> = ev
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["kind"].as_str().unwrap())
        .collect();
    assert_eq!(kinds, vec!["finished", "started"]);

    let m = t.ok("maintenance", json!({}));
    assert_eq!(m.as_array().unwrap().len(), 3);
    let nozzle = m
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["kind"] == "nozzle")
        .unwrap();
    assert!(nozzle["used_m"].as_f64().unwrap() > 2.3);
    assert_eq!(nozzle["status"], "ok");
    let tid = nozzle["id"].as_i64().unwrap();
    let mut task = nozzle.clone();
    task["interval_m"] = json!(2);
    t.ok("save_task", json!({ "task": task }));
    let m = t.ok("maintenance", json!({}));
    assert_eq!(
        m.as_array()
            .unwrap()
            .iter()
            .find(|x| x["id"] == tid)
            .unwrap()["status"],
        "due"
    );
    t.ok(
        "task_done",
        json!({ "id": tid, "note": "replaced 0.4 brass" }),
    );
    let m = t.ok("maintenance", json!({}));
    let n = m
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["id"] == tid)
        .unwrap();
    assert_eq!(
        (n["status"].as_str(), n["used_m"].as_f64()),
        (Some("ok"), Some(0.0))
    );
    assert_eq!(
        t.ok("task_log", json!({ "id": tid }))[0]["note"],
        "replaced 0.4 brass"
    );
}

#[test]
fn blocked_gcode_needs_an_override_per_file() {
    let f = Fake::start(Kind::Moonraker, 0, Auth::None, 0.5).unwrap();
    let t = T::new();
    let id = t.add("Voron", "moonraker", &f.url, "none", None, None);
    let path = t.gcode("tune.gcode", "G28\nM303 E0 S220 C8\nM500\nM104 S300\n");
    let c = t.ok("check_file", json!({ "path": path, "printer_id": id }));
    assert_eq!(c["blocked"], true);
    let lines: Vec<i64> = c["check"]["findings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["line"].as_i64().unwrap())
        .collect();
    assert_eq!(lines, vec![3, 4, 5]);
    let e = t.err("queue_add", json!({ "path": path }));
    assert_eq!(e.code, "gcode_blocked");
    assert_eq!(e.params["count"], 3);
    assert_eq!(t.ok("queue", json!({})).as_array().unwrap().len(), 0);
    let j = t.ok("queue_add", json!({ "path": path, "override": true }));
    assert_eq!(j["override_findings"], 3);
    let jid = j["id"].as_i64().unwrap();

    std::fs::write(&path, "; SYNTHETIC FIXTURE\nM502\n").unwrap();
    let e = t.err(
        "queue_start",
        json!({ "id": jid, "printer_id": id, "bed_clear": true }),
    );
    assert_eq!(e.code, "file_changed");
    assert!(f.state().files.iter().all(|x| x.name != "tune.gcode"));

    std::fs::write(
        &path,
        "; SYNTHETIC FIXTURE\nG28\nM303 E0 S220 C8\nM500\nM104 S300\n",
    )
    .unwrap();
    t.ok(
        "queue_start",
        json!({ "id": jid, "printer_id": id, "bed_clear": true }),
    );
    t.poll_until(id, "finished", 6);
    assert_eq!(t.ok("history", json!({}))[0]["overridden"], true);
}

#[test]
fn octoprint_api_key_plaintext_fallback_camera_and_emergency_stop() {
    let f = Fake::start(
        Kind::OctoPrint,
        0,
        Auth::ApiKey("SYNTHETIC-KEY".into()),
        0.25,
    )
    .unwrap();
    let t = T::new();
    let input = json!({ "name": "Ender", "kind": "octoprint", "url": f.url, "profile_id": 1, "auth": "api_key" });
    let e = t.err(
        "test_printer",
        json!({ "printer": input, "secret": "WRONG" }),
    );
    assert_eq!(e.code, "auth_failed");
    let ok = t.ok(
        "test_printer",
        json!({ "printer": input, "secret": "SYNTHETIC-KEY" }),
    );
    assert_eq!(ok["version"]["server"], "1.10.2");
    let e = t.err(
        "save_printer",
        json!({ "printer": input, "secret": "SYNTHETIC-KEY" }),
    );
    assert_eq!(e.code, "keychain_unavailable");
    assert_eq!(
        t.ok("printers", json!({})).as_array().unwrap().len(),
        0,
        "rolled back"
    );
    let e = t.err("save_printer", json!({ "printer": input }));
    assert_eq!(e.code, "required");
    let v = t.ok(
        "save_printer",
        json!({ "printer": input, "secret": "SYNTHETIC-KEY", "allow_plaintext": true }),
    );
    assert_eq!(v["secret_in"], "file");
    let id = v["id"].as_i64().unwrap();
    let file = t
        .dir
        .path()
        .join("data")
        .join(openprint_core::secrets::PLAINTEXT_FILE);
    let body = std::fs::read_to_string(&file).unwrap();
    assert!(body.contains("PLAINTEXT") && body.contains("SYNTHETIC-KEY"));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(&file).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
    assert!(t.ok("info", json!({}))["plaintext_credentials"] == true);
    let listed = t.ok("printers", json!({})).to_string();
    assert!(!listed.contains("SYNTHETIC-KEY"), "secret never returned");

    let v = t.ok("poll", json!({}));
    assert_eq!(printer(&v, id)["phase"], "idle");
    t.ok(
        "set_temperature",
        json!({ "id": id, "heater": "bed", "target": 60 }),
    );
    assert_eq!(f.state().bed.1, 60.0);
    let cams = t.ok("cameras", json!({ "id": id }));
    assert!(cams[0]["stream_url"]
        .as_str()
        .unwrap()
        .ends_with("/webcam/?action=stream"));
    let s = t.ok("snapshot", json!({ "id": id }));
    assert_eq!(s["mime"], "image/png");
    assert_eq!(
        s["bytes"].as_u64().unwrap() as usize,
        openprint_fake::SNAPSHOT_PNG.len()
    );
    let files = t.ok("files", json!({ "id": id }));
    assert_eq!(files[0]["path"], "calibration-cube.gcode");
    assert_eq!(files[0]["est_time_s"], 3600.0);

    let e = t.err("emergency_stop", json!({ "id": id }));
    assert_eq!(e.code, "confirm_required");
    assert!(f.state().commands.is_empty());
    t.ok("emergency_stop", json!({ "id": id, "confirm": true }));
    assert_eq!(f.state().commands, vec!["M112"]);
    let v = t.ok("poll", json!({}));
    assert_eq!(printer(&v, id)["phase"], "offline");

    t.ok("delete_printer", json!({ "id": id }));
    assert!(
        !file.exists(),
        "plaintext file removed with the last credential"
    );
}

#[test]
fn prusalink_digest_print_pause_resume_cancel() {
    let f = Fake::start(
        Kind::PrusaLink,
        0,
        Auth::Digest {
            user: "maker".into(),
            password: "synthetic-pass".into(),
        },
        0.2,
    )
    .unwrap();
    let t = T::new();
    let e = t.err(
        "test_printer",
        json!({ "printer": { "name": "MK4", "kind": "prusalink", "url": f.url, "profile_id": 1, "auth": "digest", "user": "maker" }, "secret": "nope" }),
    );
    assert_eq!(e.code, "auth_failed");
    let id = t.add(
        "MK4",
        "prusalink",
        &f.url,
        "digest",
        Some("maker"),
        Some("synthetic-pass"),
    );
    let sp = spool(&t, 500.0);
    t.ok("load_spool", json!({ "printer_id": id, "spool_id": sp }));
    let v = t.ok("poll", json!({}));
    assert_eq!(printer(&v, id)["phase"], "idle");
    assert_eq!(
        t.ok("files", json!({ "id": id }))[0]["name"],
        "calibration-cube.gcode"
    );
    assert_eq!(
        t.err(
            "set_temperature",
            json!({ "id": id, "heater": "tool0", "target": 200 })
        )
        .code,
        "unsupported"
    );
    assert_eq!(
        t.err("emergency_stop", json!({ "id": id, "confirm": true }))
            .code,
        "unsupported"
    );
    assert_eq!(t.ok("snapshot", json!({ "id": id }))["mime"], "image/png");

    let path = t.gcode("hook.gcode", SLICED);
    let jid = t.ok("queue_add", json!({ "path": path, "printer_id": id }))["id"]
        .as_i64()
        .unwrap();
    t.ok(
        "queue_start",
        json!({ "id": jid, "printer_id": id, "bed_clear": true }),
    );
    t.poll_until(id, "printing", 3);
    t.ok("pause", json!({ "id": id }));
    let v = t.poll_until(id, "paused", 2);
    assert!(v["events"]
        .as_array()
        .unwrap()
        .iter()
        .any(|e| e["kind"] == "paused"));
    t.ok("resume", json!({ "id": id }));
    t.poll_until(id, "printing", 2);
    assert_eq!(
        t.err("cancel", json!({ "id": id })).code,
        "confirm_required"
    );
    let progress = f.state().progress;
    t.ok("cancel", json!({ "id": id, "confirm": true }));
    let v = t.poll_until(id, "cancelled", 2);
    assert!(v["events"]
        .as_array()
        .unwrap()
        .iter()
        .any(|e| e["kind"] == "cancelled"));
    let h = t.ok("history", json!({}));
    assert_eq!(h[0]["state"], "cancelled");
    assert_eq!(h[0]["filament_source"], "estimated");
    let g = h[0]["filament_g"].as_f64().unwrap();
    assert!(g > 0.0 && g < 9.55, "{g} scaled by progress {progress}");
    assert_eq!(t.ok("queue", json!({}))[0]["state"], "cancelled");
    let log = f.state().log.join("\n");
    assert!(
        log.contains("PUT /api/v1/files/usb/hook.gcode") && log.contains("DELETE /api/v1/job/1"),
        "{log}"
    );
}

#[test]
fn keychain_is_preferred_and_cleaned_up() {
    let f = Fake::start(Kind::OctoPrint, 0, Auth::ApiKey("K1".into()), 0.25).unwrap();
    let k = MemKeychain::default();
    let t = T::with_keychain(k.clone());
    let v = t.ok(
        "save_printer",
        json!({ "printer": { "name": "Ender", "kind": "octoprint", "url": f.url, "profile_id": 1, "auth": "api_key" }, "secret": "K1" }),
    );
    assert_eq!(v["secret_in"], "keychain");
    let id = v["id"].as_i64().unwrap();
    assert_eq!(
        k.0.lock()
            .unwrap()
            .get(&format!("printer:{id}"))
            .map(String::as_str),
        Some("K1")
    );
    assert!(!t
        .dir
        .path()
        .join("data")
        .join(openprint_core::secrets::PLAINTEXT_FILE)
        .exists());
    assert_eq!(printer(&t.ok("poll", json!({})), id)["phase"], "idle");
    let mut input = v.clone();
    input["name"] = json!("Ender 3");
    t.ok("save_printer", json!({ "printer": input }));
    assert_eq!(printer(&t.ok("poll", json!({})), id)["name"], "Ender 3");
    t.ok("delete_printer", json!({ "id": id }));
    assert!(k.0.lock().unwrap().is_empty());
}

#[test]
fn offline_printers_and_input_validation() {
    let t = T::new();
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    drop(l);
    let id = t.add(
        "Gone",
        "moonraker",
        &format!("http://127.0.0.1:{port}"),
        "none",
        None,
        None,
    );
    let v = t.ok("poll", json!({}));
    let p = printer(&v, id);
    assert_eq!(p["phase"], "offline");
    assert_eq!(p["problem"]["code"], "unreachable");
    let base = |kind: &str, url: &str| json!({ "printer": { "name": "X", "kind": kind, "url": url, "profile_id": 1, "auth": "none" } });
    assert_eq!(
        t.err("save_printer", base("bambu", "http://127.0.0.1:1"))
            .code,
        "bambu_unsupported"
    );
    assert_eq!(
        t.err("save_printer", base("moonraker", "ftp://127.0.0.1"))
            .code,
        "invalid"
    );
    assert_eq!(
        t.err(
            "save_printer",
            base("moonraker", "http://user:pw@127.0.0.1")
        )
        .code,
        "invalid"
    );
    let mut d = base("octoprint", "http://127.0.0.1:1");
    d["printer"]["auth"] = json!("digest");
    assert_eq!(t.err("save_printer", d).code, "invalid");
    assert_eq!(t.err("frobnicate", json!({})).code, "unknown_command");
    assert_eq!(t.err("discover", json!({})).code, "discovery_disabled");
    assert_eq!(
        t.err("delete_profile", json!({ "id": 1 })).code,
        "profile_in_use"
    );
    let bad = json!({ "spool": { "name": "x", "material": "PLA", "colour": "red", "diameter": 1.75, "density": 1.24, "total_g": 1000, "remaining_g": 10 } });
    assert_eq!(t.err("save_spool", bad).code, "invalid");
    let bad = json!({ "profile": { "name": "Hot", "nozzle_max": 600, "bed_max": 100, "chamber_max": null, "nozzle_confirm": 250, "bed_confirm": 90, "nozzle_diameter": 0.4 } });
    assert_eq!(t.err("save_profile", bad).code, "out_of_range");
}

#[test]
fn auto_start_prompts_need_confirmation_every_time() {
    let f = Fake::start(Kind::Moonraker, 0, Auth::None, 0.5).unwrap();
    let t = T::new();
    let id = t.add("Voron", "moonraker", &f.url, "none", None, None);
    let a = t.gcode("a.gcode", SLICED);
    let b = t.gcode("b.gcode", SLICED);
    let ja = t.ok("queue_add", json!({ "path": a, "printer_id": id }))["id"]
        .as_i64()
        .unwrap();
    let jb = t.ok("queue_add", json!({ "path": b }))["id"]
        .as_i64()
        .unwrap();
    assert!(
        t.ok("poll", json!({}))["prompts"]
            .as_array()
            .unwrap()
            .is_empty(),
        "off by default"
    );
    t.ok("set_auto_start", json!({ "id": id, "auto_start": true }));
    let v = t.ok("poll", json!({}));
    assert_eq!(v["prompts"][0]["job_id"], ja);
    assert_eq!(f.state().state, "idle", "a prompt never starts anything");
    t.ok("dismiss_prompt", json!({ "printer_id": id, "job_id": ja }));
    assert!(t.ok("poll", json!({}))["prompts"]
        .as_array()
        .unwrap()
        .is_empty());
    t.ok("queue_move", json!({ "id": jb, "dir": -1 }));
    assert_eq!(t.ok("poll", json!({}))["prompts"][0]["job_id"], jb);
    t.ok(
        "queue_start",
        json!({ "id": jb, "printer_id": id, "bed_clear": true }),
    );
    assert!(
        t.ok("poll", json!({}))["prompts"]
            .as_array()
            .unwrap()
            .is_empty(),
        "no prompt while printing"
    );
    t.poll_until(id, "finished", 6);
    let v = t.ok("poll", json!({}));
    assert_eq!(
        v["prompts"][0]["job_id"], ja,
        "next job is offered again after the print, still needing confirmation"
    );
    t.ok("queue_remove", json!({ "id": jb }));
    assert_eq!(t.ok("queue", json!({})).as_array().unwrap().len(), 1);
}

#[test]
fn observed_prints_started_elsewhere_are_recorded() {
    let f = Fake::start(Kind::OctoPrint, 0, Auth::None, 0.5).unwrap();
    let t = T::new();
    let id = t.add("Ender", "octoprint", &f.url, "none", None, None);
    assert_eq!(printer(&t.ok("poll", json!({})), id)["phase"], "idle");
    assert!(f.state().start("calibration-cube.gcode"));
    t.poll_until(id, "printing", 2);
    t.poll_until(id, "idle", 4);
    let h = t.ok("history", json!({}));
    assert_eq!(
        (h[0]["source"].as_str(), h[0]["state"].as_str()),
        (Some("observed"), Some("finished"))
    );
    assert_eq!(h[0]["file"], "calibration-cube.gcode");
}
