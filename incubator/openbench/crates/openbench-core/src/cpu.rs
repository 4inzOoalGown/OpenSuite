use crate::rng::{fnv, Rng};
use crate::tests::CpuKind;
use crate::{Error, Result, Stop};
use sha2::{Digest, Sha256};
use std::hint::black_box;
use std::io::{Read, Write};
use std::sync::Barrier;
use std::time::Instant;

pub const SEED: u64 = 0x0BE7C42026;

pub struct Spec {
    pub size: usize,
    pub rounds: usize,
}

pub fn spec(kind: CpuKind, divisor: u32) -> Spec {
    let d = divisor.max(1) as usize;
    match kind {
        CpuKind::Integer => Spec {
            size: (1 << 20) / d,
            rounds: 24,
        },
        CpuKind::Float => Spec {
            size: ((512 / d.isqrt().max(1)) / 8 * 8).max(16),
            rounds: 10,
        },
        CpuKind::Compress => Spec {
            size: (8 << 20) / d,
            rounds: 2,
        },
        CpuKind::Decompress => Spec {
            size: (8 << 20) / d,
            rounds: 12,
        },
        CpuKind::Sha256 => Spec {
            size: (32 << 20) / d,
            rounds: 12,
        },
        CpuKind::Blake3 => Spec {
            size: (32 << 20) / d,
            rounds: 64,
        },
    }
}

pub fn units(kind: CpuKind, s: &Spec) -> f64 {
    let (n, r) = (s.size as f64, s.rounds as f64);
    match kind {
        CpuKind::Float => 2.0 * n * n * n * r / 1e9,
        _ => n * r / 1e6,
    }
}

pub fn describe(kind: CpuKind, s: &Spec) -> String {
    let (n, r) = (s.size, s.rounds);
    match kind {
        CpuKind::Integer => format!("{r} × sort_unstable of {n} pseudo-random u32 keys"),
        CpuKind::Float => format!("{r} × dense f64 matrix multiply {n}×{n} (2·n³ FLOP each)"),
        CpuKind::Compress => {
            format!("{r} × DEFLATE level 6 (miniz_oxide) of {n} bytes generated text")
        }
        CpuKind::Decompress => format!("{r} × inflate to {n} bytes generated text"),
        CpuKind::Sha256 => format!("{r} × SHA-256 (sha2) of {n} pseudo-random bytes"),
        CpuKind::Blake3 => {
            format!("{r} × BLAKE3 (blake3, one thread per hash) of {n} pseudo-random bytes")
        }
    }
}

pub struct Input {
    pub kind: CpuKind,
    pub spec: Spec,
    keys: Vec<u32>,
    a: Vec<f64>,
    b: Vec<f64>,
    bytes: Vec<u8>,
    packed: Vec<u8>,
}

pub fn text(len: usize, seed: u64) -> Vec<u8> {
    let mut r = Rng::new(seed);
    let words: Vec<Vec<u8>> = (0..512)
        .map(|_| {
            let l = 2 + r.below(9) as usize;
            (0..l).map(|_| b'a' + r.below(26) as u8).collect()
        })
        .collect();
    let mut out = Vec::with_capacity(len + 16);
    let mut col = 0;
    while out.len() < len {
        if r.below(9) == 0 {
            out.extend_from_slice(r.below(100_000).to_string().as_bytes());
        } else {
            let i = (r.below(512) * r.below(512) / 512) as usize;
            out.extend_from_slice(&words[i]);
        }
        col += 1;
        out.push(if col % 12 == 0 { b'\n' } else { b' ' });
    }
    out.truncate(len);
    out
}

fn deflate(data: &[u8], out: &mut Vec<u8>) -> std::io::Result<()> {
    out.clear();
    let mut e = flate2::write::DeflateEncoder::new(out, flate2::Compression::new(6));
    e.write_all(data)?;
    e.finish()?;
    Ok(())
}

pub fn prepare(kind: CpuKind, divisor: u32) -> Input {
    let spec = spec(kind, divisor);
    let mut r = Rng::new(SEED ^ kind as u64);
    let mut i = Input {
        kind,
        keys: vec![],
        a: vec![],
        b: vec![],
        bytes: vec![],
        packed: vec![],
        spec,
    };
    let n = i.spec.size;
    match kind {
        CpuKind::Integer => i.keys = (0..n).map(|_| r.next_u64() as u32).collect(),
        CpuKind::Float => {
            let mut m = || -> Vec<f64> {
                (0..n * n)
                    .map(|_| (r.below(2001) as f64 - 1000.0) / 1000.0)
                    .collect()
            };
            i.a = m();
            i.b = m();
        }
        CpuKind::Compress => i.bytes = text(n, SEED),
        CpuKind::Decompress => {
            i.bytes = text(n, SEED);
            let mut p = vec![];
            deflate(&i.bytes, &mut p).expect("in-memory deflate");
            i.packed = p;
            i.bytes = vec![];
        }
        CpuKind::Sha256 | CpuKind::Blake3 => {
            i.bytes = vec![0u8; n];
            r.fill(&mut i.bytes);
        }
    }
    i
}

pub struct Scratch {
    keys: Vec<u32>,
    c: Vec<f64>,
    out: Vec<u8>,
}

fn scratch(i: &Input) -> Scratch {
    let n = i.spec.size;
    let mut out = match i.kind {
        CpuKind::Compress => vec![1u8; n + n / 2 + 1024],
        CpuKind::Decompress => vec![1u8; n + 1024],
        _ => vec![],
    };
    out.clear();
    Scratch {
        keys: i.keys.clone(),
        c: if i.kind == CpuKind::Float {
            vec![1.0; n * n]
        } else {
            vec![]
        },
        out,
    }
}

fn matmul(a: &[f64], b: &[f64], c: &mut [f64], n: usize) {
    c.fill(0.0);
    for (ci, ai) in c.chunks_exact_mut(n).zip(a.chunks_exact(n)) {
        for (aik, bk) in ai.iter().zip(b.chunks_exact(n)) {
            for (x, y) in ci.iter_mut().zip(bk) {
                *x += aik * y;
            }
        }
    }
}

pub fn kernel(i: &Input, s: &mut Scratch, stop: &Stop) -> Result<u64> {
    let mut sum = 0u64;
    for round in 0..i.spec.rounds {
        stop.check()?;
        let h = match i.kind {
            CpuKind::Integer => {
                s.keys.copy_from_slice(&i.keys);
                s.keys.sort_unstable();
                s.keys
                    .iter()
                    .step_by(997)
                    .enumerate()
                    .fold(0u64, |h, (j, k)| {
                        h.wrapping_add((*k as u64).wrapping_mul(j as u64 + 1))
                    })
            }
            CpuKind::Float => {
                let n = i.spec.size;
                matmul(&i.a, &i.b, &mut s.c, n);
                s.c.iter().fold(0u64, |h, x| h.wrapping_add(x.to_bits()))
            }
            CpuKind::Compress => {
                deflate(&i.bytes, &mut s.out)?;
                s.out.len() as u64 ^ fnv(&s.out[..s.out.len().min(4096)])
            }
            CpuKind::Decompress => {
                s.out.clear();
                flate2::read::DeflateDecoder::new(&i.packed[..]).read_to_end(&mut s.out)?;
                let t = s.out.len().saturating_sub(4096);
                s.out.len() as u64
                    ^ fnv(&s.out[..4096.min(s.out.len())])
                    ^ fnv(&s.out[t..]).rotate_left(1)
            }
            CpuKind::Sha256 => {
                let d = Sha256::digest(black_box(&i.bytes[..]));
                u64::from_le_bytes(d[..8].try_into().unwrap())
            }
            CpuKind::Blake3 => {
                let d = blake3::hash(black_box(&i.bytes[..]));
                u64::from_le_bytes(d.as_bytes()[..8].try_into().unwrap())
            }
        };
        sum = sum.wrapping_add(black_box(h).rotate_left(round as u32));
    }
    Ok(sum)
}

pub struct Measured {
    pub seconds: f64,
    pub checksum: u64,
}

pub fn measure(i: &Input, threads: usize, stop: &Stop) -> Result<Measured> {
    let threads = threads.max(1);
    let mut scratches: Vec<Scratch> = (0..threads).map(|_| scratch(i)).collect();
    let barrier = Barrier::new(threads + 1);
    let (elapsed, results) = std::thread::scope(|sc| {
        let handles: Vec<_> = scratches
            .iter_mut()
            .map(|s| {
                let b = &barrier;
                sc.spawn(move || {
                    b.wait();
                    kernel(i, s, stop)
                })
            })
            .collect();
        barrier.wait();
        let t0 = Instant::now();
        let r: Vec<Result<u64>> = handles
            .into_iter()
            .map(|h| {
                h.join()
                    .unwrap_or_else(|_| Err(Error::Failed("worker thread panicked".into())))
            })
            .collect();
        (t0.elapsed(), r)
    });
    let mut sums = vec![];
    for r in results {
        sums.push(r?);
    }
    if sums.windows(2).any(|w| w[0] != w[1]) {
        return Err(Error::Failed(format!(
            "{:?}: threads computed different results; the workload is not deterministic on this machine",
            i.kind
        )));
    }
    Ok(Measured {
        seconds: elapsed.as_secs_f64(),
        checksum: sums[0],
    })
}

#[cfg(test)]
mod t {
    use super::*;
    use std::sync::atomic::AtomicBool;

    const KINDS: [CpuKind; 6] = [
        CpuKind::Integer,
        CpuKind::Float,
        CpuKind::Compress,
        CpuKind::Decompress,
        CpuKind::Sha256,
        CpuKind::Blake3,
    ];

    #[test]
    fn workloads_are_deterministic_across_runs_and_threads() {
        let c = AtomicBool::new(false);
        let stop = Stop::new(&c);
        for k in KINDS {
            let a = measure(&prepare(k, 64), 1, &stop).unwrap().checksum;
            let b = measure(&prepare(k, 64), 3, &stop).unwrap().checksum;
            assert_eq!(a, b, "{k:?}");
            assert_ne!(a, 0, "{k:?}");
        }
    }

    #[test]
    fn inputs_are_fixed_by_the_seed() {
        let i = prepare(CpuKind::Sha256, 64);
        let mut again = vec![0u8; i.bytes.len()];
        Rng::new(SEED ^ CpuKind::Sha256 as u64).fill(&mut again);
        assert_eq!(i.bytes, again);
        let t = text(1000, SEED);
        assert_eq!(t, text(1000, SEED));
        assert!(t.iter().all(|b| b.is_ascii()));
        let p = prepare(CpuKind::Decompress, 64);
        let mut out = vec![];
        flate2::read::DeflateDecoder::new(&p.packed[..])
            .read_to_end(&mut out)
            .unwrap();
        assert_eq!(out, text(p.spec.size, SEED));
        assert!(p.packed.len() * 2 < out.len(), "text compresses");
    }

    #[test]
    fn kernels_compute_the_right_thing() {
        let c = AtomicBool::new(false);
        let stop = Stop::new(&c);
        let i = prepare(CpuKind::Integer, 256);
        let mut s = scratch(&i);
        kernel(&i, &mut s, &stop).unwrap();
        assert!(s.keys.windows(2).all(|w| w[0] <= w[1]));
        let (a, b) = (vec![1.0, 2.0, 3.0, 4.0], vec![5.0, 6.0, 7.0, 8.0]);
        let mut cm = vec![9.0; 4];
        matmul(&a, &b, &mut cm, 2);
        assert_eq!(cm, vec![19.0, 22.0, 43.0, 50.0]);
    }

    #[test]
    fn cancel_stops_a_workload() {
        let c = AtomicBool::new(true);
        let stop = Stop::new(&c);
        assert_eq!(
            measure(&prepare(CpuKind::Sha256, 64), 2, &stop).err(),
            Some(Error::Cancelled)
        );
    }

    #[test]
    fn work_units() {
        let s = spec(CpuKind::Float, 1);
        assert_eq!(s.size % 8, 0);
        assert!((units(CpuKind::Float, &s) - 2.0 * 512f64.powi(3) * 10.0 / 1e9).abs() < 1e-12);
        assert_eq!(
            units(CpuKind::Sha256, &spec(CpuKind::Sha256, 1)),
            32.0 * 1048576.0 * 12.0 / 1e6
        );
    }
}
