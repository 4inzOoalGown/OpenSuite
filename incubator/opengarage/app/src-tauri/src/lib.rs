use opengarage_core::service;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tauri::{AppHandle, Manager, Runtime, State};

pub type Opener = dyn Fn(&Path) -> Result<(), String> + Send + Sync;

pub struct Ctx {
    pub data: PathBuf,
    opener: Arc<Opener>,
}

impl Ctx {
    pub fn new(data: PathBuf) -> Ctx {
        Ctx {
            data,
            opener: Arc::new(|p: &Path| {
                open::that_detached(p).map_err(|e| format!("cannot open {}: {e}", p.display()))
            }),
        }
    }
    pub fn with_opener(
        mut self,
        f: impl Fn(&Path) -> Result<(), String> + Send + Sync + 'static,
    ) -> Ctx {
        self.opener = Arc::new(f);
        self
    }
}

fn err(e: opengarage_core::Error) -> String {
    e.to_json()
}

#[tauri::command]
async fn garage(ctx: State<'_, Ctx>, cmd: String, args: Option<Value>) -> Result<Value, String> {
    let data = ctx.data.clone();
    let args = args.unwrap_or_else(|| json!({}));
    tauri::async_runtime::spawn_blocking(move || service::dispatch(&data, &cmd, &args).map_err(err))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn open_document(ctx: State<'_, Ctx>, id: i64) -> Result<Value, String> {
    let p = service::dispatch(&ctx.data, "document_path", &json!({ "id": id })).map_err(err)?;
    let p = PathBuf::from(p.as_str().unwrap_or_default());
    (ctx.opener)(&p)?;
    Ok(json!(p))
}

#[tauri::command]
async fn open_export(ctx: State<'_, Ctx>, path: String) -> Result<Value, String> {
    let root = ctx
        .data
        .join("exports")
        .canonicalize()
        .map_err(|e| e.to_string())?;
    let p = Path::new(&path)
        .canonicalize()
        .map_err(|e| format!("cannot open {path}: {e}"))?;
    if !p.starts_with(&root) || !p.is_file() {
        return Err(json!({ "code": "outside_exports", "msg": "only files in the exports folder can be opened from here", "params": {} }).to_string());
    }
    (ctx.opener)(&p)?;
    Ok(json!(p))
}

#[tauri::command]
fn data_folder(ctx: State<Ctx>) -> Value {
    json!(ctx.data)
}

#[tauri::command]
async fn pick_file<R: Runtime>(app: AppHandle<R>) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    Ok(app
        .dialog()
        .file()
        .blocking_pick_file()
        .and_then(|p| p.into_path().ok())
        .map(|p| p.display().to_string()))
}

#[tauri::command]
async fn pick_backup<R: Runtime>(app: AppHandle<R>) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    Ok(app
        .dialog()
        .file()
        .add_filter("OpenGarage backup", &["zip"])
        .blocking_pick_file()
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

pub fn with_commands<R: Runtime>(b: tauri::Builder<R>) -> tauri::Builder<R> {
    b.invoke_handler(tauri::generate_handler![
        garage,
        open_document,
        open_export,
        data_folder,
        pick_file,
        pick_backup,
        pick_folder,
        pick_save
    ])
}

pub fn run() {
    with_commands(tauri::Builder::default())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            main_window(app)?;
            let data = std::env::var_os("OPENGARAGE_DATA")
                .map(PathBuf::from)
                .unwrap_or(app.path().app_local_data_dir()?);
            app.manage(Ctx::new(data));
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running OpenGarage");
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
        b = b.initialization_script(format!("localStorage.setItem('opengarage.theme', '{t}')"));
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
