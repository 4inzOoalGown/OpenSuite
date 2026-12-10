use crate::{now_ms, Error, Result};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::net::IpAddr;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

pub const MAX_RATE: u32 = 10;
pub const MAX_CONCURRENCY: u32 = 4;
pub const MIN_HOST_INTERVAL_MS: u64 = 250;
pub const MAX_HOST_INTERVAL_MS: u64 = 60_000;
pub const MIN_TIMEOUT_MS: u64 = 200;
pub const MAX_TIMEOUT_MS: u64 = 10_000;
pub const MIN_MONITOR_INTERVAL_S: u64 = 30;
pub const MAX_MONITOR_INTERVAL_S: u64 = 86_400;
pub const MAX_PORTS: usize = 4;
pub const MAX_HOPS: u8 = 30;
pub const MAX_WALK: usize = 2000;
pub const MAX_BW_SECS: u64 = 10;
pub const MAX_LATENCY_COUNT: u32 = 20;
const ACTIVITY: usize = 500;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub struct Limits {
    pub rate: u32,
    pub concurrency: u32,
    pub host_interval_ms: u64,
    pub timeout_ms: u64,
}

impl Default for Limits {
    fn default() -> Limits {
        Limits {
            rate: 4,
            concurrency: 2,
            host_interval_ms: 1000,
            timeout_ms: 2000,
        }
    }
}

fn range_err(field: &str, min: u64, max: u64) -> Error {
    Error::new(
        "limit_range",
        format!("{field} must be between {min} and {max}"),
    )
    .with("field", field)
    .with("min", min)
    .with("max", max)
}

impl Limits {
    pub fn caps() -> serde_json::Value {
        serde_json::json!({
            "rate": MAX_RATE,
            "concurrency": MAX_CONCURRENCY,
            "host_interval_ms": MIN_HOST_INTERVAL_MS,
            "timeout_ms": [MIN_TIMEOUT_MS, MAX_TIMEOUT_MS],
            "monitor_interval_s": MIN_MONITOR_INTERVAL_S,
            "ports": MAX_PORTS,
            "hops": MAX_HOPS,
            "walk": MAX_WALK,
            "bandwidth_secs": MAX_BW_SECS,
            "latency_count": MAX_LATENCY_COUNT,
        })
    }

    pub fn validate(&self) -> Result<()> {
        if !(1..=MAX_RATE).contains(&self.rate) {
            return Err(range_err("rate", 1, MAX_RATE.into()));
        }
        if !(1..=MAX_CONCURRENCY).contains(&self.concurrency) {
            return Err(range_err("concurrency", 1, MAX_CONCURRENCY.into()));
        }
        if !(MIN_HOST_INTERVAL_MS..=MAX_HOST_INTERVAL_MS).contains(&self.host_interval_ms) {
            return Err(range_err(
                "host_interval_ms",
                MIN_HOST_INTERVAL_MS,
                MAX_HOST_INTERVAL_MS,
            ));
        }
        if !(MIN_TIMEOUT_MS..=MAX_TIMEOUT_MS).contains(&self.timeout_ms) {
            return Err(range_err("timeout_ms", MIN_TIMEOUT_MS, MAX_TIMEOUT_MS));
        }
        Ok(())
    }

    pub fn timeout(&self) -> Duration {
        Duration::from_millis(self.timeout_ms)
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Activity {
    pub at: i64,
    pub ip: String,
    pub kind: &'static str,
}

struct State {
    limits: Limits,
    next: Instant,
    hosts: HashMap<IpAddr, Instant>,
    active: u32,
    issued: u64,
    recent: VecDeque<Activity>,
}

pub struct Limiter {
    st: Mutex<State>,
    cv: Condvar,
}

pub struct Permit {
    l: Arc<Limiter>,
}

impl Drop for Permit {
    fn drop(&mut self) {
        let mut s = self.l.lock();
        s.active = s.active.saturating_sub(1);
        drop(s);
        self.l.cv.notify_all();
    }
}

impl Limiter {
    pub fn new(limits: Limits) -> Arc<Limiter> {
        Arc::new(Limiter {
            st: Mutex::new(State {
                limits,
                next: Instant::now(),
                hosts: HashMap::new(),
                active: 0,
                issued: 0,
                recent: VecDeque::new(),
            }),
            cv: Condvar::new(),
        })
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.st.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn limits(&self) -> Limits {
        self.lock().limits
    }

    pub fn set_limits(&self, l: Limits) -> Result<()> {
        l.validate()?;
        self.lock().limits = l;
        self.cv.notify_all();
        Ok(())
    }

    pub fn issued(&self) -> u64 {
        self.lock().issued
    }

    pub fn recent(&self) -> Vec<Activity> {
        self.lock().recent.iter().cloned().collect()
    }

    pub fn acquire(self: &Arc<Self>, ip: IpAddr, kind: &'static str) -> Permit {
        let mut s = self.lock();
        loop {
            let now = Instant::now();
            if s.active < s.limits.concurrency {
                let host_ready = s.hosts.get(&ip).copied().unwrap_or(now);
                let ready = s.next.max(host_ready);
                if ready <= now {
                    let l = s.limits;
                    s.next = now + Duration::from_secs_f64(1.0 / f64::from(l.rate));
                    s.hosts
                        .insert(ip, now + Duration::from_millis(l.host_interval_ms));
                    if s.hosts.len() > 4096 {
                        s.hosts.retain(|_, t| *t > now);
                    }
                    s.active += 1;
                    s.issued += 1;
                    if s.recent.len() >= ACTIVITY {
                        s.recent.pop_front();
                    }
                    s.recent.push_back(Activity {
                        at: now_ms(),
                        ip: ip.to_string(),
                        kind,
                    });
                    return Permit { l: self.clone() };
                }
                let (g, _) = self
                    .cv
                    .wait_timeout(s, ready - now)
                    .unwrap_or_else(|e| e.into_inner());
                s = g;
            } else {
                let (g, _) = self
                    .cv
                    .wait_timeout(s, Duration::from_millis(100))
                    .unwrap_or_else(|e| e.into_inner());
                s = g;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limits_cannot_exceed_caps() {
        assert!(Limits::default().validate().is_ok());
        let bad = [
            Limits {
                rate: MAX_RATE + 1,
                ..Default::default()
            },
            Limits {
                rate: 0,
                ..Default::default()
            },
            Limits {
                concurrency: MAX_CONCURRENCY + 1,
                ..Default::default()
            },
            Limits {
                host_interval_ms: MIN_HOST_INTERVAL_MS - 1,
                ..Default::default()
            },
            Limits {
                timeout_ms: MAX_TIMEOUT_MS + 1,
                ..Default::default()
            },
        ];
        for l in bad {
            assert_eq!(l.validate().unwrap_err().code, "limit_range", "{l:?}");
            let lim = Limiter::new(Limits::default());
            assert!(lim.set_limits(l).is_err());
            assert_eq!(lim.limits(), Limits::default());
        }
    }

    #[test]
    fn global_rate_is_enforced() {
        let l = Limiter::new(Limits {
            rate: 10,
            concurrency: 4,
            host_interval_ms: 250,
            timeout_ms: 500,
        });
        let t = Instant::now();
        for i in 0..6u8 {
            let _p = l.acquire(IpAddr::from([127, 0, 0, i + 1]), "test");
        }
        assert!(
            t.elapsed() >= Duration::from_millis(480),
            "{:?}",
            t.elapsed()
        );
        assert_eq!(l.issued(), 6);
    }

    #[test]
    fn per_host_spacing_is_enforced() {
        let l = Limiter::new(Limits {
            rate: 10,
            concurrency: 4,
            host_interval_ms: 300,
            timeout_ms: 500,
        });
        let ip = IpAddr::from([127, 0, 0, 1]);
        let t = Instant::now();
        for _ in 0..4 {
            let _p = l.acquire(ip, "test");
        }
        assert!(
            t.elapsed() >= Duration::from_millis(880),
            "{:?}",
            t.elapsed()
        );
    }

    #[test]
    fn concurrency_is_bounded() {
        use std::sync::atomic::{AtomicU32, Ordering};
        let l = Limiter::new(Limits {
            rate: 10,
            concurrency: 2,
            host_interval_ms: 250,
            timeout_ms: 500,
        });
        let live = Arc::new(AtomicU32::new(0));
        let peak = Arc::new(AtomicU32::new(0));
        let hs: Vec<_> = (0..6u8)
            .map(|i| {
                let (l, live, peak) = (l.clone(), live.clone(), peak.clone());
                std::thread::spawn(move || {
                    let _p = l.acquire(IpAddr::from([127, 0, 0, i + 1]), "test");
                    let n = live.fetch_add(1, Ordering::SeqCst) + 1;
                    peak.fetch_max(n, Ordering::SeqCst);
                    std::thread::sleep(Duration::from_millis(300));
                    live.fetch_sub(1, Ordering::SeqCst);
                })
            })
            .collect();
        for h in hs {
            h.join().unwrap();
        }
        assert!(peak.load(Ordering::SeqCst) <= 2);
        assert_eq!(l.recent().len(), 6);
    }
}
