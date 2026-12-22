use rust_stemmers::{Algorithm, Stemmer};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    En,
    De,
}

impl Lang {
    pub fn code(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::De => "de",
        }
    }
    pub fn parse(s: &str) -> Lang {
        if s == "de" {
            Lang::De
        } else {
            Lang::En
        }
    }
}

pub const MAX_TOKEN: usize = 48;

pub struct Token {
    pub start: usize,
    pub end: usize,
    pub word: String,
}

pub fn tokens(s: &str) -> Vec<Token> {
    let mut out = Vec::new();
    let mut start: Option<usize> = None;
    for (i, c) in s.char_indices() {
        if c.is_alphanumeric() {
            if start.is_none() {
                start = Some(i);
            }
        } else if let Some(st) = start.take() {
            push(&mut out, s, st, i);
        }
    }
    if let Some(st) = start {
        push(&mut out, s, st, s.len());
    }
    out
}

fn push(out: &mut Vec<Token>, s: &str, start: usize, end: usize) {
    let w = &s[start..end];
    if w.chars().count() > MAX_TOKEN {
        return;
    }
    out.push(Token {
        start,
        end,
        word: w.to_lowercase(),
    });
}

pub fn words(s: &str) -> Vec<String> {
    tokens(s).into_iter().map(|t| t.word).collect()
}

const EN_STOP: &[&str] = &[
    "a", "an", "and", "are", "as", "at", "be", "been", "but", "by", "can", "did", "do", "does",
    "for", "from", "had", "has", "have", "he", "her", "his", "how", "i", "if", "in", "into", "is",
    "it", "its", "may", "must", "no", "not", "of", "on", "or", "our", "she", "should", "so",
    "such", "than", "that", "the", "their", "them", "then", "there", "these", "they", "this",
    "those", "to", "was", "we", "were", "what", "when", "where", "which", "who", "why", "will",
    "with", "would", "you", "your",
];

const DE_STOP: &[&str] = &[
    "aber", "als", "am", "an", "auch", "auf", "aus", "bei", "bin", "bis", "bist", "da", "damit",
    "dann", "das", "dass", "dem", "den", "der", "des", "die", "dies", "diese", "diesem", "diesen",
    "dieser", "doch", "du", "durch", "ein", "eine", "einem", "einen", "einer", "eines", "er", "es",
    "für", "hat", "hatte", "ich", "ihr", "im", "in", "ist", "ja", "kann", "mit", "muss", "nach",
    "nicht", "noch", "nur", "ob", "oder", "sein", "seine", "sich", "sie", "sind", "so", "über",
    "um", "und", "uns", "unter", "vom", "von", "vor", "war", "was", "welche", "wenn", "werden",
    "wie", "wir", "wird", "wo", "zu", "zum", "zur",
];

pub struct Lex {
    en: Stemmer,
    de: Stemmer,
    stop: HashSet<&'static str>,
    en_stop: HashSet<&'static str>,
    de_stop: HashSet<&'static str>,
}

impl Default for Lex {
    fn default() -> Self {
        Lex::new()
    }
}

impl Lex {
    pub fn new() -> Lex {
        Lex {
            en: Stemmer::create(Algorithm::English),
            de: Stemmer::create(Algorithm::German),
            stop: EN_STOP.iter().chain(DE_STOP).copied().collect(),
            en_stop: EN_STOP.iter().copied().collect(),
            de_stop: DE_STOP.iter().copied().collect(),
        }
    }
    pub fn stem(&self, lang: Lang, w: &str) -> String {
        if w.chars().all(|c| c.is_ascii_digit()) {
            return w.to_string();
        }
        let s = match lang {
            Lang::En => self.en.stem(w),
            Lang::De => self.de.stem(w),
        };
        fold(&s)
    }
    pub fn both(&self, w: &str) -> Vec<String> {
        let a = self.stem(Lang::En, w);
        let b = self.stem(Lang::De, w);
        if a == b {
            vec![a]
        } else {
            vec![a, b]
        }
    }
    pub fn is_stop(&self, w: &str) -> bool {
        self.stop.contains(w)
    }
    pub fn detect(&self, text: &str) -> Lang {
        let (mut en, mut de) = (0usize, 0usize);
        for t in tokens(text).iter().take(4000) {
            if self.en_stop.contains(t.word.as_str()) {
                en += 1;
            }
            if self.de_stop.contains(t.word.as_str()) {
                de += 1;
            }
        }
        if de > en {
            Lang::De
        } else {
            Lang::En
        }
    }
    pub fn terms(&self, lang: Lang, text: &str) -> String {
        let mut out = String::with_capacity(text.len() / 2);
        for t in tokens(text) {
            if !out.is_empty() {
                out.push(' ');
            }
            out.push_str(&self.stem(lang, &t.word));
        }
        out
    }
}

pub fn fold(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            'ä' | 'à' | 'á' | 'â' | 'ã' | 'å' => out.push('a'),
            'ö' | 'ò' | 'ó' | 'ô' | 'õ' | 'ø' => out.push('o'),
            'ü' | 'ù' | 'ú' | 'û' => out.push('u'),
            'é' | 'è' | 'ê' | 'ë' => out.push('e'),
            'í' | 'ì' | 'î' | 'ï' => out.push('i'),
            'ç' => out.push('c'),
            'ñ' => out.push('n'),
            'ß' => out.push_str("ss"),
            _ => out.push(c),
        }
    }
    out
}

pub fn utf16_len(s: &str) -> usize {
    s.chars().map(char::len_utf16).sum()
}

pub fn clean(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut blank = 0usize;
    for line in s.lines() {
        let l = line
            .chars()
            .map(|c| if c.is_control() && c != '\t' { ' ' } else { c })
            .collect::<String>();
        let l = l.trim_end();
        if l.trim().is_empty() {
            blank += 1;
            if blank > 1 {
                continue;
            }
        } else {
            blank = 0;
        }
        out.push_str(l);
        out.push('\n');
    }
    out.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_and_offsets() {
        let t = tokens("Grüße, Zürich! 2026-12-03 x");
        let w: Vec<&str> = t.iter().map(|t| t.word.as_str()).collect();
        assert_eq!(w, ["grüße", "zürich", "2026", "12", "03", "x"]);
        assert_eq!(&"Grüße, Zürich!"[t[1].start..t[1].end], "Zürich");
    }

    #[test]
    fn stems_and_language() {
        let l = Lex::new();
        assert_eq!(l.stem(Lang::En, "invoices"), l.stem(Lang::En, "invoice"));
        assert_eq!(l.stem(Lang::De, "rechnungen"), l.stem(Lang::De, "rechnung"));
        assert_eq!(l.stem(Lang::De, "häuser"), l.stem(Lang::De, "haus"));
        assert_eq!(
            l.detect("Die Rechnung ist bis Ende des Monats zu bezahlen und wird"),
            Lang::De
        );
        assert_eq!(
            l.detect("The invoice is due at the end of the month"),
            Lang::En
        );
    }

    #[test]
    fn clean_collapses_blank_lines() {
        assert_eq!(clean("a\n\n\n\nb\x07c  \n"), "a\n\nb c");
    }
}
