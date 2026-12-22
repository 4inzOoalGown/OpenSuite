use crate::identity;
use mdns_sd::{ServiceDaemon, ServiceEvent, ServiceInfo};
use serde::Serialize;
use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, Mutex, MutexGuard};

pub const SERVICE: &str = "_opensync._udp.local.";
pub const MAX_FOUND: usize = 200;
pub const MAX_ADDRESSES: usize = 4;
pub const MAX_NAME: usize = 64;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Found {
    pub id: String,
    pub name: String,
    pub addresses: Vec<SocketAddr>,
}

#[derive(Default)]
pub struct Registry(Mutex<HashMap<String, Found>>);

fn hidden(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{ad}' | '\u{61c}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}')
}

pub fn clean_name(s: &str) -> String {
    let s: String = s.chars().filter(|c| !hidden(*c)).take(MAX_NAME).collect();
    s.trim().to_string()
}

fn usable(ip: &IpAddr) -> bool {
    match ip {
        IpAddr::V4(a) => {
            !a.is_loopback() && !a.is_unspecified() && !a.is_multicast() && !a.is_broadcast()
        }
        IpAddr::V6(a) => {
            !a.is_loopback()
                && !a.is_unspecified()
                && !a.is_multicast()
                && !a.is_unicast_link_local()
        }
    }
}

impl Registry {
    fn map(&self) -> MutexGuard<'_, HashMap<String, Found>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn resolved(&self, key: &str, own: &str, id: &str, name: &str, addrs: Vec<SocketAddr>) {
        let id = identity::normalize(id).filter(|i| i != own);
        let mut addresses = addrs;
        addresses.retain(|a| a.port() > 0);
        addresses.sort_by_key(|a| (a.is_ipv6(), *a));
        addresses.dedup();
        addresses.truncate(MAX_ADDRESSES);
        let mut map = self.map();
        let Some(id) = id.filter(|_| !addresses.is_empty()) else {
            map.remove(key);
            return;
        };
        if map.len() >= MAX_FOUND && !map.contains_key(key) {
            return;
        }
        map.insert(
            key.to_string(),
            Found {
                id,
                name: clean_name(name),
                addresses,
            },
        );
    }

    pub fn removed(&self, key: &str) {
        self.map().remove(key);
    }

    pub fn clear(&self) {
        self.map().clear();
    }

    pub fn devices(&self) -> Vec<Found> {
        let mut v: Vec<Found> = self.map().values().cloned().collect();
        v.sort_by(|a, b| {
            (&a.name, &a.id, &a.addresses[..]).cmp(&(&b.name, &b.id, &b.addresses[..]))
        });
        v
    }

    pub fn addresses(&self, id: &str) -> Vec<SocketAddr> {
        let mut v: Vec<SocketAddr> = vec![];
        for f in self.devices().into_iter().filter(|f| f.id == id) {
            for a in f.addresses {
                if v.len() < MAX_ADDRESSES * 2 && !v.contains(&a) {
                    v.push(a);
                }
            }
        }
        v
    }
}

pub struct Discovery {
    daemon: ServiceDaemon,
    pub name: String,
    pub listening: Option<SocketAddr>,
    pub announcing: bool,
}

fn announcement(name: &str, id: &str, at: SocketAddr) -> Result<ServiceInfo, String> {
    let mut text = clean_name(name);
    while text.len() > 200 {
        text.pop();
    }
    let instance = format!("OpenSync {}", identity::short(id));
    let host = format!("opensync-{}.local.", id[..12].to_lowercase());
    let props = [("name", text.as_str()), ("id", id)];
    let auto = at.ip().is_unspecified();
    let ip = if auto {
        String::new()
    } else {
        at.ip().to_string()
    };
    let info = ServiceInfo::new(
        SERVICE,
        &instance,
        &host,
        ip.as_str(),
        at.port(),
        &props[..],
    )
    .map_err(|e| e.to_string())?;
    Ok(if auto { info.enable_addr_auto() } else { info })
}

impl Discovery {
    pub fn start(
        name: &str,
        id: &str,
        listening: Option<SocketAddr>,
        found: Arc<Registry>,
    ) -> Result<Discovery, String> {
        let daemon = ServiceDaemon::new().map_err(|e| e.to_string())?;
        let at = listening.filter(|a| a.ip().is_unspecified() || usable(&a.ip()));
        if let Some(at) = at {
            daemon
                .register(announcement(name, id, at)?)
                .map_err(|e| e.to_string())?;
        }
        let rx = daemon.browse(SERVICE).map_err(|e| e.to_string())?;
        let own = id.to_string();
        std::thread::Builder::new()
            .name("opensync-mdns".into())
            .spawn(move || {
                while let Ok(ev) = rx.recv() {
                    match ev {
                        ServiceEvent::ServiceResolved(s) => {
                            let addrs = s
                                .get_addresses()
                                .iter()
                                .map(|a| a.to_ip_addr())
                                .filter(usable)
                                .map(|a| SocketAddr::new(a, s.get_port()))
                                .collect();
                            found.resolved(
                                s.get_fullname(),
                                &own,
                                s.get_property_val_str("id").unwrap_or(""),
                                s.get_property_val_str("name").unwrap_or(""),
                                addrs,
                            );
                        }
                        ServiceEvent::ServiceRemoved(_, full) => found.removed(&full),
                        ServiceEvent::SearchStopped(_) => break,
                        _ => {}
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(Discovery {
            daemon,
            name: name.to_string(),
            listening,
            announcing: at.is_some(),
        })
    }

    pub fn stop(self) {
        let _ = self.daemon.shutdown();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(s: &str) -> SocketAddr {
        s.parse().unwrap()
    }

    #[test]
    fn found_devices_are_cleaned_and_bounded() {
        let (own, id) = ("A".repeat(52), format!("{}A", "B".repeat(51)));
        let r = Registry::default();
        let addrs = || vec![at("192.168.1.9:22700")];
        r.resolved("x", &own, &own, "me", addrs());
        r.resolved("y", &own, "not an id", "bad", addrs());
        r.resolved("z", &own, &id, "no address", vec![]);
        r.resolved("p", &own, &id, "no port", vec![at("192.168.1.9:0")]);
        assert!(r.devices().is_empty());

        let name = format!("\u{202e}Lap\u{0}top\n\u{200b}{}", "x".repeat(500));
        let many = (0..20)
            .map(|i| at(&format!("10.0.0.{i}:22700")))
            .chain([at("[2001:db8::1]:22700")])
            .rev()
            .collect();
        r.resolved("a", &own, &id.to_lowercase(), &name, many);
        let d = r.devices();
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].id, id);
        assert!(d[0].name.starts_with("Laptopxxx"));
        assert_eq!(d[0].name.chars().count(), MAX_NAME);
        assert_eq!(d[0].addresses.len(), MAX_ADDRESSES);
        assert_eq!(d[0].addresses[0], at("10.0.0.0:22700"));

        for i in 0..MAX_FOUND * 2 {
            r.resolved(&format!("flood{i}"), &own, &id, "n", addrs());
        }
        assert_eq!(r.devices().len(), MAX_FOUND);
        assert!(r.addresses(&id).len() <= MAX_ADDRESSES * 2);
        assert!(r.addresses(&own).is_empty());
        r.removed("a");
        assert_eq!(r.devices().len(), MAX_FOUND - 1);
        r.clear();
        assert!(r.devices().is_empty());
    }

    #[test]
    fn announcement_holds_only_name_and_id() {
        let id = "C".repeat(52);
        let i = announcement(&"\u{1F4BB}".repeat(64), &id, at("0.0.0.0:22700")).unwrap();
        assert!(i.is_addr_auto());
        let mut keys: Vec<&str> = i.get_properties().iter().map(|p| p.key()).collect();
        keys.sort();
        assert_eq!(keys, ["id", "name"]);
        assert_eq!(i.get_property_val_str("id"), Some(id.as_str()));
        assert_eq!(i.get_type(), SERVICE);
        let i = announcement("Desk", &id, at("192.168.1.5:22700")).unwrap();
        assert!(!i.is_addr_auto());
        assert_eq!(i.get_addresses_v4().len(), 1);
    }

    #[test]
    fn unusable_addresses() {
        for bad in [
            "127.0.0.1",
            "0.0.0.0",
            "224.0.0.251",
            "::1",
            "::",
            "fe80::1",
        ] {
            assert!(!usable(&bad.parse().unwrap()), "{bad}");
        }
        for ok in ["192.168.1.2", "169.254.3.4", "fd00::2"] {
            assert!(usable(&ok.parse().unwrap()), "{ok}");
        }
    }
}
