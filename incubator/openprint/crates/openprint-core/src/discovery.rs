use crate::{Error, Result};
use mdns_sd::{ResolvedService, ServiceDaemon, ServiceEvent};
use serde::Serialize;
use std::net::Ipv4Addr;
use std::time::{Duration, Instant};

pub const SERVICES: [(&str, &str); 2] = [
    ("_octoprint._tcp.local.", "octoprint"),
    ("_moonraker._tcp.local.", "moonraker"),
];

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Found {
    pub kind: String,
    pub name: String,
    pub url: String,
    pub host: String,
}

pub fn candidate(kind: &str, s: &ResolvedService) -> Option<Found> {
    let v4: Vec<Ipv4Addr> = s.get_addresses_v4().into_iter().collect();
    found(
        kind,
        s.get_fullname(),
        s.get_hostname(),
        s.get_port(),
        v4,
        s.get_property_val_str("path"),
    )
}

pub fn found(
    kind: &str,
    fullname: &str,
    host: &str,
    port: u16,
    mut v4: Vec<Ipv4Addr>,
    path: Option<&str>,
) -> Option<Found> {
    v4.sort();
    let ip = v4.first()?;
    let path = path
        .filter(|p| p.starts_with('/') && !p.contains(['?', '#', '@']))
        .unwrap_or("/")
        .trim_end_matches('/');
    let name = fullname
        .split("._")
        .next()
        .unwrap_or(fullname)
        .replace("\\032", " ")
        .replace('\\', "");
    Some(Found {
        kind: kind.into(),
        name,
        url: format!("http://{ip}:{port}{path}"),
        host: host.trim_end_matches('.').to_string(),
    })
}

pub fn browse(timeout: Duration) -> Result<Vec<Found>> {
    let d = ServiceDaemon::new()
        .map_err(|e| Error::new("discovery_failed", format!("mDNS could not start: {e}")))?;
    let mut rx = Vec::new();
    for (ty, kind) in SERVICES {
        let r = d
            .browse(ty)
            .map_err(|e| Error::new("discovery_failed", format!("mDNS browse failed: {e}")))?;
        rx.push((kind, r));
    }
    let end = Instant::now() + timeout;
    let mut out: Vec<Found> = Vec::new();
    while Instant::now() < end {
        let mut any = false;
        for (kind, r) in &rx {
            while let Ok(ev) = r.try_recv() {
                any = true;
                if let ServiceEvent::ServiceResolved(s) = ev {
                    if let Some(f) = candidate(kind, &s) {
                        if !out.iter().any(|o| o.url == f.url) {
                            out.push(f);
                        }
                    }
                }
            }
        }
        if !any {
            std::thread::sleep(Duration::from_millis(50));
        }
    }
    let _ = d.shutdown();
    out.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolved_services_become_manual_urls() {
        let f = found(
            "octoprint",
            "Ender\\032Lab._octoprint._tcp.local.",
            "ender.local.",
            80,
            vec![Ipv4Addr::new(192, 168, 1, 20)],
            Some("/"),
        )
        .unwrap();
        assert_eq!(
            (f.name.as_str(), f.url.as_str(), f.host.as_str()),
            ("Ender Lab", "http://192.168.1.20:80", "ender.local")
        );
        let f = found(
            "moonraker",
            "voron._moonraker._tcp.local.",
            "voron.local.",
            7125,
            vec![Ipv4Addr::new(10, 0, 0, 9), Ipv4Addr::new(10, 0, 0, 5)],
            Some("/printer/"),
        )
        .unwrap();
        assert_eq!(f.url, "http://10.0.0.5:7125/printer");
        assert_eq!(
            found(
                "moonraker",
                "x._moonraker._tcp.local.",
                "x.local.",
                1,
                vec![Ipv4Addr::new(10, 0, 0, 5)],
                Some("@evil")
            )
            .unwrap()
            .url,
            "http://10.0.0.5:1"
        );
        assert!(found("moonraker", "x", "x", 1, vec![], None).is_none());
    }
}
