use openbackup_core::schedule::{self, Event, EventKind, JobKind};
use openbackup_core::{destination, now_ms, service, system_free, Env, FreeSpace};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, Runtime, State};

pub const LONG: [&str; 7] = [
    "backup",
    "restore",
    "verify",
    "prune",
    "search_files",
    "compare_snapshots",
    "compare_export",
];

pub type Notifier = Arc<dyn Fn(&str, &str) + Send + Sync>;

pub struct Ctx {
    pub data: PathBuf,
    cancel: Arc<AtomicBool>,
    busy: Arc<AtomicBool>,
    free: Arc<FreeSpace>,
    lang: Arc<Mutex<String>>,
    started: i64,
    notifier: Option<Notifier>,
    pub notices: Arc<Mutex<Vec<(String, String)>>>,
}

impl Ctx {
    pub fn new(data: PathBuf) -> Ctx {
        Ctx {
            data,
            cancel: Arc::new(AtomicBool::new(false)),
            busy: Arc::new(AtomicBool::new(false)),
            free: Arc::new(system_free),
            lang: Arc::new(Mutex::new("en".into())),
            started: now_ms(),
            notifier: None,
            notices: Arc::new(Mutex::new(Vec::new())),
        }
    }
    pub fn with_free_space(mut self, bytes: u64) -> Ctx {
        self.free = Arc::new(move |_: &std::path::Path| Ok(bytes));
        self
    }
    pub fn started_at(mut self, ms: i64) -> Ctx {
        self.started = ms;
        self
    }
    pub fn with_notifier(mut self, n: Notifier) -> Ctx {
        self.notifier = Some(n);
        self
    }
    pub fn busy(&self) -> &AtomicBool {
        &self.busy
    }
}

#[tauri::command]
async fn call<R: Runtime>(
    app: AppHandle<R>,
    ctx: State<'_, Ctx>,
    cmd: String,
    args: Option<Value>,
) -> Result<Value, String> {
    let long = LONG.contains(&cmd.as_str());
    if long {
        if ctx.busy.swap(true, Ordering::SeqCst) {
            return Err("another operation is already running".into());
        }
        ctx.cancel.store(false, Ordering::SeqCst);
    }
    let (data, cancel, busy, free) = (
        ctx.data.clone(),
        ctx.cancel.clone(),
        ctx.busy.clone(),
        ctx.free.clone(),
    );
    let args = args.unwrap_or(Value::Null);
    let res = tauri::async_runtime::spawn_blocking(move || {
        let idle = AtomicBool::new(false);
        let r = service::dispatch(
            &data,
            &cmd,
            &args,
            if long { &cancel } else { &idle },
            &*free,
            &mut |p| {
                let _ = app.emit("progress", p);
            },
        );
        if long {
            busy.store(false, Ordering::SeqCst);
        }
        r
    })
    .await;
    if long {
        ctx.busy.store(false, Ordering::SeqCst);
    }
    res.map_err(|e| e.to_string())?
}

#[tauri::command]
fn cancel(ctx: State<Ctx>) {
    ctx.cancel.store(true, Ordering::SeqCst);
}

#[tauri::command]
fn set_language(ctx: State<Ctx>, lang: String) {
    *ctx.lang.lock().unwrap() = if lang == "de" {
        "de".into()
    } else {
        "en".into()
    };
}

#[tauri::command]
fn scheduler_info(ctx: State<Ctx>) -> Value {
    json!({ "started": ctx.started, "running_since_start": true, "tick_ms": tick_ms() })
}

#[tauri::command]
async fn pick_folder<R: Runtime>(app: AppHandle<R>) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    Ok(app
        .dialog()
        .file()
        .blocking_pick_folder()
        .and_then(|p| p.into_path().ok())
        .map(|p| p.display().to_string()))
}

pub fn notice_text(lang: &str, e: &Event) -> (String, String) {
    let de = lang == "de";
    let job = e.job == JobKind::Backup;
    let title = match (e.kind, job, de) {
        (EventKind::Success, true, false) => "Scheduled backup finished",
        (EventKind::Success, true, true) => "Geplante Sicherung abgeschlossen",
        (EventKind::Success, false, false) => "Scheduled verification finished",
        (EventKind::Success, false, true) => "Geplante Prüfung abgeschlossen",
        (EventKind::Failure, true, false) => "Scheduled backup failed",
        (EventKind::Failure, true, true) => "Geplante Sicherung fehlgeschlagen",
        (EventKind::Failure, false, false) => "Scheduled verification failed",
        (EventKind::Failure, false, true) => "Geplante Prüfung fehlgeschlagen",
        (EventKind::Unavailable, _, false) => "Destination unavailable",
        (EventKind::Unavailable, _, true) => "Ziel nicht verfügbar",
        (EventKind::Missed, true, false) => "Scheduled backup missed",
        (EventKind::Missed, true, true) => "Geplante Sicherung verpasst",
        (EventKind::Missed, false, false) => "Scheduled verification missed",
        (EventKind::Missed, false, true) => "Geplante Prüfung verpasst",
        (EventKind::MissedRun, _, false) => "Missed run starts now",
        (EventKind::MissedRun, _, true) => "Verpasster Lauf startet jetzt",
    };
    let detail = match (e.kind, de) {
        (EventKind::Success, false) => "completed".to_string(),
        (EventKind::Success, true) => "abgeschlossen".to_string(),
        (EventKind::Unavailable, false) => format!("{}; retried at the next interval", e.message),
        (EventKind::Unavailable, true) => {
            format!("{}; neuer Versuch beim nächsten Intervall", e.message)
        }
        (EventKind::Missed, false) => {
            "it was due while OpenBackup was closed; it runs again at the next interval".into()
        }
        (EventKind::Missed, true) => {
            "sie war fällig, als OpenBackup geschlossen war; nächster Lauf nach einem Intervall"
                .into()
        }
        (EventKind::MissedRun, false) => {
            "it was due while OpenBackup was closed and runs now".into()
        }
        (EventKind::MissedRun, true) => {
            "sie war fällig, als OpenBackup geschlossen war, und läuft jetzt".into()
        }
        (EventKind::Failure, _) => e.message.clone(),
    };
    (title.to_string(), format!("{}: {detail}", e.name))
}

pub fn scheduler_tick<R: Runtime>(
    app: &AppHandle<R>,
    ctx: &Ctx,
    clock: &dyn Fn() -> i64,
) -> Vec<Event> {
    if ctx.busy.load(Ordering::SeqCst) {
        return Vec::new();
    }
    let mounts = destination::mounts();
    let free = ctx.free.clone();
    let cx = schedule::Ctx {
        data: &ctx.data,
        clock,
        started: ctx.started,
        mounts: &mounts,
        write_probe: &destination::probe_write,
        free: &*free,
    };
    let mut runner = |p: &openbackup_core::profiles::Profile, k: JobKind, _: &schedule::Due| {
        if ctx.busy.swap(true, Ordering::SeqCst) {
            return None;
        }
        ctx.cancel.store(false, Ordering::SeqCst);
        let _ = app.emit(
            "schedule",
            json!({ "phase": "start", "profile": p.id, "name": p.name, "job": k }),
        );
        let mut tick = |pr: &openbackup_core::Progress| {
            let _ = app.emit("progress", pr);
        };
        let mut env = Env {
            cancel: &ctx.cancel,
            free: &*free,
            progress: &mut tick,
        };
        let o = service::scheduled_job(&ctx.data, p, k, &mut env);
        ctx.busy.store(false, Ordering::SeqCst);
        let _ = app.emit(
            "schedule",
            json!({ "phase": "end", "profile": p.id, "job": k, "outcome": o.outcome }),
        );
        Some(o)
    };
    let events = match schedule::tick(&cx, &mut runner) {
        Ok(e) => e,
        Err(e) => {
            let _ = app.emit(
                "schedule",
                json!({ "phase": "error", "message": e.to_string() }),
            );
            return Vec::new();
        }
    };
    let lang = ctx.lang.lock().unwrap().clone();
    for e in events.iter().filter(|e| e.notify) {
        let (title, body) = notice_text(&lang, e);
        if let Some(n) = &ctx.notifier {
            n(&title, &body);
        }
        ctx.notices.lock().unwrap().push((title, body));
    }
    if !events.is_empty() {
        let _ = app.emit("schedule", json!({ "phase": "events", "events": events }));
    }
    events
}

fn tick_ms() -> u64 {
    std::env::var("OPENBACKUP_SCHEDULER_TICK_MS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(30_000u64)
        .max(200)
}

fn start_scheduler<R: Runtime>(app: AppHandle<R>) {
    std::thread::spawn(move || loop {
        let ctx = app.state::<Ctx>();
        scheduler_tick(&app, &ctx, &now_ms);
        std::thread::sleep(Duration::from_millis(tick_ms()));
    });
}

pub fn with_commands<R: Runtime>(b: tauri::Builder<R>) -> tauri::Builder<R> {
    b.invoke_handler(tauri::generate_handler![
        call,
        cancel,
        pick_folder,
        set_language,
        scheduler_info
    ])
}

pub fn run() {
    with_commands(tauri::Builder::default())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .setup(|app| {
            main_window(app)?;
            let data = std::env::var_os("OPENBACKUP_DATA")
                .map(PathBuf::from)
                .unwrap_or(app.path().app_local_data_dir()?);
            let h = app.handle().clone();
            let notifier: Notifier = Arc::new(move |title: &str, body: &str| {
                use tauri_plugin_notification::NotificationExt;
                let _ = h.notification().builder().title(title).body(body).show();
            });
            app.manage(Ctx::new(data).with_notifier(notifier));
            start_scheduler(app.handle().clone());
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running OpenBackup");
}

fn main_window<R: tauri::Runtime>(app: &tauri::App<R>) -> tauri::Result<()> {
    let conf = app
        .config()
        .app
        .windows
        .first()
        .cloned()
        .unwrap_or_default();
    let mut b = tauri::WebviewWindowBuilder::from_config(app.handle(), &conf)?;
    if let Ok(t @ ("system" | "light" | "dark")) = std::env::var("OPENSUITE_THEME").as_deref() {
        b = b.initialization_script(format!("localStorage.setItem('openbackup.theme', '{t}')"));
    }
    #[cfg(windows)]
    if let Ok(args) = std::env::var("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS") {
        let dir = std::env::var_os("WEBVIEW2_USER_DATA_FOLDER")
            .map(std::path::PathBuf::from)
            .or_else(|| {
                args.split_whitespace()
                    .find_map(|a| a.strip_prefix("--user-data-dir="))
                    .map(|d| std::path::PathBuf::from(d.trim_matches('"')))
            });
        if let Some(dir) = dir {
            b = b.data_directory(dir);
        }
        b = b.additional_browser_args(&format!(
            "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection {args}"
        ));
    }
    b.build()?;
    Ok(())
}
