use crate::extract::Segment;

pub const SIZE: usize = 900;
pub const OVERLAP: usize = 150;

#[derive(Debug, Clone, PartialEq)]
pub struct Chunk {
    pub seg: u32,
    pub start: usize,
    pub end: usize,
}

fn floor(s: &str, mut i: usize) -> usize {
    i = i.min(s.len());
    while !s.is_char_boundary(i) {
        i -= 1;
    }
    i
}

fn cut(s: &str, start: usize, end: usize) -> usize {
    if end >= s.len() {
        return s.len();
    }
    let lo = floor(s, start + (end - start) / 2);
    let window = &s[lo..end];
    for pat in ["\n\n", ".\n", ". ", "\n", "; ", ", ", " "] {
        if let Some(p) = window.rfind(pat) {
            return lo + p + pat.len();
        }
    }
    end
}

fn ceil(s: &str, mut i: usize) -> usize {
    i = i.min(s.len());
    while !s.is_char_boundary(i) {
        i += 1;
    }
    i
}

pub fn split(segments: &[Segment], size: usize, overlap: usize) -> Vec<Chunk> {
    let mut out = Vec::new();
    for seg in segments {
        let s = seg.text.as_str();
        let mut start = 0usize;
        while start < s.len() {
            let mut end = cut(s, start, floor(s, start + size));
            if end <= start {
                end = ceil(s, start + 1);
            }
            if s[start..end].chars().any(char::is_alphanumeric) {
                out.push(Chunk {
                    seg: seg.n,
                    start,
                    end,
                });
            }
            if end >= s.len() {
                break;
            }
            let mut next = ceil(s, end.saturating_sub(overlap).max(start + 1));
            if let Some(sp) = s[next..end].find(char::is_whitespace) {
                next = ceil(s, next + sp + 1);
            }
            start = next;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::extract::{SegKind, Segment};

    fn seg(text: &str) -> Segment {
        Segment {
            kind: SegKind::Page,
            n: 4,
            label: "4".into(),
            text: text.into(),
            unit: None,
            base: 1,
        }
    }

    #[test]
    fn short_segment_is_one_chunk() {
        let c = split(&[seg("Hello world.")], 100, 20);
        assert_eq!(
            c,
            vec![Chunk {
                seg: 4,
                start: 0,
                end: 12
            }]
        );
    }

    #[test]
    fn long_segment_overlaps_and_covers_everything() {
        let text: String = (0..200)
            .map(|i| format!("Satz Nummer {i} über Ölpreise. "))
            .collect();
        let s = seg(&text);
        let c = split(std::slice::from_ref(&s), 300, 60);
        assert!(c.len() > 10);
        assert_eq!(c[0].start, 0);
        assert_eq!(c.last().unwrap().end, text.len());
        for w in c.windows(2) {
            assert!(w[1].start < w[0].end, "overlap");
            assert!(w[1].start > w[0].start);
            assert!(w[0].end - w[0].start <= 300);
        }
        for ch in &c {
            assert!(text.is_char_boundary(ch.start) && text.is_char_boundary(ch.end));
        }
    }

    #[test]
    fn whitespace_only_is_skipped() {
        assert!(split(&[seg("   \n  ")], 100, 10).is_empty());
    }
}
