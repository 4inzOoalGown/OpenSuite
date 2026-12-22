use opencable_core::service::Host;
use serde_json::Value;
use std::path::PathBuf;
use tauri::{AppHandle, Manager, Runtime, State};

pub struct Ctx {
    pub host: Host,
}

impl Ctx {
    pub fn new(host: Host) -> Ctx {
        Ctx { host }
    }
}

#[tauri::command]
async fn call(ctx: State<'_, Ctx>, cmd: String, args: Option<Value>) -> Result<Value, String> {
    let host = ctx.host.clone();
    let args = args.unwrap_or(Value::Null);
    tauri::async_runtime::spawn_blocking(move || host.dispatch(&cmd, &args))
        .await
        .map_err(|e| e.to_string())?
}

fn filters(kind: &str) -> (&'static str, &'static [&'static str]) {
    match kind {
        "project" => ("OpenCable project", &["json"]),
        "ifc" => ("IFC", &["ifc"]),
        "csv" => ("CSV", &["csv"]),
        "pdf" => ("PDF", &["pdf"]),
        "xlsx" => ("Excel", &["xlsx"]),
        "html" => ("HTML", &["html"]),
        "md" => ("Markdown", &["md"]),
        _ => ("All files", &["*"]),
    }
}

#[tauri::command]
async fn pick_file<R: Runtime>(app: AppHandle<R>, kind: String) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    let (name, ext) = filters(&kind);
    Ok(app
        .dialog()
        .file()
        .add_filter(name, ext)
        .add_filter("All files", &["*"])
        .blocking_pick_file()
        .and_then(|p| p.into_path().ok())
        .map(|p| p.display().to_string()))
}

#[tauri::command]
async fn pick_save<R: Runtime>(
    app: AppHandle<R>,
    kind: String,
    name: String,
) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    let (label, ext) = filters(&kind);
    Ok(app
        .dialog()
        .file()
        .add_filter(label, ext)
        .set_file_name(name)
        .blocking_save_file()
        .and_then(|p| p.into_path().ok())
        .map(|p| p.display().to_string()))
}

pub fn with_commands<R: Runtime>(b: tauri::Builder<R>) -> tauri::Builder<R> {
    b.invoke_handler(tauri::generate_handler![call, pick_file, pick_save])
}

pub fn run() {
    with_commands(tauri::Builder::default())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let data = std::env::var_os("OPENCABLE_DATA")
                .map(PathBuf::from)
                .unwrap_or(app.path().app_local_data_dir()?);
            let host = Host::new(data);
            if let Some(p) = std::env::var_os("OPENCABLE_PROJECT") {
                if let Err(e) = host.open_path(&PathBuf::from(p)) {
                    eprintln!("OpenCable: {e}");
                }
            }
            app.manage(Ctx::new(host));
            main_window(app)?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running OpenCable");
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
        b = b.initialization_script(format!("localStorage.setItem('opencable.theme', '{t}')"));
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
