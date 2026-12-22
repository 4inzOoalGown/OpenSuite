use openbim_core::service::Host;
use serde_json::{json, Value};
use std::path::PathBuf;
use tauri::{AppHandle, Emitter, Manager, Runtime, State};

pub struct Ctx {
    pub host: Host,
}

impl Ctx {
    pub fn new(host: Host) -> Ctx {
        Ctx { host }
    }
}

#[tauri::command]
async fn call<R: Runtime>(
    app: AppHandle<R>,
    ctx: State<'_, Ctx>,
    cmd: String,
    args: Option<Value>,
) -> Result<Value, String> {
    let host = ctx.host.clone();
    let args = args.unwrap_or(Value::Null);
    tauri::async_runtime::spawn_blocking(move || {
        let c = cmd.clone();
        let r = host.dispatch_with(&cmd, &args, &|stage, f| {
            let _ = app.emit(
                "progress",
                json!({ "cmd": c, "stage": stage, "fraction": f }),
            );
        });
        if r.is_err() {
            let _ = app.emit(
                "progress",
                json!({ "cmd": cmd, "stage": "done", "fraction": 1.0 }),
            );
        }
        r
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn pick_file<R: Runtime>(
    app: AppHandle<R>,
    kind: String,
    save: Option<bool>,
) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    let d = app.dialog().file();
    let d = match kind.as_str() {
        "ifc" => d.add_filter("IFC", &["ifc"]),
        "bcf" => d.add_filter("BCF", &["bcf", "bcfzip"]),
        "csv" => d.add_filter("CSV", &["csv"]),
        "xlsx" => d.add_filter("Excel", &["xlsx"]),
        _ => d,
    };
    let d = d.add_filter("All files", &["*"]);
    let p = if save.unwrap_or(false) {
        d.blocking_save_file()
    } else {
        d.blocking_pick_file()
    };
    Ok(p.and_then(|p| p.into_path().ok())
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
    b.invoke_handler(tauri::generate_handler![call, pick_file, pick_folder])
}

pub fn run() {
    with_commands(tauri::Builder::default())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let data = std::env::var_os("OPENBIM_DATA")
                .map(PathBuf::from)
                .unwrap_or(app.path().app_local_data_dir()?);
            app.manage(Ctx::new(Host::new(data)));
            main_window(app)?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running OpenBIM");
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
        b = b.initialization_script(format!("localStorage.setItem('openbim.theme', '{t}')"));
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
