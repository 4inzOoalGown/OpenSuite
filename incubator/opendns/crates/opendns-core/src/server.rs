use crate::config::{self, Config};
use crate::db::Logger;
use crate::engine::{Engine, Proto};
use crate::exposure;
use crate::filter::{generation_file, Filters};
use crate::tls::Roots;
use crate::{now_ms, updater, write_atomic, Error, Result};
use serde_json::{json, Value};
use std::net::{IpAddr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream, UdpSocket};
use tokio::sync::{watch, Semaphore};

#[derive(Debug, Clone, Default)]
pub struct Options {
    pub confirm_public: bool,
    pub roots: Roots,
    pub status_file: bool,
    pub scheduled_updates: bool,
    pub watch_interval_ms: Option<u64>,
}

impl Options {
    pub fn service() -> Options {
        Options {
            confirm_public: false,
            roots: Roots::system(),
            status_file: true,
            scheduled_updates: true,
            watch_interval_ms: None,
        }
    }
}

pub fn key_path(data: &Path) -> PathBuf {
    data.join("service.key")
}

fn write_key(data: &Path) -> Option<Vec<u8>> {
    use std::io::Write;
    let mut key = vec![0u8; 32];
    crate::tls::provider().secure_random.fill(&mut key).ok()?;
    let path = key_path(data);
    let _ = std::fs::remove_file(&path);
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    o.open(&path).ok()?.write_all(&key).ok()?;
    Some(key)
}

pub fn status_path(data: &Path) -> PathBuf {
    data.join("status.json")
}

#[derive(Default)]
struct Shared {
    restart_required: AtomicBool,
    reload_error: Mutex<Option<String>>,
    last_reload: Mutex<Option<i64>>,
    last_update: Mutex<Option<Value>>,
    updating: AtomicBool,
}

pub struct ServerHandle {
    rt: Option<tokio::runtime::Runtime>,
    stop: watch::Sender<bool>,
    pub engine: Arc<Engine>,
    pub logger: Arc<Logger>,
    pub udp_addr: SocketAddr,
    pub tcp_addr: Option<SocketAddr>,
    pub started: i64,
    pub data: PathBuf,
    shared: Arc<Shared>,
    status_file: bool,
}

fn mtime(p: &Path) -> Option<SystemTime> {
    std::fs::metadata(p).and_then(|m| m.modified()).ok()
}

async fn bind(
    ip: IpAddr,
    port: u16,
    tcp: bool,
) -> std::io::Result<(UdpSocket, Option<TcpListener>)> {
    let mut last = None;
    for _ in 0..if port == 0 { 20 } else { 1 } {
        let udp = UdpSocket::bind(SocketAddr::new(ip, port)).await?;
        if !tcp {
            return Ok((udp, None));
        }
        let p = udp.local_addr()?.port();
        match TcpListener::bind(SocketAddr::new(ip, p)).await {
            Ok(t) => return Ok((udp, Some(t))),
            Err(e) => last = Some(e),
        }
    }
    Err(last.unwrap_or_else(|| std::io::Error::other("bind failed")))
}

impl ServerHandle {
    pub fn start(data: &Path, opts: Options) -> Result<ServerHandle> {
        let cfg = config::load(data)?;
        Self::start_with(data, cfg, opts)
    }

    pub fn start_with(data: &Path, cfg: Config, opts: Options) -> Result<ServerHandle> {
        exposure::check(&cfg.listen, &cfg.exposure, opts.confirm_public)?;
        let mut relaxed = cfg.clone();
        relaxed.exposure.confirm_public = true;
        config::validate(&relaxed)?;
        let ip: IpAddr = cfg
            .listen
            .address
            .trim()
            .parse()
            .map_err(|_| Error::invalid("listen.address", "not an IP address"))?;
        std::fs::create_dir_all(data).map_err(|e| Error::io(data, &e))?;
        let filters = Filters::load(data, &cfg);
        let privacy = Arc::new(std::sync::RwLock::new(cfg.privacy.clone()));
        let logger = Logger::start(data, privacy.clone())?;
        let mut engine = Engine::new(
            cfg.clone(),
            filters,
            opts.roots.clone(),
            Some(logger.clone()),
        );
        engine.privacy = privacy;
        sync_pauses(&engine, data);
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("opendns")
            .enable_all()
            .build()
            .map_err(|e| Error::new("io", e.to_string()))?;
        let (udp, tcp) = rt
            .block_on(bind(ip, cfg.listen.port, cfg.listen.tcp))
            .map_err(|e| {
                let hint = if cfg.listen.port < 1024 {
                    "privileged_port"
                } else {
                    "port_in_use"
                };
                Error::new(
                    "bind_failed",
                    format!("cannot listen on {}:{}: {e}", ip, cfg.listen.port),
                )
                .with("address", ip.to_string())
                .with("port", cfg.listen.port)
                .with("detail", e.to_string())
                .with("hint", hint)
            })?;
        if opts.status_file {
            engine.control_key = write_key(data);
        }
        let engine = Arc::new(engine);
        let udp_addr = udp
            .local_addr()
            .map_err(|e| Error::new("io", e.to_string()))?;
        let tcp_addr = tcp.as_ref().and_then(|t| t.local_addr().ok());
        let (stop, stop_rx) = watch::channel(false);
        let shared = Arc::new(Shared::default());
        let udp = Arc::new(udp);
        rt.spawn(udp_loop(udp, engine.clone(), stop_rx.clone()));
        if let Some(t) = tcp {
            let sem = Arc::new(Semaphore::new(cfg.limits.max_tcp_clients));
            rt.spawn(tcp_loop(t, engine.clone(), sem, stop_rx.clone()));
        }
        let started = now_ms();
        let m = Maint {
            data: data.to_path_buf(),
            engine: engine.clone(),
            shared: shared.clone(),
            roots: opts.roots.clone(),
            listen: cfg.listen.clone(),
            max_tcp: cfg.limits.max_tcp_clients,
            confirm_public: opts.confirm_public,
            status_file: opts.status_file,
            updates: opts.scheduled_updates,
            interval: Duration::from_millis(opts.watch_interval_ms.unwrap_or(2000)),
            udp_addr,
            tcp_addr,
            started,
            logger: logger.clone(),
        };
        if opts.status_file {
            let _ = write_atomic(&status_path(data), m.status().to_string().as_bytes());
        }
        rt.spawn(m.run(stop_rx));
        Ok(ServerHandle {
            rt: Some(rt),
            stop,
            engine,
            logger,
            udp_addr,
            tcp_addr,
            started,
            data: data.to_path_buf(),
            shared,
            status_file: opts.status_file,
        })
    }

    pub fn status(&self) -> Value {
        status_value(
            &self.engine,
            &self.shared,
            &self.logger,
            self.udp_addr,
            self.tcp_addr,
            self.started,
        )
    }

    pub fn runtime(&self) -> &tokio::runtime::Handle {
        self.rt.as_ref().expect("runtime").handle()
    }

    pub fn reload_now(&self) -> Result<()> {
        let cfg = config::load(&self.data)?;
        let filters = Filters::load(&self.data, &cfg);
        self.engine.reload(cfg, filters);
        self.sync_pauses();
        Ok(())
    }

    pub fn sync_pauses(&self) {
        sync_pauses(&self.engine, &self.data);
    }

    pub fn wait_for_signal(&self) {
        self.runtime().block_on(async {
            #[cfg(unix)]
            {
                let mut term =
                    match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
                    {
                        Ok(t) => t,
                        Err(_) => {
                            let _ = tokio::signal::ctrl_c().await;
                            return;
                        }
                    };
                tokio::select! {
                    _ = tokio::signal::ctrl_c() => {}
                    _ = term.recv() => {}
                }
            }
            #[cfg(not(unix))]
            {
                let _ = tokio::signal::ctrl_c().await;
            }
        });
    }

    pub fn stop(mut self) {
        self.shutdown();
    }

    fn shutdown(&mut self) {
        let _ = self.stop.send(true);
        if let Some(rt) = self.rt.take() {
            rt.shutdown_timeout(Duration::from_secs(3));
        }
        if self.status_file {
            let _ = std::fs::remove_file(status_path(&self.data));
            let _ = std::fs::remove_file(key_path(&self.data));
        }
    }
}

impl Drop for ServerHandle {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn sync_pauses(engine: &Engine, data: &Path) {
    let st = engine.state();
    engine
        .pauses
        .sync(data, now_ms(), std::time::Instant::now(), |g| {
            g == crate::pause::ALL || st.group_by_id(g).is_some()
        });
}

fn status_value(
    engine: &Engine,
    shared: &Shared,
    logger: &Logger,
    udp: SocketAddr,
    tcp: Option<SocketAddr>,
    started: i64,
) -> Value {
    let st = engine.state();
    let cache = engine.cache();
    let f = &st.filters;
    json!({
        "pid": std::process::id(),
        "version": crate::VERSION,
        "started": started,
        "heartbeat": now_ms(),
        "udp": udp.to_string(),
        "tcp": tcp.map(|t| t.to_string()),
        "config_revision": st.cfg.revision,
        "counters": engine.counters.view(),
        "cache": {
            "entries": cache.len(),
            "max": st.cfg.cache.max_entries,
            "hits": cache.hits.load(Ordering::Relaxed),
            "misses": cache.misses.load(Ordering::Relaxed),
        },
        "upstreams": engine.upstream_views(),
        "filters": {
            "lists": f.lists.len(),
            "entries": f.entries(),
            "missing": f.load_errors.iter().map(|(id, e)| json!({ "id": id, "error": e })).collect::<Vec<_>>(),
        },
        "restart_required": shared.restart_required.load(Ordering::Relaxed),
        "reload_error": shared.reload_error.lock().unwrap_or_else(|e| e.into_inner()).clone(),
        "last_reload": *shared.last_reload.lock().unwrap_or_else(|e| e.into_inner()),
        "last_update": shared.last_update.lock().unwrap_or_else(|e| e.into_inner()).clone(),
        "updating": shared.updating.load(Ordering::Relaxed),
        "log": {
            "written": logger.written.load(Ordering::Relaxed),
            "dropped": logger.dropped.load(Ordering::Relaxed),
        },
    })
}

struct Maint {
    data: PathBuf,
    engine: Arc<Engine>,
    shared: Arc<Shared>,
    roots: Roots,
    listen: config::Listen,
    max_tcp: usize,
    confirm_public: bool,
    status_file: bool,
    updates: bool,
    interval: Duration,
    udp_addr: SocketAddr,
    tcp_addr: Option<SocketAddr>,
    started: i64,
    logger: Arc<Logger>,
}

impl Maint {
    fn status(&self) -> Value {
        status_value(
            &self.engine,
            &self.shared,
            &self.logger,
            self.udp_addr,
            self.tcp_addr,
            self.started,
        )
    }

    fn reload(&self) {
        let r = config::load(&self.data).and_then(|cfg| {
            exposure::check(&cfg.listen, &cfg.exposure, self.confirm_public)?;
            let mut relaxed = cfg.clone();
            relaxed.exposure.confirm_public = true;
            config::validate(&relaxed)?;
            Ok(cfg)
        });
        match r {
            Ok(cfg) => {
                let restart =
                    cfg.listen != self.listen || cfg.limits.max_tcp_clients != self.max_tcp;
                self.shared
                    .restart_required
                    .store(restart, Ordering::Relaxed);
                let filters = Filters::load(&self.data, &cfg);
                self.engine.reload(cfg, filters);
                *self
                    .shared
                    .reload_error
                    .lock()
                    .unwrap_or_else(|x| x.into_inner()) = None;
                *self
                    .shared
                    .last_reload
                    .lock()
                    .unwrap_or_else(|x| x.into_inner()) = Some(now_ms());
            }
            Err(e) => {
                *self
                    .shared
                    .reload_error
                    .lock()
                    .unwrap_or_else(|x| x.into_inner()) = Some(e.message);
            }
        }
    }

    async fn run(self, mut stop: watch::Receiver<bool>) {
        let cfg_path = config::config_path(&self.data);
        let gen_path = generation_file(&self.data);
        let mut seen = (mtime(&cfg_path), mtime(&gen_path));
        let mut tick: u64 = 0;
        let mut update_task: Option<tokio::task::JoinHandle<()>> = None;
        loop {
            tokio::select! {
                _ = stop.changed() => break,
                _ = tokio::time::sleep(self.interval) => {}
            }
            tick += 1;
            let now = (mtime(&cfg_path), mtime(&gen_path));
            if now != seen {
                seen = now;
                self.reload();
            }
            sync_pauses(&self.engine, &self.data);
            if self.status_file && tick.is_multiple_of(2) {
                let _ = write_atomic(
                    &status_path(&self.data),
                    self.status().to_string().as_bytes(),
                );
            }
            let busy = update_task.as_ref().is_some_and(|t| !t.is_finished());
            if self.updates && !busy && tick % 15 == 1 {
                let cfg = self.engine.state().cfg.clone();
                if updater::due(&self.data, &cfg, now_ms()) {
                    let data = self.data.clone();
                    let roots = self.roots.clone();
                    let shared = self.shared.clone();
                    update_task = Some(tokio::spawn(async move {
                        shared.updating.store(true, Ordering::Relaxed);
                        let r = updater::update_all(&data, &cfg, &roots, None).await;
                        *shared.last_update.lock().unwrap_or_else(|x| x.into_inner()) =
                            Some(json!({ "at": now_ms(), "results": r }));
                        shared.updating.store(false, Ordering::Relaxed);
                    }));
                }
            }
        }
    }
}

async fn udp_loop(sock: Arc<UdpSocket>, engine: Arc<Engine>, mut stop: watch::Receiver<bool>) {
    let mut buf = vec![0u8; 4096];
    loop {
        let r = tokio::select! {
            _ = stop.changed() => break,
            r = sock.recv_from(&mut buf) => r,
        };
        let (n, peer) = match r {
            Ok(x) => x,
            Err(_) => continue,
        };
        let msg = buf[..n].to_vec();
        let engine = engine.clone();
        let sock = sock.clone();
        tokio::spawn(async move {
            if let Some(resp) = engine.handle(&msg, peer.ip(), Proto::Udp).await {
                let _ = sock.send_to(&resp, peer).await;
            }
        });
    }
}

async fn tcp_loop(
    l: TcpListener,
    engine: Arc<Engine>,
    sem: Arc<Semaphore>,
    mut stop: watch::Receiver<bool>,
) {
    loop {
        let r = tokio::select! {
            _ = stop.changed() => break,
            r = l.accept() => r,
        };
        let (s, peer) = match r {
            Ok(x) => x,
            Err(_) => {
                tokio::time::sleep(Duration::from_millis(50)).await;
                continue;
            }
        };
        let Ok(permit) = sem.clone().try_acquire_owned() else {
            drop(s);
            continue;
        };
        let engine = engine.clone();
        tokio::spawn(async move {
            let _ = tcp_conn(s, peer, engine).await;
            drop(permit);
        });
    }
}

async fn tcp_conn(mut s: TcpStream, peer: SocketAddr, engine: Arc<Engine>) -> std::io::Result<()> {
    let _ = s.set_nodelay(true);
    for _ in 0..100 {
        let len = match tokio::time::timeout(Duration::from_secs(10), s.read_u16()).await {
            Ok(Ok(l)) => l as usize,
            _ => return Ok(()),
        };
        let mut buf = vec![0u8; len];
        tokio::time::timeout(Duration::from_secs(10), s.read_exact(&mut buf))
            .await
            .map_err(|_| std::io::Error::other("timeout"))??;
        let Some(resp) = engine.handle(&buf, peer.ip(), Proto::Tcp).await else {
            return Ok(());
        };
        let mut out = Vec::with_capacity(resp.len() + 2);
        out.extend_from_slice(&(resp.len() as u16).to_be_bytes());
        out.extend_from_slice(&resp);
        s.write_all(&out).await?;
    }
    Ok(())
}

pub fn read_status(data: &Path) -> Option<Value> {
    let b = std::fs::read(status_path(data)).ok()?;
    serde_json::from_slice(&b).ok()
}
