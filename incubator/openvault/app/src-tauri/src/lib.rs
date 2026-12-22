use openvault_core::service::{self, Clipboard, Host};
use serde_json::Value;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Manager, Runtime, State};
use zeroize::Zeroizing;

pub struct Ctx {
    pub host: Host,
}

impl Ctx {
    pub fn new(host: Host) -> Ctx {
        Ctx { host }
    }
}

#[derive(Default)]
pub struct SystemClipboard(Mutex<Option<arboard::Clipboard>>);

impl SystemClipboard {
    fn with<T>(
        &self,
        f: impl FnOnce(&mut arboard::Clipboard) -> Result<T, arboard::Error>,
    ) -> Result<T, String> {
        let mut g = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if g.is_none() {
            *g = Some(arboard::Clipboard::new().map_err(|e| e.to_string())?);
        }
        f(g.as_mut().expect("clipboard")).map_err(|e| e.to_string())
    }
}

impl Clipboard for SystemClipboard {
    fn set(&self, text: &str) -> Result<(), String> {
        self.with(|c| {
            let s = c.set();
            #[cfg(target_os = "linux")]
            let s = arboard::SetExtLinux::exclude_from_history(s);
            #[cfg(windows)]
            let s = arboard::SetExtWindows::exclude_from_history(
                arboard::SetExtWindows::exclude_from_cloud(s),
            );
            #[cfg(target_os = "macos")]
            let s = arboard::SetExtApple::exclude_from_history(s);
            s.text(text.to_string())
        })
    }
    fn get(&self) -> Option<Zeroizing<String>> {
        self.with(|c| c.get_text()).ok().map(Zeroizing::new)
    }
    fn clear(&self) -> Result<(), String> {
        self.with(|c| c.clear())
    }
}

#[tauri::command]
async fn call(ctx: State<'_, Ctx>, cmd: String, args: Option<Value>) -> Result<Value, String> {
    let host = ctx.host.clone();
    let mut args = args.unwrap_or(Value::Null);
    tauri::async_runtime::spawn_blocking(move || {
        let out = host.dispatch(&cmd, &args);
        openvault_core::wipe(&mut args);
        out
    })
    .await
    .map_err(|e| e.to_string())?
}

fn filters<R: Runtime>(
    d: tauri_plugin_dialog::FileDialogBuilder<R>,
    kind: &str,
) -> tauri_plugin_dialog::FileDialogBuilder<R> {
    match kind {
        "csv" => d.add_filter("CSV", &["csv", "txt"]),
        "image" => d.add_filter("PNG, JPEG", &["png", "jpg", "jpeg"]),
        "vault" => d.add_filter("OpenVault", &["ovault"]),
        _ => d,
    }
}

#[tauri::command]
async fn pick_file<R: Runtime>(app: AppHandle<R>, kind: String) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    Ok(filters(app.dialog().file(), &kind)
        .add_filter("All files", &["*"])
        .blocking_pick_file()
        .and_then(|p| p.into_path().ok())
        .map(|p| p.display().to_string()))
}

#[tauri::command]
async fn save_file<R: Runtime>(
    app: AppHandle<R>,
    kind: String,
    name: String,
) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    Ok(filters(app.dialog().file(), &kind)
        .set_file_name(name)
        .blocking_save_file()
        .and_then(|p| p.into_path().ok())
        .map(|p| p.display().to_string()))
}

pub fn with_commands<R: Runtime>(b: tauri::Builder<R>) -> tauri::Builder<R> {
    b.invoke_handler(tauri::generate_handler![call, pick_file, save_file])
}

pub fn start_ticker(host: Host) {
    std::thread::spawn(move || loop {
        std::thread::sleep(std::time::Duration::from_millis(1000));
        host.tick();
    });
}

pub fn run() {
    with_commands(tauri::Builder::default())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let path = match std::env::var_os("OPENVAULT_VAULT") {
                Some(p) => PathBuf::from(p),
                None => service::default_path(&app.path().app_local_data_dir()?),
            };
            let mut host = Host::system(path, Arc::new(SystemClipboard::default()));
            if std::env::var("OPENVAULT_TEST_MODE").as_deref() == Ok("1") {
                if let Some(ms) = std::env::var("OPENVAULT_TEST_IDLE_MS")
                    .ok()
                    .and_then(|v| v.parse().ok())
                {
                    host.set_idle_override_ms(Some(ms));
                }
                host = host.with_test_mode();
            }
            start_ticker(host.clone());
            app.manage(Ctx::new(host));
            main_window(app)?;
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building OpenVault")
        .run(|app, event| {
            if let tauri::RunEvent::ExitRequested { .. } | tauri::RunEvent::Exit = event {
                if let Some(ctx) = app.try_state::<Ctx>() {
                    ctx.host.lock("exit");
                }
            }
        });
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
        b = b.initialization_script(format!("localStorage.setItem('openvault.theme', '{t}')"));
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
