use crate::{Error, Result};
use serde::Serialize;

pub const L: [&str; 10] = [
    "0001101", "0011001", "0010011", "0111101", "0100011", "0110001", "0101111", "0111011",
    "0110111", "0001011",
];
pub const PARITY: [&str; 10] = [
    "LLLLLL", "LLGLGG", "LLGGLG", "LLGGGL", "LGLLGG", "LGGLLG", "LGGGLL", "LGLGLG", "LGLGGL",
    "LGGLGL",
];
pub const NOMINAL_MODULE_MM: f64 = 0.33;
pub const MIN_MODULE_MM: f64 = 0.264;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Ean8,
    Ean13,
}

impl Kind {
    pub fn quiet(self) -> (usize, usize) {
        match self {
            Kind::Ean8 => (7, 7),
            Kind::Ean13 => (11, 7),
        }
    }
    pub fn id(self) -> &'static str {
        match self {
            Kind::Ean8 => "ean8",
            Kind::Ean13 => "ean13",
        }
    }
}

pub fn r_code(d: u8) -> String {
    L[d as usize]
        .chars()
        .map(|c| if c == '0' { '1' } else { '0' })
        .collect()
}

pub fn g_code(d: u8) -> String {
    r_code(d).chars().rev().collect()
}

pub fn check_digit(body: &[u8]) -> u8 {
    let sum: u32 = body
        .iter()
        .rev()
        .enumerate()
        .map(|(i, d)| *d as u32 * if i % 2 == 0 { 3 } else { 1 })
        .sum();
    ((10 - sum % 10) % 10) as u8
}

fn digits(s: &str) -> Option<Vec<u8>> {
    s.bytes()
        .map(|b| b.is_ascii_digit().then(|| b - b'0'))
        .collect()
}

pub fn complete(body: &str) -> Result<String> {
    let b = body.trim();
    let d = digits(b)
        .filter(|d| d.len() == 7 || d.len() == 12)
        .ok_or_else(|| {
            Error::new(
                "gtin_format",
                format!("{b}: give 7 or 12 digits to compute an EAN check digit"),
            )
            .with("field", "gtin")
            .with("value", b)
            .with("length", b.chars().count())
        })?;
    Ok(format!("{b}{}", check_digit(&d)))
}

pub fn validate(code: &str) -> Result<(Kind, String)> {
    let c = code.trim();
    let n = c.chars().count();
    let d = match digits(c) {
        Some(d) if n == 8 || n == 13 => d,
        _ => {
            return Err(Error::new(
                "gtin_format",
                format!("{c} is not an EAN: an EAN-13 has 13 digits and an EAN-8 has 8 digits"),
            )
            .with("field", "gtin")
            .with("value", c)
            .with("length", n))
        }
    };
    let expected = check_digit(&d[..d.len() - 1]);
    let got = d[d.len() - 1];
    if got != expected {
        return Err(Error::new(
            "gtin_check",
            format!("wrong check digit in {c}: the last digit is {got}, but the check digit of the first {} digits is {expected}", n - 1),
        )
        .with("field", "gtin")
        .with("value", c)
        .with("got", got)
        .with("expected", expected));
    }
    Ok((if n == 8 { Kind::Ean8 } else { Kind::Ean13 }, c.to_string()))
}

#[derive(Debug, Clone, PartialEq)]
pub struct Ean {
    pub kind: Kind,
    pub text: String,
    pub modules: Vec<bool>,
    pub guard: Vec<bool>,
}

impl Ean {
    pub fn total_modules(&self) -> usize {
        let (l, r) = self.kind.quiet();
        self.modules.len() + l + r
    }
}

fn push(m: &mut Vec<bool>, g: &mut Vec<bool>, pattern: &str, guard: bool) {
    for c in pattern.chars() {
        m.push(c == '1');
        g.push(guard);
    }
}

pub fn encode(code: &str) -> Result<Ean> {
    let (kind, text) = validate(code)?;
    let d = digits(&text).unwrap_or_default();
    let mut m = Vec::new();
    let mut g = Vec::new();
    push(&mut m, &mut g, "101", true);
    let (left, right): (Vec<String>, &[u8]) = match kind {
        Kind::Ean13 => {
            let parity = PARITY[d[0] as usize].as_bytes();
            (
                d[1..7]
                    .iter()
                    .zip(parity)
                    .map(|(x, p)| {
                        if *p == b'L' {
                            L[*x as usize].to_string()
                        } else {
                            g_code(*x)
                        }
                    })
                    .collect(),
                &d[7..],
            )
        }
        Kind::Ean8 => (
            d[..4].iter().map(|x| L[*x as usize].to_string()).collect(),
            &d[4..],
        ),
    };
    for p in &left {
        push(&mut m, &mut g, p, false);
    }
    push(&mut m, &mut g, "01010", true);
    for x in right {
        push(&mut m, &mut g, &r_code(*x), false);
    }
    push(&mut m, &mut g, "101", true);
    Ok(Ean {
        kind,
        text,
        modules: m,
        guard: g,
    })
}

pub fn pixels(e: &Ean, module_px: usize, height_px: usize) -> (usize, usize, Vec<u8>) {
    let px = module_px.clamp(1, 64);
    let (ql, _) = e.kind.quiet();
    let w = e.total_modules() * px;
    let h = height_px.max(1);
    let mut row = vec![255u8; w];
    for (i, dark) in e.modules.iter().enumerate() {
        if *dark {
            let s = (i + ql) * px;
            row[s..s + px].fill(0);
        }
    }
    let mut buf = Vec::with_capacity(w * h);
    for _ in 0..h {
        buf.extend_from_slice(&row);
    }
    (w, h, buf)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body(s: &str) -> Vec<u8> {
        digits(s).unwrap()
    }

    #[test]
    fn published_check_digit_examples() {
        for (b, c) in [
            ("629104150021", 3),
            ("400638133393", 1),
            ("978030640615", 7),
            ("9638507", 4),
        ] {
            assert_eq!(check_digit(&body(b)), c, "{b}");
            assert_eq!(complete(b).unwrap(), format!("{b}{c}"));
            assert!(validate(&format!("{b}{c}")).is_ok());
        }
        assert_eq!(validate("96385074").unwrap().0, Kind::Ean8);
        assert_eq!(validate(" 4006381333931 ").unwrap().1, "4006381333931");
    }

    #[test]
    fn wrong_check_digits_are_refused_not_fixed() {
        let e = validate("4006381333932").unwrap_err();
        assert_eq!(e.code, "gtin_check");
        assert_eq!(e.params["got"], 2);
        assert_eq!(e.params["expected"], 1);
        assert!(e.message.contains("the last digit is 2"), "{}", e.message);
        for wrong in ["96385075", "9780306406158", "0087295110397"] {
            assert_eq!(validate(wrong).unwrap_err().code, "gtin_check", "{wrong}");
            assert!(encode(wrong).is_err());
        }
        for bad in [
            "",
            "123",
            "400638133393",
            "40063813339311",
            "4006381a33931",
            "９６３８５０７４",
        ] {
            assert_eq!(validate(bad).unwrap_err().code, "gtin_format", "{bad}");
        }
        for one in 0..13 {
            let mut d = body("4006381333931");
            d[one] = (d[one] + 1) % 10;
            let s: String = d.iter().map(|x| (b'0' + x) as char).collect();
            assert!(
                validate(&s).is_err(),
                "single digit error at {one} must be detected"
            );
        }
    }

    #[test]
    fn tables_follow_the_l_g_r_rules() {
        let mut seen = std::collections::HashSet::new();
        for d in 0..10u8 {
            let l = L[d as usize];
            assert_eq!(l.len(), 7);
            assert!(l.starts_with('0') && l.ends_with('1'));
            assert_eq!(l.matches('1').count() % 2, 1, "L codes have odd parity");
            assert_eq!(
                g_code(d).matches('1').count() % 2,
                0,
                "G codes have even parity"
            );
            assert!(seen.insert(l.to_string()));
            assert!(seen.insert(g_code(d)));
            assert_eq!(PARITY[d as usize].len(), 6);
            assert!(PARITY[d as usize].starts_with('L'));
        }
        assert_eq!(r_code(0), "1110010");
        assert_eq!(g_code(0), "0100111");
        assert_eq!(PARITY[0], "LLLLLL");
    }

    #[test]
    fn module_layout_of_ean13_and_ean8() {
        let e = encode("4006381333931").unwrap();
        assert_eq!(e.modules.len(), 95);
        assert_eq!(e.total_modules(), 113);
        let s: String = e
            .modules
            .iter()
            .map(|b| if *b { '1' } else { '0' })
            .collect();
        assert_eq!(&s[..3], "101");
        assert_eq!(&s[45..50], "01010");
        assert_eq!(&s[92..], "101");
        assert_eq!(&s[3..10], L[0]);
        assert_eq!(&s[10..17], g_code(0));
        assert_eq!(&s[50..57], r_code(3));
        assert_eq!(&s[85..92], r_code(1));
        assert_eq!(e.guard.iter().filter(|g| **g).count(), 11);
        let e8 = encode("96385074").unwrap();
        assert_eq!(e8.modules.len(), 67);
        assert_eq!(e8.total_modules(), 81);
        let s: String = e8
            .modules
            .iter()
            .map(|b| if *b { '1' } else { '0' })
            .collect();
        assert_eq!(&s[3..10], L[9]);
        assert_eq!(&s[31..36], "01010");
        assert_eq!(&s[57..64], r_code(4));
        assert_eq!(&s[64..], "101");
    }
}
