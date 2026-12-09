use openmonitor_core::{History, Monitor, Sample};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;
use tauri::{AppHandle, Runtime, State};

#[derive(Default)]
pub struct Ctx {
    history: Arc<Mutex<Option<History>>>,
    worker: Mutex<Option<(Arc<AtomicBool>, JoinHandle<()>)>>,
}

impl Ctx {
    fn stop(&self) {
        if let Some((flag, handle)) = self.worker.lock().unwrap().take() {
            flag.store(true, Ordering::Relaxed);
            let _ = handle.join();
        }
    }
}

#[tauri::command(rename_all = "snake_case")]
fn start(ctx: State<Ctx>, interval_ms: u64) -> u64 {
    ctx.stop();
    let interval = interval_ms.clamp(250, 60_000);
    *ctx.history.lock().unwrap() = Some(History::new(3600));
    let flag = Arc::new(AtomicBool::new(false));
    let (stop, history) = (flag.clone(), ctx.history.clone());
    let handle = std::thread::spawn(move || {
        let mut m = Monitor::new();
        while !stop.load(Ordering::Relaxed) {
            let mut waited = 0;
            while waited < interval && !stop.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(50));
                waited += 50;
            }
            if stop.load(Ordering::Relaxed) {
                break;
            }
            let s = m.sample();
            if let Some(h) = history.lock().unwrap().as_mut() {
                h.push(s);
            }
        }
    });
    *ctx.worker.lock().unwrap() = Some((flag, handle));
    interval
}

#[tauri::command]
fn stop(ctx: State<Ctx>) {
    ctx.stop();
}

#[tauri::command]
fn samples(ctx: State<Ctx>, since: i64) -> Vec<Sample> {
    match ctx.history.lock().unwrap().as_ref() {
        Some(h) if since < 0 => h.samples.iter().cloned().collect(),
        Some(h) => h.since(since as u64),
        None => vec![],
    }
}

#[tauri::command]
async fn save_csv<R: Runtime>(
    app: AppHandle<R>,
    content: String,
) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    let Some(path) = app
        .dialog()
        .file()
        .add_filter("CSV", &["csv"])
        .set_file_name("openmonitor.csv")
        .blocking_save_file()
    else {
        return Ok(None);
    };
    let path = path.into_path().map_err(|e| e.to_string())?;
    std::fs::write(&path, content).map_err(|e| e.to_string())?;
    Ok(Some(path.display().to_string()))
}

pub fn with_commands<R: Runtime>(b: tauri::Builder<R>) -> tauri::Builder<R> {
    b.invoke_handler(tauri::generate_handler![start, stop, samples, save_csv])
}

pub fn run() {
    with_commands(tauri::Builder::default())
        .plugin(tauri_plugin_dialog::init())
        .manage(Ctx::default())
        .run(tauri::generate_context!())
        .expect("error while running OpenMonitor");
}
