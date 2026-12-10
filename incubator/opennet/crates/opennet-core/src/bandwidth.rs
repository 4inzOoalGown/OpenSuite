use crate::limits::{Limiter, MAX_BW_SECS};
use crate::{now_ms, Error, Result};
use serde::Serialize;
use std::io::{BufRead, BufReader, ErrorKind, Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const MAGIC: &str = "OPENNET-BW/1";
pub const DEFAULT_PORT: u16 = 47301;
pub const MAX_BAD_CODES: u32 = 5;
const CHUNK: usize = 64 * 1024;

#[derive(Debug, Clone, Serialize)]
pub struct BwResult {
    pub at: i64,
    pub peer: String,
    pub mode: String,
    pub secs: u64,
    pub bytes: u64,
    pub ms: f64,
    pub mbps: f64,
    pub measured_by: &'static str,
}

#[derive(Debug, Clone, Serialize)]
pub struct ServerSession {
    pub at: i64,
    pub peer: String,
    pub mode: String,
    pub bytes: u64,
    pub ms: f64,
    pub result: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ServerInfo {
    pub addr: String,
    pub code: String,
    pub started: i64,
    pub sessions: Vec<ServerSession>,
    pub bad_codes: u32,
    pub locked: bool,
}

pub struct Server {
    info: Arc<Mutex<ServerInfo>>,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

fn mbps(bytes: u64, el: Duration) -> f64 {
    let s = el.as_secs_f64();
    if s <= 0.0 {
        return 0.0;
    }
    ((bytes as f64 * 8.0 / s / 1_000_000.0) * 1000.0).round() / 1000.0
}

fn ms(d: Duration) -> f64 {
    (d.as_secs_f64() * 1_000_000.0).round() / 1000.0
}

pub fn new_code() -> String {
    use std::hash::{BuildHasher, Hasher};
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u128(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0),
    );
    format!("{:06}", h.finish() % 1_000_000)
}

fn bw_io(e: std::io::Error) -> Error {
    Error::new("bw_io", e.to_string()).with("detail", e.to_string())
}

fn serve_one(stream: TcpStream, code: &str, stop: &AtomicBool) -> std::io::Result<ServerSession> {
    let peer = stream
        .peer_addr()
        .map(|a| a.to_string())
        .unwrap_or_default();
    let at = now_ms();
    stream.set_read_timeout(Some(Duration::from_secs(3)))?;
    stream.set_write_timeout(Some(Duration::from_secs(3)))?;
    let mut rd = BufReader::new(stream.try_clone()?);
    let mut line = String::new();
    (&mut rd).take(128).read_line(&mut line)?;
    let f: Vec<&str> = line.split_whitespace().collect();
    let mut w = stream;
    let fail = |w: &mut TcpStream, why: &str| -> std::io::Result<ServerSession> {
        w.write_all(format!("ERR {why}\n").as_bytes())?;
        Ok(ServerSession {
            at,
            peer: peer.clone(),
            mode: String::new(),
            bytes: 0,
            ms: 0.0,
            result: why.into(),
        })
    };
    if f.len() != 4 || f[0] != MAGIC {
        return fail(&mut w, "protocol");
    }
    if f[1] != code {
        return fail(&mut w, "code");
    }
    let secs: u64 = match f[3].parse() {
        Ok(s) if (1..=MAX_BW_SECS).contains(&s) => s,
        _ => return fail(&mut w, "secs"),
    };
    let mode = f[2].to_string();
    w.write_all(b"OK\n")?;
    let mut buf = vec![0u8; CHUNK];
    let mut bytes = 0u64;
    let start = Instant::now();
    match mode.as_str() {
        "up" => {
            rd.get_ref()
                .set_read_timeout(Some(Duration::from_secs(secs + 3)))?;
            loop {
                let n = rd.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                bytes += n as u64;
                if start.elapsed() > Duration::from_secs(secs + 3) || stop.load(Ordering::Relaxed) {
                    break;
                }
            }
            let el = start.elapsed();
            w.write_all(format!("RESULT {bytes} {}\n", el.as_micros()).as_bytes())?;
            Ok(ServerSession {
                at,
                peer,
                mode,
                bytes,
                ms: ms(el),
                result: "ok".into(),
            })
        }
        "down" => {
            let end = Duration::from_secs(secs);
            while start.elapsed() < end && !stop.load(Ordering::Relaxed) {
                match w.write(&buf) {
                    Ok(n) => bytes += n as u64,
                    Err(e)
                        if e.kind() == ErrorKind::BrokenPipe
                            || e.kind() == ErrorKind::ConnectionReset =>
                    {
                        break
                    }
                    Err(e) => return Err(e),
                }
            }
            let el = start.elapsed();
            let _ = w.shutdown(Shutdown::Write);
            buf.truncate(16);
            let _ = rd.read(&mut buf);
            Ok(ServerSession {
                at,
                peer,
                mode,
                bytes,
                ms: ms(el),
                result: "ok".into(),
            })
        }
        _ => fail(&mut w, "mode"),
    }
}

impl Server {
    pub fn start(addr: SocketAddr, code: String) -> Result<Server> {
        let l = TcpListener::bind(addr).map_err(|e| {
            Error::new("bw_bind", format!("{addr}: {e}"))
                .with("addr", addr.to_string())
                .with("detail", e.to_string())
        })?;
        l.set_nonblocking(true).map_err(bw_io)?;
        let local = l.local_addr().map_err(bw_io)?;
        let info = Arc::new(Mutex::new(ServerInfo {
            addr: local.to_string(),
            code: code.clone(),
            started: now_ms(),
            sessions: vec![],
            bad_codes: 0,
            locked: false,
        }));
        let stop = Arc::new(AtomicBool::new(false));
        let (i2, s2) = (info.clone(), stop.clone());
        let thread = std::thread::spawn(move || {
            while !s2.load(Ordering::Relaxed) {
                match l.accept() {
                    Ok((s, _)) => {
                        let _ = s.set_nonblocking(false);
                        let r = serve_one(s, &code, &s2);
                        let mut g = i2.lock().unwrap_or_else(|e| e.into_inner());
                        if g.sessions.len() >= 50 {
                            g.sessions.remove(0);
                        }
                        if matches!(&r, Ok(sess) if sess.result == "code") {
                            g.bad_codes += 1;
                        }
                        match r {
                            Ok(sess) => g.sessions.push(sess),
                            Err(e) => g.sessions.push(ServerSession {
                                at: now_ms(),
                                peer: String::new(),
                                mode: String::new(),
                                bytes: 0,
                                ms: 0.0,
                                result: e.to_string(),
                            }),
                        }
                        if g.bad_codes >= MAX_BAD_CODES {
                            g.locked = true;
                            g.sessions.push(ServerSession {
                                at: now_ms(),
                                peer: String::new(),
                                mode: String::new(),
                                bytes: 0,
                                ms: 0.0,
                                result: "locked".into(),
                            });
                            break;
                        }
                    }
                    Err(e) if e.kind() == ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(50))
                    }
                    Err(_) => std::thread::sleep(Duration::from_millis(200)),
                }
            }
        });
        Ok(Server {
            info,
            stop,
            thread: Some(thread),
        })
    }

    pub fn info(&self) -> ServerInfo {
        self.info.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn stop(mut self) {
        self.halt();
    }

    fn halt(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.halt();
    }
}

pub fn run(
    lim: &Arc<Limiter>,
    peer: SocketAddr,
    code: &str,
    mode: &str,
    secs: u64,
    timeout: Duration,
) -> Result<BwResult> {
    if mode != "up" && mode != "down" {
        return Err(Error::invalid("mode", "mode must be up or down"));
    }
    if !(1..=MAX_BW_SECS).contains(&secs) {
        return Err(Error::new(
            "limit_range",
            format!("secs must be between 1 and {MAX_BW_SECS}"),
        )
        .with("field", "secs")
        .with("min", 1)
        .with("max", MAX_BW_SECS));
    }
    let code = code.trim();
    if code.is_empty() || code.len() > 32 || code.contains(char::is_whitespace) {
        return Err(Error::required("code"));
    }
    let _p = lim.acquire(peer.ip(), "bandwidth");
    let at = now_ms();
    let mut s = TcpStream::connect_timeout(&peer, timeout).map_err(|e| {
        Error::new("bw_connect", format!("{peer}: {e}"))
            .with("peer", peer.to_string())
            .with("detail", e.to_string())
    })?;
    s.set_read_timeout(Some(timeout)).map_err(bw_io)?;
    s.set_write_timeout(Some(Duration::from_secs(secs + 3)))
        .map_err(bw_io)?;
    s.write_all(format!("{MAGIC} {code} {mode} {secs}\n").as_bytes())
        .map_err(bw_io)?;
    let mut rd = BufReader::new(s.try_clone().map_err(bw_io)?);
    let mut line = String::new();
    (&mut rd).take(128).read_line(&mut line).map_err(|_| {
        Error::new(
            "bw_not_opennet",
            "the peer did not answer as an OpenNet bandwidth server",
        )
    })?;
    let line = line.trim();
    if let Some(why) = line.strip_prefix("ERR ") {
        return Err(Error::new("bw_refused", format!("server refused: {why}"))
            .with("reason", why.to_string()));
    }
    if line != "OK" {
        return Err(Error::new(
            "bw_not_opennet",
            "the peer did not answer as an OpenNet bandwidth server",
        ));
    }
    let mut buf = vec![0u8; CHUNK];
    if mode == "up" {
        for (i, b) in buf.iter_mut().enumerate() {
            *b = (i % 251) as u8;
        }
        let start = Instant::now();
        let mut sent = 0u64;
        while start.elapsed() < Duration::from_secs(secs) {
            s.write_all(&buf).map_err(bw_io)?;
            sent += buf.len() as u64;
        }
        let el = start.elapsed();
        s.shutdown(Shutdown::Write).map_err(bw_io)?;
        rd.get_ref()
            .set_read_timeout(Some(Duration::from_secs(secs + 5)))
            .map_err(bw_io)?;
        let mut res = String::new();
        let _ = (&mut rd).take(128).read_line(&mut res);
        let f: Vec<&str> = res.split_whitespace().collect();
        if f.len() == 3 && f[0] == "RESULT" {
            if let (Ok(b), Ok(us)) = (f[1].parse::<u64>(), f[2].parse::<u64>()) {
                let d = Duration::from_micros(us);
                return Ok(BwResult {
                    at,
                    peer: peer.to_string(),
                    mode: mode.into(),
                    secs,
                    bytes: b,
                    ms: ms(d),
                    mbps: mbps(b, d),
                    measured_by: "server",
                });
            }
        }
        Ok(BwResult {
            at,
            peer: peer.to_string(),
            mode: mode.into(),
            secs,
            bytes: sent,
            ms: ms(el),
            mbps: mbps(sent, el),
            measured_by: "client",
        })
    } else {
        rd.get_ref()
            .set_read_timeout(Some(Duration::from_secs(secs + 5)))
            .map_err(bw_io)?;
        let start = Instant::now();
        let mut got = 0u64;
        loop {
            let n = rd.read(&mut buf).map_err(bw_io)?;
            if n == 0 {
                break;
            }
            got += n as u64;
            if start.elapsed() > Duration::from_secs(secs + 5) {
                break;
            }
        }
        let el = start.elapsed();
        Ok(BwResult {
            at,
            peer: peer.to_string(),
            mode: mode.into(),
            secs,
            bytes: got,
            ms: ms(el),
            mbps: mbps(got, el),
            measured_by: "client",
        })
    }
}
