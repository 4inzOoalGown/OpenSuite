use serde::Serialize;

pub const PH_OPEN: char = '⟦';
pub const PH_CLOSE: char = '⟧';

pub fn ph(n: usize) -> String {
    format!("{PH_OPEN}{n}{PH_CLOSE}")
}

#[derive(Debug, Clone, PartialEq)]
pub enum Part<'a> {
    Text(&'a str),
    Ph(usize),
}

pub fn parts(s: &str) -> Vec<Part<'_>> {
    let mut out = Vec::new();
    let mut last = 0;
    let mut i = 0;
    while let Some(off) = s[i..].find(PH_OPEN) {
        let start = i + off;
        let body = start + PH_OPEN.len_utf8();
        let digits = s[body..].chars().take_while(|c| c.is_ascii_digit()).count();
        let close = body + digits;
        if digits > 0 && s[close..].starts_with(PH_CLOSE) {
            if let Ok(n) = s[body..close].parse::<usize>() {
                if start > last {
                    out.push(Part::Text(&s[last..start]));
                }
                out.push(Part::Ph(n));
                last = close + PH_CLOSE.len_utf8();
                i = last;
                continue;
            }
        }
        i = body;
    }
    if last < s.len() {
        out.push(Part::Text(&s[last..]));
    }
    out
}

pub fn placeholders(s: &str) -> Vec<usize> {
    let mut v: Vec<usize> = parts(s)
        .into_iter()
        .filter_map(|p| match p {
            Part::Ph(n) => Some(n),
            _ => None,
        })
        .collect();
    v.sort_unstable();
    v
}

pub fn plain(s: &str) -> String {
    parts(s)
        .into_iter()
        .map(|p| match p {
            Part::Text(t) => t.to_string(),
            Part::Ph(_) => " ".into(),
        })
        .collect()
}

pub fn has_words(s: &str) -> bool {
    parts(s).iter().any(|p| match p {
        Part::Text(t) => t.chars().any(|c| c.is_alphabetic()),
        _ => false,
    })
}

pub fn normalize(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn norm_key(s: &str) -> String {
    normalize(s).to_lowercase()
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Seg {
    pub lead: String,
    pub text: String,
    pub trail: String,
}

impl Seg {
    pub fn whole(s: &str) -> Seg {
        let t = s.trim_start();
        let lead = &s[..s.len() - t.len()];
        let text = t.trim_end();
        Seg {
            lead: lead.into(),
            text: text.into(),
            trail: t[text.len()..].into(),
        }
    }
}

const ABBR: &[&str] = &[
    "mr", "mrs", "ms", "dr", "prof", "sr", "jr", "st", "vs", "e.g", "i.e", "approx", "no", "fig",
    "vol", "inc", "ltd", "co", "jan", "feb", "mar", "apr", "jun", "jul", "aug", "sep", "sept",
    "oct", "nov", "dec", "z.b", "bzw", "usw", "ca", "nr", "str", "vgl", "ggf", "evtl", "d.h",
    "u.a", "inkl", "exkl", "bspw", "sog", "abs", "art", "hr", "fr", "jh", "mio", "mrd", "bd", "p",
    "pp", "ff", "s", "m", "mme", "sig", "sra", "sr",
];

fn is_cjk_stop(c: char) -> bool {
    matches!(c, '。' | '！' | '？')
}

fn is_closer(c: char) -> bool {
    matches!(c, ')' | ']' | '}' | '"' | '\'' | '»' | '”' | '’' | '«')
}

fn is_cjk(c: char) -> bool {
    matches!(c as u32, 0x3040..=0x30ff | 0x3400..=0x9fff | 0xac00..=0xd7af | 0xf900..=0xfaff)
}

pub fn segment(s: &str, lang: &str) -> Vec<Seg> {
    let chars: Vec<(usize, char)> = s.char_indices().collect();
    let n = chars.len();
    let mut cuts = Vec::new();
    let mut i = 0;
    while i < n {
        let c = chars[i].1;
        if c == '\n' && i + 1 < n && chars[i + 1].1 == '\n' {
            let mut k = i;
            while k < n && chars[k].1.is_whitespace() {
                k += 1;
            }
            if k < n {
                cuts.push(chars[k].0);
            }
            i = k;
            continue;
        }
        if is_cjk_stop(c) {
            let mut j = i + 1;
            while j < n && (is_cjk_stop(chars[j].1) || is_closer(chars[j].1)) {
                j += 1;
            }
            while j < n && chars[j].1.is_whitespace() {
                j += 1;
            }
            if j < n {
                cuts.push(chars[j].0);
            }
            i = j.max(i + 1);
            continue;
        }
        if !matches!(c, '.' | '!' | '?' | '…') {
            i += 1;
            continue;
        }
        let mut j = i + 1;
        while j < n && matches!(chars[j].1, '.' | '!' | '?' | '…') {
            j += 1;
        }
        while j < n && is_closer(chars[j].1) {
            j += 1;
        }
        if j >= n || !chars[j].1.is_whitespace() {
            i = j.max(i + 1);
            continue;
        }
        let mut k = j;
        while k < n && chars[k].1.is_whitespace() {
            k += 1;
        }
        if k >= n {
            break;
        }
        if s[chars[j].0..chars[k].0].contains("\n\n") {
            cuts.push(chars[k].0);
            i = k;
            continue;
        }
        let next = chars[k].1;
        let starts = next.is_uppercase()
            || next.is_ascii_digit()
            || next == PH_OPEN
            || matches!(
                next,
                '"' | '\'' | '«' | '„' | '“' | '‘' | '(' | '[' | '¿' | '¡' | '-' | '–' | '•'
            )
            || is_cjk(next)
            || (next.is_alphabetic() && !next.is_lowercase());
        if !starts {
            i = k;
            continue;
        }
        if c == '.' && j == i + 1 {
            let mut b = i;
            while b > 0 && !chars[b - 1].1.is_whitespace() && chars[b - 1].1 != '(' {
                b -= 1;
            }
            let word: String = chars[b..i]
                .iter()
                .map(|x| x.1)
                .collect::<String>()
                .to_lowercase();
            let w = word.trim_start_matches(['"', '\'', '«', '„', '“']);
            let initial = w.chars().count() == 1 && w.chars().all(|x| x.is_alphabetic());
            let abbrev = ABBR.contains(&w)
                || (w.contains('.') && w.chars().filter(|x| x.is_alphabetic()).count() <= 4);
            let ordinal = !w.is_empty() && w.chars().all(|x| x.is_ascii_digit()) && lang == "de";
            if initial || abbrev || ordinal {
                i = k;
                continue;
            }
        }
        cuts.push(chars[k].0);
        i = k;
    }
    let mut out = Vec::new();
    let mut start = 0;
    for c in cuts.into_iter().chain(std::iter::once(s.len())) {
        if c <= start {
            continue;
        }
        out.push(Seg::whole(&s[start..c]));
        start = c;
    }
    if out.is_empty() {
        out.push(Seg::whole(s));
    }
    let mut merged: Vec<Seg> = Vec::new();
    for sg in out {
        if sg.text.is_empty() {
            if let Some(last) = merged.last_mut() {
                last.trail.push_str(&sg.lead);
                last.trail.push_str(&sg.trail);
                continue;
            }
        }
        merged.push(sg);
    }
    merged
}

fn lev<T: PartialEq>(a: &[T], b: &[T]) -> usize {
    if a.is_empty() {
        return b.len();
    }
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut cur = vec![0; b.len() + 1];
    for (i, x) in a.iter().enumerate() {
        cur[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let cost = usize::from(x != y);
            cur[j + 1] = (prev[j + 1] + 1).min(cur[j] + 1).min(prev[j] + cost);
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[b.len()]
}

pub fn words(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    for p in parts(s) {
        match p {
            Part::Ph(n) => out.push(ph(n)),
            Part::Text(t) => {
                for w in t.split(|c: char| !c.is_alphanumeric()) {
                    if !w.is_empty() {
                        out.push(w.to_lowercase());
                    }
                }
            }
        }
    }
    out
}

pub fn similarity(a: &str, b: &str) -> u8 {
    let x = norm_key(a);
    let y = norm_key(b);
    if x == y {
        return 100;
    }
    let (ca, cb) = (x.chars().count(), y.chars().count());
    let max = ca.max(cb);
    if max == 0 {
        return 100;
    }
    let d = if max <= 300 {
        let va: Vec<char> = x.chars().collect();
        let vb: Vec<char> = y.chars().collect();
        lev(&va, &vb) as f64 / max as f64
    } else {
        let wa = words(&x);
        let wb = words(&y);
        lev(&wa, &wb) as f64 / wa.len().max(wb.len()).max(1) as f64
    };
    let s = ((1.0 - d) * 100.0).floor().clamp(0.0, 99.0);
    s as u8
}

pub struct Fuzzy {
    key: String,
    chars: Vec<char>,
    sorted: Vec<char>,
}

impl Fuzzy {
    pub fn new(norm: &str) -> Fuzzy {
        let chars: Vec<char> = norm.chars().collect();
        let mut sorted = chars.clone();
        sorted.sort_unstable();
        Fuzzy {
            key: norm.to_string(),
            chars,
            sorted,
        }
    }

    pub fn key(&self) -> &str {
        &self.key
    }

    pub fn score(&self, o: &Fuzzy, min: u8) -> Option<u8> {
        if o.key == self.key {
            return Some(100);
        }
        let b = &o.chars;
        let max = self.chars.len().max(b.len());
        if max == 0 {
            return Some(100);
        }
        if max > 300 {
            let s = similarity(&self.key, &o.key);
            return (s >= min).then_some(s);
        }
        let k = max * usize::from(100 - min.min(100)) / 100 + 1;
        if self.chars.len().abs_diff(b.len()) > k {
            return None;
        }
        let sb = &o.sorted;
        let (mut i, mut j, mut common) = (0, 0, 0);
        while i < self.sorted.len() && j < sb.len() {
            match self.sorted[i].cmp(&sb[j]) {
                std::cmp::Ordering::Less => i += 1,
                std::cmp::Ordering::Greater => j += 1,
                std::cmp::Ordering::Equal => {
                    common += 1;
                    i += 1;
                    j += 1;
                }
            }
        }
        if max - common > k {
            return None;
        }
        let d = banded_lev(&self.chars, b, k);
        if d > k {
            return None;
        }
        let s = ((1.0 - d as f64 / max as f64) * 100.0)
            .floor()
            .clamp(0.0, 99.0) as u8;
        (s >= min).then_some(s)
    }
}

fn banded_lev(a: &[char], b: &[char], k: usize) -> usize {
    let (n, m) = (a.len(), b.len());
    let inf = k + 1;
    let mut prev = vec![inf; m + 2];
    let mut cur = vec![inf; m + 2];
    for (j, v) in prev.iter_mut().enumerate().take(m.min(k) + 1) {
        *v = j;
    }
    for i in 1..=n {
        let lo = i.saturating_sub(k).max(1);
        let hi = (i + k).min(m);
        cur[lo - 1] = if lo == 1 && i <= k { i } else { inf };
        let mut row_min = cur[lo - 1];
        for j in lo..=hi {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            cur[j] = (prev[j] + 1)
                .min(cur[j - 1] + 1)
                .min(prev[j - 1] + cost)
                .min(inf);
            row_min = row_min.min(cur[j]);
        }
        if row_min >= inf {
            return inf;
        }
        cur[hi + 1] = inf;
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[m].min(inf)
}

pub fn find_term(text: &str, term: &str, case_sensitive: bool) -> Vec<(usize, usize)> {
    let term = term.trim();
    if term.is_empty() {
        return Vec::new();
    }
    let tc: Vec<char> = term.chars().collect();
    let cjk = tc.iter().any(|c| is_cjk(*c));
    let idx: Vec<(usize, char)> = text.char_indices().collect();
    let eq = |a: char, b: char| {
        if case_sensitive {
            a == b
        } else {
            a == b || a.to_lowercase().eq(b.to_lowercase())
        }
    };
    let mut out = Vec::new();
    let mut i = 0;
    while i + tc.len() <= idx.len() {
        if (0..tc.len()).all(|k| eq(idx[i + k].1, tc[k])) {
            let before = i == 0 || !idx[i - 1].1.is_alphanumeric();
            let after = i + tc.len() == idx.len() || !idx[i + tc.len()].1.is_alphanumeric();
            if cjk || (before && after) {
                let s = idx[i].0;
                let e = idx.get(i + tc.len()).map_or(text.len(), |x| x.0);
                out.push((s, e));
                i += tc.len();
                continue;
            }
        }
        i += 1;
    }
    out
}

pub fn protect_formats(s: &str) -> (String, Vec<String>) {
    let mut out = String::new();
    let mut tags = Vec::new();
    let b = s.as_bytes();
    let mut i = 0;
    let mut last = 0;
    while i < b.len() {
        let end = if b[i] == b'%' {
            printf_end(b, i)
        } else if b[i] == b'{' {
            brace_end(b, i)
        } else {
            None
        };
        if let Some(e) = end {
            out.push_str(&s[last..i]);
            tags.push(s[i..e].to_string());
            out.push_str(&ph(tags.len()));
            i = e;
            last = e;
        } else {
            i += 1;
        }
    }
    out.push_str(&s[last..]);
    (out, tags)
}

fn printf_end(b: &[u8], i: usize) -> Option<usize> {
    let mut j = i + 1;
    if j < b.len() && b[j] == b'%' {
        return Some(j + 1);
    }
    while j < b.len() && (b[j].is_ascii_digit() || b[j] == b'$') {
        j += 1;
    }
    while j < b.len() && matches!(b[j], b'-' | b'+' | b' ' | b'#' | b'0') {
        j += 1;
    }
    while j < b.len() && (b[j].is_ascii_digit() || b[j] == b'.') {
        j += 1;
    }
    while j < b.len() && matches!(b[j], b'l' | b'h' | b'z') {
        j += 1;
    }
    if j < b.len() && b"sdifuxXeEgGcp@".contains(&b[j]) {
        Some(j + 1)
    } else {
        None
    }
}

fn brace_end(b: &[u8], i: usize) -> Option<usize> {
    let mut j = i + 1;
    while j < b.len() && (b[j].is_ascii_alphanumeric() || b[j] == b'_' || b[j] == b'.') {
        j += 1;
    }
    if j > i + 1 && j < b.len() && b[j] == b'}' {
        Some(j + 1)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fuzzy_agrees_with_similarity() {
        let words = [
            "the", "cat", "sat", "on", "a", "mat", "Hund", "über", "x", "printer",
        ];
        let mut seed = 7u64;
        let mut next = move || {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (seed >> 33) as usize
        };
        let mut pairs = Vec::new();
        for _ in 0..400 {
            let na = 1 + next() % 9;
            let a: Vec<&str> = (0..na).map(|_| words[next() % words.len()]).collect();
            let nb = 1 + next() % 9;
            let b: Vec<&str> = (0..nb).map(|_| words[next() % words.len()]).collect();
            let a = a.join(" ");
            pairs.push((a.clone(), b.join(" ")));
            pairs.push((a.clone(), format!("{a} mat")));
        }
        for (a, b) in pairs {
            let fz = Fuzzy::new(&norm_key(&a));
            let s = similarity(&a, &b);
            for min in [0u8, 50, 70, 75, 90, 99, 100] {
                let want = (s >= min).then_some(s);
                assert_eq!(
                    fz.score(&Fuzzy::new(&norm_key(&b)), min),
                    want,
                    "{a:?} {b:?} {min}"
                );
            }
        }
    }

    fn texts(s: &str, l: &str) -> Vec<String> {
        segment(s, l).into_iter().map(|x| x.text).collect()
    }

    #[test]
    fn segments_sentences() {
        assert_eq!(
            texts("Hello world. How are you? Fine!", "en"),
            ["Hello world.", "How are you?", "Fine!"]
        );
        assert_eq!(
            texts("Dr. Smith arrived. He sat.", "en"),
            ["Dr. Smith arrived.", "He sat."]
        );
        assert_eq!(
            texts("Das ist z.B. gut. Am 3. Dezember kommt er.", "de"),
            ["Das ist z.B. gut.", "Am 3. Dezember kommt er."]
        );
        assert_eq!(
            texts("Version 2.5 is out. see below", "en"),
            ["Version 2.5 is out. see below"]
        );
        assert_eq!(
            texts("He said \"Stop.\" Then he left.", "en"),
            ["He said \"Stop.\"", "Then he left."]
        );
        assert_eq!(
            texts("Para one.\n\npara two", "en"),
            ["Para one.", "para two"]
        );
        assert_eq!(texts("你好。再见。", "zh"), ["你好。", "再见。"]);
        let s = segment("  Lead. Trail.  ", "en");
        assert_eq!(s[0].lead, "  ");
        assert_eq!(s[0].trail, " ");
        assert_eq!(s[1].trail, "  ");
        let joined: String = s
            .iter()
            .map(|x| format!("{}{}{}", x.lead, x.text, x.trail))
            .collect();
        assert_eq!(joined, "  Lead. Trail.  ");
    }

    #[test]
    fn placeholders_and_similarity() {
        let s = format!("A {} b {}", ph(1), ph(12));
        assert_eq!(placeholders(&s), vec![1, 12]);
        assert_eq!(parts("x⟦a⟧y"), vec![Part::Text("x⟦a⟧y")]);
        assert!(!has_words(&ph(1)));
        assert_eq!(similarity("Hello world", "hello  world"), 100);
        let s = similarity("The printer is ready.", "The printer is not ready.");
        assert!((75..100).contains(&s), "{s}");
        assert!(similarity("abc", "xyz") < 10);
    }

    #[test]
    fn term_search() {
        assert_eq!(
            find_term("Print the Printer, printer!", "printer", false),
            vec![(10, 17), (19, 26)]
        );
        assert_eq!(find_term("Printers", "printer", false), vec![]);
        assert_eq!(find_term("Grüße an Straße", "straße", false).len(), 1);
        assert_eq!(find_term("API api", "API", true), vec![(0, 3)]);
    }

    #[test]
    fn protects_printf() {
        let (t, tags) = protect_formats("Copied %d of %1$s files {name} 100%%");
        assert_eq!(tags, ["%d", "%1$s", "{name}", "%%"]);
        assert_eq!(
            t,
            format!("Copied {} of {} files {} 100{}", ph(1), ph(2), ph(3), ph(4))
        );
    }
}
