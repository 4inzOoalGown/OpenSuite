use openmesh3d_core::service::Host;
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
        let progress = |stage: &str, fraction: f64| {
            let _ = app.emit(
                "progress",
                json!({ "cmd": cmd, "stage": stage, "fraction": fraction }),
            );
        };
        host.dispatch(&cmd, &args, &progress)
            .map_err(|e| e.to_json())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn binary(
    ctx: State<'_, Ctx>,
    cmd: String,
    args: Option<Value>,
) -> Result<tauri::ipc::Response, String> {
    let host = ctx.host.clone();
    let args = args.unwrap_or(Value::Null);
    tauri::async_runtime::spawn_blocking(move || {
        host.binary(&cmd, &args)
            .map(tauri::ipc::Response::new)
            .map_err(|e| e.to_json())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn pick_file<R: Runtime>(
    app: AppHandle<R>,
    save: bool,
    name: Option<String>,
) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    let d = app
        .dialog()
        .file()
        .add_filter("Meshes", &["stl", "obj", "ply", "3mf"])
        .add_filter("STL", &["stl"])
        .add_filter("OBJ", &["obj"])
        .add_filter("PLY", &["ply"])
        .add_filter("3MF", &["3mf"]);
    let p = if save {
        let d = match name {
            Some(n) => d.set_file_name(n),
            None => d,
        };
        d.blocking_save_file()
    } else {
        d.blocking_pick_file()
    };
    Ok(p.and_then(|p| p.into_path().ok())
        .map(|p| p.display().to_string()))
}

pub fn with_commands<R: Runtime>(b: tauri::Builder<R>) -> tauri::Builder<R> {
    b.invoke_handler(tauri::generate_handler![call, binary, pick_file])
}

pub fn run() {
    with_commands(tauri::Builder::default())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let data = std::env::var_os("OPENMESH3D_DATA")
                .map(PathBuf::from)
                .unwrap_or(app.path().app_local_data_dir()?);
            app.manage(Ctx::new(Host::new(data)));
            main_window(app)?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running OpenMesh3D");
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
        b = b.initialization_script(format!("localStorage.setItem('openmesh3d.theme', '{t}')"));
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
