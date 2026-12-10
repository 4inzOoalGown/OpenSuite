use crate::repo::read_config;
use crate::{random_id, Error, FreeSpace};
use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(default)]
pub struct Destination {
    pub network: bool,
    pub mount_point: Option<String>,
    pub fs_type: Option<String>,
    pub repo_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Status {
    pub available: bool,
    pub code: String,
    pub message: String,
    pub checked: i64,
    pub mount_point: Option<String>,
    pub fs_type: Option<String>,
    pub free: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mount {
    pub point: PathBuf,
    pub fs_type: String,
    pub source: String,
}

pub struct Probe<'a> {
    pub mounts: &'a [Mount],
    pub write: &'a dyn Fn(&Path) -> io::Result<()>,
    pub free: &'a FreeSpace,
    pub now: i64,
}

const NETWORK_FS: [&str; 14] = [
    "cifs",
    "smb3",
    "smbfs",
    "nfs",
    "nfs4",
    "afs",
    "ncpfs",
    "9p",
    "davfs",
    "fuse.sshfs",
    "fuse.rclone",
    "fuse.smbnetfs",
    "fuse.gvfsd-fuse",
    "glusterfs",
];

pub fn is_network_fs(t: &str) -> bool {
    NETWORK_FS.contains(&t) || t.starts_with("nfs")
}

pub fn is_unc(p: &str) -> bool {
    let b = p.as_bytes();
    b.len() > 2
        && (b[0] == b'\\' || b[0] == b'/')
        && (b[1] == b'\\' || b[1] == b'/')
        && b[2] != b'\\'
        && b[2] != b'/'
        && b[2] != b'?'
        && b[2] != b'.'
}

pub fn unc_share(p: &str) -> Option<String> {
    if !is_unc(p) {
        return None;
    }
    let parts: Vec<&str> = p[2..]
        .split(['\\', '/'])
        .filter(|s| !s.is_empty())
        .collect();
    if parts.len() < 2 {
        return None;
    }
    Some(format!(r"\\{}\{}", parts[0], parts[1]))
}

fn unescape(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'\\'
            && i + 3 < b.len()
            && b[i + 1..i + 4].iter().all(|c| (b'0'..=b'7').contains(c))
        {
            let v = (b[i + 1] - b'0') * 64 + (b[i + 2] - b'0') * 8 + (b[i + 3] - b'0');
            out.push(v);
            i += 4;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn parse_mountinfo(text: &str) -> Vec<Mount> {
    let mut out = Vec::new();
    for line in text.lines() {
        let Some((left, right)) = line.split_once(" - ") else {
            continue;
        };
        let l: Vec<&str> = left.split(' ').collect();
        let r: Vec<&str> = right.split(' ').collect();
        if l.len() < 5 || r.len() < 2 {
            continue;
        }
        out.push(Mount {
            point: PathBuf::from(unescape(l[4])),
            fs_type: r[0].to_string(),
            source: unescape(r[1]),
        });
    }
    out
}

pub fn mounts() -> Vec<Mount> {
    if cfg!(target_os = "linux") {
        fs::read_to_string("/proc/self/mountinfo")
            .map(|t| parse_mountinfo(&t))
            .unwrap_or_default()
    } else {
        Vec::new()
    }
}

fn existing_ancestor(p: &Path) -> PathBuf {
    let mut cur = p.to_path_buf();
    loop {
        if let Ok(c) = fs::canonicalize(&cur) {
            return c;
        }
        if !cur.pop() {
            return p.to_path_buf();
        }
    }
}

pub fn mount_of<'a>(path: &Path, mounts: &'a [Mount]) -> Option<&'a Mount> {
    let p = existing_ancestor(path);
    mounts
        .iter()
        .filter(|m| p.starts_with(&m.point))
        .max_by_key(|m| m.point.components().count())
}

#[cfg(unix)]
fn dev_mount_point(path: &Path) -> Option<PathBuf> {
    use std::os::unix::fs::MetadataExt;
    let mut cur = existing_ancestor(path);
    let dev = fs::metadata(&cur).ok()?.dev();
    loop {
        let Some(parent) = cur.parent().map(Path::to_path_buf) else {
            return Some(cur);
        };
        if fs::metadata(&parent).ok()?.dev() != dev {
            return Some(cur);
        }
        cur = parent;
    }
}

#[cfg(unix)]
fn is_mounted_dev(point: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    match (fs::metadata(point), point.parent().map(fs::metadata)) {
        (Ok(a), Some(Ok(b))) => a.dev() != b.dev(),
        _ => false,
    }
}

pub fn prepare(d: &mut Destination, repo: &str, mounts: &[Mount]) -> crate::Result<()> {
    d.mount_point = None;
    d.fs_type = None;
    if let Ok(c) = read_config(Path::new(repo)) {
        d.repo_id = Some(c.id);
    } else {
        d.repo_id = None;
    }
    if !d.network || repo.trim().is_empty() {
        return Ok(());
    }
    if is_unc(repo) {
        if unc_share(repo).is_none() {
            return Err(Error::Refused(format!(
                "{repo} is not a complete network path; use \\\\server\\share\\folder"
            )));
        }
        return Ok(());
    }
    let p = Path::new(repo);
    if cfg!(windows) {
        let root: PathBuf = p.components().take(2).collect();
        d.mount_point = Some(root.display().to_string());
        return Ok(());
    }
    if let Some(m) = mount_of(p, mounts) {
        if !is_network_fs(&m.fs_type) {
            return Err(Error::Refused(format!(
                "{repo} is not on a mounted network share right now (it is on {} at {}). Mount the share first, or choose a local folder",
                m.fs_type,
                m.point.display()
            )));
        }
        if m.point == Path::new("/") {
            return Err(Error::Refused(
                "a network share mounted at / cannot be checked".into(),
            ));
        }
        d.mount_point = Some(m.point.display().to_string());
        d.fs_type = Some(m.fs_type.clone());
        return Ok(());
    }
    #[cfg(unix)]
    {
        match dev_mount_point(p) {
            Some(mp) if mp != Path::new("/") => {
                d.mount_point = Some(mp.display().to_string());
                Ok(())
            }
            _ => Err(Error::Refused(format!(
                "{repo} is not on a mounted share right now; mount the share first"
            ))),
        }
    }
    #[cfg(not(unix))]
    Ok(())
}

pub fn probe_write(dir: &Path) -> io::Result<()> {
    let p = dir.join(format!(".probe-{}", random_id(6)));
    let res = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&p)
        .and_then(|mut f| f.write_all(b"x").and_then(|_| f.sync_all()));
    let _ = fs::remove_file(&p);
    res
}

fn status(code: &str, message: String, probe: &Probe) -> Status {
    Status {
        available: code == "ok",
        code: code.into(),
        message,
        checked: probe.now,
        mount_point: None,
        fs_type: None,
        free: None,
    }
}

pub fn check(repo: &Path, d: &Destination, expected_id: Option<&str>, probe: &Probe) -> Status {
    let shown = repo.display().to_string();
    let mut mp = None;
    let mut fst = None;
    if d.network {
        if is_unc(&shown) {
            let share = unc_share(&shown).unwrap_or_else(|| shown.clone());
            if !fs::metadata(&share).is_ok_and(|m| m.is_dir()) {
                return status(
                    "unreachable",
                    format!("destination unavailable: the network share {share} cannot be reached"),
                    probe,
                );
            }
        } else if let Some(point) = &d.mount_point {
            let point_p = Path::new(point);
            if !probe.mounts.is_empty() {
                let cur = mount_of(repo, probe.mounts);
                let ok = cur.is_some_and(|m| {
                    m.point == point_p && d.fs_type.as_ref().is_none_or(|t| &m.fs_type == t)
                });
                if !ok {
                    let found = cur
                        .map(|m| format!("{} ({})", m.point.display(), m.fs_type))
                        .unwrap_or_else(|| "nothing".into());
                    return status(
                        "not_mounted",
                        format!(
                            "destination unavailable: the network share is not mounted at {point} (expected {}, found {found}); nothing is written into the mount point",
                            d.fs_type.as_deref().unwrap_or("a network file system")
                        ),
                        probe,
                    );
                }
                mp = cur.map(|m| m.point.display().to_string());
                fst = cur.map(|m| m.fs_type.clone());
            } else {
                #[cfg(unix)]
                let mounted = is_mounted_dev(point_p);
                #[cfg(not(unix))]
                let mounted = point_p.exists();
                if !mounted {
                    return status(
                        "not_mounted",
                        format!("destination unavailable: the network share is not mounted at {point}; nothing is written into the mount point"),
                        probe,
                    );
                }
                mp = Some(point.clone());
            }
        }
    }
    match fs::metadata(repo) {
        Ok(m) if m.is_dir() => {}
        Ok(_) => {
            return status(
                "missing",
                format!("destination unavailable: {shown} is not a folder"),
                probe,
            )
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            return status(
                "missing",
                format!("destination unavailable: the folder {shown} does not exist (drive not connected or share not mounted?)"),
                probe,
            )
        }
        Err(e) => {
            return status(
                "unreachable",
                format!("destination unavailable: {shown} cannot be read ({e})"),
                probe,
            )
        }
    }
    let c = match read_config(repo) {
        Ok(c) => c,
        Err(Error::Refused(m)) => {
            return status(
                "not_repository",
                format!("destination unavailable: {m}"),
                probe,
            )
        }
        Err(e) => {
            return status(
                "unreachable",
                format!("destination unavailable: {e}"),
                probe,
            )
        }
    };
    if let Some(want) = expected_id.or(d.repo_id.as_deref()) {
        if c.id != want {
            return status(
                "other_repository",
                format!("destination unavailable: {shown} holds a different repository ({}, expected {})", &c.id[..8], &want[..want.len().min(8)]),
                probe,
            );
        }
    }
    if let Err(e) = (probe.write)(&repo.join("tmp")) {
        return status(
            "read_only",
            format!("destination unavailable: {shown} is not writable ({e})"),
            probe,
        );
    }
    let mut s = status("ok", format!("{shown} is reachable and writable"), probe);
    s.mount_point = mp;
    s.fs_type = fst;
    s.free = (probe.free)(repo).ok();
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mountinfo_and_unc_paths() {
        let t = "22 1 8:1 / / rw,relatime shared:1 - ext4 /dev/sda1 rw\n\
                 90 22 0:51 / /mnt/nas\\040share rw,relatime shared:40 - cifs //server/data rw,vers=3.1.1\n";
        let m = parse_mountinfo(t);
        assert_eq!(m.len(), 2);
        assert_eq!(m[1].point, PathBuf::from("/mnt/nas share"));
        assert_eq!(m[1].fs_type, "cifs");
        assert_eq!(m[1].source, "//server/data");
        assert!(is_network_fs("cifs") && is_network_fs("nfs4") && !is_network_fs("ext4"));
        assert!(is_unc(r"\\server\share\backups"));
        assert!(is_unc("//server/share"));
        assert!(!is_unc(r"\\?\C:\x") && !is_unc(r"C:\x") && !is_unc("/mnt/x"));
        assert_eq!(
            unc_share(r"\\server\share\backups\repo").as_deref(),
            Some(r"\\server\share")
        );
        assert_eq!(unc_share(r"\\server"), None);
    }
}
