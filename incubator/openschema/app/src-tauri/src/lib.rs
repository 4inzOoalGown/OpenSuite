use openschema_core::service;
use serde_json::Value;
use tauri::Manager;

#[tauri::command]
async fn call(cmd: String, args: Option<Value>) -> Result<Value, String> {
    let args = args.unwrap_or(Value::Null);
    tauri::async_runtime::spawn_blocking(move || service::dispatch(&cmd, &args))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn pick_file<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
    kind: String,
    save: Option<bool>,
) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    let d = app.dialog().file();
    let d = match kind.as_str() {
        "project" => d.add_filter("OpenSchema", &["oschema"]),
        "pdf" => d.add_filter("PDF", &["pdf"]),
        "csv" => d.add_filter("CSV", &["csv"]),
        "block" => d.add_filter("OpenSchema", &["osblock"]),
        _ => d,
    };
    let d = d.add_filter("All files", &["*"]);
    let r = if save.unwrap_or(false) {
        d.blocking_save_file()
    } else {
        d.blocking_pick_file()
    };
    Ok(r.and_then(|p| p.into_path().ok())
        .map(|p| p.display().to_string()))
}

#[tauri::command]
async fn pick_folder<R: tauri::Runtime>(
    app: tauri::AppHandle<R>,
) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    Ok(app
        .dialog()
        .file()
        .blocking_pick_folder()
        .and_then(|p| p.into_path().ok())
        .map(|p| p.display().to_string()))
}

pub fn with_commands<R: tauri::Runtime>(b: tauri::Builder<R>) -> tauri::Builder<R> {
    b.invoke_handler(tauri::generate_handler![call, pick_file, pick_folder])
}

pub fn run() {
    with_commands(tauri::Builder::default())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            if let Ok(dir) = app.path().app_local_data_dir() {
                openschema_core::blocks::set_data_dir(dir);
            }
            main_window(app)?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running OpenSchema");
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
        b = b.initialization_script(format!("localStorage.setItem('openschema.theme', '{t}')"));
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
