use openrecover_core::output::{system_free, FreeSpace};
use openrecover_core::service;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, Runtime, State};

pub struct Ctx {
    pub data: PathBuf,
    cancel: Arc<AtomicBool>,
    busy: Arc<AtomicBool>,
    free: Arc<FreeSpace>,
}

impl Ctx {
    pub fn new(data: PathBuf) -> Ctx {
        Ctx {
            data,
            cancel: Arc::new(AtomicBool::new(false)),
            busy: Arc::new(AtomicBool::new(false)),
            free: Arc::new(system_free),
        }
    }
    pub fn with_free_space(mut self, bytes: u64) -> Ctx {
        self.free = Arc::new(move |_: &std::path::Path| Ok(bytes));
        self
    }
}

fn call(ctx: &Ctx, cmd: &str, args: Value) -> Result<Value, String> {
    service::dispatch(
        &ctx.data,
        cmd,
        &args,
        &AtomicBool::new(false),
        &*ctx.free,
        &mut |_| {},
    )
}

#[tauri::command]
fn defaults() -> Value {
    service::defaults()
}

#[tauri::command]
fn check_source(ctx: State<Ctx>, path: String) -> Result<Value, String> {
    call(&ctx, "check_source", json!({ "path": path }))
}

#[tauri::command]
fn check_output(ctx: State<Ctx>, path: String, source: Option<String>) -> Result<Value, String> {
    call(
        &ctx,
        "check_output",
        json!({ "path": path, "source": source }),
    )
}

async fn job<R: Runtime>(
    app: AppHandle<R>,
    ctx: &Ctx,
    cmd: &'static str,
    args: Value,
    event: &'static str,
) -> Result<Value, String> {
    if ctx.busy.swap(true, Ordering::SeqCst) {
        return Err("a recovery is already running".into());
    }
    ctx.cancel.store(false, Ordering::SeqCst);
    let (data, cancel, busy, free) = (
        ctx.data.clone(),
        ctx.cancel.clone(),
        ctx.busy.clone(),
        ctx.free.clone(),
    );
    let res = tauri::async_runtime::spawn_blocking(move || {
        let r = service::dispatch(&data, cmd, &args, &cancel, &*free, &mut |p| {
            let _ = app.emit(event, p);
        });
        busy.store(false, Ordering::SeqCst);
        r
    })
    .await;
    ctx.busy.store(false, Ordering::SeqCst);
    res.map_err(|e| e.to_string())?
}

#[tauri::command]
async fn recover<R: Runtime>(
    app: AppHandle<R>,
    ctx: State<'_, Ctx>,
    source: String,
    output: String,
    kinds: Value,
    caps: Option<Value>,
) -> Result<Value, String> {
    let args = json!({ "source": source, "output": output, "kinds": kinds, "caps": caps });
    job(app, &ctx, "recover", args, "progress").await
}

#[tauri::command]
async fn scan<R: Runtime>(
    app: AppHandle<R>,
    ctx: State<'_, Ctx>,
    source: String,
    kinds: Value,
    caps: Option<Value>,
) -> Result<Value, String> {
    let args = json!({ "source": source, "kinds": kinds, "caps": caps });
    job(app, &ctx, "scan", args, "progress").await
}

#[tauri::command(rename_all = "snake_case")]
#[allow(clippy::too_many_arguments)]
async fn recover_selected<R: Runtime>(
    app: AppHandle<R>,
    ctx: State<'_, Ctx>,
    source: String,
    output: String,
    kinds: Value,
    caps: Option<Value>,
    items: Value,
    by_type: bool,
) -> Result<Value, String> {
    let args = json!({ "source": source, "output": output, "kinds": kinds, "caps": caps, "items": items, "by_type": by_type });
    job(app, &ctx, "recover_selected", args, "progress").await
}

#[tauri::command]
async fn preview_file(
    ctx: State<'_, Ctx>,
    source: String,
    offset: Option<u64>,
    length: Option<u64>,
    partition: Option<u32>,
    id: Option<u64>,
) -> Result<Value, String> {
    let args = json!({ "source": source, "offset": offset, "length": length, "partition": partition, "id": id });
    let data = ctx.data.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let no = AtomicBool::new(false);
        service::dispatch(&data, "preview_file", &args, &no, &system_free, &mut |_| {})
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn fs_analyze<R: Runtime>(
    app: AppHandle<R>,
    ctx: State<'_, Ctx>,
    source: String,
) -> Result<Value, String> {
    job(
        app,
        &ctx,
        "fs_analyze",
        json!({ "source": source }),
        "fs_progress",
    )
    .await
}

#[tauri::command(rename_all = "snake_case")]
async fn fs_recover<R: Runtime>(
    app: AppHandle<R>,
    ctx: State<'_, Ctx>,
    source: String,
    output: String,
    partition: u32,
    ids: Vec<u64>,
    by_type: Option<bool>,
) -> Result<Value, String> {
    let args = json!({ "source": source, "output": output, "partition": partition, "ids": ids, "by_type": by_type });
    job(app, &ctx, "fs_recover", args, "fs_progress").await
}

#[tauri::command]
async fn fs_preview(
    ctx: State<'_, Ctx>,
    source: String,
    partition: u32,
    id: u64,
) -> Result<Value, String> {
    call(
        &ctx,
        "fs_preview",
        json!({ "source": source, "partition": partition, "id": id }),
    )
}

#[tauri::command]
async fn image_create<R: Runtime>(
    app: AppHandle<R>,
    ctx: State<'_, Ctx>,
    source: String,
    destination: String,
    resume: Option<bool>,
) -> Result<Value, String> {
    let args =
        json!({ "source": source, "destination": destination, "resume": resume.unwrap_or(false) });
    job(app, &ctx, "image_create", args, "image_progress").await
}

#[tauri::command]
fn image_status(ctx: State<Ctx>, destination: String) -> Result<Value, String> {
    call(&ctx, "image_status", json!({ "destination": destination }))
}

#[tauri::command]
fn image_source(ctx: State<Ctx>, source: String) -> Result<Value, String> {
    call(&ctx, "image_source", json!({ "source": source }))
}

#[tauri::command]
fn cancel(ctx: State<Ctx>) {
    ctx.cancel.store(true, Ordering::SeqCst);
}

#[tauri::command]
fn history(ctx: State<Ctx>) -> Result<Value, String> {
    call(&ctx, "history", json!({}))
}

#[tauri::command]
fn load_run(ctx: State<Ctx>, id: String) -> Result<Value, String> {
    call(&ctx, "load_run", json!({ "id": id }))
}

#[tauri::command]
async fn preview(ctx: State<'_, Ctx>, id: String, offset: u64) -> Result<Value, String> {
    call(&ctx, "preview", json!({ "id": id, "offset": offset }))
}

#[tauri::command]
async fn thumbnail(ctx: State<'_, Ctx>, id: String, offset: u64) -> Result<Value, String> {
    call(&ctx, "thumbnail", json!({ "id": id, "offset": offset }))
}

#[tauri::command]
async fn pick_image<R: Runtime>(app: AppHandle<R>) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    Ok(app
        .dialog()
        .file()
        .add_filter(
            "Disk image",
            &["img", "dd", "raw", "bin", "iso", "dmg", "vhd"],
        )
        .add_filter("All files", &["*"])
        .blocking_pick_file()
        .and_then(|p| p.into_path().ok())
        .map(|p| p.display().to_string()))
}

#[tauri::command]
async fn pick_save<R: Runtime>(app: AppHandle<R>) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    Ok(app
        .dialog()
        .file()
        .add_filter("Disk image", &["img"])
        .set_file_name("image.img")
        .blocking_save_file()
        .and_then(|p| p.into_path().ok())
        .map(|p| p.display().to_string()))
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

pub fn with_commands<R: Runtime>(b: tauri::Builder<R>) -> tauri::Builder<R> {
    b.invoke_handler(tauri::generate_handler![
        defaults,
        check_source,
        check_output,
        recover,
        scan,
        recover_selected,
        preview_file,
        cancel,
        history,
        load_run,
        preview,
        thumbnail,
        fs_analyze,
        fs_recover,
        fs_preview,
        image_create,
        image_status,
        image_source,
        pick_image,
        pick_save,
        pick_folder
    ])
}

pub fn run() {
    with_commands(tauri::Builder::default())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            main_window(app)?;
            let data = std::env::var_os("OPENRECOVER_DATA")
                .map(PathBuf::from)
                .unwrap_or(app.path().app_local_data_dir()?);
            app.manage(Ctx::new(data));
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running OpenRecover");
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
        b = b.initialization_script(format!("localStorage.setItem('openrecover.theme', '{t}')"));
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
