use crate::rng::Rng;
use crate::{Error, Result, Stop};
use serde::{Deserialize, Serialize};
use std::hint::black_box;
use std::sync::Barrier;
use std::time::Instant;

pub const MIB: u64 = 1 << 20;
pub const LINE: usize = 64;
const WORDS_PER_LINE: usize = LINE / 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MemKind {
    Read,
    Write,
    Copy,
    Latency,
}

pub struct Plan {
    pub bytes: usize,
    pub passes: usize,
    pub steps: usize,
}

pub fn plan(kind: MemKind, mib: u64, divisor: u32) -> Plan {
    let bytes = (mib * MIB) as usize;
    let d = divisor.max(1) as usize;
    let target = (4usize << 30) / d;
    let moved = if kind == MemKind::Copy {
        bytes / 2
    } else {
        bytes
    };
    Plan {
        bytes,
        passes: (target / moved.max(1)).max(1),
        steps: (4_000_000 / d).max(1000),
    }
}

pub fn describe(kind: MemKind, p: &Plan) -> String {
    let mib = p.bytes as u64 / MIB;
    match kind {
        MemKind::Read => format!("{} × sequential read of a {mib} MiB buffer (u64 sum, one thread)", p.passes),
        MemKind::Write => format!("{} × sequential write of a {mib} MiB buffer (fill, one thread)", p.passes),
        MemKind::Copy => format!(
            "{} × copy of {} MiB between the halves of a {mib} MiB buffer (bytes copied counted once, one thread)",
            p.passes,
            mib / 2
        ),
        MemKind::Latency => format!(
            "{} dependent loads, random single-cycle pointer chain over {} cache lines ({mib} MiB, 64 B stride)",
            p.steps,
            p.bytes / LINE
        ),
    }
}

pub struct Buffer {
    kind: MemKind,
    plan: Plan,
    words: Vec<u64>,
}

pub fn prepare(kind: MemKind, mib: u64, divisor: u32) -> Buffer {
    let plan = plan(kind, mib, divisor);
    let n = plan.bytes / 8;
    let mut words = vec![0u64; n];
    if kind == MemKind::Latency {
        let lines = plan.bytes / LINE;
        let mut p: Vec<u32> = (0..lines as u32).collect();
        let mut r = Rng::new(crate::cpu::SEED ^ 0x4c41);
        for i in (1..lines).rev() {
            let j = r.below(i as u64) as usize;
            p.swap(i, j);
        }
        for (line, next) in p.iter().enumerate() {
            words[line * WORDS_PER_LINE] = *next as u64 * WORDS_PER_LINE as u64;
        }
    } else {
        let mut r = Rng::new(crate::cpu::SEED ^ 0x4d45);
        for w in words.iter_mut() {
            *w = r.next_u64();
        }
    }
    Buffer { kind, plan, words }
}

impl Buffer {
    pub fn plan(&self) -> &Plan {
        &self.plan
    }

    pub fn work(&self) -> f64 {
        match self.kind {
            MemKind::Latency => self.plan.steps as f64,
            MemKind::Copy => (self.plan.bytes / 2 * self.plan.passes) as f64,
            _ => (self.plan.bytes * self.plan.passes) as f64,
        }
    }

    pub fn measure(&mut self, stop: &Stop) -> Result<f64> {
        let t0 = Instant::now();
        match self.kind {
            MemKind::Read => {
                for _ in 0..self.plan.passes {
                    stop.check()?;
                    black_box(sum(black_box(&self.words)));
                }
            }
            MemKind::Write => {
                for pass in 0..self.plan.passes {
                    stop.check()?;
                    self.words
                        .fill(black_box(0x5a5a_5a5a_0000_0000 | pass as u64));
                    black_box(&mut self.words);
                }
            }
            MemKind::Copy => {
                let half = self.words.len() / 2;
                for pass in 0..self.plan.passes {
                    stop.check()?;
                    let (a, b) = self.words.split_at_mut(half);
                    let b = &mut b[..half];
                    if pass % 2 == 0 {
                        b.copy_from_slice(a);
                    } else {
                        a.copy_from_slice(b);
                    }
                    black_box(&mut self.words);
                }
            }
            MemKind::Latency => {
                let w = &self.words;
                let mut i = 0usize;
                for _ in 0..1000.min(self.plan.steps) {
                    i = w[i] as usize;
                }
                let t1 = Instant::now();
                let mut left = self.plan.steps;
                while left > 0 {
                    stop.check()?;
                    let n = left.min(1 << 20);
                    for _ in 0..n {
                        i = w[i] as usize;
                    }
                    left -= n;
                }
                black_box(i);
                return Ok(t1.elapsed().as_secs_f64());
            }
        }
        Ok(t0.elapsed().as_secs_f64())
    }
}

pub const MT_BYTES: usize = 16 << 30;

pub fn plan_mt(kind: MemKind, mib: u64, divisor: u32) -> Plan {
    let mut p = plan(kind, mib, divisor);
    let moved = if kind == MemKind::Copy {
        p.bytes / 2
    } else {
        p.bytes
    };
    p.passes = (MT_BYTES / divisor.max(1) as usize / moved.max(1)).max(1);
    p
}

pub fn describe_mt(kind: MemKind, p: &Plan) -> String {
    let mib = p.bytes as u64 / MIB;
    let what = match kind {
        MemKind::Read => "sequential read of a".to_string(),
        MemKind::Write => "sequential write of a".to_string(),
        _ => format!("copy of {} MiB within a", mib / 2),
    };
    format!(
        "{} × {what} {mib} MiB buffer, split evenly between all threads",
        p.passes
    )
}

pub struct SharedBuffer {
    kind: MemKind,
    plan: Plan,
    threads: usize,
    words: Vec<u64>,
}

fn part_len(words: usize, threads: usize) -> usize {
    (words / threads / 16 * 16).max(16)
}

fn parts(words: &mut [u64], threads: usize) -> impl Iterator<Item = &mut [u64]> {
    let len = part_len(words.len(), threads);
    words.chunks_exact_mut(len).take(threads)
}

pub fn prepare_mt(kind: MemKind, mib: u64, divisor: u32, threads: usize) -> SharedBuffer {
    let plan = plan_mt(kind, mib, divisor);
    let threads = threads.max(1);
    let mut words = vec![0u64; plan.bytes / 8];
    std::thread::scope(|sc| {
        for (i, part) in parts(&mut words, threads).enumerate() {
            sc.spawn(move || {
                let mut r = Rng::new(crate::cpu::SEED ^ 0x4d54 ^ ((i as u64) << 32));
                for w in part.iter_mut() {
                    *w = r.next_u64();
                }
            });
        }
    });
    SharedBuffer {
        kind,
        plan,
        threads,
        words,
    }
}

impl SharedBuffer {
    pub fn work(&self) -> f64 {
        let words = part_len(self.words.len(), self.threads) * self.threads;
        let moved = if self.kind == MemKind::Copy {
            words / 2
        } else {
            words
        };
        (moved * 8 * self.plan.passes) as f64
    }

    pub fn measure(&mut self, stop: &Stop) -> Result<f64> {
        let (kind, passes) = (self.kind, self.plan.passes);
        let barrier = Barrier::new(self.threads + 1);
        let (seconds, results) = std::thread::scope(|sc| {
            let handles: Vec<_> = parts(&mut self.words, self.threads)
                .map(|part| {
                    let b = &barrier;
                    sc.spawn(move || {
                        b.wait();
                        stream(kind, passes, part, stop)
                    })
                })
                .collect();
            barrier.wait();
            let t0 = Instant::now();
            let r: Vec<Result<()>> = handles
                .into_iter()
                .map(|h| {
                    h.join()
                        .unwrap_or_else(|_| Err(Error::Failed("worker thread panicked".into())))
                })
                .collect();
            (t0.elapsed().as_secs_f64(), r)
        });
        results.into_iter().collect::<Result<Vec<()>>>()?;
        Ok(seconds)
    }
}

fn stream(kind: MemKind, passes: usize, part: &mut [u64], stop: &Stop) -> Result<()> {
    let half = part.len() / 2;
    for pass in 0..passes {
        stop.check()?;
        match kind {
            MemKind::Read => {
                black_box(sum(black_box(part)));
            }
            MemKind::Write => part.fill(black_box(0x5a5a_5a5a_0000_0000 | pass as u64)),
            MemKind::Copy => {
                let (a, b) = part.split_at_mut(half);
                if pass % 2 == 0 {
                    b.copy_from_slice(a);
                } else {
                    a.copy_from_slice(b);
                }
            }
            MemKind::Latency => {
                return Err(Error::Failed(
                    "the latency test runs on one thread only".into(),
                ))
            }
        }
        black_box(&mut *part);
    }
    Ok(())
}

fn sum(w: &[u64]) -> u64 {
    let mut acc = [0u64; 8];
    let (chunks, rest) = w.as_chunks::<8>();
    for c in chunks {
        for k in 0..8 {
            acc[k] = acc[k].wrapping_add(c[k]);
        }
    }
    let rest: u64 = rest.iter().fold(0, |a, b| a.wrapping_add(*b));
    acc.iter().fold(rest, |a, b| a.wrapping_add(*b))
}

#[cfg(test)]
mod t {
    use super::*;
    use std::sync::atomic::AtomicBool;

    #[test]
    fn pointer_chain_is_one_cycle_over_every_line() {
        let b = prepare(MemKind::Latency, 1, 1);
        let lines = b.plan.bytes / LINE;
        let mut seen = vec![false; lines];
        let mut i = 0usize;
        for _ in 0..lines {
            let line = i / WORDS_PER_LINE;
            assert!(!seen[line], "line {line} visited twice");
            seen[line] = true;
            i = b.words[i] as usize;
        }
        assert_eq!(i, 0);
        assert!(seen.iter().all(|s| *s));
    }

    #[test]
    fn chain_is_fixed_by_the_seed() {
        assert_eq!(
            prepare(MemKind::Latency, 1, 1).words,
            prepare(MemKind::Latency, 1, 1).words
        );
    }

    #[test]
    fn bandwidth_kernels_run_and_copy_moves_data() {
        let c = AtomicBool::new(false);
        let stop = Stop::new(&c);
        for k in [
            MemKind::Read,
            MemKind::Write,
            MemKind::Copy,
            MemKind::Latency,
        ] {
            let mut b = prepare(k, 2, 1024);
            assert!(b.measure(&stop).unwrap() > 0.0);
            assert!(b.work() > 0.0);
        }
        let mut b = prepare(MemKind::Copy, 1, 1 << 20);
        let half = b.words.len() / 2;
        b.measure(&stop).unwrap();
        assert_eq!(b.words[..half], b.words[half..]);
        assert_eq!(sum(&[1, 2, 3, 4, 5, 6, 7, 8, 9, 10]), 55);
    }

    #[test]
    fn plan_scales_with_buffer() {
        let p = plan(MemKind::Read, 256, 1);
        assert_eq!(p.passes, 16);
        assert_eq!(plan(MemKind::Copy, 256, 1).passes, 32);
        assert_eq!(plan(MemKind::Read, 8192, 1).passes, 1);
    }

    #[test]
    fn shared_buffer_covers_every_thread() {
        let c = AtomicBool::new(false);
        let stop = Stop::new(&c);
        assert_eq!(plan_mt(MemKind::Read, 256, 1).passes, 64);
        assert_eq!(plan_mt(MemKind::Copy, 256, 1).passes, 128);
        for threads in [1, 3, 4, 1024] {
            let mut b = prepare_mt(MemKind::Copy, 1, 1 << 14, threads);
            assert_eq!(b.plan.passes, 2);
            let n = part_len(b.words.len(), threads);
            assert!(n * threads <= b.words.len());
            assert_eq!(parts(&mut b.words, threads).count(), threads);
            assert_eq!(b.work(), (n * threads / 2 * 8 * 2) as f64);
        }
        for k in [MemKind::Read, MemKind::Write, MemKind::Copy] {
            let mut b = prepare_mt(k, 2, 4096, 3);
            assert!(b.measure(&stop).unwrap() > 0.0);
        }
        let mut b = prepare_mt(MemKind::Copy, 1, 1 << 20, 2);
        b.measure(&stop).unwrap();
        for p in parts(&mut b.words, 2) {
            let half = p.len() / 2;
            assert_eq!(p[..half], p[half..]);
        }
    }

    #[test]
    fn cancel_stops_memory_tests() {
        let c = AtomicBool::new(true);
        let stop = Stop::new(&c);
        assert!(prepare_mt(MemKind::Read, 1, 1, 2).measure(&stop).is_err());
        assert!(prepare(MemKind::Read, 1, 1).measure(&stop).is_err());
    }
}
