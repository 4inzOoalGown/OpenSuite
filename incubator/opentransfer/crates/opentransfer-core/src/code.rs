use crate::{Error, Result};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

pub const PIN_BYTES: usize = 12;
pub const TOKEN_BYTES: usize = 6;
const PREFIX: &str = "OT1";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invite {
    pub addr: SocketAddr,
    pub pin: String,
    pub token: [u8; TOKEN_BYTES],
}

fn check(payload: &[u8]) -> [u8; 2] {
    let h = blake3::hash(payload);
    [h.as_bytes()[0], h.as_bytes()[1]]
}

pub fn encode(inv: &Invite) -> String {
    let mut b = Vec::with_capacity(40);
    match inv.addr.ip() {
        IpAddr::V4(ip) => {
            b.push(4);
            b.extend_from_slice(&ip.octets());
        }
        IpAddr::V6(ip) => {
            b.push(6);
            b.extend_from_slice(&ip.octets());
        }
    }
    b.extend_from_slice(&inv.addr.port().to_be_bytes());
    let pin = data_encoding::HEXLOWER
        .decode(inv.pin.as_bytes())
        .expect("hex pin");
    b.extend_from_slice(&pin[..PIN_BYTES]);
    b.extend_from_slice(&inv.token);
    let c = check(&b);
    b.extend_from_slice(&c);
    let s = data_encoding::BASE32_NOPAD.encode(&b);
    let groups: Vec<String> = s
        .as_bytes()
        .chunks(5)
        .map(|c| String::from_utf8_lossy(c).into_owned())
        .collect();
    format!("{PREFIX}-{}", groups.join("-"))
}

pub fn decode(code: &str) -> Result<Invite> {
    let bad = || Error::new("bad_code", "This is not an OpenTransfer pairing code");
    let clean: String = code
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .collect::<String>()
        .to_uppercase();
    let body = clean.strip_prefix(PREFIX).ok_or_else(bad)?;
    let b = data_encoding::BASE32_NOPAD
        .decode(body.as_bytes())
        .map_err(|_| bad())?;
    let (ip, rest): (IpAddr, &[u8]) = match b.first() {
        Some(4) if b.len() >= 5 => (
            IpAddr::V4(Ipv4Addr::from(<[u8; 4]>::try_from(&b[1..5]).unwrap())),
            &b[5..],
        ),
        Some(6) if b.len() >= 17 => (
            IpAddr::V6(Ipv6Addr::from(<[u8; 16]>::try_from(&b[1..17]).unwrap())),
            &b[17..],
        ),
        _ => return Err(bad()),
    };
    if rest.len() != 2 + PIN_BYTES + TOKEN_BYTES + 2 {
        return Err(bad());
    }
    let payload = &b[..b.len() - 2];
    if check(payload) != b[b.len() - 2..] {
        return Err(Error::new(
            "code_typo",
            "The pairing code contains a typing error",
        ));
    }
    let port = u16::from_be_bytes([rest[0], rest[1]]);
    if port == 0 || ip.is_unspecified() || ip.is_multicast() {
        return Err(bad());
    }
    Ok(Invite {
        addr: SocketAddr::new(ip, port),
        pin: crate::hex(&rest[2..2 + PIN_BYTES]),
        token: rest[2 + PIN_BYTES..2 + PIN_BYTES + TOKEN_BYTES]
            .try_into()
            .unwrap(),
    })
}

pub fn qr_svg(code: &str) -> Option<String> {
    let q =
        qrcode::QrCode::with_error_correction_level(code.as_bytes(), qrcode::EcLevel::M).ok()?;
    Some(
        q.render::<qrcode::render::svg::Color>()
            .min_dimensions(160, 160)
            .quiet_zone(true)
            .build(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inv(addr: &str) -> Invite {
        Invite {
            addr: addr.parse().unwrap(),
            pin: "0123456789abcdef01234567".into(),
            token: [1, 2, 3, 4, 5, 6],
        }
    }

    #[test]
    fn roundtrip_v4_v6() {
        for a in ["192.168.1.20:47231", "[fe80::1]:5000", "127.0.0.1:47100"] {
            let i = inv(a);
            let c = encode(&i);
            assert!(c.starts_with("OT1-"));
            assert_eq!(decode(&c).unwrap(), i);
            assert_eq!(decode(&c.to_lowercase().replace('-', " ")).unwrap(), i);
        }
        assert!(encode(&inv("192.168.1.20:47231")).len() < 60);
    }

    #[test]
    fn typos_and_garbage_are_refused() {
        let c = encode(&inv("192.168.1.20:47231"));
        let mut chars: Vec<char> = c.chars().collect();
        let i = 8;
        chars[i] = if chars[i] == 'A' { 'B' } else { 'A' };
        let typo: String = chars.into_iter().collect();
        assert_eq!(decode(&typo).unwrap_err().code, "code_typo");
        for g in [
            "",
            "OT1",
            "hello",
            "OT1-AAAA",
            "OT2-AAAAAAAAAAAAAAAAAAAAAAAAAA",
        ] {
            assert!(decode(g).is_err(), "{g}");
        }
    }
}
