use crate::{Error, Result};
use hmac::{Hmac, KeyInit, Mac};
use serde::Serialize;
use zeroize::Zeroizing;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Algorithm {
    #[serde(rename = "SHA1")]
    Sha1,
    #[serde(rename = "SHA256")]
    Sha256,
    #[serde(rename = "SHA512")]
    Sha512,
}

impl Algorithm {
    fn name(self) -> &'static str {
        match self {
            Algorithm::Sha1 => "SHA1",
            Algorithm::Sha256 => "SHA256",
            Algorithm::Sha512 => "SHA512",
        }
    }
}

pub struct Totp {
    secret: Zeroizing<Vec<u8>>,
    pub algorithm: Algorithm,
    pub digits: u32,
    pub period: u64,
    pub issuer: String,
    pub account: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Info {
    pub issuer: String,
    pub account: String,
    pub algorithm: Algorithm,
    pub digits: u32,
    pub period: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Code {
    pub code: String,
    pub period: u64,
    pub remaining: u64,
    pub digits: u32,
}

fn bad(reason: &str) -> Error {
    Error::new(
        "totp_invalid",
        format!("not a valid TOTP secret or otpauth URI ({reason})"),
    )
    .with("reason", reason)
}

fn pct_decode(s: &str) -> Result<String> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'%' if i + 2 < b.len() => {
                let h = std::str::from_utf8(&b[i + 1..i + 3]).map_err(|_| bad("encoding"))?;
                out.push(u8::from_str_radix(h, 16).map_err(|_| bad("encoding"))?);
                i += 3;
            }
            b'%' => return Err(bad("encoding")),
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            c => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8(out).map_err(|_| bad("encoding"))
}

fn pct_encode(s: &str) -> String {
    let mut o = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            o.push(b as char);
        } else {
            o.push_str(&format!("%{b:02X}"));
        }
    }
    o
}

fn decode_secret(s: &str) -> Result<Zeroizing<Vec<u8>>> {
    let clean: Zeroizing<String> = Zeroizing::new(
        s.chars()
            .filter(|c| !c.is_whitespace() && *c != '-' && *c != '=')
            .map(|c| c.to_ascii_uppercase())
            .collect(),
    );
    if clean.is_empty() {
        return Err(bad("secret_missing"));
    }
    let v = data_encoding::BASE32_NOPAD
        .decode(clean.as_bytes())
        .map_err(|_| bad("secret_not_base32"))?;
    if v.len() < 10 {
        return Err(bad("secret_too_short"));
    }
    if v.len() > 128 {
        return Err(bad("secret_too_long"));
    }
    Ok(Zeroizing::new(v))
}

impl Totp {
    pub fn new(secret: &[u8], algorithm: Algorithm, digits: u32, period: u64) -> Totp {
        Totp {
            secret: Zeroizing::new(secret.to_vec()),
            algorithm,
            digits,
            period,
            issuer: String::new(),
            account: String::new(),
        }
    }

    pub fn parse(input: &str) -> Result<Totp> {
        let input = input.trim();
        if input.len() > 4096 {
            return Err(bad("too_long"));
        }
        let lower = input.to_ascii_lowercase();
        if lower.starts_with("otpauth://hotp") {
            return Err(bad("hotp_not_supported"));
        }
        if !lower.starts_with("otpauth://") {
            let secret = decode_secret(input)?;
            return Ok(Totp {
                secret,
                algorithm: Algorithm::Sha1,
                digits: 6,
                period: 30,
                issuer: String::new(),
                account: String::new(),
            });
        }
        if !lower.starts_with("otpauth://totp/") {
            return Err(bad("not_totp"));
        }
        let rest = &input["otpauth://totp/".len()..];
        let (label, query) = rest.split_once('?').unwrap_or((rest, ""));
        let label = pct_decode(label)?;
        let (mut issuer, account) = match label.split_once(':') {
            Some((i, a)) => (i.trim().to_string(), a.trim().to_string()),
            None => (String::new(), label.trim().to_string()),
        };
        let mut secret = None;
        let mut algorithm = Algorithm::Sha1;
        let mut digits = 6;
        let mut period = 30;
        for pair in query.split('&').filter(|p| !p.is_empty()) {
            let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
            let v = Zeroizing::new(pct_decode(v)?);
            match k.to_ascii_lowercase().as_str() {
                "secret" => secret = Some(decode_secret(&v)?),
                "issuer" => issuer = v.trim().to_string(),
                "algorithm" => {
                    algorithm = match v.to_ascii_uppercase().as_str() {
                        "SHA1" => Algorithm::Sha1,
                        "SHA256" => Algorithm::Sha256,
                        "SHA512" => Algorithm::Sha512,
                        _ => return Err(bad("algorithm")),
                    }
                }
                "digits" => {
                    digits = v.parse().map_err(|_| bad("digits"))?;
                    if !(6..=8).contains(&digits) {
                        return Err(bad("digits"));
                    }
                }
                "period" => {
                    period = v.parse().map_err(|_| bad("period"))?;
                    if !(1..=300).contains(&period) {
                        return Err(bad("period"));
                    }
                }
                _ => {}
            }
        }
        let secret = secret.ok_or_else(|| bad("secret_missing"))?;
        if issuer.chars().count() > 200
            || account.chars().count() > 200
            || issuer.chars().chain(account.chars()).any(char::is_control)
        {
            return Err(bad("label"));
        }
        Ok(Totp {
            secret,
            algorithm,
            digits,
            period,
            issuer,
            account,
        })
    }

    pub fn to_uri(&self) -> String {
        let label = if self.issuer.is_empty() {
            pct_encode(&self.account)
        } else {
            format!("{}:{}", pct_encode(&self.issuer), pct_encode(&self.account))
        };
        let mut s = format!(
            "otpauth://totp/{label}?secret={}&algorithm={}&digits={}&period={}",
            data_encoding::BASE32_NOPAD.encode(&self.secret),
            self.algorithm.name(),
            self.digits,
            self.period
        );
        if !self.issuer.is_empty() {
            s.push_str("&issuer=");
            s.push_str(&pct_encode(&self.issuer));
        }
        s
    }

    pub fn info(&self) -> Info {
        Info {
            issuer: self.issuer.clone(),
            account: self.account.clone(),
            algorithm: self.algorithm,
            digits: self.digits,
            period: self.period,
        }
    }

    pub fn hotp(&self, counter: u64) -> String {
        let msg = counter.to_be_bytes();
        let mac: Zeroizing<Vec<u8>> = Zeroizing::new(match self.algorithm {
            Algorithm::Sha1 => {
                let mut m = <Hmac<sha1::Sha1> as KeyInit>::new_from_slice(&self.secret)
                    .expect("any key length");
                m.update(&msg);
                m.finalize().into_bytes().to_vec()
            }
            Algorithm::Sha256 => {
                let mut m = <Hmac<sha2::Sha256> as KeyInit>::new_from_slice(&self.secret)
                    .expect("any key length");
                m.update(&msg);
                m.finalize().into_bytes().to_vec()
            }
            Algorithm::Sha512 => {
                let mut m = <Hmac<sha2::Sha512> as KeyInit>::new_from_slice(&self.secret)
                    .expect("any key length");
                m.update(&msg);
                m.finalize().into_bytes().to_vec()
            }
        });
        let off = (mac[mac.len() - 1] & 0x0f) as usize;
        let bin = (u32::from(mac[off] & 0x7f) << 24)
            | (u32::from(mac[off + 1]) << 16)
            | (u32::from(mac[off + 2]) << 8)
            | u32::from(mac[off + 3]);
        let v = bin % 10u32.pow(self.digits);
        format!("{v:0width$}", width = self.digits as usize)
    }

    pub fn code(&self, unix_secs: u64) -> Code {
        Code {
            code: self.hotp(unix_secs / self.period),
            period: self.period,
            remaining: self.period - unix_secs % self.period,
            digits: self.digits,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const S1: &[u8] = b"12345678901234567890";
    const S256: &[u8] = b"12345678901234567890123456789012";
    const S512: &[u8] = b"1234567890123456789012345678901234567890123456789012345678901234";

    #[test]
    fn rfc4226_hotp_vectors() {
        let t = Totp::new(S1, Algorithm::Sha1, 6, 30);
        let want = [
            "755224", "287082", "359152", "969429", "338314", "254676", "287922", "162583",
            "399871", "520489",
        ];
        for (c, w) in want.iter().enumerate() {
            assert_eq!(t.hotp(c as u64), *w, "counter {c}");
        }
    }

    #[test]
    fn rfc6238_totp_vectors() {
        let times = [
            59u64,
            1111111109,
            1111111111,
            1234567890,
            2000000000,
            20000000000,
        ];
        let cases: [(&[u8], Algorithm, [&str; 6]); 3] = [
            (
                S1,
                Algorithm::Sha1,
                [
                    "94287082", "07081804", "14050471", "89005924", "69279037", "65353130",
                ],
            ),
            (
                S256,
                Algorithm::Sha256,
                [
                    "46119246", "68084774", "67062674", "91819424", "90698825", "77737706",
                ],
            ),
            (
                S512,
                Algorithm::Sha512,
                [
                    "90693936", "25091201", "99943326", "93441116", "38618901", "47863826",
                ],
            ),
        ];
        for (secret, alg, want) in cases {
            let t = Totp::new(secret, alg, 8, 30);
            for (time, w) in times.iter().zip(want) {
                assert_eq!(t.code(*time).code, w, "{alg:?} at {time}");
            }
        }
    }

    #[test]
    fn otpauth_parse_and_round_trip() {
        let t = Totp::parse("otpauth://totp/ACME%20Co:jane%40example.test?secret=JBSWY3DPEHPK3PXP&issuer=ACME%20Co&algorithm=SHA256&digits=8&period=60").unwrap();
        assert_eq!(t.issuer, "ACME Co");
        assert_eq!(t.account, "jane@example.test");
        assert_eq!(t.algorithm, Algorithm::Sha256);
        assert_eq!((t.digits, t.period), (8, 60));
        let u = t.to_uri();
        let t2 = Totp::parse(&u).unwrap();
        assert_eq!(t2.info(), t.info());
        assert_eq!(t2.hotp(7), t.hotp(7));
        let plain = Totp::parse("jbsw y3dp ehpk 3pxp").unwrap();
        assert_eq!(
            (plain.digits, plain.period, plain.algorithm),
            (6, 30, Algorithm::Sha1)
        );
        assert_eq!(
            plain.hotp(1),
            Totp::parse("JBSWY3DPEHPK3PXP").unwrap().hotp(1)
        );
        let c = plain.code(65);
        assert_eq!((c.remaining, c.period), (25, 30));
    }

    #[test]
    fn otpauth_rejects() {
        for (s, reason) in [
            (
                "otpauth://hotp/x?secret=JBSWY3DPEHPK3PXP&counter=1",
                "hotp_not_supported",
            ),
            ("otpauth://totp/x?issuer=y", "secret_missing"),
            ("otpauth://totp/x?secret=JBSWY3DP1!", "secret_not_base32"),
            ("otpauth://totp/x?secret=JBSWY3DP", "secret_too_short"),
            (
                "otpauth://totp/x?secret=JBSWY3DPEHPK3PXP&digits=9",
                "digits",
            ),
            (
                "otpauth://totp/x?secret=JBSWY3DPEHPK3PXP&period=0",
                "period",
            ),
            (
                "otpauth://totp/x?secret=JBSWY3DPEHPK3PXP&algorithm=MD5",
                "algorithm",
            ),
            ("otpauth://totp/x%zz?secret=JBSWY3DPEHPK3PXP", "encoding"),
            ("otpauth://other/x", "not_totp"),
            ("", "secret_missing"),
        ] {
            let e = Totp::parse(s).err().unwrap_or_else(|| panic!("{s}"));
            assert_eq!(e.params["reason"], reason, "{s}");
            assert!(!e.message.contains("JBSWY3DP"));
        }
    }
}
