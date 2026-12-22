use quick_xml::events::Event;
use quick_xml::Reader;

pub enum X<'a> {
    Open(&'a str, &'a Attrs),
    Close(&'a str),
    Text(&'a str),
}

#[derive(Default)]
pub struct Attrs(Vec<(String, String)>);

impl Attrs {
    pub fn get(&self, key: &str) -> Option<&str> {
        self.0
            .iter()
            .find(|(k, _)| k == key || k.rsplit(':').next() == Some(key))
            .map(|(_, v)| v.as_str())
    }
    pub fn exact(&self, key: &str) -> Option<&str> {
        self.0
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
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
    let mut attrs = Attrs::default();
    let mut buf = String::new();
    loop {
        match r.read_event() {
            Ok(Event::Start(e)) => {
                attrs.0.clear();
                for a in e.attributes().flatten() {
                    let v = a
                        .normalized_value(quick_xml::XmlVersion::Implicit1_0)
                        .map(|v| v.into_owned())
                        .unwrap_or_else(|_| a.value.to_string());
                    attrs.0.push((a.key.as_ref().to_string(), v));
                }
                let name = e.local_name();
                f(X::Open(name.as_ref(), &attrs));
            }
            Ok(Event::End(e)) => {
                let name = e.local_name();
                f(X::Close(name.as_ref()));
            }
            Ok(Event::Text(t)) => {
                buf.clear();
                buf.push_str(&t.xml10_content());
                f(X::Text(&buf));
            }
            Ok(Event::CData(t)) => {
                buf.clear();
                buf.push_str(&t.into_inner());
                f(X::Text(&buf));
            }
            Ok(Event::GeneralRef(g)) => {
                let c = if g.is_char_ref() {
                    g.resolve_char_ref().ok().flatten()
                } else {
                    entity(&g.into_inner())
                };
                if let Some(c) = c {
                    let mut tmp = [0u8; 4];
                    f(X::Text(c.encode_utf8(&mut tmp)));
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
            r#"<a:p x:k="1 &amp; 2"><a:t>Fish &amp; Chips &#228;</a:t><a:br/><![CDATA[<raw>]]></a:p>"#,
            |e| match e {
                X::Open(n, a) => out.push_str(&format!("[{n}{}]", a.get("k").unwrap_or(""))),
                X::Close(n) => out.push_str(&format!("[/{n}]")),
                X::Text(t) => out.push_str(t),
            },
        )
        .unwrap();
        assert_eq!(out, "[p1 & 2][t]Fish & Chips ä[/t][br][/br]<raw>[/p]");
    }
}
