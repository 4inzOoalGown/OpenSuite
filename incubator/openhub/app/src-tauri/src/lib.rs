use openhub_core::hub::Launched;
use openhub_core::queue::{self, Queue, Ran, Restored};
use openhub_core::service::{
    self, InstallResult, Probe, Progress, Settings, SetupArgs, Status, UseTufArgs,
};
use openhub_core::{ErrorInfo, FileCheck, HistoryEntry};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Emitter, Manager, Runtime, State};

pub struct Ctx {
    pub root: PathBuf,
    pub cancel: AtomicBool,
}

impl Ctx {
    pub fn new(root: PathBuf) -> Ctx {
        Ctx {
            root,
            cancel: AtomicBool::new(false),
        }
    }
}

fn err(e: openhub_core::Error) -> ErrorInfo {
    e.info()
}

type Res<T> = Result<T, ErrorInfo>;

fn emitter<R: Runtime>(app: AppHandle<R>) -> impl FnMut(&Progress) {
    let mut last = (0u64, None);
    move |p: &Progress| {
        let stage_changed = last.1 != Some(p.stage);
        if stage_changed || p.done == p.total || p.done < last.0 || p.done - last.0 >= 256 * 1024 {
            last = (p.done, Some(p.stage));
            let _ = app.emit("progress", p.clone());
        }
    }
}

#[tauri::command]
fn get_status(ctx: State<Ctx>) -> Status {
    service::status(&ctx.root)
}

#[tauri::command]
fn setup_hub(ctx: State<Ctx>, args: SetupArgs) -> Res<Status> {
    service::setup(&ctx.root, args).map_err(err)
}

#[tauri::command]
async fn refresh(ctx: State<'_, Ctx>) -> Res<Status> {
    service::refresh(&ctx.root).map_err(err)
}

#[tauri::command]
async fn install<R: Runtime>(
    app: AppHandle<R>,
    ctx: State<'_, Ctx>,
    id: String,
    version: Option<String>,
) -> Res<InstallResult> {
    ctx.cancel.store(false, Ordering::Relaxed);
    let mut emit = emitter(app);
    service::install(
        &ctx.root,
        &id,
        version.as_deref(),
        &ctx.cancel,
        |stage, done, total| {
            emit(&Progress {
                id: id.clone(),
                item: None,
                stage,
                done,
                total,
            })
        },
    )
    .map_err(err)
}

#[tauri::command]
async fn test_source(ctx: State<'_, Ctx>, url: String) -> Res<Probe> {
    service::test_source(&ctx.root, &url).map_err(err)
}

#[tauri::command]
async fn verify_files(ctx: State<'_, Ctx>, id: String) -> Res<FileCheck> {
    service::verify_files(&ctx.root, &id).map_err(err)
}

#[tauri::command]
fn queue_list(ctx: State<Ctx>) -> Res<Queue> {
    queue::read(&ctx.root).map_err(err)
}

#[tauri::command]
async fn queue_add(ctx: State<'_, Ctx>, id: String, version: Option<String>) -> Res<Queue> {
    let v = version
        .as_deref()
        .map(semver::Version::parse)
        .transpose()
        .map_err(|e| err(openhub_core::Error::Invalid(format!("version: {e}"))))?;
    queue::add(&ctx.root, &id, v.as_ref(), chrono::Utc::now()).map_err(err)?;
    queue::read(&ctx.root).map_err(err)
}

#[tauri::command]
fn queue_cancel(ctx: State<Ctx>, item: u64) -> Res<Queue> {
    let q = queue::cancel(&ctx.root, item, chrono::Utc::now()).map_err(err)?;
    if q.items.iter().any(|i| {
        i.item == item && i.state == queue::ItemState::Running && i.pid == Some(std::process::id())
    }) {
        ctx.cancel.store(true, Ordering::Relaxed);
    }
    Ok(q)
}

#[tauri::command]
fn queue_retry(ctx: State<Ctx>, item: u64) -> Res<Queue> {
    queue::retry(&ctx.root, item).map_err(err)
}

#[tauri::command]
fn queue_clear(ctx: State<Ctx>) -> Res<Queue> {
    queue::clear(&ctx.root).map_err(err)
}

#[tauri::command]
fn queue_pause(ctx: State<Ctx>, paused: bool) -> Res<Queue> {
    queue::pause(&ctx.root, paused).map_err(err)
}

#[tauri::command]
fn queue_restore(ctx: State<Ctx>) -> Res<Restored> {
    queue::restore(&ctx.root, chrono::Utc::now()).map_err(err)
}

#[tauri::command]
async fn queue_run<R: Runtime>(app: AppHandle<R>, ctx: State<'_, Ctx>) -> Res<Ran> {
    let mut emit = emitter(app);
    queue::run_next(&ctx.root, &ctx.cancel, chrono::Utc::now, |i| {
        if let Some(stage) = i.stage {
            emit(&Progress {
                id: i.app.clone(),
                item: Some(i.item),
                stage,
                done: i.done,
                total: i.total,
            })
        }
    })
    .map_err(err)
}

#[tauri::command]
fn cancel(ctx: State<Ctx>) {
    ctx.cancel.store(true, Ordering::Relaxed);
}

#[tauri::command]
async fn rollback(ctx: State<'_, Ctx>, id: String) -> Res<String> {
    service::rollback(&ctx.root, &id).map_err(err)
}

#[tauri::command]
async fn uninstall(ctx: State<'_, Ctx>, id: String) -> Res<()> {
    service::uninstall(&ctx.root, &id).map_err(err)
}

#[tauri::command]
async fn launch(ctx: State<'_, Ctx>, id: String) -> Res<Launched> {
    service::launch(&ctx.root, &id).map_err(err)
}

#[tauri::command]
fn local_apps() -> openhub_core::local::LocalApps {
    service::local_apps()
}

#[tauri::command]
async fn launch_local(ctx: State<'_, Ctx>, name: String) -> Res<Launched> {
    service::launch_local(&ctx.root, &name).map_err(err)
}

#[tauri::command]
async fn use_tuf(ctx: State<'_, Ctx>, args: UseTufArgs) -> Res<Status> {
    service::use_tuf(&ctx.root, args).map_err(err)
}

#[tauri::command]
fn history(ctx: State<Ctx>) -> Res<Vec<HistoryEntry>> {
    service::history(&ctx.root).map_err(err)
}

#[tauri::command]
fn configure(ctx: State<Ctx>, settings: Settings) -> Res<Status> {
    service::configure(&ctx.root, settings).map_err(err)
}

#[tauri::command]
fn open_folder(ctx: State<Ctx>, path: String) -> Res<String> {
    let dir = service::folder_to_open(&ctx.root, &path).map_err(err)?;
    let opener = if cfg!(windows) {
        "explorer.exe"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    std::process::Command::new(opener)
        .arg(&dir)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| {
            err(openhub_core::Error::Launch(format!(
                "{opener} could not open {}: {e}",
                dir.display()
            )))
        })?;
    Ok(dir.display().to_string())
}

pub fn with_commands<R: Runtime>(b: tauri::Builder<R>) -> tauri::Builder<R> {
    b.invoke_handler(tauri::generate_handler![
        get_status,
        setup_hub,
        refresh,
        install,
        cancel,
        rollback,
        uninstall,
        launch,
        local_apps,
        launch_local,
        history,
        configure,
        use_tuf,
        test_source,
        verify_files,
        queue_list,
        queue_add,
        queue_cancel,
        queue_retry,
        queue_clear,
        queue_pause,
        queue_restore,
        queue_run,
        open_folder
    ])
}

fn data_root<R: Runtime>(app: &tauri::App<R>) -> PathBuf {
    if let Ok(p) = std::env::var("OPENHUB_HOME") {
        return PathBuf::from(p);
    }
    if let Some(dir) = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(|p| p.to_path_buf()))
    {
        if dir.join("portable").exists() {
            return dir.join("OpenHub-Data");
        }
    }
    app.path()
        .app_data_dir()
        .unwrap_or_else(|_| PathBuf::from("OpenHub-Data"))
}

pub fn run() {
    with_commands(tauri::Builder::default())
        .setup(|app| {
            main_window(app)?;
            let root = data_root(app);
            app.manage(Ctx::new(root));
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running OpenHub");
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
