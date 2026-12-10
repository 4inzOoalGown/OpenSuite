mod common;
use common::*;
use openlauncher_core::env::{Env, Os};
use openlauncher_core::launch::{self, Child, Plan, Spawner};
use openlauncher_core::playlog::{self, Record};
use openlauncher_core::service::{Host, Wait};
use openlauncher_core::stores::Launch;
use serde_json::{json, Value};
use std::path::Path;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Default)]
struct Fake {
    spawned: Mutex<Vec<Plan>>,
    fail: Mutex<bool>,
    gate: Mutex<Option<Receiver<i32>>>,
}

struct FakeChild {
    exit: i32,
    gate: Option<Receiver<i32>>,
}

impl Child for FakeChild {
    fn wait(&mut self) -> std::io::Result<Option<i32>> {
        match self.gate.take() {
            Some(rx) => Ok(rx.recv().ok()),
            None => {
                std::thread::sleep(Duration::from_millis(30));
                Ok(Some(self.exit))
            }
        }
    }
    fn id(&self) -> u32 {
        4242
    }
}

impl Spawner for Fake {
    fn spawn(&self, plan: &Plan) -> std::io::Result<Box<dyn Child>> {
        if *self.fail.lock().unwrap() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "no such file",
            ));
        }
        self.spawned.lock().unwrap().push(plan.clone());
        Ok(Box::new(FakeChild {
            exit: 3,
            gate: self.gate.lock().unwrap().take(),
        }))
    }
}

struct T {
    dir: tempfile::TempDir,
    fake: Arc<Fake>,
    host: Host,
}

fn setup(wait: Wait) -> T {
    let dir = tempfile::tempdir().unwrap();
    linux_home(&dir.path().join("root"));
    let fake = Arc::new(Fake::default());
    let host = Host::new(
        dir.path().join("data"),
        Env::under(&dir.path().join("root"), Os::Linux),
        fake.clone(),
        wait,
    );
    T { dir, fake, host }
}

fn call(h: &Host, cmd: &str, args: Value) -> Result<Value, (String, Value)> {
    h.dispatch(cmd, &args).map_err(|e| {
        let v: Value = serde_json::from_str(&e).unwrap();
        (v["code"].as_str().unwrap().to_string(), v["params"].clone())
    })
}

fn code(r: Result<Value, (String, Value)>) -> String {
    r.unwrap_err().0
}

fn add_manual(h: &Host, program: &Path, args: &str) -> String {
    let r = call(h, "save_entry", json!({ "entry": { "name": "Test Game", "program": program, "args": args, "working_dir": program.parent(), "tags": ["Indie", "indie", " Co-op "] } })).unwrap();
    r["key"].as_str().unwrap().to_string()
}

#[test]
fn url_launch_plans_per_os() {
    let url = Launch::Url {
        url: "steam://rungameid/620".into(),
    };
    let w = launch::plan(&url, Os::Windows);
    assert_eq!(
        w.display,
        "rundll32.exe url.dll,FileProtocolHandler steam://rungameid/620"
    );
    assert!(!w.tracked && !w.needs_confirm);
    assert_eq!(
        launch::plan(&url, Os::Linux).display,
        "xdg-open steam://rungameid/620"
    );
    assert_eq!(
        launch::plan(&url, Os::Macos).display,
        "open steam://rungameid/620"
    );
    let e = Launch::Url {
        url: "com.epicgames.launcher://apps/a%3Ab%3AC?action=launch&silent=true".into(),
    };
    assert_eq!(
        launch::plan(&e, Os::Windows).args,
        vec![
            "url.dll,FileProtocolHandler",
            "com.epicgames.launcher://apps/a%3Ab%3AC?action=launch&silent=true"
        ]
    );
    let n = launch::plan(
        &Launch::None {
            reason: "windows_program".into(),
        },
        Os::Linux,
    );
    assert_eq!(
        (n.kind, n.reason.as_deref()),
        ("none", Some("windows_program"))
    );
}

#[test]
fn exec_launch_plans() {
    let d = tempfile::tempdir().unwrap();
    let prog = put(&d.path().join("My Game/run.sh"), "#!/bin/sh\n");
    let l = Launch::Exec {
        program: prog.display().to_string(),
        args: vec!["--level".into(), "2 b".into()],
        cwd: Some(d.path().join("My Game").display().to_string()),
    };
    let p = launch::plan(&l, Os::Linux);
    assert_eq!(p.display, format!("\"{}\" --level \"2 b\"", prog.display()));
    assert!(p.tracked && p.needs_confirm && p.warnings.is_empty());
    let missing = launch::plan(
        &Launch::Exec {
            program: d.path().join("gone").display().to_string(),
            args: vec![],
            cwd: Some("/nonexistent-dir".into()),
        },
        Os::Linux,
    );
    assert_eq!(missing.warnings, vec!["program_missing", "cwd_missing"]);
    let lnk = launch::plan(
        &Launch::Exec {
            program: "C:\\Users\\x\\Desktop\\Game.lnk".into(),
            args: vec![],
            cwd: None,
        },
        Os::Windows,
    );
    assert_eq!(lnk.program, "rundll32.exe");
    assert!(!lnk.tracked && lnk.needs_confirm);
    let app = launch::plan(
        &Launch::Exec {
            program: "/Applications/Game.app".into(),
            args: vec!["-x".into()],
            cwd: None,
        },
        Os::Macos,
    );
    assert_eq!(app.display, "open -W -a /Applications/Game.app --args -x");
    assert!(app.tracked);
    let desk = put(
        &d.path().join("game.desktop"),
        "[Desktop Entry]\nExec=/opt/game/start --fullscreen %f\nPath=/opt/game\n",
    );
    let dp = launch::plan(
        &Launch::Exec {
            program: desk.display().to_string(),
            args: vec!["-v".into()],
            cwd: None,
        },
        Os::Linux,
    );
    assert_eq!(dp.program, "/opt/game/start");
    assert_eq!(dp.args, vec!["--fullscreen", "-v"]);
    assert_eq!(dp.cwd.as_deref(), Some("/opt/game"));
}

#[test]
fn manual_entry_needs_confirmation_and_tracks_play_time() {
    let t = setup(Wait::Foreground);
    let h = &t.host;
    let prog = put(&t.dir.path().join("games/Test/run.sh"), "#!/bin/sh\n");
    let key = add_manual(h, &prog, "-w 1280 \"two words\"");
    let g = call(h, "game", json!({ "key": key })).unwrap();
    assert_eq!(g["game"]["tags"], json!(["Indie", "Co-op"]));
    assert_eq!(g["confirmed"], false);
    let plan = g["plan"].clone();
    assert_eq!(plan["args"], json!(["-w", "1280", "two words"]));
    let fp = plan["fingerprint"].as_str().unwrap();
    assert_eq!(
        code(call(h, "launch", json!({ "key": key, "fingerprint": fp }))),
        "confirm_required"
    );
    assert_eq!(
        code(call(
            h,
            "launch",
            json!({ "key": key, "fingerprint": "x", "confirm": true })
        )),
        "plan_changed"
    );
    assert!(
        t.fake.spawned.lock().unwrap().is_empty(),
        "nothing started without confirmation"
    );
    let r = call(
        h,
        "launch",
        json!({ "key": key, "fingerprint": fp, "confirm": true }),
    )
    .unwrap();
    assert_eq!(r["tracked"], true);
    assert_eq!(r["exit"], 3);
    assert!(r["duration_ms"].as_i64().unwrap() >= 25);
    assert_eq!(
        t.fake.spawned.lock().unwrap()[0].program,
        prog.display().to_string()
    );
    assert_eq!(
        call(h, "launch_plan", json!({ "key": key })).unwrap()["confirmed"],
        true
    );
    call(h, "launch", json!({ "key": key, "fingerprint": fp })).unwrap();
    let g = call(h, "game", json!({ "key": key })).unwrap();
    assert_eq!(g["game"]["sessions"], 2);
    assert_eq!(g["game"]["tracked_sessions"], 2);
    assert!(g["game"]["play_ms"].as_i64().unwrap() >= 50);
    assert!(g["game"]["last_played"].as_i64().is_some());
    assert_eq!(g["sessions"].as_array().unwrap().len(), 2);
    let id = key.strip_prefix("manual:").unwrap();
    call(
        h,
        "save_entry",
        json!({ "entry": { "id": id, "name": "Test Game", "program": prog, "args": "-w 1920" } }),
    )
    .unwrap();
    let p2 = call(h, "launch_plan", json!({ "key": key })).unwrap();
    assert_eq!(
        p2["confirmed"], false,
        "a changed command needs a new confirmation"
    );
    assert_eq!(
        code(call(h, "launch", json!({ "key": key, "fingerprint": fp }))),
        "plan_changed"
    );
}

#[test]
fn store_url_launch_is_recorded_but_not_timed() {
    let t = setup(Wait::Foreground);
    let h = &t.host;
    let p = call(h, "launch_plan", json!({ "key": "steam:620" })).unwrap();
    assert_eq!(p["plan"]["url"], "steam://rungameid/620");
    assert_eq!(p["confirmed"], true);
    let r = call(
        h,
        "launch",
        json!({ "key": "steam:620", "fingerprint": p["plan"]["fingerprint"] }),
    )
    .unwrap();
    assert_eq!(r["tracked"], false);
    let spawned = t.fake.spawned.lock().unwrap().clone();
    assert_eq!(spawned[0].args.last().unwrap(), "steam://rungameid/620");
    let g = call(h, "game", json!({ "key": "steam:620" })).unwrap();
    assert_eq!(g["game"]["sessions"], 1);
    assert_eq!(g["game"]["play_ms"], 0);
    assert_eq!(g["sessions"][0]["duration_ms"], Value::Null);
    let q = call(h, "launch_plan", json!({ "key": "gog:1207658924" })).unwrap();
    assert_eq!(
        code(call(
            h,
            "launch",
            json!({ "key": "gog:1207658924", "fingerprint": q["plan"]["fingerprint"] })
        )),
        "not_launchable"
    );
    assert_eq!(
        code(call(
            h,
            "launch",
            json!({ "key": "steam:1", "fingerprint": "" })
        )),
        "not_found"
    );
}

#[test]
fn background_wait_tracks_running_games() {
    let t = setup(Wait::Background);
    let h = &t.host;
    let prog = put(&t.dir.path().join("g/run"), "x");
    let key = add_manual(h, &prog, "");
    let (tx, rx): (Sender<i32>, Receiver<i32>) = channel();
    *t.fake.gate.lock().unwrap() = Some(rx);
    let fp = call(h, "launch_plan", json!({ "key": key })).unwrap()["plan"]["fingerprint"].clone();
    let r = call(
        h,
        "launch",
        json!({ "key": key, "fingerprint": fp, "confirm": true }),
    )
    .unwrap();
    assert_eq!(r["finished"], false);
    let running = call(h, "running", json!({})).unwrap();
    assert_eq!(running[0]["key"], key.as_str());
    assert_eq!(running[0]["pid"], 4242);
    assert_eq!(
        code(call(h, "launch", json!({ "key": key, "fingerprint": fp }))),
        "already_running"
    );
    let lib = call(h, "library", json!({})).unwrap();
    assert!(lib["games"]
        .as_array()
        .unwrap()
        .iter()
        .any(|g| g["key"] == key.as_str() && g["running"] == true));
    tx.send(0).unwrap();
    let end = std::time::Instant::now() + Duration::from_secs(5);
    while !call(h, "running", json!({}))
        .unwrap()
        .as_array()
        .unwrap()
        .is_empty()
    {
        assert!(std::time::Instant::now() < end);
        std::thread::sleep(Duration::from_millis(10));
    }
    let s = call(h, "sessions", json!({ "key": key })).unwrap();
    assert_eq!(s[0]["exit"], 0);
    assert!(s[0]["duration_ms"].as_i64().is_some());
}

#[test]
fn spawn_failure_writes_nothing() {
    let t = setup(Wait::Foreground);
    let h = &t.host;
    let key = add_manual(h, &t.dir.path().join("nope/run"), "");
    *t.fake.fail.lock().unwrap() = true;
    let p = call(h, "launch_plan", json!({ "key": key })).unwrap();
    assert_eq!(
        p["plan"]["warnings"],
        json!(["program_missing", "cwd_missing"])
    );
    let e = call(
        h,
        "launch",
        json!({ "key": key, "fingerprint": p["plan"]["fingerprint"], "confirm": true }),
    )
    .unwrap_err();
    assert_eq!(e.0, "spawn_failed");
    assert!(e.1["detail"].as_str().unwrap().contains("no such file"));
    assert_eq!(call(h, "sessions", json!({})).unwrap(), json!([]));
}

#[test]
fn library_meta_size_and_settings() {
    let t = setup(Wait::Foreground);
    let h = &t.host;
    let lib = call(h, "library", json!({})).unwrap();
    assert_eq!(lib["games"].as_array().unwrap().len(), 9);
    assert_eq!(lib["stores"].as_array().unwrap().len(), 5);
    call(
        h,
        "set_favourite",
        json!({ "key": "steam:620", "favourite": true }),
    )
    .unwrap();
    call(
        h,
        "set_tags",
        json!({ "key": "steam:620", "tags": ["Puzzle", "Co-op"] }),
    )
    .unwrap();
    assert_eq!(
        code(call(h, "set_tags", json!({ "key": "steam:1", "tags": [] }))),
        "not_found"
    );
    let s = call(h, "compute_size", json!({ "key": "steam:620" })).unwrap();
    assert_eq!(s["size"]["bytes"], 4096);
    assert_eq!(s["size"]["files"], 1);
    assert_eq!(
        code(call(h, "compute_size", json!({ "key": "steam:70" }))),
        "install_dir_unavailable"
    );
    let lib = call(h, "library", json!({})).unwrap();
    let portal = lib["games"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["key"] == "steam:620")
        .unwrap()
        .clone();
    assert_eq!(portal["favourite"], true);
    assert_eq!(portal["size"]["bytes"], 4096);
    assert_eq!(
        lib["tags"],
        json!([{ "name": "Co-op", "count": 1 }, { "name": "Puzzle", "count": 1 }])
    );
    assert_eq!(
        code(call(
            h,
            "save_settings",
            json!({ "extra_dirs": { "gog": ["relative/path"] } })
        )),
        "not_absolute"
    );
    assert_eq!(
        code(call(
            h,
            "save_settings",
            json!({ "extra_dirs": { "origin": ["/x"] } })
        )),
        "invalid"
    );
    let extra = t.dir.path().join("more");
    put(
        &extra.join("Q/goggame-1.info"),
        "{\"gameId\":\"1\",\"name\":\"Extra Game\",\"playTasks\":[]}",
    );
    call(
        h,
        "save_settings",
        json!({ "extra_dirs": { "gog": [extra] } }),
    )
    .unwrap();
    let lib = call(h, "library", json!({})).unwrap();
    assert!(lib["games"]
        .as_array()
        .unwrap()
        .iter()
        .any(|g| g["key"] == "gog:1"));
    assert_eq!(
        code(call(h, "delete_entry", json!({ "key": "steam:620" }))),
        "not_manual"
    );
    assert_eq!(
        code(call(
            h,
            "save_entry",
            json!({ "entry": { "name": "", "program": "/x" } })
        )),
        "required"
    );
    assert_eq!(code(call(h, "frobnicate", json!({}))), "unknown_command");
}

#[test]
fn corrupt_library_is_reported_and_left_alone() {
    let t = setup(Wait::Foreground);
    let h = &t.host;
    let f = put(&t.dir.path().join("data/library.json"), "{ not json");
    assert_eq!(code(call(h, "library", json!({}))), "library_corrupt");
    assert_eq!(
        code(call(
            h,
            "set_favourite",
            json!({ "key": "steam:620", "favourite": true })
        )),
        "library_corrupt"
    );
    assert_eq!(std::fs::read_to_string(&f).unwrap(), "{ not json");
}

#[test]
fn export_and_import_round_trip() {
    let t = setup(Wait::Foreground);
    let h = &t.host;
    let prog = put(&t.dir.path().join("g/run"), "x");
    let key = add_manual(h, &prog, "");
    call(
        h,
        "set_favourite",
        json!({ "key": "steam:620", "favourite": true }),
    )
    .unwrap();
    let fp = call(h, "launch_plan", json!({ "key": key })).unwrap()["plan"]["fingerprint"].clone();
    call(
        h,
        "launch",
        json!({ "key": key, "fingerprint": fp, "confirm": true }),
    )
    .unwrap();
    let out = t.dir.path().join("out");
    std::fs::create_dir(&out).unwrap();
    let e1 = call(h, "export", json!({ "dir": out })).unwrap();
    let e2 = call(h, "export", json!({ "dir": out })).unwrap();
    assert_ne!(e1["path"], e2["path"], "never overwrites");
    let text = std::fs::read_to_string(e1["path"].as_str().unwrap()).unwrap();
    assert!(
        !text.contains("confirmed"),
        "confirmations are not exported"
    );
    assert_eq!(e1["plays"], 2);

    let other = tempfile::tempdir().unwrap();
    let h2 = Host::new(
        other.path().join("data"),
        Env::under(&t.dir.path().join("root"), Os::Linux),
        t.fake.clone(),
        Wait::Foreground,
    );
    let p = call(&h2, "import_preview", json!({ "path": e1["path"] })).unwrap();
    assert_eq!(p["new_entries"], json!(["Test Game"]));
    assert_eq!(p["meta_changes"], 2);
    assert_eq!(p["new_plays"], 2);
    assert_eq!(p["issues"], json!([]));
    let c = call(&h2, "import_commit", json!({ "path": e1["path"] })).unwrap();
    assert_eq!(c["entries_new"], 1);
    let again = call(&h2, "import_preview", json!({ "path": e1["path"] })).unwrap();
    assert_eq!(
        (
            again["same_entries"].as_i64(),
            again["new_plays"].as_i64(),
            again["meta_changes"].as_i64()
        ),
        (Some(1), Some(0), Some(0))
    );
    assert_eq!(
        call(&h2, "launch_plan", json!({ "key": key })).unwrap()["confirmed"],
        false,
        "imported entries need a new confirmation"
    );
    let g = call(&h2, "game", json!({ "key": key })).unwrap();
    assert_eq!(g["game"]["sessions"], 1);
    assert_eq!(g["game"]["favourite"], false);
    assert_eq!(g["game"]["tags"], json!(["Indie", "Co-op"]));

    let bad = put(
        &t.dir.path().join("bad.json"),
        &text.replace("\"Test Game\"", "\"\""),
    );
    let p = call(&h2, "import_preview", json!({ "path": bad })).unwrap();
    assert_eq!(p["issues"][0]["code"], "required");
    assert_eq!(
        code(call(&h2, "import_commit", json!({ "path": bad }))),
        "import_errors"
    );
    let wrong = put(
        &t.dir.path().join("wrong.json"),
        "{\"format\":\"something\"}",
    );
    assert_eq!(
        code(call(&h2, "import_preview", json!({ "path": wrong }))),
        "wrong_format"
    );
    let newer = put(
        &t.dir.path().join("newer.json"),
        "{\"format\":\"openlauncher-export\",\"version\":9}",
    );
    assert_eq!(
        code(call(&h2, "import_preview", json!({ "path": newer }))),
        "newer_format"
    );
    let junk = put(&t.dir.path().join("junk.json"), "not json");
    assert_eq!(
        code(call(&h2, "import_preview", json!({ "path": junk }))),
        "not_json"
    );
    assert_eq!(
        code(call(&h2, "export", json!({ "dir": junk }))),
        "not_a_folder"
    );
}

fn wait_until(mut f: impl FnMut() -> bool) {
    let end = std::time::Instant::now() + Duration::from_secs(5);
    while !f() {
        assert!(std::time::Instant::now() < end, "timed out");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn launch_gated(t: &T) -> (String, String, Sender<i32>) {
    let h = &t.host;
    let prog = put(&t.dir.path().join("g/run"), "x");
    let key = add_manual(h, &prog, "");
    let (tx, rx): (Sender<i32>, Receiver<i32>) = channel();
    *t.fake.gate.lock().unwrap() = Some(rx);
    let fp = call(h, "launch_plan", json!({ "key": key })).unwrap()["plan"]["fingerprint"].clone();
    let r = call(
        h,
        "launch",
        json!({ "key": key, "fingerprint": fp, "confirm": true }),
    )
    .unwrap();
    (key, r["session"].as_str().unwrap().to_string(), tx)
}

fn end_lines(data: &Path, session: &str) -> usize {
    std::fs::read_to_string(playlog::path(data))
        .unwrap()
        .lines()
        .filter(|l| l.contains("\"t\":\"end\"") && l.contains(session))
        .count()
}

#[test]
fn heartbeats_while_running_and_normal_end() {
    let mut t = setup(Wait::Background);
    t.host.beat_interval = Duration::from_millis(20);
    let data = t.host.data.clone();
    let (key, session, tx) = launch_gated(&t);
    let first = playlog::read_beat(&data, &session).expect("beat at launch");
    wait_until(|| playlog::read_beat(&data, &session).is_some_and(|b| b > first));
    tx.send(0).unwrap();
    wait_until(|| end_lines(&data, &session) == 1);
    wait_until(|| playlog::read_beat(&data, &session).is_none());
    let s = call(&t.host, "sessions", json!({ "key": key })).unwrap();
    assert_eq!(s[0]["exit"], 0);
    assert_eq!(s[0]["end_reason"], Value::Null);
}

#[test]
fn launcher_exit_records_the_end_once() {
    let t = setup(Wait::Background);
    let data = t.host.data.clone();
    let (key, session, tx) = launch_gated(&t);
    assert_eq!(t.host.shutdown().unwrap(), 1);
    assert!(t.host.running().is_empty());
    assert!(playlog::read_beat(&data, &session).is_none());
    let s = call(&t.host, "sessions", json!({ "key": key })).unwrap();
    assert_eq!(s[0]["end_reason"], "launcher_closed");
    assert_eq!(s[0]["exit"], Value::Null);
    assert!(s[0]["duration_ms"].as_i64().unwrap() >= 0);
    tx.send(0).unwrap();
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(end_lines(&data, &session), 1);
    assert_eq!(t.host.shutdown().unwrap(), 0);
    let g = call(&t.host, "game", json!({ "key": key })).unwrap();
    assert_eq!(g["game"]["partial_sessions"], 1);
    assert_eq!(g["game"]["tracked_sessions"], 1);
}

#[test]
fn next_start_closes_open_sessions_at_the_last_heartbeat() {
    let t = setup(Wait::Background);
    let data = t.host.data.clone();
    let now = openlauncher_core::now_ms();
    let start = |s: &str, at: i64, tracked: bool| Record::Start {
        session: s.into(),
        key: format!("manual:{s}"),
        at,
        tracked,
        command: "x".into(),
    };
    playlog::append(
        &data,
        &[
            start("s-beat", now - 600_000, true),
            start("s-nobeat", now - 3_600_000, true),
            start("s-fresh", now - 600_000, true),
            start("s-store", now - 3_600_000, false),
            start("s-done", now - 900_000, true),
            Record::End {
                session: "s-done".into(),
                at: now - 800_000,
                exit: Some(0),
                reason: None,
            },
        ],
    )
    .unwrap();
    playlog::write_beat(&data, "s-beat", now - 300_000).unwrap();
    playlog::write_beat(&data, "s-fresh", now - 10_000).unwrap();
    playlog::write_beat(&data, "s-done", now - 800_000).unwrap();

    assert_eq!(t.host.recover().unwrap(), 2);
    let all = call(&t.host, "sessions", json!({})).unwrap();
    let get = |s: &str| {
        all.as_array()
            .unwrap()
            .iter()
            .find(|x| x["session"] == s)
            .unwrap()
            .clone()
    };
    let b = get("s-beat");
    assert_eq!(b["end"], now - 300_000);
    assert_eq!(b["duration_ms"], 300_000);
    assert_eq!(b["end_reason"], "estimated");
    let n = get("s-nobeat");
    assert_eq!(n["end"], now - 3_600_000);
    assert_eq!(n["duration_ms"], 0);
    assert_eq!(n["end_reason"], "estimated");
    assert_eq!(get("s-fresh")["end"], Value::Null);
    assert_eq!(get("s-store")["end"], Value::Null);
    assert_eq!(get("s-done")["end_reason"], Value::Null);
    assert!(playlog::read_beat(&data, "s-beat").is_none());
    assert!(playlog::read_beat(&data, "s-done").is_none());
    assert_eq!(playlog::read_beat(&data, "s-fresh"), Some(now - 10_000));
    assert_eq!(t.host.recover().unwrap(), 0);
    assert_eq!(end_lines(&data, "s-beat"), 1);
    let later = playlog::recover(&data, now + playlog::STALE_MS + 1, &[]).unwrap();
    assert_eq!(later, ["s-fresh"]);
    assert_eq!(get_end(&t.host, "s-fresh"), now - 10_000);
}

fn get_end(h: &Host, s: &str) -> i64 {
    call(h, "sessions", json!({}))
        .unwrap()
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["session"] == s)
        .unwrap()["end"]
        .as_i64()
        .unwrap()
}

#[test]
fn running_sessions_of_this_launcher_are_not_recovered() {
    let t = setup(Wait::Background);
    let data = t.host.data.clone();
    let (_, session, tx) = launch_gated(&t);
    playlog::write_beat(&data, &session, 0).unwrap();
    assert_eq!(t.host.recover().unwrap(), 0);
    assert_eq!(end_lines(&data, &session), 0);
    tx.send(0).unwrap();
    wait_until(|| end_lines(&data, &session) == 1);
}
