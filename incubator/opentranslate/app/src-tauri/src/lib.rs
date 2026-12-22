use opentranslate_core::service::Host;
use serde_json::Value;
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
        let emit = |v: Value| {
            let _ = app.emit("opentranslate://progress", v);
        };
        host.dispatch(&cmd, &args, &emit)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn pick_file<R: Runtime>(
    app: AppHandle<R>,
    kind: String,
    multiple: Option<bool>,
) -> Result<Vec<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    let d = app.dialog().file();
    let d = match kind.as_str() {
        "document" => d.add_filter(
            "Documents",
            &[
                "txt", "md", "markdown", "html", "htm", "xhtml", "srt", "vtt", "po", "pot", "xlf",
                "xliff", "docx", "xlsx", "pptx", "odt",
            ],
        ),
        "tmx" => d.add_filter("TMX", &["tmx"]),
        "glossary" => d.add_filter("Glossary", &["csv", "tsv", "tbx"]),
        "csv" => d.add_filter("CSV", &["csv", "tsv", "txt"]),
        "program" => d,
        _ => d.add_filter("All files", &["*"]),
    };
    let to_s =
        |p: tauri_plugin_dialog::FilePath| p.into_path().ok().map(|p| p.display().to_string());
    Ok(if multiple.unwrap_or(false) {
        d.blocking_pick_files()
            .unwrap_or_default()
            .into_iter()
            .filter_map(to_s)
            .collect()
    } else {
        d.blocking_pick_file().and_then(to_s).into_iter().collect()
    })
}

#[tauri::command]
async fn pick_save<R: Runtime>(
    app: AppHandle<R>,
    suggested: String,
) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    let p = PathBuf::from(&suggested);
    let mut d = app.dialog().file();
    if let Some(dir) = p.parent().filter(|d| d.is_dir()) {
        d = d.set_directory(dir);
    }
    if let Some(n) = p.file_name().and_then(|n| n.to_str()) {
        d = d.set_file_name(n);
    }
    Ok(d.blocking_save_file()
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
        pick_save,
        pick_folder
    ])
}

pub fn run() {
    with_commands(tauri::Builder::default())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let data = std::env::var_os("OPENTRANSLATE_DATA")
                .map(PathBuf::from)
                .unwrap_or(app.path().app_local_data_dir()?);
            app.manage(Ctx::new(Host::system(data)));
            main_window(app)?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running OpenTranslate");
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
        b = b.initialization_script(format!(
            "localStorage.setItem('opentranslate.theme', '{t}')"
        ));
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
