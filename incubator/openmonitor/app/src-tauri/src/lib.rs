use openmonitor_core::alerts::{Event, Rule};
use openmonitor_core::procctl::{EndResult, ProcDetails};
use openmonitor_core::procs::ProcSort;
use openmonitor_core::record::RecordStatus;
use openmonitor_core::service::{HistoryInfo, Info, Notifier, NotifyStatus, ProcSnapshot, Service};
use openmonitor_core::stats::Stat;
use openmonitor_core::throttle::{Hidden, ThrottleStatus};
use openmonitor_core::Sample;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Runtime, State, Window, WindowEvent};

pub struct Ctx {
    pub svc: Service,
    close_to_tray: AtomicBool,
}

impl Ctx {
    pub fn new(data: Option<PathBuf>) -> Ctx {
        Ctx {
            svc: Service::new(data),
            close_to_tray: AtomicBool::new(false),
        }
    }
}

impl Default for Ctx {
    fn default() -> Self {
        Ctx::new(None)
    }
}

#[tauri::command(rename_all = "snake_case")]
fn start(ctx: State<Ctx>, interval_ms: u64, gpu: Option<bool>) -> u64 {
    ctx.svc.start(interval_ms, gpu.unwrap_or(true))
}

#[tauri::command]
fn stop(ctx: State<Ctx>) {
    ctx.svc.stop();
}

#[tauri::command]
fn samples(ctx: State<Ctx>, since: i64) -> Vec<Sample> {
    ctx.svc.samples(since)
}

#[tauri::command]
async fn info(ctx: State<'_, Ctx>) -> Result<Info, String> {
    Ok(ctx.svc.info())
}

#[tauri::command]
fn processes(
    ctx: State<Ctx>,
    sort: Option<ProcSort>,
    desc: Option<bool>,
    limit: Option<usize>,
    since: Option<u64>,
) -> ProcSnapshot {
    ctx.svc
        .processes_since(sort.unwrap_or_default(), desc.unwrap_or(true), limit, since)
}

#[tauri::command(rename_all = "snake_case")]
fn set_processes(ctx: State<Ctx>, enabled: bool, interval_ms: Option<u64>) -> ProcSnapshot {
    ctx.svc.set_processes(enabled, interval_ms)
}

#[tauri::command]
async fn process_details(
    ctx: State<'_, Ctx>,
    pid: u32,
    key: Option<String>,
) -> Result<Option<ProcDetails>, String> {
    ctx.svc.process_details(pid, key.as_deref())
}

#[tauri::command]
async fn end_process(
    ctx: State<'_, Ctx>,
    pid: u32,
    key: String,
    force: bool,
) -> Result<EndResult, String> {
    Ok(ctx.svc.end_process(pid, &key, force))
}

#[tauri::command]
fn set_notify(ctx: State<Ctx>, enabled: bool, lang: Option<String>) -> NotifyStatus {
    ctx.svc.set_notify(enabled, lang)
}

#[tauri::command]
fn set_hidden(ctx: State<Ctx>, hidden: bool) -> ThrottleStatus {
    ctx.svc.set_hidden(Hidden::Page, hidden)
}

#[tauri::command]
fn throttle(ctx: State<Ctx>) -> ThrottleStatus {
    ctx.svc.throttle()
}

#[tauri::command]
fn set_history(ctx: State<Ctx>, samples: usize) -> HistoryInfo {
    ctx.svc.set_history(samples)
}

#[tauri::command]
fn history_info(ctx: State<Ctx>) -> HistoryInfo {
    ctx.svc.history_info()
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct TrayLabels {
    pub show: String,
    pub hide: String,
    pub quit: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TrayState {
    pub tray: bool,
    pub close_to_tray: bool,
    pub error: Option<String>,
}

const TRAY: &str = "main";

#[cfg(target_os = "linux")]
fn tray_supported() -> Result<(), String> {
    for name in [
        "libayatana-appindicator3.so.1",
        "libappindicator3.so.1",
        "libayatana-appindicator3.so",
        "libappindicator3.so",
    ] {
        let c = std::ffi::CString::new(name).unwrap();
        let h = unsafe { libc::dlopen(c.as_ptr(), libc::RTLD_LAZY | libc::RTLD_LOCAL) };
        if !h.is_null() {
            unsafe { libc::dlclose(h) };
            return Ok(());
        }
    }
    Err("libayatana-appindicator3 or libappindicator3 is not installed".into())
}

#[cfg(not(target_os = "linux"))]
fn tray_supported() -> Result<(), String> {
    Ok(())
}

pub fn show_main<R: Runtime>(app: &AppHandle<R>) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
    if let Some(ctx) = app.try_state::<Ctx>() {
        ctx.svc.set_hidden(Hidden::Tray, false);
        ctx.svc.set_hidden(Hidden::Minimized, false);
    }
}

pub fn hide_main<R: Runtime>(app: &AppHandle<R>) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.hide();
    }
    if let Some(ctx) = app.try_state::<Ctx>() {
        ctx.svc.set_hidden(Hidden::Tray, true);
    }
}

fn build_tray<R: Runtime>(app: &AppHandle<R>, l: &TrayLabels) -> Result<(), String> {
    tray_supported()?;
    let e = |e: tauri::Error| e.to_string();
    let menu = Menu::with_items(
        app,
        &[
            &MenuItem::with_id(app, "show", &l.show, true, None::<&str>).map_err(e)?,
            &MenuItem::with_id(app, "hide", &l.hide, true, None::<&str>).map_err(e)?,
            &MenuItem::with_id(app, "quit", &l.quit, true, None::<&str>).map_err(e)?,
        ],
    )
    .map_err(e)?;
    let mut b = TrayIconBuilder::with_id(TRAY)
        .tooltip("OpenMonitor")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, ev| match ev.id().as_ref() {
            "show" => show_main(app),
            "hide" => hide_main(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, ev| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = ev
            {
                show_main(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        b = b.icon(icon.clone());
    }
    b.build(app).map(|_| ()).map_err(e)
}

#[tauri::command(rename_all = "snake_case")]
async fn set_tray<R: Runtime>(
    app: AppHandle<R>,
    ctx: State<'_, Ctx>,
    enabled: bool,
    close_to_tray: bool,
    labels: Option<TrayLabels>,
) -> Result<TrayState, String> {
    let had = app.remove_tray_by_id(TRAY).is_some();
    let mut error = None;
    let tray = enabled
        && match build_tray(&app, &labels.unwrap_or_default()) {
            Ok(()) => true,
            Err(e) => {
                error = Some(e);
                false
            }
        };
    let close = tray && close_to_tray;
    ctx.close_to_tray.store(close, Ordering::SeqCst);
    if had && !tray {
        show_main(&app);
    }
    Ok(TrayState {
        tray,
        close_to_tray: close,
        error,
    })
}

pub fn window_event<R: Runtime>(window: &Window<R>, event: &WindowEvent) {
    let Some(ctx) = window.try_state::<Ctx>() else {
        return;
    };
    match event {
        WindowEvent::CloseRequested { api, .. } if ctx.close_to_tray.load(Ordering::SeqCst) => {
            api.prevent_close();
            hide_main(window.app_handle());
        }
        WindowEvent::Resized(_) | WindowEvent::Focused(_) => {
            if let Ok(m) = window.is_minimized() {
                ctx.svc.set_hidden(Hidden::Minimized, m);
            }
        }
        _ => {}
    }
}

#[tauri::command(rename_all = "snake_case")]
fn stats(ctx: State<Ctx>, window_ms: Option<u64>) -> Vec<Stat> {
    ctx.svc.stats(window_ms)
}

#[tauri::command]
fn alerts_get(ctx: State<Ctx>) -> Vec<Rule> {
    ctx.svc.alert_rules()
}

#[tauri::command]
fn alerts_set(ctx: State<Ctx>, rules: Vec<Rule>) -> Result<Vec<Rule>, String> {
    ctx.svc.set_alert_rules(rules)
}

#[tauri::command]
fn alert_events(ctx: State<Ctx>, since: u64) -> Vec<Event> {
    ctx.svc.alert_events(since)
}

#[tauri::command]
fn alerts_clear(ctx: State<Ctx>) {
    ctx.svc.clear_alerts();
}

#[tauri::command(rename_all = "snake_case")]
fn record_start(
    ctx: State<Ctx>,
    path: Option<String>,
    max_mb: Option<u64>,
) -> Result<RecordStatus, String> {
    ctx.svc.record_start(
        path.filter(|p| !p.is_empty()).map(PathBuf::from),
        max_mb.map(|m| m.clamp(1, 100_000) * 1024 * 1024),
    )
}

#[tauri::command]
fn record_stop(ctx: State<Ctx>) -> RecordStatus {
    ctx.svc.record_stop()
}

#[tauri::command]
fn record_status(ctx: State<Ctx>) -> RecordStatus {
    ctx.svc.record_status()
}

#[tauri::command]
fn export_csv(ctx: State<Ctx>) -> String {
    ctx.svc.export_csv()
}

#[tauri::command]
async fn save_csv<R: Runtime>(app: AppHandle<R>) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    let Some(path) = app
        .dialog()
        .file()
        .add_filter("CSV", &["csv"])
        .set_file_name("openmonitor.csv")
        .blocking_save_file()
    else {
        return Ok(None);
    };
    let path = path.into_path().map_err(|e| e.to_string())?;
    app.state::<Ctx>().svc.save_csv(&path).map(Some)
}

pub fn with_commands<R: Runtime>(b: tauri::Builder<R>) -> tauri::Builder<R> {
    b.invoke_handler(tauri::generate_handler![
        start,
        stop,
        samples,
        info,
        processes,
        set_processes,
        process_details,
        end_process,
        set_notify,
        stats,
        set_hidden,
        throttle,
        set_history,
        history_info,
        set_tray,
        alerts_get,
        alerts_set,
        alert_events,
        alerts_clear,
        record_start,
        record_stop,
        record_status,
        export_csv,
        save_csv
    ])
}

#[cfg(target_os = "linux")]
fn webkit_env() {
    if std::env::var_os("WEBKIT_DISABLE_COMPOSITING_MODE").is_none()
        && std::env::var_os("OPENMONITOR_WEBKIT_COMPOSITING").is_none()
    {
        std::env::set_var("WEBKIT_DISABLE_COMPOSITING_MODE", "1");
    }
}

pub fn run() {
    #[cfg(target_os = "linux")]
    webkit_env();
    with_commands(tauri::Builder::default())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .on_window_event(window_event)
        .setup(|app| {
            main_window(app)?;
            let dir = std::env::var_os("OPENMONITOR_DATA")
                .map(std::path::PathBuf::from)
                .or_else(|| app.path().app_data_dir().ok());
            let h = app.handle().clone();
            let notifier: Notifier = Arc::new(move |title: &str, body: &str| {
                use tauri_plugin_notification::NotificationExt;
                let _ = h.notification().builder().title(title).body(body).show();
            });
            let ctx = Ctx::new(dir);
            ctx.svc.set_notifier(notifier);
            app.manage(ctx);
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running OpenMonitor");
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
        b = b.initialization_script(format!("localStorage.setItem('openmonitor.theme', '{t}')"));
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
