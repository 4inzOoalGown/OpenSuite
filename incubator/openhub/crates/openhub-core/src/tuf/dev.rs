use std::collections::{BTreeMap, HashMap};
use std::num::NonZeroU64;
use std::path::{Path, PathBuf};

use aws_lc_rs::signature::Ed25519KeyPair;
use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use tough::editor::signed::SignedRole;
use tough::key_source::KeySource;
use tough::schema::decoded::{Decoded, Hex};
use tough::schema::{
    Hashes, KeyHolder, Metafile, Role, RoleKeys, RoleType, Root, Snapshot, Target, Targets,
    Timestamp,
};
use tough::sign::Sign;
use tough::TargetName;

use super::{run, TEST_MARKER};
use crate::catalog::{decode_secret, encode_secret, generate_key};
use crate::error::{Error, Result};

const SPEC: &str = "1.0.0";
pub const ROLES: [&str; 4] = ["root", "targets", "snapshot", "timestamp"];

#[derive(Debug)]
struct SeedKey(ed25519_dalek::SigningKey);

#[tough::async_trait]
impl KeySource for SeedKey {
    async fn as_sign(
        &self,
    ) -> std::result::Result<Box<dyn Sign>, Box<dyn std::error::Error + Send + Sync + 'static>>
    {
        Ok(Box::new(Ed25519KeyPair::from_seed_unchecked(
            &self.0.to_bytes(),
        )?))
    }

    async fn write(
        &self,
        _value: &str,
        _key_id_hex: &str,
    ) -> std::result::Result<(), Box<dyn std::error::Error + Send + Sync + 'static>> {
        Err("test keys are not written back".into())
    }
}

fn tuf_key(k: &ed25519_dalek::SigningKey) -> Result<(Decoded<Hex>, tough::schema::key::Key)> {
    let pair = Ed25519KeyPair::from_seed_unchecked(&k.to_bytes())
        .map_err(|e| Error::Invalid(format!("test key: {e}")))?;
    let key = pair.tuf_key();
    let id = key
        .key_id()
        .map_err(|e| Error::Invalid(format!("test key id: {e}")))?;
    Ok((id, key))
}

fn jiff(t: DateTime<Utc>) -> jiff::Timestamp {
    jiff::Timestamp::from_second(t.timestamp()).unwrap_or(jiff::Timestamp::UNIX_EPOCH)
}

fn nz(v: u64) -> Result<NonZeroU64> {
    NonZeroU64::new(v).ok_or_else(|| Error::Invalid("versions start at 1".into()))
}

fn role_type(name: &str) -> Result<RoleType> {
    match name {
        "root" => Ok(RoleType::Root),
        "targets" => Ok(RoleType::Targets),
        "snapshot" => Ok(RoleType::Snapshot),
        "timestamp" => Ok(RoleType::Timestamp),
        o => Err(Error::Invalid(format!("unknown role {o}"))),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RoleSpec {
    pub keys: Vec<String>,
    pub threshold: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Written {
    pub version: u64,
    pub length: u64,
    pub sha256: String,
}

#[derive(Debug, Clone, Default)]
pub struct Opts {
    pub signers: Option<Vec<String>>,
    pub version: Option<u64>,
    pub expires: Option<DateTime<Utc>>,
    pub no_hashes: bool,
}

impl Opts {
    pub fn signed_by(keys: &[&str]) -> Opts {
        Opts {
            signers: Some(keys.iter().map(|s| s.to_string()).collect()),
            ..Opts::default()
        }
    }

    pub fn version(v: u64) -> Opts {
        Opts {
            version: Some(v),
            ..Opts::default()
        }
    }

    pub fn expires(t: DateTime<Utc>) -> Opts {
        Opts {
            expires: Some(t),
            ..Opts::default()
        }
    }
}

#[derive(Debug, Clone)]
pub struct Options {
    pub consistent: bool,
    pub root_keys: Vec<ed25519_dalek::SigningKey>,
    pub root_threshold: u64,
    pub generated_root_keys: usize,
    pub targets_keys: usize,
    pub targets_threshold: u64,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            consistent: true,
            root_keys: vec![],
            root_threshold: 2,
            generated_root_keys: 3,
            targets_keys: 3,
            targets_threshold: 2,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DevRepo {
    #[serde(skip)]
    pub dir: PathBuf,
    pub warning: String,
    pub consistent: bool,
    pub keys: BTreeMap<String, String>,
    pub roles: BTreeMap<String, RoleSpec>,
    pub root_version: u64,
    pub targets: BTreeMap<String, Written>,
    pub written: BTreeMap<String, Written>,
}

impl DevRepo {
    pub fn create(dir: &Path, o: Options) -> Result<DevRepo> {
        if dir.join("dev-repo.json").exists() {
            return Err(Error::Refused(format!(
                "{} already holds a test repository",
                dir.display()
            )));
        }
        let mut r = DevRepo {
            dir: dir.to_path_buf(),
            warning: "Test repository with keys generated for tests. Never use these keys or this repository for a real catalogue.".into(),
            consistent: o.consistent,
            keys: BTreeMap::new(),
            roles: BTreeMap::new(),
            root_version: 1,
            targets: BTreeMap::new(),
            written: BTreeMap::new(),
        };
        let mut root_names = vec![];
        for (i, k) in o.root_keys.iter().enumerate() {
            let n = format!("legacy{}", i + 1);
            r.keys.insert(n.clone(), encode_secret(k));
            root_names.push(n);
        }
        for i in 0..o.generated_root_keys {
            root_names.push(r.new_key(&format!("root{}", i + 1)));
        }
        let targets: Vec<String> = (0..o.targets_keys)
            .map(|i| r.new_key(&format!("targets{}", i + 1)))
            .collect();
        let snapshot = vec![r.new_key("snapshot1")];
        let timestamp = vec![r.new_key("timestamp1")];
        r.roles.insert(
            "root".into(),
            RoleSpec {
                keys: root_names,
                threshold: o.root_threshold,
            },
        );
        r.roles.insert(
            "targets".into(),
            RoleSpec {
                keys: targets,
                threshold: o.targets_threshold,
            },
        );
        r.roles.insert(
            "snapshot".into(),
            RoleSpec {
                keys: snapshot,
                threshold: 1,
            },
        );
        r.roles.insert(
            "timestamp".into(),
            RoleSpec {
                keys: timestamp,
                threshold: 1,
            },
        );
        std::fs::create_dir_all(r.metadata_dir())?;
        std::fs::create_dir_all(r.targets_dir())?;
        r.write_root(None, None)?;
        r.save()?;
        Ok(r)
    }

    pub fn open(dir: &Path) -> Result<DevRepo> {
        let mut r: DevRepo = serde_json::from_slice(&std::fs::read(dir.join("dev-repo.json"))?)?;
        r.dir = dir.to_path_buf();
        Ok(r)
    }

    pub fn save(&self) -> Result<()> {
        std::fs::write(
            self.dir.join("dev-repo.json"),
            serde_json::to_vec_pretty(self)?,
        )?;
        Ok(())
    }

    pub fn repo_dir(&self) -> PathBuf {
        self.dir.join("repo")
    }

    pub fn metadata_dir(&self) -> PathBuf {
        self.repo_dir().join("metadata")
    }

    pub fn targets_dir(&self) -> PathBuf {
        self.repo_dir().join("targets")
    }

    pub fn source(&self) -> String {
        self.repo_dir().display().to_string()
    }

    pub fn new_key(&mut self, name: &str) -> String {
        self.keys
            .insert(name.to_string(), encode_secret(&generate_key()));
        name.to_string()
    }

    fn key(&self, name: &str) -> Result<ed25519_dalek::SigningKey> {
        decode_secret(
            self.keys
                .get(name)
                .ok_or_else(|| Error::NotFound(format!("test key {name}")))?,
        )
    }

    pub fn role_keys(&self, role: &str) -> Vec<String> {
        self.roles
            .get(role)
            .map(|r| r.keys.clone())
            .unwrap_or_default()
    }

    pub fn root_file(&self, version: u64) -> PathBuf {
        self.metadata_dir().join(format!("{version}.root.json"))
    }

    pub fn file_name(&self, role: &str, version: u64) -> String {
        match role {
            "root" => format!("{version}.root.json"),
            "timestamp" => "timestamp.json".into(),
            r if self.consistent => format!("{version}.{r}.json"),
            r => format!("{r}.json"),
        }
    }

    fn build_root(&self, expires: DateTime<Utc>) -> Result<Root> {
        let mut keys = HashMap::new();
        let mut roles = HashMap::new();
        for (name, spec) in &self.roles {
            let mut ids = vec![];
            for k in &spec.keys {
                let (id, key) = tuf_key(&self.key(k)?)?;
                keys.insert(id.clone(), key);
                ids.push(id);
            }
            roles.insert(
                role_type(name)?,
                RoleKeys {
                    keyids: ids,
                    threshold: nz(spec.threshold)?,
                    _extra: HashMap::new(),
                },
            );
        }
        Ok(Root {
            spec_version: SPEC.into(),
            consistent_snapshot: self.consistent,
            version: nz(self.root_version)?,
            expires: jiff(expires),
            keys,
            roles,
            _extra: HashMap::from([(TEST_MARKER.to_string(), serde_json::Value::Bool(true))]),
        })
    }

    fn sign<T: Role + Serialize + Send + Sync + 'static>(
        &self,
        role: T,
        signers: &[String],
    ) -> Result<SignedRole<T>> {
        let mut holder = self.build_root(Utc::now() + Duration::days(1))?;
        let mut ids = vec![];
        let mut sources: Vec<Box<dyn KeySource>> = vec![];
        for s in signers {
            let k = self.key(s)?;
            let (id, key) = tuf_key(&k)?;
            holder.keys.insert(id.clone(), key);
            ids.push(id);
            sources.push(Box::new(SeedKey(k)));
        }
        holder.roles.insert(
            T::TYPE,
            RoleKeys {
                keyids: ids,
                threshold: NonZeroU64::MIN,
                _extra: HashMap::new(),
            },
        );
        let holder = KeyHolder::Root(holder);
        run(|| async move {
            SignedRole::new(
                role,
                &holder,
                &sources,
                &aws_lc_rs::rand::SystemRandom::new(),
            )
            .await
            .map_err(|e| Error::Invalid(format!("signing test metadata: {e}")))
        })
    }

    fn default_signers(&self, role: &str) -> Vec<String> {
        let spec = &self.roles[role];
        spec.keys
            .iter()
            .take(spec.threshold as usize)
            .cloned()
            .collect()
    }

    fn put(&mut self, role: &str, version: u64, buffer: &[u8], sha: &[u8]) -> Result<()> {
        std::fs::write(
            self.metadata_dir().join(self.file_name(role, version)),
            buffer,
        )?;
        if role == "root" {
            std::fs::write(self.metadata_dir().join("root.json"), buffer)?;
        }
        self.written.insert(
            role.into(),
            Written {
                version,
                length: buffer.len() as u64,
                sha256: hex::encode(sha),
            },
        );
        self.save()
    }

    pub fn write_root(
        &mut self,
        signers: Option<Vec<String>>,
        expires: Option<DateTime<Utc>>,
    ) -> Result<()> {
        let root = self.build_root(expires.unwrap_or_else(|| Utc::now() + Duration::days(365)))?;
        let signers = signers.unwrap_or_else(|| self.role_keys("root"));
        let s = self.sign(root, &signers)?;
        let v = self.root_version;
        self.put("root", v, s.buffer(), s.sha256())
    }

    pub fn rotate(
        &mut self,
        role: &str,
        keys: usize,
        threshold: u64,
        signers: Option<Vec<String>>,
    ) -> Result<Vec<String>> {
        role_type(role)?;
        let old_root = self.role_keys("root");
        let next = self.root_version + 1;
        let names: Vec<String> = (0..keys)
            .map(|i| self.new_key(&format!("{role}-v{next}-{}", i + 1)))
            .collect();
        self.roles.insert(
            role.into(),
            RoleSpec {
                keys: names.clone(),
                threshold,
            },
        );
        self.root_version = next;
        let signers = signers.unwrap_or_else(|| {
            let mut s = old_root.clone();
            for n in self.role_keys("root") {
                if !s.contains(&n) {
                    s.push(n);
                }
            }
            s
        });
        self.write_root(Some(signers), None)?;
        Ok(names)
    }

    pub fn add_target(&mut self, name: &str, data: &[u8]) -> Result<()> {
        let sha = crate::digest::sha256_hex(data);
        let file = if self.consistent {
            format!("{sha}.{name}")
        } else {
            name.to_string()
        };
        std::fs::write(self.targets_dir().join(file), data)?;
        self.targets.insert(
            name.into(),
            Written {
                version: 0,
                length: data.len() as u64,
                sha256: sha,
            },
        );
        self.save()
    }

    fn next(&self, role: &str, o: &Opts) -> u64 {
        o.version
            .unwrap_or_else(|| self.written.get(role).map(|w| w.version + 1).unwrap_or(1))
    }

    pub fn write_targets(&mut self, o: Opts) -> Result<()> {
        let v = self.next("targets", &o);
        let mut t = Targets::new(
            SPEC.into(),
            nz(v)?,
            jiff(o.expires.unwrap_or_else(|| Utc::now() + Duration::days(90))),
        );
        for (name, w) in &self.targets {
            t.targets.insert(
                TargetName::new(name.as_str()).map_err(|e| Error::Invalid(e.to_string()))?,
                Target {
                    length: w.length,
                    hashes: Hashes {
                        sha256: hex::decode(&w.sha256)
                            .map_err(|e| Error::Invalid(e.to_string()))?
                            .into(),
                        _extra: HashMap::new(),
                    },
                    custom: HashMap::new(),
                    _extra: HashMap::new(),
                },
            );
        }
        let signers = o
            .signers
            .clone()
            .unwrap_or_else(|| self.default_signers("targets"));
        let s = self.sign(t, &signers)?;
        self.put("targets", v, s.buffer(), s.sha256())
    }

    fn meta(&self, role: &str, no_hashes: bool) -> Result<Metafile> {
        let w = self
            .written
            .get(role)
            .ok_or_else(|| Error::NotFound(format!("no {role} metadata written yet")))?;
        Ok(Metafile {
            length: (!no_hashes).then_some(w.length),
            hashes: (!no_hashes)
                .then(|| -> Result<Hashes> {
                    Ok(Hashes {
                        sha256: hex::decode(&w.sha256)
                            .map_err(|e| Error::Invalid(e.to_string()))?
                            .into(),
                        _extra: HashMap::new(),
                    })
                })
                .transpose()?,
            version: nz(w.version)?,
            _extra: HashMap::new(),
        })
    }

    pub fn write_snapshot(&mut self, o: Opts) -> Result<()> {
        let v = self.next("snapshot", &o);
        let mut s = Snapshot::new(
            SPEC.into(),
            nz(v)?,
            jiff(o.expires.unwrap_or_else(|| Utc::now() + Duration::days(7))),
        );
        s.meta
            .insert("targets.json".into(), self.meta("targets", o.no_hashes)?);
        let signers = o
            .signers
            .clone()
            .unwrap_or_else(|| self.default_signers("snapshot"));
        let signed = self.sign(s, &signers)?;
        self.put("snapshot", v, signed.buffer(), signed.sha256())
    }

    pub fn write_timestamp(&mut self, o: Opts) -> Result<()> {
        let v = self.next("timestamp", &o);
        let mut t = Timestamp::new(
            SPEC.into(),
            nz(v)?,
            jiff(o.expires.unwrap_or_else(|| Utc::now() + Duration::days(1))),
        );
        t.meta
            .insert("snapshot.json".into(), self.meta("snapshot", o.no_hashes)?);
        let signers = o
            .signers
            .clone()
            .unwrap_or_else(|| self.default_signers("timestamp"));
        let signed = self.sign(t, &signers)?;
        self.put("timestamp", v, signed.buffer(), signed.sha256())
    }

    pub fn publish(&mut self) -> Result<()> {
        self.write_targets(Opts::default())?;
        self.write_snapshot(Opts::default())?;
        self.write_timestamp(Opts::default())
    }

    pub fn read(&self, role: &str, version: u64) -> Result<Vec<u8>> {
        Ok(std::fs::read(
            self.metadata_dir().join(self.file_name(role, version)),
        )?)
    }

    pub fn current(&self, role: &str) -> Result<Vec<u8>> {
        let v = if role == "root" {
            self.root_version
        } else {
            self.written
                .get(role)
                .map(|w| w.version)
                .ok_or_else(|| Error::NotFound(format!("no {role} metadata written yet")))?
        };
        self.read(role, v)
    }

    pub fn current_target(&self, name: &str) -> Result<Vec<u8>> {
        let w = self
            .targets
            .get(name)
            .ok_or_else(|| Error::NotFound(format!("target {name}")))?;
        let file = if self.consistent {
            format!("{}.{name}", w.sha256)
        } else {
            name.to_string()
        };
        Ok(std::fs::read(self.targets_dir().join(file))?)
    }

    pub fn root_bytes(&self) -> Result<Vec<u8>> {
        self.read("root", 1)
    }
}
