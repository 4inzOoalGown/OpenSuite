use openbackup_core::{service, system_free, FreeSpace};
use serde_json::Value;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, Runtime, State};

pub const LONG: [&str; 4] = ["backup", "restore", "verify", "prune"];

pub struct Ctx {
    pub data: PathBuf,
    cancel: Arc<AtomicBool>,
    busy: Arc<AtomicBool>,
    free: Arc<FreeSpace>,
}

impl Ctx {
    pub fn new(data: PathBuf) -> Ctx {
        Ctx {
            data,
            cancel: Arc::new(AtomicBool::new(false)),
            busy: Arc::new(AtomicBool::new(false)),
            free: Arc::new(system_free),
        }
    }
    pub fn with_free_space(mut self, bytes: u64) -> Ctx {
        self.free = Arc::new(move |_: &std::path::Path| Ok(bytes));
        self
    }
}

#[tauri::command]
async fn call<R: Runtime>(
    app: AppHandle<R>,
    ctx: State<'_, Ctx>,
    cmd: String,
    args: Option<Value>,
) -> Result<Value, String> {
    let long = LONG.contains(&cmd.as_str());
    if long {
        if ctx.busy.swap(true, Ordering::SeqCst) {
            return Err("another operation is already running".into());
        }
        ctx.cancel.store(false, Ordering::SeqCst);
    }
    let (data, cancel, busy, free) = (
        ctx.data.clone(),
        ctx.cancel.clone(),
        ctx.busy.clone(),
        ctx.free.clone(),
    );
    let args = args.unwrap_or(Value::Null);
    let res = tauri::async_runtime::spawn_blocking(move || {
        let idle = AtomicBool::new(false);
        let r = service::dispatch(
            &data,
            &cmd,
            &args,
            if long { &cancel } else { &idle },
            &*free,
            &mut |p| {
                let _ = app.emit("progress", p);
            },
        );
        if long {
            busy.store(false, Ordering::SeqCst);
        }
        r
    })
    .await;
    if long {
        ctx.busy.store(false, Ordering::SeqCst);
    }
    res.map_err(|e| e.to_string())?
}

#[tauri::command]
fn cancel(ctx: State<Ctx>) {
    ctx.cancel.store(true, Ordering::SeqCst);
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
    b.invoke_handler(tauri::generate_handler![call, cancel, pick_folder])
}

pub fn run() {
    with_commands(tauri::Builder::default())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            main_window(app)?;
            let data = std::env::var_os("OPENBACKUP_DATA")
                .map(PathBuf::from)
                .unwrap_or(app.path().app_local_data_dir()?);
            app.manage(Ctx::new(data));
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running OpenBackup");
}

fn main_window<R: tauri::Runtime>(app: &tauri::App<R>) -> tauri::Result<()> {
    let conf = app
        .config()
        .app
        .windows
        .first()
        .cloned()
        .unwrap_or_default();
    #[allow(unused_mut)]
    let mut b = tauri::WebviewWindowBuilder::from_config(app.handle(), &conf)?;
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
