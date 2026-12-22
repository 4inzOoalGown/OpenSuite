use crate::code::{self, Invite};
use crate::db::{Db, FileRec, Peer, TransferRec};
use crate::discovery::Discovery;
use crate::identity::{self, Identity};
use crate::paths::{self, Sources};
use crate::proto::{self, Msg, OfferFile, CHUNK, MAX_FILES, MAX_MSG, MAX_TEXT_MSG};
use crate::text::{self, TEXT_MAX};
use crate::tls::{self, Trust};
use crate::{hex, new_id, now_ms, Error, Result};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet, VecDeque};
use std::io::{Read, Seek, SeekFrom, Write};
use std::net::{IpAddr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, RwLock};
use std::time::Duration;
use tokio::sync::{mpsc, oneshot, watch};
use tokio::time::timeout;
use tokio_util::sync::CancellationToken;

pub const SKIP: u64 = u64::MAX;
const PAIR_TIMEOUT: Duration = Duration::from_secs(300);
const OFFER_TIMEOUT: Duration = Duration::from_secs(600);
const INVITE_TTL_MS: i64 = 10 * 60 * 1000;
const TEXT_TIMEOUT: Duration = Duration::from_secs(60);
const MAX_TEXTS: usize = 50;
const MAX_ATTEMPTS: u32 = 3;
const CODE_DONE: u32 = 0;
const CODE_CANCEL: u32 = 1;
const CODE_REFUSED: u32 = 2;
const CODE_ABORT: u32 = 3;
const REASON_PROTOCOL: &[u8] = b"protocol";

#[derive(Debug)]
struct TrustSet {
    paired: RwLock<HashSet<String>>,
    pairing_open: AtomicBool,
    db: Arc<Db>,
}

impl std::fmt::Debug for Db {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Db")
    }
}

impl Trust for TrustSet {
    fn allows(&self, fp: &str) -> bool {
        self.pairing_open.load(Ordering::SeqCst)
            || self
                .paired
                .read()
                .unwrap_or_else(|e| e.into_inner())
                .contains(fp)
    }
    fn refused(&self, fp: &str) {
        self.db.log(
            "unpaired_refused",
            Some(fp),
            json!({ "reason": "not_paired" }),
        );
    }
}

#[cfg(feature = "fault-injection")]
#[derive(Debug)]
pub struct Faults {
    pub abort_after: AtomicU64,
    pub stall_after: AtomicU64,
    pub abort_now: AtomicBool,
    pub corrupt_chunk: AtomicBool,
    pub hashed_files: AtomicU64,
}

#[derive(Debug, Clone, Serialize)]
pub struct PairingView {
    pub id: String,
    pub role: String,
    pub status: String,
    pub peer_name: String,
    pub peer_fp: String,
    pub sas: String,
    pub address: String,
    pub local: Option<bool>,
    pub remote: Option<bool>,
    pub error: Option<Value>,
    pub started: i64,
}

struct Pairing {
    view: PairingView,
    decide: Option<oneshot::Sender<bool>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct OfferItem {
    pub path: String,
    pub size: u64,
    pub dest: String,
    pub offset: u64,
    pub already: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct OfferView {
    pub id: String,
    pub kind: String,
    pub peer_fp: String,
    pub peer_name: String,
    pub sender_name: String,
    pub files: Vec<OfferItem>,
    pub file_count: usize,
    pub dirs: usize,
    pub total: u64,
    pub needed: u64,
    pub dest_root: String,
    pub free_space: Option<u64>,
    pub received: i64,
}

struct PendingOffer {
    view: OfferView,
    decide: Option<oneshot::Sender<bool>>,
}

struct Live {
    rec: Mutex<TransferRec>,
    done: AtomicU64,
    cancel: CancellationToken,
    samples: Mutex<VecDeque<(i64, u64)>>,
}

impl Live {
    fn rec(&self) -> MutexGuard<'_, TransferRec> {
        self.rec.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn status(&self, s: &str) {
        self.rec().status = s.into();
    }
}

struct InviteSt {
    code: String,
    token: [u8; code::TOKEN_BYTES],
    address: SocketAddr,
    expires: i64,
    attempts: u32,
    qr: Option<String>,
}

#[derive(Default)]
struct St {
    server: Option<quinn::Endpoint>,
    listening: Option<SocketAddr>,
    receive: bool,
    server_error: Option<Value>,
    invite: Option<InviteSt>,
    pairing_active: usize,
    pairings: Vec<Pairing>,
    offers: HashMap<String, PendingOffer>,
    live: HashMap<String, Arc<Live>>,
    texts: VecDeque<(String, String)>,
    discovery: Option<Discovery>,
    discovery_error: Option<String>,
}

pub struct Node {
    pub id: Identity,
    pub db: Arc<Db>,
    trust: Arc<TrustSet>,
    st: Mutex<St>,
    #[cfg(feature = "fault-injection")]
    pub faults: Faults,
}

fn net(e: impl std::fmt::Display) -> Error {
    Error::net(e.to_string())
}

fn clean_name(s: &str) -> String {
    let n: String = s.chars().filter(|c| !c.is_control()).take(64).collect();
    let n = n.trim().to_string();
    if n.is_empty() {
        "unnamed device".into()
    } else {
        n
    }
}

fn canonical(a: SocketAddr) -> SocketAddr {
    SocketAddr::new(a.ip().to_canonical(), a.port())
}

pub fn combined_checksum(files: &[FileRec], incoming: bool) -> Option<String> {
    if files.is_empty() {
        return None;
    }
    let mut v: Vec<(&str, &str)> = Vec::new();
    for f in files {
        let h = if incoming {
            f.received_hash.as_deref()?
        } else {
            if f.status != "verified" {
                return None;
            }
            f.hash.as_str()
        };
        v.push((&f.path, h));
    }
    v.sort();
    let mut hasher = blake3::Hasher::new();
    for (p, h) in v {
        hasher.update(p.as_bytes());
        hasher.update(b"\0");
        hasher.update(h.as_bytes());
        hasher.update(b"\n");
    }
    Some(hex(hasher.finalize().as_bytes()))
}

fn hash_file(path: &Path, lives: &[Arc<Live>]) -> Result<(String, u64)> {
    let mut f = std::fs::File::open(path).map_err(|e| Error::io(path, &e))?;
    let mut h = blake3::Hasher::new();
    let mut buf = vec![0u8; CHUNK];
    let mut n = 0u64;
    loop {
        if lives.iter().all(|l| l.cancel.is_cancelled()) {
            return Err(cancelled());
        }
        let r = f.read(&mut buf).map_err(|e| Error::io(path, &e))?;
        if r == 0 {
            break;
        }
        h.update(&buf[..r]);
        n += r as u64;
        for l in lives {
            l.done.fetch_add(r as u64, Ordering::Relaxed);
        }
    }
    Ok((hex(h.finalize().as_bytes()), n))
}

fn fill(f: &mut std::fs::File, buf: &mut [u8]) -> std::io::Result<usize> {
    let mut n = 0;
    while n < buf.len() {
        let r = f.read(&mut buf[n..])?;
        if r == 0 {
            break;
        }
        n += r;
    }
    Ok(n)
}

fn link_or_rename(part: &Path, target: &Path) -> std::io::Result<()> {
    match std::fs::hard_link(part, target) {
        Ok(()) => std::fs::remove_file(part),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Err(e),
        Err(_) => {
            if paths::exists(target) {
                return Err(std::io::Error::from(std::io::ErrorKind::AlreadyExists));
            }
            std::fs::rename(part, target)
        }
    }
}

fn place(part: &Path, first: &Path) -> Result<PathBuf> {
    let parent = first
        .parent()
        .ok_or_else(|| Error::new("unsafe_path", "no parent").with("reason", "outside"))?;
    let name = first.file_name().and_then(|n| n.to_str()).unwrap_or("file");
    let mut target = first.to_path_buf();
    for _ in 0..5 {
        if paths::exists(&target) {
            target = paths::unique(parent, name, &|_| false);
        }
        match link_or_rename(part, &target) {
            Ok(()) => return Ok(target),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(Error::io(&target, &e)),
        }
    }
    Err(Error::new("io", "could not find a free file name"))
}

fn prepare_root(root: &Path) -> Result<()> {
    if !root.is_absolute() {
        return Err(Error::new(
            "bad_download_dir",
            "the download folder is not an absolute path",
        ));
    }
    std::fs::create_dir_all(root).map_err(|e| Error::io(root, &e))?;
    if std::fs::symlink_metadata(root)
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(false)
    {
        return Err(Error::new(
            "bad_download_dir",
            "the download folder is a symbolic link",
        ));
    }
    Ok(())
}

fn prepare_staging(root: &Path, part: &Path) -> Result<()> {
    let staging = root.join(paths::STAGING);
    std::fs::create_dir_all(&staging).map_err(|e| Error::io(&staging, &e))?;
    for x in [staging.as_path(), part] {
        if std::fs::symlink_metadata(x)
            .map(|m| m.file_type().is_symlink())
            .unwrap_or(false)
        {
            return Err(Error::new("unsafe_path", "symbolic link in staging folder")
                .with("reason", "symlink"));
        }
    }
    Ok(())
}

fn cancelled() -> Error {
    Error::new("cancelled", "cancelled")
}

fn status_of(e: &Error) -> &'static str {
    match e.code {
        "cancelled" => "cancelled",
        "cancelled_by_peer" => "cancelled_by_peer",
        "declined" => "declined",
        "network" => "interrupted",
        _ => "failed",
    }
}

fn reader(mut r: quinn::RecvStream, max: usize) -> mpsc::Receiver<Result<Msg>> {
    let (tx, rx) = mpsc::channel(8);
    tokio::spawn(async move {
        loop {
            let m = proto::read_msg_max(&mut r, max).await;
            let end = !matches!(m, Ok(Some(_)));
            let m = match m {
                Ok(Some(m)) => Ok(m),
                Ok(None) => Err(Error::net("control stream closed")),
                Err(e) => Err(e),
            };
            if tx.send(m).await.is_err() || end {
                break;
            }
        }
    });
    rx
}

fn new_rec(peer: &Peer, direction: &str, kind: &str, status: &str, total: u64) -> TransferRec {
    TransferRec {
        id: new_id(),
        kind: kind.into(),
        direction: direction.into(),
        peer_fp: peer.fingerprint.clone(),
        peer_name: peer.name.clone(),
        status: status.into(),
        files: Vec::new(),
        file_count: 0,
        total_bytes: total,
        done_bytes: 0,
        dest: None,
        started: now_ms(),
        finished: None,
        error: None,
    }
}

type Hashed = Option<Result<Arc<Vec<OfferFile>>>>;

enum Outgoing {
    Files(Arc<Sources>, watch::Receiver<Hashed>),
    Text(Arc<str>),
}

struct Planned {
    key: String,
    part: PathBuf,
    fin: PathBuf,
    top: PathBuf,
    offset: u64,
    already: bool,
    rel: String,
}

impl Node {
    pub fn new(id: Identity, db: Arc<Db>) -> Result<Node> {
        let paired = db.peers()?.into_iter().map(|p| p.fingerprint).collect();
        Ok(Node {
            id,
            trust: Arc::new(TrustSet {
                paired: RwLock::new(paired),
                pairing_open: AtomicBool::new(false),
                db: db.clone(),
            }),
            db,
            st: Mutex::new(St::default()),
            #[cfg(feature = "fault-injection")]
            faults: Faults {
                abort_after: AtomicU64::new(u64::MAX),
                stall_after: AtomicU64::new(u64::MAX),
                abort_now: AtomicBool::new(false),
                corrupt_chunk: AtomicBool::new(false),
                hashed_files: AtomicU64::new(0),
            },
        })
    }

    fn st(&self) -> MutexGuard<'_, St> {
        self.st.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn name(&self) -> String {
        self.db
            .settings()
            .map(|s| s.device_name)
            .unwrap_or_else(|_| "OpenTransfer device".into())
    }

    pub fn reload_trust(&self) -> Result<()> {
        let set = self
            .db
            .peers()?
            .into_iter()
            .map(|p| p.fingerprint)
            .collect();
        *self.trust.paired.write().unwrap_or_else(|e| e.into_inner()) = set;
        Ok(())
    }

    pub fn listening(&self) -> Option<SocketAddr> {
        self.st().listening
    }

    fn update_server(self: &Arc<Self>) -> Result<()> {
        let mut st = self.st();
        self.trust
            .pairing_open
            .store(st.invite.is_some(), Ordering::SeqCst);
        let need = st.receive || st.invite.is_some() || st.pairing_active > 0;
        if need && st.server.is_none() {
            let s = self.db.settings()?;
            let ip: IpAddr = s
                .listen_addr
                .parse()
                .map_err(|_| Error::invalid("listen_addr", "not an IP address"))?;
            let cfg = tls::server_config(&self.id, self.trust.clone())?;
            let ep = match quinn::Endpoint::server(cfg, SocketAddr::new(ip, s.port)) {
                Ok(ep) => ep,
                Err(e) => {
                    let err = Error::new(
                        "bind_failed",
                        format!("cannot listen on {ip}:{}: {e}", s.port),
                    )
                    .with("address", format!("{ip}:{}", s.port))
                    .with("detail", e.to_string());
                    st.server_error = serde_json::from_str(&err.to_json()).ok();
                    st.receive = false;
                    return Err(err);
                }
            };
            st.server_error = None;
            st.listening = ep.local_addr().ok();
            let node = self.clone();
            let accept = ep.clone();
            tokio::spawn(async move {
                while let Some(inc) = accept.accept().await {
                    let n = node.clone();
                    tokio::spawn(async move { n.incoming(inc).await });
                }
            });
            st.server = Some(ep);
        } else if !need {
            if let Some(ep) = st.server.take() {
                ep.close(quinn::VarInt::from_u32(CODE_DONE), b"off");
            }
            st.listening = None;
        }
        drop(st);
        self.update_discovery();
        Ok(())
    }

    pub fn set_receive(self: &Arc<Self>, on: bool) -> Result<()> {
        self.st().receive = on;
        let r = self.update_server();
        if r.is_err() {
            self.st().receive = false;
        }
        r
    }

    pub fn update_discovery(&self) {
        let s = match self.db.settings() {
            Ok(s) => s,
            Err(_) => return,
        };
        let mut st = self.st();
        let port = if st.receive {
            st.listening.map(|a| a.port())
        } else {
            None
        };
        if !s.discovery {
            if let Some(d) = st.discovery.take() {
                d.stop();
            }
            st.discovery_error = None;
            return;
        }
        if let Some(d) = &st.discovery {
            if d.announced == port {
                return;
            }
        }
        if let Some(d) = st.discovery.take() {
            d.stop();
        }
        match Discovery::start(&s.device_name, &self.id.fingerprint, port) {
            Ok(d) => {
                st.discovery = Some(d);
                st.discovery_error = None;
            }
            Err(e) => st.discovery_error = Some(e),
        }
    }

    pub fn shutdown(&self) {
        let mut st = self.st();
        for l in st.live.values() {
            l.cancel.cancel();
        }
        if let Some(ep) = st.server.take() {
            ep.close(quinn::VarInt::from_u32(CODE_ABORT), b"shutdown");
        }
        st.listening = None;
        if let Some(d) = st.discovery.take() {
            d.stop();
        }
    }

    pub fn invite_start(self: &Arc<Self>, address: Option<IpAddr>) -> Result<Value> {
        let mut token = [0u8; code::TOKEN_BYTES];
        crate::fill_random(&mut token);
        {
            let mut st = self.st();
            st.invite = Some(InviteSt {
                code: String::new(),
                token,
                address: "0.0.0.0:0".parse().unwrap(),
                expires: now_ms() + INVITE_TTL_MS,
                attempts: 0,
                qr: None,
            });
        }
        if let Err(e) = self.update_server() {
            self.st().invite = None;
            let _ = self.update_server();
            return Err(e);
        }
        let port = self.listening().map(|a| a.port()).unwrap_or(0);
        let ip = match address {
            Some(ip) => ip,
            None => {
                let s = self.db.settings()?;
                let l: IpAddr = s.listen_addr.parse().unwrap_or(IpAddr::from([0, 0, 0, 0]));
                if l.is_unspecified() {
                    local_addresses()
                        .into_iter()
                        .next()
                        .unwrap_or(IpAddr::from([127, 0, 0, 1]))
                } else {
                    l
                }
            }
        };
        let addr = SocketAddr::new(ip, port);
        let inv = Invite {
            addr,
            pin: self.id.fingerprint[..code::PIN_BYTES * 2].to_string(),
            token,
        };
        let c = code::encode(&inv);
        {
            let mut st = self.st();
            if let Some(i) = st.invite.as_mut() {
                i.code = c.clone();
                i.address = addr;
                i.qr = code::qr_svg(&c);
            }
        }
        self.db.log(
            "invite_created",
            None,
            json!({ "address": addr.to_string() }),
        );
        Ok(self.invite_view().unwrap_or(Value::Null))
    }

    pub fn invite_cancel(self: &Arc<Self>) -> Result<()> {
        self.st().invite = None;
        self.update_server()
    }

    fn invite_view(&self) -> Option<Value> {
        let mut st = self.st();
        if st.invite.as_ref().is_some_and(|i| i.expires < now_ms()) {
            st.invite = None;
            self.trust.pairing_open.store(false, Ordering::SeqCst);
        }
        st.invite.as_ref().map(|i| {
            json!({ "code": i.code, "address": i.address.to_string(), "expires": i.expires, "qr_svg": i.qr, "attempts": i.attempts })
        })
    }

    fn pairing_set(&self, id: &str, f: impl FnOnce(&mut Pairing)) {
        let mut st = self.st();
        if let Some(p) = st.pairings.iter_mut().find(|p| p.view.id == id) {
            f(p);
        }
    }

    fn new_pairing(&self, role: &str, address: String) -> String {
        let id = new_id();
        let mut st = self.st();
        st.pairings.push(Pairing {
            view: PairingView {
                id: id.clone(),
                role: role.into(),
                status: "connecting".into(),
                peer_name: String::new(),
                peer_fp: String::new(),
                sas: String::new(),
                address,
                local: None,
                remote: None,
                error: None,
                started: now_ms(),
            },
            decide: None,
        });
        if st.pairings.len() > 20 {
            let pos = st
                .pairings
                .iter()
                .position(|p| p.decide.is_none() && p.view.status != "connecting");
            if let Some(i) = pos {
                st.pairings.remove(i);
            }
        }
        id
    }

    pub fn pair_start(self: &Arc<Self>, c: &str) -> Result<String> {
        let inv = code::decode(c)?;
        if self.id.fingerprint.starts_with(&inv.pin) {
            return Err(Error::new("pair_self", "This is the code of this device"));
        }
        let id = self.new_pairing("joiner", inv.addr.to_string());
        let node = self.clone();
        let pid = id.clone();
        tokio::spawn(async move {
            if let Err(e) = node.clone().pair_out(&pid, inv).await {
                let v: Value = serde_json::from_str(&e.to_json()).unwrap_or(Value::Null);
                node.pairing_set(&pid, |p| {
                    if p.view.status == "connecting" || p.view.status == "confirm" {
                        p.view.status = "failed".into();
                        p.view.error = Some(v);
                    }
                    p.decide = None;
                });
            }
        });
        Ok(id)
    }

    pub fn pair_decide(&self, id: &str, accept: bool) -> Result<()> {
        let tx = {
            let mut st = self.st();
            let p = st
                .pairings
                .iter_mut()
                .find(|p| p.view.id == id)
                .ok_or_else(|| Error::not_found("pairing", id))?;
            if p.view.local.is_some() {
                return Err(Error::new("already_decided", "already decided"));
            }
            p.decide.take()
        };
        match tx {
            Some(tx) => {
                let _ = tx.send(accept);
                Ok(())
            }
            None => Err(Error::new(
                "not_waiting",
                "pairing is not waiting for a decision",
            )),
        }
    }

    pub fn pair_dismiss(&self, id: &str) {
        let mut st = self.st();
        st.pairings
            .retain(|p| p.view.id != id || p.decide.is_some());
    }

    async fn connect(
        &self,
        addr: SocketAddr,
        pin: &str,
        alpn: &[u8],
    ) -> Result<(quinn::Endpoint, quinn::Connection)> {
        let (cfg, seen) = tls::client_config(&self.id, pin, alpn)?;
        let bind: SocketAddr = if addr.is_ipv4() {
            "0.0.0.0:0".parse().unwrap()
        } else {
            "[::]:0".parse().unwrap()
        };
        let ep = quinn::Endpoint::client(bind).map_err(net)?;
        let connecting = ep.connect_with(cfg, addr, tls::SERVER_NAME).map_err(net)?;
        let res = timeout(Duration::from_secs(10), connecting).await;
        let seen = seen.lock().unwrap_or_else(|e| e.into_inner()).clone();
        if let Some(s) = &seen {
            if !s.starts_with(pin) {
                self.db.log(
                    "fingerprint_mismatch",
                    None,
                    json!({ "address": addr.to_string(), "expected": pin, "actual": s }),
                );
                return Err(Error::new(
                    "fingerprint_mismatch",
                    format!("the device at {addr} presented a different key"),
                )
                .with("address", addr.to_string())
                .with("expected", pin)
                .with("actual", s.as_str()));
            }
        }
        match res {
            Ok(Ok(c)) => Ok((ep, c)),
            Err(_) | Ok(Err(quinn::ConnectionError::TimedOut)) => {
                Err(Error::new("unreachable", format!("no answer from {addr}"))
                    .with("address", addr.to_string()))
            }
            Ok(Err(quinn::ConnectionError::ConnectionClosed(c)))
                if (0x100..0x200).contains(&u64::from(c.error_code)) =>
            {
                Err(
                    Error::new("peer_refused", format!("{addr} did not accept this device"))
                        .with("address", addr.to_string()),
                )
            }
            Ok(Err(e)) => Err(net(e).with("address", addr.to_string())),
        }
    }

    async fn incoming(self: Arc<Self>, inc: quinn::Incoming) {
        let conn = match inc.await {
            Ok(c) => c,
            Err(_) => return,
        };
        let Some(fp) = tls::peer_fingerprint(&conn) else {
            conn.close(quinn::VarInt::from_u32(CODE_REFUSED), b"no identity");
            return;
        };
        let alpn = conn
            .handshake_data()
            .and_then(|h| h.downcast::<quinn::crypto::rustls::HandshakeData>().ok())
            .and_then(|h| h.protocol);
        match alpn.as_deref() {
            Some(a) if a == tls::ALPN_PAIR => {
                self.st().pairing_active += 1;
                self.clone().pair_in(conn, fp).await;
                self.st().pairing_active -= 1;
                let _ = self.update_server();
            }
            Some(a) if a == tls::ALPN_TRANSFER => self.transfer_in(conn, fp).await,
            _ => conn.close(quinn::VarInt::from_u32(CODE_REFUSED), b"protocol"),
        }
    }

    async fn pair_in(self: Arc<Self>, conn: quinn::Connection, fp: String) {
        let r: Result<()> = async {
            let (mut s, mut r) = timeout(Duration::from_secs(15), conn.accept_bi())
                .await
                .map_err(|_| Error::net("timeout"))?
                .map_err(net)?;
            let hello = timeout(Duration::from_secs(15), proto::read_msg(&mut r))
                .await
                .map_err(|_| Error::net("timeout"))??;
            let Some(Msg::PairHello { token, name, port }) = hello else {
                return Err(Error::new("protocol", "expected pairing hello"));
            };
            let name = clean_name(&name);
            let remote = canonical(conn.remote_address());
            let outcome: std::result::Result<(), &str> = {
                let mut st = self.st();
                match st.invite.as_mut() {
                    None => Err("no_invite"),
                    Some(i) if i.expires < now_ms() => Err("expired"),
                    Some(i) => {
                        let given = data_encoding::HEXLOWER
                            .decode(token.as_bytes())
                            .unwrap_or_default();
                        if blake3::hash(&given) != blake3::hash(&i.token) {
                            i.attempts += 1;
                            if i.attempts >= MAX_ATTEMPTS {
                                st.invite = None;
                            }
                            Err("wrong_code")
                        } else if fp == self.id.fingerprint {
                            Err("self")
                        } else {
                            st.invite = None;
                            Ok(())
                        }
                    }
                }
            };
            self.trust
                .pairing_open
                .store(self.st().invite.is_some(), Ordering::SeqCst);
            if let Err(reason) = outcome {
                self.db.log(
                    "pair_refused",
                    Some(&fp),
                    json!({ "reason": reason, "name": name, "address": remote.to_string() }),
                );
                proto::write_msg(
                    &mut s,
                    &Msg::PairRefused {
                        reason: reason.into(),
                    },
                )
                .await?;
                let _ = s.finish();
                let _ = timeout(Duration::from_secs(2), s.stopped()).await;
                conn.close(quinn::VarInt::from_u32(CODE_REFUSED), b"refused");
                return Ok(());
            }
            proto::write_msg(&mut s, &Msg::PairOk { name: self.name() }).await?;
            let address = SocketAddr::new(remote.ip(), port);
            let id = self.new_pairing("inviter", address.to_string());
            self.pair_session(&id, conn, s, r, fp.clone(), name, address)
                .await
        }
        .await;
        if let Err(e) = r {
            self.db
                .log("pair_failed", Some(&fp), json!({ "error": e.message }));
        }
    }

    async fn pair_out(self: Arc<Self>, id: &str, inv: Invite) -> Result<()> {
        let (_ep, conn) = self.connect(inv.addr, &inv.pin, tls::ALPN_PAIR).await?;
        let fp = tls::peer_fingerprint(&conn).ok_or_else(|| Error::net("no peer identity"))?;
        let (mut s, mut r) = conn
            .open_bi()
            .await
            .map_err(|e| self.refused_or(&conn, net(e)))?;
        let port = self
            .listening()
            .map(|a| a.port())
            .or_else(|| self.db.settings().ok().map(|s| s.port))
            .unwrap_or(crate::db::DEFAULT_PORT);
        proto::write_msg(
            &mut s,
            &Msg::PairHello {
                token: hex(&inv.token),
                name: self.name(),
                port,
            },
        )
        .await
        .map_err(|e| self.refused_or(&conn, e))?;
        let reply = timeout(Duration::from_secs(15), proto::read_msg(&mut r))
            .await
            .map_err(|_| Error::net("timeout"))?
            .map_err(|e| self.refused_or(&conn, e))?;
        match reply {
            Some(Msg::PairOk { name }) => {
                self.pair_session(id, conn, s, r, fp, clean_name(&name), inv.addr)
                    .await
            }
            Some(Msg::PairRefused { reason }) => {
                self.db.log(
                    "pair_refused_by_peer",
                    Some(&fp),
                    json!({ "reason": reason, "address": inv.addr.to_string() }),
                );
                Err(Error::new(
                    "pair_refused",
                    format!("the other device refused: {reason}"),
                )
                .with("reason", reason))
            }
            _ => Err(Error::new("protocol", "unexpected pairing reply")),
        }
    }

    #[allow(clippy::too_many_arguments)]
    async fn pair_session(
        &self,
        id: &str,
        conn: quinn::Connection,
        mut s: quinn::SendStream,
        mut r: quinn::RecvStream,
        fp: String,
        name: String,
        address: SocketAddr,
    ) -> Result<()> {
        let (tx, mut rx) = oneshot::channel::<bool>();
        let sas = identity::sas(&self.id.fingerprint, &fp);
        self.pairing_set(id, |p| {
            p.view.status = "confirm".into();
            p.view.peer_name = name.clone();
            p.view.peer_fp = fp.clone();
            p.view.sas = sas.clone();
            p.view.address = address.to_string();
            p.decide = Some(tx);
        });
        let (rtx, mut rrx) = oneshot::channel();
        tokio::spawn(async move {
            let _ = rtx.send(proto::read_msg(&mut r).await);
        });
        let deadline = tokio::time::sleep(PAIR_TIMEOUT);
        tokio::pin!(deadline);
        let mut local: Option<bool> = None;
        let mut remote: Option<bool> = None;
        let mut timed_out = false;
        let mut lost = false;
        loop {
            tokio::select! {
                d = &mut rx, if local.is_none() => {
                    let a = d.unwrap_or(false);
                    local = Some(a);
                    self.pairing_set(id, |p| p.view.local = Some(a));
                    let _ = proto::write_msg(&mut s, &Msg::PairDecision { accept: a }).await;
                    let _ = s.finish();
                }
                m = &mut rrx, if remote.is_none() => {
                    let a = match m {
                        Ok(Ok(Some(Msg::PairDecision { accept }))) => accept,
                        _ => { lost = true; false }
                    };
                    remote = Some(a);
                    if !lost {
                        self.pairing_set(id, |p| p.view.remote = Some(a));
                    }
                }
                _ = &mut deadline => { timed_out = true; }
            }
            if timed_out
                || local == Some(false)
                || remote == Some(false)
                || (local.is_some() && remote.is_some())
            {
                break;
            }
        }
        let status = if local == Some(true) && remote == Some(true) {
            self.db.add_peer(&Peer {
                fingerprint: fp.clone(),
                name: name.clone(),
                address: address.to_string(),
                paired_at: now_ms(),
                last_seen: Some(now_ms()),
            })?;
            self.reload_trust()?;
            self.db.log(
                "paired",
                Some(&fp),
                json!({ "name": name, "address": address.to_string() }),
            );
            "paired"
        } else if timed_out {
            "timeout"
        } else if local == Some(false) {
            "rejected"
        } else if lost {
            "failed"
        } else {
            "rejected_by_peer"
        };
        if status != "paired" {
            self.db.log(
                "pair_not_stored",
                Some(&fp),
                json!({ "name": name, "status": status }),
            );
        }
        self.pairing_set(id, |p| {
            p.view.status = status.into();
            p.decide = None;
            if status == "failed" {
                p.view.error = Some(json!({ "code": "connection_lost", "message": "connection lost", "params": {} }));
            }
        });
        if local.is_none() {
            let _ = proto::write_msg(&mut s, &Msg::PairDecision { accept: false }).await;
            let _ = s.finish();
        }
        let _ = timeout(Duration::from_secs(3), s.stopped()).await;
        conn.close(quinn::VarInt::from_u32(CODE_DONE), b"done");
        Ok(())
    }

    pub fn unpair(&self, fp: &str) -> Result<bool> {
        let r = self.db.remove_peer(fp)?;
        self.reload_trust()?;
        if r {
            self.db.log("unpaired", Some(fp), json!({}));
        }
        Ok(r)
    }

    fn refused_or(&self, conn: &quinn::Connection, e: Error) -> Error {
        if e.code != "network" {
            return e;
        }
        let refused = match conn.close_reason() {
            Some(quinn::ConnectionError::ConnectionClosed(c)) => {
                (0x100..0x200).contains(&u64::from(c.error_code))
            }
            Some(quinn::ConnectionError::ApplicationClosed(c)) => {
                c.error_code == quinn::VarInt::from_u32(CODE_REFUSED)
            }
            _ => false,
        };
        if !refused {
            return e;
        }
        let addr = conn.remote_address().to_string();
        Error::new("peer_refused", format!("{addr} did not accept this device"))
            .with("address", addr)
    }

    fn new_live(&self, rec: TransferRec) -> Arc<Live> {
        let done = rec.done_bytes;
        let l = Arc::new(Live {
            rec: Mutex::new(rec),
            done: AtomicU64::new(done),
            cancel: CancellationToken::new(),
            samples: Mutex::new(VecDeque::new()),
        });
        let id = l.rec().id.clone();
        self.st().live.insert(id, l.clone());
        l
    }

    fn persist(&self, l: &Live) {
        let mut r = l.rec().clone();
        r.done_bytes = l.done.load(Ordering::Relaxed);
        let _ = self.db.save_transfer(&r);
    }

    fn finish(&self, l: &Live, status: &str, err: Option<&Error>) {
        {
            let mut r = l.rec();
            r.status = status.into();
            r.finished = Some(now_ms());
            r.error = err.and_then(|e| serde_json::from_str(&e.to_json()).ok());
        }
        self.persist(l);
        let id = l.rec().id.clone();
        let mut st = self.st();
        st.live.remove(&id);
        st.offers.remove(&id);
    }

    pub fn cancel(&self, id: &str) -> Result<()> {
        let st = self.st();
        if let Some(o) = st.offers.get(id) {
            if o.decide.is_some() {
                drop(st);
                return self.offer_decide(id, false);
            }
        }
        match st.live.get(id) {
            Some(l) => {
                l.cancel.cancel();
                Ok(())
            }
            None => Err(Error::not_found("transfer", id)),
        }
    }

    pub fn offer_decide(&self, id: &str, accept: bool) -> Result<()> {
        let tx = {
            let mut st = self.st();
            let o = st
                .offers
                .get_mut(id)
                .ok_or_else(|| Error::not_found("offer", id))?;
            o.decide.take()
        };
        match tx {
            Some(tx) => {
                let _ = tx.send(accept);
                Ok(())
            }
            None => Err(Error::new(
                "not_waiting",
                "offer is not waiting for a decision",
            )),
        }
    }

    fn recipients(&self, fps: &[String]) -> Result<Vec<Peer>> {
        let mut out: Vec<Peer> = Vec::new();
        for fp in fps {
            if out.iter().any(|p| &p.fingerprint == fp) {
                continue;
            }
            out.push(
                self.db
                    .peer(fp)?
                    .ok_or_else(|| Error::not_found("peer", fp))?,
            );
        }
        if out.is_empty() {
            return Err(Error::required("device"));
        }
        Ok(out)
    }

    pub fn send(self: &Arc<Self>, fps: &[String], sources: &[PathBuf]) -> Result<Vec<String>> {
        let peers = self.recipients(fps)?;
        if sources.is_empty() {
            return Err(Error::required("paths"));
        }
        for p in sources {
            if !p.is_absolute() {
                return Err(Error::new(
                    "not_absolute",
                    format!("not an absolute path: {}", p.display()),
                )
                .with("path", p.display().to_string()));
            }
        }
        let src = Arc::new(paths::collect(sources)?);
        if src.files.is_empty() && src.dirs.is_empty() {
            return Err(Error::new("nothing_to_send", "nothing to send"));
        }
        if src.files.len() > MAX_FILES {
            return Err(
                Error::new("too_many_files", "too many files").with("max", MAX_FILES as u64)
            );
        }
        let files: Vec<FileRec> = src
            .files
            .iter()
            .map(|f| FileRec {
                path: f.rel.clone(),
                size: f.size,
                hash: String::new(),
                status: "queued".into(),
                dest: None,
                offset: 0,
                received_hash: None,
            })
            .collect();
        let total = src.files.iter().map(|f| f.size).sum();
        let lives: Vec<Arc<Live>> = peers
            .iter()
            .map(|peer| {
                let live = self.new_live(TransferRec {
                    files: files.clone(),
                    file_count: files.len() as u64,
                    dest: Some(peer.address.clone()),
                    ..new_rec(peer, "out", "files", "hashing", total)
                });
                self.persist(&live);
                live
            })
            .collect();
        let (tx, rx) = watch::channel(None);
        {
            let (node, src, lives) = (self.clone(), src.clone(), lives.clone());
            tokio::task::spawn_blocking(move || {
                let _ = tx.send(Some(node.hash_sources(&src, &lives)));
            });
        }
        Ok(lives
            .into_iter()
            .zip(peers)
            .map(|(live, peer)| {
                self.start_out(live, peer, Outgoing::Files(src.clone(), rx.clone()))
            })
            .collect())
    }

    pub fn send_text(self: &Arc<Self>, fps: &[String], text: &str) -> Result<Vec<String>> {
        let peers = self.recipients(fps)?;
        text::check(text)?;
        let text: Arc<str> = text.into();
        Ok(peers
            .into_iter()
            .map(|peer| {
                let live = self.new_live(TransferRec {
                    dest: Some(peer.address.clone()),
                    ..new_rec(&peer, "out", "text", "connecting", text.len() as u64)
                });
                self.persist(&live);
                self.start_out(live, peer, Outgoing::Text(text.clone()))
            })
            .collect())
    }

    fn start_out(self: &Arc<Self>, live: Arc<Live>, peer: Peer, what: Outgoing) -> String {
        let id = live.rec().id.clone();
        let node = self.clone();
        tokio::spawn(async move {
            let r = match what {
                Outgoing::Files(src, hashed) => node.files_out(&live, &peer, &src, hashed).await,
                Outgoing::Text(text) => node.text_out(&live, &peer, &text).await,
            };
            match r {
                Ok(()) => node.finish(&live, "completed", None),
                Err(e) => node.finish(&live, status_of(&e), Some(&e)),
            }
        });
        id
    }

    fn hash_sources(&self, src: &Sources, lives: &[Arc<Live>]) -> Result<Arc<Vec<OfferFile>>> {
        let mut files = Vec::with_capacity(src.files.len());
        for (i, f) in src.files.iter().enumerate() {
            #[cfg(feature = "fault-injection")]
            self.faults.hashed_files.fetch_add(1, Ordering::SeqCst);
            let (hash, size) = hash_file(&f.path, lives)?;
            for l in lives {
                let mut r = l.rec();
                r.files[i].hash = hash.clone();
                r.files[i].size = size;
            }
            files.push(OfferFile {
                path: f.rel.clone(),
                size,
                hash,
            });
        }
        Ok(Arc::new(files))
    }

    async fn open_out(
        &self,
        live: &Live,
        peer: &Peer,
    ) -> Result<(
        quinn::Endpoint,
        quinn::Connection,
        quinn::SendStream,
        quinn::RecvStream,
    )> {
        let addr: SocketAddr = peer
            .address
            .parse()
            .map_err(|_| Error::invalid("address", "the device address is not valid"))?;
        let (ep, conn) = tokio::select! {
            r = self.connect(addr, &peer.fingerprint, tls::ALPN_TRANSFER) => r?,
            _ = live.cancel.cancelled() => return Err(cancelled()),
        };
        match conn.open_bi().await {
            Ok((s, r)) => Ok((ep, conn, s, r)),
            Err(e) => Err(self.refused_or(&conn, net(e))),
        }
    }

    async fn files_out(
        &self,
        live: &Arc<Live>,
        peer: &Peer,
        src: &Sources,
        mut hashed: watch::Receiver<Hashed>,
    ) -> Result<()> {
        let done = async {
            let r = hashed.wait_for(|v| v.is_some()).await.ok()?;
            r.clone()
        };
        let files = tokio::select! {
            r = done => r.unwrap_or_else(|| Err(Error::new("runtime", "hashing stopped")))?,
            _ = live.cancel.cancelled() => return Err(cancelled()),
        };
        let total: u64 = files.iter().map(|f| f.size).sum();
        {
            let mut r = live.rec();
            r.total_bytes = total;
            r.status = "connecting".into();
        }
        live.done.store(0, Ordering::Relaxed);
        self.persist(live);
        let (_ep, conn, s, r) = self.open_out(live, peer).await?;
        self.send_offer(live, &conn, s, r, src, &files, total).await
    }

    async fn text_out(&self, live: &Arc<Live>, peer: &Peer, text: &str) -> Result<()> {
        let (_ep, conn, mut s, r) = self.open_out(live, peer).await?;
        let res = self
            .offer_text(live, &mut s, reader(r, MAX_TEXT_MSG), text)
            .await
            .map_err(|e| self.outdated_or(&conn, e));
        close_out(&conn, &mut s, &res).await;
        res
    }

    async fn offer_text(
        &self,
        live: &Arc<Live>,
        s: &mut quinn::SendStream,
        mut crx: mpsc::Receiver<Result<Msg>>,
        text: &str,
    ) -> Result<()> {
        let id = live.rec().id.clone();
        proto::write_msg(
            s,
            &Msg::TextOffer {
                id,
                name: self.name(),
                size: text.len() as u64,
            },
        )
        .await?;
        live.status("waiting");
        self.persist(live);
        let mut next = async |limit: Duration| {
            tokio::select! {
                m = timeout(limit, crx.recv()) => match m {
                    Ok(Some(Ok(Msg::Cancel { reason }))) => {
                        Err(Error::new("cancelled_by_peer", "cancelled by the other device").with("reason", reason))
                    }
                    Ok(Some(m)) => m,
                    Ok(None) => Err(Error::net("closed")),
                    Err(_) => Err(Error::net("no answer from the other device")),
                },
                _ = live.cancel.cancelled() => Err(cancelled()),
            }
        };
        match next(OFFER_TIMEOUT + TEXT_TIMEOUT).await? {
            Msg::Accept { offsets } if offsets.is_empty() => {}
            Msg::Decline { reason } => {
                return Err(
                    Error::new("declined", format!("declined: {reason}")).with("reason", reason)
                )
            }
            _ => return Err(Error::new("protocol", "unexpected reply to offer")),
        }
        live.status("running");
        self.persist(live);
        let _ = self.db.touch_peer(&live.rec().peer_fp);
        proto::write_msg(s, &Msg::Text { text: text.into() }).await?;
        match next(TEXT_TIMEOUT).await? {
            Msg::Done { ok: true } => {
                live.done.store(text.len() as u64, Ordering::Relaxed);
                Ok(())
            }
            _ => Err(Error::new("protocol", "unexpected message")),
        }
    }

    fn outdated_or(&self, conn: &quinn::Connection, e: Error) -> Error {
        match conn.close_reason() {
            Some(quinn::ConnectionError::ApplicationClosed(c))
                if e.code == "network"
                    && c.error_code == quinn::VarInt::from_u32(CODE_REFUSED)
                    && c.reason.as_ref() == REASON_PROTOCOL =>
            {
                Error::new(
                    "needs_update",
                    "the other device needs a newer version of OpenTransfer to receive texts",
                )
            }
            _ => self.refused_or(conn, e),
        }
    }

    #[allow(clippy::too_many_arguments)]
    async fn send_offer(
        &self,
        live: &Arc<Live>,
        conn: &quinn::Connection,
        mut s: quinn::SendStream,
        mut r: quinn::RecvStream,
        src: &Sources,
        files: &[OfferFile],
        total: u64,
    ) -> Result<()> {
        let cancel = live.cancel.clone();
        let id = live.rec().id.clone();
        proto::write_msg(
            &mut s,
            &Msg::Offer {
                id,
                name: self.name(),
                files: files.to_vec(),
                dirs: src.dirs.clone(),
                total,
            },
        )
        .await
        .map_err(|e| self.refused_or(conn, e))?;
        live.status("waiting");
        self.persist(live);
        let (ctx, mut crx) = mpsc::channel::<Result<Msg>>(8);
        let l2 = live.clone();
        tokio::spawn(async move {
            loop {
                match proto::read_msg(&mut r).await {
                    Ok(Some(Msg::FileDone { index, hash, ok })) => {
                        let mut rec = l2.rec();
                        if let Some(f) = rec.files.get_mut(index as usize) {
                            f.received_hash = Some(hash.clone());
                            f.status = if ok && hash == f.hash {
                                "verified"
                            } else {
                                "mismatch"
                            }
                            .into();
                        }
                    }
                    Ok(Some(m)) => {
                        if ctx.send(Ok(m)).await.is_err() {
                            break;
                        }
                    }
                    Ok(None) => {
                        let _ = ctx.send(Err(Error::net("control stream closed"))).await;
                        break;
                    }
                    Err(e) => {
                        let _ = ctx.send(Err(e)).await;
                        break;
                    }
                }
            }
        });
        let res: Result<()> = async {
            let reply = tokio::select! {
                m = crx.recv() => m.unwrap_or_else(|| Err(Error::net("closed")))?,
                _ = cancel.cancelled() => return Err(Error::new("cancelled", "cancelled")),
            };
            let offsets = match reply {
                Msg::Accept { offsets } if offsets.len() == files.len() => offsets,
                Msg::Decline { reason } => {
                    return Err(Error::new("declined", format!("declined: {reason}")).with("reason", reason))
                }
                _ => return Err(Error::new("protocol", "unexpected reply to offer")),
            };
            let skipped: u64 = files
                .iter()
                .zip(&offsets)
                .map(|(f, o)| if *o == SKIP { f.size } else { (*o).min(f.size) })
                .sum();
            {
                let mut rec = live.rec();
                rec.status = "running".into();
                for (i, o) in offsets.iter().enumerate() {
                    if *o == SKIP {
                        rec.files[i].status = "already".into();
                        rec.files[i].offset = rec.files[i].size;
                    } else {
                        rec.files[i].offset = *o;
                    }
                }
            }
            live.done.store(skipped, Ordering::Relaxed);
            self.persist(live);
            let _ = self.db.touch_peer(&live.rec().peer_fp);
            tokio::select! {
                r = self.send_files(conn, live, src, files, &offsets) => {
                    if let Err(e) = r {
                        return Err(peer_verdict(live, &mut crx, e).await);
                    }
                }
                _ = cancel.cancelled() => return Err(Error::new("cancelled", "cancelled")),
                m = crx.recv() => {
                    return match m {
                        Some(Ok(Msg::Cancel { reason })) => Err(Error::new("cancelled_by_peer", "cancelled by the other device").with("reason", reason)),
                        Some(Err(e)) => Err(e),
                        _ => Err(Error::new("protocol", "unexpected message")),
                    };
                }
            }
            let end = tokio::select! {
                m = timeout(Duration::from_secs(300), crx.recv()) => m.map_err(|_| Error::net("no confirmation from the receiver"))?,
                _ = cancel.cancelled() => return Err(Error::new("cancelled", "cancelled")),
            };
            match end {
                Some(Ok(Msg::Done { ok: true })) => {}
                Some(Ok(Msg::Cancel { reason })) => {
                    return Err(Error::new("cancelled_by_peer", "cancelled by the other device").with("reason", reason))
                }
                Some(Err(e)) => return Err(e),
                _ => return Err(Error::new("checksum_mismatch", "the receiver reported a checksum mismatch")),
            }
            let rec = live.rec();
            if rec.files.iter().all(|f| f.status == "verified" || f.status == "already") {
                Ok(())
            } else {
                Err(Error::new("checksum_mismatch", "the receiver reported a checksum mismatch"))
            }
        }
        .await;
        let res = res.map_err(|e| self.refused_or(conn, e));
        close_out(conn, &mut s, &res).await;
        res
    }

    async fn send_files(
        &self,
        conn: &quinn::Connection,
        live: &Arc<Live>,
        src: &Sources,
        files: &[OfferFile],
        offsets: &[u64],
    ) -> Result<()> {
        let mut buf = vec![0u8; CHUNK];
        #[cfg(feature = "fault-injection")]
        let mut sent = 0u64;
        for (i, f) in files.iter().enumerate() {
            let off = offsets[i];
            if off == SKIP {
                continue;
            }
            if off > f.size {
                return Err(Error::new("protocol", "offset beyond end of file"));
            }
            live.rec().files[i].status = "sending".into();
            let path = &src.files[i].path;
            let mut file = std::fs::File::open(path).map_err(|e| Error::io(path, &e))?;
            file.seek(SeekFrom::Start(off))
                .map_err(|e| Error::io(path, &e))?;
            let mut u = conn.open_uni().await.map_err(net)?;
            proto::write_header(&mut u, i as u32, off).await?;
            let mut pos = off;
            while pos < f.size {
                let want = ((f.size - pos) as usize).min(CHUNK);
                let n = tokio::task::block_in_place(|| fill(&mut file, &mut buf[..want]))
                    .map_err(|e| Error::io(path, &e))?;
                if n < want {
                    return Err(Error::new(
                        "source_changed",
                        format!("{} changed while sending", f.path),
                    )
                    .with("path", f.path.clone()));
                }
                let h = *blake3::hash(&buf[..n]).as_bytes();
                #[cfg(feature = "fault-injection")]
                {
                    if sent >= self.faults.abort_after.load(Ordering::SeqCst) {
                        conn.close(quinn::VarInt::from_u32(CODE_ABORT), b"fault");
                        return Err(Error::net("connection aborted (fault injection)"));
                    }
                    while sent >= self.faults.stall_after.load(Ordering::SeqCst) {
                        if self.faults.abort_now.load(Ordering::SeqCst) {
                            conn.close(quinn::VarInt::from_u32(CODE_ABORT), b"fault");
                            return Err(Error::net("connection aborted (fault injection)"));
                        }
                        tokio::time::sleep(Duration::from_millis(20)).await;
                    }
                    if self.faults.corrupt_chunk.swap(false, Ordering::SeqCst) {
                        buf[0] ^= 0xff;
                    }
                    sent += n as u64;
                }
                proto::write_chunk(&mut u, &buf[..n], &h).await?;
                pos += n as u64;
                live.done.fetch_add(n as u64, Ordering::Relaxed);
            }
            proto::write_chunk(&mut u, &[], &[0u8; 32]).await?;
            u.finish().map_err(net)?;
            let mut rec = live.rec();
            if rec.files[i].status == "sending" {
                rec.files[i].status = "sent".into();
            }
        }
        Ok(())
    }

    fn plan(
        &self,
        peer: &str,
        files: &[OfferFile],
        dirs: &[String],
        root: &Path,
    ) -> Result<(Vec<Planned>, HashMap<String, PathBuf>)> {
        let staging = root.join(paths::STAGING);
        let mut tops: HashMap<String, PathBuf> = HashMap::new();
        let mut recs = Vec::with_capacity(files.len());
        for f in files {
            let key = {
                let mut h = blake3::Hasher::new_derive_key("opentransfer 2026 resume key v1");
                for part in [peer, f.path.as_str(), &f.size.to_string(), f.hash.as_str()] {
                    h.update(part.as_bytes());
                    h.update(b"\0");
                }
                hex(h.finalize().as_bytes())
            };
            let rec = self.db.resume(&key)?;
            let stale = match &rec {
                Some(_) => None,
                None => self
                    .db
                    .stale_resume(peer, &f.path, &key)?
                    .into_iter()
                    .find_map(|k| self.db.resume(&k).ok().flatten()),
            };
            let top = f.path.split('/').next().unwrap_or("").to_string();
            if let Some(r) = rec.as_ref().or(stale.as_ref()) {
                if r.top_dest.starts_with(root) && r.top_dest.parent() == Some(root) {
                    tops.entry(top.to_lowercase()).or_insert(r.top_dest.clone());
                }
            }
            recs.push((key, rec, stale, top));
        }
        let reserved: HashSet<PathBuf> = self.db.reserved_paths()?.into_iter().collect();
        let mut all_tops: Vec<String> = files
            .iter()
            .map(|f| f.path.split('/').next().unwrap_or("").to_string())
            .chain(
                dirs.iter()
                    .map(|d| d.split('/').next().unwrap_or("").to_string()),
            )
            .collect();
        all_tops.dedup();
        for t in all_tops {
            if tops.contains_key(&t.to_lowercase()) {
                continue;
            }
            let chosen: Vec<PathBuf> = tops.values().cloned().collect();
            let taken = |p: &Path| reserved.contains(p) || chosen.iter().any(|c| c == p);
            let dest = paths::unique(root, &t, &taken);
            tops.insert(t.to_lowercase(), dest);
        }
        let mut out = Vec::with_capacity(files.len());
        for (f, (key, rec, stale, top)) in files.iter().zip(recs) {
            let top_dest = tops[&top.to_lowercase()].clone();
            let comps = paths::validate_rel(&f.path)?;
            let fin = paths::join_inside(&top_dest, &comps[1..])?;
            if !fin.starts_with(root) {
                return Err(Error::new("unsafe_path", "outside destination")
                    .with("path", f.path.clone())
                    .with("reason", "outside"));
            }
            let part = staging.join(format!("{key}.part"));
            let (offset, already, fin) = match rec {
                Some(r)
                    if r.done
                        && r.final_path.starts_with(root)
                        && std::fs::metadata(&r.final_path)
                            .map(|m| m.len() == f.size)
                            .unwrap_or(false) =>
                {
                    (f.size, true, r.final_path)
                }
                Some(r) if !r.done && r.final_path.starts_with(root) => {
                    let len = std::fs::symlink_metadata(&part)
                        .ok()
                        .filter(|m| m.is_file())
                        .map(|m| m.len())
                        .unwrap_or(0);
                    let max = if f.size == 0 {
                        0
                    } else {
                        (f.size - 1) / CHUNK as u64 * CHUNK as u64
                    };
                    (
                        (len / CHUNK as u64 * CHUNK as u64).min(max),
                        false,
                        r.final_path,
                    )
                }
                _ => match stale {
                    Some(r) if r.final_path.starts_with(root) => (0, false, r.final_path),
                    _ => (0, false, fin),
                },
            };
            out.push(Planned {
                key,
                part,
                fin,
                top: top_dest,
                offset,
                already,
                rel: f.path.clone(),
            });
        }
        Ok((out, tops))
    }

    async fn transfer_in(self: Arc<Self>, conn: quinn::Connection, fp: String) {
        let Some(peer) = self.db.peer(&fp).ok().flatten() else {
            self.db.log(
                "unpaired_refused",
                Some(&fp),
                json!({ "reason": "not_paired", "address": conn.remote_address().to_string() }),
            );
            conn.close(quinn::VarInt::from_u32(CODE_REFUSED), b"not paired");
            return;
        };
        let _ = self.db.touch_peer(&fp);
        let Ok(Ok((mut s, mut r))) = timeout(Duration::from_secs(15), conn.accept_bi()).await
        else {
            return;
        };
        let Ok(Ok(Some(msg @ (Msg::Offer { .. } | Msg::TextOffer { .. })))) =
            timeout(Duration::from_secs(30), proto::read_msg(&mut r)).await
        else {
            conn.close(quinn::VarInt::from_u32(CODE_REFUSED), REASON_PROTOCOL);
            return;
        };
        let decline = |reason: &str| Msg::Decline {
            reason: reason.into(),
        };
        if !self.st().receive {
            self.db.log(
                "offer_refused",
                Some(&fp),
                json!({ "reason": "receive_off", "name": peer.name }),
            );
            let _ = proto::write_msg(&mut s, &decline("receive_off")).await;
            let _ = s.finish();
            let _ = timeout(Duration::from_secs(2), s.stopped()).await;
            conn.close(quinn::VarInt::from_u32(CODE_REFUSED), b"receive off");
            return;
        }
        let (offer_id, sender_name, files, dirs, total) = match msg {
            Msg::Offer {
                id,
                name,
                files,
                dirs,
                total,
            } => (id, name, files, dirs, total),
            Msg::TextOffer { name, size, .. } => {
                return self.text_in(conn, s, r, peer, name, size).await
            }
            _ => return,
        };
        let settings = match self.db.settings() {
            Ok(s) => s,
            Err(_) => return,
        };
        let root = PathBuf::from(&settings.download_dir);
        let id = new_id();
        let mut rec = TransferRec {
            id: id.clone(),
            kind: "files".into(),
            direction: "in".into(),
            peer_fp: fp.clone(),
            peer_name: peer.name.clone(),
            status: "pending".into(),
            files: files
                .iter()
                .take(MAX_FILES)
                .map(|f| FileRec {
                    path: f.path.clone(),
                    size: f.size,
                    hash: f.hash.clone(),
                    status: "queued".into(),
                    dest: None,
                    offset: 0,
                    received_hash: None,
                })
                .collect(),
            file_count: files.len() as u64,
            total_bytes: total,
            done_bytes: 0,
            dest: Some(root.display().to_string()),
            started: now_ms(),
            finished: None,
            error: None,
        };
        let check: Result<(Vec<Planned>, Option<u64>)> = (|| {
            if files.len() > MAX_FILES || dirs.len() > MAX_FILES {
                return Err(Error::new("too_many_files", "too many files"));
            }
            if files.iter().map(|f| f.size).sum::<u64>() != total {
                return Err(Error::new("protocol", "sizes do not add up"));
            }
            if files.iter().any(|f| !identity::valid_fingerprint(&f.hash)) {
                return Err(Error::new("protocol", "bad file hash"));
            }
            let fl: Vec<&str> = files.iter().map(|f| f.path.as_str()).collect();
            let dl: Vec<&str> = dirs.iter().map(|d| d.as_str()).collect();
            paths::check_list(&fl, &dl)?;
            prepare_root(&root)?;
            let (planned, _) = self.plan(&fp, &files, &dirs, &root)?;
            let needed: u64 = files
                .iter()
                .zip(&planned)
                .map(|(f, p)| if p.already { 0 } else { f.size - p.offset })
                .sum();
            let free = paths::available_space(&root);
            paths::check_space(needed, free)?;
            Ok((planned, free))
        })();
        let (planned, free) = match check {
            Ok(x) => x,
            Err(e) => {
                let reason = match e.code {
                    "unsafe_path" => "unsafe_path",
                    "no_space" => "no_space",
                    _ => "invalid_offer",
                };
                self.db.log(
                    "offer_refused",
                    Some(&fp),
                    json!({ "reason": reason, "error": e.message, "params": e.params }),
                );
                rec.status = "refused".into();
                rec.finished = Some(now_ms());
                rec.error = serde_json::from_str(&e.to_json()).ok();
                let _ = self.db.save_transfer(&rec);
                let _ = proto::write_msg(&mut s, &decline(reason)).await;
                let _ = s.finish();
                let _ = timeout(Duration::from_secs(2), s.stopped()).await;
                conn.close(quinn::VarInt::from_u32(CODE_REFUSED), b"refused");
                return;
            }
        };
        for (fr, p) in rec.files.iter_mut().zip(&planned) {
            fr.dest = Some(p.fin.display().to_string());
            fr.offset = p.offset;
            if p.already {
                fr.status = "already".into();
            }
        }
        rec.done_bytes = files
            .iter()
            .zip(&planned)
            .map(|(f, p)| if p.already { f.size } else { p.offset })
            .sum();
        let live = self.new_live(rec);
        self.persist(&live);
        let view = OfferView {
            id: id.clone(),
            kind: "files".into(),
            peer_fp: fp.clone(),
            peer_name: peer.name.clone(),
            sender_name: clean_name(&sender_name),
            files: files
                .iter()
                .zip(&planned)
                .take(500)
                .map(|(f, p)| OfferItem {
                    path: f.path.clone(),
                    size: f.size,
                    dest: p.fin.display().to_string(),
                    offset: p.offset,
                    already: p.already,
                })
                .collect(),
            file_count: files.len(),
            dirs: dirs.len(),
            total,
            needed: files
                .iter()
                .zip(&planned)
                .map(|(f, p)| if p.already { 0 } else { f.size - p.offset })
                .sum(),
            dest_root: root.display().to_string(),
            free_space: free,
            received: now_ms(),
        };
        self.db.log(
            "offer_received",
            Some(&fp),
            json!({ "files": files.len(), "total": total, "id": offer_id }),
        );
        let mut crx = reader(r, MAX_MSG);
        let Some(decision) = self.ask(&conn, &live, view, &mut crx).await else {
            return;
        };
        if !decision {
            self.db.log(
                "offer_declined",
                Some(&fp),
                json!({ "files": files.len(), "total": total }),
            );
            let _ = proto::write_msg(&mut s, &decline("declined")).await;
            let _ = s.finish();
            let _ = timeout(Duration::from_secs(2), s.stopped()).await;
            conn.close(quinn::VarInt::from_u32(CODE_DONE), b"declined");
            self.finish(&live, "declined", None);
            return;
        }
        for (p, f) in planned.iter().zip(&files) {
            if !p.already {
                for stale in self
                    .db
                    .stale_resume(&fp, &p.rel, &p.key)
                    .unwrap_or_default()
                {
                    let _ = std::fs::remove_file(
                        root.join(paths::STAGING).join(format!("{stale}.part")),
                    );
                    let _ = self.db.drop_resume(&stale);
                }
                let _ = self.db.put_resume(
                    &p.key, &fp, &p.rel, f.size, &f.hash, &p.part, &p.fin, &p.top, false,
                );
            }
        }
        let offsets: Vec<u64> = planned
            .iter()
            .map(|p| if p.already { SKIP } else { p.offset })
            .collect();
        live.status("running");
        self.persist(&live);
        if let Err(e) = proto::write_msg(&mut s, &Msg::Accept { offsets }).await {
            self.finish(&live, "interrupted", Some(&e));
            return;
        }
        let res: Result<()> = tokio::select! {
            r = self.receive_all(&conn, &mut s, &live, &files, &dirs, &planned, &root) => r,
            _ = live.cancel.cancelled() => Err(Error::new("cancelled", "cancelled")),
            m = crx.recv() => match m {
                Some(Ok(Msg::Cancel { reason })) => Err(Error::new("cancelled_by_peer", "cancelled by the sender").with("reason", reason)),
                Some(Err(e)) => Err(e),
                _ => Err(Error::new("protocol", "unexpected message")),
            },
        };
        let res = match res {
            Err(e) if e.code == "network" => {
                match timeout(Duration::from_secs(1), crx.recv()).await {
                    Ok(Some(Ok(Msg::Cancel { reason }))) => {
                        Err(Error::new("cancelled_by_peer", "cancelled by the sender")
                            .with("reason", reason))
                    }
                    _ => Err(e),
                }
            }
            r => r,
        };
        let status = match &res {
            Ok(()) => "completed",
            Err(e) => match e.code {
                "cancelled" => "cancelled",
                "cancelled_by_peer" => "cancelled_by_peer",
                "network" => "interrupted",
                _ => "failed",
            },
        };
        if status != "interrupted" {
            let rec = live.rec().clone();
            for (p, f) in planned.iter().zip(&rec.files) {
                if !p.already && f.status != "verified" {
                    let _ = std::fs::remove_file(&p.part);
                }
                let _ = self.db.drop_resume(&p.key);
            }
        }
        match status {
            "completed" => {
                let _ = proto::write_msg(&mut s, &Msg::Done { ok: true }).await;
                let _ = s.finish();
                let _ = timeout(Duration::from_secs(5), s.stopped()).await;
                let _ = timeout(Duration::from_secs(2), conn.closed()).await;
            }
            "cancelled" | "failed" => {
                let reason = if status == "failed" { "failed" } else { "user" };
                let _ = proto::write_msg(
                    &mut s,
                    &Msg::Cancel {
                        reason: reason.into(),
                    },
                )
                .await;
                let _ = s.finish();
                let _ = timeout(Duration::from_secs(2), s.stopped()).await;
                conn.close(quinn::VarInt::from_u32(CODE_CANCEL), b"cancelled");
            }
            _ => conn.close(quinn::VarInt::from_u32(CODE_ABORT), b"stopped"),
        }
        self.db.log(
            "transfer_end",
            Some(&fp),
            json!({ "status": status, "id": id }),
        );
        self.finish(&live, status, res.as_ref().err());
    }

    async fn ask(
        &self,
        conn: &quinn::Connection,
        live: &Live,
        view: OfferView,
        crx: &mut mpsc::Receiver<Result<Msg>>,
    ) -> Option<bool> {
        let id = view.id.clone();
        let (tx, rx) = oneshot::channel();
        self.st().offers.insert(
            id.clone(),
            PendingOffer {
                view,
                decide: Some(tx),
            },
        );
        let decision = tokio::select! {
            d = rx => d.unwrap_or(false),
            m = crx.recv() => {
                let e = match m {
                    Some(Ok(Msg::Cancel { .. })) => Error::new("cancelled_by_peer", "the sender withdrew the offer"),
                    Some(Err(e)) => e,
                    _ => Error::new("protocol", "unexpected message"),
                };
                let status = if e.code == "network" { "interrupted" } else { "cancelled_by_peer" };
                self.finish(live, status, Some(&e));
                conn.close(quinn::VarInt::from_u32(CODE_CANCEL), b"withdrawn");
                return None;
            }
            _ = tokio::time::sleep(OFFER_TIMEOUT) => false,
        };
        self.st().offers.remove(&id);
        Some(decision)
    }

    async fn text_in(
        &self,
        conn: quinn::Connection,
        mut s: quinn::SendStream,
        r: quinn::RecvStream,
        peer: Peer,
        sender_name: String,
        size: u64,
    ) {
        let fp = Some(peer.fingerprint.as_str());
        let mut rec = new_rec(&peer, "in", "text", "pending", size);
        let id = rec.id.clone();
        if size == 0 || size > TEXT_MAX as u64 {
            let e = Error::new("protocol", "text length not allowed").with("size", size);
            self.db.log(
                "offer_refused",
                fp,
                json!({ "reason": "invalid_offer", "error": e.message, "params": e.params }),
            );
            rec.status = "refused".into();
            rec.finished = Some(now_ms());
            rec.error = serde_json::from_str(&e.to_json()).ok();
            let _ = self.db.save_transfer(&rec);
            decline(&conn, &mut s, "invalid_offer", CODE_REFUSED).await;
            return;
        }
        let live = self.new_live(rec);
        self.persist(&live);
        self.db.log("offer_received", fp, json!({ "text": size }));
        let view = OfferView {
            id: id.clone(),
            kind: "text".into(),
            peer_fp: peer.fingerprint.clone(),
            peer_name: peer.name.clone(),
            sender_name: clean_name(&sender_name),
            files: Vec::new(),
            file_count: 0,
            dirs: 0,
            total: size,
            needed: 0,
            dest_root: String::new(),
            free_space: None,
            received: now_ms(),
        };
        let mut crx = reader(r, MAX_TEXT_MSG);
        let Some(accepted) = self.ask(&conn, &live, view, &mut crx).await else {
            return;
        };
        if !accepted {
            self.db.log("offer_declined", fp, json!({ "text": size }));
            decline(&conn, &mut s, "declined", CODE_DONE).await;
            self.finish(&live, "declined", None);
            return;
        }
        live.status("running");
        self.persist(&live);
        if let Err(e) = proto::write_msg(&mut s, &Msg::Accept { offsets: vec![] }).await {
            self.finish(&live, "interrupted", Some(&e));
            return;
        }
        let res = tokio::select! {
            m = timeout(TEXT_TIMEOUT, crx.recv()) => match m {
                Ok(Some(Ok(Msg::Text { text }))) if text.len() as u64 == size => Ok(text),
                Ok(Some(Ok(Msg::Cancel { reason }))) => {
                    Err(Error::new("cancelled_by_peer", "cancelled by the sender").with("reason", reason))
                }
                Ok(Some(Ok(_))) => Err(Error::new("protocol", "unexpected message")),
                Ok(Some(Err(e))) => Err(e),
                Ok(None) | Err(_) => Err(Error::net("no text received")),
            },
            _ = live.cancel.cancelled() => Err(cancelled()),
        };
        let (status, err) = match res {
            Ok(text) => {
                live.done.store(size, Ordering::Relaxed);
                let _ = proto::write_msg(&mut s, &Msg::Done { ok: true }).await;
                let _ = s.finish();
                let _ = timeout(Duration::from_secs(5), s.stopped()).await;
                let _ = timeout(Duration::from_secs(2), conn.closed()).await;
                let mut st = self.st();
                if st.texts.len() >= MAX_TEXTS {
                    st.texts.pop_front();
                }
                st.texts.push_back((id.clone(), text));
                ("completed", None)
            }
            Err(e) => {
                close_out(&conn, &mut s, &Err(e.clone())).await;
                (status_of(&e), Some(e))
            }
        };
        self.db
            .log("transfer_end", fp, json!({ "status": status, "id": id }));
        self.finish(&live, status, err.as_ref());
    }

    pub fn text(&self, id: &str) -> Result<String> {
        let st = self.st();
        st.texts
            .iter()
            .find(|(i, _)| i == id && !st.live.contains_key(i))
            .map(|(_, t)| t.clone())
            .ok_or_else(|| Error::new("text_gone", "the text is no longer available"))
    }

    pub fn clear_texts(&self) {
        self.st().texts.clear();
    }

    pub fn text_save(&self, id: &str, name: &str) -> Result<PathBuf> {
        let text = self.text(id)?;
        let comps = paths::validate_rel(name)?;
        if comps.len() != 1 {
            return Err(Error::new("unsafe_path", "not a plain file name")
                .with("path", name)
                .with("reason", "outside"));
        }
        let root = PathBuf::from(self.db.settings()?.download_dir);
        prepare_root(&root)?;
        paths::check_space(text.len() as u64, paths::available_space(&root))?;
        let part = root
            .join(paths::STAGING)
            .join(format!("text-{}.part", new_id()));
        prepare_staging(&root, &part)?;
        let reserved = self.db.reserved_paths()?;
        let saved = (|| {
            let mut f = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&part)
                .map_err(|e| Error::io(&part, &e))?;
            f.write_all(text.as_bytes())
                .and_then(|_| f.sync_all())
                .map_err(|e| Error::io(&part, &e))?;
            drop(f);
            let fin = paths::unique(&root, name, &|p| reserved.iter().any(|r| r == p));
            paths::no_symlink_below(&root, &fin)?;
            place(&part, &fin)
        })();
        if saved.is_err() {
            let _ = std::fs::remove_file(&part);
        }
        let saved = saved?;
        self.db.set_dest(id, &saved.display().to_string())?;
        Ok(saved)
    }

    #[allow(clippy::too_many_arguments)]
    async fn receive_all(
        &self,
        conn: &quinn::Connection,
        s: &mut quinn::SendStream,
        live: &Arc<Live>,
        files: &[OfferFile],
        dirs: &[String],
        planned: &[Planned],
        root: &Path,
    ) -> Result<()> {
        for d in dirs {
            let comps = paths::validate_rel(d)?;
            let top = planned
                .iter()
                .find(|p| p.rel.split('/').next() == Some(comps[0].as_str()))
                .map(|p| p.top.clone())
                .unwrap_or_else(|| paths::unique(root, &comps[0], &|_| false));
            let dir = paths::join_inside(&top, &comps[1..])?;
            paths::no_symlink_below(root, &dir)?;
            std::fs::create_dir_all(&dir).map_err(|e| Error::io(&dir, &e))?;
            paths::no_symlink_below(root, &dir)?;
        }
        let mut pending: HashSet<usize> =
            (0..files.len()).filter(|i| !planned[*i].already).collect();
        for (i, p) in planned.iter().enumerate() {
            if p.already {
                proto::write_msg(
                    s,
                    &Msg::FileDone {
                        index: i as u32,
                        hash: files[i].hash.clone(),
                        ok: true,
                    },
                )
                .await?;
            }
        }
        let mut buf = Vec::with_capacity(CHUNK);
        while !pending.is_empty() {
            let mut u = conn.accept_uni().await.map_err(net)?;
            let (index, offset) = proto::read_header(&mut u).await?;
            let i = index as usize;
            if !pending.remove(&i) || offset != planned[i].offset {
                return Err(Error::new("protocol", "unexpected file stream"));
            }
            live.rec().files[i].status = "receiving".into();
            let placed = self
                .receive_file(&mut u, live, &files[i], &planned[i], root, &mut buf)
                .await;
            match placed {
                Ok((dest, hash)) => {
                    {
                        let mut rec = live.rec();
                        rec.files[i].status = "verified".into();
                        rec.files[i].dest = Some(dest.display().to_string());
                        rec.files[i].received_hash = Some(hash.clone());
                    }
                    self.persist(live);
                    proto::write_msg(
                        s,
                        &Msg::FileDone {
                            index,
                            hash,
                            ok: true,
                        },
                    )
                    .await?;
                }
                Err(e) => {
                    if e.code == "checksum_mismatch" || e.code == "chunk_corrupt" {
                        live.rec().files[i].status = "mismatch".into();
                        let _ = proto::write_msg(
                            s,
                            &Msg::FileDone {
                                index,
                                hash: e
                                    .params
                                    .get("actual")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("")
                                    .into(),
                                ok: false,
                            },
                        )
                        .await;
                    }
                    return Err(e);
                }
            }
        }
        Ok(())
    }

    async fn receive_file(
        &self,
        u: &mut quinn::RecvStream,
        live: &Arc<Live>,
        f: &OfferFile,
        p: &Planned,
        root: &Path,
        buf: &mut Vec<u8>,
    ) -> Result<(PathBuf, String)> {
        let part = &p.part;
        prepare_staging(root, part)?;
        let part = &p.part;
        let mut file = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(part)
            .map_err(|e| Error::io(part, &e))?;
        let mut hasher = blake3::Hasher::new();
        tokio::task::block_in_place(|| -> std::io::Result<()> {
            file.set_len(p.offset)?;
            file.seek(SeekFrom::Start(0))?;
            let mut left = p.offset;
            let mut b = vec![0u8; CHUNK];
            while left > 0 {
                let want = (left as usize).min(CHUNK);
                file.read_exact(&mut b[..want])?;
                hasher.update(&b[..want]);
                left -= want as u64;
            }
            file.seek(SeekFrom::Start(p.offset))?;
            Ok(())
        })
        .map_err(|e| Error::io(part, &e))?;
        let mut written = p.offset;
        while let Some(h) = proto::read_chunk(u, buf).await? {
            if *blake3::hash(buf).as_bytes() != h {
                drop(file);
                let _ = std::fs::remove_file(part);
                let _ = self.db.drop_resume(&p.key);
                return Err(Error::new(
                    "chunk_corrupt",
                    format!("{}: a chunk failed verification", f.path),
                )
                .with("path", f.path.clone()));
            }
            if written + buf.len() as u64 > f.size {
                return Err(Error::new("protocol", "more data than announced"));
            }
            tokio::task::block_in_place(|| file.write_all(buf)).map_err(|e| Error::io(part, &e))?;
            hasher.update(buf);
            written += buf.len() as u64;
            live.done.fetch_add(buf.len() as u64, Ordering::Relaxed);
        }
        if written != f.size {
            return Err(Error::net("file stream ended early"));
        }
        tokio::task::block_in_place(|| file.sync_all()).map_err(|e| Error::io(part, &e))?;
        drop(file);
        let got = hex(hasher.finalize().as_bytes());
        if got != f.hash {
            let _ = std::fs::remove_file(part);
            let _ = self.db.drop_resume(&p.key);
            return Err(Error::new(
                "checksum_mismatch",
                format!("{}: checksum does not match", f.path),
            )
            .with("path", f.path.clone())
            .with("expected", f.hash.clone())
            .with("actual", got));
        }
        let parent = p
            .fin
            .parent()
            .ok_or_else(|| Error::new("unsafe_path", "no parent").with("reason", "outside"))?;
        paths::no_symlink_below(root, &p.fin)?;
        std::fs::create_dir_all(parent).map_err(|e| Error::io(parent, &e))?;
        paths::no_symlink_below(root, &p.fin)?;
        let target = place(part, &p.fin)?;
        let _ = self.db.put_resume(
            &p.key,
            &live.rec().peer_fp,
            &p.rel,
            f.size,
            &f.hash,
            part,
            &target,
            &p.top,
            true,
        );
        Ok((target, got))
    }

    pub fn snapshot(&self) -> Value {
        let invite = self.invite_view();
        let st = self.st();
        let now = now_ms();
        let transfers: Vec<Value> = st
            .live
            .values()
            .map(|l| {
                let done = l.done.load(Ordering::Relaxed);
                let rate = {
                    let mut s = l.samples.lock().unwrap_or_else(|e| e.into_inner());
                    if s.back().is_none_or(|(t, _)| now - t >= 200) {
                        s.push_back((now, done));
                    }
                    while s.len() > 2 && now - s[0].0 > 3000 {
                        s.pop_front();
                    }
                    match (s.front(), s.back()) {
                        (Some(a), Some(b)) if b.0 > a.0 && b.1 >= a.1 => {
                            Some(((b.1 - a.1) as f64 * 1000.0 / (b.0 - a.0) as f64) as u64)
                        }
                        _ => None,
                    }
                };
                let r = l.rec();
                transfer_json(&r, done, rate)
            })
            .collect();
        let offers: Vec<&OfferView> = st
            .offers
            .values()
            .filter(|o| o.decide.is_some())
            .map(|o| &o.view)
            .collect();
        let pairings: Vec<&PairingView> = st.pairings.iter().map(|p| &p.view).collect();
        json!({
            "receive": st.receive,
            "listening": st.listening.map(|a| a.to_string()),
            "server_error": st.server_error,
            "invite": invite,
            "pairings": pairings,
            "offers": offers,
            "transfers": transfers,
            "texts": st.texts.iter().map(|(id, _)| id).filter(|id| !st.live.contains_key(*id)).collect::<Vec<_>>(),
            "discovery": {
                "enabled": st.discovery.is_some(),
                "announcing": st.discovery.as_ref().and_then(|d| d.announced),
                "devices": st.discovery.as_ref().map(|d| d.devices()).unwrap_or_default(),
                "error": st.discovery_error,
            },
        })
    }

    pub fn is_live(&self, id: &str) -> bool {
        self.st().live.contains_key(id)
    }
}

pub fn transfer_json(r: &TransferRec, done: u64, rate: Option<u64>) -> Value {
    let mut v = serde_json::to_value(r).unwrap_or(Value::Null);
    v["done_bytes"] = json!(done);
    v["rate"] = json!(rate);
    v["checksum"] = json!(combined_checksum(&r.files, r.direction == "in"));
    v
}

pub fn local_addresses() -> Vec<IpAddr> {
    let mut v: Vec<IpAddr> = if_addrs::get_if_addrs()
        .map(|l| {
            l.into_iter()
                .filter(|i| !i.is_loopback())
                .map(|i| i.ip())
                .filter(|ip| match ip {
                    IpAddr::V4(a) => !a.is_link_local(),
                    IpAddr::V6(_) => false,
                })
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v.dedup();
    v
}

async fn decline(conn: &quinn::Connection, s: &mut quinn::SendStream, reason: &str, code: u32) {
    let _ = proto::write_msg(
        s,
        &Msg::Decline {
            reason: reason.into(),
        },
    )
    .await;
    let _ = s.finish();
    let _ = timeout(Duration::from_secs(2), s.stopped()).await;
    conn.close(quinn::VarInt::from_u32(code), b"declined");
}

async fn close_out(conn: &quinn::Connection, s: &mut quinn::SendStream, res: &Result<()>) {
    match res {
        Ok(()) => {
            let _ = s.finish();
            conn.close(quinn::VarInt::from_u32(CODE_DONE), b"done");
        }
        Err(e) if e.code == "network" => conn.close(quinn::VarInt::from_u32(CODE_ABORT), b"error"),
        Err(e) if e.code == "declined" || e.code == "cancelled_by_peer" => {
            conn.close(quinn::VarInt::from_u32(CODE_DONE), b"done")
        }
        Err(e) => {
            let reason = if e.code == "cancelled" {
                "user"
            } else {
                "failed"
            };
            let _ = proto::write_msg(
                s,
                &Msg::Cancel {
                    reason: reason.into(),
                },
            )
            .await;
            let _ = s.finish();
            let _ = timeout(Duration::from_secs(2), s.stopped()).await;
            conn.close(quinn::VarInt::from_u32(CODE_CANCEL), b"cancelled");
        }
    }
}

async fn peer_verdict(live: &Live, crx: &mut mpsc::Receiver<Result<Msg>>, e: Error) -> Error {
    if e.code != "network" {
        return e;
    }
    let rejected = |live: &Live| live.rec().files.iter().any(|f| f.status == "mismatch");
    let damaged = || {
        Error::new(
            "checksum_mismatch",
            "the receiver found a damaged chunk and stopped the transfer",
        )
    };
    let until = tokio::time::Instant::now() + Duration::from_secs(2);
    loop {
        if rejected(live) {
            return damaged();
        }
        match tokio::time::timeout_at(until, crx.recv()).await {
            Ok(Some(Ok(Msg::Cancel { reason }))) => {
                return Error::new("cancelled_by_peer", "cancelled by the other device")
                    .with("reason", reason)
            }
            Ok(Some(Ok(_))) => continue,
            Ok(Some(Err(_))) | Ok(None) | Err(_) => break,
        }
    }
    if rejected(live) {
        damaged()
    } else {
        e
    }
}
