use opendisk_core::history::Snapshot;
use opendisk_core::report::Format;
use opendisk_core::{inventory, service};
use serde_json::{json, Value};
use std::path::PathBuf;
use tauri::{AppHandle, Manager, Runtime, State};

pub struct Ctx {
    pub data: PathBuf,
    pub fixture: Option<PathBuf>,
    save_to: Option<PathBuf>,
}

impl Ctx {
    pub fn new(data: PathBuf, fixture: Option<PathBuf>) -> Ctx {
        Ctx {
            data,
            fixture,
            save_to: None,
        }
    }
    pub fn saving_to(mut self, dir: PathBuf) -> Ctx {
        self.save_to = Some(dir);
        self
    }
}

#[tauri::command]
async fn get_inventory(ctx: State<'_, Ctx>) -> Result<Value, String> {
    service::dispatch(
        &ctx.data,
        "get_inventory",
        &json!({ "fixture": ctx.fixture }),
    )
}

#[tauri::command]
fn history(ctx: State<Ctx>, source: Option<String>) -> Result<Vec<Snapshot>, String> {
    service::history(&ctx.data, source.as_deref())
}

#[tauri::command]
async fn export_report<R: Runtime>(
    app: AppHandle<R>,
    ctx: State<'_, Ctx>,
    format: String,
) -> Result<Option<String>, String> {
    let f = Format::parse(&format)?;
    let ext = f.extensions()[0];
    let name = format!("opendisk-report.{ext}");
    let mut path = match &ctx.save_to {
        Some(dir) => dir.join(name),
        None => {
            use tauri_plugin_dialog::DialogExt;
            let Some(p) = app
                .dialog()
                .file()
                .add_filter(ext.to_uppercase(), f.extensions())
                .set_file_name(&name)
                .blocking_save_file()
            else {
                return Ok(None);
            };
            p.into_path().map_err(|e| e.to_string())?
        }
    };
    if path.extension().is_none() {
        path.set_extension(ext);
    }
    service::export_report(&inventory(ctx.fixture.as_deref()), &path, f)?;
    Ok(Some(path.display().to_string()))
}

pub fn with_commands<R: Runtime>(b: tauri::Builder<R>) -> tauri::Builder<R> {
    b.invoke_handler(tauri::generate_handler![
        get_inventory,
        history,
        export_report
    ])
}

pub fn run() {
    with_commands(tauri::Builder::default())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let data = std::env::var_os("OPENDISK_DATA")
                .map(PathBuf::from)
                .unwrap_or(app.path().app_local_data_dir()?);
            let fixture = std::env::var_os("OPENDISK_FIXTURE").map(PathBuf::from);
            app.manage(Ctx::new(data, fixture));
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running OpenDisk");
}
