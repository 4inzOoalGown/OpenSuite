use crate::fsutil::{ensure_space, is_no_space, sync_dir, FreeSpace};
use crate::repo::{BlobEntry, Index, IndexFile, Repo};
use crate::{hex, random_id, Error, Result};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::PathBuf;

pub const MAGIC: &[u8; 8] = b"OBPACK01";

#[derive(Default)]
pub struct Faults {
    pub fail_after_bytes: Option<u64>,
    pub fail_errno: Option<i32>,
    pub after_pack: Option<Box<dyn FnMut(u64) + Send>>,
}

struct Open {
    id: String,
    tmp: PathBuf,
    file: File,
    size: u64,
    blobs: Vec<BlobEntry>,
}

pub struct PackWriter<'a> {
    repo: &'a Repo,
    free: &'a FreeSpace,
    cur: Option<Open>,
    pub packs_written: u64,
    pub bytes_written: u64,
    pub faults: Faults,
}

fn werr(e: io::Error, what: &str) -> Error {
    if is_no_space(&e) {
        Error::NoSpace {
            needed: 0,
            available: 0,
        }
    } else {
        Error::Destination(format!("{what}: {e}"))
    }
}

impl<'a> PackWriter<'a> {
    pub fn new(repo: &'a Repo, free: &'a FreeSpace, faults: Faults) -> Self {
        PackWriter {
            repo,
            free,
            cur: None,
            packs_written: 0,
            bytes_written: 0,
            faults,
        }
    }

    fn write(&mut self, data: &[u8]) -> Result<()> {
        if let Some(limit) = self.faults.fail_after_bytes {
            if self.bytes_written + data.len() as u64 > limit {
                let e = io::Error::from_raw_os_error(self.faults.fail_errno.unwrap_or(5));
                return Err(werr(
                    io::Error::new(e.kind(), format!("{e} (injected fault)")),
                    "write pack",
                ));
            }
        }
        let c = self.cur.as_mut().unwrap();
        let half = data.len() / 2;
        c.file
            .write_all(&data[..half])
            .and_then(|_| crate::fault::step("pack-write"))
            .and_then(|_| c.file.write_all(&data[half..]))
            .map_err(|e| werr(e, &format!("write {}", c.tmp.display())))?;
        c.size += data.len() as u64;
        self.bytes_written += data.len() as u64;
        Ok(())
    }

    pub fn add(&mut self, ix: &mut Index, id: [u8; 32], plain: &[u8]) -> Result<()> {
        if self.cur.is_none() {
            ensure_space(self.free, &self.repo.root, self.repo.config.pack_target)?;
            let pid = random_id(16);
            let tmp = self.repo.root.join("tmp").join(format!("{pid}.pack.tmp"));
            let file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&tmp)
                .map_err(|e| werr(e, &format!("create {}", tmp.display())))?;
            self.cur = Some(Open {
                id: pid,
                tmp,
                file,
                size: 0,
                blobs: Vec::new(),
            });
        }
        let stored = self.repo.keys.seal(plain, &id);
        let offset = self.cur.as_ref().unwrap().size;
        self.write(&stored)?;
        let c = self.cur.as_mut().unwrap();
        let entry = BlobEntry {
            id: hex(&id),
            offset,
            length: stored.len() as u32,
            raw_length: plain.len() as u32,
        };
        c.blobs.push(entry);
        let n = ix.pack_no(&c.id.clone());
        ix.map.insert(
            id,
            crate::repo::Loc {
                pack: n,
                offset,
                length: stored.len() as u32,
                raw: plain.len() as u32,
            },
        );
        if c.size >= self.repo.config.pack_target {
            self.finish()?;
        }
        Ok(())
    }

    pub fn finish(&mut self) -> Result<Option<IndexFile>> {
        if self.cur.is_none() {
            return Ok(None);
        }
        let blobs = self.cur.as_ref().unwrap().blobs.clone();
        let trailer = self
            .repo
            .keys
            .seal(&serde_json::to_vec(&blobs).unwrap(), b"pack-trailer");
        self.write(&trailer)?;
        self.write(&(trailer.len() as u32).to_le_bytes())?;
        self.write(MAGIC)?;
        let c = self.cur.take().unwrap();
        c.file.sync_all().map_err(|e| werr(e, "sync pack"))?;
        drop(c.file);
        let dst = self.repo.pack_path(&c.id);
        let dir = dst.parent().unwrap().to_path_buf();
        fs::create_dir_all(&dir).map_err(|e| werr(e, &format!("create {}", dir.display())))?;
        crate::fault::step("pack-rename")
            .and_then(|_| fs::rename(&c.tmp, &dst))
            .map_err(|e| werr(e, &format!("rename {}", c.tmp.display())))?;
        sync_dir(&dir).map_err(|e| werr(e, "sync packs"))?;
        let f = IndexFile {
            pack: c.id,
            size: c.size,
            blobs: c.blobs,
        };
        self.repo
            .write_meta("index", b"index", &serde_json::to_vec(&f).unwrap())?;
        self.packs_written += 1;
        if let Some(h) = self.faults.after_pack.as_mut() {
            h(self.packs_written);
        }
        Ok(Some(f))
    }

    pub fn abort(&mut self) {
        if let Some(c) = self.cur.take() {
            drop(c.file);
            let _ = fs::remove_file(&c.tmp);
        }
    }
}

impl Drop for PackWriter<'_> {
    fn drop(&mut self) {
        self.abort();
    }
}

pub fn read_trailer(repo: &Repo, pack: &str) -> Result<Vec<BlobEntry>> {
    let p = repo.pack_path(pack);
    let mut f = File::open(&p)
        .map_err(|e| Error::Destination(format!("cannot open {}: {e}", p.display())))?;
    let len = f.metadata()?.len();
    let bad = |m: &str| Error::Corrupt(format!("pack {pack}: {m}"));
    if len < 12 {
        return Err(bad("too short"));
    }
    let mut tail = [0u8; 12];
    f.seek(SeekFrom::Start(len - 12))?;
    f.read_exact(&mut tail)?;
    if &tail[4..] != MAGIC {
        return Err(bad("trailer marker missing"));
    }
    let tl = u32::from_le_bytes(tail[..4].try_into().unwrap()) as u64;
    if tl > crate::repo::MAX_TRAILER {
        return Err(bad("trailer larger than the limit"));
    }
    if tl + 12 > len {
        return Err(bad("trailer length invalid"));
    }
    let mut t = vec![0u8; tl as usize];
    f.seek(SeekFrom::Start(len - 12 - tl))?;
    f.read_exact(&mut t)?;
    let plain = repo
        .keys
        .open(&t, b"pack-trailer")
        .map_err(|_| bad("trailer damaged"))?;
    serde_json::from_slice(&plain).map_err(|_| bad("trailer damaged"))
}
