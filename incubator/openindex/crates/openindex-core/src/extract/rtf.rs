use super::office::Pages;
use super::{Outcome, Problem};
use encoding_rs::Encoding;
use std::collections::HashMap;

const MAX_DEPTH: usize = 10_000;
const MAX_FONTS: usize = 10_000;
const MAX_PAGES: usize = 20_000;

#[derive(Clone, Copy, PartialEq)]
enum Dest {
    Body,
    Fonts,
    Info,
    Title,
    Skip,
}

#[derive(Clone, Copy)]
struct State {
    dest: Dest,
    uc: usize,
    enc: &'static Encoding,
    deleted: bool,
}

pub(super) fn codepage(n: i64) -> &'static Encoding {
    match n {
        874 => encoding_rs::WINDOWS_874,
        932 => encoding_rs::SHIFT_JIS,
        936 => encoding_rs::GBK,
        949 => encoding_rs::EUC_KR,
        950 => encoding_rs::BIG5,
        1250 => encoding_rs::WINDOWS_1250,
        1251 => encoding_rs::WINDOWS_1251,
        1253 => encoding_rs::WINDOWS_1253,
        1254 => encoding_rs::WINDOWS_1254,
        1255 => encoding_rs::WINDOWS_1255,
        1256 => encoding_rs::WINDOWS_1256,
        1257 => encoding_rs::WINDOWS_1257,
        1258 => encoding_rs::WINDOWS_1258,
        10000 => encoding_rs::MACINTOSH,
        65001 => encoding_rs::UTF_8,
        _ => encoding_rs::WINDOWS_1252,
    }
}

fn charset(n: i64) -> Option<i64> {
    Some(match n {
        77 => 10000,
        128 => 932,
        129 => 949,
        134 => 936,
        136 => 950,
        161 => 1253,
        162 => 1254,
        163 => 1258,
        177 => 1255,
        178 => 1256,
        186 => 1257,
        204 => 1251,
        222 => 874,
        238 => 1250,
        _ => return None,
    })
}

fn symbol(w: &str) -> Option<&'static str> {
    Some(match w {
        "tab" | "cell" | "nestcell" => "\t",
        "line" | "emspace" | "enspace" | "qmspace" => " ",
        "emdash" => "—",
        "endash" => "–",
        "bullet" => "•",
        "lquote" => "‘",
        "rquote" => "’",
        "ldblquote" => "“",
        "rdblquote" => "”",
        _ => return None,
    })
}

fn skipped(w: &str) -> bool {
    matches!(
        w,
        "colortbl"
            | "stylesheet"
            | "pict"
            | "nonshppict"
            | "header"
            | "headerl"
            | "headerr"
            | "headerf"
            | "footer"
            | "footerl"
            | "footerr"
            | "footerf"
            | "footnote"
            | "shprslt"
            | "sp"
            | "xe"
            | "tc"
    )
}

struct Rtf {
    pages: Pages,
    breaks: usize,
    cur: String,
    title: String,
    run: Vec<u8>,
    high: Option<u16>,
    s: State,
}

impl Rtf {
    fn push(&mut self, t: &str) {
        match self.s.dest {
            Dest::Body if !self.s.deleted => self.cur.push_str(t),
            Dest::Title => self.title.push_str(t),
            _ => {}
        }
    }
    fn flush(&mut self) {
        if self.high.take().is_some() {
            self.push("\u{FFFD}");
        }
        if !self.run.is_empty() {
            let run = std::mem::take(&mut self.run);
            if self.s.dest == Dest::Body || self.s.dest == Dest::Title {
                let t = self.s.enc.decode_without_bom_handling(&run).0;
                self.push(&t);
            }
        }
    }
    fn unit(&mut self, u: u16) {
        if !self.run.is_empty() {
            let high = self.high.take();
            self.flush();
            self.high = high;
        }
        let units = match self.high.take() {
            Some(h) => vec![h, u],
            None if (0xD800..0xDC00).contains(&u) => {
                self.high = Some(u);
                return;
            }
            None => vec![u],
        };
        let t = String::from_utf16_lossy(&units);
        self.push(&t);
    }
    fn paragraph(&mut self) {
        if self.s.dest == Dest::Body {
            let l = crate::text::clean(&self.cur);
            self.pages.line(&l, false);
            self.cur.clear();
        }
    }
}

pub fn extract(bytes: &[u8]) -> Outcome {
    let start = bytes
        .iter()
        .position(|b| !b.is_ascii_whitespace())
        .unwrap_or(0);
    let b = &bytes[start..];
    let b = b.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(b);
    if !b.starts_with(b"{\\rtf") {
        return Err(Problem::error("not an RTF file"));
    }
    let base = State {
        dest: Dest::Body,
        uc: 1,
        enc: encoding_rs::WINDOWS_1252,
        deleted: false,
    };
    let mut r = Rtf {
        pages: Pages::new(),
        breaks: 0,
        cur: String::new(),
        title: String::new(),
        run: Vec::new(),
        high: None,
        s: base,
    };
    let mut stack: Vec<State> = Vec::new();
    let mut fonts: HashMap<i64, &'static Encoding> = HashMap::new();
    let mut font = 0i64;
    let mut default = base.enc;
    let mut star = false;
    let mut skip = 0usize;
    let mut i = 0usize;
    while i < b.len() {
        let c = b[i];
        i += 1;
        match c {
            b'{' => {
                r.flush();
                skip = 0;
                star = false;
                if stack.len() >= MAX_DEPTH {
                    return Err(Problem::error("RTF groups are nested too deeply"));
                }
                stack.push(r.s);
            }
            b'}' => {
                r.flush();
                skip = 0;
                star = false;
                match stack.pop() {
                    Some(s) => r.s = s,
                    None => break,
                }
                if stack.is_empty() {
                    break;
                }
            }
            b'\r' | b'\n' => {}
            b'\\' => {
                let Some(&n) = b.get(i) else { break };
                if !n.is_ascii_alphabetic() {
                    i += 1;
                    if n == b'\'' {
                        let hex = b
                            .get(i..i + 2)
                            .and_then(|h| std::str::from_utf8(h).ok())
                            .and_then(|h| u8::from_str_radix(h, 16).ok());
                        if let Some(v) = hex {
                            i += 2;
                            if skip > 0 {
                                skip -= 1;
                            } else {
                                r.run.push(v);
                            }
                        }
                        continue;
                    }
                    if n == b'*' {
                        star = true;
                        continue;
                    }
                    if skip > 0 {
                        skip -= 1;
                        continue;
                    }
                    match n {
                        b'\\' | b'{' | b'}' => r.run.push(n),
                        b'~' => {
                            r.flush();
                            r.push(" ");
                        }
                        b'_' => {
                            r.flush();
                            r.push("-");
                        }
                        b'\r' | b'\n' => {
                            r.flush();
                            r.paragraph();
                        }
                        _ => {}
                    }
                    continue;
                }
                let from = i;
                while i < b.len() && i - from < 32 && b[i].is_ascii_alphabetic() {
                    i += 1;
                }
                let word = std::str::from_utf8(&b[from..i]).unwrap_or("");
                let num = i;
                if b.get(i) == Some(&b'-') && b.get(i + 1).is_some_and(u8::is_ascii_digit) {
                    i += 1;
                }
                while i < b.len() && i - num < 12 && b[i].is_ascii_digit() {
                    i += 1;
                }
                let param: Option<i64> = std::str::from_utf8(&b[num..i])
                    .ok()
                    .and_then(|s| s.parse().ok());
                if b.get(i) == Some(&b' ') {
                    i += 1;
                }
                if word == "bin" {
                    r.flush();
                    let n = usize::try_from(param.unwrap_or(0)).unwrap_or(0);
                    i = i.saturating_add(n).min(b.len());
                    continue;
                }
                if skip > 0 {
                    skip -= 1;
                    continue;
                }
                if word != "u" {
                    r.flush();
                }
                if std::mem::take(&mut star) && word != "shpinst" {
                    r.s.dest = Dest::Skip;
                    continue;
                }
                if r.s.dest == Dest::Skip {
                    continue;
                }
                match word {
                    "u" => {
                        r.unit(param.unwrap_or(0) as u16);
                        skip = r.s.uc;
                    }
                    "uc" => r.s.uc = param.unwrap_or(1).clamp(0, 16) as usize,
                    "ansicpg" => {
                        default = codepage(param.unwrap_or(1252));
                        r.s.enc = default;
                    }
                    "mac" => {
                        default = encoding_rs::MACINTOSH;
                        r.s.enc = default;
                    }
                    "fonttbl" => r.s.dest = Dest::Fonts,
                    "info" => r.s.dest = Dest::Info,
                    "title" if r.s.dest == Dest::Info => r.s.dest = Dest::Title,
                    "f" => {
                        font = param.unwrap_or(0);
                        if r.s.dest == Dest::Body {
                            r.s.enc = fonts.get(&font).copied().unwrap_or(default);
                        }
                    }
                    "fcharset" if r.s.dest == Dest::Fonts => {
                        if let Some(cp) = param.and_then(charset) {
                            if fonts.len() < MAX_FONTS {
                                fonts.insert(font, codepage(cp));
                            }
                        }
                    }
                    "deleted" => r.s.deleted = param != Some(0),
                    "plain" => {
                        r.s.deleted = false;
                        r.s.enc = default;
                    }
                    "par" | "sect" | "row" | "nestrow" => r.paragraph(),
                    "page" if r.s.dest == Dest::Body => {
                        r.paragraph();
                        if r.breaks < MAX_PAGES {
                            r.breaks += 1;
                            r.pages.page_break();
                        }
                    }
                    w if skipped(w) => r.s.dest = Dest::Skip,
                    w => {
                        if let Some(t) = symbol(w) {
                            r.push(t);
                        }
                    }
                }
            }
            _ => {
                if skip > 0 {
                    skip -= 1;
                } else {
                    if r.high.is_some() {
                        r.flush();
                    }
                    r.run.push(c);
                }
            }
        }
    }
    r.flush();
    r.s = base;
    r.paragraph();
    let title = crate::text::clean(&r.title).replace('\n', " ");
    Ok(r.pages.finish((!title.is_empty()).then_some(title)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(s: &[u8]) -> String {
        extract(s)
            .unwrap()
            .segments
            .into_iter()
            .map(|s| s.text)
            .collect::<Vec<_>>()
            .join("\u{c}")
    }

    #[test]
    fn text_unicode_code_pages_and_pages() {
        let e = extract(
            br"{\rtf1\ansi\ansicpg1252{\fonttbl{\f0\fswiss Arial;}{\f1\fcharset204 Arial Cyr;}}{\colortbl;\red0;}{\info{\title Miete \'fcber}{\author Nobody}}{\*\generator X;}\pard K\'fcndigung \u8364?5 \u-10179?\u-8704?\b fett\b0\par\f1 \'cf\'f0\'e8\page{\pict\wmetafile8 0102}Z\{2\}{\field{\*\fldinst HYPERLINK x}{\fldrslt Link}}}",
        )
        .unwrap();
        assert_eq!(e.title.as_deref(), Some("Miete über"));
        assert_eq!(e.segments.len(), 2);
        assert_eq!(e.segments[0].text, "Kündigung €5 😀fett\nПри");
        assert_eq!(e.segments[1].text, "Z{2}Link");
        assert_eq!(e.segments[1].base, 3);
    }

    #[test]
    fn binary_deleted_and_text_boxes() {
        assert_eq!(text(b"{\\rtf1 a\\bin5 }}}}}b\\par}"), "ab");
        assert_eq!(text(br"{\rtf1 a{\deleted gone}b}"), "ab");
        assert_eq!(
            text(br"{\rtf1 {\shp{\*\shpinst{\sp{\sn x}{\sv 1}}{\shptxt Box}}{\shprslt Box}}}"),
            "Box"
        );
    }

    #[test]
    fn broken_input_is_reported_not_fatal() {
        assert_eq!(extract(b"hello").unwrap_err().status, "error");
        assert_eq!(extract(b"").unwrap_err().status, "error");
        for s in [
            &b"{\\rtf1 a\\"[..],
            b"{\\rtf1 a\\'",
            b"{\\rtf1 a\\'z",
            b"{\\rtf1 a\\u",
            b"{\\rtf1 a\\bin99999999999 x",
            b"{\\rtf1 a\\bin-5 x",
            b"{\\rtf1 a}}}}",
            b"{\\rtf1 a\\u-10179",
        ] {
            assert!(text(s).starts_with('a'), "{s:?}");
        }
        let mut deep = b"{\\rtf1 ".to_vec();
        deep.extend(std::iter::repeat_n(b'{', 1_000_000));
        assert!(extract(&deep).unwrap_err().detail.contains("nested"));
    }
}
