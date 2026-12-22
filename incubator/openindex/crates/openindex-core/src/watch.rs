use crate::extract::Format;
use crate::scan::{rel_of, Rules};
use notify::event::{EventKind, EventKindMask};
use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

pub const QUIET: Duration = Duration::from_secs(3);
pub const MAX_WAIT: Duration = Duration::from_secs(30);
const MAX_REST: Duration = Duration::from_secs(300);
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
    fn due(&self, rest: Option<&Instant>) -> Instant {
        let t = (self.last + QUIET).min(self.first + MAX_WAIT);
        rest.map_or(t, |r| t.max(*r))
    }
}

#[derive(Default)]
struct State {
    pending: HashMap<i64, Pending>,
    rest: HashMap<i64, Instant>,
    broken: HashMap<i64, Failed>,
    poked: bool,
}

#[derive(Default)]
struct Marks {
    state: Mutex<State>,
    changed: Condvar,
}

type Ident = Option<(u64, u64)>;

pub struct Want {
    pub id: i64,
    pub root: PathBuf,
    pub rules: Rules,
    pub key: String,
}

struct Slot {
    root: PathBuf,
    key: String,
    ident: Ident,
    state: Result<RecommendedWatcher, Failed>,
    since: Instant,
}

pub struct Watches {
    data: PathBuf,
    slots: Mutex<HashMap<i64, Slot>>,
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

fn concerns(root: &Path, data: &Path, rules: &Rules, p: &Path) -> bool {
    if p.starts_with(data) {
        return false;
    }
    if p == root {
        return true;
    }
    !rules.ignores(&rel_of(root, p)) && (Format::of(p).is_some() || !p.is_file())
}

fn relevant(root: &Path, data: &Path, rules: &Rules, ev: &Event) -> bool {
    if ev.need_rescan() {
        return true;
    }
    !matches!(ev.kind, EventKind::Access(_))
        && (ev.paths.is_empty() || ev.paths.iter().any(|p| concerns(root, data, rules, p)))
}

impl Marks {
    fn touch(&self, folder: i64) {
        let now = Instant::now();
        let mut s = lock(&self.state);
        match s.pending.get_mut(&folder) {
            Some(x) => x.last = now,
            None => {
                s.pending.insert(
                    folder,
                    Pending {
                        first: now,
                        last: now,
                    },
                );
                self.changed.notify_all();
            }
        }
    }
    fn poke(&self) {
        lock(&self.state).poked = true;
        self.changed.notify_all();
    }
}

fn open(
    marks: &Arc<Marks>,
    data: &Path,
    id: i64,
    root: &Path,
    rules: Rules,
) -> Result<RecommendedWatcher, Failed> {
    let (m, dir, data) = (marks.clone(), root.to_path_buf(), data.to_path_buf());
    let handler = move |r: notify::Result<Event>| match r {
        Ok(ev) => {
            if relevant(&dir, &data, &rules, &ev) {
                m.touch(id);
            }
        }
        Err(e) => {
            let f = failed(&e);
            if f.code == "limit" {
                lock(&m.state).broken.insert(id, f);
                m.poke();
            }
            m.touch(id);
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
    pub fn new(data: PathBuf) -> Watches {
        Watches {
            data,
            slots: Mutex::default(),
            marks: Arc::default(),
        }
    }

    pub fn reconcile(&self, want: Vec<Want>) {
        let broken = std::mem::take(&mut lock(&self.marks.state).broken);
        let (stale, new) = {
            let mut slots = lock(&self.slots);
            for (id, f) in broken {
                if let Some(s) = slots.get_mut(&id) {
                    s.state = Err(f);
                    s.since = Instant::now();
                }
            }
            let gone: Vec<i64> = slots
                .iter()
                .filter(|(id, s)| {
                    !want
                        .iter()
                        .any(|w| w.id == **id && w.root == s.root && w.key == s.key)
                        || (s.state.is_ok() && ident(&s.root) != s.ident)
                })
                .map(|(id, _)| *id)
                .collect();
            let stale: Vec<Slot> = gone.iter().filter_map(|id| slots.remove(id)).collect();
            let mut st = lock(&self.marks.state);
            for id in &gone {
                st.pending.remove(id);
                st.rest.remove(id);
            }
            let new: Vec<Want> = want
                .into_iter()
                .filter(|w| {
                    slots
                        .get(&w.id)
                        .is_none_or(|s| s.state.is_err() && s.since.elapsed() >= RETRY)
                })
                .collect();
            (stale, new)
        };
        drop(stale);
        for w in new {
            let ident = ident(&w.root);
            let state = open(&self.marks, &self.data, w.id, &w.root, w.rules);
            self.marks.touch(w.id);
            lock(&self.slots).insert(
                w.id,
                Slot {
                    root: w.root,
                    key: w.key,
                    ident,
                    state,
                    since: Instant::now(),
                },
            );
        }
    }

    pub fn state(&self, folder: i64) -> Option<Result<(), Failed>> {
        lock(&self.slots)
            .get(&folder)
            .map(|s| s.state.as_ref().map(|_| ()).map_err(Clone::clone))
    }

    pub fn touch(&self, folder: i64) {
        self.marks.touch(folder);
    }

    pub fn poke(&self) {
        self.marks.poke();
    }

    pub fn rest(&self, folder: i64, took: Duration) {
        let until = Instant::now() + (took * 10).min(MAX_REST);
        lock(&self.marks.state).rest.insert(folder, until);
    }

    pub fn take_due(&self) -> Option<i64> {
        let now = Instant::now();
        let mut s = lock(&self.marks.state);
        let (id, _) = s
            .pending
            .iter()
            .map(|(id, p)| (*id, p.due(s.rest.get(id))))
            .filter(|(_, t)| *t <= now)
            .min_by_key(|(_, t)| *t)?;
        s.pending.remove(&id);
        Some(id)
    }

    pub fn wait(&self, max: Duration) {
        let end = Instant::now() + max;
        let mut s = lock(&self.marks.state);
        loop {
            let next = s.pending.iter().map(|(id, p)| p.due(s.rest.get(id))).min();
            let until = next.map_or(end, |t| t.min(end));
            let now = Instant::now();
            if std::mem::take(&mut s.poked) || until <= now {
                return;
            }
            s = self
                .marks
                .changed
                .wait_timeout(s, until - now)
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use notify::event::{AccessKind, CreateKind, Flag};

    #[test]
    fn debounce_waits_for_quiet_but_not_forever_and_rests_after_a_run() {
        let t = Instant::now();
        let s = Duration::from_secs;
        let p = |first, last| Pending {
            first: t + s(first),
            last: t + s(last),
        };
        assert_eq!(p(0, 0).due(None), t + s(3));
        assert_eq!(p(0, 5).due(None), t + s(8));
        assert_eq!(p(0, 60).due(None), t + s(30));
        assert_eq!(p(0, 0).due(Some(&(t + s(40)))), t + s(40));
        assert_eq!(p(0, 60).due(Some(&(t + s(5)))), t + s(30));
    }

    #[test]
    fn own_data_excluded_files_and_reads_are_not_changes() {
        let root = Path::new("/home/docs");
        let data = Path::new("/home/docs/index");
        let rules = Rules::new(&[], &["**/node_modules/**".into()], 10, false).unwrap();
        let ev = |kind, paths: &[&str]| {
            paths
                .iter()
                .fold(Event::new(kind), |e, p| e.add_path(PathBuf::from(p)))
        };
        let new = EventKind::Create(CreateKind::File);
        let hit = |e: &Event| relevant(root, data, &rules, e);
        assert!(hit(&ev(new, &["/home/docs/a.txt"])));
        assert!(hit(&ev(new, &["/home/docs/new-folder"])));
        assert!(!hit(&ev(new, &["/home/docs/index/index.sqlite-wal"])));
        assert!(!hit(&ev(new, &["/home/docs/.cache/a.txt"])));
        assert!(!hit(&ev(new, &["/home/docs/x/node_modules/a.txt"])));
        assert!(hit(&ev(
            new,
            &["/home/docs/.cache/a.txt", "/home/docs/b.txt"]
        )));
        assert!(!hit(&ev(
            EventKind::Access(AccessKind::Any),
            &["/home/docs/a.txt"]
        )));
        assert!(hit(&Event::new(EventKind::Other).set_flag(Flag::Rescan)));
    }

    #[test]
    fn a_folder_that_cannot_be_watched_reports_why() {
        let d = tempfile::tempdir().unwrap();
        let w = Watches::new(d.path().join("data"));
        w.reconcile(vec![Want {
            id: 1,
            root: d.path().join("missing"),
            rules: Rules::new(&[], &[], 1, false).unwrap(),
            key: String::new(),
        }]);
        assert_eq!(w.state(1).unwrap().unwrap_err().code, "failed");
        w.reconcile(vec![]);
        assert_eq!(w.state(1), None);
        assert_eq!(
            failed(&notify::Error::new(notify::ErrorKind::MaxFilesWatch)).code,
            "limit"
        );
    }
}
