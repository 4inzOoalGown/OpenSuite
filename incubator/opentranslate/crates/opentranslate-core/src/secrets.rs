use crate::{Error, Result};
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};

pub const SERVICE: &str = "org.openecosystem.opentranslate";
pub const PLAINTEXT_FILE: &str = "credentials-PLAINTEXT.json";
pub const WARNING: &str = "PLAINTEXT: translation API keys in this file are NOT encrypted. OpenTranslate writes it only when the system keychain is not available and you agreed. Protect or delete this file.";

pub trait Backend: Send + Sync {
    fn get(&self, account: &str) -> Result<Option<String>>;
    fn set(&self, account: &str, value: &str) -> Result<()>;
    fn delete(&self, account: &str) -> Result<()>;
}

pub struct Keychain {
    pub disabled: bool,
}

fn kc_err(e: keyring::Error) -> Error {
    let detail = match &e {
        keyring::Error::PlatformFailure(_) => "the keychain service failed",
        keyring::Error::NoStorageAccess(_) => "no keychain service is available",
        keyring::Error::NoEntry => "no entry",
        _ => "keychain error",
    };
    Error::new("keychain_unavailable", format!("system keychain: {detail}")).with("detail", detail)
}

impl Keychain {
    fn entry(&self, account: &str) -> Result<keyring::Entry> {
        if self.disabled {
            return Err(Error::new(
                "keychain_unavailable",
                "system keychain: disabled by OPENTRANSLATE_NO_KEYCHAIN",
            )
            .with("detail", "disabled by OPENTRANSLATE_NO_KEYCHAIN"));
        }
        keyring::Entry::new(SERVICE, account).map_err(kc_err)
    }
}

impl Backend for Keychain {
    fn get(&self, account: &str) -> Result<Option<String>> {
        match self.entry(account)?.get_password() {
            Ok(v) => Ok(Some(v)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(kc_err(e)),
        }
    }
    fn set(&self, account: &str, value: &str) -> Result<()> {
        let e = self.entry(account)?;
        e.set_password(value).map_err(kc_err)?;
        match e.get_password() {
            Ok(v) if v == value => Ok(()),
            _ => Err(Error::new(
                "keychain_unavailable",
                "system keychain: the stored value could not be read back",
            )
            .with("detail", "read back failed")),
        }
    }
    fn delete(&self, account: &str) -> Result<()> {
        match self.entry(account)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(kc_err(e)),
        }
    }
}

pub struct PlainFile {
    pub path: PathBuf,
}

impl PlainFile {
    pub fn new(data: &Path) -> PlainFile {
        PlainFile {
            path: data.join(PLAINTEXT_FILE),
        }
    }
    fn load(&self) -> Result<Map<String, Value>> {
        match std::fs::read(&self.path) {
            Ok(b) => {
                let v: Value = serde_json::from_slice(&b).map_err(|_| {
                    Error::new(
                        "secrets_corrupt",
                        "the plaintext credential file is not readable",
                    )
                    .with("path", self.path.display().to_string())
                })?;
                Ok(v["secrets"].as_object().cloned().unwrap_or_default())
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Map::new()),
            Err(e) => Err(Error::io(&self.path, &e)),
        }
    }
    fn save(&self, m: Map<String, Value>) -> Result<()> {
        if m.is_empty() {
            return match std::fs::remove_file(&self.path) {
                Ok(()) => Ok(()),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
                Err(e) => Err(Error::io(&self.path, &e)),
            };
        }
        let body = serde_json::to_vec_pretty(&json!({ "warning": WARNING, "secrets": m }))
            .unwrap_or_default();
        let tmp = self.path.with_extension("tmp");
        write_private(&tmp, &body).map_err(|e| Error::io(&tmp, &e))?;
        std::fs::rename(&tmp, &self.path).map_err(|e| Error::io(&self.path, &e))
    }
    pub fn exists(&self) -> bool {
        self.path.exists()
    }
}

#[cfg(unix)]
fn write_private(p: &Path, body: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(p)?;
    f.set_permissions(std::fs::Permissions::from_mode(0o600))?;
    f.write_all(body)?;
    f.sync_all()
}

#[cfg(not(unix))]
fn write_private(p: &Path, body: &[u8]) -> std::io::Result<()> {
    std::fs::write(p, body)
}

impl Backend for PlainFile {
    fn get(&self, account: &str) -> Result<Option<String>> {
        Ok(self
            .load()?
            .get(account)
            .and_then(|v| v.as_str())
            .map(str::to_string))
    }
    fn set(&self, account: &str, value: &str) -> Result<()> {
        let mut m = self.load()?;
        m.insert(account.into(), Value::String(value.into()));
        self.save(m)
    }
    fn delete(&self, account: &str) -> Result<()> {
        let mut m = self.load()?;
        if m.remove(account).is_some() {
            self.save(m)?;
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Where {
    Keychain,
    File,
}

impl Where {
    pub fn as_str(self) -> &'static str {
        match self {
            Where::Keychain => "keychain",
            Where::File => "file",
        }
    }
    pub fn parse(s: &str) -> Option<Where> {
        match s {
            "keychain" => Some(Where::Keychain),
            "file" => Some(Where::File),
            _ => None,
        }
    }
}

pub struct Secrets {
    pub keychain: Box<dyn Backend>,
    pub file: PlainFile,
}

impl Secrets {
    pub fn system(data: &Path) -> Secrets {
        Secrets {
            keychain: Box::new(Keychain {
                disabled: std::env::var_os("OPENTRANSLATE_NO_KEYCHAIN").is_some(),
            }),
            file: PlainFile::new(data),
        }
    }
    pub fn backend(&self, w: Where) -> &dyn Backend {
        match w {
            Where::Keychain => self.keychain.as_ref(),
            Where::File => &self.file,
        }
    }
    pub fn store(&self, account: &str, value: &str, allow_plaintext: bool) -> Result<Where> {
        match self.keychain.set(account, value) {
            Ok(()) => {
                let _ = self.file.delete(account);
                Ok(Where::Keychain)
            }
            Err(e) if allow_plaintext => {
                let _ = e;
                self.file.set(account, value)?;
                Ok(Where::File)
            }
            Err(e) => Err(e),
        }
    }
}

impl Secrets {
    pub fn get(&self, account: &str) -> Result<Option<(String, Where)>> {
        if let Ok(Some(v)) = self.keychain.get(account) {
            return Ok(Some((v, Where::Keychain)));
        }
        Ok(self.file.get(account)?.map(|v| (v, Where::File)))
    }
    pub fn remove(&self, account: &str) -> Result<()> {
        let k = self.keychain.delete(account);
        self.file.delete(account)?;
        match k {
            Err(e) if e.code != "keychain_unavailable" => Err(e),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plaintext_needs_consent() {
        let d = tempfile::tempdir().unwrap();
        let s = Secrets {
            keychain: Box::new(Keychain { disabled: true }),
            file: PlainFile::new(d.path()),
        };
        assert_eq!(
            s.store("deepl", "k1", false).unwrap_err().code,
            "keychain_unavailable"
        );
        assert!(s.get("deepl").unwrap().is_none());
        assert_eq!(s.store("deepl", "k1", true).unwrap(), Where::File);
        assert_eq!(
            s.get("deepl").unwrap(),
            Some(("k1".to_string(), Where::File))
        );
        let raw = std::fs::read_to_string(d.path().join(PLAINTEXT_FILE)).unwrap();
        assert!(raw.contains("PLAINTEXT"));
        s.remove("deepl").unwrap();
        assert!(!s.file.exists());
    }
}
