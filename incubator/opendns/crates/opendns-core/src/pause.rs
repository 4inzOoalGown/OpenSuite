use crate::{write_atomic, Error, Result};
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::RwLock;
use std::time::Instant;

pub const FORMAT: &str = "opendns-pause";
pub const FORMAT_VERSION: u32 = 1;
pub const ALL: &str = "*";
pub const LENGTHS: [&str; 4] = ["5m", "30m", "1h", "tomorrow"];
const MINUTE: i64 = 60_000;
const DAY: i64 = 24 * 60 * MINUTE;
const MAX_LENGTH: i64 = 26 * 60 * MINUTE;
const CLOCK_SLACK: i64 = 5_000;
const MAX_BYTES: u64 = 64 * 1024;
const MAX_PAUSES: usize = 66;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Pause {
    pub group: String,
    pub from: i64,
    pub until: i64,
}

impl Pause {
    pub fn left(&self, now: i64) -> Option<i64> {
        let length = self.until.checked_sub(self.from)?;
        let started = now >= self.from.saturating_sub(CLOCK_SLACK);
        let left = self.until.saturating_sub(now);
        ((1..=MAX_LENGTH).contains(&length) && started && left > 0).then_some(left.min(length))
    }
}

#[derive(Serialize, Deserialize)]
struct File {
    format: String,
    version: u32,
    pauses: Vec<Pause>,
}

pub fn pause_path(data: &Path) -> PathBuf {
    data.join("pause.json")
}

pub fn load(data: &Path) -> Vec<Pause> {
    let read = || -> Option<Vec<Pause>> {
        let mut bytes = Vec::new();
        std::fs::File::open(pause_path(data))
            .ok()?
            .take(MAX_BYTES)
            .read_to_end(&mut bytes)
            .ok()?;
        let f: File = serde_json::from_slice(&bytes).ok()?;
        (f.format == FORMAT && f.version == FORMAT_VERSION && f.pauses.len() <= MAX_PAUSES)
            .then_some(f.pauses)
    };
    read().unwrap_or_default()
}

fn save(data: &Path, pauses: &[Pause]) -> Result<()> {
    let p = pause_path(data);
    if pauses.is_empty() {
        return match std::fs::remove_file(&p) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(Error::io(&p, &e)),
            _ => Ok(()),
        };
    }
    let f = File {
        format: FORMAT.into(),
        version: FORMAT_VERSION,
        pauses: pauses.to_vec(),
    };
    let bytes = serde_json::to_vec_pretty(&f).map_err(|e| Error::new("io", e.to_string()))?;
    write_atomic(&p, &bytes)
}

fn update(data: &Path, f: impl FnOnce(&mut Vec<Pause>)) -> Result<Vec<Pause>> {
    std::fs::create_dir_all(data).map_err(|e| Error::io(data, &e))?;
    let lock_path = data.join("pause.lock");
    let lock = std::fs::File::create(&lock_path).map_err(|e| Error::io(&lock_path, &e))?;
    lock.lock().map_err(|e| Error::io(&lock_path, &e))?;
    let mut list = load(data);
    f(&mut list);
    save(data, &list)?;
    Ok(list)
}

pub fn next_midnight(now: i64) -> i64 {
    rusqlite::Connection::open_in_memory()
        .and_then(|c| {
            c.query_row(
                "SELECT unixepoch(?1, 'unixepoch', 'localtime', 'start of day', '+1 day', 'utc')",
                [now.div_euclid(1000)],
                |r| r.get::<_, i64>(0),
            )
        })
        .ok()
        .and_then(|s| s.checked_mul(1000))
        .filter(|t| *t > now && *t - now < MAX_LENGTH)
        .unwrap_or(now + DAY)
}

pub fn end_of(length: &str, now: i64) -> Result<i64> {
    match length {
        "5m" => Ok(now + 5 * MINUTE),
        "30m" => Ok(now + 30 * MINUTE),
        "1h" => Ok(now + 60 * MINUTE),
        "tomorrow" => Ok(next_midnight(now)),
        _ => Err(Error::invalid(
            "length",
            format!("length: one of {}", LENGTHS.join(", ")),
        )),
    }
}

pub fn start(data: &Path, group: &str, length: &str, now: i64) -> Result<Vec<Pause>> {
    let until = end_of(length, now)?;
    update(data, |l| {
        l.retain(|p| p.group != group && p.left(now).is_some());
        l.push(Pause {
            group: group.into(),
            from: now,
            until,
        });
    })
}

pub fn resume(data: &Path, group: Option<&str>) -> Result<Vec<Pause>> {
    update(data, |l| l.retain(|p| group.is_some_and(|g| p.group != g)))
}

struct Live {
    pause: Pause,
    seen: Instant,
    left: i64,
}

impl Live {
    fn new(pause: Pause, now: i64, at: Instant) -> Live {
        Live {
            left: pause.left(now).unwrap_or(0),
            seen: at,
            pause,
        }
    }

    fn budget(&self, at: Instant) -> i64 {
        self.left - at.saturating_duration_since(self.seen).as_millis() as i64
    }

    fn left(&self, now: i64, at: Instant) -> Option<i64> {
        let left = self.budget(at).min(self.pause.until.saturating_sub(now));
        (left > 0).then_some(left)
    }
}

#[derive(Default)]
pub struct Pauses {
    live: RwLock<Vec<Live>>,
}

impl Pauses {
    pub fn set(&self, list: Vec<Pause>, now: i64, at: Instant) {
        let mut live = self.live.write().unwrap_or_else(|e| e.into_inner());
        let mut old = std::mem::take(&mut *live);
        *live = list
            .into_iter()
            .map(|p| match old.iter().position(|l| l.pause == p) {
                Some(i) => old.swap_remove(i),
                None => Live::new(p, now, at),
            })
            .collect();
    }

    pub fn left_at(&self, group: &str, now: i64, at: Instant) -> Option<i64> {
        self.live
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .filter(|l| l.pause.group == ALL || l.pause.group == group)
            .filter_map(|l| l.left(now, at))
            .max()
    }

    pub fn left(&self, group: &str) -> Option<i64> {
        if self
            .live
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .is_empty()
        {
            return None;
        }
        self.left_at(group, crate::now_ms(), Instant::now())
    }

    pub fn sync(&self, data: &Path, now: i64, at: Instant, known: impl Fn(&str) -> bool) {
        self.set(load(data), now, at);
        let changes: Vec<(Pause, Option<Pause>)> = self
            .live
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .filter_map(|l| {
                let p = &l.pause;
                let left = l.left(now, at).filter(|_| known(&p.group));
                match left {
                    None => Some((p.clone(), None)),
                    Some(left) if p.until - now > left + CLOCK_SLACK / 2 => Some((
                        p.clone(),
                        Some(Pause {
                            group: p.group.clone(),
                            from: now,
                            until: now + left,
                        }),
                    )),
                    Some(_) => None,
                }
            })
            .collect();
        if changes.is_empty() {
            return;
        }
        let saved = update(data, |l| {
            *l = l
                .drain(..)
                .filter_map(|p| match changes.iter().find(|(o, _)| *o == p) {
                    Some((_, n)) => n.clone(),
                    None => Some(p),
                })
                .collect();
        });
        if let Ok(list) = saved {
            self.set(list, now, at);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    const T: i64 = 1_800_000_000_000;

    fn p(group: &str, from: i64, until: i64) -> Pause {
        Pause {
            group: group.into(),
            from,
            until,
        }
    }

    #[test]
    fn time_borders() {
        let x = p(ALL, T, T + 5 * MINUTE);
        assert_eq!(x.left(T), Some(5 * MINUTE));
        assert_eq!(x.left(x.until - 1), Some(1));
        assert_eq!(x.left(x.until), None);
        assert_eq!(x.left(x.until + 1), None);
        assert_eq!(x.left(T - CLOCK_SLACK), Some(5 * MINUTE));
        assert_eq!(x.left(T - CLOCK_SLACK - 1), None);
        assert_eq!(p(ALL, T, i64::MAX).left(T), None);
        assert_eq!(p(ALL, i64::MIN, i64::MAX).left(T), None);
        assert_eq!(p(ALL, T, T + MAX_LENGTH + 1).left(T), None);
        assert_eq!(p(ALL, T, T).left(T), None);
    }

    #[test]
    fn only_fixed_lengths() {
        assert_eq!(end_of("5m", T).unwrap(), T + 300_000);
        assert_eq!(end_of("30m", T).unwrap(), T + 1_800_000);
        assert_eq!(end_of("1h", T).unwrap(), T + 3_600_000);
        let m = end_of("tomorrow", T).unwrap();
        assert!(m > T && m - T < MAX_LENGTH);
        for bad in ["", "0", "forever", "2h", "-5m"] {
            assert_eq!(end_of(bad, T).unwrap_err().params["field"], "length");
        }
    }

    #[cfg(unix)]
    #[test]
    fn tomorrow_is_local_midnight_across_dst() {
        let o = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "pause::tests::zurich_child", "--ignored"])
            .env("TZ", "CET-1CEST,M3.5.0,M10.5.0/3")
            .output()
            .unwrap();
        let out = String::from_utf8_lossy(&o.stdout);
        assert!(o.status.success() && out.contains("1 passed"), "{out}");
    }

    #[cfg(unix)]
    #[test]
    #[ignore = "run by tomorrow_is_local_midnight_across_dst"]
    fn zurich_child() {
        let hour = 3_600_000;
        let winter = 1_796_770_800_000;
        assert_eq!(crate::iso(winter), "2026-12-08T23:00:00Z");
        assert_eq!(next_midnight(winter), winter + 24 * hour);
        assert_eq!(next_midnight(winter - 1), winter);
        assert_eq!(next_midnight(winter - 1000), winter);
        let long_day = 1_792_879_200_000;
        assert_eq!(crate::iso(long_day), "2026-10-24T22:00:00Z");
        assert_eq!(next_midnight(long_day), long_day + 25 * hour);
        let short_day = 1_774_738_800_000;
        assert_eq!(crate::iso(short_day), "2026-03-28T23:00:00Z");
        assert_eq!(next_midnight(short_day), short_day + 23 * hour);
    }

    #[test]
    fn groups_and_restart_keep_the_stored_end() {
        let d = tempfile::tempdir().unwrap();
        start(d.path(), "kids", "5m", T).unwrap();
        start(d.path(), ALL, "30m", T).unwrap();
        start(d.path(), "kids", "1h", T).unwrap();
        let at = Instant::now();
        for later in [0, 10 * MINUTE] {
            let s = Pauses::default();
            s.set(load(d.path()), T + later, at);
            assert_eq!(
                s.left_at("kids", T + later, at),
                Some(60 * MINUTE - later),
                "a restart neither loses nor extends the pause"
            );
            assert_eq!(
                s.left_at("default", T + later, at),
                Some(30 * MINUTE - later)
            );
        }
        let s = Pauses::default();
        s.set(load(d.path()), T + 30 * MINUTE, at);
        assert_eq!(s.left_at("default", T + 30 * MINUTE, at), None);
        assert!(s.left_at("kids", T + 30 * MINUTE, at).is_some());
        resume(d.path(), Some("kids")).unwrap();
        assert_eq!(load(d.path()).len(), 1);
        resume(d.path(), None).unwrap();
        assert!(load(d.path()).is_empty() && !pause_path(d.path()).exists());
    }

    #[test]
    fn clock_set_back_does_not_extend() {
        let d = tempfile::tempdir().unwrap();
        start(d.path(), ALL, "30m", T).unwrap();
        let s = Pauses::default();
        let at = Instant::now();
        s.sync(d.path(), T, at, |_| true);
        let ten = at + Duration::from_secs(600);
        let back = T - DAY;
        assert_eq!(s.left_at("default", back, ten), Some(20 * MINUTE));
        s.sync(d.path(), back, ten, |_| true);
        let restarted = Pauses::default();
        restarted.set(load(d.path()), back, ten);
        assert_eq!(restarted.left_at("default", back, ten), Some(20 * MINUTE));
        let end = at + Duration::from_secs(1800);
        assert_eq!(s.left_at("default", back, end), None);
        s.sync(d.path(), back + 20 * MINUTE, end, |_| true);
        assert!(!pause_path(d.path()).exists());
    }

    #[test]
    fn clock_set_forward_or_back_before_a_start_ends_it() {
        let d = tempfile::tempdir().unwrap();
        start(d.path(), ALL, "1h", T).unwrap();
        let s = Pauses::default();
        let at = Instant::now();
        s.sync(d.path(), T, at, |_| true);
        assert_eq!(s.left_at("default", T + 60 * MINUTE, at), None);
        let cold = Pauses::default();
        cold.set(load(d.path()), T - 60 * MINUTE, at);
        assert_eq!(cold.left_at("default", T - 60 * MINUTE, at), None);
    }

    #[test]
    fn damaged_or_unlimited_files_never_pause() {
        let d = tempfile::tempdir().unwrap();
        let f = pause_path(d.path());
        for text in [
            "".to_string(),
            "{".into(),
            "[".repeat(100_000),
            r#"{"format":"opendns-pause","version":2,"pauses":[]}"#.into(),
            format!(
                r#"{{"format":"opendns-pause","version":1,"pauses":[{{"group":"*","from":{T},"until":9223372036854775807}}]}}"#
            ),
        ] {
            std::fs::write(&f, text).unwrap();
            let s = Pauses::default();
            s.set(load(d.path()), T, Instant::now());
            assert_eq!(s.left_at("default", T, Instant::now()), None);
        }
        start(d.path(), ALL, "5m", T).unwrap();
        assert_eq!(load(d.path()).len(), 1);
    }

    #[test]
    fn removed_groups_are_cleaned_up() {
        let d = tempfile::tempdir().unwrap();
        start(d.path(), "gone", "1h", T).unwrap();
        let s = Pauses::default();
        s.sync(d.path(), T, Instant::now(), |g| g == ALL);
        assert!(load(d.path()).is_empty());
    }
}
