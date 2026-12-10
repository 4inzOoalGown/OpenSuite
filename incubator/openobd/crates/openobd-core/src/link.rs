use crate::sim::{SimConfig, Simulator};
use std::collections::VecDeque;
use std::io::{self, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

pub trait Link: Send {
    fn send(&mut self, bytes: &[u8]) -> io::Result<()>;
    fn recv(&mut self, buf: &mut [u8], timeout: Duration) -> io::Result<usize>;
    fn label(&self) -> String;
}

pub struct TcpLink {
    stream: TcpStream,
    addr: String,
}

impl TcpLink {
    pub fn connect(addr: &str, timeout: Duration) -> io::Result<TcpLink> {
        let mut last = io::Error::new(io::ErrorKind::NotFound, "address could not be resolved");
        for a in addr.to_socket_addrs()? {
            match TcpStream::connect_timeout(&a, timeout) {
                Ok(stream) => {
                    let _ = stream.set_nodelay(true);
                    return Ok(TcpLink {
                        stream,
                        addr: addr.to_string(),
                    });
                }
                Err(e) => last = e,
            }
        }
        Err(last)
    }
}

impl Link for TcpLink {
    fn send(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.stream.write_all(bytes)?;
        self.stream.flush()
    }
    fn recv(&mut self, buf: &mut [u8], timeout: Duration) -> io::Result<usize> {
        let poll = timeout <= Duration::from_millis(1);
        if poll {
            self.stream.set_nonblocking(true)?;
        } else {
            self.stream.set_read_timeout(Some(timeout))?;
        }
        let r = self.stream.read(buf);
        if poll {
            self.stream.set_nonblocking(false)?;
        }
        match r {
            Ok(0) => Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "the adapter closed the connection",
            )),
            Ok(n) => Ok(n),
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) =>
            {
                Ok(0)
            }
            Err(e) => Err(e),
        }
    }
    fn label(&self) -> String {
        self.addr.clone()
    }
}

pub struct SerialLink {
    port: Box<dyn serialport::SerialPort>,
    name: String,
}

impl SerialLink {
    pub fn open(name: &str, baud: u32) -> io::Result<SerialLink> {
        let port = serialport::new(name, baud)
            .timeout(Duration::from_millis(100))
            .open()
            .map_err(io::Error::from)?;
        Ok(SerialLink {
            port,
            name: name.to_string(),
        })
    }
}

impl Link for SerialLink {
    fn send(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.port.write_all(bytes)?;
        self.port.flush()
    }
    fn recv(&mut self, buf: &mut [u8], timeout: Duration) -> io::Result<usize> {
        self.port
            .set_timeout(timeout.max(Duration::from_millis(1)))
            .map_err(io::Error::from)?;
        match self.port.read(buf) {
            Ok(n) => Ok(n),
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) =>
            {
                Ok(0)
            }
            Err(e) => Err(e),
        }
    }
    fn label(&self) -> String {
        self.name.clone()
    }
}

pub struct SimLink {
    sim: Simulator,
    out: VecDeque<u8>,
}

impl SimLink {
    pub fn new(cfg: SimConfig) -> SimLink {
        SimLink {
            sim: Simulator::new(cfg),
            out: VecDeque::new(),
        }
    }
}

impl Link for SimLink {
    fn send(&mut self, bytes: &[u8]) -> io::Result<()> {
        let r = self.sim.feed(bytes);
        self.out.extend(r);
        Ok(())
    }
    fn recv(&mut self, buf: &mut [u8], timeout: Duration) -> io::Result<usize> {
        if self.out.is_empty() {
            std::thread::sleep(timeout);
            return Ok(0);
        }
        let n = buf.len().min(self.out.len());
        for (i, b) in self.out.drain(..n).enumerate() {
            buf[i] = b;
        }
        Ok(n)
    }
    fn label(&self) -> String {
        format!("simulator:{}", self.sim.cfg.scenario.id())
    }
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct PortInfo {
    pub name: String,
    pub kind: String,
    pub detail: Option<String>,
}

pub fn list_ports() -> Vec<PortInfo> {
    let mut v: Vec<PortInfo> = serialport::available_ports()
        .unwrap_or_default()
        .into_iter()
        .map(|p| {
            let (kind, detail) = match p.port_type {
                serialport::SerialPortType::UsbPort(u) => (
                    "usb",
                    Some(
                        [
                            Some(format!("{:04x}:{:04x}", u.vid, u.pid)),
                            u.manufacturer,
                            u.product,
                        ]
                        .into_iter()
                        .flatten()
                        .collect::<Vec<_>>()
                        .join(" "),
                    ),
                ),
                serialport::SerialPortType::BluetoothPort => ("bluetooth", None),
                serialport::SerialPortType::PciPort => ("pci", None),
                serialport::SerialPortType::Unknown => ("unknown", None),
            };
            PortInfo {
                name: p.port_name,
                kind: kind.into(),
                detail,
            }
        })
        .collect();
    v.sort_by(|a, b| a.name.cmp(&b.name));
    v
}
