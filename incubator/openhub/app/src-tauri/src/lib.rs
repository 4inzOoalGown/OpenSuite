use chrono::Utc;
use openhub_core::catalog::{decode_public, TrustedKey};
use openhub_core::view::{overview, Overview};
use openhub_core::{Channel, Config, HistoryEntry, Hub, Outcome};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::{Emitter, Manager, State};

struct Ctx {
    root: PathBuf,
    busy: Mutex<()>,
}

#[derive(Serialize)]
#[serde(tag = "state", rename_all = "lowercase")]
enum Status {
    Setup { root: String },
    Ready { root: String, overview: Overview },
}

#[derive(Clone, Serialize)]
struct Progress {
    id: String,
    done: u64,
    total: u64,
}

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

fn open(ctx: &Ctx) -> Result<Hub, String> {
    Hub::open(&ctx.root).map_err(err)
}

fn status(ctx: &Ctx) -> Status {
    let root = ctx.root.display().to_string();
    match Hub::open(&ctx.root) {
        Ok(hub) => Status::Ready { root, overview: overview(&hub, Utc::now()) },
        Err(_) => Status::Setup { root },
    }
}

#[tauri::command]
fn get_status(ctx: State<Ctx>) -> Status {
    status(&ctx)
}

#[tauri::command]
fn setup(ctx: State<Ctx>, source: String, public_key: String, channel: Channel) -> Result<Status, String> {
    let key: TrustedKey = serde_json::from_str(&public_key).map_err(|_| "The public key must be the JSON file written by openhub keygen".to_string())?;
    decode_public(&key).map_err(err)?;
    openhub_core::Source::parse(&source).map_err(err)?;
    Hub::init(
        &ctx.root,
        Config { sources: vec![source], trusted_keys: vec![key], threshold: 1, channel, platform: openhub_core::current_platform() },
    )
    .map_err(err)?;
    Ok(status(&ctx))
}

#[tauri::command]
async fn refresh(ctx: State<'_, Ctx>) -> Result<Status, String> {
    let _g = ctx.busy.lock().map_err(err)?;
    let mut hub = open(&ctx)?;
    hub.refresh(Utc::now()).map_err(err)?;
    Ok(status(&ctx))
}

#[tauri::command]
async fn install(app: tauri::AppHandle, ctx: State<'_, Ctx>, id: String, version: Option<String>) -> Result<String, String> {
    let _g = ctx.busy.try_lock().map_err(|_| "Another installation is running".to_string())?;
    let mut hub = open(&ctx)?;
    let (cat, src) = hub.catalog(Utc::now()).map_err(err)?;
    let v = version.map(|v| semver::Version::parse(&v)).transpose().map_err(err)?;
    let plan = hub.plan(&cat, &id, v.as_ref()).map_err(err)?;
    let mut last = 0u64;
    let out = hub
        .execute(&plan, &src, |done, total| {
            if done == total || done - last >= 256 * 1024 {
                last = done;
                let _ = app.emit("progress", Progress { id: id.clone(), done, total });
            }
        })
        .map_err(err)?;
    Ok(match out {
        Outcome::Installed { path } => path.display().to_string(),
        Outcome::InstallerReady { path } => format!("installer:{}", path.display()),
    })
}

#[tauri::command]
async fn rollback(ctx: State<'_, Ctx>, id: String) -> Result<String, String> {
    let _g = ctx.busy.lock().map_err(err)?;
    open(&ctx)?.rollback(&id).map(|v| v.to_string()).map_err(err)
}

#[tauri::command]
async fn uninstall(ctx: State<'_, Ctx>, id: String) -> Result<(), String> {
    let _g = ctx.busy.lock().map_err(err)?;
    open(&ctx)?.uninstall(&id).map_err(err)
}

#[tauri::command]
fn launch(ctx: State<Ctx>, id: String) -> Result<String, String> {
    let p = open(&ctx)?.entry_path(&id).map_err(err)?;
    std::process::Command::new(&p).current_dir(p.parent().unwrap_or(&p)).spawn().map_err(err)?;
    Ok(p.display().to_string())
}

#[tauri::command]
fn history(ctx: State<Ctx>) -> Result<Vec<HistoryEntry>, String> {
    open(&ctx)?.history().map_err(err)
}

#[tauri::command]
fn set_channel(ctx: State<Ctx>, channel: Channel) -> Result<Status, String> {
    let mut hub = open(&ctx)?;
    hub.config.channel = channel;
    std::fs::write(ctx.root.join("config.json"), serde_json::to_vec_pretty(&hub.config).map_err(err)?).map_err(err)?;
    Ok(status(&ctx))
}

fn data_root(app: &tauri::App) -> PathBuf {
    if let Ok(p) = std::env::var("OPENHUB_HOME") {
        return PathBuf::from(p);
    }
    if let Some(dir) = std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.to_path_buf())) {
        if dir.join("portable").exists() {
            return dir.join("OpenHub-Data");
        }
    }
    app.path().app_data_dir().unwrap_or_else(|_| PathBuf::from("OpenHub-Data"))
}

pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let root = data_root(app);
            app.manage(Ctx { root, busy: Mutex::new(()) });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![get_status, setup, refresh, install, rollback, uninstall, launch, history, set_channel])
        .run(tauri::generate_context!())
        .expect("error while running OpenHub");
}
