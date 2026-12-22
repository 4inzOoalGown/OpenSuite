use crate::{Error, Result};
use globset::{GlobBuilder, GlobSet, GlobSetBuilder};

pub const META_DIR: &str = ".opensync";

#[derive(Debug, Clone)]
pub struct Selection {
    ignore: GlobSet,
    include: Vec<String>,
}

impl Default for Selection {
    fn default() -> Self {
        Selection {
            ignore: GlobSet::empty(),
            include: vec![],
        }
    }
}

fn glob(pattern: &str) -> Result<globset::Glob> {
    GlobBuilder::new(pattern)
        .literal_separator(true)
        .backslash_escape(true)
        .build()
        .map_err(|e| {
            Error::new("bad_pattern", format!("{pattern}: {e}"))
                .with("pattern", pattern.to_string())
        })
}

pub fn check_patterns(patterns: &[String]) -> Result<()> {
    Selection::new(patterns, &[]).map(|_| ())
}

pub fn clean_prefix(p: &str) -> Result<String> {
    let s = p.trim().replace('\\', "/");
    let s = s.trim_matches('/').to_string();
    if s.is_empty() || !valid_path(&s) {
        return Err(
            Error::new("bad_subfolder", format!("not a relative subfolder: {p}"))
                .with("path", p.to_string()),
        );
    }
    Ok(s)
}

impl Selection {
    pub fn new(ignore: &[String], include: &[String]) -> Result<Selection> {
        let mut b = GlobSetBuilder::new();
        for raw in ignore {
            let p = raw.trim();
            if p.is_empty() || p.starts_with('#') {
                continue;
            }
            let (anchored, body) = match p.strip_prefix('/') {
                Some(rest) => (true, rest),
                None => (false, p),
            };
            let body = body.trim_end_matches('/');
            if body.is_empty() {
                return Err(Error::new("bad_pattern", format!("{raw}: empty pattern"))
                    .with("pattern", raw.to_string()));
            }
            let base = if anchored || body.starts_with("**/") {
                body.to_string()
            } else {
                format!("**/{body}")
            };
            b.add(glob(&base)?);
            b.add(glob(&format!("{base}/**"))?);
        }
        let ignore = b
            .build()
            .map_err(|e| Error::new("bad_pattern", e.to_string()))?;
        let include = include
            .iter()
            .filter(|s| !s.trim().is_empty())
            .map(|s| clean_prefix(s))
            .collect::<Result<Vec<_>>>()?;
        Ok(Selection { ignore, include })
    }

    pub fn ignored(&self, path: &str) -> bool {
        is_meta(path) || self.ignore.is_match(path)
    }

    pub fn selected(&self, path: &str) -> bool {
        !self.ignored(path) && within(&self.include, path)
    }

    pub fn walk_dir(&self, dir: &str) -> bool {
        if self.ignored(dir) {
            return false;
        }
        self.include.is_empty()
            || self
                .include
                .iter()
                .any(|i| under(dir, i) || i.starts_with(&format!("{dir}/")))
    }
}

fn under(path: &str, prefix: &str) -> bool {
    path == prefix || (path.starts_with(prefix) && path.as_bytes().get(prefix.len()) == Some(&b'/'))
}

pub fn within(include: &[String], path: &str) -> bool {
    include.is_empty() || include.iter().any(|i| under(path, i))
}

pub fn is_meta(path: &str) -> bool {
    path == META_DIR || path.starts_with(".opensync/")
}

pub fn valid_path(p: &str) -> bool {
    if p.is_empty() || p.len() > 4096 || p.starts_with('/') || p.ends_with('/') {
        return false;
    }
    p.split('/').all(|c| {
        !c.is_empty()
            && c != "."
            && c != ".."
            && c.len() <= 255
            && !c.chars().any(|ch| {
                ch.is_control() || matches!(ch, '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
            })
            && !c.ends_with(' ')
            && !c.ends_with('.')
            && !reserved(c)
    })
}

fn reserved(c: &str) -> bool {
    let stem = c.split('.').next().unwrap_or("").to_ascii_uppercase();
    matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.as_bytes()[3].is_ascii_digit())
}

pub fn remote_ok(p: &str) -> bool {
    valid_path(p)
        && !is_meta(p)
        && !p.eq_ignore_ascii_case(META_DIR)
        && !p.to_ascii_lowercase().starts_with(".opensync/")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(i: &[&str], inc: &[&str]) -> Selection {
        Selection::new(
            &i.iter().map(|x| x.to_string()).collect::<Vec<_>>(),
            &inc.iter().map(|x| x.to_string()).collect::<Vec<_>>(),
        )
        .unwrap()
    }

    #[test]
    fn patterns() {
        let x = s(
            &["*.tmp", "build/", "/top.txt", "# comment", "node_modules"],
            &[],
        );
        assert!(x.ignored("a.tmp"));
        assert!(x.ignored("d/e/a.tmp"));
        assert!(!x.ignored("a.tmpx"));
        assert!(x.ignored("build"));
        assert!(x.ignored("src/build/out.o"));
        assert!(x.ignored("top.txt"));
        assert!(!x.ignored("sub/top.txt"));
        assert!(x.ignored("web/node_modules/react/index.js"));
        assert!(x.ignored(".opensync/index.json"));
        assert!(!x.ignored("docs/readme.md"));
        assert!(Selection::new(&["a[".into()], &[]).is_err());
    }

    #[test]
    fn include_subfolders() {
        let x = s(&[], &["docs", "photos/2026/"]);
        assert!(x.selected("docs/a.txt"));
        assert!(x.selected("photos/2026/b.jpg"));
        assert!(!x.selected("photos/2025/b.jpg"));
        assert!(!x.selected("docsx/a.txt"));
        assert!(x.walk_dir("photos"));
        assert!(!x.walk_dir("music"));
        assert!(Selection::new(&[], &["../up".into()]).is_err());
    }

    #[test]
    fn remote_paths() {
        for ok in ["a.txt", "d/e/f.bin", "Ünïcode/naïve.md", ".hidden"] {
            assert!(remote_ok(ok), "{ok}");
        }
        for bad in [
            "",
            "/abs",
            "a/../b",
            "./a",
            "a//b",
            "a\\b",
            "c:x",
            ".opensync/index.json",
            ".OpenSync/x",
            "CON.txt",
            "a/b/",
            "nul",
            "trail.",
        ] {
            assert!(!remote_ok(bad), "{bad}");
        }
    }
}
