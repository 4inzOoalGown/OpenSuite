#[cfg(feature = "fault-injection")]
mod imp {
    use std::sync::atomic::{AtomicI64, Ordering};

    static BLOCKS: AtomicI64 = AtomicI64::new(-1);
    static FILES: AtomicI64 = AtomicI64::new(-1);
    static WATCH: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    static ABORT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

    pub fn arm_blocks(n: i64, abort: bool) {
        ABORT.store(abort, Ordering::SeqCst);
        BLOCKS.store(n, Ordering::SeqCst);
    }
    pub fn arm_files(n: i64, abort: bool) {
        ABORT.store(abort, Ordering::SeqCst);
        FILES.store(n, Ordering::SeqCst);
    }
    pub fn arm_watch(fail: bool) {
        WATCH.store(fail, Ordering::SeqCst);
    }
    pub fn disarm() {
        BLOCKS.store(-1, Ordering::SeqCst);
        FILES.store(-1, Ordering::SeqCst);
    }
    pub fn from_env() {
        if let Ok(v) = std::env::var("OPENSYNC_FAULT") {
            let abort = v.contains("abort");
            let n = v.split('=').nth(1).map(|n| {
                n.chars()
                    .take_while(char::is_ascii_digit)
                    .collect::<String>()
            });
            if let Some(n) = n.and_then(|n| n.parse().ok()) {
                if v.starts_with("blocks") {
                    arm_blocks(n, abort);
                } else if v.starts_with("files") {
                    arm_files(n, abort);
                }
            }
        }
    }
    fn hit(c: &AtomicI64) -> bool {
        let left = c.load(Ordering::SeqCst);
        if left < 0 {
            return false;
        }
        if left == 0 {
            if ABORT.load(Ordering::SeqCst) {
                std::process::abort();
            }
            c.store(-1, Ordering::SeqCst);
            return true;
        }
        c.store(left - 1, Ordering::SeqCst);
        false
    }
    pub fn block() -> bool {
        hit(&BLOCKS)
    }
    pub fn file() -> bool {
        hit(&FILES)
    }
    pub fn watch() -> bool {
        WATCH.load(Ordering::SeqCst)
    }
}

#[cfg(feature = "fault-injection")]
pub use imp::*;

#[cfg(not(feature = "fault-injection"))]
pub fn block() -> bool {
    false
}

#[cfg(not(feature = "fault-injection"))]
pub fn file() -> bool {
    false
}

#[cfg(not(feature = "fault-injection"))]
pub fn watch() -> bool {
    false
}
