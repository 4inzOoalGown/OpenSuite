use crate::now_ms;
use mdns_sd::{ServiceDaemon, ServiceEvent, ServiceInfo};
use serde::Serialize;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

pub const SERVICE: &str = "_opentransfer._udp.local.";

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Device {
    pub name: String,
    pub fingerprint: String,
    pub addresses: Vec<String>,
    pub port: u16,
    pub seen: i64,
}

pub struct Discovery {
    daemon: ServiceDaemon,
    devices: Arc<Mutex<HashMap<String, Device>>>,
    pub announced: Option<u16>,
}

fn label(name: &str) -> String {
    let s: String = name
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == '-' || *c == ' ')
        .take(40)
        .collect();
    if s.trim().is_empty() {
        "device".into()
    } else {
        s.trim().to_string()
    }
}

impl Discovery {
    pub fn start(name: &str, fingerprint: &str, port: Option<u16>) -> Result<Discovery, String> {
        let daemon = ServiceDaemon::new().map_err(|e| e.to_string())?;
        if let Some(port) = port {
            let instance = format!("{} {}", label(name), &fingerprint[..8]);
            let host = format!("opentransfer-{}.local.", &fingerprint[..12]);
            let props = [("name", name), ("fp", fingerprint)];
            let info = ServiceInfo::new(SERVICE, &instance, &host, "", port, &props[..])
                .map_err(|e| e.to_string())?
                .enable_addr_auto();
            daemon.register(info).map_err(|e| e.to_string())?;
        }
        let rx = daemon.browse(SERVICE).map_err(|e| e.to_string())?;
        let devices: Arc<Mutex<HashMap<String, Device>>> = Arc::default();
        let d = devices.clone();
        let own = fingerprint.to_string();
        std::thread::spawn(move || {
            while let Ok(ev) = rx.recv() {
                let mut map = d.lock().unwrap_or_else(|e| e.into_inner());
                match ev {
                    ServiceEvent::ServiceResolved(s) => {
                        let fp = s.get_property_val_str("fp").unwrap_or("").to_lowercase();
                        if !crate::identity::valid_fingerprint(&fp) || fp == own {
                            continue;
                        }
                        let name: String = s
                            .get_property_val_str("name")
                            .unwrap_or("")
                            .chars()
                            .filter(|c| !c.is_control())
                            .take(64)
                            .collect();
                        let mut addresses: Vec<String> = s
                            .get_addresses()
                            .iter()
                            .map(|a| a.to_ip_addr())
                            .filter(|a| !a.is_loopback())
                            .map(|a| std::net::SocketAddr::new(a, s.get_port()).to_string())
                            .collect();
                        addresses.sort();
                        map.insert(
                            s.get_fullname().to_string(),
                            Device {
                                name,
                                fingerprint: fp,
                                addresses,
                                port: s.get_port(),
                                seen: now_ms(),
                            },
                        );
                    }
                    ServiceEvent::ServiceRemoved(_, full) => {
                        map.remove(&full);
                    }
                    ServiceEvent::SearchStopped(_) => break,
                    _ => {}
                }
            }
        });
        Ok(Discovery {
            daemon,
            devices,
            announced: port,
        })
    }

    pub fn devices(&self) -> Vec<Device> {
        let mut v: Vec<Device> = self
            .devices
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .values()
            .cloned()
            .collect();
        v.sort_by(|a, b| a.name.cmp(&b.name).then(a.fingerprint.cmp(&b.fingerprint)));
        v
    }

    pub fn stop(self) {
        let _ = self.daemon.shutdown();
    }
}
