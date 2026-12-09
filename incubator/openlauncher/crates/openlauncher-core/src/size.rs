use serde::Serialize;
use std::path::Path;
use std::time::Instant;

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct DirSize {
    pub bytes: u64,
    pub files: u64,
    pub dirs: u64,
    pub skipped: u64,
    pub ms: u64,
}

pub fn measure(root: &Path) -> std::io::Result<DirSize> {
    let t = Instant::now();
    let meta = std::fs::symlink_metadata(root)?;
    if !meta.is_dir() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::NotADirectory,
            format!("{} is not a folder", root.display()),
        ));
    }
    let mut s = DirSize::default();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        s.dirs += 1;
        let rd = match std::fs::read_dir(&dir) {
            Ok(r) => r,
            Err(_) => {
                s.skipped += 1;
                continue;
            }
        };
        for e in rd {
            let Ok(e) = e else {
                s.skipped += 1;
                continue;
            };
            match e.file_type() {
                Ok(t) if t.is_symlink() => {}
                Ok(t) if t.is_dir() => stack.push(e.path()),
                Ok(_) => match e.metadata() {
                    Ok(m) => {
                        s.files += 1;
                        s.bytes += m.len();
                    }
                    Err(_) => s.skipped += 1,
                },
                Err(_) => s.skipped += 1,
            }
        }
    }
    s.ms = t.elapsed().as_millis() as u64;
    Ok(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sums_files_and_skips_links() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join("a/b")).unwrap();
        std::fs::write(d.path().join("x.bin"), vec![0u8; 1000]).unwrap();
        std::fs::write(d.path().join("a/b/y.bin"), vec![0u8; 24]).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(d.path().join("x.bin"), d.path().join("a/link")).unwrap();
        let s = measure(d.path()).unwrap();
        assert_eq!((s.bytes, s.files, s.dirs), (1024, 2, 3));
        assert!(measure(&d.path().join("x.bin")).is_err());
        assert!(measure(&d.path().join("missing")).is_err());
    }
}
