use chrono::{DateTime, Utc};
use semver::Version;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use crate::error::{Error, ErrorInfo, Result};
use crate::hub::{Hub, Outcome, Stage};

const KEEP_FINISHED: usize = 50;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ItemState {
    Queued,
    Running,
    Done,
    Failed,
    Cancelled,
    Interrupted,
}

impl ItemState {
    pub fn finished(self) -> bool {
        !matches!(self, ItemState::Queued | ItemState::Running)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct QueueItem {
    pub item: u64,
    pub app: String,
    pub name: String,
    pub version: Version,
    pub size: u64,
    pub kind: crate::catalog::ArtifactKind,
    pub state: ItemState,
    #[serde(default)]
    pub stage: Option<Stage>,
    #[serde(default)]
    pub done: u64,
    #[serde(default)]
    pub total: u64,
    #[serde(default)]
    pub error: Option<ErrorInfo>,
    #[serde(default)]
    pub result: Option<String>,
    pub added: DateTime<Utc>,
    #[serde(default)]
    pub finished: Option<DateTime<Utc>>,
    pub metadata: String,
    #[serde(default)]
    pub cancel: bool,
    #[serde(default)]
    pub pid: Option<u32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Queue {
    pub items: Vec<QueueItem>,
    #[serde(default)]
    pub next: u64,
    #[serde(default)]
    pub paused: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Restored {
    pub queue: Queue,
    pub kept: usize,
    pub dropped: usize,
    pub interrupted: usize,
    pub reason: Option<String>,
}

impl Queue {
    pub fn active(&self) -> Option<&QueueItem> {
        self.items.iter().find(|i| i.state == ItemState::Running)
    }

    pub fn pending(&self) -> usize {
        self.items
            .iter()
            .filter(|i| i.state == ItemState::Queued)
            .count()
    }

    fn get_mut(&mut self, item: u64) -> Result<&mut QueueItem> {
        self.items
            .iter_mut()
            .find(|i| i.item == item)
            .ok_or_else(|| Error::NotFound(format!("queue item {item}")))
    }

    fn trim(&mut self) {
        let finished = self.items.iter().filter(|i| i.state.finished()).count();
        let mut drop = finished.saturating_sub(KEEP_FINISHED);
        self.items.retain(|i| {
            if drop > 0 && i.state.finished() {
                drop -= 1;
                false
            } else {
                true
            }
        });
    }
}

fn path(root: &Path) -> PathBuf {
    root.join("queue.json")
}

pub fn read(root: &Path) -> Result<Queue> {
    match fs::read(path(root)) {
        Ok(b) => serde_json::from_slice(&b)
            .map_err(|e| Error::Invalid(format!("queue.json cannot be read: {e}"))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Queue::default()),
        Err(e) => Err(e.into()),
    }
}

fn write(root: &Path, q: &Queue) -> Result<()> {
    let p = path(root);
    let tmp = p.with_extension("json.tmp");
    {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(&serde_json::to_vec_pretty(q)?)?;
        f.sync_all()?;
    }
    fs::rename(tmp, p)?;
    Ok(())
}

pub fn with<T>(root: &Path, f: impl FnOnce(&mut Queue) -> Result<T>) -> Result<T> {
    fs::create_dir_all(root)?;
    let lock = fs::OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .open(root.join("queue.lock"))?;
    lock.lock()?;
    let mut q = read(root)?;
    let before = q.clone();
    let out = f(&mut q)?;
    if q != before {
        q.trim();
        write(root, &q)?;
    }
    Ok(out)
}

pub fn add(
    root: &Path,
    id: &str,
    version: Option<&Version>,
    now: DateTime<Utc>,
) -> Result<QueueItem> {
    let hub = Hub::open(root)?;
    let v = hub.catalog(now)?;
    let plan = hub.plan(&v.catalog, id, version)?;
    if let crate::hub::PublisherKeys::Refused {
        signers, allowed, ..
    } = hub.config.publisher_check(id, &v.key_ids)
    {
        return Err(Error::Publisher(format!(
            "{id}: the update metadata is signed by {}; allowed for this application: {}",
            signers.join(", "),
            allowed.join(", ")
        )));
    }
    let metadata = hub.metadata_fingerprint();
    with(root, |q| {
        if q.items
            .iter()
            .any(|i| i.app == id && matches!(i.state, ItemState::Queued | ItemState::Running))
        {
            return Err(Error::Refused(format!(
                "{id} is already in the download queue"
            )));
        }
        q.next += 1;
        let item = QueueItem {
            item: q.next,
            app: id.into(),
            name: plan.app.name.clone(),
            version: plan.release.version.clone(),
            size: plan.artifact.size,
            kind: plan.artifact.kind.clone(),
            state: ItemState::Queued,
            stage: None,
            done: 0,
            total: plan.artifact.size,
            error: None,
            result: None,
            added: now,
            finished: None,
            metadata: metadata.clone(),
            cancel: false,
            pid: None,
        };
        q.items.push(item.clone());
        Ok(item)
    })
}

pub fn cancel(root: &Path, item: u64, now: DateTime<Utc>) -> Result<Queue> {
    with(root, |q| {
        let i = q.get_mut(item)?;
        match i.state {
            ItemState::Queued => {
                i.state = ItemState::Cancelled;
                i.finished = Some(now);
            }
            ItemState::Running => i.cancel = true,
            _ => {}
        }
        Ok(())
    })?;
    read(root)
}

pub fn retry(root: &Path, item: u64) -> Result<Queue> {
    with(root, |q| {
        let app = q.get_mut(item)?.app.clone();
        if q.items.iter().any(|i| {
            i.app == app
                && i.item != item
                && matches!(i.state, ItemState::Queued | ItemState::Running)
        }) {
            return Err(Error::Refused(format!(
                "{app} is already in the download queue"
            )));
        }
        let i = q.get_mut(item)?;
        if !matches!(
            i.state,
            ItemState::Failed | ItemState::Cancelled | ItemState::Interrupted
        ) {
            return Err(Error::Refused(format!(
                "queue item {item} is {:?}; only failed, cancelled or interrupted downloads can be retried",
                i.state
            )
            .to_lowercase()));
        }
        i.state = ItemState::Queued;
        i.error = None;
        i.result = None;
        i.finished = None;
        i.cancel = false;
        i.stage = None;
        i.done = 0;
        Ok(())
    })?;
    read(root)
}

pub fn clear(root: &Path) -> Result<Queue> {
    with(root, |q| {
        q.items.retain(|i| !i.state.finished());
        Ok(())
    })?;
    read(root)
}

pub fn pause(root: &Path, paused: bool) -> Result<Queue> {
    with(root, |q| {
        q.paused = paused;
        Ok(())
    })?;
    read(root)
}

pub fn restore(root: &Path, now: DateTime<Utc>) -> Result<Restored> {
    let hub = Hub::open(root)?;
    let current = hub.catalog(now).map(|_| hub.metadata_fingerprint());
    let holder = crate::hub::acquire_lock(root, "check the download queue");
    let idle = holder.is_ok();
    let reason = match &current {
        Ok(_) => "the update metadata changed since the downloads were queued".to_string(),
        Err(Error::Expired(t)) => format!(
            "the update metadata expired at {}",
            t.format("%Y-%m-%d %H:%M UTC")
        ),
        Err(e) => format!(
            "the update metadata cannot be used: {}",
            crate::error::redact(&e.to_string())
        ),
    };
    let mut out = Restored {
        queue: Queue::default(),
        kept: 0,
        dropped: 0,
        interrupted: 0,
        reason: None,
    };
    with(root, |q| {
        for i in &mut q.items {
            match i.state {
                ItemState::Running if idle => {
                    i.state = ItemState::Interrupted;
                    i.finished = Some(now);
                    i.error = Some(ErrorInfo::new(
                        "OH-INTERRUPTED",
                        "OpenHub was closed while this download was running; the partial state was cleaned up",
                    ));
                    out.interrupted += 1;
                }
                ItemState::Queued => match &current {
                    Ok(fp) if *fp == i.metadata => out.kept += 1,
                    _ => {
                        i.state = ItemState::Cancelled;
                        i.finished = Some(now);
                        i.error = Some(ErrorInfo::new(
                            "OH-REFUSED",
                            format!("removed from the queue after a restart: {reason}"),
                        ));
                        out.dropped += 1;
                    }
                },
                _ => {}
            }
        }
        if out.kept > 0 {
            q.paused = true;
        }
        Ok(())
    })?;
    drop(holder);
    if out.dropped > 0 {
        out.reason = Some(reason);
    }
    out.queue = read(root)?;
    Ok(out)
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Ran {
    pub item: Option<QueueItem>,
    pub queue: Queue,
}

pub fn run_next(
    root: &Path,
    cancel: &AtomicBool,
    now: impl Fn() -> DateTime<Utc>,
    mut progress: impl FnMut(&QueueItem),
) -> Result<Ran> {
    let pid = std::process::id();
    let picked = with(root, |q| {
        if q.paused || q.active().is_some() {
            return Ok(None);
        }
        let Some(i) = q.items.iter_mut().find(|i| i.state == ItemState::Queued) else {
            return Ok(None);
        };
        i.state = ItemState::Running;
        i.pid = Some(pid);
        i.cancel = false;
        i.stage = Some(Stage::Download);
        i.done = 0;
        Ok(Some(i.clone()))
    })?;
    let Some(mut item) = picked else {
        return Ok(Ran {
            item: None,
            queue: read(root)?,
        });
    };
    cancel.store(false, Ordering::Relaxed);
    let mut last = std::time::Instant::now();
    let mut last_stage = None;
    let res = (|| -> Result<Outcome> {
        let mut hub = Hub::open(root)?;
        let v = hub.catalog(now())?;
        let plan = hub.plan(&v.catalog, &item.app, Some(&item.version))?;
        hub.execute_staged(&plan, &v, cancel, |stage, done, total| {
            item.stage = Some(stage);
            item.done = done;
            item.total = total;
            progress(&item);
            if last_stage != Some(stage) || last.elapsed() >= std::time::Duration::from_millis(250)
            {
                last = std::time::Instant::now();
                last_stage = Some(stage);
                let snapshot = item.clone();
                let stop = with(root, |q| {
                    let i = q.get_mut(snapshot.item)?;
                    i.stage = snapshot.stage;
                    i.done = snapshot.done;
                    i.total = snapshot.total;
                    Ok(i.cancel)
                })
                .unwrap_or(false);
                if stop {
                    cancel.store(true, Ordering::Relaxed);
                }
            }
        })
    })();
    let finished = now();
    let (state, error, result) = match &res {
        Ok(Outcome::Installed { path, .. }) => {
            (ItemState::Done, None, Some(path.display().to_string()))
        }
        Ok(Outcome::InstallerReady { path, .. }) => {
            (ItemState::Done, None, Some(path.display().to_string()))
        }
        Err(Error::Cancelled) => (ItemState::Cancelled, Some(Error::Cancelled.info()), None),
        Err(e @ Error::Busy(_)) => (ItemState::Queued, Some(e.info()), None),
        Err(e) => (ItemState::Failed, Some(e.info()), None),
    };
    with(root, |q| {
        let i = q.get_mut(item.item)?;
        i.state = state;
        i.error = error.clone();
        i.result = result.clone();
        i.pid = None;
        i.cancel = false;
        if state.finished() {
            i.finished = Some(finished);
        } else {
            i.stage = None;
            i.done = 0;
        }
        Ok(())
    })?;
    let queue = read(root)?;
    let item = queue.items.iter().find(|i| i.item == item.item).cloned();
    if let Err(e @ Error::Busy(_)) = res {
        return Err(e);
    }
    Ok(Ran { item, queue })
}
