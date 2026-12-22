use crate::Lang;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Prec {
    Sig(u32),
    Dec(u32),
    Short,
    Inter,
}

pub const INTER_DIGITS: u32 = 6;

struct Dec {
    digits: Vec<u8>,
    exp: i32,
}

fn decompose(x: f64) -> Dec {
    let s = format!("{:.14e}", x.abs());
    let (m, e) = s.split_once('e').unwrap_or((&s, "0"));
    Dec {
        digits: m
            .bytes()
            .filter(u8::is_ascii_digit)
            .map(|b| b - b'0')
            .collect(),
        exp: e.parse().unwrap_or(0),
    }
}

fn round_sig(d: &Dec, keep: i32) -> Dec {
    if keep <= 0 {
        let up = keep == 0 && d.digits.first().copied().unwrap_or(0) >= 5;
        return if up {
            Dec {
                digits: vec![1],
                exp: d.exp + 1,
            }
        } else {
            Dec {
                digits: vec![0],
                exp: d.exp,
            }
        };
    }
    let keep = keep as usize;
    if keep >= d.digits.len() {
        return Dec {
            digits: d.digits.clone(),
            exp: d.exp,
        };
    }
    let mut digits = d.digits[..keep].to_vec();
    let mut exp = d.exp;
    if d.digits[keep] >= 5 {
        let mut i = keep;
        loop {
            if i == 0 {
                digits.insert(0, 1);
                digits.pop();
                exp += 1;
                break;
            }
            i -= 1;
            if digits[i] == 9 {
                digits[i] = 0;
            } else {
                digits[i] += 1;
                break;
            }
        }
    }
    Dec { digits, exp }
}

fn is_zero(d: &Dec) -> bool {
    d.digits.iter().all(|&x| x == 0)
}

fn fixed(d: &Dec, decimals: u32) -> (String, String) {
    let mut int = String::new();
    let mut frac = String::new();
    let digit = |i: i32| -> char {
        if i >= 0 && (i as usize) < d.digits.len() {
            (b'0' + d.digits[i as usize]) as char
        } else {
            '0'
        }
    };
    if d.exp < 0 {
        int.push('0');
    } else {
        for i in 0..=d.exp {
            int.push(digit(i));
        }
    }
    for k in 1..=decimals as i32 {
        frac.push(digit(d.exp + k));
    }
    (int, frac)
}

pub fn group_sep(lang: Lang) -> char {
    match lang {
        Lang::De => '\u{2019}',
        Lang::En => ',',
    }
}

fn group(int: &str, lang: Lang) -> String {
    if int.len() < 4 {
        return int.to_string();
    }
    let sep = group_sep(lang);
    let mut out = String::new();
    for (i, c) in int.chars().enumerate() {
        if i > 0 && (int.len() - i).is_multiple_of(3) {
            out.push(sep);
        }
        out.push(c);
    }
    out
}

fn superscript(n: i32) -> String {
    const SUP: [char; 10] = ['⁰', '¹', '²', '³', '⁴', '⁵', '⁶', '⁷', '⁸', '⁹'];
    let mut s = String::new();
    if n < 0 {
        s.push('⁻');
    }
    for c in n.unsigned_abs().to_string().bytes() {
        s.push(SUP[(c - b'0') as usize]);
    }
    s
}

fn significant(d: &Dec, keep: u32, strip: bool) -> String {
    let r = round_sig(d, keep as i32);
    let decimals = (keep as i32 - 1 - r.exp).max(0) as u32;
    let (int, mut frac) = fixed(&r, decimals);
    if strip {
        while frac.ends_with('0') {
            frac.pop();
        }
    }
    if frac.is_empty() {
        int
    } else {
        format!("{int}.{frac}")
    }
}

pub fn format(x: f64, prec: Prec, lang: Lang) -> String {
    if !x.is_finite() {
        return "–".into();
    }
    let d = decompose(x);
    let sign = if x < 0.0 { "\u{2212}" } else { "" };
    if is_zero(&d) {
        return match prec {
            Prec::Dec(n) if n > 0 => format!("0.{}", "0".repeat(n as usize)),
            Prec::Sig(n) if n > 1 => format!("0.{}", "0".repeat(n as usize - 1)),
            _ => "0".into(),
        };
    }
    let (keep, strip) = match prec {
        Prec::Dec(n) => {
            let r = round_sig(&d, d.exp + 1 + n as i32);
            if is_zero(&r) {
                return format(0.0, prec, lang);
            }
            let (int, frac) = fixed(&r, n);
            let int = group(&int, lang);
            return if n == 0 {
                format!("{sign}{int}")
            } else {
                format!("{sign}{int}.{frac}")
            };
        }
        Prec::Sig(n) => (n.clamp(1, 15), false),
        Prec::Inter => (INTER_DIGITS, true),
        Prec::Short => (15, true),
    };
    let r = round_sig(&d, keep as i32);
    if r.exp < -4 || r.exp >= 12 {
        let m = Dec {
            digits: r.digits.clone(),
            exp: 0,
        };
        let mant = significant(&m, keep, strip);
        let mant = if mant == "1" && strip {
            String::new()
        } else {
            format!("{mant} · ")
        };
        return format!("{sign}{mant}10{}", superscript(r.exp));
    }
    let s = significant(&d, keep, strip);
    let (int, frac) = s
        .split_once('.')
        .map(|(a, b)| (a, Some(b)))
        .unwrap_or((&s, None));
    let int = group(int, lang);
    match frac {
        Some(f) => format!("{sign}{int}.{f}"),
        None => format!("{sign}{int}"),
    }
}

pub fn rounded(x: f64, prec: Prec) -> f64 {
    if !x.is_finite() {
        return x;
    }
    let d = decompose(x);
    if is_zero(&d) {
        return 0.0;
    }
    let keep = match prec {
        Prec::Dec(n) => d.exp + 1 + n as i32,
        Prec::Sig(n) => n as i32,
        Prec::Inter => INTER_DIGITS as i32,
        Prec::Short => 15,
    };
    let r = round_sig(&d, keep);
    let digits: String = r.digits.iter().map(|d| (b'0' + d) as char).collect();
    let v: f64 = format!("0.{digits}e{}", r.exp + 1).parse().unwrap_or(0.0);
    if x < 0.0 {
        -v
    } else {
        v
    }
}

pub fn approx_sign(x: f64, prec: Prec) -> &'static str {
    let r = rounded(x, prec);
    let scale = x.abs().max(f64::MIN_POSITIVE);
    if (r - x).abs() / scale <= 1e-13 {
        "="
    } else {
        "≈"
    }
}

pub fn parse(s: &str, lang: Lang) -> Option<f64> {
    let mut t: String = s
        .trim()
        .chars()
        .filter(|c| !matches!(c, ' ' | '\u{2019}' | '\'' | '\u{202f}' | '\u{a0}' | '_'))
        .map(|c| if c == '\u{2212}' { '-' } else { c })
        .collect();
    if t.is_empty() {
        return None;
    }
    if t.contains(',') {
        if lang == Lang::De && !t.contains('.') && t.matches(',').count() == 1 {
            t = t.replace(',', ".");
        } else {
            let end = t.find(['.', 'e', 'E']).unwrap_or(t.len());
            let int = t[..end].trim_start_matches(['-', '+']);
            let groups: Vec<&str> = int.split(',').collect();
            let ok = groups.len() > 1
                && (1..=3).contains(&groups[0].len())
                && groups[1..].iter().all(|g| g.len() == 3)
                && groups.iter().all(|g| g.bytes().all(|b| b.is_ascii_digit()));
            if !ok || t[end..].contains(',') {
                return None;
            }
            t = t.replace(',', "");
        }
    }
    if !t
        .chars()
        .all(|c| c.is_ascii_digit() || matches!(c, '.' | '-' | '+' | 'e' | 'E'))
    {
        return None;
    }
    if !t.bytes().any(|b| b.is_ascii_digit()) {
        return None;
    }
    t.parse::<f64>().ok().filter(|v| v.is_finite())
}

pub fn canonical(x: f64) -> String {
    let s = format!("{x}");
    if s.contains('e') {
        return s;
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use Lang::{De, En};

    #[test]
    fn swiss_and_british_grouping() {
        assert_eq!(format(1234.56, Prec::Dec(2), De), "1\u{2019}234.56");
        assert_eq!(format(1234.56, Prec::Dec(2), En), "1,234.56");
        assert_eq!(
            format(1234567.0, Prec::Short, De),
            "1\u{2019}234\u{2019}567"
        );
        assert_eq!(format(999.0, Prec::Short, En), "999");
        assert_eq!(format(-4700.0, Prec::Short, En), "\u{2212}4,700");
    }

    #[test]
    fn significant_digits_keep_trailing_zeros() {
        assert_eq!(format(0.048936170212765, Prec::Sig(4), En), "0.04894");
        assert_eq!(format(0.8, Prec::Sig(4), En), "0.8000");
        assert_eq!(format(2300.0, Prec::Sig(4), En), "2,300");
        assert_eq!(format(11085.125, Prec::Sig(4), En), "11,090");
        assert_eq!(format(9.99996, Prec::Sig(4), En), "10.00");
        assert_eq!(format(36.86989764584402, Prec::Sig(4), En), "36.87");
    }

    #[test]
    fn intermediate_values_strip_zeros() {
        assert_eq!(format(0.048936170212765, Prec::Inter, En), "0.0489362");
        assert_eq!(format(2300.0, Prec::Inter, De), "2\u{2019}300");
        assert_eq!(format(1.0202040612204, Prec::Inter, En), "1.0202");
    }

    #[test]
    fn decimal_rounding_is_half_up_on_the_decimal_value() {
        assert_eq!(format(7.0 * 0.275, Prec::Dec(2), En), "1.93");
        assert_eq!(format(1.005, Prec::Dec(2), En), "1.01");
        assert_eq!(format(0.004, Prec::Dec(2), En), "0.00");
        assert_eq!(format(0.005, Prec::Dec(2), En), "0.01");
        assert_eq!(format(80.0, Prec::Dec(2), De), "80.00");
        assert_eq!(rounded(7.0 * 0.275, Prec::Dec(2)), 1.93);
    }

    #[test]
    fn very_small_and_large_values_use_powers_of_ten() {
        assert_eq!(format(1e-5, Prec::Short, En), "10⁻⁵");
        assert_eq!(format(2.2e-9, Prec::Short, En), "2.2 · 10⁻⁹");
        assert_eq!(format(4.7e-7, Prec::Sig(3), En), "4.70 · 10⁻⁷");
        assert_eq!(format(1.5e12, Prec::Inter, En), "1.5 · 10¹²");
        assert_eq!(format(0.0001, Prec::Short, En), "0.0001");
    }

    #[test]
    fn approx_sign_marks_rounded_values() {
        assert_eq!(approx_sign(25.0, Prec::Sig(4)), "=");
        assert_eq!(approx_sign(0.048936170212765, Prec::Sig(4)), "≈");
        assert_eq!(approx_sign(2300.0, Prec::Inter), "=");
    }

    #[test]
    fn parsing_accepts_both_locales_and_rejects_garbage() {
        assert_eq!(parse("1\u{2019}234.5", De), Some(1234.5));
        assert_eq!(parse("1'234.5", En), Some(1234.5));
        assert_eq!(parse("1,234.5", En), Some(1234.5));
        assert_eq!(parse("0,85", De), Some(0.85));
        assert_eq!(parse("0,85", En), None);
        assert_eq!(parse("1,23", En), None);
        assert_eq!(parse(" 230 ", En), Some(230.0));
        assert_eq!(parse("\u{2212}30", En), Some(-30.0));
        assert_eq!(parse("4.7e3", En), Some(4700.0));
        assert_eq!(parse("", En), None);
        assert_eq!(parse("abc", En), None);
        assert_eq!(parse("inf", En), None);
        assert_eq!(parse("NaN", En), None);
        assert_eq!(parse("1e999", En), None);
        assert_eq!(parse("-", En), None);
        assert_eq!(parse("4.7k", En), None);
    }
}
