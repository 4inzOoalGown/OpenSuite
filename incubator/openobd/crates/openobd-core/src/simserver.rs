use crate::sim::{SimConfig, Simulator};
use std::io::{self, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;

pub struct Server {
    pub endpoint: String,
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl Server {
    pub fn stop(mut self) {
        self.shutdown();
    }
    fn shutdown(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn serve_stream(mut s: TcpStream, cfg: SimConfig, stop: Arc<AtomicBool>) {
    let mut sim = Simulator::new(cfg);
    let _ = s.set_read_timeout(Some(Duration::from_millis(100)));
    let _ = s.set_nodelay(true);
    let mut buf = [0u8; 256];
    while !stop.load(Ordering::SeqCst) {
        match s.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                let out = sim.feed(&buf[..n]);
                if !out.is_empty() && s.write_all(&out).is_err() {
                    break;
                }
            }
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) => {}
            Err(_) => break,
        }
    }
}

pub fn serve_tcp(addr: &str, cfg: SimConfig) -> io::Result<Server> {
    let l = TcpListener::bind(addr)?;
    let local: SocketAddr = l.local_addr()?;
    if !local.ip().is_loopback() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "the simulator only listens on loopback addresses",
        ));
    }
    l.set_nonblocking(true)?;
    let stop = Arc::new(AtomicBool::new(false));
    let st = stop.clone();
    let handle = std::thread::spawn(move || {
        let mut workers = Vec::new();
        while !st.load(Ordering::SeqCst) {
            match l.accept() {
                Ok((s, _)) => {
                    let _ = s.set_nonblocking(false);
                    let (c, st2) = (cfg.clone(), st.clone());
                    workers.push(std::thread::spawn(move || serve_stream(s, c, st2)));
                }
                Err(_) => std::thread::sleep(Duration::from_millis(20)),
            }
        }
        for w in workers {
            let _ = w.join();
        }
    });
    Ok(Server {
        endpoint: local.to_string(),
        stop,
        handle: Some(handle),
    })
}

#[cfg(unix)]
pub fn serve_pty(cfg: SimConfig) -> io::Result<Server> {
    use std::ffi::CStr;
    use std::os::fd::FromRawFd;
    let master = unsafe { libc::posix_openpt(libc::O_RDWR | libc::O_NOCTTY) };
    if master < 0 {
        return Err(io::Error::last_os_error());
    }
    let mfile = unsafe { std::fs::File::from_raw_fd(master) };
    if unsafe { libc::grantpt(master) } != 0 || unsafe { libc::unlockpt(master) } != 0 {
        return Err(io::Error::last_os_error());
    }
    let mut name = [0 as libc::c_char; 128];
    if unsafe { libc::ptsname_r(master, name.as_mut_ptr(), name.len()) } != 0 {
        return Err(io::Error::last_os_error());
    }
    let path = unsafe { CStr::from_ptr(name.as_ptr()) }
        .to_string_lossy()
        .into_owned();
    let slave = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(&path)?;
    unsafe {
        use std::os::fd::AsRawFd;
        let mut t: libc::termios = std::mem::zeroed();
        if libc::tcgetattr(slave.as_raw_fd(), &mut t) == 0 {
            libc::cfmakeraw(&mut t);
            libc::tcsetattr(slave.as_raw_fd(), libc::TCSANOW, &t);
        }
    }
    let stop = Arc::new(AtomicBool::new(false));
    let st = stop.clone();
    let handle = std::thread::spawn(move || {
        let _keep = slave;
        let mut m = mfile;
        let mut sim = Simulator::new(cfg);
        let mut buf = [0u8; 256];
        while !st.load(Ordering::SeqCst) {
            let mut p = libc::pollfd {
                fd: master,
                events: libc::POLLIN,
                revents: 0,
            };
            let r = unsafe { libc::poll(&mut p, 1, 100) };
            if r <= 0 || p.revents & libc::POLLIN == 0 {
                if r > 0 && p.revents & (libc::POLLERR | libc::POLLNVAL) != 0 {
                    std::thread::sleep(Duration::from_millis(50));
                }
                continue;
            }
            match m.read(&mut buf) {
                Ok(0) => std::thread::sleep(Duration::from_millis(20)),
                Ok(n) => {
                    let out = sim.feed(&buf[..n]);
                    if !out.is_empty() {
                        let _ = m.write_all(&out);
                    }
                }
                Err(_) => std::thread::sleep(Duration::from_millis(20)),
            }
        }
    });
    Ok(Server {
        endpoint: path,
        stop,
        handle: Some(handle),
    })
}
