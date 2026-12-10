use crate::text::{fold, tokens, Lex};

pub const DIMS: usize = 512;
pub const METHOD: &str = "hashed-char-ngrams-v1";

fn fnv(bytes: &[u8], seed: u64) -> u64 {
    let mut h = 0xcbf29ce484222325u64 ^ seed;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h ^ (h >> 29)
}

fn add(v: &mut [f32], key: &[u8], seed: u64, w: f32) {
    let h = fnv(key, seed);
    let i = (h % DIMS as u64) as usize;
    let sign = if (h >> 63) & 1 == 1 { -1.0 } else { 1.0 };
    v[i] += sign * w;
}

fn word_features(v: &mut [f32], word: &str, w: f32) {
    add(v, word.as_bytes(), 1, 0.5 * w);
    let padded: Vec<char> = format!("<{word}>").chars().collect();
    let mut grams = Vec::new();
    for n in 3..=5 {
        if padded.len() < n {
            continue;
        }
        for g in padded.windows(n) {
            grams.push(g.iter().collect::<String>());
        }
    }
    if grams.is_empty() {
        return;
    }
    let gw = 2.0 * w / grams.len() as f32;
    for g in grams {
        add(v, g.as_bytes(), 2, gw);
    }
}

pub fn raw(lex: &Lex, text: &str, weight: &mut dyn FnMut(&str) -> f32) -> Vec<f32> {
    let mut v = vec![0f32; DIMS];
    for t in tokens(text) {
        if lex.is_stop(&t.word) {
            continue;
        }
        let w = weight(&t.word);
        if w <= 0.0 {
            continue;
        }
        word_features(&mut v, &fold(&t.word), w);
    }
    for x in v.iter_mut() {
        *x = x.signum() * (1.0 + x.abs()).ln();
    }
    let n = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    if n > 0.0 {
        for x in v.iter_mut() {
            *x /= n;
        }
    }
    v
}

pub fn quantize(v: &[f32]) -> (Vec<u8>, f32) {
    let max = v.iter().fold(0f32, |m, x| m.max(x.abs()));
    if max == 0.0 {
        return (vec![0; v.len()], 0.0);
    }
    let q: Vec<i8> = v.iter().map(|x| (x / max * 127.0).round() as i8).collect();
    let norm = q
        .iter()
        .map(|&x| (x as f32) * (x as f32))
        .sum::<f32>()
        .sqrt();
    (q.into_iter().map(|x| x as u8).collect(), norm)
}

pub fn doc_vector(lex: &Lex, text: &str) -> (Vec<u8>, f32) {
    quantize(&raw(lex, text, &mut |_| 1.0))
}

pub fn score(q: &[f32], d: &[u8], dnorm: f32) -> f32 {
    if dnorm == 0.0 {
        return 0.0;
    }
    let mut s = 0f32;
    for (a, &b) in q.iter().zip(d) {
        s += a * (b as i8) as f32;
    }
    s / dnorm
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sim(a: &str, b: &str) -> f32 {
        let l = Lex::new();
        let q = raw(&l, a, &mut |_| 1.0);
        let (d, n) = doc_vector(&l, b);
        score(&q, &d, n)
    }

    #[test]
    fn related_word_forms_score_higher_than_unrelated_text() {
        let base = "Mietvertrag für die Wohnung in Zürich";
        let close = sim("Vertrag Miete Wohnungen", base);
        let far = sim("Quarterly sales forecast spreadsheet", base);
        assert!(close > far + 0.15, "{close} vs {far}");
        assert!(
            sim("invoce payment", "invoice payments are due")
                > sim("invoce payment", "the garden needs water")
        );
    }

    #[test]
    fn identical_text_is_near_one() {
        let s = sim(
            "solar panel maintenance schedule",
            "solar panel maintenance schedule",
        );
        assert!(s > 0.98, "{s}");
    }
}
