use crate::search::Passage;
use crate::text::{tokens, Lex};
use serde::Serialize;
use std::collections::HashSet;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Sentence {
    pub text: String,
    pub n: usize,
    pub score: f64,
}

pub fn sentences(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let b = text.as_bytes();
    for (i, ch) in text.char_indices() {
        let end_here = match ch {
            '\n' => true,
            '.' | '!' | '?' => b.get(i + 1).is_none_or(|n| n.is_ascii_whitespace()),
            _ => false,
        };
        if end_here {
            let s = text[start..=i].trim();
            if !s.is_empty() {
                out.push(s);
            }
            start = i + ch.len_utf8();
        }
    }
    let s = text[start..].trim();
    if !s.is_empty() {
        out.push(s);
    }
    out
}

pub const MAX_SENTENCES: usize = 4;

pub fn extract(lex: &Lex, question: &str, passages: &[Passage]) -> Vec<Sentence> {
    let q: HashSet<String> = tokens(question)
        .into_iter()
        .filter(|t| !lex.is_stop(&t.word))
        .flat_map(|t| lex.both(&t.word))
        .collect();
    if q.is_empty() {
        return Vec::new();
    }
    let mut all: Vec<Sentence> = Vec::new();
    for (i, p) in passages.iter().enumerate() {
        for s in sentences(&p.text) {
            let toks = tokens(s);
            if toks.len() < 3 {
                continue;
            }
            let hit: HashSet<String> = toks
                .iter()
                .flat_map(|t| lex.both(&t.word))
                .filter(|x| q.contains(x))
                .collect();
            if hit.is_empty() {
                continue;
            }
            let score = hit.len() as f64 / (toks.len() as f64).sqrt() + 0.3 / (i as f64 + 1.0);
            all.push(Sentence {
                text: s.chars().take(600).collect(),
                n: i + 1,
                score,
            });
        }
    }
    all.sort_by(|a, b| b.score.total_cmp(&a.score));
    let mut seen = HashSet::new();
    all.retain(|s| seen.insert(s.text.to_lowercase()));
    all.truncate(MAX_SENTENCES);
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_sentences() {
        assert_eq!(
            sentences("First one. Second? Version 1.5 is out\nThird"),
            ["First one.", "Second?", "Version 1.5 is out", "Third"]
        );
    }
}
