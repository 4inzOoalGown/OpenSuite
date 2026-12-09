use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Condvar, Mutex};
use std::time::Instant;

pub const BACKGROUND_MS: u64 = 5000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Hidden {
    Page,
    Minimized,
    Tray,
}

impl Hidden {
    fn bit(self) -> u8 {
        match self {
            Hidden::Page => 1,
            Hidden::Minimized => 2,
            Hidden::Tray => 4,
        }
    }
}

pub fn sample_interval(base_ms: u64, background: bool, recording: bool) -> u64 {
    if background && !recording {
        base_ms.max(BACKGROUND_MS)
    } else {
        base_ms
    }
}

pub fn processes_active(enabled: bool, background: bool) -> bool {
    enabled && !background
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ThrottleStatus {
    pub background: bool,
    pub hidden: Vec<Hidden>,
    pub base_ms: u64,
    pub sample_ms: u64,
    pub recording: bool,
    pub processes_enabled: bool,
    pub processes_active: bool,
}

#[derive(Default)]
pub struct Visibility(AtomicU8);

impl Visibility {
    pub fn set(&self, who: Hidden, hidden: bool) -> bool {
        let before = if hidden {
            self.0.fetch_or(who.bit(), Ordering::SeqCst)
        } else {
            self.0.fetch_and(!who.bit(), Ordering::SeqCst)
        };
        (before != 0) != self.background()
    }

    pub fn background(&self) -> bool {
        self.0.load(Ordering::SeqCst) != 0
    }

    pub fn hidden(&self) -> Vec<Hidden> {
        let v = self.0.load(Ordering::SeqCst);
        [Hidden::Page, Hidden::Minimized, Hidden::Tray]
            .into_iter()
            .filter(|h| v & h.bit() != 0)
            .collect()
    }
}

#[derive(Default)]
pub struct Wake {
    gen: Mutex<u64>,
    cv: Condvar,
}

impl Wake {
    pub fn notify(&self) {
        *self.gen.lock().unwrap() += 1;
        self.cv.notify_all();
    }

    pub fn wait_until(&self, stop: &AtomicBool, deadline: impl Fn() -> Instant) -> bool {
        let mut g = self.gen.lock().unwrap();
        loop {
            if stop.load(Ordering::SeqCst) {
                return false;
            }
            let now = Instant::now();
            let d = deadline();
            if now >= d {
                return true;
            }
            g = self.cv.wait_timeout(g, d - now).unwrap().0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::time::Duration;

    #[test]
    fn background_slows_sampling_unless_recording() {
        assert_eq!(sample_interval(1000, false, false), 1000);
        assert_eq!(sample_interval(1000, true, false), BACKGROUND_MS);
        assert_eq!(sample_interval(250, true, false), BACKGROUND_MS);
        assert_eq!(sample_interval(10_000, true, false), 10_000);
        assert_eq!(sample_interval(1000, true, true), 1000);
        assert_eq!(sample_interval(250, false, true), 250);
    }

    #[test]
    fn background_stops_the_process_list() {
        assert!(processes_active(true, false));
        assert!(!processes_active(true, true));
        assert!(!processes_active(false, false));
        assert!(!processes_active(false, true));
    }

    #[test]
    fn any_hidden_source_means_background() {
        let v = Visibility::default();
        assert!(!v.background());
        assert!(v.set(Hidden::Page, true));
        assert!(!v.set(Hidden::Minimized, true));
        assert_eq!(v.hidden(), [Hidden::Page, Hidden::Minimized]);
        assert!(!v.set(Hidden::Page, false));
        assert!(v.background());
        assert!(v.set(Hidden::Minimized, false));
        assert!(!v.background());
        assert!(!v.set(Hidden::Tray, false));
        assert!(v.hidden().is_empty());
    }

    #[test]
    fn wake_cuts_a_long_wait_short() {
        let wake = Arc::new(Wake::default());
        let stop = Arc::new(AtomicBool::new(false));
        let short = Arc::new(AtomicBool::new(false));
        let start = Instant::now();
        let t = {
            let (wake, stop, short) = (wake.clone(), stop.clone(), short.clone());
            std::thread::spawn(move || {
                wake.wait_until(&stop, || {
                    start
                        + if short.load(Ordering::SeqCst) {
                            Duration::from_millis(50)
                        } else {
                            Duration::from_secs(60)
                        }
                })
            })
        };
        std::thread::sleep(Duration::from_millis(100));
        short.store(true, Ordering::SeqCst);
        wake.notify();
        assert!(t.join().unwrap());
        assert!(start.elapsed() < Duration::from_secs(10));

        let t = {
            let (wake, stop) = (wake.clone(), stop.clone());
            std::thread::spawn(move || {
                wake.wait_until(&stop, || Instant::now() + Duration::from_secs(60))
            })
        };
        std::thread::sleep(Duration::from_millis(50));
        stop.store(true, Ordering::SeqCst);
        wake.notify();
        assert!(!t.join().unwrap());
    }
}
