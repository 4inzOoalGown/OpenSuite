use openclean_core::service::{self, Status};
use openclean_core::{Analysis, CleanReport, DiskScan, DiskTree, Level, Options};
use serde_json::json;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager, Runtime, State};

pub struct Ctx {
    pub data: PathBuf,
    cancel: AtomicBool,
    disk: Mutex<Option<Arc<DiskTree>>>,
}

impl Ctx {
    pub fn new(data: PathBuf) -> Ctx {
        Ctx {
            data,
            cancel: AtomicBool::new(false),
            disk: Mutex::new(None),
        }
    }

    fn disk(&self) -> Option<Arc<DiskTree>> {
        let mut d = self.disk.lock().unwrap_or_else(|e| e.into_inner());
        if d.is_none() {
            *d = service::disk_last(&self.data).map(Arc::new);
        }
        d.clone()
    }
}

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

#[tauri::command]
fn get_status(ctx: State<Ctx>) -> Result<Status, String> {
    service::status(&ctx.data).map_err(err)
}

#[tauri::command]
async fn analyze<R: Runtime>(
    app: AppHandle<R>,
    ctx: State<'_, Ctx>,
    options: Options,
) -> Result<Analysis, String> {
    ctx.cancel.store(false, Ordering::Relaxed);
    service::run_analysis(&ctx.data, &options, &ctx.cancel, &mut |phase, n| {
        let _ = app.emit("progress", json!({ "phase": phase, "count": n }));
    })
    .map_err(err)
}

#[tauri::command]
fn cancel(ctx: State<Ctx>) {
    ctx.cancel.store(true, Ordering::Relaxed);
}

#[tauri::command]
async fn clean<R: Runtime>(
    app: AppHandle<R>,
    ctx: State<'_, Ctx>,
    analysis: String,
    items: Vec<u64>,
    confirm: Option<openclean_core::Confirm>,
) -> Result<CleanReport, String> {
    ctx.cancel.store(false, Ordering::Relaxed);
    service::clean(
        &ctx.data,
        &analysis,
        &items,
        &confirm.unwrap_or_default(),
        &ctx.cancel,
        &mut |done, total| {
            let _ = app.emit(
                "progress",
                json!({ "phase": "clean", "count": done, "total": total }),
            );
        },
    )
    .map_err(err)
}

#[tauri::command]
async fn restore(ctx: State<'_, Ctx>, batch: String) -> Result<CleanReport, String> {
    service::restore(&ctx.data, &batch).map_err(err)
}

#[tauri::command]
async fn rollback_restore(ctx: State<'_, Ctx>, batch: String) -> Result<CleanReport, String> {
    service::rollback_restore(&ctx.data, &batch).map_err(err)
}

#[tauri::command(rename_all = "snake_case")]
async fn purge(
    ctx: State<'_, Ctx>,
    batch: String,
    even_if_changed: Option<bool>,
) -> Result<openclean_core::PurgeReport, String> {
    service::purge(&ctx.data, &batch, even_if_changed.unwrap_or(false)).map_err(err)
}

#[tauri::command]
async fn verify(
    ctx: State<'_, Ctx>,
    batch: Option<String>,
) -> Result<openclean_core::VerifyReport, String> {
    service::verify(&ctx.data, batch.as_deref()).map_err(err)
}

#[tauri::command]
fn set_settings(
    ctx: State<Ctx>,
    settings: openclean_core::Settings,
) -> Result<openclean_core::Usage, String> {
    service::set_settings(&ctx.data, &settings).map_err(err)
}

#[tauri::command]
async fn disk_scan<R: Runtime>(
    app: AppHandle<R>,
    ctx: State<'_, Ctx>,
    root: String,
) -> Result<DiskScan, String> {
    ctx.cancel.store(false, Ordering::Relaxed);
    let t = service::disk_scan(&ctx.data, &root, &ctx.cancel, &mut |files, bytes| {
        let _ = app.emit(
            "progress",
            json!({ "phase": "disk", "count": files, "bytes": bytes }),
        );
    })
    .map_err(err)?;
    let scan = t.scan.clone();
    *ctx.disk.lock().unwrap_or_else(|e| e.into_inner()) = Some(Arc::new(t));
    Ok(scan)
}

#[tauri::command]
async fn disk_status(ctx: State<'_, Ctx>) -> Result<Option<DiskScan>, String> {
    Ok(ctx.disk().map(|t| t.scan.clone()))
}

#[tauri::command]
async fn disk_level(ctx: State<'_, Ctx>, scan: String, folder: u32) -> Result<Level, String> {
    service::disk_level(ctx.disk().as_deref(), &scan, folder).map_err(err)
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

#[tauri::command]
fn reveal_path<R: Runtime>(app: AppHandle<R>, ctx: State<Ctx>, path: String) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let known = ctx.disk().is_some_and(|t| t.contains(&path))
        || service::status(&ctx.data)
            .map_err(err)?
            .analysis
            .is_some_and(|a| a.items.iter().any(|i| i.path == path));
    if !known {
        return Err(format!("{path} is not part of the analysis"));
    }
    app.opener()
        .reveal_item_in_dir(PathBuf::from(path))
        .map_err(err)
}

pub fn with_commands<R: Runtime>(b: tauri::Builder<R>) -> tauri::Builder<R> {
    b.invoke_handler(tauri::generate_handler![
        get_status,
        analyze,
        cancel,
        clean,
        restore,
        rollback_restore,
        purge,
        verify,
        set_settings,
        disk_scan,
        disk_status,
        disk_level,
        pick_folder,
        reveal_path
    ])
}

pub fn run() {
    with_commands(tauri::Builder::default())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            main_window(app)?;
            let data = std::env::var_os("OPENCLEAN_DATA")
                .map(PathBuf::from)
                .unwrap_or(app.path().app_local_data_dir()?);
            app.manage(Ctx::new(data));
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running OpenClean");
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
        b = b.initialization_script(format!("localStorage.setItem('openclean.theme', '{t}')"));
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
