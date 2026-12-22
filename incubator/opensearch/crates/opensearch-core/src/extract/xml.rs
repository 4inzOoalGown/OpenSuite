use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;

pub enum X<'a> {
    Open(&'a str, Attrs<'a>),
    Close(&'a str),
    Text(&'a str),
}

#[derive(Clone, Copy)]
pub struct Attrs<'a>(&'a BytesStart<'a>);

impl Attrs<'_> {
    fn find(&self, ok: impl Fn(&str) -> bool) -> Option<String> {
        let a = self
            .0
            .attributes()
            .with_checks(false)
            .flatten()
            .find(|a| ok(a.key.as_ref()))?;
        Some(
            a.normalized_value(quick_xml::XmlVersion::Implicit1_0)
                .map(|v| v.into_owned())
                .unwrap_or_else(|_| a.value.to_string()),
        )
    }
    pub fn get(&self, key: &str) -> Option<String> {
        self.find(|k| k.rsplit(':').next() == Some(key))
    }
    pub fn prefixed(&self, key: &str) -> Option<String> {
        self.find(|k| k.split_once(':').is_some_and(|(_, name)| name == key))
    }
}

fn entity(name: &str) -> Option<char> {
    Some(match name {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        _ => return None,
    })
}

pub fn walk(src: &str, mut f: impl FnMut(X<'_>)) -> Result<(), String> {
    let mut r = Reader::from_str(src);
    r.config_mut().expand_empty_elements = true;
    r.config_mut().check_end_names = false;
    loop {
        match r.read_event() {
            Ok(Event::Start(e)) => f(X::Open(e.local_name().as_ref(), Attrs(&e))),
            Ok(Event::End(e)) => f(X::Close(e.local_name().as_ref())),
            Ok(Event::Text(t)) => f(X::Text(&t.xml10_content())),
            Ok(Event::CData(t)) => f(X::Text(&t.into_inner())),
            Ok(Event::GeneralRef(g)) => {
                let c = if g.is_char_ref() {
                    g.resolve_char_ref().ok().flatten()
                } else {
                    entity(&g.into_inner())
                };
                if let Some(c) = c {
                    f(X::Text(c.encode_utf8(&mut [0u8; 4])));
                }
            }
            Ok(Event::Eof) => return Ok(()),
            Ok(_) => {}
            Err(e) => return Err(format!("XML error at byte {}: {e}", r.error_position())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn walks_text_refs_and_empty_elements() {
        let mut out = String::new();
        walk(
            r#"<a:p id="9" x:id="1 &amp; 2"><a:t>Fish &amp; Chips &#228;</a:t><a:br/><![CDATA[<raw>]]></a:p>"#,
            |e| match e {
                X::Open(n, a) => {
                    out.push_str(&format!("[{n}{}]", a.prefixed("id").unwrap_or_default()))
                }
                X::Close(n) => out.push_str(&format!("[/{n}]")),
                X::Text(t) => out.push_str(t),
            },
        )
        .unwrap();
        assert_eq!(out, "[p1 & 2][t]Fish & Chips ä[/t][br][/br]<raw>[/p]");
    }

    #[test]
    fn deep_nesting_does_not_recurse() {
        let src = "<a>".repeat(200_000);
        let mut n = 0;
        walk(&src, |_| n += 1).unwrap();
        assert_eq!(n, 200_000);
    }
}
