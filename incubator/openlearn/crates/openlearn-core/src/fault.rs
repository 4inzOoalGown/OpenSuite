#[cfg(feature = "fault-injection")]
pub fn point(name: &str) {
    if std::env::var("OPENLEARN_FAULT").ok().as_deref() == Some(name) {
        eprintln!("OPENLEARN_FAULT reached {name}");
        loop {
            std::thread::sleep(std::time::Duration::from_secs(1));
        }
    }
}

#[cfg(not(feature = "fault-injection"))]
#[inline(always)]
pub fn point(_name: &str) {}
