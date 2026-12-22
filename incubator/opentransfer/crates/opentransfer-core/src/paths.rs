use crate::{Error, Result};
use serde::Serialize;
use std::collections::HashSet;
use std::path::{Component, Path, PathBuf};

pub const STAGING: &str = ".opentransfer-partial";
const MAX_COMPONENT: usize = 255;
const MAX_PATH: usize = 1024;
const MAX_DEPTH: usize = 64;

fn unsafe_path(path: &str, reason: &'static str) -> Error {
    Error::new("unsafe_path", format!("unsafe path {path:?}: {reason}"))
        .with("path", path)
        .with("reason", reason)
}

fn reserved(stem: &str) -> bool {
    let s = stem.trim_end_matches([' ', '.']).to_ascii_uppercase();
    if matches!(
        s.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) {
        return true;
    }
    for p in ["COM", "LPT"] {
        if let Some(rest) = s.strip_prefix(p) {
            if rest.len() == 1 && rest.as_bytes()[0].is_ascii_digit() {
                return true;
            }
            if matches!(rest, "¹" | "²" | "³") {
                return true;
            }
        }
    }
    false
}

pub(crate) fn bidi(c: char) -> bool {
    matches!(c, '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}

pub fn check_component(path: &str, c: &str) -> Result<()> {
    if c.is_empty() {
        return Err(unsafe_path(path, "empty_component"));
    }
    if c == "." || c == ".." {
        return Err(unsafe_path(path, "dot_component"));
    }
    if c.len() > MAX_COMPONENT {
        return Err(unsafe_path(path, "too_long"));
    }
    if c.chars().any(|ch| {
        (ch as u32) < 0x20
            || ch == '\u{7f}'
            || matches!(ch, '<' | '>' | ':' | '"' | '|' | '?' | '*')
    }) {
        return Err(unsafe_path(path, "invalid_character"));
    }
    if c.chars().any(bidi) {
        return Err(unsafe_path(path, "invalid_character"));
    }
    if c.ends_with('.') || c.ends_with(' ') {
        return Err(unsafe_path(path, "trailing_dot_or_space"));
    }
    let stem = c.split('.').next().unwrap_or(c);
    if reserved(stem) {
        return Err(unsafe_path(path, "reserved_name"));
    }
    Ok(())
}

pub fn validate_rel(path: &str) -> Result<Vec<String>> {
    if path.is_empty() {
        return Err(unsafe_path(path, "empty"));
    }
    if path.len() > MAX_PATH {
        return Err(unsafe_path(path, "too_long"));
    }
    if path.contains('\\') {
        return Err(unsafe_path(path, "backslash"));
    }
    if path.starts_with('/') {
        return Err(unsafe_path(path, "absolute"));
    }
    let b = path.as_bytes();
    if b.len() >= 2 && b[1] == b':' && b[0].is_ascii_alphabetic() {
        return Err(unsafe_path(path, "drive_prefix"));
    }
    if path.contains('\0') {
        return Err(unsafe_path(path, "invalid_character"));
    }
    let comps: Vec<String> = path.split('/').map(str::to_string).collect();
    if comps.len() > MAX_DEPTH {
        return Err(unsafe_path(path, "too_deep"));
    }
    for c in &comps {
        check_component(path, c)?;
    }
    if comps[0].eq_ignore_ascii_case(STAGING) {
        return Err(unsafe_path(path, "reserved_name"));
    }
    Ok(comps)
}

pub fn check_list(files: &[&str], dirs: &[&str]) -> Result<()> {
    let mut seen = HashSet::new();
    let mut parents = HashSet::new();
    for p in files {
        let comps = validate_rel(p)?;
        if !seen.insert(p.to_lowercase()) {
            return Err(unsafe_path(p, "duplicate"));
        }
        for i in 1..comps.len() {
            parents.insert(comps[..i].join("/").to_lowercase());
        }
    }
    for d in dirs {
        validate_rel(d)?;
    }
    for p in files {
        if parents.contains(&p.to_lowercase()) {
            return Err(unsafe_path(p, "file_and_folder"));
        }
    }
    Ok(())
}

pub fn join_inside(dest: &Path, comps: &[String]) -> Result<PathBuf> {
    let mut out = dest.to_path_buf();
    for c in comps {
        out.push(c);
    }
    let joined = comps.join("/");
    let mut depth = 0usize;
    for c in out
        .strip_prefix(dest)
        .map_err(|_| unsafe_path(&joined, "outside"))?
        .components()
    {
        match c {
            Component::Normal(_) => depth += 1,
            _ => return Err(unsafe_path(&joined, "outside")),
        }
    }
    if depth != comps.len() {
        return Err(unsafe_path(&joined, "outside"));
    }
    Ok(out)
}

pub fn no_symlink_below(dest: &Path, target: &Path) -> Result<()> {
    let rel = target
        .strip_prefix(dest)
        .map_err(|_| unsafe_path(&target.display().to_string(), "outside"))?;
    let mut cur = dest.to_path_buf();
    for c in rel.components() {
        cur.push(c);
        match std::fs::symlink_metadata(&cur) {
            Ok(m) if m.file_type().is_symlink() => {
                return Err(unsafe_path(&rel.display().to_string(), "symlink"))
            }
            Ok(_) => {}
            Err(_) => break,
        }
    }
    Ok(())
}

pub fn unique(dir: &Path, name: &str, taken: &dyn Fn(&Path) -> bool) -> PathBuf {
    let first = dir.join(name);
    if !exists(&first) && !taken(&first) {
        return first;
    }
    let (stem, ext) = match name.rfind('.') {
        Some(i) if i > 0 => (&name[..i], &name[i..]),
        _ => (name, ""),
    };
    for n in 1..10_000 {
        let p = dir.join(format!("{stem} ({n}){ext}"));
        if !exists(&p) && !taken(&p) {
            return p;
        }
    }
    dir.join(format!("{stem} ({}){ext}", crate::new_id()))
}

pub fn exists(p: &Path) -> bool {
    std::fs::symlink_metadata(p).is_ok()
}

#[derive(Debug, Clone, Serialize)]
pub struct Source {
    pub rel: String,
    #[serde(skip)]
    pub path: PathBuf,
    pub size: u64,
}

#[derive(Debug, Default, Serialize)]
pub struct Sources {
    pub files: Vec<Source>,
    pub dirs: Vec<String>,
    pub skipped: Vec<String>,
}

pub fn collect(paths: &[PathBuf]) -> Result<Sources> {
    let mut out = Sources::default();
    let mut tops = HashSet::new();
    for p in paths {
        let m = std::fs::symlink_metadata(p).map_err(|e| Error::io(p, &e))?;
        let name = p
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| Error::invalid("paths", format!("no usable name: {}", p.display())))?
            .to_string();
        if !tops.insert(name.to_lowercase()) {
            return Err(
                Error::new("duplicate_name", format!("two items are named {name}"))
                    .with("name", name),
            );
        }
        if m.file_type().is_symlink() {
            out.skipped.push(name);
        } else if m.is_dir() {
            out.dirs.push(name.clone());
            walk(p, &name, &mut out)?;
        } else if m.is_file() {
            out.files.push(Source {
                rel: name,
                path: p.clone(),
                size: m.len(),
            });
        } else {
            out.skipped.push(name);
        }
    }
    let files: Vec<&str> = out.files.iter().map(|f| f.rel.as_str()).collect();
    let dirs: Vec<&str> = out.dirs.iter().map(|d| d.as_str()).collect();
    check_list(&files, &dirs)?;
    Ok(out)
}

fn walk(dir: &Path, rel: &str, out: &mut Sources) -> Result<()> {
    let mut entries: Vec<_> = std::fs::read_dir(dir)
        .map_err(|e| Error::io(dir, &e))?
        .filter_map(|e| e.ok())
        .collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let path = e.path();
        let name = match e.file_name().to_str() {
            Some(n) => n.to_string(),
            None => {
                out.skipped
                    .push(format!("{rel}/{}", e.file_name().to_string_lossy()));
                continue;
            }
        };
        let r = format!("{rel}/{name}");
        let ft = match e.file_type() {
            Ok(t) => t,
            Err(_) => {
                out.skipped.push(r);
                continue;
            }
        };
        if ft.is_symlink() {
            out.skipped.push(r);
        } else if ft.is_dir() {
            out.dirs.push(r.clone());
            walk(&path, &r, out)?;
        } else if ft.is_file() {
            let size = e.metadata().map_err(|e| Error::io(&path, &e))?.len();
            out.files.push(Source { rel: r, path, size });
        } else {
            out.skipped.push(r);
        }
    }
    Ok(())
}

pub fn available_space(dir: &Path) -> Option<u64> {
    let mut d = dir.to_path_buf();
    loop {
        if d.exists() {
            return fs4::available_space(&d).ok();
        }
        if !d.pop() {
            return None;
        }
    }
}

pub fn check_space(needed: u64, available: Option<u64>) -> Result<()> {
    const MARGIN: u64 = 64 << 20;
    match available {
        Some(a) if a < needed.saturating_add(MARGIN) => Err(Error::new(
            "no_space",
            format!("not enough free space: {needed} bytes needed, {a} available"),
        )
        .with("needed", needed)
        .with("available", a)),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ATTACKS: &[(&str, &str)] = &[
        ("", "empty"),
        ("/etc/passwd", "absolute"),
        ("//server/share/x", "absolute"),
        ("\\\\server\\share\\x", "backslash"),
        ("..\\..\\windows\\system32", "backslash"),
        ("C:/Windows/win.ini", "drive_prefix"),
        ("c:evil.txt", "drive_prefix"),
        ("../secret", "dot_component"),
        ("a/../../secret", "dot_component"),
        ("a/./b", "dot_component"),
        ("..", "dot_component"),
        ("a//b", "empty_component"),
        ("a/", "empty_component"),
        ("CON", "reserved_name"),
        ("con.txt", "reserved_name"),
        ("docs/NUL.tar.gz", "reserved_name"),
        ("COM1", "reserved_name"),
        ("lpt9.log", "reserved_name"),
        ("COM¹.txt", "reserved_name"),
        ("CONIN$", "reserved_name"),
        ("AUX .txt", "reserved_name"),
        ("file.txt:stream", "invalid_character"),
        ("what?.txt", "invalid_character"),
        ("pipe|name", "invalid_character"),
        ("star*", "invalid_character"),
        ("quote\".txt", "invalid_character"),
        ("lt<gt>", "invalid_character"),
        ("nul\0byte", "invalid_character"),
        ("new\nline", "invalid_character"),
        ("tab\tname", "invalid_character"),
        ("gnp.\u{202E}exe", "invalid_character"),
        ("trailing.", "trailing_dot_or_space"),
        ("trailing ", "trailing_dot_or_space"),
        (".opentransfer-partial/x", "reserved_name"),
    ];

    #[test]
    fn attack_paths_are_rejected() {
        for (p, reason) in ATTACKS {
            let e = validate_rel(p).expect_err(p);
            assert_eq!(e.code, "unsafe_path", "{p}");
            assert_eq!(e.params["reason"], *reason, "{p}");
        }
        let long = "a".repeat(256);
        assert_eq!(
            validate_rel(&long).unwrap_err().params["reason"],
            "too_long"
        );
        let deep = vec!["d"; 65].join("/");
        assert_eq!(
            validate_rel(&deep).unwrap_err().params["reason"],
            "too_deep"
        );
        let huge = vec!["abcdefgh"; 120].join("/");
        assert_eq!(
            validate_rel(&huge).unwrap_err().params["reason"],
            "too_long"
        );
    }

    #[test]
    fn normal_names_are_accepted() {
        for p in [
            "photo.jpg",
            "Ferien 2026/Tag 1/IMG_0001.JPG",
            ".hidden",
            "Grüsse – Zürich.txt",
            "console.log",
            "COM10",
            "LPT",
            "a..b",
            "日本語/ファイル.txt",
        ] {
            assert!(validate_rel(p).is_ok(), "{p}");
        }
    }

    #[test]
    fn list_checks() {
        assert!(check_list(&["a/b.txt", "a/c.txt"], &["a"]).is_ok());
        assert_eq!(
            check_list(&["a.txt", "A.TXT"], &[]).unwrap_err().params["reason"],
            "duplicate"
        );
        assert_eq!(
            check_list(&["a", "a/b"], &[]).unwrap_err().params["reason"],
            "file_and_folder"
        );
        assert!(check_list(&["ok", "../x"], &[]).is_err());
        assert!(check_list(&["ok"], &["../d"]).is_err());
    }

    #[test]
    fn joined_paths_stay_inside() {
        let d = tempfile::tempdir().unwrap();
        let base = d.path();
        let p = join_inside(base, &validate_rel("x/y.txt").unwrap()).unwrap();
        assert!(p.starts_with(base));
        assert!(join_inside(base, &["..".into()]).is_err());
        assert!(join_inside(base, &["/abs".into()]).is_err());
        #[cfg(windows)]
        assert!(join_inside(base, &["C:".into(), "x".into()]).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn symlinks_in_destination_are_refused() {
        let d = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(outside.path(), d.path().join("link")).unwrap();
        let t = join_inside(d.path(), &["link".into(), "f".into()]).unwrap();
        assert_eq!(
            no_symlink_below(d.path(), &t).unwrap_err().params["reason"],
            "symlink"
        );
        let ok = join_inside(d.path(), &["real".into(), "f".into()]).unwrap();
        assert!(no_symlink_below(d.path(), &ok).is_ok());
    }

    #[test]
    fn unique_never_reuses_existing() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("a.txt"), "x").unwrap();
        std::fs::write(d.path().join("a (1).txt"), "x").unwrap();
        let none = |_: &Path| false;
        assert_eq!(unique(d.path(), "a.txt", &none), d.path().join("a (2).txt"));
        assert_eq!(unique(d.path(), "b", &none), d.path().join("b"));
        std::fs::create_dir(d.path().join("Photos")).unwrap();
        assert_eq!(
            unique(d.path(), "Photos", &none),
            d.path().join("Photos (1)")
        );
        let taken = |p: &Path| p.ends_with("c.txt");
        assert_eq!(
            unique(d.path(), "c.txt", &taken),
            d.path().join("c (1).txt")
        );
    }

    #[test]
    fn collect_skips_symlinks() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("Folder");
        std::fs::create_dir_all(f.join("sub/empty")).unwrap();
        std::fs::write(f.join("a.txt"), "aaa").unwrap();
        std::fs::write(f.join("sub/b.bin"), [0u8; 10]).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink("/etc/passwd", f.join("link")).unwrap();
        let s = collect(&[f]).unwrap();
        let rels: Vec<_> = s.files.iter().map(|x| x.rel.as_str()).collect();
        assert_eq!(rels, vec!["Folder/a.txt", "Folder/sub/b.bin"]);
        assert!(s.dirs.contains(&"Folder/sub/empty".to_string()));
        #[cfg(unix)]
        assert_eq!(s.skipped, vec!["Folder/link"]);
    }

    #[test]
    fn space_check() {
        assert!(check_space(10, Some(1 << 30)).is_ok());
        assert_eq!(
            check_space(1 << 30, Some(1 << 30)).unwrap_err().code,
            "no_space"
        );
        assert!(check_space(1 << 40, None).is_ok());
    }
}
