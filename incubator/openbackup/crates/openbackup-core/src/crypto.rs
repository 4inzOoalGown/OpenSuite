use crate::{hex, unhex, Error, Result};
use chacha20poly1305::aead::{Aead, Payload};
use chacha20poly1305::{KeyInit, XChaCha20Poly1305, XNonce};
use serde::{Deserialize, Serialize};

pub const NONCE: usize = 24;
pub const TAG: usize = 16;
pub const OVERHEAD: usize = NONCE + TAG;
pub const MAX_M_COST: u32 = 1 << 20;
pub const MAX_T_COST: u32 = 10;
pub const MAX_P_COST: u32 = 16;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct KdfParams {
    pub m_cost: u32,
    pub t_cost: u32,
    pub p_cost: u32,
}

impl Default for KdfParams {
    fn default() -> Self {
        KdfParams {
            m_cost: 64 * 1024,
            t_cost: 3,
            p_cost: 1,
        }
    }
}

impl KdfParams {
    pub fn validate(&self) -> Result<()> {
        let bad = |m: String| {
            Err(Error::Refused(format!(
                "key derivation parameters refused: {m}"
            )))
        };
        if self.p_cost == 0 || self.p_cost > MAX_P_COST {
            return bad(format!(
                "parallelism {} is outside 1..={MAX_P_COST}",
                self.p_cost
            ));
        }
        if self.t_cost == 0 || self.t_cost > MAX_T_COST {
            return bad(format!(
                "{} passes is outside 1..={MAX_T_COST}",
                self.t_cost
            ));
        }
        if self.m_cost < 8 * self.p_cost || self.m_cost > MAX_M_COST {
            return bad(format!(
                "memory {} KiB is outside {}..={MAX_M_COST} KiB",
                self.m_cost,
                8 * self.p_cost
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Encryption {
    pub cipher: String,
    pub kdf: String,
    #[serde(flatten)]
    pub params: KdfParams,
    pub salt: String,
    pub key_nonce: String,
    pub key_ciphertext: String,
}

#[derive(Clone)]
pub struct Keys {
    enc: Option<XChaCha20Poly1305>,
    id_key: Option<[u8; 32]>,
    pub chunker_seed: u64,
}

impl Keys {
    pub fn plain() -> Keys {
        Keys {
            enc: None,
            id_key: None,
            chunker_seed: 0,
        }
    }

    pub fn encrypted(&self) -> bool {
        self.enc.is_some()
    }

    fn from_master(master: &[u8; 32]) -> Keys {
        let enc = blake3::derive_key("OpenBackup v1 data encryption key", master);
        let id = blake3::derive_key("OpenBackup v1 chunk id key", master);
        let seed = blake3::derive_key("OpenBackup v1 chunker seed", master);
        Keys {
            enc: Some(XChaCha20Poly1305::new_from_slice(&enc).expect("32 byte key")),
            id_key: Some(id),
            chunker_seed: u64::from_le_bytes(seed[..8].try_into().unwrap()),
        }
    }

    pub fn chunk_id(&self, data: &[u8]) -> [u8; 32] {
        match &self.id_key {
            Some(k) => *blake3::keyed_hash(k, data).as_bytes(),
            None => *blake3::hash(data).as_bytes(),
        }
    }

    pub fn seal(&self, plain: &[u8], aad: &[u8]) -> Vec<u8> {
        match &self.enc {
            None => plain.to_vec(),
            Some(c) => seal_with(c, plain, aad),
        }
    }

    pub fn open(&self, stored: &[u8], aad: &[u8]) -> Result<Vec<u8>> {
        match &self.enc {
            None => Ok(stored.to_vec()),
            Some(c) => open_with(c, stored, aad),
        }
    }
}

fn seal_with(c: &XChaCha20Poly1305, plain: &[u8], aad: &[u8]) -> Vec<u8> {
    let mut nonce = [0u8; NONCE];
    getrandom::fill(&mut nonce).expect("system random number generator");
    let ct = c
        .encrypt(&XNonce::from(nonce), Payload { msg: plain, aad })
        .expect("encryption");
    let mut out = Vec::with_capacity(NONCE + ct.len());
    out.extend_from_slice(&nonce);
    out.extend_from_slice(&ct);
    out
}

fn open_with(c: &XChaCha20Poly1305, stored: &[u8], aad: &[u8]) -> Result<Vec<u8>> {
    if stored.len() < OVERHEAD {
        return Err(Error::Corrupt("encrypted data is too short".into()));
    }
    let nonce = XNonce::try_from(&stored[..NONCE]).expect("24 byte nonce");
    c.decrypt(
        &nonce,
        Payload {
            msg: &stored[NONCE..],
            aad,
        },
    )
    .map_err(|_| Error::Corrupt("authentication failed (data damaged or wrong key)".into()))
}

fn kek(password: &str, salt: &[u8], p: &KdfParams) -> Result<XChaCha20Poly1305> {
    p.validate()?;
    if !(16..=64).contains(&salt.len()) {
        return Err(Error::Corrupt(
            "the repository key record is damaged (salt)".into(),
        ));
    }
    let params = argon2::Params::new(p.m_cost, p.t_cost, p.p_cost, Some(32))
        .map_err(|e| Error::Refused(format!("invalid key derivation parameters: {e}")))?;
    let a = argon2::Argon2::new(argon2::Algorithm::Argon2id, argon2::Version::V0x13, params);
    let mut out = [0u8; 32];
    a.hash_password_into(password.as_bytes(), salt, &mut out)
        .map_err(|e| Error::Refused(format!("key derivation failed: {e}")))?;
    Ok(XChaCha20Poly1305::new_from_slice(&out).expect("32 byte key"))
}

fn key_aad(repo_id: &str) -> Vec<u8> {
    format!("OpenBackup key v1 {repo_id}").into_bytes()
}

pub fn create(password: &str, params: KdfParams, repo_id: &str) -> Result<(Encryption, Keys)> {
    if password.is_empty() {
        return Err(Error::Refused("the password must not be empty".into()));
    }
    let mut master = [0u8; 32];
    let mut salt = [0u8; 16];
    getrandom::fill(&mut master).expect("system random number generator");
    getrandom::fill(&mut salt).expect("system random number generator");
    let k = kek(password, &salt, &params)?;
    let wrapped = seal_with(&k, &master, &key_aad(repo_id));
    let e = Encryption {
        cipher: "xchacha20poly1305".into(),
        kdf: "argon2id".into(),
        params,
        salt: hex(&salt),
        key_nonce: hex(&wrapped[..NONCE]),
        key_ciphertext: hex(&wrapped[NONCE..]),
    };
    Ok((e, Keys::from_master(&master)))
}

pub fn unlock(e: &Encryption, password: &str, repo_id: &str) -> Result<Keys> {
    if e.cipher != "xchacha20poly1305" || e.kdf != "argon2id" {
        return Err(Error::Refused(format!(
            "unsupported encryption {} / {}",
            e.cipher, e.kdf
        )));
    }
    let bad = || Error::Corrupt("the repository key record is damaged".into());
    let salt = unhex(&e.salt).ok_or_else(bad)?;
    let wrapped = wrapped_key(e).ok_or_else(bad)?;
    let k = kek(password, &salt, &e.params)?;
    let master = open_with(&k, &wrapped, &key_aad(repo_id))
        .map_err(|_| Error::Password("wrong password for this repository".into()))?;
    let master: [u8; 32] = master.try_into().map_err(|_| bad())?;
    Ok(Keys::from_master(&master))
}

fn wrapped_key(e: &Encryption) -> Option<Vec<u8>> {
    let mut w = unhex(&e.key_nonce)?;
    let ct = unhex(&e.key_ciphertext)?;
    if w.len() != NONCE || ct.len() != 32 + TAG {
        return None;
    }
    w.extend(ct);
    Some(w)
}

pub fn rewrap(e: &Encryption, old: &str, new: &str, repo_id: &str) -> Result<Encryption> {
    if new.is_empty() {
        return Err(Error::Refused("the password must not be empty".into()));
    }
    let salt = unhex(&e.salt).ok_or_else(|| Error::Corrupt("damaged salt".into()))?;
    let wrapped = wrapped_key(e)
        .ok_or_else(|| Error::Corrupt("the repository key record is damaged".into()))?;
    let master = open_with(&kek(old, &salt, &e.params)?, &wrapped, &key_aad(repo_id))
        .map_err(|_| Error::Password("wrong password for this repository".into()))?;
    let mut salt = [0u8; 16];
    getrandom::fill(&mut salt).expect("system random number generator");
    let w = seal_with(&kek(new, &salt, &e.params)?, &master, &key_aad(repo_id));
    Ok(Encryption {
        salt: hex(&salt),
        key_nonce: hex(&w[..NONCE]),
        key_ciphertext: hex(&w[NONCE..]),
        ..e.clone()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fast() -> KdfParams {
        KdfParams {
            m_cost: 64,
            t_cost: 1,
            p_cost: 1,
        }
    }

    #[test]
    fn wrap_unlock_and_seal() {
        let (e, k) = create("pw", fast(), "r1").unwrap();
        let k2 = unlock(&e, "pw", "r1").unwrap();
        assert_eq!(k.chunk_id(b"x"), k2.chunk_id(b"x"));
        assert_ne!(k.chunk_id(b"x"), *blake3::hash(b"x").as_bytes());
        assert_eq!(k.chunker_seed, k2.chunker_seed);
        assert!(matches!(unlock(&e, "nope", "r1"), Err(Error::Password(_))));
        assert!(matches!(
            unlock(&e, "pw", "other-repo"),
            Err(Error::Password(_))
        ));
        let s = k.seal(b"hello", b"aad");
        assert_eq!(s.len(), 5 + OVERHEAD);
        assert_ne!(k.seal(b"hello", b"aad"), s);
        assert_eq!(k2.open(&s, b"aad").unwrap(), b"hello");
        assert!(k2.open(&s, b"other").is_err());
        let mut bad = s.clone();
        bad[30] ^= 1;
        assert!(matches!(k2.open(&bad, b"aad"), Err(Error::Corrupt(_))));
        let e2 = rewrap(&e, "pw", "new", "r1").unwrap();
        assert!(unlock(&e2, "pw", "r1").is_err());
        assert_eq!(
            unlock(&e2, "new", "r1").unwrap().chunk_id(b"y"),
            k.chunk_id(b"y")
        );
        assert!(create("", fast(), "r").is_err());
    }

    #[test]
    fn nonces_are_random_and_never_repeat() {
        let (_, k) = create("pw", fast(), "r1").unwrap();
        let chunk = vec![7u8; 1 << 20];
        let a = k.seal(&chunk, b"id");
        let b = k.seal(&chunk, b"id");
        assert_ne!(a, b);
        assert_ne!(a[..NONCE], b[..NONCE]);
        assert_ne!(a[NONCE..], b[NONCE..]);
        assert_eq!(k.open(&a, b"id").unwrap(), chunk);
        assert_eq!(k.open(&b, b"id").unwrap(), chunk);
        let mut seen = std::collections::HashSet::new();
        for _ in 0..20_000 {
            let s = k.seal(b"same chunk", b"id");
            assert!(seen.insert(s[..NONCE].to_vec()), "nonce repeated");
        }
        let zero = seen.iter().filter(|n| n.iter().all(|b| *b == 0)).count();
        assert_eq!(zero, 0);
    }

    #[test]
    fn kdf_parameters_from_an_untrusted_config_are_bounded() {
        for (m, t, p) in [
            (4 << 20, 3, 1),
            (u32::MAX, 3, 1),
            (65536, 0, 1),
            (65536, 11, 1),
            (65536, u32::MAX, 1),
            (65536, 3, 0),
            (65536, 3, 17),
            (7, 1, 1),
        ] {
            let k = KdfParams {
                m_cost: m,
                t_cost: t,
                p_cost: p,
            };
            assert!(k.validate().is_err(), "{k:?}");
            assert!(create("pw", k.clone(), "r").is_err(), "{k:?}");
        }
        assert!(KdfParams::default().validate().is_ok());
        let (mut e, _) = create("pw", fast(), "r1").unwrap();
        e.params.m_cost = 64 << 20;
        let t = std::time::Instant::now();
        let r = unlock(&e, "pw", "r1");
        assert!(matches!(r, Err(Error::Refused(ref m)) if m.contains("memory")));
        assert!(t.elapsed().as_millis() < 500);
        let (mut e, _) = create("pw", fast(), "r1").unwrap();
        e.salt = "00".into();
        assert!(matches!(unlock(&e, "pw", "r1"), Err(Error::Corrupt(_))));
        let (mut e, _) = create("pw", fast(), "r1").unwrap();
        e.key_ciphertext.push_str("00");
        assert!(matches!(unlock(&e, "pw", "r1"), Err(Error::Corrupt(_))));
    }

    #[test]
    fn plain_keys_do_not_transform() {
        let k = Keys::plain();
        assert_eq!(k.seal(b"abc", b""), b"abc");
        assert_eq!(k.chunk_id(b"abc"), *blake3::hash(b"abc").as_bytes());
    }
}
