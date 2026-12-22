use openfps_core::service::Host;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::{AppHandle, Manager, Runtime, State};

pub const OVERLAY: &str = "overlay";

pub struct Ctx {
    pub host: Host,
    pub move_mode: Arc<AtomicBool>,
    pub overlay_open: Arc<AtomicBool>,
}

impl Ctx {
    pub fn new(host: Host) -> Ctx {
        Ctx {
            host,
            move_mode: Arc::new(AtomicBool::new(false)),
            overlay_open: Arc::new(AtomicBool::new(false)),
        }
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
async fn pick_file<R: Runtime>(app: AppHandle<R>, kind: String) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    let d = app.dialog().file();
    let d = match kind.as_str() {
        "csv" => d.add_filter("CSV", &["csv"]),
        "program" if cfg!(windows) => d.add_filter("Programs", &["exe"]),
        _ => d,
    };
    Ok(d.add_filter("All files", &["*"])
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

#[derive(Debug, Clone, PartialEq)]
pub struct Geometry {
    pub width: f64,
    pub height: f64,
    pub x: f64,
    pub y: f64,
    pub physical: bool,
}

pub fn overlay_geometry(cfg: &Value, area: (f64, f64, f64, f64)) -> Geometry {
    let font = cfg["font_size"].as_f64().unwrap_or(14.0).clamp(10.0, 32.0);
    let metrics: Vec<&str> = cfg["metrics"]
        .as_array()
        .map(|a| a.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    let rows = metrics.iter().filter(|m| **m != "graph").count().max(1) as f64;
    let graph = metrics.contains(&"graph");
    let width = (font * 15.0).round();
    let height = (rows * font * 1.5 + 14.0 + if graph { font * 3.4 + 6.0 } else { 0.0 }).round();
    let ox = cfg["offset_x"].as_f64().unwrap_or(16.0);
    let oy = cfg["offset_y"].as_f64().unwrap_or(16.0);
    let (ax, ay, aw, ah) = area;
    let corner = cfg["corner"].as_str().unwrap_or("top-left");
    if corner == "custom" {
        if let (Some(x), Some(y)) = (cfg["custom_x"].as_f64(), cfg["custom_y"].as_f64()) {
            return Geometry {
                width,
                height,
                x,
                y,
                physical: true,
            };
        }
    }
    let x = if corner.ends_with("right") {
        ax + aw - width - ox
    } else {
        ax + ox
    };
    let y = if corner.starts_with("bottom") {
        ay + ah - height - oy
    } else {
        ay + oy
    };
    Geometry {
        width,
        height,
        x,
        y,
        physical: false,
    }
}

fn area<R: Runtime>(app: &AppHandle<R>) -> (f64, f64, f64, f64) {
    let m = app
        .get_webview_window("main")
        .and_then(|w| w.current_monitor().ok().flatten())
        .or_else(|| app.primary_monitor().ok().flatten());
    match m {
        Some(m) => {
            let s = m.scale_factor();
            let p = m.position();
            let z = m.size();
            (
                p.x as f64 / s,
                p.y as f64 / s,
                z.width as f64 / s,
                z.height as f64 / s,
            )
        }
        None => (0.0, 0.0, 1280.0, 800.0),
    }
}

fn place<R: Runtime>(w: &tauri::WebviewWindow<R>, g: &Geometry) -> tauri::Result<()> {
    w.set_size(tauri::LogicalSize::new(g.width, g.height))?;
    if g.physical {
        w.set_position(tauri::PhysicalPosition::new(g.x as i32, g.y as i32))
    } else {
        w.set_position(tauri::LogicalPosition::new(g.x, g.y))
    }
}

pub fn overlay_open<R: Runtime>(
    app: &AppHandle<R>,
    ctx: &Ctx,
    area: (f64, f64, f64, f64),
) -> Result<Value, String> {
    let s = ctx.host.settings().map_err(|e| e.to_json())?;
    let g = overlay_geometry(&s["overlay"], area);
    let w = match app.get_webview_window(OVERLAY) {
        Some(w) => w,
        None => {
            #[allow(unused_mut)]
            let mut b = tauri::WebviewWindowBuilder::new(
                app,
                OVERLAY,
                tauri::WebviewUrl::App("index.html".into()),
            )
            .title("OpenFPS overlay")
            .decorations(false)
            .transparent(true)
            .always_on_top(true)
            .skip_taskbar(true)
            .resizable(false)
            .focused(false)
            .shadow(false)
            .visible_on_all_workspaces(true)
            .inner_size(g.width, g.height);
            #[cfg(windows)]
            if let Ok(args) = std::env::var("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS") {
                if let Some(dir) = std::env::var_os("WEBVIEW2_USER_DATA_FOLDER")
                    .map(PathBuf::from)
                    .or_else(|| {
                        args.split_whitespace()
                            .find_map(|a| a.strip_prefix("--user-data-dir="))
                            .map(|d| PathBuf::from(d.trim_matches('"')))
                    })
                {
                    b = b.data_directory(dir);
                }
                b = b.additional_browser_args(&format!(
                    "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection {args}"
                ));
            }
            b.build().map_err(|e| e.to_string())?
        }
    };
    place(&w, &g).map_err(|e| e.to_string())?;
    ctx.move_mode.store(false, Ordering::SeqCst);
    ctx.overlay_open.store(true, Ordering::SeqCst);
    w.set_ignore_cursor_events(true)
        .map_err(|e| e.to_string())?;
    w.show().map_err(|e| e.to_string())?;
    overlay_info(app, ctx)
}

fn overlay_window<R: Runtime>(app: &AppHandle<R>, ctx: &Ctx) -> Option<tauri::WebviewWindow<R>> {
    app.get_webview_window(OVERLAY)
        .filter(|_| ctx.overlay_open.load(Ordering::SeqCst))
}

pub fn overlay_info<R: Runtime>(app: &AppHandle<R>, ctx: &Ctx) -> Result<Value, String> {
    let s = ctx.host.settings().map_err(|e| e.to_json())?;
    let Some(w) = overlay_window(app, ctx) else {
        return Ok(json!({ "open": false, "config": s["overlay"], "move_mode": false }));
    };
    let pos = w.outer_position().ok();
    let size = w.inner_size().ok();
    Ok(json!({
        "open": true,
        "visible": w.is_visible().unwrap_or(false),
        "always_on_top": w.is_always_on_top().ok(),
        "decorated": w.is_decorated().ok(),
        "click_through": !ctx.move_mode.load(Ordering::SeqCst),
        "move_mode": ctx.move_mode.load(Ordering::SeqCst),
        "x": pos.map(|p| p.x), "y": pos.map(|p| p.y),
        "width": size.map(|z| z.width), "height": size.map(|z| z.height),
        "scale": w.scale_factor().ok(),
        "config": s["overlay"],
    }))
}

#[tauri::command]
async fn overlay_show<R: Runtime>(app: AppHandle<R>, ctx: State<'_, Ctx>) -> Result<Value, String> {
    overlay_open(&app, &ctx, area(&app))
}

#[tauri::command]
async fn overlay_hide<R: Runtime>(app: AppHandle<R>, ctx: State<'_, Ctx>) -> Result<Value, String> {
    ctx.overlay_open.store(false, Ordering::SeqCst);
    ctx.move_mode.store(false, Ordering::SeqCst);
    if let Some(w) = app.get_webview_window(OVERLAY) {
        w.destroy().map_err(|e| e.to_string())?;
    }
    Ok(json!({ "open": false }))
}

#[tauri::command]
async fn overlay_state<R: Runtime>(
    app: AppHandle<R>,
    ctx: State<'_, Ctx>,
) -> Result<Value, String> {
    overlay_info(&app, &ctx)
}

#[tauri::command]
async fn overlay_move<R: Runtime>(
    app: AppHandle<R>,
    ctx: State<'_, Ctx>,
    on: bool,
) -> Result<Value, String> {
    let w = overlay_window(&app, &ctx).ok_or_else(|| {
        json!({ "code": "overlay_closed", "message": "the overlay is not shown", "params": {} })
            .to_string()
    })?;
    if on {
        ctx.move_mode.store(true, Ordering::SeqCst);
        w.set_ignore_cursor_events(false)
            .map_err(|e| e.to_string())?;
    } else {
        let p = w.outer_position().map_err(|e| e.to_string())?;
        ctx.host
            .run(
                "save_settings",
                &json!({ "settings": { "overlay": { "corner": "custom", "custom_x": p.x, "custom_y": p.y } } }),
            )
            .map_err(|e| e.to_json())?;
        ctx.move_mode.store(false, Ordering::SeqCst);
        w.set_ignore_cursor_events(true)
            .map_err(|e| e.to_string())?;
    }
    overlay_info(&app, &ctx)
}

pub fn with_commands<R: Runtime>(b: tauri::Builder<R>) -> tauri::Builder<R> {
    b.invoke_handler(tauri::generate_handler![
        call,
        pick_file,
        pick_folder,
        overlay_show,
        overlay_hide,
        overlay_state,
        overlay_move
    ])
}

pub fn run() {
    let app = with_commands(tauri::Builder::default())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let data = std::env::var_os("OPENFPS_DATA")
                .map(PathBuf::from)
                .unwrap_or(app.path().app_local_data_dir()?);
            app.manage(Ctx::new(Host::system(data)));
            main_window(app)?;
            Ok(())
        })
        .on_window_event(|w, e| {
            if w.label() == "main" && matches!(e, tauri::WindowEvent::CloseRequested { .. }) {
                if let Some(o) = w.app_handle().get_webview_window(OVERLAY) {
                    if let Some(ctx) = w.app_handle().try_state::<Ctx>() {
                        ctx.overlay_open.store(false, Ordering::SeqCst);
                    }
                    let _ = o.destroy();
                }
            }
        })
        .build(tauri::generate_context!())
        .expect("error while building OpenFPS");
    app.run(|h, e| {
        if let tauri::RunEvent::Exit = e {
            if let Some(ctx) = h.try_state::<Ctx>() {
                ctx.host.engine.stop();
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
        b = b.initialization_script(format!("localStorage.setItem('openfps.theme', '{t}')"));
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
