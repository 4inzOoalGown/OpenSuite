use crate::{mangohud, perm, presentmon, Error, Result};
use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

pub trait FrameSource: Send {
    fn poll(&mut self) -> Result<Vec<f32>>;
    fn app(&self) -> Option<String>;
    fn stop(&mut self) {}
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Spec {
    PresentMon {
        program: String,
        #[serde(default)]
        process: Option<String>,
        #[serde(default)]
        extra_args: Option<String>,
        #[serde(default)]
        launcher_args: Vec<String>,
    },
    MangoHud {
        folder: String,
    },
    Synthetic {
        #[serde(default)]
        fps: Option<f64>,
    },
}

impl Spec {
    pub fn kind(&self) -> &'static str {
        match self {
            Spec::PresentMon { .. } => "presentmon",
            Spec::MangoHud { .. } => "mangohud",
            Spec::Synthetic { .. } => "synthetic",
        }
    }
    pub fn detail(&self) -> String {
        match self {
            Spec::PresentMon {
                program, process, ..
            } => match process {
                Some(p) if !p.trim().is_empty() => format!("{program} --process_name {p}"),
                _ => program.clone(),
            },
            Spec::MangoHud { folder } => folder.clone(),
            Spec::Synthetic { fps } => format!("synthetic {} fps", fps.unwrap_or(120.0)),
        }
    }
}

pub fn presentmon_args(process: Option<&str>, extra: Option<&str>) -> Vec<String> {
    let mut a: Vec<String> = [
        "--output_stdout",
        "--no_console_stats",
        "--stop_existing_session",
        "--session_name",
        "OpenFPS",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    if let Some(p) = process.map(str::trim).filter(|p| !p.is_empty()) {
        a.push("--process_name".into());
        a.push(p.into());
    }
    if let Some(e) = extra {
        a.extend(e.split_whitespace().map(String::from));
    }
    a
}

pub fn open(spec: &Spec, synthetic_allowed: bool) -> Result<Box<dyn FrameSource>> {
    match spec {
        Spec::PresentMon {
            program,
            process,
            extra_args,
            launcher_args,
        } => {
            let p = PathBuf::from(program.trim());
            if program.trim().is_empty() {
                return Err(Error::new(
                    "presentmon.not_set",
                    "choose the PresentMon program you installed",
                ));
            }
            if !p.is_file() {
                return Err(Error::new(
                    "presentmon.missing",
                    format!("{} does not exist", p.display()),
                )
                .with("path", p.display().to_string()));
            }
            let mut args = launcher_args.clone();
            args.extend(presentmon_args(process.as_deref(), extra_args.as_deref()));
            Ok(Box::new(CommandSource::spawn(&p, &args, process.clone())?))
        }
        Spec::MangoHud { folder } => {
            let f = PathBuf::from(folder.trim());
            if folder.trim().is_empty() || !f.is_dir() {
                return Err(Error::new(
                    "mangohud.folder",
                    format!("the MangoHud log folder {} does not exist", f.display()),
                )
                .with("path", f.display().to_string()));
            }
            Ok(Box::new(MangoHudTail::new(f)))
        }
        Spec::Synthetic { fps } => {
            if !synthetic_allowed {
                return Err(Error::new(
                    "synthetic.off",
                    "the synthetic source exists for tests only (OPENFPS_SYNTHETIC=1)",
                ));
            }
            Ok(Box::new(Synthetic::new(fps.unwrap_or(120.0))))
        }
    }
}

pub struct CommandSource {
    child: Child,
    lines: Receiver<String>,
    stderr: Arc<Mutex<String>>,
    stderr_done: Arc<AtomicBool>,
    stream: presentmon::Stream,
    done: bool,
}

impl CommandSource {
    pub fn spawn(
        program: &Path,
        args: &[String],
        process: Option<String>,
    ) -> Result<CommandSource> {
        let mut cmd = Command::new(program);
        cmd.args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        let mut child = cmd.spawn().map_err(|e| {
            Error::new("presentmon.start", format!("{}: {e}", program.display()))
                .with("path", program.display().to_string())
        })?;
        let out = child.stdout.take().expect("piped stdout");
        let err = child.stderr.take().expect("piped stderr");
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            for l in BufReader::new(out).lines() {
                let Ok(l) = l else { break };
                if tx.send(l).is_err() {
                    break;
                }
            }
        });
        let stderr = Arc::new(Mutex::new(String::new()));
        let buf = stderr.clone();
        let stderr_done = Arc::new(AtomicBool::new(false));
        let flag = stderr_done.clone();
        std::thread::spawn(move || {
            let mut r = BufReader::new(err);
            let mut chunk = [0u8; 1024];
            while let Ok(n) = r.read(&mut chunk) {
                if n == 0 {
                    break;
                }
                let mut b = buf.lock().unwrap_or_else(|e| e.into_inner());
                if b.len() < 16 * 1024 {
                    b.push_str(&String::from_utf8_lossy(&chunk[..n]));
                }
            }
            flag.store(true, Ordering::SeqCst);
        });
        Ok(CommandSource {
            child,
            lines: rx,
            stderr,
            stderr_done,
            stream: presentmon::Stream::new(process),
            done: false,
        })
    }

    fn stderr_text(&self) -> String {
        self.stderr
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .trim()
            .to_string()
    }
}

impl FrameSource for CommandSource {
    fn poll(&mut self) -> Result<Vec<f32>> {
        let mut out = Vec::new();
        loop {
            match self.lines.try_recv() {
                Ok(l) => {
                    if let Some((ft, _)) = self.stream.push_line(&l) {
                        out.push(ft);
                    }
                    if out.len() >= 200_000 {
                        break;
                    }
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.done = true;
                    break;
                }
            }
        }
        if !out.is_empty() {
            return Ok(out);
        }
        if self.done {
            for _ in 0..80 {
                if self.child.try_wait().ok().flatten().is_some()
                    && self.stderr_done.load(Ordering::SeqCst)
                {
                    break;
                }
                std::thread::sleep(Duration::from_millis(25));
            }
            let err = self.stderr_text();
            let code = perm::classify_stderr(&err).unwrap_or("presentmon.exited");
            let status = self
                .child
                .try_wait()
                .ok()
                .flatten()
                .and_then(|s| s.code())
                .map(|c| c.to_string())
                .unwrap_or_default();
            return Err(Error::new(
                code,
                if err.is_empty() {
                    "PresentMon stopped".to_string()
                } else {
                    err
                },
            )
            .with("exit", status)
            .with("header", self.stream.has_header()));
        }
        Ok(out)
    }

    fn app(&self) -> Option<String> {
        self.stream.app.clone()
    }

    fn stop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for CommandSource {
    fn drop(&mut self) {
        self.stop();
    }
}

pub struct MangoHudTail {
    folder: PathBuf,
    started: SystemTime,
    file: Option<PathBuf>,
    offset: u64,
    rest: String,
    stream: mangohud::Stream,
}

impl MangoHudTail {
    pub fn new(folder: PathBuf) -> MangoHudTail {
        MangoHudTail {
            folder,
            started: SystemTime::now() - Duration::from_secs(2),
            file: None,
            offset: 0,
            rest: String::new(),
            stream: mangohud::Stream::default(),
        }
    }

    fn newest(&self) -> Option<PathBuf> {
        std::fs::read_dir(&self.folder)
            .ok()?
            .flatten()
            .filter_map(|e| {
                let p = e.path();
                let name = p.file_name()?.to_string_lossy().to_ascii_lowercase();
                if !name.ends_with(".csv") || name.ends_with("_summary.csv") {
                    return None;
                }
                let m = e.metadata().ok()?.modified().ok()?;
                (m >= self.started).then_some((m, p))
            })
            .max_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)))
            .map(|(_, p)| p)
    }
}

impl FrameSource for MangoHudTail {
    fn poll(&mut self) -> Result<Vec<f32>> {
        if !self.folder.is_dir() {
            return Err(Error::new(
                "mangohud.folder",
                format!("the MangoHud log folder {} is gone", self.folder.display()),
            ));
        }
        if let Some(n) = self.newest() {
            if self.file.as_ref() != Some(&n) {
                self.file = Some(n);
                self.offset = 0;
                self.rest.clear();
                self.stream = mangohud::Stream::default();
            }
        }
        let Some(path) = &self.file else {
            return Ok(Vec::new());
        };
        let mut f = std::fs::File::open(path).map_err(|e| Error::io(path, &e))?;
        let len = f.metadata().map(|m| m.len()).unwrap_or(0);
        if len < self.offset {
            self.offset = 0;
            self.rest.clear();
            self.stream = mangohud::Stream::default();
        }
        f.seek(SeekFrom::Start(self.offset))
            .map_err(|e| Error::io(path, &e))?;
        let mut buf = Vec::new();
        f.take(32 * 1024 * 1024)
            .read_to_end(&mut buf)
            .map_err(|e| Error::io(path, &e))?;
        self.offset += buf.len() as u64;
        self.rest.push_str(&String::from_utf8_lossy(&buf));
        let mut out = Vec::new();
        while let Some(i) = self.rest.find('\n') {
            let line: String = self.rest.drain(..=i).collect();
            if let Some(ft) = self.stream.push_line(&line) {
                out.push(ft);
            }
        }
        Ok(out)
    }

    fn app(&self) -> Option<String> {
        self.file
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| mangohud::app_from_file_name(&n.to_string_lossy()))
    }
}

pub struct Synthetic {
    start: Instant,
    produced_ms: f64,
    base: f64,
    n: u64,
    seed: u64,
}

impl Synthetic {
    pub fn new(fps: f64) -> Synthetic {
        Synthetic {
            start: Instant::now(),
            produced_ms: 0.0,
            base: 1000.0 / fps.clamp(1.0, 1000.0),
            n: 0,
            seed: 0x2545_f491_4f6c_dd1d,
        }
    }

    pub fn next_frame(&mut self) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        self.n += 1;
        let jitter = ((self.seed % 1000) as f64 / 1000.0 - 0.5) * 0.1;
        let mut ft = self.base * (1.0 + jitter);
        if self.n.is_multiple_of(150) {
            ft *= 3.0;
        }
        ft as f32
    }
}

impl FrameSource for Synthetic {
    fn poll(&mut self) -> Result<Vec<f32>> {
        let now = self.start.elapsed().as_secs_f64() * 1000.0;
        let mut out = Vec::new();
        while self.produced_ms < now && out.len() < 200_000 {
            let ft = self.next_frame();
            self.produced_ms += ft as f64;
            out.push(ft);
        }
        Ok(out)
    }

    fn app(&self) -> Option<String> {
        Some("Synthetic frame source".into())
    }
}
