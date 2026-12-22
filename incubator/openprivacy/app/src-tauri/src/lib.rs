use openprivacy_core::service;
use serde_json::{json, Value};
use std::path::PathBuf;
use tauri::{AppHandle, Manager, Runtime, State};

pub struct Ctx {
    pub data: PathBuf,
}

impl Ctx {
    pub fn new(data: PathBuf) -> Ctx {
        Ctx { data }
    }
}

#[tauri::command]
async fn privacy(ctx: State<'_, Ctx>, cmd: String, args: Option<Value>) -> Result<Value, String> {
    let data = ctx.data.clone();
    let args = args.unwrap_or_else(|| json!({}));
    tauri::async_runtime::spawn_blocking(move || service::dispatch(&data, &cmd, &args))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn pick_save<R: Runtime>(
    app: AppHandle<R>,
    name: String,
    ext: String,
) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    Ok(app
        .dialog()
        .file()
        .set_file_name(&name)
        .add_filter(ext.to_uppercase(), &[ext.as_str()])
        .blocking_save_file()
        .and_then(|p| p.into_path().ok())
        .map(|p| p.display().to_string()))
}

#[tauri::command]
async fn pick_fixture<R: Runtime>(app: AppHandle<R>) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    Ok(app
        .dialog()
        .file()
        .add_filter("JSON", &["json"])
        .blocking_pick_file()
        .and_then(|p| p.into_path().ok())
        .map(|p| p.display().to_string()))
}

pub fn with_commands<R: Runtime>(b: tauri::Builder<R>) -> tauri::Builder<R> {
    b.invoke_handler(tauri::generate_handler![privacy, pick_save, pick_fixture])
}

pub fn run() {
    with_commands(tauri::Builder::default())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            main_window(app)?;
            let data = std::env::var_os("OPENPRIVACY_DATA")
                .map(PathBuf::from)
                .unwrap_or(app.path().app_local_data_dir()?);
            app.manage(Ctx::new(data));
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running OpenPrivacy");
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
        b = b.initialization_script(format!("localStorage.setItem('openprivacy.theme', '{t}')"));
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
