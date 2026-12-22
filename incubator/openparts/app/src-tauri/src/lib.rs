use openparts_core::service;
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

#[tauri::command]
async fn open_attachment(ctx: State<'_, Ctx>, id: i64) -> Result<Value, String> {
    let data = ctx.data.clone();
    let p = tauri::async_runtime::spawn_blocking(move || {
        service::dispatch(&data, "attachment_path", &json!({ "id": id }))
    })
    .await
    .map_err(|e| e.to_string())??;
    let p = PathBuf::from(p.as_str().unwrap_or_default());
    (ctx.opener)(&p)?;
    Ok(json!(p))
}

#[tauri::command]
async fn call(ctx: State<'_, Ctx>, cmd: String, args: Option<Value>) -> Result<Value, String> {
    let data = ctx.data.clone();
    let args = args.unwrap_or(Value::Null);
    tauri::async_runtime::spawn_blocking(move || service::dispatch(&data, &cmd, &args))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn pick_file<R: Runtime>(app: AppHandle<R>, kind: String) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    let d = app.dialog().file();
    let d = match kind.as_str() {
        "csv" => d.add_filter("CSV", &["csv", "txt"]),
        "backup" => d.add_filter("OpenParts backup", &["sqlite", "db"]),
        "attachment" => d.add_filter(
            "Datasheets and images",
            &["pdf", "png", "jpg", "jpeg", "webp", "gif", "svg", "txt"],
        ),
        _ => d,
    };
    Ok(d.add_filter("All files", &["*"])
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

pub fn with_commands<R: Runtime>(b: tauri::Builder<R>) -> tauri::Builder<R> {
    b.invoke_handler(tauri::generate_handler![
        call,
        pick_file,
        pick_folder,
        open_attachment
    ])
}

pub fn run() {
    with_commands(tauri::Builder::default())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let data = std::env::var_os("OPENPARTS_DATA")
                .map(PathBuf::from)
                .unwrap_or(app.path().app_local_data_dir()?);
            app.manage(Ctx::new(data));
            main_window(app)?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running OpenParts");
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
        b = b.initialization_script(format!("localStorage.setItem('openparts.theme', '{t}')"));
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
