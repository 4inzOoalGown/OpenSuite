use crate::{Error, Result};

pub const START_B: u8 = 104;
pub const START_C: u8 = 105;
pub const STOP: u8 = 106;
pub const QUIET: usize = 10;
pub const MIN_MODULE_MM: f64 = 0.19;

pub const WIDTHS: [&str; 107] = [
    "212222", "222122", "222221", "121223", "121322", "131222", "122213", "122312", "132212",
    "221213", "221312", "231212", "112232", "122132", "122231", "113222", "123122", "123221",
    "223211", "221132", "221231", "213212", "223112", "312131", "311222", "321122", "321221",
    "312212", "322112", "322211", "212123", "212321", "232121", "111323", "131123", "131321",
    "112313", "132113", "132311", "211313", "231113", "231311", "112133", "112331", "132131",
    "113123", "113321", "133121", "313121", "211331", "231131", "213113", "213311", "213131",
    "311123", "311321", "331121", "312113", "312311", "332111", "314111", "221411", "431111",
    "111224", "111422", "121124", "121421", "141122", "141221", "112214", "112412", "122114",
    "122411", "142112", "142211", "241211", "221114", "413111", "241112", "134111", "111242",
    "121142", "121241", "114212", "124112", "124211", "411212", "421112", "421211", "212141",
    "214121", "412121", "111143", "111341", "131141", "114113", "114311", "411113", "411311",
    "113141", "114131", "311141", "411131", "211412", "211214", "211232", "2331112",
];

#[derive(Debug, Clone, PartialEq)]
pub struct Code {
    pub text: String,
    pub set: char,
    pub values: Vec<u8>,
    pub check: u8,
    pub modules: Vec<bool>,
}

pub fn check_value(start: u8, data: &[u8]) -> u8 {
    let sum = data
        .iter()
        .enumerate()
        .fold(start as u32, |s, (i, v)| s + (i as u32 + 1) * *v as u32);
    (sum % 103) as u8
}

pub fn uses_set_c(text: &str) -> bool {
    text.len() >= 2 && text.len().is_multiple_of(2) && text.bytes().all(|b| b.is_ascii_digit())
}

pub fn encode(text: &str) -> Result<Code> {
    if text.is_empty() {
        return Err(Error::new(
            "code128",
            "empty text cannot be encoded as Code128",
        ));
    }
    let mut data = Vec::with_capacity(text.len());
    let set_c = uses_set_c(text);
    if set_c {
        for p in text.as_bytes().chunks(2) {
            data.push((p[0] - b'0') * 10 + (p[1] - b'0'));
        }
    }
    for (i, ch) in text.chars().enumerate().filter(|_| !set_c) {
        if !(' '..='~').contains(&ch) {
            return Err(Error::new(
                "code128",
                format!("cannot encode {text} as Code128-B: character {ch:?} at position {} is not printable ASCII", i + 1),
            )
            .with("text", text)
            .with("char", ch.to_string())
            .with("position", i + 1));
        }
        data.push(ch as u8 - 32);
    }
    let start = if set_c { START_C } else { START_B };
    let check = check_value(start, &data);
    let mut values = vec![start];
    values.extend(&data);
    values.push(check);
    values.push(STOP);
    let mut modules = vec![];
    for v in &values {
        for (k, w) in WIDTHS[*v as usize].bytes().enumerate() {
            modules.extend(std::iter::repeat_n(k % 2 == 0, (w - b'0') as usize));
        }
    }
    Ok(Code {
        text: text.to_string(),
        set: if set_c { 'C' } else { 'B' },
        values,
        check,
        modules,
    })
}

pub fn pixels(code: &Code, module_px: usize, height_px: usize) -> (usize, usize, Vec<u8>) {
    let px = module_px.clamp(1, 64);
    let w = (code.modules.len() + 2 * QUIET) * px;
    let h = height_px.max(1);
    let mut row = vec![255u8; w];
    for (i, dark) in code.modules.iter().enumerate() {
        if *dark {
            let s = (i + QUIET) * px;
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

    fn bits(v: u8) -> String {
        let mut s = String::new();
        for (k, w) in WIDTHS[v as usize].bytes().enumerate() {
            for _ in 0..(w - b'0') {
                s.push(if k % 2 == 0 { '1' } else { '0' });
            }
        }
        s
    }

    #[test]
    fn table_is_consistent() {
        let mut seen = std::collections::HashSet::new();
        for (v, p) in WIDTHS.iter().enumerate() {
            let w: Vec<u32> = p.bytes().map(|b| (b - b'0') as u32).collect();
            assert!(w.iter().all(|x| (1..=4).contains(x)), "{v}");
            if v == STOP as usize {
                assert_eq!(w.len(), 7);
                assert_eq!(w.iter().sum::<u32>(), 13);
            } else {
                assert_eq!(w.len(), 6, "{v}");
                assert_eq!(w.iter().sum::<u32>(), 11, "{v}");
                assert_eq!((w[0] + w[2] + w[4]) % 2, 0, "{v}: bar modules must be even");
            }
            assert!(seen.insert(*p), "{v} duplicated");
        }
        assert_eq!(bits(0), "11011001100");
        assert_eq!(bits(START_B), "11010010000");
        assert_eq!(bits(STOP), "1100011101011");
    }

    #[test]
    fn check_values_match_hand_computed_examples() {
        let cases: [(&str, u8); 5] = [
            ("PJJ123C", 55),
            ("Wikipedia", 88),
            ("P-1001", 63),
            ("A", 34),
            (" ", 1),
        ];
        for (text, check) in cases {
            let c = encode(text).unwrap();
            assert_eq!(c.check, check, "{text}");
            assert_eq!(c.values.first(), Some(&START_B));
            assert_eq!(c.values[c.values.len() - 2], check);
            assert_eq!(c.values.last(), Some(&STOP));
            assert_eq!(c.modules.len(), 11 * (text.len() + 3) + 2);
        }
        assert_eq!(
            encode("PJJ123C").unwrap().values,
            [104, 48, 42, 42, 17, 18, 19, 35, 55, 106]
        );
    }

    #[test]
    fn full_module_pattern_of_a_short_code() {
        let c = encode("A").unwrap();
        let s: String = c
            .modules
            .iter()
            .map(|b| if *b { '1' } else { '0' })
            .collect();
        assert_eq!(s, [bits(START_B), bits(33), bits(34), bits(STOP)].concat());
        assert_eq!(&s[..11], "11010010000");
        assert_eq!(&s[11..22], "10100011000");
        assert!(s.ends_with("1100011101011"));
    }

    #[test]
    fn even_digit_strings_use_code_set_c() {
        let c = encode("123456").unwrap();
        assert_eq!(c.set, 'C');
        assert_eq!(c.values, [105, 12, 34, 56, 44, 106]);
        assert_eq!(c.modules.len(), 11 * 5 + 13);
        assert_eq!(encode("00").unwrap().values, [105, 0, 2, 106]);
        assert_eq!(encode("99").unwrap().values, [105, 99, 101, 106]);
        let b = encode("12345").unwrap();
        assert_eq!(b.set, 'B');
        assert_eq!(b.values[0], START_B);
        for t in ["1", "12a4", "12 4", "+1234"] {
            assert_eq!(encode(t).unwrap().set, 'B', "{t}");
        }
        let s: String = encode("12")
            .unwrap()
            .modules
            .iter()
            .map(|b| if *b { '1' } else { '0' })
            .collect();
        assert_eq!(&s[..11], bits(START_C));
        assert_eq!(bits(START_C), "11010011100");
    }

    #[test]
    fn refuses_text_outside_code_set_b() {
        for t in ["", "ÖL-5W40", "A\tB", "x\u{7f}"] {
            assert_eq!(encode(t).unwrap_err().code, "code128", "{t:?}");
        }
        let e = encode("ÖL").unwrap_err();
        assert_eq!(e.params["position"], 1);
        assert_eq!(e.params["char"], "Ö");
    }
}
