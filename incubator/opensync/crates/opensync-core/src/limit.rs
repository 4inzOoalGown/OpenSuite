use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

pub struct Bucket {
    rate: AtomicU64,
    state: tokio::sync::Mutex<(f64, Instant)>,
}

impl Default for Bucket {
    fn default() -> Self {
        Bucket::new(0)
    }
}

impl Bucket {
    pub fn new(bytes_per_sec: u64) -> Bucket {
        Bucket {
            rate: AtomicU64::new(bytes_per_sec),
            state: tokio::sync::Mutex::new((0.0, Instant::now())),
        }
    }
    pub fn rate(&self) -> u64 {
        self.rate.load(Ordering::Relaxed)
    }
    pub fn set_rate(&self, bytes_per_sec: u64) {
        self.rate.store(bytes_per_sec, Ordering::Relaxed);
    }
    pub async fn take(&self, n: u64) {
        let rate = self.rate();
        if rate == 0 || n == 0 {
            return;
        }
        let mut s = self.state.lock().await;
        let now = Instant::now();
        let cap = (rate as f64 / 10.0).max(crate::index::BLOCK as f64);
        s.0 = (s.0 + now.duration_since(s.1).as_secs_f64() * rate as f64).min(cap);
        s.1 = now;
        s.0 -= n as f64;
        if s.0 < 0.0 {
            let wait = Duration::from_secs_f64(-s.0 / rate as f64);
            tokio::time::sleep(wait).await;
            s.0 = 0.0;
            s.1 = Instant::now();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(flavor = "current_thread")]
    async fn token_bucket_rate() {
        let b = Bucket::new(1 << 20);
        let t = Instant::now();
        for _ in 0..24 {
            b.take(128 * 1024).await;
        }
        let secs = t.elapsed().as_secs_f64();
        let rate = (24.0 * 128.0 * 1024.0) / secs / (1 << 20) as f64;
        assert!(
            (0.8..=1.05).contains(&rate),
            "rate {rate} MiB/s over {secs} s"
        );
        let free = Bucket::new(0);
        let t = Instant::now();
        free.take(1 << 30).await;
        assert!(t.elapsed() < Duration::from_millis(50));
    }
}
