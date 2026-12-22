use openprint_core::service::Host;
use serde_json::Value;
use std::path::PathBuf;
use std::sync::Arc;
use tauri::{AppHandle, Manager, Runtime, State};

pub type Notifier = Arc<dyn Fn(&str, &str) + Send + Sync>;

pub struct Ctx {
    pub host: Host,
    pub notifier: Option<Notifier>,
}

impl Ctx {
    pub fn new(host: Host) -> Ctx {
        Ctx {
            host,
            notifier: None,
        }
    }
    pub fn with_notifier(mut self, n: Notifier) -> Ctx {
        self.notifier = Some(n);
        self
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
fn notify(ctx: State<'_, Ctx>, title: String, body: String) -> bool {
    match &ctx.notifier {
        Some(n) => {
            n(&title, &body);
            true
        }
        None => false,
    }
}

#[tauri::command]
async fn pick_file<R: Runtime>(app: AppHandle<R>) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    Ok(app
        .dialog()
        .file()
        .add_filter("G-code", &["gcode", "gco", "g"])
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
        notify,
        pick_file,
        pick_folder
    ])
}

pub fn run() {
    with_commands(tauri::Builder::default())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .setup(|app| {
            let data = std::env::var_os("OPENPRINT_DATA")
                .map(PathBuf::from)
                .unwrap_or(app.path().app_local_data_dir()?);
            let h = app.handle().clone();
            let notifier: Notifier = Arc::new(move |title: &str, body: &str| {
                use tauri_plugin_notification::NotificationExt;
                let _ = h.notification().builder().title(title).body(body).show();
            });
            app.manage(Ctx::new(Host::system(data)).with_notifier(notifier));
            main_window(app)?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running OpenPrint");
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
        b = b.initialization_script(format!("localStorage.setItem('openprint.theme', '{t}')"));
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
