use openbench_core::service::{self, Env};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, Runtime, State};

pub struct Ctx {
    env: Arc<Env>,
    cancel: Arc<AtomicBool>,
    busy: Arc<AtomicBool>,
}

impl Ctx {
    pub fn new(data: PathBuf) -> Ctx {
        Ctx::with_env(Env::new(data))
    }
    pub fn with_env(env: Env) -> Ctx {
        Ctx {
            env: Arc::new(env),
            cancel: Arc::new(AtomicBool::new(false)),
            busy: Arc::new(AtomicBool::new(false)),
        }
    }
}

fn call(ctx: &Ctx, cmd: &str, args: Value) -> Result<Value, String> {
    service::dispatch(&ctx.env, cmd, &args, &AtomicBool::new(false), &mut |_| {})
}

#[tauri::command]
fn defaults() -> Value {
    service::defaults()
}

#[tauri::command]
fn methodology(ctx: State<Ctx>) -> Result<Value, String> {
    call(&ctx, "methodology", json!({}))
}

#[tauri::command]
async fn system_info(ctx: State<'_, Ctx>, folder: Option<String>) -> Result<Value, String> {
    call(&ctx, "system_info", json!({ "folder": folder }))
}

#[tauri::command]
async fn check_folder(
    ctx: State<'_, Ctx>,
    path: String,
    direct: Option<bool>,
) -> Result<Value, String> {
    call(
        &ctx,
        "check_folder",
        json!({ "path": path, "direct": direct }),
    )
}

#[tauri::command]
async fn run<R: Runtime>(
    app: AppHandle<R>,
    ctx: State<'_, Ctx>,
    config: Value,
    label: Option<String>,
) -> Result<Value, String> {
    if ctx.busy.swap(true, Ordering::SeqCst) {
        return Err("a benchmark is already running".into());
    }
    ctx.cancel.store(false, Ordering::SeqCst);
    let (env, cancel, busy) = (ctx.env.clone(), ctx.cancel.clone(), ctx.busy.clone());
    let args = json!({ "config": config, "label": label });
    let res = tauri::async_runtime::spawn_blocking(move || {
        let r = service::dispatch(&env, "run", &args, &cancel, &mut |p| {
            let _ = app.emit("progress", p);
        });
        busy.store(false, Ordering::SeqCst);
        r
    })
    .await;
    ctx.busy.store(false, Ordering::SeqCst);
    res.map_err(|e| e.to_string())?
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
fn delete_run(ctx: State<Ctx>, id: String) -> Result<Value, String> {
    call(&ctx, "delete_run", json!({ "id": id }))
}

#[tauri::command]
fn set_label(ctx: State<Ctx>, id: String, label: Option<String>) -> Result<Value, String> {
    call(&ctx, "set_label", json!({ "id": id, "label": label }))
}

#[tauri::command]
fn compare(ctx: State<Ctx>, base: Value, other: Value) -> Result<Value, String> {
    call(&ctx, "compare", json!({ "base": base, "other": other }))
}

#[tauri::command]
async fn then_now(ctx: State<'_, Ctx>, id: Option<String>) -> Result<Value, String> {
    call(&ctx, "then_now", json!({ "id": id }))
}

#[tauri::command]
fn set_reference(ctx: State<Ctx>, id: String, on: bool) -> Result<Value, String> {
    call(&ctx, "set_reference", json!({ "id": id, "on": on }))
}

#[tauri::command]
fn export(
    ctx: State<Ctx>,
    ids: Vec<String>,
    format: String,
    path: Option<String>,
) -> Result<Value, String> {
    call(
        &ctx,
        "export",
        json!({ "ids": ids, "format": format, "path": path }),
    )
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
async fn pick_save<R: Runtime>(
    app: AppHandle<R>,
    name: String,
    format: String,
) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    let label = if format == "csv" { "CSV" } else { "JSON" };
    Ok(app
        .dialog()
        .file()
        .set_file_name(&name)
        .add_filter(label, &[format.as_str()])
        .blocking_save_file()
        .and_then(|p| p.into_path().ok())
        .map(|p| p.display().to_string()))
}

pub fn with_commands<R: Runtime>(b: tauri::Builder<R>) -> tauri::Builder<R> {
    b.invoke_handler(tauri::generate_handler![
        defaults,
        methodology,
        system_info,
        check_folder,
        run,
        cancel,
        history,
        load_run,
        delete_run,
        set_label,
        compare,
        then_now,
        set_reference,
        export,
        pick_folder,
        pick_save
    ])
}

pub fn launch() {
    with_commands(tauri::Builder::default())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            main_window(app)?;
            let data = std::env::var_os("OPENBENCH_DATA")
                .map(PathBuf::from)
                .unwrap_or(app.path().app_local_data_dir()?);
            let fake = std::env::var("OPENBENCH_FAKE_TEMP_C")
                .ok()
                .and_then(|v| v.parse::<f32>().ok());
            app.manage(Ctx::with_env(Env::new(data).with_temp(fake)));
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running OpenBench");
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
        b = b.initialization_script(format!("localStorage.setItem('openbench.theme', '{t}')"));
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
