use crate::{Error, Result};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use std::path::Path;

pub const KEY_FILE: &str = "device-key.pem";
pub const ID_LEN: usize = 52;

pub struct Identity {
    key_pem: String,
    pub cert: CertificateDer<'static>,
    pub id: String,
}

impl Identity {
    pub fn load_or_create(dir: &Path) -> Result<Identity> {
        std::fs::create_dir_all(dir).map_err(|e| Error::io(dir, &e))?;
        let path = dir.join(KEY_FILE);
        let pem = match std::fs::read_to_string(&path) {
            Ok(p) => p,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let kp = rcgen::KeyPair::generate_for(&rcgen::PKCS_ED25519)
                    .map_err(|e| Error::new("identity", e.to_string()))?;
                let pem = kp.serialize_pem();
                write_private(&path, pem.as_bytes())?;
                pem
            }
            Err(e) => return Err(Error::io(&path, &e)),
        };
        restrict(&path)?;
        Identity::from_pem(pem)
    }

    pub fn from_pem(key_pem: String) -> Result<Identity> {
        let kp = rcgen::KeyPair::from_pem(&key_pem)
            .map_err(|e| Error::new("identity", format!("device key unreadable: {e}")))?;
        let params = rcgen::CertificateParams::new(vec!["opensync".to_string()])
            .map_err(|e| Error::new("identity", e.to_string()))?;
        let cert = params
            .self_signed(&kp)
            .map_err(|e| Error::new("identity", e.to_string()))?;
        let cert = cert.der().clone();
        let id = device_id_of(&cert)?;
        Ok(Identity { key_pem, cert, id })
    }

    pub fn key_der(&self) -> PrivateKeyDer<'static> {
        let kp = rcgen::KeyPair::from_pem(&self.key_pem).expect("key parsed before");
        PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(kp.serialize_der()))
    }
}

pub fn device_id_of(cert: &[u8]) -> Result<String> {
    use x509_parser::prelude::FromDer;
    let (_, c) = x509_parser::certificate::X509Certificate::from_der(cert)
        .map_err(|_| Error::new("bad_certificate", "certificate not readable"))?;
    let h = blake3::Hasher::new_derive_key("opensync 2026 device id v1")
        .update(c.public_key().raw)
        .finalize();
    Ok(data_encoding::BASE32_NOPAD.encode(h.as_bytes()))
}

pub fn normalize(input: &str) -> Option<String> {
    let s: String = input
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .collect::<String>()
        .to_ascii_uppercase();
    if s.len() != ID_LEN {
        return None;
    }
    let raw = data_encoding::BASE32_NOPAD.decode(s.as_bytes()).ok()?;
    (raw.len() == 32 && data_encoding::BASE32_NOPAD.encode(&raw) == s).then_some(s)
}

pub fn grouped(id: &str) -> String {
    id.as_bytes()
        .chunks(4)
        .map(|c| String::from_utf8_lossy(c).into_owned())
        .collect::<Vec<_>>()
        .join("-")
}

pub fn short(id: &str) -> String {
    id.chars().take(7).collect()
}

fn write_private(path: &Path, bytes: &[u8]) -> Result<()> {
    use std::io::Write;
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600);
    }
    let mut f = o.open(path).map_err(|e| Error::io(path, &e))?;
    f.write_all(bytes).map_err(|e| Error::io(path, &e))?;
    f.sync_all().map_err(|e| Error::io(path, &e))
}

fn restrict(path: &Path) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let m = std::fs::metadata(path).map_err(|e| Error::io(path, &e))?;
        if m.permissions().mode() & 0o077 != 0 {
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))
                .map_err(|e| Error::io(path, &e))?;
        }
    }
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stable_id_and_format() {
        let d = tempfile::tempdir().unwrap();
        let a = Identity::load_or_create(d.path()).unwrap();
        let b = Identity::load_or_create(d.path()).unwrap();
        assert_eq!(a.id, b.id);
        assert_eq!(a.id.len(), ID_LEN);
        let g = grouped(&a.id);
        assert_eq!(g.len(), ID_LEN + 12);
        assert_eq!(normalize(&g.to_lowercase()), Some(a.id.clone()));
        assert_eq!(normalize(&a.id[..50]), None);
        let other = tempfile::tempdir().unwrap();
        assert_ne!(Identity::load_or_create(other.path()).unwrap().id, a.id);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let m = std::fs::metadata(d.path().join(KEY_FILE)).unwrap();
            assert_eq!(m.permissions().mode() & 0o777, 0o600);
        }
    }
}
