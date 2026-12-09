use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use chrono::{DateTime, Utc};
use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use semver::Version;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

use crate::error::{Error, Result};

pub const SCHEMA: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum Channel {
    Stable,
    Experimental,
}

impl Channel {
    pub fn includes(self, other: Channel) -> bool {
        matches!(
            (self, other),
            (Channel::Experimental, _) | (Channel::Stable, Channel::Stable)
        )
    }
}

impl std::str::FromStr for Channel {
    type Err = Error;
    fn from_str(s: &str) -> Result<Self> {
        match s {
            "stable" => Ok(Channel::Stable),
            "experimental" => Ok(Channel::Experimental),
            _ => Err(Error::Invalid(format!("unknown channel {s}"))),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ArtifactKind {
    Zip,
    Msi,
    Nsis,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Artifact {
    pub platform: String,
    pub kind: ArtifactKind,
    pub url: String,
    pub size: u64,
    pub sha256: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entry: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub publisher: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Release {
    pub version: Version,
    pub channel: Channel,
    pub published: DateTime<Utc>,
    #[serde(default)]
    pub notes: String,
    pub artifacts: Vec<Artifact>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct App {
    pub id: String,
    pub name: String,
    pub category: String,
    pub summary: String,
    #[serde(default)]
    pub homepage: String,
    #[serde(default)]
    pub license: String,
    pub releases: Vec<Release>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Catalog {
    pub schema: u32,
    pub sequence: u64,
    pub issued: DateTime<Utc>,
    pub expires: DateTime<Utc>,
    pub apps: Vec<App>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KeySignature {
    pub key_id: String,
    pub sig: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SignedCatalog {
    pub payload: String,
    pub signatures: Vec<KeySignature>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrustedKey {
    pub key_id: String,
    pub public_key: String,
}

pub fn key_id(key: &VerifyingKey) -> String {
    use sha2::{Digest, Sha256};
    hex::encode(&Sha256::digest(key.as_bytes())[..8])
}

pub fn generate_key() -> SigningKey {
    let mut seed = [0u8; 32];
    rand::RngCore::fill_bytes(&mut rand::rngs::OsRng, &mut seed);
    SigningKey::from_bytes(&seed)
}

pub fn encode_public(key: &VerifyingKey) -> TrustedKey {
    TrustedKey {
        key_id: key_id(key),
        public_key: B64.encode(key.as_bytes()),
    }
}

pub fn decode_public(t: &TrustedKey) -> Result<VerifyingKey> {
    let raw = B64
        .decode(&t.public_key)
        .map_err(|_| Error::Invalid("public key is not base64".into()))?;
    let arr: [u8; 32] = raw
        .try_into()
        .map_err(|_| Error::Invalid("public key must be 32 bytes".into()))?;
    let key = VerifyingKey::from_bytes(&arr)
        .map_err(|_| Error::Invalid("public key is not a valid Ed25519 point".into()))?;
    if key_id(&key) != t.key_id {
        return Err(Error::Invalid(format!(
            "key id {} does not match public key",
            t.key_id
        )));
    }
    Ok(key)
}

pub fn encode_secret(key: &SigningKey) -> String {
    B64.encode(key.to_bytes())
}

pub fn decode_secret(s: &str) -> Result<SigningKey> {
    let raw = B64
        .decode(s.trim())
        .map_err(|_| Error::Invalid("secret key is not base64".into()))?;
    let arr: [u8; 32] = raw
        .try_into()
        .map_err(|_| Error::Invalid("secret key must be 32 bytes".into()))?;
    Ok(SigningKey::from_bytes(&arr))
}

impl Catalog {
    pub fn validate(&self) -> Result<()> {
        if self.schema != SCHEMA && self.schema != crate::tuf::CATALOG_SCHEMA {
            return Err(Error::Invalid(format!(
                "unsupported catalogue schema {}",
                self.schema
            )));
        }
        if self.expires <= self.issued {
            return Err(Error::Invalid(
                "catalogue expires before it was issued".into(),
            ));
        }
        let mut ids = HashSet::new();
        for app in &self.apps {
            if !valid_id(&app.id) {
                return Err(Error::Invalid(format!("invalid app id {:?}", app.id)));
            }
            if !ids.insert(&app.id) {
                return Err(Error::Invalid(format!("duplicate app id {}", app.id)));
            }
            let mut versions = HashSet::new();
            for r in &app.releases {
                if !versions.insert(&r.version) {
                    return Err(Error::Invalid(format!(
                        "{}: duplicate version {}",
                        app.id, r.version
                    )));
                }
                for a in &r.artifacts {
                    if a.sha256.len() != 64
                        || !a
                            .sha256
                            .bytes()
                            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
                    {
                        return Err(Error::Invalid(format!(
                            "{} {}: sha256 must be 64 lowercase hex digits",
                            app.id, r.version
                        )));
                    }
                    if !a.url.starts_with("https://") && !is_relative(&a.url) {
                        return Err(Error::Invalid(format!(
                            "{} {}: artifact url must be https or relative",
                            app.id, r.version
                        )));
                    }
                    if let Some(p) = &a.publisher {
                        if p.trim().is_empty() || p.len() > 256 || p.chars().any(char::is_control) {
                            return Err(Error::Invalid(format!(
                                "{} {}: publisher must be a non-empty certificate subject name",
                                app.id, r.version
                            )));
                        }
                    }
                    if let Some(e) = &a.entry {
                        if !safe_relative_path(e) {
                            return Err(Error::Invalid(format!(
                                "{} {}: unsafe entry path {e}",
                                app.id, r.version
                            )));
                        }
                    }
                }
            }
        }
        Ok(())
    }

    pub fn app(&self, id: &str) -> Option<&App> {
        self.apps.iter().find(|a| a.id == id)
    }

    pub fn sign(&self, keys: &[&SigningKey]) -> Result<SignedCatalog> {
        self.validate()?;
        let bytes = serde_json::to_vec(self)?;
        let signatures = keys
            .iter()
            .map(|k| KeySignature {
                key_id: key_id(&k.verifying_key()),
                sig: B64.encode(k.sign(&bytes).to_bytes()),
            })
            .collect();
        Ok(SignedCatalog {
            payload: B64.encode(&bytes),
            signatures,
        })
    }
}

impl App {
    pub fn latest(&self, channel: Channel, platform: &str) -> Option<&Release> {
        self.releases
            .iter()
            .filter(|r| channel.includes(r.channel) && r.artifact_for(platform).is_some())
            .max_by(|a, b| a.version.cmp(&b.version))
    }

    pub fn release(&self, v: &Version) -> Option<&Release> {
        self.releases.iter().find(|r| &r.version == v)
    }
}

impl Release {
    pub fn artifact_for(&self, platform: &str) -> Option<&Artifact> {
        self.artifacts.iter().find(|a| a.platform == platform)
    }
}

pub struct VerifyPolicy<'a> {
    pub trusted: &'a [TrustedKey],
    pub threshold: usize,
    pub now: DateTime<Utc>,
    pub min_sequence: u64,
}

impl SignedCatalog {
    pub fn verify(&self, policy: &VerifyPolicy) -> Result<Catalog> {
        self.verify_keys(policy).map(|(c, _)| c)
    }

    pub fn verify_keys(&self, policy: &VerifyPolicy) -> Result<(Catalog, Vec<String>)> {
        if policy.threshold == 0 {
            return Err(Error::Invalid(
                "signature threshold must be at least 1".into(),
            ));
        }
        let keys: BTreeMap<String, VerifyingKey> = policy
            .trusted
            .iter()
            .map(|t| Ok((t.key_id.clone(), decode_public(t)?)))
            .collect::<Result<_>>()?;
        let bytes = B64
            .decode(&self.payload)
            .map_err(|_| Error::Signature("payload is not base64".into()))?;
        let mut good = HashSet::new();
        for s in &self.signatures {
            let Some(key) = keys.get(&s.key_id) else {
                continue;
            };
            let raw = B64
                .decode(&s.sig)
                .map_err(|_| Error::Signature("signature is not base64".into()))?;
            let arr: [u8; 64] = raw
                .try_into()
                .map_err(|_| Error::Signature("signature must be 64 bytes".into()))?;
            if key.verify(&bytes, &Signature::from_bytes(&arr)).is_ok() {
                good.insert(s.key_id.clone());
            }
        }
        if good.len() < policy.threshold {
            return Err(Error::Signature(format!(
                "{} valid signature(s) from trusted keys, {} required",
                good.len(),
                policy.threshold
            )));
        }
        let cat: Catalog = serde_json::from_slice(&bytes)?;
        if cat.schema != SCHEMA {
            return Err(Error::Invalid(format!(
                "a signed catalogue must have schema {SCHEMA}, got {}",
                cat.schema
            )));
        }
        cat.validate()?;
        if cat.expires <= policy.now {
            return Err(Error::Expired(cat.expires));
        }
        if cat.sequence < policy.min_sequence {
            return Err(Error::Rollback {
                got: cat.sequence,
                seen: policy.min_sequence,
            });
        }
        let mut ids: Vec<String> = good.into_iter().collect();
        ids.sort();
        Ok((cat, ids))
    }
}

pub fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

fn is_relative(url: &str) -> bool {
    !url.contains("://") && safe_relative_path(url)
}

pub fn safe_relative_path(p: &str) -> bool {
    let p = p.replace('\\', "/");
    !p.is_empty()
        && !p.starts_with('/')
        && !p.contains(':')
        && p.split('/').all(|c| !c.is_empty() && c != ".." && c != ".")
}
