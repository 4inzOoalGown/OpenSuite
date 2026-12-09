use openmonitor_core::alerts::{Event, Rule};
use openmonitor_core::procs::ProcSort;
use openmonitor_core::record::RecordStatus;
use openmonitor_core::service::{Info, ProcSnapshot, Service};
use openmonitor_core::stats::Stat;
use openmonitor_core::Sample;
use std::path::PathBuf;
use tauri::{AppHandle, Manager, Runtime, State};

pub struct Ctx(pub Service);

impl Ctx {
    pub fn new(data: Option<PathBuf>) -> Ctx {
        Ctx(Service::new(data))
    }
}

impl Default for Ctx {
    fn default() -> Self {
        Ctx::new(None)
    }
}

#[tauri::command(rename_all = "snake_case")]
fn start(ctx: State<Ctx>, interval_ms: u64, gpu: Option<bool>) -> u64 {
    ctx.0.start(interval_ms, gpu.unwrap_or(true))
}

#[tauri::command]
fn stop(ctx: State<Ctx>) {
    ctx.0.stop();
}

#[tauri::command]
fn samples(ctx: State<Ctx>, since: i64) -> Vec<Sample> {
    ctx.0.samples(since)
}

#[tauri::command]
async fn info(ctx: State<'_, Ctx>) -> Result<Info, String> {
    Ok(ctx.0.info())
}

#[tauri::command]
fn processes(
    ctx: State<Ctx>,
    sort: Option<ProcSort>,
    desc: Option<bool>,
    limit: Option<usize>,
) -> ProcSnapshot {
    ctx.0
        .processes(sort.unwrap_or_default(), desc.unwrap_or(true), limit)
}

#[tauri::command(rename_all = "snake_case")]
fn set_processes(ctx: State<Ctx>, enabled: bool, interval_ms: Option<u64>) -> ProcSnapshot {
    ctx.0.set_processes(enabled, interval_ms)
}

#[tauri::command(rename_all = "snake_case")]
fn stats(ctx: State<Ctx>, window_ms: Option<u64>) -> Vec<Stat> {
    ctx.0.stats(window_ms)
}

#[tauri::command]
fn alerts_get(ctx: State<Ctx>) -> Vec<Rule> {
    ctx.0.alert_rules()
}

#[tauri::command]
fn alerts_set(ctx: State<Ctx>, rules: Vec<Rule>) -> Result<Vec<Rule>, String> {
    ctx.0.set_alert_rules(rules)
}

#[tauri::command]
fn alert_events(ctx: State<Ctx>, since: u64) -> Vec<Event> {
    ctx.0.alert_events(since)
}

#[tauri::command]
fn alerts_clear(ctx: State<Ctx>) {
    ctx.0.clear_alerts();
}

#[tauri::command(rename_all = "snake_case")]
fn record_start(
    ctx: State<Ctx>,
    path: Option<String>,
    max_mb: Option<u64>,
) -> Result<RecordStatus, String> {
    ctx.0.record_start(
        path.filter(|p| !p.is_empty()).map(PathBuf::from),
        max_mb.map(|m| m.clamp(1, 100_000) * 1024 * 1024),
    )
}

#[tauri::command]
fn record_stop(ctx: State<Ctx>) -> RecordStatus {
    ctx.0.record_stop()
}

#[tauri::command]
fn record_status(ctx: State<Ctx>) -> RecordStatus {
    ctx.0.record_status()
}

#[tauri::command]
fn export_csv(ctx: State<Ctx>) -> String {
    ctx.0.export_csv()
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
    app.state::<Ctx>().0.save_csv(&path).map(Some)
}

pub fn with_commands<R: Runtime>(b: tauri::Builder<R>) -> tauri::Builder<R> {
    b.invoke_handler(tauri::generate_handler![
        start,
        stop,
        samples,
        info,
        processes,
        set_processes,
        stats,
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

pub fn run() {
    with_commands(tauri::Builder::default())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            main_window(app)?;
            let dir = std::env::var_os("OPENMONITOR_DATA")
                .map(std::path::PathBuf::from)
                .or_else(|| app.path().app_data_dir().ok());
            app.manage(Ctx::new(dir));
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
    #[allow(unused_mut)]
    let mut b = tauri::WebviewWindowBuilder::from_config(app.handle(), &conf)?;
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
