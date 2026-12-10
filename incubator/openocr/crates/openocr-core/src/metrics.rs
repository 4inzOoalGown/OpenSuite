use serde::Serialize;

pub fn levenshtein<T: PartialEq>(a: &[T], b: &[T]) -> usize {
    if a.is_empty() {
        return b.len();
    }
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut cur = vec![0; b.len() + 1];
    for (i, x) in a.iter().enumerate() {
        cur[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let sub = prev[j] + usize::from(x != y);
            cur[j + 1] = sub.min(prev[j + 1] + 1).min(cur[j] + 1);
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[b.len()]
}

pub fn normalize(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Rates {
    pub ref_chars: usize,
    pub char_errors: usize,
    pub cer: f64,
    pub ref_words: usize,
    pub word_errors: usize,
    pub wer: f64,
}

pub fn rates(reference: &str, hypothesis: &str) -> Rates {
    let r = normalize(reference);
    let h = normalize(hypothesis);
    let rc: Vec<char> = r.chars().collect();
    let hc: Vec<char> = h.chars().collect();
    let rw: Vec<&str> = r.split(' ').filter(|w| !w.is_empty()).collect();
    let hw: Vec<&str> = h.split(' ').filter(|w| !w.is_empty()).collect();
    let ce = levenshtein(&rc, &hc);
    let we = levenshtein(&rw, &hw);
    let div = |e: usize, n: usize| {
        if n == 0 {
            if e == 0 {
                0.0
            } else {
                1.0
            }
        } else {
            e as f64 / n as f64
        }
    };
    Rates {
        ref_chars: rc.len(),
        char_errors: ce,
        cer: div(ce, rc.len()),
        ref_words: rw.len(),
        word_errors: we,
        wer: div(we, rw.len()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levenshtein_distances() {
        let c = |s: &str| s.chars().collect::<Vec<_>>();
        assert_eq!(levenshtein(&c("kitten"), &c("sitting")), 3);
        assert_eq!(levenshtein(&c(""), &c("abc")), 3);
        assert_eq!(levenshtein(&c("abc"), &c("")), 3);
        assert_eq!(levenshtein(&c("flaw"), &c("lawn")), 2);
        assert_eq!(levenshtein(&c("Grüße"), &c("Grusse")), 3);
    }

    #[test]
    fn cer_and_wer() {
        let r = rates("the quick brown fox", "the quick brown fox");
        assert_eq!((r.cer, r.wer), (0.0, 0.0));
        let r = rates("the quick brown fox", "the quiek brown fox");
        assert_eq!(r.char_errors, 1);
        assert_eq!(r.ref_chars, 19);
        assert!((r.cer - 1.0 / 19.0).abs() < 1e-12);
        assert_eq!(r.word_errors, 1);
        assert!((r.wer - 0.25).abs() < 1e-12);
        let r = rates("a  b\n c", "a b c");
        assert_eq!(r.char_errors, 0);
        let r = rates("one two three", "one three");
        assert_eq!(r.word_errors, 1);
        assert_eq!(r.char_errors, 4);
        let r = rates("", "x");
        assert_eq!(r.cer, 1.0);
    }
}
