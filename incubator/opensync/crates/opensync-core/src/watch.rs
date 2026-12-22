use crate::select::META_DIR;
use notify::event::{EventKind, EventKindMask};
use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

pub const QUIET: Duration = Duration::from_secs(3);
pub const MAX_WAIT: Duration = Duration::from_secs(10);
const RETRY: Duration = Duration::from_secs(300);

#[derive(Debug, Clone, PartialEq)]
pub struct Failed {
    pub code: &'static str,
    pub message: String,
}

#[derive(Debug, Clone, Copy)]
struct Pending {
    first: Instant,
    last: Instant,
}

impl Pending {
    fn due(&self) -> Instant {
        (self.last + QUIET).min(self.first + MAX_WAIT)
    }
}

#[derive(Default)]
struct Marks {
    pending: Mutex<HashMap<String, Pending>>,
    broken: Mutex<HashMap<String, Failed>>,
    changed: tokio::sync::Notify,
}

type Ident = Option<(u64, u64)>;

struct Slot {
    root: PathBuf,
    ident: Ident,
    state: Result<RecommendedWatcher, Failed>,
    since: Instant,
}

#[derive(Default)]
pub struct Watches {
    slots: Mutex<HashMap<String, Slot>>,
    marks: Arc<Marks>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

#[cfg(unix)]
fn ident(p: &Path) -> Ident {
    use std::os::unix::fs::MetadataExt;
    std::fs::metadata(p).ok().map(|m| (m.dev(), m.ino()))
}

#[cfg(not(unix))]
fn ident(p: &Path) -> Ident {
    let m = std::fs::metadata(p).ok()?;
    let t = m
        .created()
        .ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?;
    Some((t.as_secs(), u64::from(t.subsec_nanos())))
}

fn failed(e: &notify::Error) -> Failed {
    let limit = match &e.kind {
        notify::ErrorKind::MaxFilesWatch => true,
        notify::ErrorKind::Io(e) => cfg!(unix) && matches!(e.raw_os_error(), Some(23 | 24 | 28)),
        _ => false,
    };
    Failed {
        code: if limit { "limit" } else { "failed" },
        message: e.to_string().chars().take(300).collect(),
    }
}

fn inside_meta(root: &Path, p: &Path) -> bool {
    p.strip_prefix(root)
        .ok()
        .and_then(|r| r.components().next())
        .is_some_and(|c| c.as_os_str() == META_DIR)
}

fn relevant(root: &Path, ev: &Event) -> bool {
    if ev.need_rescan() {
        return true;
    }
    !matches!(ev.kind, EventKind::Access(_))
        && (ev.paths.is_empty() || ev.paths.iter().any(|p| !inside_meta(root, p)))
}

impl Marks {
    fn touch(&self, folder: &str) {
        let now = Instant::now();
        let mut p = lock(&self.pending);
        match p.get_mut(folder) {
            Some(x) => x.last = now,
            None => {
                p.insert(
                    folder.to_string(),
                    Pending {
                        first: now,
                        last: now,
                    },
                );
                self.changed.notify_one();
            }
        }
    }
}

fn open(marks: &Arc<Marks>, folder: &str, root: &Path) -> Result<RecommendedWatcher, Failed> {
    if crate::fault::watch() {
        return Err(failed(&notify::Error::new(
            notify::ErrorKind::MaxFilesWatch,
        )));
    }
    let (m, id, dir) = (marks.clone(), folder.to_string(), root.to_path_buf());
    let handler = move |r: notify::Result<Event>| match r {
        Ok(ev) => {
            if relevant(&dir, &ev) {
                m.touch(&id);
            }
        }
        Err(e) => {
            let f = failed(&e);
            if f.code == "limit" {
                lock(&m.broken).insert(id.clone(), f);
            }
            m.touch(&id);
        }
    };
    let cfg = notify::Config::default()
        .with_follow_symlinks(false)
        .with_event_kinds(EventKindMask::CORE);
    let mut w = RecommendedWatcher::new(handler, cfg).map_err(|e| failed(&e))?;
    w.watch(root, RecursiveMode::Recursive)
        .map_err(|e| failed(&e))?;
    Ok(w)
}

impl Watches {
    pub fn reconcile(&self, want: Vec<(String, PathBuf)>) {
        let broken = std::mem::take(&mut *lock(&self.marks.broken));
        let (stale, new) = {
            let mut slots = lock(&self.slots);
            for (id, f) in broken {
                if let Some(s) = slots.get_mut(&id) {
                    s.state = Err(f);
                    s.since = Instant::now();
                }
            }
            let gone: Vec<String> = slots
                .iter()
                .filter(|(id, s)| {
                    !want.iter().any(|(i, r)| i == *id && *r == s.root)
                        || (s.state.is_ok() && ident(&s.root) != s.ident)
                })
                .map(|(id, _)| id.clone())
                .collect();
            let stale: Vec<Slot> = gone.iter().filter_map(|id| slots.remove(id)).collect();
            let new: Vec<(String, PathBuf)> = want
                .into_iter()
                .filter(|(id, _)| {
                    slots
                        .get(id)
                        .is_none_or(|s| s.state.is_err() && s.since.elapsed() >= RETRY)
                })
                .collect();
            (stale, new)
        };
        drop(stale);
        for (id, root) in new {
            let ident = ident(&root);
            let state = open(&self.marks, &id, &root);
            self.marks.touch(&id);
            lock(&self.slots).insert(
                id,
                Slot {
                    root,
                    ident,
                    state,
                    since: Instant::now(),
                },
            );
        }
    }

    pub fn state(&self, folder: &str) -> Option<Result<(), Failed>> {
        lock(&self.slots)
            .get(folder)
            .map(|s| s.state.as_ref().map(|_| ()).map_err(Clone::clone))
    }

    pub fn touch(&self, folder: &str) {
        self.marks.touch(folder);
    }

    pub fn take_due(&self) -> Vec<String> {
        let now = Instant::now();
        let mut p = lock(&self.marks.pending);
        let due: Vec<String> = p
            .iter()
            .filter(|(_, x)| x.due() <= now)
            .map(|(k, _)| k.clone())
            .collect();
        for k in &due {
            p.remove(k);
        }
        due
    }

    pub fn next_due(&self) -> Option<Instant> {
        lock(&self.marks.pending).values().map(Pending::due).min()
    }

    pub async fn changed(&self) {
        self.marks.changed.notified().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use notify::event::{AccessKind, CreateKind, Flag};

    #[test]
    fn debounce_waits_for_quiet_but_not_forever() {
        let t = Instant::now();
        let s = Duration::from_secs;
        let p = |first, last| Pending {
            first: t + s(first),
            last: t + s(last),
        };
        assert_eq!(p(0, 0).due(), t + s(3));
        assert_eq!(p(0, 5).due(), t + s(8));
        assert_eq!(p(0, 9).due(), t + s(10));
        assert_eq!(p(0, 60).due(), t + s(10));
    }

    #[test]
    fn own_data_and_reads_are_not_changes() {
        let root = Path::new("/data/docs");
        let ev = |kind, paths: &[&str]| {
            paths
                .iter()
                .fold(Event::new(kind), |e, p| e.add_path(PathBuf::from(p)))
        };
        let new = EventKind::Create(CreateKind::File);
        assert!(relevant(root, &ev(new, &["/data/docs/a.txt"])));
        assert!(relevant(
            root,
            &ev(
                new,
                &["/data/docs/a.txt", "/data/docs/.opensync/versions/a.txt"]
            )
        ));
        assert!(!relevant(
            root,
            &ev(new, &["/data/docs/.opensync/index.json"])
        ));
        assert!(!relevant(root, &ev(new, &["/data/docs/.opensync"])));
        assert!(relevant(root, &ev(new, &["/data/docs/.opensync-notes"])));
        assert!(!relevant(
            root,
            &ev(EventKind::Access(AccessKind::Any), &["/data/docs/a.txt"])
        ));
        assert!(relevant(
            root,
            &Event::new(EventKind::Other).set_flag(Flag::Rescan)
        ));
    }
}
