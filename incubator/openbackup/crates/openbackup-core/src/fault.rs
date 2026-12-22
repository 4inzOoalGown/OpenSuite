use std::io;

#[cfg(feature = "fault-injection")]
mod imp {
    use std::io;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::Mutex;

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Action {
        Fail,
        Abort,
    }

    static PLAN: Mutex<Option<(Action, u64, String)>> = Mutex::new(None);
    static COUNT: AtomicU64 = AtomicU64::new(0);
    static LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());

    pub fn set(action: Action, at: u64, only: &str) {
        COUNT.store(0, Ordering::SeqCst);
        LOG.lock().unwrap().clear();
        *PLAN.lock().unwrap() = Some((action, at, only.to_string()));
    }

    pub fn clear() {
        *PLAN.lock().unwrap() = None;
        COUNT.store(0, Ordering::SeqCst);
    }

    pub fn count() -> u64 {
        COUNT.load(Ordering::SeqCst)
    }

    pub fn log() -> Vec<String> {
        LOG.lock().unwrap().clone()
    }

    pub fn from_env() {
        let Ok(v) = std::env::var("OPENBACKUP_FAULT") else {
            return;
        };
        let (what, only) = v.split_once(':').unwrap_or((v.as_str(), ""));
        let (a, n) = what.split_once('@').unwrap_or(("fail", what));
        let action = if a == "abort" {
            Action::Abort
        } else {
            Action::Fail
        };
        if let Ok(n) = n.parse() {
            set(action, n, only);
        }
    }

    pub fn step(point: &str) -> io::Result<()> {
        let plan = PLAN.lock().unwrap().clone();
        let Some((action, at, only)) = plan else {
            return Ok(());
        };
        if !only.is_empty() && !point.starts_with(&only) {
            return Ok(());
        }
        let n = COUNT.fetch_add(1, Ordering::SeqCst) + 1;
        LOG.lock().unwrap().push(point.to_string());
        if n != at {
            return Ok(());
        }
        match action {
            Action::Abort => {
                eprintln!("fault: abort at step {n} ({point})");
                std::process::abort()
            }
            Action::Fail => Err(io::Error::other(format!(
                "injected fault at step {n} ({point})"
            ))),
        }
    }
}

#[cfg(feature = "fault-injection")]
pub use imp::{clear, count, from_env, log, set, Action};

#[cfg(feature = "fault-injection")]
pub fn step(point: &str) -> io::Result<()> {
    imp::step(point)
}

#[cfg(not(feature = "fault-injection"))]
#[inline(always)]
pub fn step(_: &str) -> io::Result<()> {
    Ok(())
}

#[cfg(not(feature = "fault-injection"))]
pub fn from_env() {}
