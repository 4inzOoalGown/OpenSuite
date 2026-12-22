use crate::{paths, Error, Result};
use serde::Serialize;

pub const TEXT_MAX: usize = 64 * 1024;
const LINK_MAX: usize = 2000;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Link {
    pub url: String,
    pub host: String,
    pub idn: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct TextView {
    pub shown: String,
    pub clean: String,
    pub hidden: usize,
    pub size: usize,
    pub link: Option<Link>,
}

fn hidden(c: char) -> bool {
    (c.is_control() && c != '\n' && c != '\t')
        || paths::bidi(c)
        || matches!(c,
            '\u{061C}' | '\u{200B}' | '\u{2028}' | '\u{2029}' | '\u{FEFF}'
            | '\u{2060}'..='\u{206F}' | '\u{FFF9}'..='\u{FFFB}' | '\u{E0000}'..='\u{E007F}')
}

pub fn check(text: &str) -> Result<()> {
    if text.trim().is_empty() {
        return Err(Error::new("nothing_to_send", "nothing to send"));
    }
    if text.len() > TEXT_MAX {
        return Err(Error::new(
            "text_too_long",
            format!("the text has {} bytes, at most {TEXT_MAX}", text.len()),
        )
        .with("size", text.len() as u64)
        .with("max", TEXT_MAX as u64));
    }
    Ok(())
}

pub fn link(text: &str) -> Option<Link> {
    let t = text.trim();
    let lower = t.get(..8).unwrap_or(t).to_ascii_lowercase();
    if !(lower.starts_with("http://") || lower.starts_with("https://"))
        || t.chars().any(|c| c.is_whitespace() || hidden(c))
    {
        return None;
    }
    let u = url::Url::parse(t).ok()?;
    let host = u.host_str().filter(|h| !h.is_empty())?.to_string();
    if !matches!(u.scheme(), "http" | "https") || u.as_str().len() > LINK_MAX {
        return None;
    }
    Some(Link {
        idn: host.split('.').any(|l| l.starts_with("xn--")),
        url: u.to_string(),
        host,
    })
}

pub fn view(text: &str) -> TextView {
    let norm = text.replace("\r\n", "\n");
    let mut shown = String::with_capacity(norm.len());
    let mut clean = String::with_capacity(norm.len());
    let mut n = 0;
    for c in norm.chars() {
        if hidden(c) {
            shown.push_str(&format!("[U+{:04X}]", c as u32));
            n += 1;
        } else {
            shown.push(c);
            clean.push(c);
        }
    }
    TextView {
        shown,
        clean,
        hidden: n,
        size: text.len(),
        link: link(text),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidden_characters_are_visible_and_not_copied() {
        let v = view("a\u{202E}txt.exe\r\nb\tc\u{1b}[31m\u{0}\u{85}\u{2066}\u{200F}\u{E0041}\r");
        assert_eq!(
            v.shown,
            "a[U+202E]txt.exe\nb\tc[U+001B][31m[U+0000][U+0085][U+2066][U+200F][U+E0041][U+000D]"
        );
        assert_eq!(v.clean, "atxt.exe\nb\tc[31m");
        assert_eq!(v.hidden, 8);
        assert_eq!(v.link, None);
        let html = "<img src=x onerror=alert(1)>";
        assert_eq!(view(html).shown, html);
        let plain = "Grüezi 👨‍👩‍👧 שלום";
        assert_eq!(view(plain).shown, plain);
        assert_eq!(view(plain).hidden, 0);
    }

    #[test]
    fn only_a_single_web_address_is_a_link() {
        let l = link(" https://example.org/a?b=c#d\n").unwrap();
        assert_eq!(l.url, "https://example.org/a?b=c#d");
        assert_eq!(l.host, "example.org");
        assert!(!l.idn);
        for t in [
            "javascript:alert(1)",
            "file:///etc/passwd",
            "ftp://example.org/",
            "data:text/html,x",
            "https:example.org",
            "https://",
            "http:///",
            "see https://example.org",
            "https://a.org https://b.org",
            "https://exa\u{202E}mple.org",
            "https://exa\tmple.org",
            "example.org",
            "ü",
            "",
        ] {
            assert_eq!(link(t), None, "{t}");
        }
        assert_eq!(
            link(&format!("https://example.org/{}", "a".repeat(3000))),
            None
        );
    }

    #[test]
    fn the_real_host_is_shown() {
        let host = |t: &str| link(t).unwrap().host;
        assert_eq!(
            host("https://bank.example@evil.example/login"),
            "evil.example"
        );
        assert_eq!(host("https://good.example\\@evil.example/"), "good.example");
        assert_eq!(host("http://2130706433/"), "127.0.0.1");
        assert_eq!(host("HTTPS://EXAMPLE.org:8443/"), "example.org");
        let l = link("https://аpple.example/ä").unwrap();
        assert_eq!(l.host, "xn--pple-43d.example");
        assert!(l.idn && l.url.is_ascii());
        assert_eq!(host("https://zürich.example/"), "xn--zrich-kva.example");
    }

    #[test]
    fn length_limits() {
        assert!(check(&"x".repeat(TEXT_MAX)).is_ok());
        assert_eq!(
            check(&"x".repeat(TEXT_MAX + 1)).unwrap_err().code,
            "text_too_long"
        );
        assert_eq!(check(" \n").unwrap_err().code, "nothing_to_send");
    }
}
