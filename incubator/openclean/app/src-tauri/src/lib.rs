use openclean_core::service::{self, Status};
use openclean_core::{Analysis, CleanReport, Options};
use serde_json::json;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Emitter, Manager, Runtime, State};

pub struct Ctx {
    pub data: PathBuf,
    cancel: AtomicBool,
}

impl Ctx {
    pub fn new(data: PathBuf) -> Ctx {
        Ctx {
            data,
            cancel: AtomicBool::new(false),
        }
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
) -> Result<CleanReport, String> {
    ctx.cancel.store(false, Ordering::Relaxed);
    service::clean(
        &ctx.data,
        &analysis,
        &items,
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
async fn purge(ctx: State<'_, Ctx>, batch: String) -> Result<openclean_core::PurgeReport, String> {
    service::purge(&ctx.data, &batch).map_err(err)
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
    let st = service::status(&ctx.data).map_err(err)?;
    let known = st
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
        purge,
        pick_folder,
        reveal_path
    ])
}

pub fn run() {
    with_commands(tauri::Builder::default())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let data = std::env::var_os("OPENCLEAN_DATA")
                .map(PathBuf::from)
                .unwrap_or(app.path().app_local_data_dir()?);
            app.manage(Ctx::new(data));
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running OpenClean");
}
