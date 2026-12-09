use opensearch_core::service::{self, Status};
use opensearch_core::{Query, Results, ScanProgress, ScanReport};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager, Runtime, State};

pub struct Ctx {
    pub data: PathBuf,
    cancel: AtomicBool,
    next: AtomicU64,
    searches: Mutex<Vec<(u64, opensearch_core::index::InterruptHandle)>>,
}

impl Ctx {
    pub fn new(data: PathBuf) -> Ctx {
        Ctx {
            data,
            cancel: AtomicBool::new(false),
            next: AtomicU64::new(0),
            searches: Mutex::new(Vec::new()),
        }
    }
}

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

#[tauri::command]
fn get_status(ctx: State<Ctx>) -> Result<Status, String> {
    service::status(&ctx.data).map_err(err)
}

#[tauri::command]
fn add_root(ctx: State<Ctx>, path: String) -> Result<Status, String> {
    service::add_root(&ctx.data, &path).map_err(err)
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
    service::remove_root(&ctx.data, id).map_err(err)
}

#[tauri::command]
fn add_exclude(ctx: State<Ctx>, pattern: String) -> Result<Status, String> {
    service::add_exclude(&ctx.data, &pattern).map_err(err)
}

#[tauri::command]
fn remove_exclude(ctx: State<Ctx>, pattern: String) -> Result<Status, String> {
    service::remove_exclude(&ctx.data, &pattern).map_err(err)
}

#[tauri::command]
async fn index<R: Runtime>(
    app: AppHandle<R>,
    ctx: State<'_, Ctx>,
    root: Option<i64>,
) -> Result<Vec<ScanReport>, String> {
    ctx.cancel.store(false, Ordering::Relaxed);
    service::index(&ctx.data, root, &ctx.cancel, &mut |p: &ScanProgress| {
        let _ = app.emit("index-progress", p);
    })
    .map_err(err)
}

#[tauri::command]
fn cancel_index(ctx: State<Ctx>) {
    ctx.cancel.store(true, Ordering::Relaxed);
}

#[tauri::command]
async fn search(
    ctx: State<'_, Ctx>,
    query: Query,
    remember: bool,
    exclusive: Option<bool>,
) -> Result<Results, String> {
    let id = ctx.next.fetch_add(1, Ordering::Relaxed);
    let exclusive = exclusive.unwrap_or(false);
    let out = service::search(&ctx.data, &query, remember, &mut |ix| {
        let mut l = ctx.searches.lock().unwrap();
        if exclusive {
            for (_, h) in l.drain(..) {
                h.interrupt();
            }
        }
        l.push((id, ix.interrupt_handle()));
    });
    ctx.searches.lock().unwrap().retain(|(i, _)| *i != id);
    out.map_err(err)
}

#[tauri::command]
fn open_path<R: Runtime>(app: AppHandle<R>, ctx: State<Ctx>, path: String) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let p = service::indexed_path(&ctx.data, &path).map_err(err)?;
    app.opener().open_path(p, None::<&str>).map_err(err)
}

#[tauri::command]
fn reveal_path<R: Runtime>(app: AppHandle<R>, ctx: State<Ctx>, path: String) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let p = service::indexed_path(&ctx.data, &path).map_err(err)?;
    app.opener().reveal_item_in_dir(p).map_err(err)
}

#[tauri::command]
fn save_search(ctx: State<Ctx>, name: String, query: Query) -> Result<Status, String> {
    service::save_search(&ctx.data, &name, &query).map_err(err)
}

#[tauri::command]
fn delete_saved(ctx: State<Ctx>, name: String) -> Result<Status, String> {
    service::delete_saved(&ctx.data, &name).map_err(err)
}

#[tauri::command]
fn clear_recent(ctx: State<Ctx>) -> Result<Status, String> {
    service::clear_recent(&ctx.data).map_err(err)
}

pub fn with_commands<R: Runtime>(b: tauri::Builder<R>) -> tauri::Builder<R> {
    b.invoke_handler(tauri::generate_handler![
        get_status,
        add_root,
        pick_folder,
        remove_root,
        add_exclude,
        remove_exclude,
        index,
        cancel_index,
        search,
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
            let data = std::env::var_os("OPENSEARCH_DATA")
                .map(PathBuf::from)
                .unwrap_or(app.path().app_local_data_dir()?);
            app.manage(Ctx::new(data));
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running OpenSearch");
}
