use opensearch_core::service::{self, Status};
use opensearch_core::{Query, Results, ScanProgress, ScanReport, Service, Settings, WatchStatus};
use std::path::PathBuf;
use tauri::{AppHandle, Emitter, Manager, Runtime, State};

pub struct Ctx {
    pub svc: Service,
}

impl Ctx {
    pub fn new(data: PathBuf) -> Ctx {
        Ctx {
            svc: Service::new(data),
        }
    }
    fn data(&self) -> &std::path::Path {
        self.svc.data()
    }
}

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

#[tauri::command]
fn get_status(ctx: State<Ctx>) -> Result<Status, String> {
    service::status(ctx.data()).map_err(err)
}

#[tauri::command]
fn add_root(ctx: State<Ctx>, path: String) -> Result<Status, String> {
    let st = service::add_root(ctx.data(), &path).map_err(err)?;
    ctx.svc.changed();
    Ok(st)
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
fn remove_root(ctx: State<Ctx>, id: i64) -> Result<Status, String> {
    let st = service::remove_root(ctx.data(), id).map_err(err)?;
    ctx.svc.changed();
    Ok(st)
}

#[tauri::command]
fn add_exclude(ctx: State<Ctx>, pattern: String) -> Result<Status, String> {
    let st = service::add_exclude(ctx.data(), &pattern).map_err(err)?;
    ctx.svc.changed();
    Ok(st)
}

#[tauri::command]
fn remove_exclude(ctx: State<Ctx>, pattern: String) -> Result<Status, String> {
    let st = service::remove_exclude(ctx.data(), &pattern).map_err(err)?;
    ctx.svc.changed();
    Ok(st)
}

#[tauri::command(rename_all = "snake_case")]
fn set_root_options(
    ctx: State<Ctx>,
    id: i64,
    content: bool,
    content_max: Option<i64>,
) -> Result<Status, String> {
    let st = service::set_root_options(ctx.data(), id, content, content_max).map_err(err)?;
    ctx.svc.changed();
    Ok(st)
}

#[tauri::command]
fn set_settings(ctx: State<Ctx>, settings: Settings) -> Result<Status, String> {
    service::set_settings(ctx.data(), &settings).map_err(err)
}

#[tauri::command]
async fn index<R: Runtime>(
    app: AppHandle<R>,
    ctx: State<'_, Ctx>,
    root: Option<i64>,
) -> Result<Vec<ScanReport>, String> {
    ctx.svc
        .index(root, &mut |p: &ScanProgress| {
            let _ = app.emit("index-progress", p);
        })
        .map_err(err)
}

#[tauri::command]
fn cancel_index(ctx: State<Ctx>) {
    ctx.svc.cancel_index();
}

#[tauri::command]
async fn search(
    ctx: State<'_, Ctx>,
    query: Query,
    remember: bool,
    exclusive: Option<bool>,
    request: Option<u64>,
) -> Result<Results, String> {
    ctx.svc
        .search(&query, remember, request, exclusive.unwrap_or(false))
        .map_err(err)
}

#[tauri::command]
fn watch_start(ctx: State<Ctx>) -> Result<WatchStatus, String> {
    ctx.svc.watch_start().map_err(err)
}

#[tauri::command]
fn watch_stop(ctx: State<Ctx>) -> WatchStatus {
    ctx.svc.watch_stop()
}

#[tauri::command]
fn watch_status(ctx: State<Ctx>) -> WatchStatus {
    ctx.svc.watch_status()
}

#[tauri::command]
fn open_path<R: Runtime>(app: AppHandle<R>, ctx: State<Ctx>, path: String) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let p = service::indexed_path(ctx.data(), &path).map_err(err)?;
    app.opener().open_path(p, None::<&str>).map_err(err)
}

#[tauri::command]
fn reveal_path<R: Runtime>(app: AppHandle<R>, ctx: State<Ctx>, path: String) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let p = service::indexed_path(ctx.data(), &path).map_err(err)?;
    app.opener().reveal_item_in_dir(p).map_err(err)
}

#[tauri::command]
fn save_search(ctx: State<Ctx>, name: String, query: Query) -> Result<Status, String> {
    service::save_search(ctx.data(), &name, &query).map_err(err)
}

#[tauri::command]
fn delete_saved(ctx: State<Ctx>, name: String) -> Result<Status, String> {
    service::delete_saved(ctx.data(), &name).map_err(err)
}

#[tauri::command]
fn clear_recent(ctx: State<Ctx>) -> Result<Status, String> {
    service::clear_recent(ctx.data()).map_err(err)
}

pub fn with_commands<R: Runtime>(b: tauri::Builder<R>) -> tauri::Builder<R> {
    b.invoke_handler(tauri::generate_handler![
        get_status,
        add_root,
        pick_folder,
        remove_root,
        add_exclude,
        remove_exclude,
        set_root_options,
        set_settings,
        index,
        cancel_index,
        search,
        watch_start,
        watch_stop,
        watch_status,
        open_path,
        reveal_path,
        save_search,
        delete_saved,
        clear_recent
    ])
}

pub fn run() {
    with_commands(tauri::Builder::default())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            main_window(app)?;
            let data = std::env::var_os("OPENSEARCH_DATA")
                .map(PathBuf::from)
                .unwrap_or(app.path().app_local_data_dir()?);
            app.manage(Ctx::new(data));
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running OpenSearch");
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
        b = b.initialization_script(format!("localStorage.setItem('opensearch.theme', '{t}')"));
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
