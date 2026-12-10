use std::collections::HashMap;
use std::fmt;

#[derive(Debug, Clone, PartialEq)]
pub enum V {
    Null,
    Derived,
    Int(i64),
    Real(f64),
    Str(String),
    Enum(String),
    Ref(u64),
    Bin(String),
    List(Vec<V>),
    Typed(String, Vec<V>),
}

impl V {
    pub fn as_ref(&self) -> Option<u64> {
        match self {
            V::Ref(r) => Some(*r),
            _ => None,
        }
    }
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            V::Int(i) => Some(*i as f64),
            V::Real(r) => Some(*r),
            V::Typed(_, a) if a.len() == 1 => a[0].as_f64(),
            _ => None,
        }
    }
    pub fn as_i64(&self) -> Option<i64> {
        match self {
            V::Int(i) => Some(*i),
            V::Real(r) if r.fract() == 0.0 => Some(*r as i64),
            V::Typed(_, a) if a.len() == 1 => a[0].as_i64(),
            _ => None,
        }
    }
    pub fn as_str(&self) -> Option<&str> {
        match self {
            V::Str(s) => Some(s),
            V::Typed(_, a) if a.len() == 1 => a[0].as_str(),
            _ => None,
        }
    }
    pub fn as_enum(&self) -> Option<&str> {
        match self {
            V::Enum(s) => Some(s),
            _ => None,
        }
    }
    pub fn as_list(&self) -> &[V] {
        match self {
            V::List(l) => l,
            _ => &[],
        }
    }
    pub fn is_null(&self) -> bool {
        matches!(self, V::Null | V::Derived)
    }
    pub fn refs(&self) -> Vec<u64> {
        self.as_list().iter().filter_map(V::as_ref).collect()
    }
    pub fn f64s(&self) -> Vec<f64> {
        self.as_list().iter().filter_map(V::as_f64).collect()
    }
}

impl fmt::Display for V {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            V::Null => write!(f, "$"),
            V::Derived => write!(f, "*"),
            V::Int(i) => write!(f, "{i}"),
            V::Real(r) => write!(f, "{}", fmt_real(*r)),
            V::Str(s) => write!(f, "'{}'", encode_str(s)),
            V::Enum(e) => write!(f, ".{e}."),
            V::Ref(r) => write!(f, "#{r}"),
            V::Bin(b) => write!(f, "\"{b}\""),
            V::List(l) => {
                write!(f, "(")?;
                for (i, v) in l.iter().enumerate() {
                    if i > 0 {
                        write!(f, ",")?;
                    }
                    write!(f, "{v}")?;
                }
                write!(f, ")")
            }
            V::Typed(t, a) => {
                write!(f, "{t}(")?;
                for (i, v) in a.iter().enumerate() {
                    if i > 0 {
                        write!(f, ",")?;
                    }
                    write!(f, "{v}")?;
                }
                write!(f, ")")
            }
        }
    }
}

pub fn fmt_real(r: f64) -> String {
    if r.fract() == 0.0 && r.abs() < 1e15 {
        return format!("{r:.1}").replace(".0", ".");
    }
    if r.abs() >= 1e15 || r.abs() < 1e-4 {
        let s = format!("{r:E}");
        return match s.split_once('E') {
            Some((m, e)) if !m.contains('.') => format!("{m}.E{e}"),
            _ => s,
        };
    }
    format!("{r}")
}

pub fn encode_str(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        match c {
            '\'' => out.push_str("''"),
            '\\' => out.push_str("\\\\"),
            c if (' '..='~').contains(&c) => out.push(c),
            c => {
                let mut buf = [0u16; 2];
                out.push_str("\\X2\\");
                for u in c.encode_utf16(&mut buf) {
                    out.push_str(&format!("{u:04X}"));
                }
                out.push_str("\\X0\\");
            }
        }
    }
    out
}

#[derive(Debug, Clone)]
pub struct Entity {
    pub id: u64,
    pub ty: u16,
    pub args: Vec<V>,
    pub span: (usize, usize),
}

#[derive(Debug, Clone, Default)]
pub struct Header {
    pub description: Vec<String>,
    pub name: String,
    pub time_stamp: String,
    pub author: Vec<String>,
    pub organization: Vec<String>,
    pub preprocessor: String,
    pub originating_system: String,
    pub schemas: Vec<String>,
}

#[derive(Debug)]
pub struct StepFile {
    pub header: Header,
    pub entities: Vec<Entity>,
    pub types: Vec<String>,
    index: HashMap<u64, u32>,
    by_type: HashMap<u16, Vec<u32>>,
    pub warnings: Vec<String>,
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

impl StepFile {
    pub fn get(&self, id: u64) -> Option<&Entity> {
        self.index.get(&id).map(|&i| &self.entities[i as usize])
    }
    pub fn type_name(&self, e: &Entity) -> &str {
        &self.types[e.ty as usize]
    }
    pub fn is(&self, id: u64, name: &str) -> bool {
        self.get(id)
            .map(|e| self.type_name(e) == name)
            .unwrap_or(false)
    }
    pub fn of_type(&self, name: &str) -> impl Iterator<Item = &Entity> {
        let ids = self
            .types
            .iter()
            .position(|t| t == name)
            .and_then(|t| self.by_type.get(&(t as u16)))
            .map(|v| v.as_slice())
            .unwrap_or(&[]);
        ids.iter().map(move |&i| &self.entities[i as usize])
    }
    pub fn max_id(&self) -> u64 {
        self.entities.iter().map(|e| e.id).max().unwrap_or(0)
    }
    pub fn schema(&self) -> String {
        self.header
            .schemas
            .first()
            .cloned()
            .unwrap_or_default()
            .to_uppercase()
    }
}

const MAX_NESTING: usize = 64;

struct Lexer<'a> {
    b: &'a [u8],
    p: usize,
    line: usize,
    nesting: usize,
}

impl<'a> Lexer<'a> {
    fn err(&self, m: impl Into<String>) -> ParseError {
        ParseError {
            line: self.line,
            message: m.into(),
        }
    }
    fn skip_ws(&mut self) {
        loop {
            while self.p < self.b.len() && self.b[self.p].is_ascii_whitespace() {
                if self.b[self.p] == b'\n' {
                    self.line += 1;
                }
                self.p += 1;
            }
            if self.p + 1 < self.b.len() && self.b[self.p] == b'/' && self.b[self.p + 1] == b'*' {
                self.p += 2;
                while self.p + 1 < self.b.len()
                    && !(self.b[self.p] == b'*' && self.b[self.p + 1] == b'/')
                {
                    if self.b[self.p] == b'\n' {
                        self.line += 1;
                    }
                    self.p += 1;
                }
                self.p = (self.p + 2).min(self.b.len());
                continue;
            }
            break;
        }
    }
    fn peek(&mut self) -> Option<u8> {
        self.skip_ws();
        self.b.get(self.p).copied()
    }
    fn expect(&mut self, c: u8) -> Result<(), ParseError> {
        match self.peek() {
            Some(x) if x == c => {
                self.p += 1;
                Ok(())
            }
            Some(x) => Err(self.err(format!("expected '{}', found '{}'", c as char, x as char))),
            None => Err(self.err(format!("expected '{}', found end of file", c as char))),
        }
    }
    fn keyword(&mut self) -> Result<String, ParseError> {
        self.skip_ws();
        let s = self.p;
        while self.p < self.b.len()
            && (self.b[self.p].is_ascii_alphanumeric()
                || self.b[self.p] == b'_'
                || self.b[self.p] == b'-')
        {
            self.p += 1;
        }
        if s == self.p {
            return Err(self.err("expected keyword"));
        }
        Ok(String::from_utf8_lossy(&self.b[s..self.p]).to_ascii_uppercase())
    }
    fn string(&mut self) -> Result<String, ParseError> {
        self.p += 1;
        let mut raw = Vec::new();
        loop {
            match self.b.get(self.p) {
                None => return Err(self.err("unterminated string")),
                Some(b'\'') => {
                    if self.b.get(self.p + 1) == Some(&b'\'') {
                        raw.push(b'\'');
                        self.p += 2;
                    } else {
                        self.p += 1;
                        break;
                    }
                }
                Some(&c) => {
                    if c == b'\n' {
                        self.line += 1;
                    } else if c != b'\r' {
                        raw.push(c);
                    }
                    self.p += 1;
                }
            }
        }
        Ok(decode_str(&raw))
    }
    fn number(&mut self) -> Result<V, ParseError> {
        let s = self.p;
        if matches!(self.b[self.p], b'+' | b'-') {
            self.p += 1;
        }
        let mut real = false;
        while self.p < self.b.len() {
            let c = self.b[self.p];
            if c.is_ascii_digit() {
                self.p += 1;
            } else if c == b'.' {
                real = true;
                self.p += 1;
            } else if c == b'E' || c == b'e' {
                real = true;
                self.p += 1;
                if self.p < self.b.len() && matches!(self.b[self.p], b'+' | b'-') {
                    self.p += 1;
                }
            } else {
                break;
            }
        }
        let t = std::str::from_utf8(&self.b[s..self.p]).unwrap_or("");
        if real {
            let fixed = if t.ends_with('.') || t.contains(".E") || t.contains(".e") {
                t.replacen('.', ".0", 1)
            } else {
                t.to_string()
            };
            fixed
                .parse::<f64>()
                .map(V::Real)
                .map_err(|_| self.err(format!("bad number {t}")))
        } else {
            t.parse::<i64>()
                .map(V::Int)
                .map_err(|_| self.err(format!("bad number {t}")))
        }
    }
    fn value(&mut self) -> Result<V, ParseError> {
        match self.peek() {
            None => Err(self.err("unexpected end of file")),
            Some(b'$') => {
                self.p += 1;
                Ok(V::Null)
            }
            Some(b'*') => {
                self.p += 1;
                Ok(V::Derived)
            }
            Some(b'\'') => self.string().map(V::Str),
            Some(b'"') => {
                self.p += 1;
                let s = self.p;
                while self.p < self.b.len() && self.b[self.p] != b'"' {
                    self.p += 1;
                }
                let v = String::from_utf8_lossy(&self.b[s..self.p]).into_owned();
                self.p += 1;
                Ok(V::Bin(v))
            }
            Some(b'#') => {
                self.p += 1;
                let s = self.p;
                while self.p < self.b.len() && self.b[self.p].is_ascii_digit() {
                    self.p += 1;
                }
                std::str::from_utf8(&self.b[s..self.p])
                    .ok()
                    .and_then(|t| t.parse().ok())
                    .map(V::Ref)
                    .ok_or_else(|| self.err("bad reference"))
            }
            Some(b'.') => {
                self.p += 1;
                let s = self.p;
                while self.p < self.b.len() && self.b[self.p] != b'.' {
                    self.p += 1;
                }
                let v = String::from_utf8_lossy(&self.b[s..self.p]).to_ascii_uppercase();
                self.p += 1;
                Ok(V::Enum(v))
            }
            Some(b'(') => self.list().map(V::List),
            Some(c) if c == b'-' || c == b'+' || c.is_ascii_digit() => self.number(),
            Some(c) if c.is_ascii_alphabetic() => {
                let k = self.keyword()?;
                let args = self.list()?;
                Ok(V::Typed(k, args))
            }
            Some(c) => Err(self.err(format!("unexpected character '{}'", c as char))),
        }
    }
    fn list(&mut self) -> Result<Vec<V>, ParseError> {
        if self.nesting >= MAX_NESTING {
            return Err(self.err("lists nested too deeply"));
        }
        self.nesting += 1;
        let r = self.list_items();
        self.nesting -= 1;
        r
    }
    fn list_items(&mut self) -> Result<Vec<V>, ParseError> {
        self.expect(b'(')?;
        let mut out = Vec::new();
        if self.peek() == Some(b')') {
            self.p += 1;
            return Ok(out);
        }
        loop {
            out.push(self.value()?);
            match self.peek() {
                Some(b',') => self.p += 1,
                Some(b')') => {
                    self.p += 1;
                    return Ok(out);
                }
                _ => return Err(self.err("expected ',' or ')' in list")),
            }
        }
    }
}

pub fn decode_str(raw: &[u8]) -> String {
    let mut out = String::new();
    let mut i = 0;
    while i < raw.len() {
        let c = raw[i];
        if c == b'\\' {
            if raw[i..].starts_with(b"\\\\") {
                out.push('\\');
                i += 2;
                continue;
            }
            if raw[i..].starts_with(b"\\X2\\") || raw[i..].starts_with(b"\\X4\\") {
                let w = if raw[i + 2] == b'2' { 4 } else { 8 };
                i += 4;
                let mut units: Vec<u16> = Vec::new();
                let mut chars: Vec<char> = Vec::new();
                while i + w <= raw.len() && raw[i] != b'\\' {
                    let h = std::str::from_utf8(&raw[i..i + w])
                        .ok()
                        .and_then(|h| u32::from_str_radix(h, 16).ok());
                    match h {
                        Some(v) if w == 4 => units.push(v as u16),
                        Some(v) => chars.push(char::from_u32(v).unwrap_or('\u{fffd}')),
                        None => break,
                    }
                    i += w;
                }
                if w == 4 {
                    out.push_str(&String::from_utf16_lossy(&units));
                } else {
                    out.extend(chars);
                }
                if raw[i..].starts_with(b"\\X0\\") {
                    i += 4;
                }
                continue;
            }
            if raw[i..].starts_with(b"\\X\\") && i + 5 <= raw.len() {
                if let Some(v) = std::str::from_utf8(&raw[i + 3..i + 5])
                    .ok()
                    .and_then(|h| u8::from_str_radix(h, 16).ok())
                {
                    out.push(v as char);
                    i += 5;
                    continue;
                }
            }
            if raw[i..].starts_with(b"\\S\\") && i + 3 < raw.len() {
                out.push(
                    (raw[i + 3] as u32 + 128)
                        .try_into()
                        .map(|c: u8| c as char)
                        .unwrap_or('\u{fffd}'),
                );
                i += 4;
                continue;
            }
            if raw[i..].starts_with(b"\\P") && i + 3 < raw.len() && raw[i + 3] == b'\\' {
                i += 4;
                continue;
            }
        }
        let len = utf8_len(c);
        if len > 1 && i + len <= raw.len() {
            if let Ok(s) = std::str::from_utf8(&raw[i..i + len]) {
                out.push_str(s);
                i += len;
                continue;
            }
        }
        out.push(c as char);
        i += 1;
    }
    out
}

fn utf8_len(c: u8) -> usize {
    match c {
        0xC0..=0xDF => 2,
        0xE0..=0xEF => 3,
        0xF0..=0xF7 => 4,
        _ => 1,
    }
}

fn strs(v: Option<&V>) -> Vec<String> {
    match v {
        Some(V::List(l)) => l
            .iter()
            .filter_map(|x| x.as_str().map(str::to_string))
            .collect(),
        Some(V::Str(s)) => vec![s.clone()],
        _ => vec![],
    }
}

fn str_at(v: Option<&V>) -> String {
    v.and_then(V::as_str).unwrap_or("").to_string()
}

pub fn parse(bytes: &[u8]) -> Result<StepFile, ParseError> {
    let mut lx = Lexer {
        b: bytes,
        p: 0,
        line: 1,
        nesting: 0,
    };
    let magic = lx.keyword()?;
    if magic != "ISO-10303-21" {
        return Err(lx.err("not a STEP physical file (ISO-10303-21 header missing)"));
    }
    lx.expect(b';')?;
    let mut header = Header::default();
    let mut types: Vec<String> = Vec::new();
    let mut type_idx: HashMap<String, u16> = HashMap::new();
    let mut entities: Vec<Entity> = Vec::new();
    let mut warnings = Vec::new();
    let mut in_data = false;
    let mut seen_end = false;
    while let Some(c) = lx.peek() {
        if c == b'#' {
            if !in_data {
                return Err(lx.err("entity instance outside DATA section"));
            }
            let start = lx.p;
            lx.p += 1;
            let id = match lx.value_ref_digits() {
                Some(id) => id,
                None => return Err(lx.err("bad entity id")),
            };
            lx.expect(b'=')?;
            let (name, args) = if lx.peek() == Some(b'(') {
                lx.p += 1;
                let mut parts: Vec<V> = Vec::new();
                let mut first = None;
                while lx.peek() != Some(b')') {
                    let k = lx.keyword()?;
                    let a = lx.list()?;
                    if first.is_none() {
                        first = Some(k.clone());
                    }
                    parts.push(V::Typed(k, a));
                }
                lx.p += 1;
                warnings.push(format!("#{id}: complex entity instance kept as parts"));
                ("COMPLEX".to_string(), parts)
            } else {
                let k = lx.keyword()?;
                let a = lx.list()?;
                (k, a)
            };
            lx.expect(b';')?;
            let ty = match type_idx.get(&name) {
                Some(&t) => t,
                None => {
                    let t = types.len() as u16;
                    types.push(name.clone());
                    type_idx.insert(name, t);
                    t
                }
            };
            entities.push(Entity {
                id,
                ty,
                args,
                span: (start, lx.p),
            });
            continue;
        }
        let k = lx.keyword()?;
        match k.as_str() {
            "HEADER" => lx.expect(b';')?,
            "DATA" => {
                if lx.peek() == Some(b'(') {
                    lx.list()?;
                }
                lx.expect(b';')?;
                in_data = true;
            }
            "ENDSEC" => {
                lx.expect(b';')?;
                in_data = false;
            }
            "END-ISO-10303-21" => {
                lx.expect(b';')?;
                seen_end = true;
                break;
            }
            _ => {
                let a = lx.list()?;
                lx.expect(b';')?;
                match k.as_str() {
                    "FILE_DESCRIPTION" => header.description = strs(a.first()),
                    "FILE_NAME" => {
                        header.name = str_at(a.first());
                        header.time_stamp = str_at(a.get(1));
                        header.author = strs(a.get(2));
                        header.organization = strs(a.get(3));
                        header.preprocessor = str_at(a.get(4));
                        header.originating_system = str_at(a.get(5));
                    }
                    "FILE_SCHEMA" => header.schemas = strs(a.first()),
                    _ => {}
                }
            }
        }
    }
    if !seen_end {
        warnings.push("END-ISO-10303-21 missing: file may be truncated".into());
    }
    let mut index = HashMap::with_capacity(entities.len());
    let mut by_type: HashMap<u16, Vec<u32>> = HashMap::new();
    for (i, e) in entities.iter().enumerate() {
        if index.insert(e.id, i as u32).is_some() {
            warnings.push(format!("#{}: duplicate entity id, last one kept", e.id));
        }
        by_type.entry(e.ty).or_default().push(i as u32);
    }
    Ok(StepFile {
        header,
        entities,
        types,
        index,
        by_type,
        warnings,
    })
}

impl Lexer<'_> {
    fn value_ref_digits(&mut self) -> Option<u64> {
        let s = self.p;
        while self.p < self.b.len() && self.b[self.p].is_ascii_digit() {
            self.p += 1;
        }
        std::str::from_utf8(&self.b[s..self.p]).ok()?.parse().ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SMALL: &str = "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('ViewDefinition [CoordinationView]'),'2;1');\nFILE_NAME('a.ifc','2026-01-01T00:00:00',('Me'),('Org'),'pre','sys','');\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n/* comment */\n#1=IFCCARTESIANPOINT((0.,1.5,-2.E-3));\n#2=IFCWALL('2O2Fr$t4X7Zf8NOew3FLOH',$,'W\\X2\\00E4\\X0\\nd ''A''',$,$,#1,$,$,.NOTDEFINED.);\n#3=IFCPROPERTYSINGLEVALUE('FireRating',$,IFCLABEL('EI 60'),$);\n#4=(IFCA(1)IFCB(#1));\nENDSEC;\nEND-ISO-10303-21;\n";

    #[test]
    fn parses_header_and_values() {
        let f = parse(SMALL.as_bytes()).unwrap();
        assert_eq!(f.schema(), "IFC4");
        assert_eq!(f.header.author, vec!["Me"]);
        assert_eq!(f.entities.len(), 4);
        let p = f.get(1).unwrap();
        assert_eq!(f.type_name(p), "IFCCARTESIANPOINT");
        assert_eq!(p.args[0].f64s(), vec![0.0, 1.5, -0.002]);
        let w = f.get(2).unwrap();
        assert_eq!(w.args[2].as_str(), Some("Wänd 'A'"));
        assert_eq!(w.args[5].as_ref(), Some(1));
        assert_eq!(w.args[8].as_enum(), Some("NOTDEFINED"));
        let pv = f.get(3).unwrap();
        assert_eq!(
            pv.args[2],
            V::Typed("IFCLABEL".into(), vec![V::Str("EI 60".into())])
        );
        assert_eq!(f.type_name(f.get(4).unwrap()), "COMPLEX");
        assert_eq!(f.of_type("IFCWALL").count(), 1);
    }

    #[test]
    fn reports_errors_with_line() {
        let bad =
            "ISO-10303-21;\nHEADER;\nENDSEC;\nDATA;\n#1=IFCX((1,2);\nENDSEC;\nEND-ISO-10303-21;\n";
        let e = parse(bad.as_bytes()).unwrap_err();
        assert_eq!(e.line, 5);
        assert!(parse(b"hello").is_err());
    }

    #[test]
    fn deep_nesting_is_an_error_not_a_crash() {
        let deep = format!(
            "ISO-10303-21;\nHEADER;\nENDSEC;\nDATA;\n#1=IFCX({}1{});\nENDSEC;\nEND-ISO-10303-21;\n",
            "(".repeat(200_000),
            ")".repeat(200_000)
        );
        let e = parse(deep.as_bytes()).unwrap_err();
        assert!(e.message.contains("nested"), "{}", e.message);
    }

    #[test]
    fn string_round_trip() {
        let s = "Wand ü x \\ 漢";
        let enc = encode_str(s);
        assert_eq!(decode_str(enc.as_bytes()), s);
        assert_eq!(decode_str(b"\\S\\D"), "\u{c4}");
        assert_eq!(decode_str(b"\\X\\E4"), "\u{e4}");
    }

    #[test]
    fn real_formatting() {
        assert_eq!(fmt_real(1.0), "1.");
        assert_eq!(fmt_real(-0.5), "-0.5");
        assert_eq!(fmt_real(2.0e20), "2.E20");
        assert_eq!(fmt_real(1.5e-5), "1.5E-5");
    }
}
