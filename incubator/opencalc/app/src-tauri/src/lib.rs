use opencalc_core::service;
use serde_json::Value;
use std::path::PathBuf;
use tauri::{AppHandle, Manager, Runtime, State};

pub struct Ctx {
    pub data: PathBuf,
    pub documents: Option<PathBuf>,
}

impl Ctx {
    pub fn new(data: PathBuf) -> Ctx {
        Ctx {
            data,
            documents: None,
        }
    }
}

pub const COMMANDS: &[&str] = &[
    "catalog",
    "calculate",
    "projects",
    "project_create",
    "project_get",
    "project_update",
    "project_duplicate",
    "project_delete",
    "entry_save",
    "entry_duplicate",
    "entry_delete",
    "sweep",
    "compare",
    "comparison_save",
    "comparison_delete",
    "export_csv",
    "export_pdf",
];

#[tauri::command]
async fn call(ctx: State<'_, Ctx>, cmd: String, args: Option<Value>) -> Result<Value, String> {
    if !COMMANDS.contains(&cmd.as_str()) {
        return Err(format!("unknown command {cmd}"));
    }
    let args = args.unwrap_or(Value::Object(Default::default()));
    let data = ctx.data.clone();
    tauri::async_runtime::spawn_blocking(move || service::dispatch(&data, &cmd, &args))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
fn export_dir(ctx: State<Ctx>) -> Option<String> {
    ctx.documents.as_ref().map(|d| d.display().to_string())
}

async fn pick<R: Runtime>(
    app: AppHandle<R>,
    kind: (&str, &str),
    name: String,
    dir: Option<String>,
) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    let mut d = app
        .dialog()
        .file()
        .add_filter(kind.0, &[kind.1])
        .set_file_name(&name);
    if let Some(dir) = dir.filter(|d| !d.is_empty()) {
        d = d.set_directory(dir);
    }
    Ok(d.blocking_save_file()
        .and_then(|p| p.into_path().ok())
        .map(|p| p.display().to_string()))
}

#[tauri::command]
async fn pick_pdf<R: Runtime>(
    app: AppHandle<R>,
    name: String,
    dir: Option<String>,
) -> Result<Option<String>, String> {
    pick(app, ("PDF", "pdf"), name, dir).await
}

#[tauri::command]
async fn pick_csv<R: Runtime>(
    app: AppHandle<R>,
    name: String,
    dir: Option<String>,
) -> Result<Option<String>, String> {
    pick(app, ("CSV", "csv"), name, dir).await
}

pub fn with_commands<R: Runtime>(b: tauri::Builder<R>) -> tauri::Builder<R> {
    b.invoke_handler(tauri::generate_handler![
        call, export_dir, pick_pdf, pick_csv
    ])
}

pub fn run() {
    with_commands(tauri::Builder::default())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            main_window(app)?;
            let data = std::env::var_os("OPENCALC_DATA")
                .map(PathBuf::from)
                .unwrap_or(app.path().app_local_data_dir()?);
            let documents = std::env::var_os("OPENCALC_EXPORT_DIR")
                .map(PathBuf::from)
                .or_else(|| app.path().document_dir().ok());
            app.manage(Ctx { data, documents });
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running OpenCalc");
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
        b = b.initialization_script(format!("localStorage.setItem('opencalc.theme', '{t}')"));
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
