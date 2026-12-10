use crate::{Error, Result};
use chacha20poly1305::aead::{Aead, Payload};
use chacha20poly1305::{KeyInit, XChaCha20Poly1305, XNonce};
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

pub const KEY: usize = 32;
pub const SALT: usize = 32;
pub const NONCE: usize = 24;
pub const TAG: usize = 16;

pub const MIN_M_KIB: u32 = 8 * 1024;
pub const RECOMMENDED_M_KIB: u32 = 64 * 1024;
pub const MAX_M_KIB: u32 = 1024 * 1024;
pub const MIN_T: u32 = 1;
pub const MAX_T: u32 = 20;
pub const MIN_P: u32 = 1;
pub const MAX_P: u32 = 8;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub struct KdfParams {
    pub m_kib: u32,
    pub t: u32,
    pub p: u32,
}

impl Default for KdfParams {
    fn default() -> Self {
        KdfParams {
            m_kib: RECOMMENDED_M_KIB,
            t: 3,
            p: 1,
        }
    }
}

impl KdfParams {
    pub fn check_bounds(&self) -> Result<()> {
        let ok = (MIN_M_KIB..=MAX_M_KIB).contains(&self.m_kib)
            && (MIN_T..=MAX_T).contains(&self.t)
            && (MIN_P..=MAX_P).contains(&self.p)
            && self.m_kib >= 8 * self.p;
        if ok {
            Ok(())
        } else {
            Err(Error::new(
                "kdf_out_of_bounds",
                format!(
                    "key derivation parameters outside the accepted range (memory {MIN_M_KIB}..={MAX_M_KIB} KiB, passes {MIN_T}..={MAX_T}, lanes {MIN_P}..={MAX_P})"
                ),
            )
            .with("m_kib", self.m_kib)
            .with("t", self.t)
            .with("p", self.p))
        }
    }

    pub fn is_weak(&self) -> bool {
        self.m_kib < RECOMMENDED_M_KIB || self.t < 2
    }

    pub fn check_new(&self, allow_weak: bool) -> Result<()> {
        self.check_bounds()?;
        if self.is_weak() && !allow_weak {
            return Err(Error::new(
                "kdf_weak",
                "memory below 64 MiB or a single pass weakens protection against password guessing; confirm to use it",
            )
            .with("m_kib", self.m_kib)
            .with("t", self.t));
        }
        Ok(())
    }
}

pub type Key = Zeroizing<[u8; KEY]>;

pub fn fill_random(buf: &mut [u8]) {
    getrandom::fill(buf).expect("operating system random number generator unavailable");
}

pub fn random_key() -> Key {
    let mut k = Zeroizing::new([0u8; KEY]);
    fill_random(k.as_mut());
    k
}

pub fn derive(password: &[u8], salt: &[u8; SALT], p: &KdfParams) -> Result<Key> {
    p.check_bounds()?;
    let params = argon2::Params::new(p.m_kib, p.t, p.p, Some(KEY))
        .map_err(|_| Error::new("kdf_out_of_bounds", "invalid key derivation parameters"))?;
    let a = argon2::Argon2::new(argon2::Algorithm::Argon2id, argon2::Version::V0x13, params);
    let mut out = Zeroizing::new([0u8; KEY]);
    a.hash_password_into(password, salt, out.as_mut())
        .map_err(|_| Error::new("kdf_failed", "key derivation failed"))?;
    Ok(out)
}

fn cipher(key: &Key) -> XChaCha20Poly1305 {
    XChaCha20Poly1305::new_from_slice(key.as_ref()).expect("32 byte key")
}

pub fn seal(key: &Key, nonce: &[u8; NONCE], plain: &[u8], aad: &[u8]) -> Vec<u8> {
    cipher(key)
        .encrypt(&XNonce::from(*nonce), Payload { msg: plain, aad })
        .expect("encryption cannot fail for in-memory buffers")
}

pub fn open(
    key: &Key,
    nonce: &[u8; NONCE],
    sealed: &[u8],
    aad: &[u8],
) -> Option<Zeroizing<Vec<u8>>> {
    cipher(key)
        .decrypt(&XNonce::from(*nonce), Payload { msg: sealed, aad })
        .ok()
        .map(Zeroizing::new)
}

pub fn sha256(data: &[u8]) -> [u8; 32] {
    use sha2::Digest;
    sha2::Sha256::digest(data).into()
}

pub fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    use subtle::ConstantTimeEq;
    a.len() == b.len() && bool::from(a.ct_eq(b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn argon2id_is_deterministic_and_salted() {
        let p = KdfParams {
            m_kib: MIN_M_KIB,
            t: 1,
            p: 1,
        };
        let a = derive(b"pw", &[7u8; SALT], &p).unwrap();
        let b = derive(b"pw", &[7u8; SALT], &p).unwrap();
        let c = derive(b"pw", &[8u8; SALT], &p).unwrap();
        let d = derive(b"pW", &[7u8; SALT], &p).unwrap();
        assert_eq!(a.as_ref(), b.as_ref());
        assert_ne!(a.as_ref(), c.as_ref());
        assert_ne!(a.as_ref(), d.as_ref());
    }

    #[test]
    fn bounds() {
        assert!(KdfParams::default().check_new(false).is_ok());
        let weak = KdfParams {
            m_kib: MIN_M_KIB,
            t: 3,
            p: 1,
        };
        assert_eq!(weak.check_new(false).unwrap_err().code, "kdf_weak");
        assert!(weak.check_new(true).is_ok());
        for bad in [
            KdfParams {
                m_kib: 1024,
                t: 3,
                p: 1,
            },
            KdfParams {
                m_kib: MAX_M_KIB + 1,
                t: 3,
                p: 1,
            },
            KdfParams {
                m_kib: 65536,
                t: 0,
                p: 1,
            },
            KdfParams {
                m_kib: 65536,
                t: 21,
                p: 1,
            },
            KdfParams {
                m_kib: 65536,
                t: 3,
                p: 0,
            },
            KdfParams {
                m_kib: 65536,
                t: 3,
                p: 9,
            },
        ] {
            assert_eq!(bad.check_new(true).unwrap_err().code, "kdf_out_of_bounds");
            assert!(derive(b"x", &[0; SALT], &bad).is_err());
        }
    }

    #[test]
    fn aead_round_trip_and_aad_binding() {
        let k = random_key();
        let n = [3u8; NONCE];
        let s = seal(&k, &n, b"hello", b"aad");
        assert_eq!(s.len(), 5 + TAG);
        assert_eq!(open(&k, &n, &s, b"aad").unwrap().as_slice(), b"hello");
        assert!(open(&k, &n, &s, b"aaD").is_none());
        assert!(open(&random_key(), &n, &s, b"aad").is_none());
        let mut n2 = n;
        n2[0] ^= 1;
        assert!(open(&k, &n2, &s, b"aad").is_none());
        for i in 0..s.len() {
            let mut t = s.clone();
            t[i] ^= 0x80;
            assert!(open(&k, &n, &t, b"aad").is_none(), "byte {i}");
        }
    }

    #[test]
    fn constant_time_compare() {
        assert!(ct_eq(b"abc", b"abc"));
        assert!(!ct_eq(b"abc", b"abd"));
        assert!(!ct_eq(b"abc", b"abcd"));
    }
}
