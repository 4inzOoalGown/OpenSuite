use crate::config::{
    Approval, Device, FileLock, Folder, Pause, PausedDelete, PendingFolder, Store,
};
use crate::discovery::{Discovery, Registry};
use crate::identity::Identity;
use crate::index::{self, Index};
use crate::journal::{self, Journal};
use crate::limit::Bucket;
use crate::proto::{self, Hello, Offer, Req, Resp, PROTOCOL};
use crate::select::{self, Selection};
use crate::stats::{self, Failure, FolderReport, Session};
use crate::sync::{self, Action, Applier, Fetcher, Progress};
use crate::tls::{self, Trust};
use crate::watch::{Failed, Watches};
use crate::{now_ms, versions, Error, Result};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{Read, Seek, SeekFrom};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use tokio::sync::watch;
use tokio::task::JoinSet;

pub const MARKER: &str = "folder.json";
const HELLO_TIMEOUT: Duration = Duration::from_secs(30);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const HEAD_START: Duration = Duration::from_secs(2);
const STAGGER: Duration = Duration::from_millis(250);
const RECONCILE: Duration = Duration::from_secs(5);
const DISCOVERY_RETRY: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Serialize)]
pub struct LiveView {
    pub id: String,
    pub device: String,
    pub outgoing: bool,
    pub started: i64,
    pub folder: String,
    pub file: String,
    pub bytes_in: u64,
    pub bytes_out: u64,
    pub done_files: u64,
    pub total_files: u64,
}

struct Live {
    device: String,
    outgoing: bool,
    started: i64,
    folder: Mutex<String>,
    progress: Mutex<Arc<Progress>>,
    bytes_in_done: AtomicU64,
    shared: Arc<Shared>,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct DeviceState {
    pub last_error: Option<String>,
    pub last_error_code: Option<String>,
    pub last_attempt: Option<i64>,
}

struct Shared {
    hello: watch::Sender<Option<Hello>>,
    ready: watch::Sender<bool>,
    done: watch::Sender<bool>,
    bytes_out: AtomicU64,
    blocks_out: AtomicU64,
    served: Mutex<HashMap<String, Arc<HashSet<String>>>>,
}

impl Shared {
    fn new() -> Shared {
        Shared {
            hello: watch::channel(None).0,
            ready: watch::channel(false).0,
            done: watch::channel(false).0,
            bytes_out: AtomicU64::new(0),
            blocks_out: AtomicU64::new(0),
            served: Mutex::new(HashMap::new()),
        }
    }
}

#[derive(Debug)]
struct ConfigTrust {
    store: Store,
    own: String,
    refused: Arc<Mutex<Vec<(String, Instant)>>>,
}

impl Trust for ConfigTrust {
    fn allows(&self, id: &str) -> bool {
        id != self.own
            && self
                .store
                .load()
                .ok()
                .and_then(|c| c.device(id).map(|d| !d.paused))
                .unwrap_or(false)
    }
    fn refused(&self, id: &str) {
        let mut r = lock(&self.refused);
        r.retain(|(_, t)| t.elapsed() < Duration::from_secs(30));
        if r.len() < 64 {
            r.push((id.to_string(), Instant::now()));
        }
    }
}

#[derive(Default)]
struct DiscoveryState {
    active: Option<Discovery>,
    error: Option<String>,
    tried: Option<Instant>,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct DiscoveryView {
    pub running: bool,
    pub announcing: bool,
    pub error: Option<String>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

pub struct Node {
    pub data: PathBuf,
    pub store: Store,
    pub identity: Arc<Identity>,
    rt: Option<tokio::runtime::Runtime>,
    endpoint: Mutex<Option<quinn::Endpoint>>,
    listening: Mutex<Option<SocketAddr>>,
    pub up: Arc<Bucket>,
    pub down: Arc<Bucket>,
    locks: Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
    live: Mutex<BTreeMap<String, Arc<Live>>>,
    active: Mutex<HashSet<String>>,
    states: Mutex<HashMap<String, DeviceState>>,
    refused: Arc<Mutex<Vec<(String, Instant)>>>,
    wake: tokio::sync::Notify,
    refresh: tokio::sync::Notify,
    watching: AtomicBool,
    watches: Watches,
    unsent: Mutex<HashMap<String, HashSet<String>>>,
    discovery: Mutex<DiscoveryState>,
    pub found: Arc<Registry>,
    stopped: AtomicBool,
    seq: AtomicU64,
}

impl Drop for Node {
    fn drop(&mut self) {
        if let Some(ep) = lock(&self.endpoint).take() {
            ep.close(0u32.into(), b"shutdown");
        }
        if let Some(rt) = self.rt.take() {
            rt.shutdown_background();
        }
    }
}

pub struct FolderGuard {
    _inner: tokio::sync::OwnedMutexGuard<()>,
    _file: FileLock,
}

fn marker_ok(f: &Folder) -> Result<()> {
    let root = f.root();
    if !root.is_dir() {
        return Err(Error::new(
            "folder_missing",
            format!("folder {} does not exist", root.display()),
        )
        .with("path", f.path.clone()));
    }
    let m = index::meta_dir(&root).join(MARKER);
    let v: Option<serde_json::Value> = crate::read_json(&m)?;
    match v {
        Some(v) if v["id"] == f.id.as_str() => Ok(()),
        Some(_) => Err(Error::new(
            "folder_in_use",
            "the folder belongs to another OpenSync folder ID",
        )
        .with("path", f.path.clone())),
        None => Err(Error::new(
            "marker_missing",
            "the .opensync marker is missing; the folder may be unmounted",
        )
        .with("path", f.path.clone())),
    }
}

pub fn write_marker(root: &Path, id: &str) -> Result<()> {
    let m = index::meta_dir(root).join(MARKER);
    let v: Option<serde_json::Value> = crate::read_json(&m)?;
    if let Some(v) = v {
        if v["id"] != id {
            return Err(Error::new(
                "folder_in_use",
                "the folder belongs to another OpenSync folder ID",
            )
            .with("path", root.display().to_string()));
        }
        return Ok(());
    }
    crate::write_atomic(
        &m,
        serde_json::json!({ "id": id, "created": now_ms() })
            .to_string()
            .as_bytes(),
    )
}

async fn request(conn: &quinn::Connection, req: &Req) -> Result<Resp> {
    let (mut s, mut r) = conn
        .open_bi()
        .await
        .map_err(|e| Error::net(e.to_string()))?;
    proto::write(&mut s, req).await?;
    let _ = s.finish();
    proto::read(&mut r).await
}

fn others<'a>(f: &'a Folder, peer: &'a str) -> impl Iterator<Item = String> + 'a {
    f.shares
        .iter()
        .filter(move |s| s.device != peer)
        .map(|s| s.device.clone())
}

fn refuse(code: &str, message: &str) -> Resp {
    Resp::Err {
        code: code.into(),
        message: message.into(),
    }
}

impl Node {
    pub fn open(data: &Path) -> Result<Arc<Node>> {
        std::fs::create_dir_all(data).map_err(|e| Error::io(data, &e))?;
        let identity = Arc::new(Identity::load_or_create(data)?);
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("opensync")
            .enable_all()
            .build()
            .map_err(|e| Error::new("runtime", e.to_string()))?;
        let store = Store::new(data);
        let cfg = store.load()?;
        Ok(Arc::new(Node {
            data: data.to_path_buf(),
            store,
            identity,
            rt: Some(rt),
            endpoint: Mutex::new(None),
            listening: Mutex::new(None),
            up: Arc::new(Bucket::new(cfg.limits.up_kib * 1024)),
            down: Arc::new(Bucket::new(cfg.limits.down_kib * 1024)),
            locks: Mutex::new(HashMap::new()),
            live: Mutex::new(BTreeMap::new()),
            active: Mutex::new(HashSet::new()),
            states: Mutex::new(HashMap::new()),
            refused: Arc::new(Mutex::new(vec![])),
            wake: tokio::sync::Notify::new(),
            refresh: tokio::sync::Notify::new(),
            watching: AtomicBool::new(false),
            watches: Watches::default(),
            unsent: Mutex::new(HashMap::new()),
            discovery: Mutex::new(DiscoveryState::default()),
            found: Arc::new(Registry::default()),
            stopped: AtomicBool::new(false),
            seq: AtomicU64::new(0),
        }))
    }

    fn rt(&self) -> &tokio::runtime::Runtime {
        self.rt.as_ref().expect("runtime")
    }

    pub fn block_on<F: std::future::Future>(&self, f: F) -> F::Output {
        self.rt().block_on(f)
    }

    pub fn id(&self) -> &str {
        &self.identity.id
    }

    pub fn listening(&self) -> Option<SocketAddr> {
        *lock(&self.listening)
    }

    pub fn device_states(&self) -> HashMap<String, DeviceState> {
        lock(&self.states).clone()
    }

    pub fn live(&self) -> Vec<LiveView> {
        lock(&self.live)
            .iter()
            .map(|(id, l)| {
                let p = lock(&l.progress).clone();
                let file = lock(&p.file).clone();
                LiveView {
                    id: id.clone(),
                    device: l.device.clone(),
                    outgoing: l.outgoing,
                    started: l.started,
                    folder: lock(&l.folder).clone(),
                    file,
                    bytes_in: l.bytes_in_done.load(Ordering::Relaxed)
                        + p.bytes_in.load(Ordering::Relaxed),
                    bytes_out: l.shared.bytes_out.load(Ordering::Relaxed),
                    done_files: p.done_files.load(Ordering::Relaxed),
                    total_files: p.total_files.load(Ordering::Relaxed),
                }
            })
            .collect()
    }

    pub fn apply_limits(&self) -> Result<()> {
        let c = self.store.load()?;
        self.up.set_rate(c.limits.up_kib * 1024);
        self.down.set_rate(c.limits.down_kib * 1024);
        Ok(())
    }

    pub fn listen(self: &Arc<Self>, addr: SocketAddr) -> Result<SocketAddr> {
        if let Some(a) = self.listening() {
            return Ok(a);
        }
        let trust = ConfigTrust {
            store: self.store.clone(),
            own: self.identity.id.clone(),
            refused: self.refused.clone(),
        };
        let sc = tls::server_config(&self.identity, Arc::new(trust))?;
        let ep = {
            let _g = self.rt().enter();
            quinn::Endpoint::server(sc, addr).map_err(|e| {
                Error::new("listen_failed", format!("cannot listen on {addr}: {e}"))
                    .with("address", addr.to_string())
            })?
        };
        let local = ep.local_addr().map_err(|e| Error::net(e.to_string()))?;
        *lock(&self.endpoint) = Some(ep.clone());
        *lock(&self.listening) = Some(local);
        let me = self.clone();
        self.rt().spawn(async move { me.accept_loop(ep).await });
        Ok(local)
    }

    pub fn start_background(self: &Arc<Self>) {
        let me = self.clone();
        self.rt().spawn(async move { me.background().await });
        let me = self.clone();
        self.rt().spawn(async move { me.attend().await });
    }

    pub fn refresh(&self) {
        self.refresh.notify_one();
    }

    pub fn watch_state(&self, folder: &str) -> Option<std::result::Result<(), Failed>> {
        self.watches.state(folder)
    }

    pub fn discovery(&self) -> DiscoveryView {
        let d = lock(&self.discovery);
        DiscoveryView {
            running: d.active.is_some(),
            announcing: d.active.as_ref().is_some_and(|a| a.announcing),
            error: d.error.clone(),
        }
    }

    pub fn wake(&self) {
        self.wake.notify_one();
    }

    pub fn stop(&self) {
        self.stopped.store(true, Ordering::SeqCst);
        self.wake.notify_one();
        self.refresh.notify_one();
        if let Some(d) = lock(&self.discovery).active.take() {
            d.stop();
        }
        if let Some(ep) = lock(&self.endpoint).take() {
            ep.close(0u32.into(), b"shutdown");
        }
        *lock(&self.listening) = None;
    }

    async fn background(self: Arc<Self>) {
        tokio::time::sleep(Duration::from_millis(500)).await;
        loop {
            if self.stopped.load(Ordering::SeqCst) {
                break;
            }
            let cfg = match self.store.load() {
                Ok(c) => c,
                Err(_) => {
                    tokio::time::sleep(Duration::from_secs(10)).await;
                    continue;
                }
            };
            for d in cfg.devices.iter().filter(|d| !d.paused) {
                if cfg.folders.iter().any(|f| f.share(&d.id).is_some()) && self.reachable(d) {
                    let _ = self.clone().sync_device(d.clone(), None, false).await;
                }
            }
            let wait = Duration::from_secs(cfg.interval_secs.max(2));
            tokio::select! {
                _ = tokio::time::sleep(wait) => {}
                _ = self.wake.notified() => {}
            }
        }
    }

    fn reachable(&self, d: &Device) -> bool {
        !d.address.is_empty() || d.last_address.is_some() || !self.found.addresses(&d.id).is_empty()
    }

    async fn attend(self: Arc<Self>) {
        let mut next = Instant::now();
        loop {
            if self.stopped.load(Ordering::SeqCst) {
                self.watching.store(false, Ordering::SeqCst);
                self.watches.reconcile(vec![]);
                break;
            }
            if Instant::now() >= next {
                let me = self.clone();
                let _ = tokio::task::spawn_blocking(move || me.reconcile()).await;
                next = Instant::now() + RECONCILE;
            }
            for folder in self.watches.take_due() {
                self.folder_changed(&folder).await;
            }
            let until = self.watches.next_due().map_or(next, |d| d.min(next));
            tokio::select! {
                _ = tokio::time::sleep_until(until.into()) => {}
                _ = self.watches.changed() => {}
                _ = self.refresh.notified() => next = Instant::now(),
            }
        }
    }

    fn reconcile(&self) {
        let Ok(cfg) = self.store.load() else {
            return;
        };
        self.watching.store(cfg.watch, Ordering::SeqCst);
        let want = if cfg.watch {
            cfg.folders
                .iter()
                .filter(|f| !f.shares.is_empty() && marker_ok(f).is_ok())
                .map(|f| (f.id.clone(), f.root()))
                .collect()
        } else {
            lock(&self.unsent).clear();
            vec![]
        };
        self.watches.reconcile(want);

        let listening = self.listening();
        let mut d = lock(&self.discovery);
        let same = d
            .active
            .as_ref()
            .is_some_and(|a| a.name == cfg.device_name && a.listening == listening);
        if cfg.discovery && same {
            return;
        }
        if let Some(a) = d.active.take() {
            a.stop();
            self.found.clear();
        }
        if !cfg.discovery || self.stopped.load(Ordering::SeqCst) {
            *d = DiscoveryState::default();
            return;
        }
        if d.error.is_some() && d.tried.is_some_and(|t| t.elapsed() < DISCOVERY_RETRY) {
            return;
        }
        d.tried = Some(Instant::now());
        match Discovery::start(&cfg.device_name, self.id(), listening, self.found.clone()) {
            Ok(a) => {
                d.active = Some(a);
                d.error = None;
            }
            Err(e) => d.error = Some(e.chars().take(300).collect()),
        }
    }

    fn mark_unsent(&self, folder: &str, devices: impl Iterator<Item = String>) {
        if !self.watching.load(Ordering::SeqCst) {
            return;
        }
        let mut devices = devices.peekable();
        if devices.peek().is_some() {
            lock(&self.unsent)
                .entry(folder.to_string())
                .or_default()
                .extend(devices);
            self.watches.touch(folder);
        }
    }

    async fn folder_changed(self: &Arc<Self>, folder: &str) {
        let Ok(cfg) = self.store.load() else {
            return;
        };
        let Some(f) = cfg.folders.iter().find(|f| f.id == folder) else {
            return;
        };
        if !cfg.watch || f.paused.is_some() {
            return;
        }
        if self.live().iter().any(|l| l.folder == folder) {
            self.watches.touch(folder);
            return;
        }
        let changed = self.differs(f).await.unwrap_or(false);
        let unsent = lock(&self.unsent).remove(folder).unwrap_or_default();
        let mut sessions = JoinSet::new();
        for d in cfg.devices.iter().filter(|d| {
            !d.paused
                && f.share(&d.id).is_some()
                && (changed || unsent.contains(&d.id))
                && self.reachable(d)
        }) {
            sessions.spawn(
                self.clone()
                    .sync_device(d.clone(), Some(folder.to_string()), false),
            );
        }
        while let Some(r) = sessions.join_next().await {
            if let Ok(s) = r {
                if s.error_code.as_deref() == Some("busy") {
                    self.mark_unsent(folder, std::iter::once(s.device));
                }
            }
        }
    }

    async fn differs(&self, f: &Folder) -> Result<bool> {
        marker_ok(f)?;
        let _g = self.lock_folder(f).await?;
        let (root, sel) = (f.root(), Selection::new(&f.ignore, &f.include)?);
        tokio::task::spawn_blocking(move || {
            let mut idx = Index::load(&root)?;
            journal::replay(&root, &mut idx)?;
            index::differs(&root, &idx, &sel)
        })
        .await
        .map_err(|e| Error::new("internal", e.to_string()))?
    }

    async fn accept_loop(self: Arc<Self>, ep: quinn::Endpoint) {
        while let Some(inc) = ep.accept().await {
            let me = self.clone();
            tokio::spawn(async move {
                let addr = inc.remote_address();
                match inc.await {
                    Ok(conn) => match tls::peer_id(&conn) {
                        Some(peer) => {
                            me.session(conn, peer, false, addr, None).await;
                        }
                        None => conn.close(1u32.into(), b"no identity"),
                    },
                    Err(_) => me.note_refused(addr),
                }
            });
        }
    }

    fn note_refused(&self, addr: SocketAddr) {
        let ids: Vec<String> = {
            let mut r = lock(&self.refused);
            let ids = r
                .iter()
                .filter(|(_, t)| t.elapsed() < Duration::from_secs(10))
                .map(|(i, _)| i.clone())
                .collect();
            r.clear();
            ids
        };
        if ids.is_empty() {
            return;
        }
        let _ = self.store.update(|c| {
            for id in ids {
                if c.device(&id).is_none() && id != self.identity.id {
                    c.note_refused(&id, Some(addr.to_string()));
                }
            }
            Ok(())
        });
    }

    async fn resolve(d: &Device) -> Result<SocketAddr> {
        let target = if d.address.trim().is_empty() {
            d.last_address.clone().unwrap_or_default()
        } else {
            d.address.trim().to_string()
        };
        if target.is_empty() {
            return Err(Error::new("no_address", "no address known for this device"));
        }
        let mut it = tokio::net::lookup_host(&target).await.map_err(|e| {
            Error::new("bad_address", format!("{target}: {e}")).with("address", target.clone())
        })?;
        it.next().ok_or_else(|| {
            Error::new("bad_address", format!("{target}: no address"))
                .with("address", target.clone())
        })
    }

    async fn connect(&self, peer: &str, addr: SocketAddr) -> Result<quinn::Connection> {
        let cc = tls::client_config(&self.identity, peer)?;
        let ep = {
            let cur = lock(&self.endpoint).clone();
            match cur {
                Some(ep)
                    if ep
                        .local_addr()
                        .map(|a| a.is_ipv4() == addr.is_ipv4())
                        .unwrap_or(false) =>
                {
                    ep
                }
                _ => {
                    let bind: SocketAddr = if addr.is_ipv4() {
                        "0.0.0.0:0"
                    } else {
                        "[::]:0"
                    }
                    .parse()
                    .expect("addr");
                    quinn::Endpoint::client(bind).map_err(|e| Error::net(e.to_string()))?
                }
            }
        };
        let connecting = ep
            .connect_with(cc, addr, tls::SERVER_NAME)
            .map_err(|e| Error::new("connect_failed", e.to_string()))?;
        match tokio::time::timeout(CONNECT_TIMEOUT, connecting).await {
            Ok(Ok(c)) => Ok(c),
            Ok(Err(e)) => Err(Error::new("connect_failed", format!("{addr}: {e}"))
                .with("address", addr.to_string())),
            Err(_) => Err(Error::new("connect_timeout", format!("{addr}: no answer"))
                .with("address", addr.to_string())),
        }
    }

    async fn connect_any(self: &Arc<Self>, d: &Device) -> Result<(quinn::Connection, SocketAddr)> {
        let own = Self::resolve(d).await;
        let known = own.as_ref().ok().copied();
        let mut addrs: Vec<SocketAddr> = known.into_iter().collect();
        addrs.extend(
            self.found
                .addresses(&d.id)
                .into_iter()
                .filter(|a| Some(*a) != known),
        );
        let mut tries = JoinSet::new();
        for (i, addr) in addrs.into_iter().enumerate() {
            let wait = match (i, known) {
                (0, _) => Duration::ZERO,
                (_, Some(_)) => HEAD_START + STAGGER * (i as u32 - 1),
                _ => STAGGER * i as u32,
            };
            let (me, id) = (self.clone(), d.id.clone());
            tries.spawn(async move {
                tokio::time::sleep(wait).await;
                me.connect(&id, addr)
                    .await
                    .map(|c| (c, addr))
                    .map_err(|e| (i, e))
            });
        }
        let mut first = own.err();
        while let Some(r) = tries.join_next().await {
            match r {
                Ok(Ok(x)) => return Ok(x),
                Ok(Err((i, e))) if first.is_none() || (i == 0 && known.is_some()) => {
                    first = Some(e)
                }
                _ => {}
            }
        }
        Err(first.unwrap_or_else(|| Error::new("no_address", "no address known for this device")))
    }

    pub fn sync_now(
        self: &Arc<Self>,
        device: Option<&str>,
        folder: Option<&str>,
    ) -> Result<Vec<Session>> {
        let cfg = self.store.load()?;
        if let Some(f) = folder {
            cfg.folder(f)?;
        }
        let devs: Vec<Device> = match device {
            Some(id) => vec![cfg
                .device(id)
                .cloned()
                .ok_or_else(|| Error::not_found("device", id))?],
            None => cfg
                .devices
                .iter()
                .filter(|d| !d.paused && cfg.folders.iter().any(|f| f.share(&d.id).is_some()))
                .cloned()
                .collect(),
        };
        self.apply_limits()?;
        let me = self.clone();
        let folder = folder.map(str::to_string);
        Ok(self.block_on(async move {
            let mut out = vec![];
            for d in devs {
                out.push(me.clone().sync_device(d, folder.clone(), true).await);
            }
            out
        }))
    }

    async fn sync_device(
        self: Arc<Self>,
        d: Device,
        only: Option<String>,
        log_failure: bool,
    ) -> Session {
        if !lock(&self.active).insert(d.id.clone()) {
            return Session {
                device: d.id,
                error: Some("a session with this device is already running".into()),
                error_code: Some("busy".into()),
                start: now_ms(),
                end: now_ms(),
                ..Default::default()
            };
        }
        let start = now_ms();
        let s = match self.connect_any(&d).await {
            Ok((conn, addr)) => self.session(conn, d.id.clone(), true, addr, only).await,
            Err(e) => {
                let s = Session {
                    id: format!("{start}-{}", self.seq.fetch_add(1, Ordering::Relaxed)),
                    device: d.id.clone(),
                    device_name: d.name.clone(),
                    address: d.address.clone(),
                    outgoing: true,
                    start,
                    end: now_ms(),
                    ok: false,
                    error: Some(e.message.clone()),
                    error_code: Some(e.code.to_string()),
                    ..Default::default()
                };
                if log_failure {
                    let _ = stats::append(&self.data, &s);
                }
                s
            }
        };
        {
            let mut st = lock(&self.states);
            let e = st.entry(d.id.clone()).or_default();
            e.last_attempt = Some(start);
            e.last_error = s.error.clone();
            e.last_error_code = s.error_code.clone();
        }
        lock(&self.active).remove(&d.id);
        s
    }

    async fn session(
        self: &Arc<Self>,
        conn: quinn::Connection,
        peer: String,
        outgoing: bool,
        addr: SocketAddr,
        only: Option<String>,
    ) -> Session {
        let start = now_ms();
        let id = format!("{start}-{}", self.seq.fetch_add(1, Ordering::Relaxed));
        let shared = Arc::new(Shared::new());
        let live = Arc::new(Live {
            device: peer.clone(),
            outgoing,
            started: start,
            folder: Mutex::new(String::new()),
            progress: Mutex::new(Arc::new(Progress::default())),
            bytes_in_done: AtomicU64::new(0),
            shared: shared.clone(),
        });
        lock(&self.live).insert(id.clone(), live.clone());
        let cfg = self.store.load().unwrap_or_default();
        let mut report = Session {
            id: id.clone(),
            device: peer.clone(),
            device_name: cfg
                .device(&peer)
                .map(|d| d.name.clone())
                .unwrap_or_default(),
            address: addr.to_string(),
            outgoing,
            start,
            ..Default::default()
        };
        let serve = {
            let me = self.clone();
            let (conn, peer, shared) = (conn.clone(), peer.clone(), shared.clone());
            tokio::spawn(async move { me.serve_loop(conn, peer, shared).await })
        };
        let res = self
            .drive(&conn, &peer, &shared, &live, &mut report, only, addr)
            .await;
        match res {
            Ok(()) => report.ok = report.folders.iter().all(|f| f.state == "synced"),
            Err(e) => {
                report.error = Some(e.message.clone());
                report.error_code = Some(e.code.to_string());
            }
        }
        if outgoing || report.error.is_some() {
            conn.close(0u32.into(), b"done");
        } else {
            let _ = tokio::time::timeout(Duration::from_secs(5), conn.closed()).await;
            conn.close(0u32.into(), b"done");
        }
        let _ = serve.await;
        report.bytes_out = shared.bytes_out.load(Ordering::Relaxed);
        report.blocks_out = shared.blocks_out.load(Ordering::Relaxed);
        report.bytes_in = report.folders.iter().map(|f| f.bytes_in).sum();
        report.files_in = report.folders.iter().map(|f| f.files_in).sum();
        report.end = now_ms();
        let _ = stats::append(&self.data, &report);
        lock(&self.live).remove(&id);
        report
    }

    #[allow(clippy::too_many_arguments)]
    async fn drive(
        self: &Arc<Self>,
        conn: &quinn::Connection,
        peer: &str,
        shared: &Arc<Shared>,
        live: &Arc<Live>,
        report: &mut Session,
        only: Option<String>,
        addr: SocketAddr,
    ) -> Result<()> {
        self.apply_limits()?;
        let cfg = self.store.load()?;
        let hello = Hello {
            protocol: PROTOCOL,
            name: cfg.device_name.clone(),
            listen_port: self.listening().map(|a| a.port()),
            folders: cfg
                .folders
                .iter()
                .filter(|f| f.share(peer).is_some())
                .map(|f| Offer {
                    id: f.id.clone(),
                    label: f.label.clone(),
                })
                .collect(),
        };
        match request(conn, &Req::Hello(hello)).await? {
            Resp::Ok => {}
            Resp::Err { code, message } => {
                return Err(Error::new("peer_refused", message).with("peer_code", code))
            }
            _ => return Err(Error::new("protocol", "unexpected answer to hello")),
        }
        let mut rx = shared.hello.subscribe();
        let theirs = tokio::time::timeout(HELLO_TIMEOUT, rx.wait_for(|h| h.is_some()))
            .await
            .map_err(|_| Error::new("protocol", "the peer sent no hello"))?
            .map_err(|_| Error::new("protocol", "session ended"))?
            .clone()
            .expect("hello");
        if theirs.protocol != PROTOCOL {
            return Err(Error::new(
                "protocol_mismatch",
                "the peer speaks another protocol version",
            ));
        }
        let observed = theirs
            .listen_port
            .map(|p| SocketAddr::new(addr.ip(), p).to_string());
        self.store.update(|c| {
            if let Some(d) = c.devices.iter_mut().find(|d| d.id == peer) {
                d.last_seen = Some(now_ms());
                if observed.is_some() {
                    d.last_address = observed.clone();
                }
                if d.name.trim().is_empty() {
                    d.name = theirs.name.chars().take(64).collect();
                }
            }
            let offered: HashSet<&str> = theirs.folders.iter().map(|o| o.id.as_str()).collect();
            c.pending_folders
                .retain(|p| p.device != peer || offered.contains(p.id.as_str()));
            for o in theirs.folders.iter().take(200) {
                let have = c
                    .folders
                    .iter()
                    .any(|f| f.id == o.id && f.share(peer).is_some());
                if have {
                    c.pending_folders
                        .retain(|p| !(p.device == peer && p.id == o.id));
                } else if crate::config::valid_folder_id(&o.id)
                    && !c
                        .pending_folders
                        .iter()
                        .any(|p| p.device == peer && p.id == o.id)
                {
                    c.pending_folders.push(PendingFolder {
                        id: o.id.clone(),
                        label: o.label.chars().take(120).collect(),
                        device: peer.to_string(),
                        at: now_ms(),
                    });
                }
            }
            Ok(())
        })?;
        let offered: HashSet<String> = theirs.folders.iter().map(|o| o.id.clone()).collect();
        let common: Vec<String> = self
            .store
            .load()?
            .folders
            .iter()
            .filter(|f| f.share(peer).is_some() && offered.contains(&f.id))
            .filter(|f| only.as_deref().is_none_or(|o| o == f.id))
            .map(|f| f.id.clone())
            .collect();
        let mut reports: BTreeMap<String, FolderReport> = BTreeMap::new();
        for fid in &common {
            *lock(&live.folder) = fid.clone();
            let mut fr = FolderReport {
                folder: fid.clone(),
                ..Default::default()
            };
            let f = self.store.load()?.folder(fid)?.clone();
            if f.paused.is_some() {
                fr.state = "paused".into();
            } else {
                if let Some(u) = lock(&self.unsent).get_mut(fid) {
                    u.remove(peer);
                }
                match self.scan_folder(&f, &mut fr).await {
                    Ok(r) => {
                        if r.added + r.changed + r.deleted > 0 {
                            self.mark_unsent(fid, others(&f, peer));
                        }
                    }
                    Err(e) => {
                        fr.state = "error".into();
                        fr.failed.push(Failure {
                            path: String::new(),
                            code: e.code.into(),
                            message: e.message,
                        });
                    }
                }
            }
            reports.insert(fid.clone(), fr);
        }
        match request(conn, &Req::Ready).await? {
            Resp::Ok => {}
            _ => return Err(Error::new("protocol", "unexpected answer to ready")),
        }
        let mut ready = shared.ready.subscribe();
        tokio::select! {
            r = ready.wait_for(|v| *v) => { r.map_err(|_| Error::net("session ended"))?; }
            _ = conn.closed() => return Err(Error::net("the peer closed the connection")),
        }
        let mut fatal = None;
        for fid in &common {
            let mut fr = reports.remove(fid).unwrap_or_default();
            if fr.state.is_empty() {
                *lock(&live.folder) = fid.clone();
                let progress = Arc::new(Progress::default());
                *lock(&live.progress) = progress.clone();
                let t0 = now_ms();
                match self
                    .pull_folder(conn, peer, fid, &mut fr, progress.clone())
                    .await
                {
                    Ok(()) => {
                        if fr.state.is_empty() {
                            fr.state = if fr.failed.is_empty() {
                                "synced".into()
                            } else {
                                "incomplete".into()
                            };
                        }
                    }
                    Err(e) => {
                        fr.state = "error".into();
                        fr.failed.push(Failure {
                            path: String::new(),
                            code: e.code.into(),
                            message: e.message.clone(),
                        });
                        if matches!(e.code, "network" | "fault" | "protocol") {
                            fatal = Some(e);
                        }
                    }
                }
                fr.ms = now_ms() - t0;
                if fr.files_in + fr.deleted > 0 {
                    if let Some(f) = self.store.load()?.folders.iter().find(|f| f.id == *fid) {
                        self.mark_unsent(fid, others(f, peer));
                    }
                }
                if fr.conflicts > 0 {
                    self.mark_unsent(fid, std::iter::once(peer.to_string()));
                }
                live.bytes_in_done
                    .fetch_add(progress.bytes_in.load(Ordering::Relaxed), Ordering::Relaxed);
                *lock(&live.progress) = Arc::new(Progress::default());
            }
            report.folders.push(fr);
            if fatal.is_some() {
                break;
            }
        }
        if let Some(e) = fatal {
            return Err(e);
        }
        *lock(&live.folder) = String::new();
        let done_ok = matches!(request(conn, &Req::Done).await, Ok(Resp::Ok));
        let mut done = shared.done.subscribe();
        tokio::select! {
            r = done.wait_for(|v| *v) => { r.map_err(|_| Error::net("session ended"))?; }
            _ = conn.closed() => {
                if !*shared.done.borrow() {
                    return Err(Error::net("the peer closed the connection before it finished"));
                }
            }
        }
        if !done_ok && !*shared.done.borrow() {
            return Err(Error::net(
                "the peer did not confirm the end of the session",
            ));
        }
        Ok(())
    }

    async fn lock_folder(&self, f: &Folder) -> Result<FolderGuard> {
        let m = lock(&self.locks).entry(f.id.clone()).or_default().clone();
        let inner = m.lock_owned().await;
        let path = index::meta_dir(&f.root()).join("lock");
        let deadline = Instant::now() + Duration::from_secs(120);
        loop {
            if let Some(fl) = FileLock::try_acquire(&path)? {
                return Ok(FolderGuard {
                    _inner: inner,
                    _file: fl,
                });
            }
            if Instant::now() > deadline {
                return Err(Error::new(
                    "folder_busy",
                    "another OpenSync process is working on this folder",
                ));
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    pub fn with_folder<T>(
        &self,
        folder: &str,
        f: impl FnOnce(&Folder, &mut Index) -> Result<T>,
    ) -> Result<T> {
        let cfg = self.store.load()?;
        let fo = cfg.folder(folder)?.clone();
        marker_ok(&fo)?;
        let _g = self.block_on(self.lock_folder(&fo))?;
        let root = fo.root();
        let mut idx = Index::load(&root)?;
        journal::replay(&root, &mut idx)?;
        let out = f(&fo, &mut idx)?;
        idx.save(&root)?;
        journal::clear(&root)?;
        Ok(out)
    }

    pub fn scan_now(&self, folder: &str) -> Result<index::ScanReport> {
        let cfg = self.store.load()?;
        let fo = cfg.folder(folder)?.clone();
        let mut fr = FolderReport::default();
        self.block_on(self.scan_folder(&fo, &mut fr))
    }

    async fn scan_folder(&self, f: &Folder, fr: &mut FolderReport) -> Result<index::ScanReport> {
        marker_ok(f)?;
        let _g = self.lock_folder(f).await?;
        let (root, me, guard) = (f.root(), sync::vkey(&self.identity.id), f.guard);
        let sel = Selection::new(&f.ignore, &f.include)?;
        let approved = f
            .approved
            .as_ref()
            .is_some_and(|a| a.reason == "local_mass_deletion");
        let t0 = now_ms();
        let (r, gone) = tokio::task::spawn_blocking(move || {
            let mut idx = Index::load(&root)?;
            journal::replay(&root, &mut idx)?;
            let r = index::scan(
                &root,
                &mut idx,
                &sel,
                &me,
                if approved { None } else { Some(&guard) },
            )?;
            let gone: Vec<PausedDelete> = if r.blocked_deletes > 0 {
                let mut skipped = vec![];
                let found = index::walk(&root, &sel, &mut skipped)?;
                idx.live()
                    .filter(|e| sel.selected(&e.path) && !found.contains_key(&e.path))
                    .take(crate::config::MAX_PAUSE_PATHS)
                    .map(|e| PausedDelete {
                        path: e.path.clone(),
                        version: e.version.clone(),
                    })
                    .collect()
            } else {
                vec![]
            };
            idx.save(&root)?;
            journal::clear(&root)?;
            Ok::<_, Error>((r, gone))
        })
        .await
        .map_err(|e| Error::new("internal", e.to_string()))??;
        fr.scan_ms = now_ms() - t0;
        if approved && r.blocked_deletes == 0 {
            self.store.update(|c| {
                c.folder_mut(&f.id)?.approved = None;
                Ok(())
            })?;
        }
        if r.blocked_deletes > 0 {
            let total = r.files + r.blocked_deletes;
            self.store.update(|c| {
                c.folder_mut(&f.id)?.paused = Some(Pause {
                    reason: "local_mass_deletion".into(),
                    device: None,
                    deletes: r.blocked_deletes,
                    total,
                    at: now_ms(),
                    paths: gone,
                });
                Ok(())
            })?;
            fr.state = "paused".into();
            fr.skipped_deletes = r.blocked_deletes;
        }
        Ok(r)
    }

    async fn pull_folder(
        &self,
        conn: &quinn::Connection,
        peer: &str,
        fid: &str,
        fr: &mut FolderReport,
        progress: Arc<Progress>,
    ) -> Result<()> {
        let f = self.store.load()?.folder(fid)?.clone();
        if f.paused.is_some() {
            fr.state = "paused".into();
            return Ok(());
        }
        marker_ok(&f)?;
        let sel = Selection::new(&f.ignore, &f.include)?;
        let files = match request(conn, &Req::Index { folder: fid.into() }).await? {
            Resp::Index { files } => files,
            Resp::Err { code, message } => {
                fr.state = "remote_unavailable".into();
                fr.failed.push(Failure {
                    path: String::new(),
                    code: format!("peer_{code}"),
                    message,
                });
                return Ok(());
            }
            _ => return Err(Error::new("protocol", "unexpected answer to index request")),
        };
        let _g = self.lock_folder(&f).await?;
        let root = f.root();
        let mut idx = Index::load(&root)?;
        journal::replay(&root, &mut idx)?;
        let mut plan = sync::plan(&idx, &files, &sel, &mut fr.failed);
        if sync::case_insensitive(&root) {
            sync::skip_case_clashes(&mut plan, &idx, &mut fr.failed);
        }
        fr.remote_files = files.len() as u64;
        fr.needed = plan
            .actions
            .iter()
            .filter(|a| !matches!(a, Action::Meta { .. }))
            .count() as u64;
        let existing = idx.live().count() as u64;
        if f.guard.trips(plan.deletes, existing) {
            let ok = f.approved.as_ref().is_some_and(|a| {
                a.reason == "mass_deletion"
                    && a.device.as_deref() == Some(peer)
                    && plan.deletes <= a.deletes
            });
            if !ok {
                let paths = plan
                    .actions
                    .iter()
                    .filter_map(|a| match a {
                        Action::Delete { entry } => Some(PausedDelete {
                            path: entry.path.clone(),
                            version: entry.version.clone(),
                        }),
                        _ => None,
                    })
                    .take(crate::config::MAX_PAUSE_PATHS)
                    .collect();
                self.store.update(|c| {
                    let fo = c.folder_mut(fid)?;
                    fo.approved = None;
                    fo.paused = Some(Pause {
                        reason: "mass_deletion".into(),
                        device: Some(peer.to_string()),
                        deletes: plan.deletes,
                        total: existing,
                        at: now_ms(),
                        paths,
                    });
                    Ok(())
                })?;
                fr.state = "paused".into();
                fr.skipped_deletes = plan.deletes;
                idx.save(&root)?;
                journal::clear(&root)?;
                return Ok(());
            }
        }
        if f.approved
            .as_ref()
            .is_some_and(|a| a.reason == "mass_deletion")
        {
            self.store.update(|c| {
                c.folder_mut(fid)?.approved = None;
                Ok(())
            })?;
        }
        let fetcher = Fetcher {
            conn: conn.clone(),
            folder: fid.to_string(),
            down: self.down.clone(),
            progress,
        };
        let journal = Journal::open(&root)?;
        let res = {
            let mut ap = Applier {
                root: &root,
                idx: &mut idx,
                journal,
                fetch: &fetcher,
                report: fr,
                versioning: f.versioning,
                me: &sync::vkey(&self.identity.id),
            };
            ap.run(plan).await
        };
        idx.save(&root)?;
        journal::clear(&root)?;
        let _ = versions::prune(&root, f.versioning.keep, f.versioning.days, now_ms());
        sync::clean_tmp(&root, 7 * 86_400_000);
        res
    }

    async fn serve_loop(
        self: Arc<Self>,
        conn: quinn::Connection,
        peer: String,
        shared: Arc<Shared>,
    ) {
        while let Ok((s, r)) = conn.accept_bi().await {
            let me = self.clone();
            let (peer, shared) = (peer.clone(), shared.clone());
            tokio::spawn(async move { me.handle(s, r, &peer, &shared).await });
        }
    }

    async fn handle(
        &self,
        mut s: quinn::SendStream,
        mut r: quinn::RecvStream,
        peer: &str,
        shared: &Shared,
    ) {
        let req: Req = match proto::read(&mut r).await {
            Ok(q) => q,
            Err(_) => return,
        };
        let resp = match req {
            Req::Hello(h) => {
                shared.hello.send_replace(Some(h));
                Resp::Ok
            }
            Req::Ready => {
                shared.ready.send_replace(true);
                Resp::Ok
            }
            Req::Done => {
                let _ = proto::write(&mut s, &Resp::Ok).await;
                let _ = s.finish();
                shared.done.send_replace(true);
                return;
            }
            Req::Index { folder } => self.serve_index(&folder, peer, shared),
            Req::Block {
                folder,
                path,
                offset,
                size,
                hash,
            } => match self.read_block(&folder, &path, offset, size, &hash, shared) {
                Ok(data) => {
                    self.up.take(data.len() as u64).await;
                    if proto::write(&mut s, &Resp::Block { size }).await.is_err()
                        || s.write_all(&data).await.is_err()
                    {
                        return;
                    }
                    shared
                        .bytes_out
                        .fetch_add(data.len() as u64, Ordering::Relaxed);
                    shared.blocks_out.fetch_add(1, Ordering::Relaxed);
                    let _ = s.finish();
                    return;
                }
                Err(e) => refuse(e.code, &e.message),
            },
        };
        let _ = proto::write(&mut s, &resp).await;
        let _ = s.finish();
    }

    fn serve_index(&self, folder: &str, peer: &str, shared: &Shared) -> Resp {
        let cfg = match self.store.load() {
            Ok(c) => c,
            Err(e) => return refuse(e.code, &e.message),
        };
        let Ok(f) = cfg.folder(folder) else {
            return refuse("not_shared", "folder not shared with you");
        };
        let Some(share) = f.share(peer) else {
            return refuse("not_shared", "folder not shared with you");
        };
        if f.paused.is_some() {
            return refuse("paused", "the folder is paused on this device");
        }
        if let Err(e) = marker_ok(f) {
            return refuse(e.code, &e.message);
        }
        let sel = match Selection::new(&f.ignore, &f.include) {
            Ok(s) => s,
            Err(e) => return refuse(e.code, &e.message),
        };
        let idx = match Index::load(&f.root()) {
            Ok(i) => i,
            Err(e) => return refuse(e.code, &e.message),
        };
        let files: Vec<index::Entry> = idx
            .files
            .into_values()
            .filter(|e| sel.selected(&e.path) && select::within(&share.include, &e.path))
            .collect();
        let live: HashSet<String> = files
            .iter()
            .filter(|e| !e.deleted)
            .map(|e| e.path.clone())
            .collect();
        lock(&shared.served).insert(folder.to_string(), Arc::new(live));
        Resp::Index { files }
    }

    fn read_block(
        &self,
        folder: &str,
        path: &str,
        offset: u64,
        size: u32,
        hash: &str,
        shared: &Shared,
    ) -> Result<Vec<u8>> {
        let allowed = lock(&shared.served).get(folder).cloned();
        let Some(allowed) = allowed else {
            return Err(Error::new("not_shared", "request the index first"));
        };
        if !allowed.contains(path) || !select::remote_ok(path) || size as usize > index::BLOCK {
            return Err(Error::new("not_shared", "file not shared with you"));
        }
        let cfg = self.store.load()?;
        let f = cfg.folder(folder)?;
        let p = f.root().join(path);
        let mut file =
            std::fs::File::open(&p).map_err(|e| Error::new("block_changed", e.to_string()))?;
        file.seek(SeekFrom::Start(offset))
            .map_err(|e| Error::new("block_changed", e.to_string()))?;
        let mut b = vec![0u8; size as usize];
        file.read_exact(&mut b)
            .map_err(|e| Error::new("block_changed", e.to_string()))?;
        if crate::hex(blake3::hash(&b).as_bytes()) != hash {
            return Err(Error::new(
                "block_changed",
                "the file changed on the sending device",
            ));
        }
        Ok(b)
    }
}

pub fn approve(store: &Store, folder: &str) -> Result<Pause> {
    store.update(|c| {
        let f = c.folder_mut(folder)?;
        if f.paused.as_ref().is_none_or(|p| p.reason == "user") {
            return Err(Error::new("not_paused", "no deletions are held back"));
        }
        let p = f
            .paused
            .take()
            .ok_or_else(|| Error::new("not_paused", "the folder is not paused"))?;
        f.approved = Some(Approval {
            reason: p.reason.clone(),
            device: p.device.clone(),
            deletes: p.deletes,
            at: now_ms(),
        });
        Ok(p)
    })
}
