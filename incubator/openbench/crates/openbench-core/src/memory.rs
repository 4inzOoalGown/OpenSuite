use crate::rng::Rng;
use crate::{Result, Stop};
use serde::{Deserialize, Serialize};
use std::hint::black_box;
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

fn sum(w: &[u64]) -> u64 {
    let mut acc = [0u64; 8];
    let mut chunks = w.chunks_exact(8);
    for c in &mut chunks {
        for k in 0..8 {
            acc[k] = acc[k].wrapping_add(c[k]);
        }
    }
    let rest: u64 = chunks.remainder().iter().fold(0, |a, b| a.wrapping_add(*b));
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
    fn cancel_stops_memory_tests() {
        let c = AtomicBool::new(true);
        let stop = Stop::new(&c);
        assert!(prepare(MemKind::Read, 1, 1).measure(&stop).is_err());
    }
}
