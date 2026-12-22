use std::fmt;

pub const MAX_DEPTH: usize = 16;
pub const MAX_STRING: usize = 32 << 10;
pub const MAX_ITEMS: usize = 200_000;

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Obj(Vec<(String, Value)>),
    Str(String),
    Int(i32),
    Other,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ParseError {
    pub offset: usize,
    pub message: String,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "byte {}: {}", self.offset, self.message)
    }
}

impl Value {
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.entries()
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .map(|(_, v)| v)
    }
    pub fn str(&self, key: &str) -> Option<&str> {
        match self.get(key)? {
            Value::Str(s) => Some(s),
            _ => None,
        }
    }
    pub fn int(&self, key: &str) -> Option<i32> {
        match self.get(key)? {
            Value::Int(i) => Some(*i),
            _ => None,
        }
    }
    pub fn entries(&self) -> &[(String, Value)] {
        match self {
            Value::Obj(items) => items,
            _ => &[],
        }
    }
}

struct Reader<'a> {
    s: &'a [u8],
    i: usize,
    items: usize,
}

impl Reader<'_> {
    fn err(&self, m: impl Into<String>) -> ParseError {
        ParseError {
            offset: self.i,
            message: m.into(),
        }
    }

    fn bytes(&mut self, n: usize) -> Result<&[u8], ParseError> {
        let Some(b) = self.s.get(self.i..self.i.saturating_add(n)) else {
            return Err(self.err("unexpected end of file"));
        };
        self.i += n;
        Ok(b)
    }

    fn text(&mut self) -> Result<String, ParseError> {
        let rest = &self.s[self.i..];
        match rest.iter().take(MAX_STRING + 1).position(|b| *b == 0) {
            Some(n) => {
                let t = String::from_utf8_lossy(&rest[..n]).into_owned();
                self.i += n + 1;
                Ok(t)
            }
            None if rest.len() > MAX_STRING => Err(self.err("string too long")),
            None => Err(self.err("unterminated string")),
        }
    }

    fn obj(&mut self, depth: usize) -> Result<Value, ParseError> {
        if depth > MAX_DEPTH {
            return Err(self.err("nesting too deep"));
        }
        let mut items = Vec::new();
        loop {
            if depth == 0 && self.i == self.s.len() {
                break;
            }
            let kind = self.bytes(1)?[0];
            if matches!(kind, 0x08 | 0x0b) {
                break;
            }
            self.items += 1;
            if self.items > MAX_ITEMS {
                return Err(self.err("too many values"));
            }
            if !matches!(kind, 0x00..=0x04 | 0x06 | 0x07 | 0x0a) {
                self.i -= 1;
                return Err(self.err(format!("unknown value type 0x{kind:02x}")));
            }
            let key = self.text()?;
            let v = match kind {
                0x00 => self.obj(depth + 1)?,
                0x01 => Value::Str(self.text()?),
                0x02 => {
                    let b = self.bytes(4)?;
                    Value::Int(i32::from_le_bytes([b[0], b[1], b[2], b[3]]))
                }
                0x07 | 0x0a => {
                    self.bytes(8)?;
                    Value::Other
                }
                _ => {
                    self.bytes(4)?;
                    Value::Other
                }
            };
            items.push((key, v));
        }
        Ok(Value::Obj(items))
    }
}

pub fn parse(bytes: &[u8]) -> Result<Value, ParseError> {
    let mut r = Reader {
        s: bytes,
        i: 0,
        items: 0,
    };
    r.obj(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_and_case_insensitive_keys() {
        let v = parse(
            b"\0Top\0\x01Name\0a b\0\x02Id\0\xff\xff\xff\xff\x07big\0\x01\0\0\0\0\0\0\0\x03f\0\0\0\0\0\x01bad\0\xff\0\x08\x08",
        )
        .unwrap();
        let t = v.get("top").unwrap();
        assert_eq!(t.str("NAME"), Some("a b"));
        assert_eq!(t.int("id"), Some(-1));
        assert_eq!(t.get("big"), Some(&Value::Other));
        assert_eq!(t.str("bad"), Some("\u{fffd}"));
        assert_eq!(t.str("id"), None);
        assert_eq!(t.int("missing"), None);
    }

    #[test]
    fn limits() {
        let e = |b: &[u8]| parse(b).unwrap_err();
        assert!(e(&b"\0a\0".repeat(MAX_DEPTH + 1)).message.contains("deep"));
        let mut long = b"\x01k\0".to_vec();
        long.extend(vec![b'x'; MAX_STRING + 1]);
        long.push(0);
        assert!(e(&long).message.contains("too long"));
        assert!(e(&b"\x01\0\0".repeat(MAX_ITEMS + 1))
            .message
            .contains("too many"));
        let t = e(b"\0a\0\x63x\0");
        assert_eq!(
            (t.offset, t.message.as_str()),
            (3, "unknown value type 0x63")
        );
    }

    #[test]
    fn every_truncation_and_byte_change_returns() {
        let good = b"\0shortcuts\0\x000\0\x02appid\0\x01\x02\x03\x84\x01AppName\0Game\0\0tags\0\x08\x08\x08\x08";
        assert!(parse(good).is_ok());
        for n in 1..good.len() - 1 {
            assert!(parse(&good[..n]).is_err(), "{n}");
        }
        let mut b = good.to_vec();
        for i in 0..b.len() {
            for x in 0..=255u8 {
                let old = std::mem::replace(&mut b[i], x);
                let _ = parse(&b);
                b[i] = old;
            }
        }
    }
}
