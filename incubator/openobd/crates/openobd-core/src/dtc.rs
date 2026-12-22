use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DtcInfo {
    pub code: String,
    pub system: &'static str,
    pub scope: &'static str,
    pub group: Option<&'static str>,
    pub description: Option<String>,
}

pub fn code(a: u8, b: u8) -> String {
    let sys = ['P', 'C', 'B', 'U'][(a >> 6) as usize];
    format!("{sys}{}{:X}{b:02X}", (a >> 4) & 0x03, a & 0x0F)
}

pub fn raw(code: &str) -> Option<(u8, u8)> {
    let c = code.trim().to_ascii_uppercase();
    let b = c.as_bytes();
    if b.len() != 5 || !b[1..].iter().all(|x| x.is_ascii_hexdigit()) {
        return None;
    }
    let sys = match b[0] {
        b'P' => 0,
        b'C' => 1,
        b'B' => 2,
        b'U' => 3,
        _ => return None,
    };
    let d1 = (b[1] as char).to_digit(16)?;
    if d1 > 3 {
        return None;
    }
    let d2 = (b[2] as char).to_digit(16)? as u8;
    let lo = u8::from_str_radix(&c[3..5], 16).ok()?;
    Some(((sys << 6) | ((d1 as u8) << 4) | d2, lo))
}

pub fn parse_list(d: &[u8], can: bool) -> Vec<String> {
    let body = if can && !d.is_empty() { &d[1..] } else { d };
    body.as_chunks::<2>()
        .0
        .iter()
        .filter(|p| p[0] != 0 || p[1] != 0)
        .map(|p| code(p[0], p[1]))
        .collect()
}

pub fn describe(code: &str) -> DtcInfo {
    let c = code.to_ascii_uppercase();
    let b = c.as_bytes();
    let system = match b.first() {
        Some(b'P') => "powertrain",
        Some(b'C') => "chassis",
        Some(b'B') => "body",
        Some(b'U') => "network",
        _ => "unknown",
    };
    let d1 = b.get(1).copied().unwrap_or(b'0');
    let d2 = b.get(2).copied().unwrap_or(b'0');
    let scope = match (b.first(), d1) {
        (Some(b'P'), b'0' | b'2') => "generic",
        (Some(b'P'), b'1') => "manufacturer",
        (Some(b'P'), b'3') => {
            if matches!(d2, b'0'..=b'3') {
                "manufacturer"
            } else {
                "generic"
            }
        }
        (_, b'0') => "generic",
        (_, b'1' | b'2') => "manufacturer",
        _ => "reserved",
    };
    let group = if b.first() == Some(&b'P') && matches!(d1, b'0' | b'2') {
        Some(match d2 {
            b'0' | b'1' => "fuel_air",
            b'2' => "fuel_air_injector",
            b'3' => "ignition_misfire",
            b'4' => "aux_emission",
            b'5' => "speed_idle",
            b'6' => "computer_output",
            b'7'..=b'9' => "transmission",
            b'A'..=b'C' => "hybrid",
            _ => "other",
        })
    } else {
        None
    };
    DtcInfo {
        code: c,
        system,
        scope,
        group,
        description: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decode_codes() {
        assert_eq!(code(0x01, 0x33), "P0133");
        assert_eq!(code(0x41, 0x23), "C0123");
        assert_eq!(code(0x92, 0x34), "B1234");
        assert_eq!(code(0xC1, 0x00), "U0100");
        assert_eq!(code(0x3F, 0xFF), "P3FFF");
        assert_eq!(raw("P0133"), Some((0x01, 0x33)));
        assert_eq!(raw("U0100"), Some((0xC1, 0x00)));
        assert_eq!(raw("P4000"), None);
        assert_eq!(raw("X0100"), None);
        for a in [0u8, 0x12, 0x7F, 0x80, 0xFF] {
            for b in [0u8, 0x5A, 0xFF] {
                assert_eq!(raw(&code(a, b)), Some((a, b)));
            }
        }
    }

    #[test]
    fn lists() {
        assert_eq!(
            parse_list(&[0x02, 0x01, 0x33, 0x04, 0x20], true),
            vec!["P0133", "P0420"]
        );
        assert_eq!(
            parse_list(&[0x01, 0x33, 0x00, 0x00, 0x00, 0x00], false),
            vec!["P0133"]
        );
        assert!(parse_list(&[0x00], true).is_empty());
    }

    #[test]
    fn structure() {
        let d = describe("P0301");
        assert_eq!(
            (d.system, d.scope, d.group),
            ("powertrain", "generic", Some("ignition_misfire"))
        );
        assert_eq!(describe("P1234").scope, "manufacturer");
        assert_eq!(describe("P3400").scope, "generic");
        assert_eq!(describe("P3000").scope, "manufacturer");
        assert_eq!(describe("U0100").system, "network");
        assert_eq!(describe("B1001").scope, "manufacturer");
        assert!(describe("P0420").description.is_none());
    }
}
