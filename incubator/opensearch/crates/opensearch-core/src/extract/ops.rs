use std::borrow::Cow;

const MAX_ARGS: usize = 1 << 16;

#[derive(Debug, PartialEq)]
pub enum Arg<'a> {
    Num(f32),
    Name(Cow<'a, [u8]>),
    Str(Vec<u8>),
}

enum Token<'a> {
    Arg(Arg<'a>),
    Op(&'a [u8]),
    Skip,
}

fn white(c: u8) -> bool {
    matches!(c, 0 | b'\t' | b'\n' | 0x0C | b'\r' | b' ')
}

fn delimiter(c: u8) -> bool {
    matches!(
        c,
        b'(' | b')' | b'<' | b'>' | b'[' | b']' | b'{' | b'}' | b'/' | b'%'
    )
}

pub fn count_tokens(b: &[u8]) -> usize {
    let mut prev = b' ';
    let mut n = 0;
    for &c in b {
        n += usize::from(match c {
            b'[' | b'(' | b'/' => true,
            b'<' => prev != b'<',
            c if white(c) || delimiter(c) => false,
            _ => white(prev) || (delimiter(prev) && !matches!(prev, b'/' | b'(' | b'<')),
        });
        prev = c;
    }
    n
}

struct Lexer<'a> {
    b: &'a [u8],
    i: usize,
}

impl<'a> Lexer<'a> {
    fn regular(&mut self) -> &'a [u8] {
        let rest = &self.b[self.i..];
        let n = rest
            .iter()
            .position(|&c| white(c) || delimiter(c))
            .unwrap_or(rest.len());
        self.i += n;
        &rest[..n]
    }

    fn name(&mut self) -> Cow<'a, [u8]> {
        let raw = self.regular();
        if !raw.contains(&b'#') {
            return Cow::Borrowed(raw);
        }
        let mut out = Vec::new();
        let mut i = 0;
        while i < raw.len() {
            let hex = raw
                .get(i + 1..i + 3)
                .filter(|_| raw[i] == b'#')
                .and_then(|h| std::str::from_utf8(h).ok())
                .and_then(|h| u8::from_str_radix(h, 16).ok());
            out.push(hex.unwrap_or(raw[i]));
            i += if hex.is_some() { 3 } else { 1 };
        }
        Cow::Owned(out)
    }

    fn literal(&mut self) -> Vec<u8> {
        let mut out = Vec::new();
        let mut depth = 1u32;
        while let Some(&c) = self.b.get(self.i) {
            self.i += 1;
            match c {
                b'(' => depth += 1,
                b')' => {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
                b'\\' => {
                    let Some(&e) = self.b.get(self.i) else {
                        break;
                    };
                    self.i += 1;
                    match e {
                        b'n' => out.push(b'\n'),
                        b'r' => out.push(b'\r'),
                        b't' => out.push(b'\t'),
                        b'b' => out.push(8),
                        b'f' => out.push(12),
                        b'\r' => self.i += usize::from(self.b.get(self.i) == Some(&b'\n')),
                        b'\n' => {}
                        b'0'..=b'7' => {
                            let mut v = u32::from(e - b'0');
                            for _ in 0..2 {
                                match self.b.get(self.i) {
                                    Some(d @ b'0'..=b'7') => v = v * 8 + u32::from(d - b'0'),
                                    _ => break,
                                }
                                self.i += 1;
                            }
                            out.push(v as u8);
                        }
                        e => out.push(e),
                    }
                    continue;
                }
                _ => {}
            }
            out.push(c);
        }
        out
    }

    fn hex(&mut self) -> Vec<u8> {
        let rest = &self.b[self.i..];
        let n = rest.iter().position(|&c| c == b'>').unwrap_or(rest.len());
        self.i += n + 1;
        let mut digits: Vec<u8> = rest[..n]
            .iter()
            .filter_map(|&c| (c as char).to_digit(16).map(|d| d as u8))
            .collect();
        if digits.len() % 2 == 1 {
            digits.push(0);
        }
        let pairs = digits.as_chunks::<2>().0.iter();
        pairs.map(|p| p[0] << 4 | p[1]).collect()
    }

    fn skip_image(&mut self) {
        let end = self.b[self.i..]
            .windows(4)
            .position(|w| white(w[0]) && &w[1..3] == b"EI" && white(w[3]));
        self.i = end.map_or(self.b.len(), |n| self.i + n + 3);
    }

    fn next(&mut self) -> Option<Token<'a>> {
        let c = *self.b.get(self.i)?;
        if !delimiter(c) && !white(c) {
            let word = self.regular();
            if matches!(c, b'0'..=b'9' | b'+' | b'-' | b'.') {
                let n = std::str::from_utf8(word).ok().and_then(|s| s.parse().ok());
                return Some(Token::Arg(Arg::Num(n.unwrap_or(0.0))));
            }
            if word == b"ID" {
                self.skip_image();
            }
            return Some(Token::Op(word));
        }
        self.i += 1;
        Some(match c {
            b'(' => Token::Arg(Arg::Str(self.literal())),
            b'/' => Token::Arg(Arg::Name(self.name())),
            b'<' if self.b.get(self.i) == Some(&b'<') => {
                self.i += 1;
                Token::Skip
            }
            b'<' => Token::Arg(Arg::Str(self.hex())),
            b'%' => {
                let line = self.b[self.i..].iter();
                self.i += line.take_while(|c| !matches!(c, b'\r' | b'\n')).count();
                Token::Skip
            }
            _ => Token::Skip,
        })
    }
}

pub fn each_op<'a>(b: &'a [u8], mut f: impl FnMut(&[u8], &[Arg<'a>]) -> bool) {
    let mut lexer = Lexer { b, i: 0 };
    let mut args = Vec::new();
    while let Some(t) = lexer.next() {
        match t {
            Token::Arg(a) if args.len() < MAX_ARGS => args.push(a),
            Token::Op(op) => {
                if !f(op, &args) {
                    return;
                }
                args.clear();
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_operators_and_operands() {
        let src = br"/F#31 -1.5 Tf % note
            [(a\(b\)(c)\101\
) -250 <4 14>] TJ BI /W 1 ID x(EI)y EI /P <</M 1>> BDC (open";
        let mut out = Vec::new();
        each_op(src, |op, args| {
            out.push(format!("{} {args:?}", String::from_utf8_lossy(op)));
            true
        });
        assert_eq!(out.len(), 5, "{out:?}");
        assert!(out[0].starts_with("Tf [Name([70, 49]), Num(-1.5)]"));
        assert_eq!(
            out[1],
            format!(
                "TJ [Str({:?}), Num(-250.0), Str([65, 64])]",
                b"a(b)(c)A".to_vec()
            )
        );
        assert!(out[4].starts_with("BDC "));
        assert_eq!(count_tokens(b"[1 22 /A(b)]<</C 3>>"), 8);
    }
}
