use std::fmt;

#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    Str(String),
    Obj(Vec<(String, Node)>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct ParseError {
    pub line: usize,
    pub message: String,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}

impl Node {
    pub fn get(&self, key: &str) -> Option<&Node> {
        match self {
            Node::Obj(items) => items
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(key))
                .map(|(_, v)| v),
            Node::Str(_) => None,
        }
    }
    pub fn str(&self, key: &str) -> Option<&str> {
        match self.get(key)? {
            Node::Str(s) => Some(s),
            Node::Obj(_) => None,
        }
    }
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Node::Str(s) => Some(s),
            Node::Obj(_) => None,
        }
    }
    pub fn entries(&self) -> &[(String, Node)] {
        match self {
            Node::Obj(items) => items,
            Node::Str(_) => &[],
        }
    }
}

#[derive(Debug, PartialEq)]
enum Tok {
    Text(String),
    Open,
    Close,
}

struct Lexer<'a> {
    s: &'a [u8],
    i: usize,
    line: usize,
}

impl<'a> Lexer<'a> {
    fn err(&self, m: impl Into<String>) -> ParseError {
        ParseError {
            line: self.line,
            message: m.into(),
        }
    }

    fn next(&mut self) -> Result<Option<Tok>, ParseError> {
        loop {
            while self.i < self.s.len() && self.s[self.i].is_ascii_whitespace() {
                if self.s[self.i] == b'\n' {
                    self.line += 1;
                }
                self.i += 1;
            }
            if self.s[self.i..].starts_with(b"//") {
                while self.i < self.s.len() && self.s[self.i] != b'\n' {
                    self.i += 1;
                }
                continue;
            }
            if self.i < self.s.len() && self.s[self.i] == b'[' {
                while self.i < self.s.len() && self.s[self.i] != b']' && self.s[self.i] != b'\n' {
                    self.i += 1;
                }
                if self.i < self.s.len() && self.s[self.i] == b']' {
                    self.i += 1;
                }
                continue;
            }
            break;
        }
        let Some(&c) = self.s.get(self.i) else {
            return Ok(None);
        };
        match c {
            b'{' => {
                self.i += 1;
                Ok(Some(Tok::Open))
            }
            b'}' => {
                self.i += 1;
                Ok(Some(Tok::Close))
            }
            b'"' => {
                self.i += 1;
                let mut out = Vec::new();
                loop {
                    let Some(&c) = self.s.get(self.i) else {
                        return Err(self.err("unterminated string"));
                    };
                    self.i += 1;
                    match c {
                        b'"' => break,
                        b'\\' => {
                            let Some(&e) = self.s.get(self.i) else {
                                return Err(self.err("unterminated string"));
                            };
                            self.i += 1;
                            match e {
                                b'n' => out.push(b'\n'),
                                b't' => out.push(b'\t'),
                                b'\\' => out.push(b'\\'),
                                b'"' => out.push(b'"'),
                                other => {
                                    out.push(b'\\');
                                    out.push(other);
                                }
                            }
                        }
                        b'\n' => {
                            self.line += 1;
                            out.push(c);
                        }
                        _ => out.push(c),
                    }
                }
                Ok(Some(Tok::Text(String::from_utf8_lossy(&out).into_owned())))
            }
            _ => {
                let start = self.i;
                while self.i < self.s.len() {
                    let c = self.s[self.i];
                    if c.is_ascii_whitespace() || c == b'{' || c == b'}' || c == b'"' {
                        break;
                    }
                    self.i += 1;
                }
                Ok(Some(Tok::Text(
                    String::from_utf8_lossy(&self.s[start..self.i]).into_owned(),
                )))
            }
        }
    }
}

const MAX_DEPTH: usize = 64;

fn parse_obj(lx: &mut Lexer, depth: usize, top: bool) -> Result<Node, ParseError> {
    if depth > MAX_DEPTH {
        return Err(lx.err("nesting too deep"));
    }
    let mut items = Vec::new();
    loop {
        let key = match lx.next()? {
            None if top => break,
            None => return Err(lx.err("missing }")),
            Some(Tok::Close) if !top => break,
            Some(Tok::Close) => return Err(lx.err("unexpected }")),
            Some(Tok::Open) => return Err(lx.err("unexpected { without a key")),
            Some(Tok::Text(k)) => k,
        };
        match lx.next()? {
            Some(Tok::Text(v)) => items.push((key, Node::Str(v))),
            Some(Tok::Open) => items.push((key, parse_obj(lx, depth + 1, false)?)),
            Some(Tok::Close) | None => {
                return Err(lx.err(format!("key {key} has no value")));
            }
        }
    }
    Ok(Node::Obj(items))
}

pub fn parse(text: &str) -> Result<Node, ParseError> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut lx = Lexer {
        s: text.as_bytes(),
        i: 0,
        line: 1,
    };
    parse_obj(&mut lx, 0, true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nested_quoted_and_escaped() {
        let n = parse(
            "\"libraryfolders\"\n{\n\t\"0\"\n\t{\n\t\t\"path\"\t\t\"C:\\\\Program Files (x86)\\\\Steam\"\n\t\t\"apps\" { \"10\" \"123\" }\n\t}\n}\n",
        )
        .unwrap();
        let lf = n.get("LibraryFolders").unwrap();
        assert_eq!(
            lf.get("0").unwrap().str("path"),
            Some("C:\\Program Files (x86)\\Steam")
        );
        assert_eq!(
            lf.get("0").unwrap().get("apps").unwrap().str("10"),
            Some("123")
        );
    }

    #[test]
    fn comments_unquoted_and_conditionals() {
        let n = parse("// header\nAppState { appid 70 name \"Half-Life\" [$WIN32] flag \"a b\" }")
            .unwrap();
        let a = n.get("appstate").unwrap();
        assert_eq!(a.str("appid"), Some("70"));
        assert_eq!(a.str("flag"), Some("a b"));
    }

    #[test]
    fn errors_have_line_numbers() {
        let e = parse("\"a\"\n{\n\"b\" \"c\"\n").unwrap_err();
        assert_eq!(e.line, 4);
        assert!(e.message.contains("missing }"));
        assert!(parse("\"a\" \"unterminated").is_err());
        assert!(parse("}").is_err());
        assert!(parse("\"k\"").is_err());
        let deep = "a {".repeat(100);
        assert!(parse(&deep).unwrap_err().message.contains("deep"));
    }
}
