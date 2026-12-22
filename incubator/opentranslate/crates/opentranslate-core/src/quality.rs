use crate::store::{Seg, Term};
use crate::terms;
use crate::text::{self, Part};
use serde::Serialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};

pub const RULES: [(&str, bool); 10] = [
    ("tags", true),
    ("placeholders", true),
    ("numbers", true),
    ("links", true),
    ("terms", true),
    ("punctuation", false),
    ("spaces", false),
    ("inconsistent", false),
    ("same_as_source", false),
    ("length", false),
];

const MAX_ITEMS: usize = 20;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Hint {
    pub key: String,
    pub n: i64,
    pub rule: &'static str,
    pub kind: &'static str,
    pub error: bool,
    pub ignored: bool,
    pub params: Value,
}

pub fn known_rule(r: &str) -> bool {
    RULES.iter().any(|x| x.0 == r)
}

fn bare(s: &str) -> String {
    text::parts(s)
        .into_iter()
        .map(|p| match p {
            Part::Text(t) => t,
            Part::Ph(_) => "\u{1}",
        })
        .collect()
}

fn diff(a: &[String], b: &[String]) -> (Vec<String>, Vec<String>) {
    let mut extra = b.to_vec();
    let mut missing = Vec::new();
    for x in a {
        match extra.iter().position(|y| y == x) {
            Some(i) => {
                extra.remove(i);
            }
            None => missing.push(x.clone()),
        }
    }
    (missing, extra)
}

fn list(v: &[String]) -> String {
    let mut s = v
        .iter()
        .take(MAX_ITEMS)
        .cloned()
        .collect::<Vec<_>>()
        .join(", ");
    if v.len() > MAX_ITEMS {
        s.push_str(", …");
    }
    s
}

fn is_mail_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '.' | '_' | '-' | '+' | '%')
}

fn take_links(s: &str) -> (Vec<String>, String) {
    let mut out = Vec::new();
    let mut rest = String::with_capacity(s.len());
    let chars: Vec<char> = s.chars().collect();
    let starts = |i: usize, p: &str| {
        p.chars()
            .enumerate()
            .all(|(k, c)| chars.get(i + k).is_some_and(|x| x.eq_ignore_ascii_case(&c)))
    };
    let mut i = 0;
    while i < chars.len() {
        let fresh = i == 0 || !chars[i - 1].is_alphanumeric();
        let web = fresh
            && ["https://", "http://", "ftp://", "mailto:", "www."]
                .iter()
                .any(|p| starts(i, p));
        let mut end = i;
        if web {
            while end < chars.len()
                && !chars[end].is_whitespace()
                && !chars[end].is_control()
                && !matches!(
                    chars[end],
                    '<' | '>' | '"' | '«' | '»' | '„' | '“' | '”' | '’'
                )
            {
                end += 1;
            }
            while end > i
                && (matches!(
                    chars[end - 1],
                    '.' | ',' | ';' | ':' | '!' | '?' | '\'' | '…' | ']' | '}' | '。' | '，'
                ) || (chars[end - 1] == ')' && !chars[i..end].contains(&'(')))
            {
                end -= 1;
            }
        } else if fresh && is_mail_char(chars[i]) {
            let mut k = i;
            while k < chars.len() && is_mail_char(chars[k]) {
                k += 1;
            }
            if chars.get(k) == Some(&'@') {
                let host = k + 1;
                let mut e = host;
                while e < chars.len()
                    && (chars[e].is_alphanumeric() || matches!(chars[e], '.' | '-'))
                {
                    e += 1;
                }
                while e > host && matches!(chars[e - 1], '.' | '-') {
                    e -= 1;
                }
                if chars[host..e].contains(&'.') {
                    end = e;
                }
            }
            if end == i {
                rest.extend(&chars[i..k]);
                i = k;
                continue;
            }
        }
        if end > i {
            out.push(chars[i..end].iter().collect());
            rest.push('\u{1}');
            i = end;
        } else {
            rest.push(chars[i]);
            i += 1;
        }
    }
    (out, rest)
}

fn placeholder_end(c: &[char], i: usize) -> Option<usize> {
    let word = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-' | ':');
    let mut j = i;
    if c[j] == '$' && c.get(j + 1) == Some(&'{') {
        j += 1;
    }
    if c[j] == '{' {
        let mut open = 0;
        while c.get(j) == Some(&'{') && open < 2 {
            open += 1;
            j += 1;
        }
        let from = j;
        while c.get(j) == Some(&' ') {
            j += 1;
        }
        let name = j;
        while j < c.len() && word(c[j]) && j - from < 80 {
            j += 1;
        }
        if j == name && !(open == 1 && j == from) {
            return None;
        }
        while c.get(j) == Some(&' ') {
            j += 1;
        }
        for _ in 0..open {
            if c.get(j) != Some(&'}') {
                return None;
            }
            j += 1;
        }
        return Some(j);
    }
    if c[j] != '%' {
        return None;
    }
    let mut named = false;
    j += 1;
    if c.get(j) == Some(&'(') {
        while j < c.len() && c[j] != ')' && j - i < 80 {
            j += 1;
        }
        if c.get(j) != Some(&')') {
            return None;
        }
        named = true;
        j += 1;
    } else {
        let mut k = j;
        while k < c.len() && c[k].is_ascii_digit() {
            k += 1;
        }
        if k > j && c.get(k) == Some(&'$') {
            named = true;
            j = k + 1;
        }
    }
    while j < c.len() && matches!(c[j], '-' | '+' | '#' | '0'..='9' | '.') {
        j += 1;
    }
    while j < c.len() && matches!(c[j], 'l' | 'h' | 'z') {
        j += 1;
    }
    let conv = c.get(j)?;
    if !"sdifuxXeEgGcp@".contains(*conv)
        || c.get(j + 1).is_some_and(|x| x.is_alphanumeric())
        || (!named && i > 0 && c[i - 1].is_ascii_digit())
    {
        return None;
    }
    Some(j + 1)
}

fn take_placeholders(s: &str) -> (Vec<String>, String) {
    let c: Vec<char> = s.chars().collect();
    let mut out = Vec::new();
    let mut rest = String::with_capacity(s.len());
    let mut i = 0;
    while i < c.len() {
        match placeholder_end(&c, i) {
            Some(e) => {
                out.push(c[i..e].iter().collect());
                rest.push('\u{1}');
                i = e;
            }
            None => {
                rest.push(c[i]);
                i += 1;
            }
        }
    }
    (out, rest)
}

const SPACES: &str = " \u{a0}\u{202f}\u{2009}";
const APOS: &str = "'’";

fn styles(lang: &str) -> &'static [(&'static str, char)] {
    match lang {
        "en" | "he" | "ja" | "ko" | "zh" | "ar" => &[(",", '.'), (APOS, '.'), (SPACES, '.')],
        "de" | "fr" | "it" => &[
            (".", ','),
            (SPACES, ','),
            (APOS, '.'),
            (APOS, ','),
            (SPACES, '.'),
        ],
        "es" => &[(".", ','), (SPACES, ','), (",", '.'), (SPACES, '.')],
        _ => &[(".", ','), (SPACES, ',')],
    }
}

fn value(tok: &str, thousands: &str, decimal: char) -> Option<String> {
    let mut halves = tok.split(decimal);
    let whole = halves.next()?;
    let frac = halves.next().unwrap_or("");
    if halves.next().is_some() || (tok.contains(decimal) && frac.is_empty()) {
        return None;
    }
    if !frac.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let groups: Vec<&str> = whole.split(|c| thousands.contains(c)).collect();
    let ok = |g: &str| !g.is_empty() && g.chars().all(|c| c.is_ascii_digit());
    if !groups.iter().all(|g| ok(g))
        || (groups.len() > 1 && (groups[0].len() > 3 || groups[1..].iter().any(|g| g.len() != 3)))
    {
        return None;
    }
    let digits = groups.concat();
    let w = digits.trim_start_matches('0');
    let f = frac.trim_end_matches('0');
    let w = if w.is_empty() { "0" } else { w };
    Some(if f.is_empty() {
        w.to_string()
    } else {
        format!("{w}.{f}")
    })
}

#[derive(Debug, Clone)]
struct Num {
    raw: String,
    values: Vec<String>,
    atoms: Vec<String>,
}

fn atom(d: &str) -> String {
    let t = d.trim_start_matches('0');
    if t.is_empty() { "0" } else { t }.to_string()
}

fn ascii_digit(c: char) -> char {
    match c {
        '\u{660}'..='\u{669}' => char::from(b'0' + (c as u32 - 0x660) as u8),
        '\u{6f0}'..='\u{6f9}' => char::from(b'0' + (c as u32 - 0x6f0) as u8),
        '\u{ff10}'..='\u{ff19}' => char::from(b'0' + (c as u32 - 0xff10) as u8),
        '٫' => '.',
        '٬' => ',',
        c => c,
    }
}

fn numbers(s: &str, lang: &str, join_spaces: bool) -> Vec<Num> {
    let c: Vec<char> = s.chars().map(ascii_digit).collect();
    let digit = |i: usize| c.get(i).is_some_and(char::is_ascii_digit);
    let mut out = Vec::new();
    let mut i = 0;
    while i < c.len() {
        if !digit(i) {
            i += 1;
            continue;
        }
        let from = i;
        loop {
            while digit(i) {
                i += 1;
            }
            let Some(sep) = c.get(i) else { break };
            let near = matches!(sep, '.' | ',') || APOS.contains(*sep);
            let group = digit(i + 1) && digit(i + 2) && digit(i + 3) && !digit(i + 4);
            let first = c[from..i]
                .iter()
                .rev()
                .take_while(|x| x.is_ascii_digit())
                .count();
            let spaced = SPACES.contains(*sep) && join_spaces && group && first <= 3;
            if (near && digit(i + 1)) || spaced {
                i += 1;
            } else {
                break;
            }
        }
        let raw: String = c[from..i].iter().collect();
        let mut values: Vec<String> = Vec::new();
        for (t, d) in styles(lang) {
            values.extend(value(&raw, t, *d));
        }
        values.sort();
        values.dedup();
        let day = c.get(i) == Some(&'.') && {
            let p: Vec<u32> = raw.split('.').filter_map(|x| x.parse().ok()).collect();
            p.len() == 2 && raw.matches('.').count() == 1 && p[0] <= 31 && p[1] <= 12
        };
        let atoms = if values.is_empty() || day {
            raw.split(|x: char| !x.is_ascii_digit())
                .filter(|x| !x.is_empty())
                .map(atom)
                .collect()
        } else {
            Vec::new()
        };
        out.push(Num { raw, values, atoms });
    }
    out
}

const MONTHS: &[(&str, [&str; 12])] = &[
    (
        "en",
        [
            "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
        ],
    ),
    (
        "de",
        [
            "jan jän", "feb", "mär", "apr", "mai", "jun", "jul", "aug", "sep", "okt", "nov", "dez",
        ],
    ),
    (
        "fr",
        [
            "janv",
            "févr fevr",
            "mars",
            "avr",
            "mai",
            "juin",
            "juil",
            "août aout",
            "sept",
            "oct",
            "nov",
            "déc dec",
        ],
    ),
    (
        "it",
        [
            "gen", "feb", "mar", "apr", "mag", "giu", "lug", "ago", "set", "ott", "nov", "dic",
        ],
    ),
    (
        "es",
        [
            "ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sep", "oct", "nov", "dic",
        ],
    ),
];

fn months(s: &str, lang: &str) -> Option<HashSet<String>> {
    let names = MONTHS.iter().find(|m| m.0 == lang)?.1;
    let mut out = HashSet::new();
    for w in s.to_lowercase().split(|c: char| !c.is_alphabetic()) {
        for (i, n) in names.iter().enumerate() {
            if n.split(' ').any(|p| w.starts_with(p)) {
                out.insert((i + 1).to_string());
            }
        }
    }
    Some(out)
}

fn leftovers(a: &[Num], b: &[Num]) -> (Vec<Num>, Vec<Num>) {
    let mut right: Vec<Num> = b.to_vec();
    let mut left = Vec::new();
    for x in a {
        let hit = right.iter().position(|y| {
            x.values.iter().any(|v| y.values.contains(v))
                || (x.values.is_empty() && y.values.is_empty() && x.atoms == y.atoms)
        });
        match hit {
            Some(i) => {
                right.remove(i);
            }
            None => left.push(x.clone()),
        }
    }
    (left, right)
}

fn half_day(s: &str) -> bool {
    let l = s.to_lowercase();
    ["a.m", "p.m", "am", "pm"].iter().any(|m| {
        l.match_indices(m).any(|(i, _)| {
            l[..i].trim_end().ends_with(|c: char| c.is_ascii_digit())
                && !l[i + m.len()..].starts_with(|c: char| c.is_alphanumeric())
        })
    })
}

fn number_diff(src: &str, tgt: &str, sl: &str, tl: &str) -> (Vec<String>, Vec<String>) {
    let mut best: Option<(Vec<String>, Vec<String>)> = None;
    for (js, jt) in [(false, false), (true, true), (true, false), (false, true)] {
        let (left, right) = leftovers(&numbers(src, sl, js), &numbers(tgt, tl, jt));
        let split = |v: Vec<Num>| -> Vec<(String, String)> {
            v.into_iter()
                .flat_map(|n| {
                    if n.atoms.is_empty() {
                        vec![(n.values.join("|"), n.raw)]
                    } else {
                        n.atoms.into_iter().map(|a| (a.clone(), a)).collect()
                    }
                })
                .collect()
        };
        let (mut left, mut right) = (split(left), split(right));
        left.retain(|x| match right.iter().position(|y| y.0 == x.0) {
            Some(i) => {
                right.remove(i);
                false
            }
            None => true,
        });
        let small = |v: &str| v.parse::<u32>().is_ok_and(|n| (1..=12).contains(&n));
        let (ms, mt) = (months(src, sl), months(tgt, tl));
        left.retain(|x| !(small(&x.0) && mt.as_ref().is_none_or(|m| m.contains(&x.0))));
        right.retain(|x| !(small(&x.0) && ms.as_ref().is_none_or(|m| m.contains(&x.0))));
        if half_day(src) || half_day(tgt) {
            let hour = |v: &str| v.parse::<u32>().ok().filter(|h| *h <= 24).map(|h| h % 12);
            left.retain(|x| {
                let hit = hour(&x.0).and_then(|h| right.iter().position(|y| hour(&y.0) == Some(h)));
                hit.map(|i| right.remove(i)).is_none()
            });
        }
        let out = (
            left.into_iter().map(|x| x.1).collect::<Vec<_>>(),
            right.into_iter().map(|x| x.1).collect::<Vec<_>>(),
        );
        let n = out.0.len() + out.1.len();
        if n == 0 {
            return out;
        }
        if best.as_ref().is_none_or(|b| n < b.0.len() + b.1.len()) {
            best = Some(out);
        }
    }
    best.unwrap_or_default()
}

fn end_mark(s: &str, lang: &str) -> (String, String) {
    let t = s.replace('\u{1}', "");
    let t = t.trim_end_matches(|c: char| {
        c.is_whitespace()
            || matches!(
                c,
                ')' | ']'
                    | '}'
                    | '"'
                    | '\''
                    | '»'
                    | '«'
                    | '”'
                    | '“'
                    | '’'
                    | '›'
                    | '‹'
                    | '」'
                    | '』'
            )
    });
    let mark = |c: char| {
        matches!(
            c,
            '.' | '!'
                | '?'
                | ':'
                | ';'
                | ','
                | '…'
                | '。'
                | '！'
                | '？'
                | '：'
                | '；'
                | '，'
                | '、'
                | '؟'
                | '؛'
                | '،'
                | '·'
        )
    };
    let body = t.trim_end_matches(|c: char| mark(c) || (c.is_whitespace() && t.ends_with(mark)));
    let raw: String = t[body.len()..]
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    let norm: String = raw
        .chars()
        .map(|c| match c {
            '。' => '.',
            '！' => '!',
            '？' | '؟' => '?',
            '：' => ':',
            '；' | '؛' => ';',
            '，' | '、' | '،' => ',',
            ';' if lang == "el" => '?',
            '·' if lang == "el" => ';',
            c => c,
        })
        .collect::<String>()
        .replace("...", "…");
    (raw, norm)
}

fn double_space(s: &str) -> bool {
    s.split(['\n', '\u{1}']).any(|l| {
        let l = l.trim();
        l.contains("  ") || l.contains(" \u{a0}") || l.contains("\u{a0} ")
    })
}

fn is_cjk(lang: &str) -> bool {
    matches!(lang, "ja" | "zh" | "ko")
}

fn doubled(norm: &str) -> bool {
    let c: Vec<char> = norm.chars().collect();
    c.windows(2).any(|w| {
        w[0] == w[1]
            || (matches!(w[0], '.' | ',' | ';' | ':') && matches!(w[1], '.' | ',' | ';' | ':'))
    })
}

pub struct Input<'a> {
    pub segs: &'a [Seg],
    pub terms: &'a [Term],
    pub src: &'a str,
    pub tgt: &'a str,
    pub off: &'a [String],
    pub ignored: &'a HashSet<String>,
    pub bad_order: &'a [usize],
}

fn key(s: &Seg, rule: &str, kind: &str, detail: &str) -> String {
    let mut h = Sha256::new();
    for p in [&s.unit.to_string(), s.source.as_str(), rule, kind, detail] {
        h.update(p.as_bytes());
        h.update([0]);
    }
    h.finalize()
        .iter()
        .take(12)
        .map(|b| format!("{b:02x}"))
        .collect()
}

pub fn check(x: &Input) -> Vec<Hint> {
    let mut out: Vec<Hint> = Vec::new();
    let off: HashSet<&str> = x.off.iter().map(String::as_str).collect();
    let mut add = |s: &Seg, rule: &'static str, kind: &'static str, detail: &str, params: Value| {
        let error = RULES.iter().any(|r| r.0 == rule && r.1);
        let key = key(s, rule, kind, detail);
        let ignored = x.ignored.contains(&key);
        out.push(Hint {
            key,
            n: s.n,
            rule,
            kind,
            error,
            ignored,
            params,
        });
    };
    let on = |r: &str| !off.contains(r);
    let mut same: HashMap<String, Vec<&Seg>> = HashMap::new();
    let mut order_done: HashSet<i64> = HashSet::new();
    for s in x.segs {
        if s.target.trim().is_empty() || s.status == "new" {
            continue;
        }
        if on("inconsistent") && s.engine != "copy" {
            same.entry(text::normalize(&s.source)).or_default().push(s);
        }
        let tags =
            |t: &str| -> Vec<String> { text::placeholders(t).into_iter().map(text::ph).collect() };
        if on("tags") {
            let (m, e) = diff(&tags(&s.source), &tags(&s.target));
            if !m.is_empty() || !e.is_empty() {
                let (m, e) = (list(&m), list(&e));
                add(
                    s,
                    "tags",
                    "differ",
                    &format!("{m}/{e}"),
                    json!({ "missing": m, "extra": e }),
                );
            } else if x.bad_order.contains(&(s.unit as usize)) && order_done.insert(s.unit) {
                add(s, "tags", "order", "", json!({}));
            }
        }
        let (sl, sr) = take_links(&bare(&s.source));
        let (tl, tr) = take_links(&bare(&s.target));
        let (sp, sr) = take_placeholders(&sr);
        let (tp, tr) = take_placeholders(&tr);
        for (rule, a, b) in [("placeholders", &sp, &tp), ("links", &sl, &tl)] {
            let (m, e) = diff(a, b);
            if on(rule) && (!m.is_empty() || !e.is_empty()) {
                let (m, e) = (list(&m), list(&e));
                add(
                    s,
                    rule,
                    "differ",
                    &format!("{m}/{e}"),
                    json!({ "missing": m, "extra": e }),
                );
            }
        }
        if on("numbers") {
            let (m, e) = number_diff(&sr, &tr, x.src, x.tgt);
            if !m.is_empty() || !e.is_empty() {
                let (m, e) = (list(&m), list(&e));
                add(
                    s,
                    "numbers",
                    "differ",
                    &format!("{m}/{e}"),
                    json!({ "missing": m, "extra": e }),
                );
            }
        }
        if on("terms") {
            for t in terms::missing(&s.source, &s.target, x.terms) {
                add(
                    s,
                    "terms",
                    "missing",
                    &t.source,
                    json!({ "term": t.source, "target": t.target }),
                );
            }
        }
        if s.engine == "copy" {
            continue;
        }
        if on("punctuation") {
            let (a, b) = (end_mark(&sr, x.src), end_mark(&tr, x.tgt));
            let kind = if a.1 == b.1 {
                None
            } else if doubled(&b.1) && !doubled(&a.1) {
                Some("doubled")
            } else if b.1.is_empty() {
                Some("missing")
            } else if a.1.is_empty() {
                Some("extra")
            } else {
                Some("differ")
            };
            if let Some(k) = kind {
                add(
                    s,
                    "punctuation",
                    k,
                    &format!("{}/{}", a.0, b.0),
                    json!({ "missing": a.0, "extra": b.0 }),
                );
            }
        }
        if on("spaces") && double_space(&bare(&s.target)) && !double_space(&bare(&s.source)) {
            add(s, "spaces", "double", "", json!({}));
        }
        if on("same_as_source") && text::normalize(&s.source) == text::normalize(&s.target) {
            let word = |w: &str| {
                w.chars().any(char::is_lowercase)
                    || w.chars().any(|c| c.is_alphabetic() && !c.is_uppercase())
            };
            let term = x
                .terms
                .iter()
                .any(|t| t.source.trim() == s.source.trim() && t.target.trim() == s.target.trim());
            if !term && sr.split_whitespace().any(word) {
                add(s, "same_as_source", "same", "", json!({}));
            }
        }
        if on("length") {
            let a = sr.chars().filter(|c| *c != '\u{1}').count();
            let b = tr.chars().filter(|c| *c != '\u{1}').count();
            let max = if is_cjk(x.src) && !is_cjk(x.tgt) {
                6
            } else {
                2
            };
            if b > a * max && b > a + 20 {
                add(s, "length", "long", "", json!({ "source": a, "target": b }));
            }
        }
    }
    for list in same.into_values() {
        let mut variants: Vec<(String, i64, usize)> = Vec::new();
        for s in &list {
            let t = text::normalize(&s.target);
            match variants.iter().position(|v| v.0 == t) {
                Some(i) => variants[i].2 += 1,
                None if variants.len() < 100 => variants.push((t, s.n, 1)),
                None => {}
            }
        }
        if variants.len() < 2 {
            continue;
        }
        let Some(main) = variants
            .iter()
            .max_by_key(|v| (v.2, std::cmp::Reverse(v.1)))
            .cloned()
        else {
            continue;
        };
        for s in list {
            let t = text::normalize(&s.target);
            if t != main.0 {
                let other: String = main.0.chars().take(200).collect();
                add(
                    s,
                    "inconsistent",
                    "differ",
                    &format!("{t}\u{0}{}", main.0),
                    json!({ "other": other, "other_n": main.1 }),
                );
            }
        }
    }
    let rank = |r: &str| RULES.iter().position(|x| x.0 == r);
    out.sort_by(|a, b| (a.n, rank(a.rule), &a.key).cmp(&(b.n, rank(b.rule), &b.key)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seg(n: i64, source: &str, target: &str) -> Seg {
        Seg {
            n,
            unit: n - 1,
            lead: String::new(),
            source: source.into(),
            trail: String::new(),
            target: target.into(),
            status: "translated".into(),
            engine: "manual".into(),
            score: None,
            context: String::new(),
            note: String::new(),
        }
    }

    fn run(src: &str, tgt: &str, segs: &[Seg], terms: &[Term]) -> Vec<Hint> {
        check(&Input {
            segs,
            terms,
            src,
            tgt,
            off: &[],
            ignored: &HashSet::new(),
            bad_order: &[],
        })
    }

    fn rules(src: &str, tgt: &str, a: &str, b: &str) -> Vec<String> {
        run(src, tgt, &[seg(1, a, b)], &[])
            .iter()
            .map(|h| format!("{}.{}", h.rule, h.kind))
            .collect()
    }

    fn clean(src: &str, tgt: &str, pairs: &[(&str, &str)]) {
        for (a, b) in pairs {
            assert_eq!(rules(src, tgt, a, b), Vec::<String>::new(), "{a} => {b}");
        }
    }

    fn only(rule: &str, src: &str, tgt: &str, pairs: &[(&str, &str)]) {
        for (a, b) in pairs {
            assert_eq!(rules(src, tgt, a, b), [rule], "{a} => {b}");
        }
    }

    #[test]
    fn number_formats_are_not_errors() {
        clean(
            "en",
            "de",
            &[
                ("Pay 1,234.50 now", "Jetzt 1’234.50 zahlen"),
                ("Pay 1,234.50 now", "Jetzt 1'234.50 zahlen"),
                ("Pay 1,234.50 now", "Jetzt 1.234,50 zahlen"),
                ("Pay 1,234.50 now", "Jetzt 1 234,50 zahlen"),
                ("Pay 1,234,567 now", "Jetzt 1’234’567 zahlen"),
                ("Pay 10,000 now", "Jetzt 10 000 zahlen"),
                ("Pay 10,000 now", "Jetzt 10000 zahlen"),
                ("A ratio of 3.5 here", "Hier ein Wert von 3,5"),
                ("A ratio of 3.5 here", "Hier ein Wert von 3.5"),
                ("A ratio of 0.50 here", "Hier ein Wert von 0,5"),
                ("Version 2.5.1 is out", "Version 2.5.1 ist da"),
                ("On 2026-12-03 we met", "Am 03.12.2026 trafen wir uns"),
                ("On 12/03/2026 we met", "Am 3.12.2026 trafen wir uns"),
                ("On March 3, 2026 we met", "Am 03.03.2026 trafen wir uns"),
                (
                    "On 3 December 2026 we met",
                    "Am 3. Dezember 2026 trafen wir uns",
                ),
                ("On 3 December we met", "Am 3.12. trafen wir uns"),
                ("At 3:30 pm we met", "Um 15:30 Uhr trafen wir uns"),
                ("In 2026 100 people came", "2026 kamen 100 Personen"),
                ("Section A4 and 50% off", "Abschnitt A4 und 50 % Rabatt"),
            ],
        );
        clean(
            "de",
            "en",
            &[
                ("Kosten 1’234.50 total", "Costs 1,234.50 total"),
                ("Kosten 1.234,50 total", "Costs 1,234.50 total"),
                ("Am 03.12.2026 da", "On 3 Dec 2026 there"),
            ],
        );
        clean(
            "en",
            "fr",
            &[("Costs 1,234.50 total", "Coûts 1\u{202f}234,50 total")],
        );
        clean("en", "cs", &[("On 3 December 2026", "Dne 03.12.2026")]);
        only(
            "numbers.differ",
            "en",
            "de",
            &[
                ("Pay 1,234.50 now", "Jetzt 1’243.50 zahlen"),
                ("Pay 1,234 now", "Jetzt 1,234 zahlen"),
                ("Use 5 files", "Dateien verwenden"),
                ("Use the files", "7 Dateien verwenden"),
                ("On 12/03/2026 we met", "Am 3.12.2025 trafen wir uns"),
                ("On March 3, 2026 we met", "Am 03.04.2026 trafen wir uns"),
                ("At 3:30 pm we met", "Um 16:30 Uhr trafen wir uns"),
            ],
        );
    }

    #[test]
    fn text_rules() {
        only(
            "punctuation.missing",
            "en",
            "de",
            &[("Open it.", "Öffne es")],
        );
        only("punctuation.extra", "en", "de", &[("Open it", "Öffne es.")]);
        only(
            "punctuation.differ",
            "en",
            "de",
            &[("Open it?", "Öffne es.")],
        );
        only(
            "punctuation.doubled",
            "en",
            "de",
            &[("Open it.", "Öffne es.."), ("Open it:", "Öffne es:.")],
        );
        clean(
            "en",
            "de",
            &[
                ("Wait...", "Warte…"),
                ("He said \"go.\"", "Er sagte: «Geh.»"),
                ("Open ⟦1⟧it.⟦2⟧", "Öffne ⟦1⟧es⟦2⟧."),
            ],
        );
        clean("en", "ja", &[("Open it.", "開いてください。")]);
        clean("en", "el", &[("Really there?", "Αλήθεια εκεί;")]);
        clean("en", "fr", &[("Open it!", "Ouvrez-le !")]);
        only(
            "spaces.double",
            "en",
            "de",
            &[("Open the file", "Datei  öffnen")],
        );
        only(
            "same_as_source.same",
            "en",
            "de",
            &[("Open the file", "Open the file")],
        );
        clean(
            "en",
            "de",
            &[
                ("PDF", "PDF"),
                ("https://example.org", "https://example.org"),
            ],
        );
        only(
            "length.long",
            "en",
            "de",
            &[(
                "Open",
                "Öffnen Sie bitte jetzt sofort die ganze grosse Datei",
            )],
        );
        only(
            "tags.differ",
            "en",
            "de",
            &[("Open ⟦1⟧ now", "Jetzt öffnen")],
        );
    }

    #[test]
    fn placeholders_and_links() {
        clean(
            "en",
            "de",
            &[
                (
                    "Copy {count} of %1$s to ${dir}",
                    "Kopiere {count} von %1$s nach ${dir}",
                ),
                ("Save 50% discount", "50% sparen"),
                (
                    "See https://example.org/a, or mail me@example.org.",
                    "Siehe https://example.org/a oder schreibe an me@example.org.",
                ),
            ],
        );
        only(
            "placeholders.differ",
            "en",
            "de",
            &[
                ("Copy {count} now", "Kopiere {anzahl} jetzt"),
                ("Copy %s now", "Jetzt kopieren"),
                ("Copy %d of it", "Davon %s kopieren"),
                ("Copy %(name)s now", "Kopiere jetzt"),
                ("Hi {{ user }} there", "Hallo {{ nutzer }} dort"),
            ],
        );
        only(
            "links.differ",
            "en",
            "de",
            &[
                (
                    "See https://example.org/a1 here",
                    "Siehe https://example.org/b1 hier",
                ),
                ("Mail me@example.org now", "Schreibe mich@example.org jetzt"),
                ("See www.example.org here", "Siehe hier"),
            ],
        );
        let h = run(
            "en",
            "de",
            &[seg(1, "Copy {a} now", "Kopiere {b} jetzt")],
            &[],
        );
        assert_eq!(h[0].params, json!({ "missing": "{a}", "extra": "{b}" }));
        assert!(h[0].error);
    }

    #[test]
    fn consistency_terms_ignore_and_switches() {
        let term = Term {
            id: 1,
            src: "en".into(),
            tgt: "de".into(),
            source: "printer".into(),
            target: "Drucker".into(),
            note: String::new(),
            case_sensitive: false,
            updated: 0,
        };
        let segs = [
            seg(1, "Open the door", "Öffne die Tür"),
            seg(2, "Open the door", "Tür öffnen"),
            seg(3, "Open the  door", "Öffne die Tür"),
            seg(4, "The printer", "Das Gerät"),
        ];
        let h = run("en", "de", &segs, std::slice::from_ref(&term));
        let got: Vec<(i64, &str)> = h.iter().map(|h| (h.n, h.rule)).collect();
        assert_eq!(got, [(2, "inconsistent"), (4, "terms")]);
        assert_eq!(
            h[0].params,
            json!({ "other": "Öffne die Tür", "other_n": 1 })
        );
        assert_eq!(h[1].params["target"], "Drucker");
        let ignored = HashSet::from([h[0].key.clone()]);
        let off = vec!["terms".to_string()];
        let mut moved = segs.to_vec();
        for s in &mut moved {
            s.n += 5;
        }
        let h = check(&Input {
            segs: &moved,
            terms: &[term],
            src: "en",
            tgt: "de",
            off: &off,
            ignored: &ignored,
            bad_order: &[],
        });
        assert_eq!(h.len(), 1);
        assert!(h[0].ignored);
        assert_eq!(h[0].n, 7);
    }

    #[test]
    fn odd_input_does_not_panic() {
        for a in [
            "",
            "%",
            "{",
            "{{",
            "${",
            "%(",
            "1.",
            "1,,2",
            "@",
            "a@b",
            "www.",
            "٣٫٥",
            "⟦",
            "...",
            "a.m.",
            "99999999999999999999999999",
            "\u{301}1’’2",
        ] {
            for b in ["x", "%", "{}", "1.2.3.", "。", "3 pm", a] {
                for l in ["en", "de", "el", "ar", "ja", "tr"] {
                    run("en", l, &[seg(1, a, b)], &[]);
                    run(l, "de", &[seg(1, b, a)], &[]);
                }
            }
        }
    }
}
