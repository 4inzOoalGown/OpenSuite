use std::collections::{BTreeMap, HashMap};
use std::future::Future;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use tough::schema::{Role, RoleKeys, RoleType, Root, Signed};
use tough::{
    FilesystemTransport, IntoVec, Limits, RepositoryLoader, TargetName, Transport, TransportError,
    TransportErrorKind, TransportStream,
};
use url::Url;

use crate::catalog::{App, Catalog, TrustedKey};
use crate::error::{Error, Result};
use crate::net::Network;
use crate::source::Source;

pub mod dev;
pub mod sample;

pub const CATALOG_TARGET: &str = "catalog.json";
pub const CATALOG_SCHEMA: u32 = 2;
pub const TEST_MARKER: &str = "x-openhub-test-repository";
const MAX_FILE: u64 = 16 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CatalogDocument {
    pub schema: u32,
    pub issued: DateTime<Utc>,
    pub apps: Vec<App>,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Versions {
    pub root: u64,
    pub timestamp: u64,
    pub snapshot: u64,
    pub targets: u64,
}

impl std::fmt::Display for Versions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "root {}, timestamp {}, snapshot {}, targets {}",
            self.root, self.timestamp, self.snapshot, self.targets
        )
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RoleState {
    pub version: u64,
    pub expires: DateTime<Utc>,
    pub keys: Vec<String>,
    pub threshold: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TufState {
    pub source: String,
    pub root: RoleState,
    pub timestamp: RoleState,
    pub snapshot: RoleState,
    pub targets: RoleState,
    pub consistent_snapshot: bool,
    pub root_sha256: String,
    pub catalog_sha256: String,
    pub catalog_length: u64,
    pub signed_by: Vec<String>,
    pub verified_at: DateTime<Utc>,
    #[serde(default)]
    pub test_repository: bool,
}

impl TufState {
    pub fn versions(&self) -> Versions {
        Versions {
            root: self.root.version,
            timestamp: self.timestamp.version,
            snapshot: self.snapshot.version,
            targets: self.targets.version,
        }
    }

    pub fn expires(&self) -> DateTime<Utc> {
        [
            self.root.expires,
            self.timestamp.expires,
            self.snapshot.expires,
            self.targets.expires,
        ]
        .into_iter()
        .min()
        .unwrap_or(self.timestamp.expires)
    }
}

pub struct Loaded {
    pub state: TufState,
    pub catalog: Catalog,
    pub base: Source,
}

#[derive(Debug, Clone)]
pub struct RepoUrls {
    pub metadata: Url,
    pub targets: Url,
}

pub fn repo_urls(source: &str) -> Result<RepoUrls> {
    let base = if source.starts_with("https://") {
        let mut s = source.to_string();
        if !s.ends_with('/') {
            s.push('/');
        }
        Url::parse(&s).map_err(|e| Error::Invalid(format!("repository address {source}: {e}")))?
    } else if source.contains("://") {
        return Err(Error::Refused(format!(
            "only https:// or local folders are allowed as repositories, got {source}"
        )));
    } else {
        let p = std::path::absolute(source)?;
        Url::from_directory_path(&p)
            .map_err(|_| Error::Invalid(format!("repository folder {}", p.display())))?
    };
    let join = |p: &str| {
        base.join(p)
            .map_err(|e| Error::Invalid(format!("repository address {source}: {e}")))
    };
    Ok(RepoUrls {
        metadata: join("metadata/")?,
        targets: join("targets/")?,
    })
}

fn targets_source(source: &str) -> Result<Source> {
    let u = repo_urls(source)?.targets;
    if u.scheme() == "https" {
        Ok(Source::Https(format!("{u}{CATALOG_TARGET}")))
    } else {
        let dir = u
            .to_file_path()
            .map_err(|_| Error::Invalid(format!("repository folder {u}")))?;
        Ok(Source::Local(dir.join(CATALOG_TARGET)))
    }
}

fn run<T, F, Fut>(make: F) -> Result<T>
where
    F: FnOnce() -> Fut + Send,
    Fut: Future<Output = Result<T>>,
    T: Send,
{
    std::thread::scope(|s| {
        s.spawn(|| {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()?;
            rt.block_on(make())
        })
        .join()
        .unwrap_or_else(|_| Err(Error::Invalid("the metadata worker stopped".into())))
    })
}

#[derive(Debug, Clone)]
pub struct HubTransport {
    net: Network,
    roots: Arc<Mutex<BTreeMap<u64, Vec<u8>>>>,
}

impl HubTransport {
    pub fn new(net: &Network) -> HubTransport {
        HubTransport {
            net: net.clone(),
            roots: Arc::default(),
        }
    }

    fn root_bytes(&self, version: u64) -> Option<Vec<u8>> {
        self.roots.lock().ok()?.get(&version).cloned()
    }
}

fn read_capped(mut r: impl Read) -> std::io::Result<Vec<u8>> {
    let mut out = Vec::new();
    r.by_ref().take(MAX_FILE + 1).read_to_end(&mut out)?;
    if out.len() as u64 > MAX_FILE {
        return Err(std::io::Error::other("file larger than 16 MiB"));
    }
    Ok(out)
}

fn failed(url: &Url, msg: String) -> TransportStream {
    let err = TransportError::new_with_cause(
        TransportErrorKind::Other,
        url.as_str(),
        std::io::Error::other(msg),
    );
    Box::pin(futures::stream::once(std::future::ready(Err(err))))
}

#[tough::async_trait]
impl Transport for HubTransport {
    async fn fetch(&self, url: Url) -> std::result::Result<TransportStream, TransportError> {
        let data = match url.scheme() {
            "file" => {
                let path = url
                    .to_file_path()
                    .map_err(|_| TransportError::new(TransportErrorKind::Other, url.as_str()))?;
                match std::fs::File::open(&path) {
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                        return Err(TransportError::new(
                            TransportErrorKind::FileNotFound,
                            url.as_str(),
                        ))
                    }
                    Err(e) => return Ok(failed(&url, format!("{}: {e}", path.display()))),
                    Ok(f) => match read_capped(f) {
                        Ok(d) => d,
                        Err(e) => return Ok(failed(&url, format!("{}: {e}", path.display()))),
                    },
                }
            }
            "https" => match self.net.get_file(url.as_str()) {
                Ok(None) => {
                    return Err(TransportError::new(
                        TransportErrorKind::FileNotFound,
                        url.as_str(),
                    ))
                }
                Ok(Some(resp)) => match read_capped(resp.reader) {
                    Ok(d) => d,
                    Err(e) => return Ok(failed(&url, format!("{url}: {e}"))),
                },
                Err(e) => return Ok(failed(&url, e.to_string())),
            },
            _ => {
                return Err(TransportError::new(
                    TransportErrorKind::UnsupportedUrlScheme,
                    url.as_str(),
                ))
            }
        };
        let name = url.path_segments().and_then(|mut s| s.next_back());
        if let Some(v) = name
            .and_then(|n| n.strip_suffix(".root.json"))
            .and_then(|v| v.parse::<u64>().ok())
        {
            if let Ok(mut m) = self.roots.lock() {
                m.insert(v, data.clone());
            }
        }
        let bytes = tough::Bytes::from(data);
        Ok(Box::pin(futures::stream::once(std::future::ready(Ok(
            bytes,
        )))))
    }
}

fn describe(e: &(dyn std::error::Error + 'static)) -> String {
    let mut parts: Vec<String> = vec![];
    let mut cur: Option<&(dyn std::error::Error + 'static)> = Some(e);
    while let Some(x) = cur {
        let m = x.to_string();
        if !parts.iter().any(|p| p.contains(&m)) {
            parts.push(m);
        }
        cur = x.source();
    }
    parts.retain(|p| !p.is_empty());
    let mut out: Vec<String> = vec![];
    for (i, p) in parts.iter().enumerate() {
        if parts[i + 1..].iter().all(|q| !p.contains(q.as_str())) {
            out.push(p.clone());
        } else {
            let mut q = p.clone();
            for later in &parts[i + 1..] {
                q = q
                    .replace(later.as_str(), "")
                    .trim_end_matches([':', ' '])
                    .to_string();
            }
            if !q.is_empty() {
                out.push(q);
            }
        }
    }
    out.join(": ")
}

fn innermost(e: &(dyn std::error::Error + 'static)) -> String {
    let mut cur = e;
    while let Some(s) = cur.source() {
        cur = s;
    }
    cur.to_string()
}

fn checked_by_tough(e: &(dyn std::error::Error + 'static)) -> bool {
    let mut cur = e.source();
    while let Some(x) = cur {
        if x.downcast_ref::<tough::error::Error>().is_some() {
            return true;
        }
        cur = x.source();
    }
    false
}

fn map_err(e: tough::error::Error) -> Error {
    use tough::error::Error as T;
    match &e {
        T::Transport { url, source, .. } => match source.kind() {
            TransportErrorKind::FileNotFound => Error::NotFound(format!("{url} does not exist")),
            _ if checked_by_tough(source) => {
                let m = innermost(&e);
                Error::Metadata(if m.contains(url.as_str()) {
                    m
                } else {
                    format!("{url}: {m}")
                })
            }
            _ => Error::Network(innermost(&e)).with_url(url),
        },
        T::DatastoreInit { .. }
        | T::DatastoreCreate { .. }
        | T::DatastoreOpen { .. }
        | T::DatastoreRemove { .. }
        | T::DatastoreSerialize { .. }
        | T::DirCreate { .. }
        | T::CacheFileWrite { .. }
        | T::CacheDirectoryCreate { .. } => Error::Io(std::io::Error::other(describe(&e))),
        T::SystemTimeSteppedBackward { .. } => Error::Metadata(format!(
            "{}; the clock of this computer went back since the last check",
            describe(&e)
        )),
        _ => Error::Metadata(describe(&e)),
    }
}

impl Error {
    fn with_url(self, url: &Url) -> Error {
        match self {
            Error::Network(m) if !m.contains(url.as_str()) => Error::Network(format!("{url}: {m}")),
            other => other,
        }
    }
}

fn ts(t: jiff::Timestamp) -> DateTime<Utc> {
    DateTime::from_timestamp(t.as_second(), t.subsec_nanosecond().max(0) as u32)
        .unwrap_or(DateTime::<Utc>::MIN_UTC)
}

fn hex_ids(ids: &[tough::schema::decoded::Decoded<tough::schema::decoded::Hex>]) -> Vec<String> {
    let mut v: Vec<String> = ids.iter().map(hex::encode).collect();
    v.sort();
    v
}

fn role_state<T: Role>(root: &Root, kind: RoleType, role: &T) -> RoleState {
    let rk = root.roles.get(&kind);
    RoleState {
        version: role.version().get(),
        expires: ts(role.expires()),
        keys: rk.map(|r| hex_ids(&r.keyids)).unwrap_or_default(),
        threshold: rk.map(|r| r.threshold.get()).unwrap_or(0),
    }
}

fn signed_by(root: &Root, targets: &Signed<tough::schema::Targets>) -> Vec<String> {
    let Some(rk) = root.roles.get(&RoleType::Targets) else {
        return vec![];
    };
    let mut out: Vec<String> = targets
        .signatures
        .iter()
        .filter(|s| rk.keyids.contains(&s.keyid))
        .filter(|s| {
            let mut one = root.clone();
            one.roles.insert(
                RoleType::Targets,
                RoleKeys {
                    keyids: vec![s.keyid.clone()],
                    threshold: std::num::NonZeroU64::MIN,
                    _extra: HashMap::new(),
                },
            );
            let only = Signed {
                signed: targets.signed.clone(),
                signatures: vec![(*s).clone()],
            };
            one.verify_role(&only).is_ok()
        })
        .map(|s| hex::encode(&s.keyid))
        .collect();
    out.sort();
    out
}

pub fn parse_root(bytes: &[u8]) -> Result<Signed<Root>> {
    let root: Signed<Root> = serde_json::from_slice(bytes)
        .map_err(|e| Error::Metadata(format!("root metadata cannot be read: {e}")))?;
    root.signed.verify_role(&root).map_err(|e| {
        Error::Metadata(format!("root metadata is not signed by its own keys: {e}"))
    })?;
    Ok(root)
}

pub fn legacy_key(t: &TrustedKey) -> Result<(String, tough::schema::key::Key)> {
    let vk = crate::catalog::decode_public(t)?;
    let key: tough::schema::key::Key = serde_json::from_value(serde_json::json!({
        "keytype": "ed25519",
        "scheme": "ed25519",
        "keyval": { "public": hex::encode(vk.as_bytes()) }
    }))?;
    let id = key
        .key_id()
        .map_err(|e| Error::Invalid(format!("key {}: {e}", t.key_id)))?;
    Ok((hex::encode(&id), key))
}

pub fn verify_with_legacy(
    bytes: &[u8],
    trusted: &[TrustedKey],
    threshold: usize,
) -> Result<Vec<String>> {
    let root = parse_root(bytes)?;
    if threshold == 0 {
        return Err(Error::Invalid("threshold must be at least 1".into()));
    }
    let mut keys = HashMap::new();
    let mut ids = vec![];
    for t in trusted {
        let (id, key) = legacy_key(t)?;
        let d: tough::schema::decoded::Decoded<tough::schema::decoded::Hex> = hex::decode(&id)
            .map_err(|e| Error::Invalid(e.to_string()))?
            .into();
        keys.insert(d.clone(), key);
        ids.push(d);
    }
    let mut pseudo = root.signed.clone();
    pseudo.keys = keys;
    pseudo.roles.insert(
        RoleType::Root,
        RoleKeys {
            keyids: ids.clone(),
            threshold: std::num::NonZeroU64::new(threshold as u64)
                .unwrap_or(std::num::NonZeroU64::MIN),
            _extra: HashMap::new(),
        },
    );
    pseudo.verify_role(&root).map_err(|e| {
        Error::Signature(format!(
            "root version {} is not signed by {threshold} of the trusted catalogue keys ({e}); trust the root file explicitly instead",
            root.signed.version
        ))
    })?;
    let mut signers = vec![];
    for t in trusted {
        let (id, key) = legacy_key(t)?;
        let d: tough::schema::decoded::Decoded<tough::schema::decoded::Hex> = hex::decode(&id)
            .map_err(|e| Error::Invalid(e.to_string()))?
            .into();
        let mut one = pseudo.clone();
        one.keys = HashMap::from([(d.clone(), key)]);
        one.roles.insert(
            RoleType::Root,
            RoleKeys {
                keyids: vec![d],
                threshold: std::num::NonZeroU64::MIN,
                _extra: HashMap::new(),
            },
        );
        if one.verify_role(&root).is_ok() {
            signers.push(t.key_id.clone());
        }
    }
    Ok(signers)
}

pub fn fetch_first_root(source: &str, net: &Network) -> Result<Vec<u8>> {
    let url = repo_urls(source)?
        .metadata
        .join("1.root.json")
        .map_err(|e| Error::Invalid(e.to_string()))?;
    let t = HubTransport::new(net);
    run(|| async move {
        let s = t.fetch(url.clone()).await.map_err(|e| match e.kind() {
            TransportErrorKind::FileNotFound => {
                Error::NotFound(format!("{url} does not exist; is this a TUF repository?"))
            }
            _ => Error::Network(format!("{url}: {e}")),
        })?;
        s.into_vec()
            .await
            .map_err(|e| Error::Network(innermost(&e)).with_url(&url))
    })
}

fn check_progress(prev: &TufState, next: &TufState) -> Result<()> {
    let back = |role: &str, have: u64, got: u64| {
        Error::Metadata(format!(
            "{role} version {got} is older than the trusted version {have} (rollback refused)"
        ))
    };
    if next.root.version < prev.root.version {
        return Err(back("root", prev.root.version, next.root.version));
    }
    let rotated =
        next.timestamp.keys != prev.timestamp.keys || next.snapshot.keys != prev.snapshot.keys;
    if rotated {
        return Ok(());
    }
    if next.timestamp.version < prev.timestamp.version {
        return Err(back(
            "timestamp",
            prev.timestamp.version,
            next.timestamp.version,
        ));
    }
    if next.snapshot.version < prev.snapshot.version {
        return Err(back(
            "snapshot",
            prev.snapshot.version,
            next.snapshot.version,
        ));
    }
    if next.targets.version < prev.targets.version {
        return Err(back("targets", prev.targets.version, next.targets.version));
    }
    Ok(())
}

fn catalog_from(bytes: &[u8], repo: &tough::Repository, state: &TufState) -> Result<Catalog> {
    let doc: CatalogDocument = serde_json::from_slice(bytes)
        .map_err(|e| Error::Invalid(format!("{CATALOG_TARGET}: {e}")))?;
    if doc.schema != CATALOG_SCHEMA {
        return Err(Error::Invalid(format!(
            "{CATALOG_TARGET} in a TUF repository must have schema {CATALOG_SCHEMA}, got {}",
            doc.schema
        )));
    }
    let mut cat = Catalog {
        schema: CATALOG_SCHEMA,
        sequence: state.targets.version,
        issued: doc.issued,
        expires: state.expires(),
        apps: doc.apps,
    };
    cat.validate()?;
    let targets = &repo.targets().signed;
    for app in &mut cat.apps {
        for r in &mut app.releases {
            for a in &mut r.artifacts {
                if a.url.starts_with("https://") {
                    continue;
                }
                if a.url.contains('/') || a.url.contains('\\') {
                    return Err(Error::Invalid(format!(
                        "{} {}: artifact {} must be a plain target name in a TUF repository",
                        app.id, r.version, a.url
                    )));
                }
                let name = TargetName::new(a.url.as_str())
                    .map_err(|e| Error::Invalid(format!("{}: {e}", a.url)))?;
                let t = targets.find_target(&name, false).map_err(|_| {
                    Error::Metadata(format!(
                        "{} {}: {} is not listed in the signed targets metadata",
                        app.id, r.version, a.url
                    ))
                })?;
                let sha = hex::encode(&t.hashes.sha256);
                if t.length != a.size || sha != a.sha256 {
                    return Err(Error::Metadata(format!(
                        "{} {}: size or SHA-256 of {} differs between the catalogue and the signed targets metadata",
                        app.id, r.version, a.url
                    )));
                }
                if state.consistent_snapshot {
                    a.url = format!("{sha}.{}", a.url);
                }
            }
        }
    }
    Ok(cat)
}

async fn read_catalog(repo: &tough::Repository) -> Result<Vec<u8>> {
    let name = TargetName::new(CATALOG_TARGET).map_err(map_err)?;
    let stream = repo
        .read_target(&name)
        .await
        .map_err(map_err)?
        .ok_or_else(|| {
            Error::Metadata(format!(
                "the signed targets metadata does not list {CATALOG_TARGET}"
            ))
        })?;
    stream.into_vec().await.map_err(map_err)
}

fn state_of(
    repo: &tough::Repository,
    source: &str,
    root_bytes: &[u8],
    catalog: &[u8],
    now: DateTime<Utc>,
) -> TufState {
    let root = &repo.root().signed;
    TufState {
        source: source.to_string(),
        root: role_state(root, RoleType::Root, root),
        timestamp: role_state(root, RoleType::Timestamp, &repo.timestamp().signed),
        snapshot: role_state(root, RoleType::Snapshot, &repo.snapshot().signed),
        targets: role_state(root, RoleType::Targets, &repo.targets().signed),
        consistent_snapshot: root.consistent_snapshot,
        root_sha256: crate::digest::sha256_hex(root_bytes),
        catalog_sha256: crate::digest::sha256_hex(catalog),
        catalog_length: catalog.len() as u64,
        signed_by: signed_by(root, repo.targets()),
        verified_at: now,
        test_repository: root._extra.get(TEST_MARKER) == Some(&serde_json::Value::Bool(true)),
    }
}

fn limits() -> Limits {
    Limits {
        max_root_size: 1024 * 1024,
        max_targets_size: MAX_FILE,
        max_timestamp_size: 1024 * 1024,
        max_snapshot_size: 1024 * 1024,
        max_root_updates: 1024,
    }
}

pub struct Store {
    dir: PathBuf,
}

fn copy_files(from: &Path, to: &Path) -> Result<()> {
    std::fs::create_dir_all(to)?;
    if let Ok(rd) = std::fs::read_dir(from) {
        for e in rd.flatten() {
            if e.file_type()?.is_file() {
                std::fs::copy(e.path(), to.join(e.file_name()))?;
            }
        }
    }
    Ok(())
}

fn remove_dir(p: &Path) -> Result<()> {
    match std::fs::remove_dir_all(p) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
        _ => Ok(()),
    }
}

fn replace_dir(new: &Path, target: &Path) -> Result<()> {
    let old = target.with_extension("old");
    remove_dir(&old)?;
    if target.exists() {
        std::fs::rename(target, &old)?;
    }
    std::fs::rename(new, target)?;
    remove_dir(&old)
}

fn write_atomic(p: &Path, data: &[u8]) -> Result<()> {
    let tmp = p.with_extension("tmp");
    {
        let mut f = std::fs::File::create(&tmp)?;
        std::io::Write::write_all(&mut f, data)?;
        f.sync_all()?;
    }
    std::fs::rename(tmp, p)?;
    Ok(())
}

impl Store {
    pub fn new(hub_root: &Path) -> Store {
        Store {
            dir: hub_root.join("tuf"),
        }
    }

    pub fn at(dir: PathBuf) -> Store {
        Store { dir }
    }

    pub fn adopt(&self, staged: &Store) -> Result<()> {
        replace_dir(&staged.dir, &self.dir)
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn anchor(&self) -> Result<Vec<u8>> {
        std::fs::read(self.dir.join("root.json")).map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => Error::NotFound(
                "no trusted TUF root yet: trust a root file or switch from the signed catalogue first"
                    .into(),
            ),
            _ => e.into(),
        })
    }

    pub fn reset(&self, anchor: &[u8]) -> Result<Signed<Root>> {
        let root = parse_root(anchor)?;
        for d in [
            "datastore",
            "current",
            "work",
            "datastore.old",
            "current.old",
        ] {
            remove_dir(&self.dir.join(d))?;
        }
        std::fs::create_dir_all(&self.dir)?;
        write_atomic(&self.dir.join("root.json"), anchor)?;
        Ok(root)
    }

    pub fn recover(&self) -> Result<()> {
        for d in ["datastore", "current"] {
            let t = self.dir.join(d);
            let old = t.with_extension("old");
            if !t.exists() && old.exists() {
                std::fs::rename(&old, &t)?;
            }
        }
        remove_dir(&self.dir.join("work"))
    }

    pub fn update(
        &self,
        source: &str,
        net: &Network,
        prev: Option<&TufState>,
        now: DateTime<Utc>,
    ) -> Result<Loaded> {
        self.recover()?;
        let anchor = self.anchor()?;
        let urls = repo_urls(source)?;
        let work = self.dir.join("work");
        remove_dir(&work)?;
        let store = work.join("datastore");
        copy_files(&self.dir.join("datastore"), &store)?;
        let transport = HubTransport::new(net);
        let t2 = transport.clone();
        let res = run(|| async move {
            let repo = RepositoryLoader::new(&anchor, urls.metadata, urls.targets)
                .transport(t2)
                .datastore(&store)
                .limits(limits())
                .load()
                .await
                .map_err(map_err)?;
            let bytes = read_catalog(&repo).await?;
            Ok((repo, bytes))
        });
        let (repo, bytes) = match res {
            Ok(x) => x,
            Err(e) => {
                let _ = remove_dir(&work);
                return Err(e);
            }
        };
        let root_version = repo.root().signed.version.get();
        let root_bytes = match transport.root_bytes(root_version) {
            Some(b) => b,
            None => self.anchor()?,
        };
        let state = state_of(&repo, source, &root_bytes, &bytes, now);
        let checked = prev
            .map(|p| check_progress(p, &state))
            .unwrap_or(Ok(()))
            .and_then(|_| catalog_from(&bytes, &repo, &state));
        let catalog = match checked {
            Ok(c) => c,
            Err(e) => {
                let _ = remove_dir(&work);
                return Err(e);
            }
        };
        let current = work.join("current");
        let tdir = current.join("targets");
        std::fs::create_dir_all(&tdir)?;
        let fname = if state.consistent_snapshot {
            format!("{}.{CATALOG_TARGET}", state.catalog_sha256)
        } else {
            CATALOG_TARGET.to_string()
        };
        std::fs::write(tdir.join(fname), &bytes)?;
        let mdir = current.join("metadata");
        run(|| async { repo.cache_metadata(&mdir, false).await.map_err(map_err) })?;
        replace_dir(&work.join("datastore"), &self.dir.join("datastore"))?;
        replace_dir(&current, &self.dir.join("current"))?;
        write_atomic(&self.dir.join("root.json"), &root_bytes)?;
        remove_dir(&work)?;
        Ok(Loaded {
            state,
            catalog,
            base: targets_source(source)?,
        })
    }

    pub fn load(&self, expected: &TufState, now: DateTime<Utc>) -> Result<Loaded> {
        let anchor = self.anchor()?;
        let current = self.dir.join("current");
        let dir_url = |d: &str| {
            Url::from_directory_path(std::path::absolute(current.join(d))?)
                .map_err(|_| Error::Invalid(format!("cache folder {}", current.display())))
        };
        let (m, t) = (dir_url("metadata")?, dir_url("targets")?);
        let verified_until = expected.expires();
        let (repo, bytes) = run(|| async move {
            let repo = RepositoryLoader::new(&anchor, m, t)
                .transport(FilesystemTransport)
                .limits(limits())
                .load()
                .await
                .map_err(|e| match e {
                    tough::error::Error::ExpiredMetadata { .. } => Error::Expired(verified_until),
                    e => map_err(e),
                })?;
            let bytes = read_catalog(&repo).await?;
            Ok((repo, bytes))
        })
        .map_err(|e| match e {
            Error::NotFound(_) => Error::NotFound(
                "the verified update metadata is missing; refresh to download it again".into(),
            ),
            other => other,
        })?;
        let anchor = self.anchor()?;
        let state = state_of(
            &repo,
            &expected.source,
            &anchor,
            &bytes,
            expected.verified_at,
        );
        if state.versions() != expected.versions()
            || state.catalog_sha256 != expected.catalog_sha256
            || state.root_sha256 != expected.root_sha256
        {
            return Err(Error::Metadata(format!(
                "the stored metadata ({}) does not match the last verified state ({}); refresh to verify again",
                state.versions(),
                expected.versions()
            )));
        }
        let exp = state.expires();
        if exp <= now {
            return Err(Error::Expired(exp));
        }
        let catalog = catalog_from(&bytes, &repo, &state)?;
        Ok(Loaded {
            catalog,
            base: targets_source(&expected.source)?,
            state,
        })
    }
}
