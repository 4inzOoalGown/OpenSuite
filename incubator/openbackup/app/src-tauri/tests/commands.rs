#[path = "../../../crates/openbackup-core/tests/fixtures/mod.rs"]
mod fixtures;

use fixtures::*;
use openbackup_app_lib::{notice_text, scheduler_tick, with_commands, Ctx};
use serde_json::{json, Value};
use std::sync::atomic::Ordering;
use tauri::ipc::{CallbackFn, InvokeBody};
use tauri::test::{
    get_ipc_response, mock_builder, mock_context, noop_assets, MockRuntime, INVOKE_KEY,
};
use tauri::webview::InvokeRequest;
use tauri::{Manager, WebviewWindow, WebviewWindowBuilder};

#[cfg(windows)]
const ORIGIN: &str = "http://tauri.localhost";
#[cfg(not(windows))]
const ORIGIN: &str = "tauri://localhost";

struct App {
    t: T,
    _app: tauri::App<MockRuntime>,
    win: WebviewWindow<MockRuntime>,
}

fn app(free: Option<u64>) -> App {
    let t = T::new();
    make_tree(&t.p("src"), 7);
    let a = with_commands(mock_builder())
        .build(mock_context(noop_assets()))
        .unwrap();
    let ctx = Ctx::new(t.p("data"));
    a.manage(match free {
        Some(n) => ctx.with_free_space(n),
        None => ctx,
    });
    let win = WebviewWindowBuilder::new(&a, "main", Default::default())
        .build()
        .unwrap();
    App { t, _app: a, win }
}

fn invoke(w: &WebviewWindow<MockRuntime>, cmd: &str, body: Value) -> Result<Value, Value> {
    get_ipc_response(
        w,
        InvokeRequest {
            cmd: cmd.into(),
            callback: CallbackFn(0),
            error: CallbackFn(1),
            url: ORIGIN.parse().unwrap(),
            body: InvokeBody::Json(body),
            headers: Default::default(),
            invoke_key: INVOKE_KEY.to_string(),
        },
    )
    .map(|b| b.deserialize::<Value>().unwrap())
}

fn call(w: &WebviewWindow<MockRuntime>, cmd: &str, args: Value) -> Result<Value, Value> {
    invoke(w, "call", json!({ "cmd": cmd, "args": args }))
}

fn st(r: &Value, k: &str) -> u64 {
    r["stats"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["key"] == k)
        .unwrap_or_else(|| panic!("no stat {k}"))["value"]
        .as_u64()
        .unwrap()
}

fn init(a: &App, pw: Option<&str>) -> Value {
    let kdf = fast_kdf();
    call(&a.win, "repo_init", json!({ "repo": a.t.p("repo"), "password": pw, "kdf": { "m_cost": kdf.m_cost, "t_cost": kdf.t_cost, "p_cost": kdf.p_cost } })).unwrap()
}

#[test]
fn encrypted_backup_incremental_and_restore_through_ipc() {
    let a = app(None);
    let w = &a.win;
    let repo = a.t.p("repo");
    let info = init(&a, Some("pw"));
    assert_eq!(info["encrypted"], true);
    let p = call(w, "profile_save", json!({ "profile": { "id": "", "name": "Docs", "source": a.t.p("src"), "repo": repo, "excludes": ["*.tmp"], "keep_last": null } })).unwrap();
    assert_eq!(p["name"], "Docs");
    assert_eq!(
        call(w, "profiles", json!({}))
            .unwrap()
            .as_array()
            .unwrap()
            .len(),
        1
    );

    let base = json!({ "repo": repo, "password": "pw", "source": a.t.p("src"), "excludes": ["*.tmp"], "profile": "Docs" });
    let b1 = call(w, "backup", base.clone()).unwrap();
    assert_eq!(b1["outcome"], "completed", "{b1}");
    assert_eq!(st(&b1, "excluded"), 1);
    let b2 = call(w, "backup", base).unwrap();
    assert_eq!(b2["outcome"], "completed");
    assert_eq!(st(&b2, "new_bytes"), 0);
    assert_eq!(st(&b2, "new_chunks"), 0);

    let snaps = call(w, "snapshots", json!({ "repo": repo, "password": "pw" })).unwrap();
    assert_eq!(snaps.as_array().unwrap().len(), 2);
    let ls = call(
        w,
        "snapshot_ls",
        json!({ "repo": repo, "password": "pw", "snapshot": "latest", "path": "docs" }),
    )
    .unwrap();
    let names: Vec<&str> = ls["children"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["name"].as_str().unwrap())
        .collect();
    assert!(
        names.contains(&"report.txt") && names.contains(&"notes"),
        "{names:?}"
    );

    let target = a.t.p("out");
    let plan = call(
        w,
        "restore_plan",
        json!({ "repo": repo, "password": "pw", "snapshot": "latest", "target": target }),
    )
    .unwrap();
    assert_eq!(plan["conflicts"].as_array().unwrap().len(), 0);
    let r = call(
        w,
        "restore",
        json!({ "repo": repo, "password": "pw", "snapshot": "latest", "target": target }),
    )
    .unwrap();
    assert_eq!(r["outcome"], "completed", "{r}");
    let mut want = snapshot_of(&a.t.p("src"));
    want.remove("cache/x.tmp");
    assert_eq!(snapshot_of(&target), want);

    let again = call(w, "restore", json!({ "repo": repo, "password": "pw", "snapshot": "latest", "target": target, "paths": ["docs"] })).unwrap();
    assert_eq!(again["outcome"], "warnings");
    assert_eq!(st(&again, "skipped_conflicts"), 3);
    assert_eq!(st(&again, "overwritten"), 0);

    let v = call(
        w,
        "verify",
        json!({ "repo": repo, "password": "pw", "read_data": true }),
    )
    .unwrap();
    assert_eq!(v["outcome"], "completed");
    let h = call(w, "history", json!({})).unwrap();
    let ops: Vec<&str> = h
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["op"].as_str().unwrap())
        .collect();
    assert_eq!(ops.iter().filter(|o| **o == "backup").count(), 2);
    assert!(
        ops.contains(&"init") && ops.contains(&"restore") && ops.contains(&"verify"),
        "{ops:?}"
    );
    let rep = call(w, "report", json!({ "id": b2["id"] })).unwrap();
    assert!(
        rep["text"].as_str().unwrap().contains("OpenBackup"),
        "{}",
        rep["text"]
    );
}

#[test]
fn wrong_or_missing_password_is_an_error() {
    let a = app(None);
    init(&a, Some("right"));
    let e = call(
        &a.win,
        "snapshots",
        json!({ "repo": a.t.p("repo"), "password": "wrong" }),
    )
    .unwrap_err();
    assert!(e.as_str().unwrap().contains("wrong password"), "{e}");
    let e = call(&a.win, "snapshots", json!({ "repo": a.t.p("repo") })).unwrap_err();
    assert!(e.as_str().unwrap().contains("password"), "{e}");
}

#[test]
fn too_little_free_space_stops_the_backup_before_writing() {
    let a = app(Some(1 << 20));
    init(&a, None);
    let r = call(
        &a.win,
        "backup",
        json!({ "repo": a.t.p("repo"), "source": a.t.p("src") }),
    );
    let text = match &r {
        Ok(v) => {
            assert_eq!(v["outcome"], "no_space", "{v}");
            v["error"].to_string()
        }
        Err(e) => e.to_string(),
    };
    assert!(text.contains("space"), "{text}");
    assert_eq!(
        std::fs::read_dir(a.t.p("repo/snapshots")).unwrap().count(),
        0
    );
}

#[test]
fn folder_checks_unknown_commands_and_cancel_reset() {
    let a = app(None);
    let w = &a.win;
    let c = call(
        w,
        "check_folder",
        json!({ "path": a.t.p("repo"), "role": "repo" }),
    )
    .unwrap();
    assert_eq!(c["exists"], false, "{c}");
    let c = call(
        w,
        "check_folder",
        json!({ "path": a.t.p("src"), "role": "source" }),
    )
    .unwrap();
    assert_eq!(c["exists"], true, "{c}");
    assert!(call(w, "no_such_command", json!({}))
        .unwrap_err()
        .as_str()
        .unwrap()
        .contains("unknown command"));
    init(&a, None);
    invoke(w, "cancel", json!({})).unwrap();
    let r = call(
        w,
        "backup",
        json!({ "repo": a.t.p("repo"), "source": a.t.p("src") }),
    )
    .unwrap();
    assert_eq!(
        r["outcome"], "completed",
        "a cancel before the start does not stop the next run: {r}"
    );
    let d = call(w, "defaults", json!({})).unwrap();
    assert_eq!(d["chunker"]["avg"], 1 << 20);
}

#[test]
fn scheduler_runs_a_due_backup_and_sends_localized_notices() {
    let t = T::new();
    make_tree(&t.p("src"), 9);
    let a = with_commands(mock_builder())
        .build(mock_context(noop_assets()))
        .unwrap();
    let t0: i64 = 1_796_774_400_000;
    a.manage(Ctx::new(t.p("data")).started_at(t0));
    let win = WebviewWindowBuilder::new(&a, "main", Default::default())
        .build()
        .unwrap();
    call(&win, "repo_init", json!({ "repo": t.p("repo") })).unwrap();
    let p = call(
        &win,
        "profile_save",
        json!({ "profile": {
            "name": "Docs", "source": t.p("src"), "repo": t.p("repo"), "excludes": [],
            "schedule": { "enabled": true, "every": "custom", "minutes": 5, "run_missed": true },
        }}),
    )
    .unwrap();
    invoke(&win, "set_language", json!({ "lang": "de" })).unwrap();
    let h = a.handle().clone();
    let ctx = a.state::<Ctx>();
    assert!(scheduler_tick(&h, &ctx, &|| t0).is_empty());
    let st = call(&win, "schedule_status", json!({})).unwrap();
    assert_eq!(st[0]["next_backup"], t0 + 5 * 60_000);
    ctx.busy().store(true, Ordering::SeqCst);
    assert!(
        scheduler_tick(&h, &ctx, &|| t0 + 5 * 60_000).is_empty(),
        "no scheduled run while another operation runs"
    );
    ctx.busy().store(false, Ordering::SeqCst);
    let ev = scheduler_tick(&h, &ctx, &|| t0 + 5 * 60_000);
    assert_eq!(ev.len(), 1);
    let snaps = call(&win, "snapshots", json!({ "repo": t.p("repo") })).unwrap();
    assert_eq!(snaps.as_array().unwrap().len(), 1);
    let notices = ctx.notices.lock().unwrap().clone();
    assert_eq!(notices.len(), 1);
    assert_eq!(notices[0].0, "Geplante Sicherung abgeschlossen");
    assert!(notices[0].1.starts_with("Docs: "));
    let st = call(&win, "schedule_status", json!({})).unwrap();
    assert_eq!(st[0]["id"], p["id"]);
    assert_eq!(st[0]["last_backup"]["outcome"], "completed");
    assert_eq!(st[0]["status"]["code"], "ok");

    std::fs::rename(t.p("repo"), t.p("repo-gone")).unwrap();
    invoke(&win, "set_language", json!({ "lang": "en" })).unwrap();
    let later = st[0]["next_backup"].as_i64().unwrap();
    let ev = scheduler_tick(&h, &ctx, &|| later);
    assert_eq!(ev.len(), 1);
    let (title, body) = notice_text("en", &ev[0]);
    assert_eq!(title, "Destination unavailable");
    assert!(body.contains("retried at the next interval"), "{body}");
    assert_eq!(ctx.notices.lock().unwrap().len(), 2);
    let chk = call(&win, "destination_check", json!({ "repo": t.p("repo") })).unwrap();
    assert_eq!(chk["available"], false);
    assert_eq!(chk["code"], "missing");
}

#[test]
fn locks_are_only_removed_with_confirmation() {
    let a = app(None);
    init(&a, None);
    let stale = json!({ "exclusive": true, "host": openbackup_core::repo::host(), "pid": 999_999_999u32, "time": 1, "heartbeat": 1 });
    std::fs::write(a.t.p("repo/locks/old.json"), stale.to_string()).unwrap();
    let e = call(&a.win, "prune", json!({ "repo": a.t.p("repo") })).unwrap_err();
    assert!(e.as_str().unwrap().contains("stale exclusive lock"), "{e}");
    let e = call(&a.win, "unlock", json!({ "repo": a.t.p("repo") })).unwrap_err();
    assert!(e.as_str().unwrap().contains("confirmation"), "{e}");
    let locks = call(&a.win, "locks", json!({ "repo": a.t.p("repo") })).unwrap();
    assert_eq!(locks[0]["stale"], true);
    let r = call(
        &a.win,
        "unlock",
        json!({ "repo": a.t.p("repo"), "confirm": true }),
    )
    .unwrap();
    assert_eq!(r["removed"], 1);
    call(&a.win, "prune", json!({ "repo": a.t.p("repo") })).unwrap();
}

#[test]
fn search_compare_and_health_through_ipc() {
    let a = app(None);
    let w = &a.win;
    let repo = a.t.p("repo");
    init(&a, Some("pw"));
    let src = a.t.p("src");
    let p = call(w, "profile_save", json!({ "profile": { "id": "", "name": "Docs", "source": src, "repo": repo, "excludes": [], "keep_last": null } })).unwrap();
    assert_eq!(p["warn_days"], 7);
    let key = json!({ "repo": repo, "password": "pw" });
    let with = |more: Value| {
        let mut x = key.clone();
        for (k, v) in more.as_object().unwrap() {
            x[k] = v.clone();
        }
        x
    };
    let backup = || {
        call(
            w,
            "backup",
            with(json!({ "source": src, "profile": "Docs" })),
        )
        .unwrap()
    };
    let first = backup();
    std::fs::remove_file(a.t.p("src/docs/notes/b.md")).unwrap();
    let second = backup();
    let ids = json!({ "older": first["snapshot"], "newer": second["snapshot"] });

    let f = call(w, "search_files", with(json!({ "query": "B.md" }))).unwrap();
    assert_eq!(f["groups"][0]["path"], "docs/notes/b.md");
    assert_eq!(
        f["groups"][0]["deleted_since"]["id"], second["snapshot"],
        "{f}"
    );
    assert!(call(
        w,
        "search_files",
        json!({ "repo": repo, "password": "no", "query": "b" })
    )
    .unwrap_err()
    .as_str()
    .unwrap()
    .contains("wrong password"));
    assert!(call(w, "search_files", json!({ "repo": repo, "query": "b" })).is_err());
    let c = call(w, "compare_snapshots", with(ids.clone())).unwrap();
    assert_eq!(
        (&c["totals"]["removed"], &c["rows_total"]),
        (&json!(1), &json!(1))
    );
    let out = a.t.p("csv");
    std::fs::create_dir(&out).unwrap();
    let mut x = with(ids);
    x["folder"] = json!(out);
    assert!(call(w, "compare_export", x)
        .unwrap_err()
        .as_str()
        .unwrap()
        .contains("encrypted"));
    assert_eq!(std::fs::read_dir(&out).unwrap().count(), 0);

    let h = call(w, "profile_health", json!({})).unwrap();
    assert_eq!(h[0]["backup"]["at"], second["started"]);
    assert!(h[0]["verify"].is_null());
    let ctx = a._app.state::<Ctx>();
    ctx.busy().store(true, Ordering::SeqCst);
    let e = call(w, "search_files", with(json!({ "query": "b" }))).unwrap_err();
    assert!(e.as_str().unwrap().contains("already running"));
    ctx.busy().store(false, Ordering::SeqCst);
}
