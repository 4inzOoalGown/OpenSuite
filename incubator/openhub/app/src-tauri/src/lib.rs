use openhub_core::hub::Launched;
use openhub_core::service::{self, InstallResult, Settings, SetupArgs, Status, UseTufArgs};
use openhub_core::HistoryEntry;
use serde::Serialize;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Emitter, Manager, Runtime, State};

pub struct Ctx {
    pub root: PathBuf,
    pub cancel: AtomicBool,
}

impl Ctx {
    pub fn new(root: PathBuf) -> Ctx {
        Ctx {
            root,
            cancel: AtomicBool::new(false),
        }
    }
}

#[derive(Clone, Serialize)]
pub struct Progress {
    pub id: String,
    pub done: u64,
    pub total: u64,
}

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

#[tauri::command]
fn get_status(ctx: State<Ctx>) -> Status {
    service::status(&ctx.root)
}

#[tauri::command]
fn setup_hub(ctx: State<Ctx>, args: SetupArgs) -> Result<Status, String> {
    service::setup(&ctx.root, args).map_err(err)
}

#[tauri::command]
async fn refresh(ctx: State<'_, Ctx>) -> Result<Status, String> {
    service::refresh(&ctx.root).map_err(err)
}

#[tauri::command]
async fn install<R: Runtime>(
    app: AppHandle<R>,
    ctx: State<'_, Ctx>,
    id: String,
    version: Option<String>,
) -> Result<InstallResult, String> {
    ctx.cancel.store(false, Ordering::Relaxed);
    let mut last = 0u64;
    service::install(
        &ctx.root,
        &id,
        version.as_deref(),
        &ctx.cancel,
        |done, total| {
            if done == total || done < last || done - last >= 256 * 1024 {
                last = done;
                let _ = app.emit(
                    "progress",
                    Progress {
                        id: id.clone(),
                        done,
                        total,
                    },
                );
            }
        },
    )
    .map_err(err)
}

#[tauri::command]
fn cancel(ctx: State<Ctx>) {
    ctx.cancel.store(true, Ordering::Relaxed);
}

#[tauri::command]
async fn rollback(ctx: State<'_, Ctx>, id: String) -> Result<String, String> {
    service::rollback(&ctx.root, &id).map_err(err)
}

#[tauri::command]
async fn uninstall(ctx: State<'_, Ctx>, id: String) -> Result<(), String> {
    service::uninstall(&ctx.root, &id).map_err(err)
}

#[tauri::command]
async fn launch(ctx: State<'_, Ctx>, id: String) -> Result<Launched, String> {
    service::launch(&ctx.root, &id).map_err(err)
}

#[tauri::command]
async fn use_tuf(ctx: State<'_, Ctx>, args: UseTufArgs) -> Result<Status, String> {
    service::use_tuf(&ctx.root, args).map_err(err)
}

#[tauri::command]
fn history(ctx: State<Ctx>) -> Result<Vec<HistoryEntry>, String> {
    service::history(&ctx.root).map_err(err)
}

#[tauri::command]
fn configure(ctx: State<Ctx>, settings: Settings) -> Result<Status, String> {
    service::configure(&ctx.root, settings).map_err(err)
}

pub fn with_commands<R: Runtime>(b: tauri::Builder<R>) -> tauri::Builder<R> {
    b.invoke_handler(tauri::generate_handler![
        get_status, setup_hub, refresh, install, cancel, rollback, uninstall, launch, history,
        configure, use_tuf
    ])
}

fn data_root<R: Runtime>(app: &tauri::App<R>) -> PathBuf {
    if let Ok(p) = std::env::var("OPENHUB_HOME") {
        return PathBuf::from(p);
    }
    if let Some(dir) = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(|p| p.to_path_buf()))
    {
        if dir.join("portable").exists() {
            return dir.join("OpenHub-Data");
        }
    }
    app.path()
        .app_data_dir()
        .unwrap_or_else(|_| PathBuf::from("OpenHub-Data"))
}

pub fn run() {
    with_commands(tauri::Builder::default())
        .setup(|app| {
            main_window(app)?;
            let root = data_root(app);
            app.manage(Ctx::new(root));
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running OpenHub");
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
