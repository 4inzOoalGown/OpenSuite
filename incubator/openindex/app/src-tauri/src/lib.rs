use openindex_core::service::{Host, Wait};
use serde_json::{json, Value};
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

fn indexed_path(host: &Host, doc: i64) -> Result<PathBuf, String> {
    let v = host.dispatch("preview", &json!({ "doc": doc }))?;
    v["doc"]["path"]
        .as_str()
        .map(PathBuf::from)
        .ok_or_else(|| "document has no path".to_string())
}

#[tauri::command]
async fn open_document<R: Runtime>(
    app: AppHandle<R>,
    ctx: State<'_, Ctx>,
    doc: i64,
    reveal: bool,
) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let p = indexed_path(&ctx.host, doc)?;
    if reveal {
        app.opener()
            .reveal_item_in_dir(&p)
            .map_err(|e| e.to_string())
    } else {
        app.opener()
            .open_path(p.display().to_string(), None::<&str>)
            .map_err(|e| e.to_string())
    }
}

pub fn with_commands<R: Runtime>(b: tauri::Builder<R>) -> tauri::Builder<R> {
    b.invoke_handler(tauri::generate_handler![call, pick_folder, open_document])
}

pub fn run() {
    with_commands(tauri::Builder::default())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let data = std::env::var_os("OPENINDEX_DATA")
                .map(PathBuf::from)
                .unwrap_or(app.path().app_local_data_dir()?);
            let host = Host::system(data, Wait::Background);
            host.start_watching();
            app.manage(Ctx::new(host));
            main_window(app)?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running OpenIndex");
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
        b = b.initialization_script(format!("localStorage.setItem('openindex.theme', '{t}')"));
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
