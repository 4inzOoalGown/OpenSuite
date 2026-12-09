use crate::crypto::{self, Encryption, KdfParams, Keys};
use crate::fsutil::{sync_dir, write_atomic};
use crate::snapshot::{Head, Snapshot};
use crate::{hex, now_ms, random_id, unhex, Error, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

pub const FORMAT: &str = "openbackup-repository";
pub const VERSION: u32 = 1;
pub const DIRS: [&str; 6] = ["packs", "index", "snapshots", "locks", "verified", "tmp"];
const STALE_MS: i64 = 15 * 60 * 1000;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Chunker {
    pub algorithm: String,
    pub min: usize,
    pub avg: usize,
    pub max: usize,
    pub seeded: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    pub format: String,
    pub version: u32,
    pub id: String,
    pub created: i64,
    pub chunker: Chunker,
    pub hash: String,
    pub pack_target: u64,
    pub encryption: Option<Encryption>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BlobEntry {
    pub id: String,
    pub offset: u64,
    pub length: u32,
    pub raw_length: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IndexFile {
    pub pack: String,
    pub size: u64,
    pub blobs: Vec<BlobEntry>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Loc {
    pub pack: u32,
    pub offset: u64,
    pub length: u32,
    pub raw: u32,
}

#[derive(Default)]
pub struct Index {
    pub packs: Vec<String>,
    pub pack_pos: HashMap<String, u32>,
    pub map: HashMap<[u8; 32], Loc>,
    pub files: Vec<(String, String)>,
    pub problems: Vec<String>,
}

impl Index {
    pub fn pack_no(&mut self, pack: &str) -> u32 {
        if let Some(n) = self.pack_pos.get(pack) {
            return *n;
        }
        let n = self.packs.len() as u32;
        self.packs.push(pack.to_string());
        self.pack_pos.insert(pack.to_string(), n);
        n
    }

    pub fn add(&mut self, f: &IndexFile) {
        let n = self.pack_no(&f.pack);
        for b in &f.blobs {
            if let Some(id) = parse_id(&b.id) {
                self.map.entry(id).or_insert(Loc {
                    pack: n,
                    offset: b.offset,
                    length: b.length,
                    raw: b.raw_length,
                });
            }
        }
    }
}

pub fn parse_id(s: &str) -> Option<[u8; 32]> {
    unhex(s)?.try_into().ok()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LockInfo {
    pub exclusive: bool,
    pub host: String,
    pub pid: u32,
    pub time: i64,
    pub heartbeat: i64,
    #[serde(skip_deserializing, default)]
    pub stale: bool,
    #[serde(skip_deserializing, default)]
    pub file: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Verified {
    pub snapshot: String,
    pub time: i64,
    pub report: String,
}

pub struct Repo {
    pub root: PathBuf,
    pub config: Config,
    pub keys: Keys,
}

pub struct Lock {
    path: PathBuf,
    info: LockInfo,
}

impl Lock {
    pub fn refresh(&mut self) {
        let now = now_ms();
        if now - self.info.heartbeat > 60_000 {
            self.info.heartbeat = now;
            let _ = write_atomic(
                &self.path,
                &serde_json::to_vec(&self.info).unwrap_or_default(),
            );
        }
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

pub fn host() -> String {
    gethostname::gethostname().to_string_lossy().into_owned()
}

fn pid_alive(pid: u32) -> Option<bool> {
    if cfg!(target_os = "linux") {
        Some(Path::new("/proc").join(pid.to_string()).exists())
    } else {
        None
    }
}

fn dest(e: io::Error, what: &Path) -> Error {
    if crate::fsutil::is_no_space(&e) {
        Error::NoSpace {
            needed: 0,
            available: 0,
        }
    } else {
        Error::Destination(format!("{}: {e}", what.display()))
    }
}

pub fn read_config(root: &Path) -> Result<Config> {
    let p = root.join("config.json");
    let b = fs::read(&p).map_err(|e| match e.kind() {
        io::ErrorKind::NotFound => Error::Refused(format!(
            "{} is not an OpenBackup repository (config.json is missing)",
            root.display()
        )),
        _ => Error::Destination(format!("cannot read {}: {e}", p.display())),
    })?;
    let c: Config = serde_json::from_slice(&b)
        .map_err(|e| Error::Corrupt(format!("config.json is damaged: {e}")))?;
    if c.format != FORMAT {
        return Err(Error::Refused(format!(
            "{} is not an OpenBackup repository",
            root.display()
        )));
    }
    if c.version != VERSION {
        return Err(Error::Refused(format!(
            "repository format version {} is not supported (this program reads version {VERSION})",
            c.version
        )));
    }
    Ok(c)
}

impl Repo {
    pub fn init(root: &Path, password: Option<&str>, kdf: KdfParams) -> Result<Repo> {
        if root.as_os_str().is_empty() {
            return Err(Error::Refused("choose a destination folder".into()));
        }
        match fs::read_dir(root) {
            Ok(mut d) => {
                if d.next().is_some() {
                    if root.join("config.json").exists() {
                        return Err(Error::Refused(format!(
                            "{} already contains a repository",
                            root.display()
                        )));
                    }
                    return Err(Error::Refused(format!(
                        "{} is not empty; choose an empty or new folder",
                        root.display()
                    )));
                }
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                let parent = root
                    .parent()
                    .filter(|p| !p.as_os_str().is_empty())
                    .unwrap_or(Path::new("."));
                if !parent.is_dir() {
                    return Err(Error::Refused(format!(
                        "the folder {} does not exist",
                        parent.display()
                    )));
                }
                fs::create_dir(root).map_err(|e| dest(e, root))?;
            }
            Err(e) => return Err(dest(e, root)),
        }
        for d in DIRS {
            fs::create_dir(root.join(d)).map_err(|e| dest(e, root))?;
        }
        let id = random_id(16);
        let (encryption, keys) = match password {
            Some(p) => {
                let (e, k) = crypto::create(p, kdf, &id)?;
                (Some(e), k)
            }
            None => (None, Keys::plain()),
        };
        let config = Config {
            format: FORMAT.into(),
            version: VERSION,
            id,
            created: now_ms(),
            chunker: Chunker {
                algorithm: "fastcdc-2020".into(),
                min: 256 << 10,
                avg: 1 << 20,
                max: 4 << 20,
                seeded: encryption.is_some(),
            },
            hash: if encryption.is_some() {
                "blake3-keyed".into()
            } else {
                "blake3".into()
            },
            pack_target: 16 << 20,
            encryption,
        };
        write_atomic(
            &root.join("config.json"),
            &serde_json::to_vec_pretty(&config).unwrap(),
        )
        .map_err(|e| dest(e, root))?;
        sync_dir(root).map_err(|e| dest(e, root))?;
        Ok(Repo {
            root: fs::canonicalize(root)?,
            config,
            keys,
        })
    }

    pub fn open(root: &Path, password: Option<&str>) -> Result<Repo> {
        let config = read_config(root)?;
        let keys = match (&config.encryption, password) {
            (None, _) => Keys::plain(),
            (Some(_), None) | (Some(_), Some("")) => {
                return Err(Error::Password(
                    "this repository is encrypted; enter its password".into(),
                ))
            }
            (Some(e), Some(p)) => crypto::unlock(e, p, &config.id)?,
        };
        Repo::with_keys(root, config, keys)
    }

    pub fn with_keys(root: &Path, config: Config, keys: Keys) -> Result<Repo> {
        for d in DIRS {
            let p = root.join(d);
            if !p.is_dir() {
                fs::create_dir_all(&p).map_err(|e| dest(e, &p))?;
            }
        }
        Ok(Repo {
            root: fs::canonicalize(root)?,
            config,
            keys,
        })
    }

    pub fn change_password(&mut self, old: &str, new: &str) -> Result<()> {
        let e = self
            .config
            .encryption
            .as_ref()
            .ok_or_else(|| Error::Refused("this repository is not encrypted".into()))?;
        self.config.encryption = Some(crypto::rewrap(e, old, new, &self.config.id)?);
        write_atomic(
            &self.root.join("config.json"),
            &serde_json::to_vec_pretty(&self.config).unwrap(),
        )
        .map_err(|e| dest(e, &self.root))
    }

    pub fn pack_path(&self, id: &str) -> PathBuf {
        self.root
            .join("packs")
            .join(&id[..2.min(id.len())])
            .join(format!("{id}.pack"))
    }

    pub fn write_meta(&self, dir: &str, aad: &[u8], plain: &[u8]) -> Result<String> {
        let stored = self.keys.seal(plain, aad);
        let id = hex(&blake3::hash(&stored).as_bytes()[..16]);
        let p = self.root.join(dir).join(format!("{id}.json"));
        write_atomic(&p, &stored).map_err(|e| dest(e, &p))?;
        Ok(id)
    }

    pub fn read_meta(&self, dir: &str, aad: &[u8], id: &str) -> Result<Vec<u8>> {
        let p = self.root.join(dir).join(format!("{id}.json"));
        let stored = fs::read(&p).map_err(|e| match e.kind() {
            io::ErrorKind::NotFound => Error::Refused(format!("{dir}/{id} does not exist")),
            _ => Error::Destination(format!("cannot read {}: {e}", p.display())),
        })?;
        if hex(&blake3::hash(&stored).as_bytes()[..16]) != id {
            return Err(Error::Corrupt(format!(
                "{dir}/{id}.json is damaged (content hash does not match its name)"
            )));
        }
        self.keys
            .open(&stored, aad)
            .map_err(|e| Error::Corrupt(format!("{dir}/{id}.json: {e}")))
    }

    pub fn list(&self, dir: &str) -> Result<Vec<String>> {
        let p = self.root.join(dir);
        let mut out = Vec::new();
        for e in fs::read_dir(&p).map_err(|e| dest(e, &p))? {
            let e = e.map_err(|e| dest(e, &p))?;
            let n = e.file_name().to_string_lossy().into_owned();
            if let Some(id) = n.strip_suffix(".json") {
                if !id.starts_with('.') {
                    out.push(id.to_string());
                }
            }
        }
        out.sort();
        Ok(out)
    }

    pub fn load_index(&self) -> Result<Index> {
        let mut ix = Index::default();
        for id in self.list("index")? {
            match self.read_meta("index", b"index", &id).and_then(|b| {
                serde_json::from_slice::<IndexFile>(&b)
                    .map_err(|e| Error::Corrupt(format!("index/{id}.json: {e}")))
            }) {
                Ok(f) => {
                    ix.add(&f);
                    ix.files.push((id, f.pack));
                }
                Err(Error::Destination(m)) => return Err(Error::Destination(m)),
                Err(e) => ix.problems.push(e.to_string()),
            }
        }
        Ok(ix)
    }

    pub fn read_index_file(&self, id: &str) -> Result<IndexFile> {
        let b = self.read_meta("index", b"index", id)?;
        serde_json::from_slice(&b).map_err(|e| Error::Corrupt(format!("index/{id}.json: {e}")))
    }

    pub fn save_snapshot(&self, s: &Snapshot) -> Result<String> {
        self.write_meta("snapshots", b"snapshot", &serde_json::to_vec(s).unwrap())
    }

    pub fn load_snapshot(&self, id: &str) -> Result<Snapshot> {
        let b = self.read_meta("snapshots", b"snapshot", id)?;
        serde_json::from_slice(&b).map_err(|e| Error::Corrupt(format!("snapshots/{id}.json: {e}")))
    }

    pub fn snapshot_heads(&self) -> Result<Vec<(String, std::result::Result<Head, String>)>> {
        let mut out = Vec::new();
        for id in self.list("snapshots")? {
            let h = self.read_meta("snapshots", b"snapshot", &id).and_then(|b| {
                serde_json::from_slice::<Head>(&b)
                    .map_err(|e| Error::Corrupt(format!("snapshots/{id}.json: {e}")))
            });
            match h {
                Err(Error::Destination(m)) => return Err(Error::Destination(m)),
                h => out.push((id, h.map_err(|e| e.to_string()))),
            }
        }
        out.sort_by_key(|(_, h)| h.as_ref().map(|h| h.time).unwrap_or(i64::MAX));
        Ok(out)
    }

    pub fn resolve_snapshot(&self, prefix: &str) -> Result<String> {
        if prefix == "latest" {
            return self
                .snapshot_heads()?
                .into_iter()
                .rev()
                .find(|(_, h)| h.is_ok())
                .map(|(id, _)| id)
                .ok_or_else(|| Error::Refused("the repository has no snapshots".into()));
        }
        let all: Vec<String> = self
            .list("snapshots")?
            .into_iter()
            .filter(|i| i.starts_with(prefix))
            .collect();
        match all.len() {
            1 => Ok(all.into_iter().next().unwrap()),
            0 => Err(Error::Refused(format!("no snapshot {prefix}"))),
            _ => Err(Error::Refused(format!("snapshot id {prefix} is ambiguous"))),
        }
    }

    pub fn verified(&self) -> Vec<Verified> {
        let mut v: Vec<Verified> = self
            .list("verified")
            .unwrap_or_default()
            .into_iter()
            .filter_map(|id| fs::read(self.root.join("verified").join(format!("{id}.json"))).ok())
            .filter_map(|b| serde_json::from_slice(&b).ok())
            .collect();
        v.sort_by_key(|x: &Verified| x.time);
        v
    }

    pub fn mark_verified(&self, snapshot: &str, report: &str) -> Result<()> {
        let p = self.root.join("verified").join(format!("{snapshot}.json"));
        let v = Verified {
            snapshot: snapshot.into(),
            time: now_ms(),
            report: report.into(),
        };
        write_atomic(&p, &serde_json::to_vec(&v).unwrap()).map_err(|e| dest(e, &p))
    }

    pub fn unmark_verified(&self, snapshot: &str) {
        let _ = fs::remove_file(self.root.join("verified").join(format!("{snapshot}.json")));
    }

    pub fn last_verified(&self) -> Option<String> {
        let heads = self.snapshot_heads().ok()?;
        let marks: std::collections::HashSet<String> =
            self.verified().into_iter().map(|v| v.snapshot).collect();
        heads
            .into_iter()
            .rev()
            .find(|(id, h)| h.is_ok() && marks.contains(id))
            .map(|(id, _)| id)
    }

    pub fn locks(&self) -> Vec<LockInfo> {
        let me = host();
        let now = now_ms();
        let dir = self.root.join("locks");
        let mut out = Vec::new();
        for e in fs::read_dir(&dir).into_iter().flatten().flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            if !n.ends_with(".json") || n.starts_with('.') {
                continue;
            }
            let Some(mut l) = fs::read(e.path())
                .ok()
                .and_then(|b| serde_json::from_slice::<LockInfo>(&b).ok())
            else {
                continue;
            };
            l.stale = now - l.heartbeat > STALE_MS
                || (l.host == me && l.pid != std::process::id() && pid_alive(l.pid) == Some(false));
            l.file = n;
            out.push(l);
        }
        out
    }

    pub fn remove_stale_locks(&self, all: bool) -> usize {
        let mut n = 0;
        for l in self.locks() {
            if (l.stale || all) && fs::remove_file(self.root.join("locks").join(&l.file)).is_ok() {
                n += 1;
            }
        }
        n
    }

    pub fn lock(&self, exclusive: bool) -> Result<Lock> {
        self.remove_stale_locks(false);
        let now = now_ms();
        let info = LockInfo {
            exclusive,
            host: host(),
            pid: std::process::id(),
            time: now,
            heartbeat: now,
            stale: false,
            file: String::new(),
        };
        let name = format!("{}.json", random_id(8));
        let path = self.root.join("locks").join(&name);
        let mut f = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .map_err(|e| dest(e, &path))?;
        f.write_all(&serde_json::to_vec(&info).unwrap())
            .and_then(|_| f.sync_all())
            .map_err(|e| dest(e, &path))?;
        let lock = Lock { path, info };
        let others: Vec<LockInfo> = self
            .locks()
            .into_iter()
            .filter(|l| l.file != name && !l.stale)
            .collect();
        if let Some(o) = others.iter().find(|o| exclusive || o.exclusive) {
            drop(lock);
            return Err(Error::Locked(format!(
                "the repository is in use by process {} on {} since {} ({} lock); if that process no longer runs, remove the stale lock with unlock",
                o.pid,
                o.host,
                crate::stamp(o.time),
                if o.exclusive { "exclusive" } else { "shared" }
            )));
        }
        Ok(lock)
    }

    pub fn lock_if_writable(&self, exclusive: bool) -> Result<Option<Lock>> {
        match self.lock(exclusive) {
            Ok(l) => Ok(Some(l)),
            Err(Error::Locked(m)) => Err(Error::Locked(m)),
            Err(_) => Ok(None),
        }
    }

    pub fn tmp_files(&self) -> Vec<PathBuf> {
        fs::read_dir(self.root.join("tmp"))
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .collect()
    }

    pub fn all_packs(&self) -> Result<Vec<(String, u64)>> {
        let mut out = Vec::new();
        let base = self.root.join("packs");
        for d in fs::read_dir(&base).map_err(|e| dest(e, &base))? {
            let d = d.map_err(|e| dest(e, &base))?;
            if !d.path().is_dir() {
                continue;
            }
            for f in fs::read_dir(d.path()).map_err(|e| dest(e, &base))? {
                let f = f.map_err(|e| dest(e, &base))?;
                let n = f.file_name().to_string_lossy().into_owned();
                if let Some(id) = n.strip_suffix(".pack") {
                    out.push((id.to_string(), f.metadata().map(|m| m.len()).unwrap_or(0)));
                }
            }
        }
        out.sort();
        Ok(out)
    }
}

pub struct BlobReader<'a> {
    repo: &'a Repo,
    open: Option<(u32, File)>,
}

impl<'a> BlobReader<'a> {
    pub fn new(repo: &'a Repo) -> Self {
        BlobReader { repo, open: None }
    }

    pub fn read_stored(&mut self, ix: &Index, loc: &Loc) -> Result<Vec<u8>> {
        if self.open.as_ref().map(|(p, _)| *p) != Some(loc.pack) {
            let id = &ix.packs[loc.pack as usize];
            let p = self.repo.pack_path(id);
            let f = File::open(&p).map_err(|e| match e.kind() {
                io::ErrorKind::NotFound => Error::Corrupt(format!("pack {id} is missing")),
                _ => Error::Destination(format!("cannot open {}: {e}", p.display())),
            })?;
            self.open = Some((loc.pack, f));
        }
        let (_, f) = self.open.as_mut().unwrap();
        let mut buf = vec![0u8; loc.length as usize];
        f.seek(SeekFrom::Start(loc.offset))
            .and_then(|_| f.read_exact(&mut buf))
            .map_err(|e| match e.kind() {
                io::ErrorKind::UnexpectedEof => {
                    Error::Corrupt(format!("pack {} is truncated", ix.packs[loc.pack as usize]))
                }
                _ => Error::Destination(format!(
                    "cannot read pack {}: {e}",
                    ix.packs[loc.pack as usize]
                )),
            })?;
        Ok(buf)
    }

    pub fn read(&mut self, ix: &Index, id: &[u8; 32]) -> Result<Vec<u8>> {
        let loc = *ix.map.get(id).ok_or_else(|| {
            Error::Corrupt(format!("chunk {} is not in the index", hex(&id[..8])))
        })?;
        let stored = self.read_stored(ix, &loc)?;
        let plain = self.repo.keys.open(&stored, id).map_err(|_| {
            Error::Corrupt(format!(
                "chunk {} in pack {} is damaged (authentication failed)",
                hex(&id[..8]),
                ix.packs[loc.pack as usize]
            ))
        })?;
        if plain.len() != loc.raw as usize || self.repo.keys.chunk_id(&plain) != *id {
            return Err(Error::Corrupt(format!(
                "chunk {} in pack {} is damaged (hash mismatch)",
                hex(&id[..8]),
                ix.packs[loc.pack as usize]
            )));
        }
        Ok(plain)
    }
}
