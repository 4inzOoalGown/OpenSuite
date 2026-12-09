use crate::error::{Error, Result};
use crate::index::{Index, InterruptHandle, Root, ScanProgress, ScanReport, Settings, Stats};
use crate::query::{Query, Results, Saved};
use crate::walk::PortableWalker;
use crate::watch::{WatchOptions, WatchStatus, Watcher};
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;

#[derive(Debug, Clone, Serialize)]
pub struct Status {
    pub data_dir: String,
    pub roots: Vec<Root>,
    pub excludes: Vec<String>,
    pub stats: Stats,
    pub saved: Vec<Saved>,
    pub recent: Vec<String>,
    pub settings: Settings,
}

pub fn status(dir: &Path) -> Result<Status> {
    let ix = Index::open(dir)?;
    Ok(Status {
        data_dir: dir.display().to_string(),
        roots: ix.roots()?,
        excludes: ix.excludes()?,
        stats: ix.stats()?,
        saved: ix.saved()?,
        recent: ix.recent()?,
        settings: ix.settings()?,
    })
}

pub fn add_root(dir: &Path, path: &str) -> Result<Status> {
    Index::open(dir)?.add_root(Path::new(path))?;
    status(dir)
}

pub fn remove_root(dir: &Path, id: i64) -> Result<Status> {
    Index::open(dir)?.remove_root(id)?;
    status(dir)
}

pub fn add_exclude(dir: &Path, pattern: &str) -> Result<Status> {
    Index::open(dir)?.add_exclude(pattern)?;
    status(dir)
}

pub fn remove_exclude(dir: &Path, pattern: &str) -> Result<Status> {
    Index::open(dir)?.remove_exclude(pattern)?;
    status(dir)
}

pub fn set_root_options(
    dir: &Path,
    id: i64,
    content: bool,
    content_max: Option<i64>,
) -> Result<Status> {
    Index::open(dir)?.set_root_options(id, content, content_max)?;
    status(dir)
}

pub fn set_settings(dir: &Path, s: &Settings) -> Result<Status> {
    Index::open(dir)?.set_settings(s)?;
    status(dir)
}

pub fn index(
    dir: &Path,
    root: Option<i64>,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(&ScanProgress),
) -> Result<Vec<ScanReport>> {
    let mut ix = Index::open(dir)?;
    let roots: Vec<Root> = ix
        .roots()?
        .into_iter()
        .filter(|r| root.is_none_or(|id| r.id == id))
        .collect();
    if roots.is_empty() {
        return Err(Error::NotFound(match root {
            Some(id) => format!("root {id}"),
            None => "no folder to index; add one first".into(),
        }));
    }
    let Some(_lock) = ix.lock_scan_wait(cancel)? else {
        return Ok(vec![ScanReport {
            root: roots[0].path.clone(),
            cancelled: true,
            ..Default::default()
        }]);
    };
    let mut out = Vec::new();
    for r in &roots {
        let mut rep = ix.scan_locked(&PortableWalker, r, cancel, progress)?;
        if !rep.cancelled && (r.content || r.content_files > 0) {
            let c = ix.index_content(r, cancel)?;
            rep.cancelled = c.cancelled;
            rep.content = Some(c);
        }
        let stop = rep.cancelled;
        out.push(rep);
        if stop {
            break;
        }
    }
    Ok(out)
}

pub fn search(
    dir: &Path,
    q: &Query,
    remember: bool,
    on_open: &mut dyn FnMut(&Index),
) -> Result<Results> {
    let ix = Index::open(dir)?;
    on_open(&ix);
    let r = ix.search(q)?;
    if remember {
        ix.remember(&q.text)?;
    }
    Ok(r)
}

pub fn indexed_path(dir: &Path, path: &str) -> Result<String> {
    if Index::open(dir)?.contains(path)? {
        Ok(path.to_string())
    } else {
        Err(Error::NotFound(format!("{path} is not in the index")))
    }
}

pub fn save_search(dir: &Path, name: &str, q: &Query) -> Result<Status> {
    Index::open(dir)?.save_search(name, q)?;
    status(dir)
}

pub fn delete_saved(dir: &Path, name: &str) -> Result<Status> {
    Index::open(dir)?.delete_saved(name)?;
    status(dir)
}

pub fn clear_recent(dir: &Path) -> Result<Status> {
    Index::open(dir)?.clear_recent()?;
    status(dir)
}

#[derive(Default)]
struct GateState {
    current: Option<u64>,
    running: Vec<(u64, u64, InterruptHandle)>,
}

#[derive(Default)]
pub struct SearchGate {
    state: Mutex<GateState>,
    seq: AtomicU64,
}

impl SearchGate {
    pub fn run<T>(
        &self,
        request: Option<u64>,
        exclusive: bool,
        f: impl FnOnce(&dyn Fn(InterruptHandle)) -> Result<T>,
    ) -> Result<T> {
        let Some(r) = request else {
            return f(&|_| {});
        };
        {
            let mut g = self.state.lock().unwrap();
            if exclusive {
                if g.current != Some(r) {
                    g.current = Some(r);
                    for (_, req, h) in &g.running {
                        if *req != r {
                            h.interrupt();
                        }
                    }
                }
            } else if g.current.is_some_and(|c| c != r) {
                return Err(Error::Cancelled);
            }
        }
        let token = self.seq.fetch_add(1, Ordering::Relaxed);
        let register = |h: InterruptHandle| {
            let mut g = self.state.lock().unwrap();
            if g.current.is_some_and(|c| c != r) {
                h.interrupt();
            }
            g.running.push((token, r, h));
        };
        let out = f(&register);
        let mut g = self.state.lock().unwrap();
        g.running.retain(|x| x.0 != token);
        if g.current.is_some_and(|c| c != r) {
            return Err(Error::Cancelled);
        }
        out
    }
}

pub struct Service {
    data: PathBuf,
    cancel: AtomicBool,
    watcher: Mutex<Option<Watcher>>,
    gate: SearchGate,
    opts: WatchOptions,
    oneshot: bool,
}

fn arg<T: DeserializeOwned>(args: &Value, name: &str) -> Result<T> {
    serde_json::from_value(args.get(name).cloned().unwrap_or(Value::Null))
        .map_err(|e| Error::Invalid(format!("argument {name}: {e}")))
}

impl Service {
    pub fn new(data: PathBuf) -> Service {
        Service::with_watch_options(data, WatchOptions::default())
    }

    pub fn with_watch_options(data: PathBuf, opts: WatchOptions) -> Service {
        Service {
            data,
            cancel: AtomicBool::new(false),
            watcher: Mutex::new(None),
            gate: SearchGate::default(),
            opts,
            oneshot: false,
        }
    }

    pub fn data(&self) -> &Path {
        &self.data
    }

    pub fn cancel_index(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    pub fn index(
        &self,
        root: Option<i64>,
        progress: &mut dyn FnMut(&ScanProgress),
    ) -> Result<Vec<ScanReport>> {
        self.cancel.store(false, Ordering::Relaxed);
        let out = index(&self.data, root, &self.cancel, progress);
        self.changed();
        out
    }

    pub fn search(
        &self,
        q: &Query,
        remember: bool,
        request: Option<u64>,
        exclusive: bool,
    ) -> Result<Results> {
        self.gate.run(request, exclusive, |register| {
            search(&self.data, q, remember, &mut |ix| {
                register(ix.interrupt_handle())
            })
        })
    }

    pub fn changed(&self) {
        if let Some(w) = self.watcher.lock().unwrap().as_ref() {
            w.refresh();
        }
    }

    pub fn watch_start(&self) -> Result<WatchStatus> {
        if self.oneshot {
            return Err(Error::Invalid(
                "watching needs a long-running process: use the desktop app or `opensearch watch`"
                    .into(),
            ));
        }
        let mut w = self.watcher.lock().unwrap();
        if w.is_none() {
            *w = Some(Watcher::start(&self.data, self.opts.clone(), None)?);
        }
        Ok(w.as_ref().unwrap().status())
    }

    pub fn watch_stop(&self) -> WatchStatus {
        match self.watcher.lock().unwrap().take() {
            Some(w) => w.stop(),
            None => WatchStatus::default(),
        }
    }

    pub fn watch_status(&self) -> WatchStatus {
        self.watcher
            .lock()
            .unwrap()
            .as_ref()
            .map(|w| w.status())
            .unwrap_or_default()
    }

    pub fn with_watcher<T>(&self, f: impl FnOnce(Option<&Watcher>) -> T) -> T {
        f(self.watcher.lock().unwrap().as_ref())
    }

    pub fn dispatch(
        &self,
        cmd: &str,
        args: &Value,
        progress: &mut dyn FnMut(&ScanProgress),
    ) -> Result<Value> {
        self.dispatch_with(cmd, args, None, progress)
    }

    fn dispatch_with(
        &self,
        cmd: &str,
        args: &Value,
        cancel: Option<&AtomicBool>,
        progress: &mut dyn FnMut(&ScanProgress),
    ) -> Result<Value> {
        let dir = &self.data;
        let changed = |st: Status| {
            self.changed();
            json!(st)
        };
        Ok(match cmd {
            "get_status" => json!(status(dir)?),
            "add_root" => changed(add_root(dir, &arg::<String>(args, "path")?)?),
            "remove_root" => changed(remove_root(dir, arg(args, "id")?)?),
            "add_exclude" => changed(add_exclude(dir, &arg::<String>(args, "pattern")?)?),
            "remove_exclude" => changed(remove_exclude(dir, &arg::<String>(args, "pattern")?)?),
            "set_root_options" => changed(set_root_options(
                dir,
                arg(args, "id")?,
                arg(args, "content")?,
                arg(args, "content_max")?,
            )?),
            "set_settings" => json!(set_settings(dir, &arg(args, "settings")?)?),
            "index" => match cancel {
                Some(c) => json!(index(dir, arg(args, "root")?, c, progress)?),
                None => json!(self.index(arg(args, "root")?, progress)?),
            },
            "cancel_index" => {
                self.cancel_index();
                Value::Null
            }
            "search" => {
                let remember: Option<bool> = arg(args, "remember")?;
                let exclusive: Option<bool> = arg(args, "exclusive")?;
                json!(self.search(
                    &arg(args, "query")?,
                    remember.unwrap_or(false),
                    arg(args, "request")?,
                    exclusive.unwrap_or(false),
                )?)
            }
            "save_search" => json!(save_search(
                dir,
                &arg::<String>(args, "name")?,
                &arg(args, "query")?
            )?),
            "delete_saved" => json!(delete_saved(dir, &arg::<String>(args, "name")?)?),
            "clear_recent" => json!(clear_recent(dir)?),
            "watch_start" => json!(self.watch_start()?),
            "watch_stop" => json!(self.watch_stop()),
            "watch_status" => json!(self.watch_status()),
            other => return Err(Error::NotFound(format!("unknown command {other}"))),
        })
    }
}

pub fn dispatch(
    dir: &Path,
    cmd: &str,
    args: &Value,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(&ScanProgress),
) -> Result<Value> {
    let mut s = Service::new(dir.to_path_buf());
    s.oneshot = true;
    s.dispatch_with(cmd, args, Some(cancel), progress)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;
    use std::time::Duration;

    #[test]
    fn newer_exclusive_search_interrupts_and_drops_older_ones() {
        let t = tempfile::tempdir().unwrap();
        let gate = std::sync::Arc::new(SearchGate::default());
        let data = t.path().to_path_buf();
        Index::open(&data).unwrap();
        let (started, wait) = channel();
        let g = gate.clone();
        let d = data.clone();
        let slow = std::thread::spawn(move || {
            g.run(Some(1), true, |register| {
                let ix = Index::open(&d)?;
                register(ix.interrupt_handle());
                let started = Mutex::new(Some(started));
                ix.conn.create_scalar_function(
                    "running",
                    1,
                    rusqlite::functions::FunctionFlags::SQLITE_UTF8,
                    move |_| {
                        if let Some(s) = started.lock().unwrap().take() {
                            s.send(()).unwrap();
                        }
                        Ok(true)
                    },
                )?;
                ix.conn
                    .query_row(
                        "WITH RECURSIVE c(x) AS (SELECT 1 UNION ALL SELECT x + 1 FROM c) SELECT COUNT(*) FROM c WHERE running(x)",
                        [],
                        |r| r.get::<_, i64>(0),
                    )
                    .map_err(Error::from_db)
            })
        });
        wait.recv_timeout(Duration::from_secs(10)).unwrap();
        let fast = gate.run(Some(2), true, |_| Ok(7)).unwrap();
        assert_eq!(fast, 7);
        let old = slow.join().unwrap();
        assert!(matches!(old, Err(Error::Cancelled)), "{old:?}");
        assert!(matches!(
            gate.run(Some(1), false, |_| Ok(1)),
            Err(Error::Cancelled)
        ));
        assert_eq!(gate.run(Some(2), false, |_| Ok(2)).unwrap(), 2);
        assert_eq!(gate.run(None, false, |_| Ok(3)).unwrap(), 3);
    }
}
