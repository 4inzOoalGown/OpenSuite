use serde::{Deserialize, Serialize};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

pub const DIR: &str = "pending";
const MAX_MARKERS: usize = 100;
const MAX_MARKER_BYTES: u64 = 16 * 1024;

#[derive(Debug, Serialize, Deserialize)]
struct Entry {
    path: PathBuf,
    size: u64,
}

pub struct Marker {
    path: PathBuf,
    lock: Option<File>,
}

impl Marker {
    pub fn create(data: &Path, test_file: &Path, size: u64) -> Option<Marker> {
        let name = test_file.file_name()?.to_str()?;
        let dir = data.join(DIR);
        fs::create_dir_all(&dir).ok()?;
        let path = dir.join(format!("{name}.json"));
        let mut lock = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .ok()?;
        let entry = Entry {
            path: test_file.to_path_buf(),
            size,
        };
        let written = lock.try_lock().is_ok()
            && serde_json::to_vec(&entry).is_ok_and(|b| lock.write_all(&b).is_ok())
            && lock.sync_all().is_ok();
        let m = Marker {
            path,
            lock: Some(lock),
        };
        if !written {
            m.clear();
            return None;
        }
        Some(m)
    }

    pub fn clear(mut self) {
        self.lock.take();
        let _ = fs::remove_file(&self.path);
    }
}

pub fn own_name(name: &str) -> bool {
    let Some(rest) = name
        .strip_prefix("openbench-")
        .and_then(|r| r.strip_suffix(".tmp"))
    else {
        return false;
    };
    let Some((pid, id)) = rest.split_once('-') else {
        return false;
    };
    (1..=10).contains(&pid.len())
        && pid.bytes().all(|b| b.is_ascii_digit())
        && (1..=12).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn recover_one(marker: &Path) -> Option<PathBuf> {
    let stem = marker.file_name()?.to_str()?.strip_suffix(".json")?;
    if !own_name(stem) || !fs::symlink_metadata(marker).ok()?.is_file() {
        return None;
    }
    let mut f = OpenOptions::new()
        .read(true)
        .write(true)
        .open(marker)
        .ok()?;
    f.try_lock().ok()?;
    let mut body = Vec::new();
    Read::by_ref(&mut f)
        .take(MAX_MARKER_BYTES)
        .read_to_end(&mut body)
        .ok()?;
    let mut removed = None;
    if let Ok(e) = serde_json::from_slice::<Entry>(&body) {
        let ours = e.path.is_absolute()
            && e.path.file_name().and_then(|n| n.to_str()) == Some(stem)
            && !crate::storage::device_path(&e.path.to_string_lossy());
        if ours {
            if !e.path.parent().is_some_and(|p| p.is_dir()) {
                return None;
            }
            match fs::symlink_metadata(&e.path) {
                Ok(m) if m.is_file() && m.len() <= e.size => {
                    fs::remove_file(&e.path).ok()?;
                    removed = Some(e.path);
                }
                _ => {}
            }
        }
    }
    drop(f);
    let _ = fs::remove_file(marker);
    removed
}

pub fn recover(data: &Path) -> Vec<PathBuf> {
    let Ok(rd) = fs::read_dir(data.join(DIR)) else {
        return vec![];
    };
    rd.filter_map(|e| e.ok())
        .take(MAX_MARKERS)
        .filter_map(|e| recover_one(&e.path()))
        .collect()
}

#[cfg(test)]
mod t {
    use super::*;

    #[test]
    fn only_generated_names_count_as_own() {
        assert!(own_name(&crate::storage::temp_name()));
        for n in [
            "openbench-12-ab.tmp.bak",
            "openbench-notes.tmp",
            "openbench--ab.tmp",
            "openbench-12-AB.tmp",
            "openbench-12-../x.tmp",
            "photo.jpg",
        ] {
            assert!(!own_name(n), "{n}");
        }
    }

    #[test]
    fn leftovers_are_deleted_but_nothing_else() {
        let d = tempfile::tempdir().unwrap();
        let (data, disk) = (d.path().join("data"), d.path().join("disk"));
        fs::create_dir_all(&disk).unwrap();
        let crash = |name: &str, size: u64, body: &[u8]| {
            let p = disk.join(name);
            fs::write(&p, body).unwrap();
            drop(Marker::create(&data, &p, size).unwrap());
            p
        };
        let left = crash("openbench-7-a1.tmp", 4096, &[0; 4096]);
        let grown = crash("openbench-7-a2.tmp", 10, &[0; 11]);
        let user = disk.join("photo.jpg");
        fs::write(&user, b"x").unwrap();
        fs::write(
            data.join(DIR).join("openbench-7-a3.tmp.json"),
            serde_json::to_vec(&Entry {
                path: user.clone(),
                size: 100,
            })
            .unwrap(),
        )
        .unwrap();
        fs::write(data.join(DIR).join("openbench-7-a4.tmp.json"), b"{broken").unwrap();
        let active = disk.join("openbench-7-a5.tmp");
        fs::write(&active, b"x").unwrap();
        let held = Marker::create(&data, &active, 4096).unwrap();

        assert_eq!(recover(&data), vec![left.clone()]);
        assert!(!left.exists() && grown.exists() && user.exists() && active.exists());
        assert_eq!(fs::read_dir(data.join(DIR)).unwrap().count(), 1);
        held.clear();
        assert_eq!(fs::read_dir(data.join(DIR)).unwrap().count(), 0);
        assert!(recover(&d.path().join("missing")).is_empty());
    }

    #[test]
    fn marker_stays_while_the_drive_is_missing() {
        let d = tempfile::tempdir().unwrap();
        let disk = d.path().join("disk");
        fs::create_dir(&disk).unwrap();
        let p = disk.join("openbench-7-b1.tmp");
        drop(Marker::create(d.path(), &p, 4096).unwrap());
        fs::remove_dir(&disk).unwrap();
        assert!(recover(d.path()).is_empty());
        fs::create_dir(&disk).unwrap();
        fs::write(&p, b"x").unwrap();
        assert_eq!(recover(d.path()), vec![p]);
    }
}
