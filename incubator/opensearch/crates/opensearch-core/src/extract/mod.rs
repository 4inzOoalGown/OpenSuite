mod office;
mod ops;
mod pdf;
mod xml;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{sync_channel, RecvTimeoutError};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const EXTENSIONS: &[&str] = &["pdf", "docx", "xlsx", "pptx", "odt", "ods", "odp"];
pub const MAX_FILE: i64 = 50 << 20;
pub const MAX_UNPACKED: u64 = 128 << 20;
pub const MAX_TEXT: usize = 4 << 20;

const SOFT_LIMIT: Duration = Duration::from_secs(30);
const HARD_LIMIT: Duration = Duration::from_secs(60);
const STACK: usize = 16 << 20;

const TOO_LARGE: &str = "too large when unpacked";
const TOO_SLOW: &str = "takes too long to read";

#[derive(Clone)]
struct Guard {
    until: Instant,
    stop: Arc<AtomicBool>,
}

impl Guard {
    fn expired(&self) -> bool {
        self.stop.load(Ordering::Relaxed) || Instant::now() >= self.until
    }
}

#[derive(Default)]
struct Out {
    text: String,
    full: bool,
}

impl Out {
    fn push(&mut self, s: &str) {
        for c in s.chars() {
            if self.text.len() >= MAX_TEXT {
                self.full = true;
                return;
            }
            match c {
                '\u{ad}' => {}
                '\u{fb00}' => self.text.push_str("ff"),
                '\u{fb01}' => self.text.push_str("fi"),
                '\u{fb02}' => self.text.push_str("fl"),
                '\u{fb03}' => self.text.push_str("ffi"),
                '\u{fb04}' => self.text.push_str("ffl"),
                c if c.is_whitespace() || c.is_control() => self.gap(' '),
                c => self.text.push(c),
            }
        }
    }
    fn gap(&mut self, c: char) {
        if c == '\n' && self.text.ends_with(' ') {
            self.text.pop();
        }
        if !self.text.is_empty() && !self.text.ends_with([' ', '\n']) {
            self.text.push(c);
        }
    }
    fn full(&self) -> bool {
        self.full
    }
    fn empty(&self) -> bool {
        !self.text.contains(char::is_alphanumeric)
    }
}

pub fn utf16(b: &[u8]) -> Option<String> {
    let unit = match b.get(..2)? {
        [0xFF, 0xFE] => u16::from_le_bytes,
        [0xFE, 0xFF] => u16::from_be_bytes,
        _ => return None,
    };
    let units: Vec<u16> = b[2..].as_chunks::<2>().0.iter().map(|c| unit(*c)).collect();
    Some(String::from_utf16_lossy(&units))
}

fn text(ext: &str, bytes: Vec<u8>, guard: &Guard) -> Result<String, String> {
    let mut out = Out::default();
    match ext {
        "pdf" => pdf::pdf(bytes, guard, &mut out),
        "docx" => office::docx(&bytes, &mut out),
        "xlsx" => office::xlsx(&bytes, &mut out),
        "pptx" => office::pptx(&bytes, &mut out),
        _ => office::odf(ext, &bytes, &mut out),
    }?;
    Ok(if out.empty() { String::new() } else { out.text })
}

fn guarded<T: Send + 'static>(
    hard: Duration,
    stop: &AtomicBool,
    cancel: &AtomicBool,
    f: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Option<Result<T, String>> {
    let (tx, rx) = sync_channel(1);
    let started = Instant::now();
    let spawned = std::thread::Builder::new()
        .name("opensearch-extract".into())
        .stack_size(STACK)
        .spawn(move || {
            let _ = tx.send(f());
        });
    if let Err(e) = spawned {
        return Some(Err(e.to_string()));
    }
    loop {
        match rx.recv_timeout(Duration::from_millis(50)) {
            Ok(r) => return Some(r),
            Err(RecvTimeoutError::Disconnected) => {
                return Some(Err("the reader failed on this file".into()))
            }
            Err(RecvTimeoutError::Timeout) => {
                let cancelled = cancel.load(Ordering::Relaxed);
                if cancelled || started.elapsed() >= hard {
                    stop.store(true, Ordering::Relaxed);
                    return (!cancelled).then(|| Err(TOO_SLOW.into()));
                }
            }
        }
    }
}

pub(crate) fn extract(
    ext: &str,
    bytes: Vec<u8>,
    cancel: &AtomicBool,
) -> Option<Result<String, String>> {
    let guard = Guard {
        until: Instant::now() + SOFT_LIMIT,
        stop: Arc::new(AtomicBool::new(false)),
    };
    let (ext, stop) = (ext.to_string(), guard.stop.clone());
    guarded(HARD_LIMIT, &stop, cancel, move || text(&ext, bytes, &guard))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panicking_and_hanging_readers_are_given_up() {
        let (stop, cancel) = (AtomicBool::new(false), AtomicBool::new(false));
        let long = Duration::from_secs(60);
        let r = guarded(long, &stop, &cancel, || -> Result<(), String> {
            panic!("broken file")
        });
        assert_eq!(r, Some(Err("the reader failed on this file".into())));
        let hang = || -> Result<(), String> {
            std::thread::sleep(Duration::from_secs(5));
            Ok(())
        };
        let t = Instant::now();
        let r = guarded(Duration::from_millis(60), &stop, &cancel, hang);
        assert_eq!(r, Some(Err(TOO_SLOW.into())));
        assert!(stop.load(Ordering::Relaxed));
        cancel.store(true, Ordering::Relaxed);
        assert_eq!(guarded(long, &stop, &cancel, hang), None);
        assert!(t.elapsed() < Duration::from_secs(4));
    }

    #[test]
    fn text_is_cleaned_and_capped() {
        let mut o = Out::default();
        o.push("  \u{2}Of\u{fb01}ce\u{a0} Rech\u{ad}nung ");
        o.gap('\n');
        o.gap('\n');
        o.push("x\0y");
        assert_eq!(o.text, "Office Rechnung\nx y");
        let line = "ä".repeat(1 << 20);
        for _ in 0..5 {
            o.push(&line);
        }
        assert!(o.full() && o.text.len() <= MAX_TEXT + 4);
    }

    #[test]
    fn utf16_needs_a_byte_order_mark() {
        assert_eq!(utf16(&[0xFF, 0xFE, b'h', 0, b'i', 0]).unwrap(), "hi");
        assert_eq!(utf16(&[0xFE, 0xFF, 0, b'h', 0, 0xE4, 0]).unwrap(), "hä");
        assert_eq!(utf16(b"hi"), None);
        assert_eq!(utf16(&[0xFF]), None);
    }
}
