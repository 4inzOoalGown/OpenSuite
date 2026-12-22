use crate::{Error, Result};
use rand::distr::{Distribution, Uniform};
use rand::rand_core::UnwrapErr;
use rand::rngs::SysRng;
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;
use zeroize::Zeroizing;

pub const LOWER: &str = "abcdefghijklmnopqrstuvwxyz";
pub const UPPER: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ";
pub const DIGITS: &str = "0123456789";
pub const SYMBOLS: &str = "!\"#$%&'()*+,-./:;<=>?@[\\]^_`{|}~";
pub const AMBIGUOUS: &str = "Il1O0o|`'\"";

const WORDS_TXT: &str = include_str!("words.txt");

pub fn words() -> &'static [&'static str] {
    static W: OnceLock<Vec<&'static str>> = OnceLock::new();
    W.get_or_init(|| {
        WORDS_TXT
            .lines()
            .map(str::trim)
            .filter(|w| !w.is_empty())
            .collect()
    })
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    #[default]
    Chars,
    Words,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Options {
    pub mode: Mode,
    pub length: usize,
    pub lower: bool,
    pub upper: bool,
    pub digits: bool,
    pub symbols: bool,
    pub avoid_ambiguous: bool,
    pub words: usize,
    pub separator: String,
    pub capitalize: bool,
    pub add_digit: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            mode: Mode::Chars,
            length: 20,
            lower: true,
            upper: true,
            digits: true,
            symbols: true,
            avoid_ambiguous: false,
            words: 6,
            separator: "-".into(),
            capitalize: false,
            add_digit: false,
        }
    }
}

pub struct Generated {
    pub password: Zeroizing<String>,
    pub entropy_bits: f64,
    pub pool: usize,
}

fn rng() -> UnwrapErr<SysRng> {
    UnwrapErr(SysRng)
}

fn pick(n: usize, r: &mut UnwrapErr<SysRng>) -> usize {
    Uniform::new(0, n).expect("non-empty range").sample(r)
}

fn sets(o: &Options) -> Vec<Vec<char>> {
    let mut out = Vec::new();
    for (on, s) in [
        (o.lower, LOWER),
        (o.upper, UPPER),
        (o.digits, DIGITS),
        (o.symbols, SYMBOLS),
    ] {
        if on {
            let v: Vec<char> = s
                .chars()
                .filter(|c| !o.avoid_ambiguous || !AMBIGUOUS.contains(*c))
                .collect();
            if !v.is_empty() {
                out.push(v);
            }
        }
    }
    out
}

pub fn chars_entropy(set_sizes: &[usize], length: usize) -> f64 {
    let u: usize = set_sizes.iter().sum();
    if u == 0 || length == 0 {
        return 0.0;
    }
    let k = set_sizes.len();
    let mut frac = 0.0f64;
    for mask in 0u32..(1 << k) {
        let missing: usize = (0..k)
            .filter(|i| mask & (1 << i) != 0)
            .map(|i| set_sizes[i])
            .sum();
        let term = ((u - missing) as f64 / u as f64).powi(length as i32);
        if mask.count_ones() % 2 == 0 {
            frac += term;
        } else {
            frac -= term;
        }
    }
    length as f64 * (u as f64).log2() + frac.max(f64::MIN_POSITIVE).log2()
}

pub fn generate(o: &Options) -> Result<Generated> {
    let mut r = rng();
    match o.mode {
        Mode::Chars => {
            if !(4..=128).contains(&o.length) {
                return Err(Error::new("gen_length", "length must be between 4 and 128")
                    .with("min", 4)
                    .with("max", 128));
            }
            let sets = sets(o);
            if sets.is_empty() {
                return Err(Error::new(
                    "gen_no_charset",
                    "choose at least one character set",
                ));
            }
            if sets.len() > o.length {
                return Err(Error::new(
                    "gen_length",
                    "the password is shorter than the number of required character sets",
                )
                .with("min", sets.len())
                .with("max", 128));
            }
            let pool: Vec<char> = sets.iter().flatten().copied().collect();
            for _ in 0..10_000 {
                let mut s = Zeroizing::new(String::with_capacity(o.length));
                for _ in 0..o.length {
                    s.push(pool[pick(pool.len(), &mut r)]);
                }
                if sets.iter().all(|set| s.chars().any(|c| set.contains(&c))) {
                    let sizes: Vec<usize> = sets.iter().map(Vec::len).collect();
                    return Ok(Generated {
                        entropy_bits: chars_entropy(&sizes, o.length),
                        pool: pool.len(),
                        password: s,
                    });
                }
            }
            Err(Error::new(
                "gen_failed",
                "could not generate a password with these settings",
            ))
        }
        Mode::Words => {
            if !(3..=20).contains(&o.words) {
                return Err(Error::new("gen_words", "between 3 and 20 words")
                    .with("min", 3)
                    .with("max", 20));
            }
            if o.separator.chars().count() > 3
                || o.separator
                    .chars()
                    .any(|c| c.is_control() || c.is_alphabetic())
            {
                return Err(Error::invalid(
                    "separator",
                    "the separator must be up to 3 characters and contain no letters",
                ));
            }
            let list = words();
            let mut chosen: Vec<Zeroizing<String>> = (0..o.words)
                .map(|_| {
                    let w = list[pick(list.len(), &mut r)];
                    let mut s = Zeroizing::new(String::new());
                    if o.capitalize {
                        let mut cs = w.chars();
                        if let Some(f) = cs.next() {
                            s.extend(f.to_uppercase());
                            s.push_str(cs.as_str());
                        }
                    } else {
                        s.push_str(w);
                    }
                    s
                })
                .collect();
            let mut bits = o.words as f64 * (list.len() as f64).log2();
            if o.add_digit {
                let at = pick(chosen.len(), &mut r);
                let d = pick(10, &mut r);
                chosen[at].push(char::from(b'0' + d as u8));
                bits += 10f64.log2() + (o.words as f64).log2();
            }
            let mut s = Zeroizing::new(String::new());
            for (i, w) in chosen.iter().enumerate() {
                if i > 0 {
                    s.push_str(&o.separator);
                }
                s.push_str(w);
            }
            Ok(Generated {
                password: s,
                entropy_bits: bits,
                pool: list.len(),
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn word_list() {
        let w = words();
        assert_eq!(w.len(), 1500);
        let mut s = w.to_vec();
        s.sort();
        s.dedup();
        assert_eq!(s.len(), w.len(), "duplicates in the word list");
        assert!(w
            .iter()
            .all(|x| x.len() >= 3 && x.chars().all(|c| c.is_ascii_lowercase())));
    }

    #[test]
    fn entropy_formula() {
        let e = chars_entropy(&[26], 10);
        assert!((e - 10.0 * 26f64.log2()).abs() < 1e-9);
        let e2 = chars_entropy(&[26, 26, 10, 32], 20);
        assert!(
            e2 < 20.0 * 94f64.log2() && e2 > 20.0 * 94f64.log2() - 1.0,
            "{e2}"
        );
        assert!((chars_entropy(&[1, 1], 2) - 1.0).abs() < 1e-9);
    }
}
