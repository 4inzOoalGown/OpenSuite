use crate::{hex, Error, Result};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use std::path::Path;

pub const KEY_FILE: &str = "device-key.pem";

pub struct Identity {
    pub key_pem: String,
    pub cert: CertificateDer<'static>,
    pub fingerprint: String,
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
        let params = rcgen::CertificateParams::new(vec!["opentransfer".to_string()])
            .map_err(|e| Error::new("identity", e.to_string()))?;
        let cert = params
            .self_signed(&kp)
            .map_err(|e| Error::new("identity", e.to_string()))?;
        let cert = cert.der().clone();
        let fingerprint = fingerprint_of(&cert)?;
        Ok(Identity {
            key_pem,
            cert,
            fingerprint,
        })
    }

    pub fn generate() -> Result<Identity> {
        let kp = rcgen::KeyPair::generate_for(&rcgen::PKCS_ED25519)
            .map_err(|e| Error::new("identity", e.to_string()))?;
        Identity::from_pem(kp.serialize_pem())
    }

    pub fn key_der(&self) -> PrivateKeyDer<'static> {
        let kp = rcgen::KeyPair::from_pem(&self.key_pem).expect("key parsed before");
        PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(kp.serialize_der()))
    }
}

pub fn fingerprint_of(cert: &[u8]) -> Result<String> {
    use x509_parser::prelude::FromDer;
    let (_, c) = x509_parser::certificate::X509Certificate::from_der(cert)
        .map_err(|_| Error::new("bad_certificate", "certificate not readable"))?;
    Ok(hex(blake3::hash(c.public_key().raw).as_bytes()))
}

pub fn short(fp: &str) -> String {
    fp.chars()
        .take(16)
        .collect::<Vec<_>>()
        .chunks(4)
        .map(|c| c.iter().collect::<String>())
        .collect::<Vec<_>>()
        .join(" ")
        .to_uppercase()
}

pub fn sas(a: &str, b: &str) -> String {
    let (x, y) = if a <= b { (a, b) } else { (b, a) };
    let mut h = blake3::Hasher::new_derive_key("opentransfer 2026 pairing verification v1");
    h.update(x.as_bytes());
    h.update(b"|");
    h.update(y.as_bytes());
    let out = h.finalize();
    let n = u32::from_be_bytes(out.as_bytes()[..4].try_into().unwrap()) % 1_000_000;
    format!("{:03} {:03}", n / 1000, n % 1000)
}

pub fn valid_fingerprint(fp: &str) -> bool {
    fp.len() == 64
        && fp
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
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
    fn key_is_stable_and_private() {
        let d = tempfile::tempdir().unwrap();
        let a = Identity::load_or_create(d.path()).unwrap();
        let b = Identity::load_or_create(d.path()).unwrap();
        assert_eq!(a.fingerprint, b.fingerprint);
        assert!(valid_fingerprint(&a.fingerprint));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let m = std::fs::metadata(d.path().join(KEY_FILE)).unwrap();
            assert_eq!(m.permissions().mode() & 0o777, 0o600);
        }
        let c = Identity::generate().unwrap();
        assert_ne!(a.fingerprint, c.fingerprint);
    }

    #[test]
    fn sas_is_symmetric() {
        let a = "a".repeat(64);
        let b = "b".repeat(64);
        assert_eq!(sas(&a, &b), sas(&b, &a));
        assert_eq!(sas(&a, &b).len(), 7);
        assert_ne!(sas(&a, &b), sas(&a, &"c".repeat(64)));
    }
}
