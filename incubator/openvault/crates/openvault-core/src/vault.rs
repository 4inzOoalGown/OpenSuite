use crate::crypto::{self, KdfParams, Key, KEY, NONCE, SALT, TAG};
use crate::item::Item;
use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

pub const MAGIC: [u8; 8] = *b"OVLT\r\n\x1a\n";
pub const FORMAT_VERSION: u16 = 1;
pub const KDF_ARGON2ID: u8 = 1;
pub const CIPHER_XCHACHA20POLY1305: u8 = 1;
pub const ID_LEN: usize = 16;
pub const WRAPPED: usize = KEY + TAG;

pub const OFF_VERSION: usize = 8;
pub const OFF_KDF_ID: usize = 10;
pub const OFF_M: usize = 11;
pub const OFF_T: usize = 15;
pub const OFF_P: usize = 19;
pub const OFF_SALT_LEN: usize = 23;
pub const OFF_SALT: usize = 24;
pub const OFF_CIPHER: usize = OFF_SALT + SALT;
pub const OFF_ID: usize = OFF_CIPHER + 1;
pub const OFF_WRAP_NONCE: usize = OFF_ID + ID_LEN;
pub const OFF_WRAPPED: usize = OFF_WRAP_NONCE + NONCE;
pub const OFF_PAYLOAD_NONCE: usize = OFF_WRAPPED + WRAPPED;
pub const HEADER_LEN: usize = OFF_PAYLOAD_NONCE + NONCE;
pub const MAX_FILE: usize = 256 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Header {
    pub kdf: KdfParams,
    pub salt: [u8; SALT],
    pub vault_id: [u8; ID_LEN],
    pub wrap_nonce: [u8; NONCE],
    pub wrapped_key: [u8; WRAPPED],
    pub payload_nonce: [u8; NONCE],
}

impl Header {
    pub fn encode(&self) -> [u8; HEADER_LEN] {
        let mut h = [0u8; HEADER_LEN];
        h[..8].copy_from_slice(&MAGIC);
        h[OFF_VERSION..OFF_VERSION + 2].copy_from_slice(&FORMAT_VERSION.to_le_bytes());
        h[OFF_KDF_ID] = KDF_ARGON2ID;
        h[OFF_M..OFF_M + 4].copy_from_slice(&self.kdf.m_kib.to_le_bytes());
        h[OFF_T..OFF_T + 4].copy_from_slice(&self.kdf.t.to_le_bytes());
        h[OFF_P..OFF_P + 4].copy_from_slice(&self.kdf.p.to_le_bytes());
        h[OFF_SALT_LEN] = SALT as u8;
        h[OFF_SALT..OFF_SALT + SALT].copy_from_slice(&self.salt);
        h[OFF_CIPHER] = CIPHER_XCHACHA20POLY1305;
        h[OFF_ID..OFF_ID + ID_LEN].copy_from_slice(&self.vault_id);
        h[OFF_WRAP_NONCE..OFF_WRAP_NONCE + NONCE].copy_from_slice(&self.wrap_nonce);
        h[OFF_WRAPPED..OFF_WRAPPED + WRAPPED].copy_from_slice(&self.wrapped_key);
        h[OFF_PAYLOAD_NONCE..OFF_PAYLOAD_NONCE + NONCE].copy_from_slice(&self.payload_nonce);
        h
    }

    pub fn decode(b: &[u8]) -> Result<Header> {
        if b.len() < 8 || b[..8] != MAGIC {
            return Err(Error::new(
                "not_a_vault",
                "this file is not an OpenVault vault",
            ));
        }
        if b.len() < HEADER_LEN + TAG {
            return Err(damaged("truncated"));
        }
        let u32_at = |o: usize| u32::from_le_bytes(b[o..o + 4].try_into().expect("4 bytes"));
        let version = u16::from_le_bytes([b[OFF_VERSION], b[OFF_VERSION + 1]]);
        if version != FORMAT_VERSION {
            return Err(Error::new(
                "unsupported_version",
                format!("vault format version {version} is not supported (this OpenVault reads version {FORMAT_VERSION}); the file is newer or damaged"),
            )
            .with("version", version));
        }
        if b[OFF_KDF_ID] != KDF_ARGON2ID || b[OFF_CIPHER] != CIPHER_XCHACHA20POLY1305 {
            return Err(Error::new(
                "unsupported_algorithm",
                "the vault uses an unknown key derivation or cipher; the file is newer or damaged",
            )
            .with("kdf", b[OFF_KDF_ID])
            .with("cipher", b[OFF_CIPHER]));
        }
        if usize::from(b[OFF_SALT_LEN]) != SALT {
            return Err(damaged("header"));
        }
        let kdf = KdfParams {
            m_kib: u32_at(OFF_M),
            t: u32_at(OFF_T),
            p: u32_at(OFF_P),
        };
        if kdf.check_bounds().is_err() {
            return Err(damaged("kdf_params"));
        }
        let arr = |o: usize, n: usize| b[o..o + n].to_vec();
        Ok(Header {
            kdf,
            salt: arr(OFF_SALT, SALT).try_into().expect("salt"),
            vault_id: arr(OFF_ID, ID_LEN).try_into().expect("id"),
            wrap_nonce: arr(OFF_WRAP_NONCE, NONCE).try_into().expect("nonce"),
            wrapped_key: arr(OFF_WRAPPED, WRAPPED).try_into().expect("wrapped"),
            payload_nonce: arr(OFF_PAYLOAD_NONCE, NONCE).try_into().expect("nonce"),
        })
    }

    pub fn vault_id_hex(&self) -> String {
        crate::hex(&self.vault_id)
    }
}

fn wrap_aad(h: &[u8; HEADER_LEN]) -> &[u8] {
    &h[..OFF_WRAP_NONCE]
}

pub fn damaged(reason: &str) -> Error {
    Error::new("damaged", "the vault file is damaged or was modified").with("reason", reason)
}

pub fn wrong_password_or_damaged() -> Error {
    Error::new(
        "wrong_password_or_damaged",
        "wrong password, or the vault file is damaged",
    )
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Settings {
    pub lock_minutes: u32,
    pub clipboard_seconds: u32,
    pub lock_on_sleep: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            lock_minutes: 5,
            clipboard_seconds: 30,
            lock_on_sleep: true,
        }
    }
}

impl Settings {
    pub fn check(&self) -> Result<()> {
        if !(1..=720).contains(&self.lock_minutes) {
            return Err(Error::new("out_of_range", "lock after 1 to 720 minutes")
                .with("field", "lock_minutes")
                .with("min", 1)
                .with("max", 720));
        }
        if !(5..=600).contains(&self.clipboard_seconds) {
            return Err(
                Error::new("out_of_range", "clear the clipboard after 5 to 600 seconds")
                    .with("field", "clipboard_seconds")
                    .with("min", 5)
                    .with("max", 600),
            );
        }
        Ok(())
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Payload {
    pub format: u32,
    pub created: i64,
    pub items: Vec<Item>,
    pub folders: Vec<String>,
    pub settings: Settings,
}

pub struct Vault {
    pub header: Header,
    key: Key,
    pub payload: Payload,
}

fn random<const N: usize>() -> [u8; N] {
    let mut b = [0u8; N];
    crypto::fill_random(&mut b);
    b
}

fn wrap(key: &Key, kek: &Key, header: &mut Header) {
    header.wrap_nonce = random();
    let aad = header.encode();
    let w = crypto::seal(kek, &header.wrap_nonce, key.as_ref(), wrap_aad(&aad));
    header.wrapped_key.copy_from_slice(&w);
}

fn check_password(password: &str) -> Result<()> {
    if password.is_empty() {
        return Err(Error::required("password"));
    }
    if password.len() > 4096 {
        return Err(Error::new("too_long", "password: at most 4096 bytes")
            .with("field", "password")
            .with("max", 4096));
    }
    Ok(())
}

impl Vault {
    pub fn create(password: &str, kdf: KdfParams, now: i64) -> Result<Vault> {
        check_password(password)?;
        kdf.check_bounds()?;
        let mut header = Header {
            kdf,
            salt: random(),
            vault_id: random(),
            wrap_nonce: [0; NONCE],
            wrapped_key: [0; WRAPPED],
            payload_nonce: [0; NONCE],
        };
        let key = crypto::random_key();
        let kek = crypto::derive(password.as_bytes(), &header.salt, &header.kdf)?;
        wrap(&key, &kek, &mut header);
        Ok(Vault {
            header,
            key,
            payload: Payload {
                format: 1,
                created: now,
                ..Default::default()
            },
        })
    }

    pub fn seal(&mut self) -> Result<Vec<u8>> {
        self.header.payload_nonce = random();
        let head = self.header.encode();
        let plain = Zeroizing::new(
            serde_json::to_vec(&self.payload)
                .map_err(|_| Error::new("encode", "could not encode the vault"))?,
        );
        let ct = crypto::seal(&self.key, &self.header.payload_nonce, &plain, &head);
        let mut out = Vec::with_capacity(HEADER_LEN + ct.len());
        out.extend_from_slice(&head);
        out.extend_from_slice(&ct);
        Ok(out)
    }

    pub fn open(bytes: &[u8], password: &str) -> Result<Vault> {
        check_password(password)?;
        let header = Header::decode(bytes)?;
        let kek = crypto::derive(password.as_bytes(), &header.salt, &header.kdf)?;
        let key = unwrap(&header, &bytes[..HEADER_LEN], &kek)?;
        Self::open_with_key(bytes, header, key)
    }

    fn open_with_key(bytes: &[u8], header: Header, key: Key) -> Result<Vault> {
        let head: &[u8] = &bytes[..HEADER_LEN];
        let plain = crypto::open(&key, &header.payload_nonce, &bytes[HEADER_LEN..], head)
            .ok_or_else(|| damaged("payload"))?;
        let payload: Payload = serde_json::from_slice(&plain).map_err(|_| damaged("content"))?;
        if payload.format != 1 {
            return Err(damaged("content_format"));
        }
        Ok(Vault {
            header,
            key,
            payload,
        })
    }

    pub fn reopen(&self, bytes: &[u8]) -> Result<Vault> {
        let header = Header::decode(bytes)?;
        if header.vault_id != self.header.vault_id {
            return Err(Error::new(
                "other_vault",
                "the file belongs to another vault",
            ));
        }
        let key = Zeroizing::new(*self.key);
        Self::open_with_key(bytes, header, key)
    }

    pub fn verify_password(&self, password: &str) -> Result<bool> {
        check_password(password)?;
        let kek = crypto::derive(password.as_bytes(), &self.header.salt, &self.header.kdf)?;
        let aad = self.header.encode();
        match crypto::open(
            &kek,
            &self.header.wrap_nonce,
            &self.header.wrapped_key,
            wrap_aad(&aad),
        ) {
            Some(k) => Ok(crypto::ct_eq(&k, self.key.as_ref())),
            None => Ok(false),
        }
    }

    pub fn change_password(&mut self, new_password: &str, kdf: KdfParams) -> Result<()> {
        check_password(new_password)?;
        kdf.check_bounds()?;
        self.header.kdf = kdf;
        self.header.salt = random();
        let kek = crypto::derive(new_password.as_bytes(), &self.header.salt, &self.header.kdf)?;
        wrap(&self.key, &kek, &mut self.header);
        Ok(())
    }

    pub fn wipe(&mut self) {
        use zeroize::Zeroize;
        self.key.zeroize();
        self.payload.items.zeroize();
        self.payload.folders.zeroize();
    }
}

fn unwrap(header: &Header, head: &[u8], kek: &Key) -> Result<Key> {
    let k = crypto::open(
        kek,
        &header.wrap_nonce,
        &header.wrapped_key,
        &head[..OFF_WRAP_NONCE],
    )
    .ok_or_else(wrong_password_or_damaged)?;
    if k.len() != KEY {
        return Err(wrong_password_or_damaged());
    }
    let mut key = Zeroizing::new([0u8; KEY]);
    key.copy_from_slice(&k);
    Ok(key)
}

impl Drop for Vault {
    fn drop(&mut self) {
        self.wipe();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout() {
        assert_eq!(HEADER_LEN, 169);
        assert_eq!(OFF_WRAP_NONCE, 73);
    }

    #[test]
    fn wipe_zeroizes_key_and_items() {
        let kdf = KdfParams {
            m_kib: crypto::MIN_M_KIB,
            t: 1,
            p: 1,
        };
        let mut v = Vault::create("pw", kdf, 1).unwrap();
        let mut it = Item::new("a".into(), 1);
        it.password = "secret".into();
        v.payload.items.push(it);
        assert!(v.key.iter().any(|b| *b != 0));
        v.wipe();
        assert!(v.key.iter().all(|b| *b == 0));
        assert!(v.payload.items.is_empty());
    }
}
