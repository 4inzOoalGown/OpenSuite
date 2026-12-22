use super::office::{need, open, part_within, title_from, xml_err};
use super::xml::{walk, X};
use super::{html, Extracted, Outcome, Problem, SegKind, Segment, Unit};
use std::collections::{HashMap, HashSet};

const MAX_BOOK: u64 = 256 * 1024 * 1024;
const MAX_CHAPTERS: usize = 10_000;

fn percent(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = (b[i] == b'%')
            .then(|| b.get(i + 1..i + 3))
            .flatten()
            .and_then(|h| std::str::from_utf8(h).ok())
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        match hex {
            Some(v) => {
                out.push(v);
                i += 3;
            }
            None => {
                out.push(b[i]);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub(super) fn resolve(file: &str, target: &str) -> String {
    let target = target.split('#').next().unwrap_or("");
    let mut at: Vec<&str> = if target.starts_with('/') {
        Vec::new()
    } else {
        file.split('/').collect()
    };
    at.pop();
    for p in target.split('/') {
        match p {
            "" | "." => {}
            ".." => {
                at.pop();
            }
            p => at.push(p),
        }
    }
    at.join("/")
}

pub fn extract(bytes: &[u8]) -> Outcome {
    let mut z = open(bytes)?;
    let mut left = MAX_BOOK;
    let container = need(&mut z, "META-INF/container.xml")?;
    let mut opf = None;
    walk(&container, |e| {
        if let X::Open("rootfile", a) = e {
            if opf.is_none() {
                opf = a.exact("full-path").map(percent);
            }
        }
    })
    .map_err(xml_err("META-INF/container.xml"))?;
    let opf = opf.ok_or_else(|| Problem::error("the book has no content list"))?;
    let mut locked: HashSet<String> = HashSet::new();
    if let Some(x) = part_within(&mut z, "META-INF/encryption.xml", &mut left)? {
        walk(&x, |e| {
            if let X::Open("CipherReference", a) = e {
                if let Some(u) = a.exact("URI") {
                    locked.insert(percent(u));
                }
            }
        })
        .map_err(xml_err("META-INF/encryption.xml"))?;
    }
    if locked.contains(&opf) {
        return Err(encrypted());
    }
    let pkg = need(&mut z, &opf)?;
    let mut items: HashMap<String, String> = HashMap::new();
    let mut spine: Vec<String> = Vec::new();
    walk(&pkg, |e| match e {
        X::Open("item", a) => {
            let ty = a.exact("media-type").unwrap_or("");
            if let (Some(id), Some(h)) = (a.exact("id"), a.exact("href")) {
                if ty.contains("html") {
                    items.insert(id.to_string(), resolve(&opf, &percent(h)));
                }
            }
        }
        X::Open("itemref", a) => {
            if let Some(id) = a.exact("idref") {
                spine.push(id.to_string());
            }
        }
        _ => {}
    })
    .map_err(xml_err(&opf))?;
    let title = title_from(Some(pkg));
    let mut seen = HashSet::new();
    let mut segs: Vec<Segment> = Vec::new();
    let mut n = 0u32;
    let mut empty_pages = 0u32;
    for id in spine {
        let Some(path) = items.get(&id) else { continue };
        if !seen.insert(path.clone()) {
            continue;
        }
        if locked.contains(path) {
            return Err(encrypted());
        }
        if seen.len() > MAX_CHAPTERS {
            return Err(Problem::new(
                "too_large",
                format!("more than {MAX_CHAPTERS} chapters"),
            ));
        }
        let Some(x) = part_within(&mut z, path, &mut left)? else {
            continue;
        };
        n += 1;
        let (_, text) = html::to_text(&x);
        let text = crate::text::clean(&text)
            .lines()
            .filter(|l| !l.trim().is_empty())
            .collect::<Vec<_>>()
            .join("\n");
        if text.is_empty() {
            empty_pages += 1;
        }
        segs.push(Segment {
            kind: SegKind::Chapter,
            n,
            label: n.to_string(),
            text,
            unit: Some(Unit::Paragraph),
            base: 1,
        });
    }
    Ok(Extracted {
        title,
        segments: segs,
        pages: n,
        empty_pages,
        note: None,
    })
}

fn encrypted() -> Problem {
    Problem::new("encrypted", "the book is copy protected (DRM)")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_stay_inside_the_book() {
        assert_eq!(
            resolve("OEBPS/content.opf", "text/c1.xhtml#a"),
            "OEBPS/text/c1.xhtml"
        );
        assert_eq!(resolve("OEBPS/content.opf", "../c1.xhtml"), "c1.xhtml");
        assert_eq!(resolve("a.opf", "../../../etc/passwd"), "etc/passwd");
        assert_eq!(resolve("a/b.opf", "/x/y.html"), "x/y.html");
        assert_eq!(percent("a%20b%2"), "a b%2");
    }
}
