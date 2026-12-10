use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, PartialOrd, Ord)]
pub struct Dep {
    pub ecosystem: String,
    pub name: String,
    pub version: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Parsed {
    pub deps: Vec<Dep>,
    pub skipped: Vec<String>,
}

pub const SUPPORTED: &[&str] = &[
    "Cargo.lock",
    "package-lock.json",
    "npm-shrinkwrap.json",
    "requirements.txt",
    "poetry.lock",
    "Pipfile.lock",
];
pub const UNSUPPORTED: &[&str] = &[
    "yarn.lock",
    "pnpm-lock.yaml",
    "Gemfile.lock",
    "go.sum",
    "composer.lock",
    "packages.lock.json",
    "uv.lock",
];

pub fn parse(file_name: &str, text: &str) -> Result<Parsed, String> {
    match file_name {
        "Cargo.lock" => cargo_lock(text),
        "package-lock.json" | "npm-shrinkwrap.json" => package_lock(text),
        "poetry.lock" => poetry_lock(text),
        "Pipfile.lock" => pipfile_lock(text),
        n if n.starts_with("requirements") && n.ends_with(".txt") => Ok(requirements(text)),
        _ => Err("unsupported lock file".into()),
    }
}

pub fn cargo_lock(text: &str) -> Result<Parsed, String> {
    let v: toml::Value = toml::from_str(text).map_err(|e| e.to_string())?;
    let mut p = Parsed::default();
    for pkg in v
        .get("package")
        .and_then(|x| x.as_array())
        .into_iter()
        .flatten()
    {
        let (Some(name), Some(ver)) = (
            pkg.get("name").and_then(|x| x.as_str()),
            pkg.get("version").and_then(|x| x.as_str()),
        ) else {
            continue;
        };
        match pkg.get("source").and_then(|x| x.as_str()) {
            Some(s)
                if s.starts_with("registry+https://github.com/rust-lang/crates.io-index")
                    || s.starts_with("sparse+https://index.crates.io") =>
            {
                p.deps.push(Dep {
                    ecosystem: "crates.io".into(),
                    name: name.into(),
                    version: ver.into(),
                })
            }
            Some(s) => p.skipped.push(format!(
                "{name} {ver} ({})",
                s.split('#').next().unwrap_or(s)
            )),
            None => p.skipped.push(format!("{name} {ver} (local package)")),
        }
    }
    finish(p)
}

fn finish(mut p: Parsed) -> Result<Parsed, String> {
    p.deps.sort();
    p.deps.dedup();
    Ok(p)
}

pub fn package_lock(text: &str) -> Result<Parsed, String> {
    let v: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let mut p = Parsed::default();
    if let Some(pk) = v["packages"].as_object() {
        for (path, e) in pk {
            if path.is_empty() {
                continue;
            }
            if e["link"].as_bool() == Some(true) {
                p.skipped.push(format!("{path} (link)"));
                continue;
            }
            let name = e["name"]
                .as_str()
                .map(String::from)
                .or_else(|| path.rsplit_once("node_modules/").map(|x| x.1.to_string()));
            match (name, e["version"].as_str()) {
                (Some(n), Some(ver)) if !path.contains("node_modules/") => p
                    .skipped
                    .push(format!("{n} {ver} (workspace package {path})")),
                (Some(n), Some(ver)) => p.deps.push(Dep {
                    ecosystem: "npm".into(),
                    name: n,
                    version: ver.into(),
                }),
                _ => p.skipped.push(format!("{path} (no version)")),
            }
        }
    } else if let Some(d) = v["dependencies"].as_object() {
        fn walk(d: &serde_json::Map<String, Value>, p: &mut Parsed, depth: usize) {
            for (n, e) in d {
                match e["version"].as_str() {
                    Some(ver)
                        if ver.starts_with("file:")
                            || ver.starts_with("git")
                            || ver.contains("://") =>
                    {
                        p.skipped.push(format!("{n} {ver}"))
                    }
                    Some(ver) => p.deps.push(Dep {
                        ecosystem: "npm".into(),
                        name: n.clone(),
                        version: ver.into(),
                    }),
                    None => p.skipped.push(format!("{n} (no version)")),
                }
                if depth < 64 {
                    if let Some(sub) = e["dependencies"].as_object() {
                        walk(sub, p, depth + 1);
                    }
                }
            }
        }
        walk(d, &mut p, 0);
    } else {
        return Err("neither \"packages\" nor \"dependencies\" found".into());
    }
    finish(p)
}

pub fn pep503(name: &str) -> String {
    let mut out = String::new();
    let mut sep = false;
    for c in name.trim().chars() {
        if c == '-' || c == '_' || c == '.' {
            sep = true;
        } else {
            if sep && !out.is_empty() {
                out.push('-');
            }
            sep = false;
            out.push(c.to_ascii_lowercase());
        }
    }
    out
}

pub fn requirements(text: &str) -> Parsed {
    let mut p = Parsed::default();
    let mut joined = String::new();
    for raw in text.lines() {
        if let Some(x) = raw.strip_suffix('\\') {
            joined.push_str(x);
            joined.push(' ');
            continue;
        }
        joined.push_str(raw);
        let line = std::mem::take(&mut joined);
        let l = line.split(" #").next().unwrap_or("").trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        if l.starts_with('-') {
            p.skipped
                .push(format!("{l} (option or include not followed)"));
            continue;
        }
        let spec = l
            .split(';')
            .next()
            .unwrap_or("")
            .split(" --")
            .next()
            .unwrap_or("")
            .trim();
        if let Some((name, ver)) = spec.split_once("===").or_else(|| spec.split_once("==")) {
            let name = name.split('[').next().unwrap_or(name).trim();
            let ver = ver.trim();
            if ver.contains('*') || ver.contains(',') || name.is_empty() {
                p.skipped.push(format!("{spec} (not an exact version)"));
            } else {
                p.deps.push(Dep {
                    ecosystem: "PyPI".into(),
                    name: pep503(name),
                    version: ver.into(),
                });
            }
        } else {
            p.skipped.push(format!("{spec} (not pinned with ==)"));
        }
    }
    p.deps.sort();
    p.deps.dedup();
    p
}

pub fn poetry_lock(text: &str) -> Result<Parsed, String> {
    let v: toml::Value = toml::from_str(text).map_err(|e| e.to_string())?;
    let mut p = Parsed::default();
    for pkg in v
        .get("package")
        .and_then(|x| x.as_array())
        .into_iter()
        .flatten()
    {
        let (Some(name), Some(ver)) = (
            pkg.get("name").and_then(|x| x.as_str()),
            pkg.get("version").and_then(|x| x.as_str()),
        ) else {
            continue;
        };
        match pkg
            .get("source")
            .and_then(|s| s.get("type"))
            .and_then(|t| t.as_str())
        {
            Some(t) if t != "legacy" => p.skipped.push(format!("{name} {ver} ({t} source)")),
            _ => p.deps.push(Dep {
                ecosystem: "PyPI".into(),
                name: pep503(name),
                version: ver.into(),
            }),
        }
    }
    finish(p)
}

pub fn pipfile_lock(text: &str) -> Result<Parsed, String> {
    let v: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let mut p = Parsed::default();
    for sec in ["default", "develop"] {
        for (name, e) in v[sec].as_object().into_iter().flatten() {
            match e["version"].as_str().and_then(|x| x.strip_prefix("==")) {
                Some(ver) => p.deps.push(Dep {
                    ecosystem: "PyPI".into(),
                    name: pep503(name),
                    version: ver.into(),
                }),
                None => p.skipped.push(format!("{name} (no pinned version)")),
            }
        }
    }
    finish(p)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names() {
        assert_eq!(pep503("Foo_Bar.baz"), "foo-bar-baz");
        assert_eq!(pep503("a--b"), "a-b");
    }
    #[test]
    fn requirement_lines() {
        let p = requirements("# c\nRequests[socks]==2.0.1 ; python_version > '3'\nflask>=1\n-r other.txt\nfoo==1.* \nbar===1.0 --hash=sha256:x\nmulti==1.0 \\\n  --hash=sha256:y\n");
        let d: Vec<String> = p
            .deps
            .iter()
            .map(|d| format!("{} {}", d.name, d.version))
            .collect();
        assert_eq!(d, vec!["bar 1.0", "multi 1.0", "requests 2.0.1"]);
        assert_eq!(p.skipped.len(), 3);
    }
}
