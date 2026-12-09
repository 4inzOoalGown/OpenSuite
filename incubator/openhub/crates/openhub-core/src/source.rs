use std::io::Read;
use std::path::{Path, PathBuf};

use crate::error::{Error, Result};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    Https(String),
    Local(PathBuf),
}

const MAX_CATALOG: u64 = 16 * 1024 * 1024;

impl Source {
    pub fn parse(s: &str) -> Result<Source> {
        if s.starts_with("https://") {
            Ok(Source::Https(s.to_string()))
        } else if s.contains("://") {
            Err(Error::Refused(format!(
                "only https:// or local paths are allowed, got {s}"
            )))
        } else {
            Ok(Source::Local(PathBuf::from(s)))
        }
    }

    pub fn resolve(&self, url: &str) -> Result<Source> {
        if url.starts_with("https://") {
            return Ok(Source::Https(url.to_string()));
        }
        if url.contains("://") {
            return Err(Error::Refused(format!(
                "artifact url scheme not allowed: {url}"
            )));
        }
        match self {
            Source::Https(base) => {
                let cut = base.rfind('/').map(|i| i + 1).unwrap_or(base.len());
                Ok(Source::Https(format!("{}{}", &base[..cut], url)))
            }
            Source::Local(p) => Ok(Source::Local(
                p.parent().unwrap_or(Path::new(".")).join(url),
            )),
        }
    }

    pub fn open(&self) -> Result<(Box<dyn Read + Send>, Option<u64>)> {
        match self {
            Source::Local(p) => {
                let f = std::fs::File::open(p)
                    .map_err(|e| Error::NotFound(format!("{}: {e}", p.display())))?;
                let len = f.metadata()?.len();
                Ok((Box::new(f), Some(len)))
            }
            Source::Https(url) => {
                let resp = ureq::AgentBuilder::new()
                    .redirects(5)
                    .https_only(true)
                    .timeout_connect(std::time::Duration::from_secs(20))
                    .timeout_read(std::time::Duration::from_secs(60))
                    .user_agent(concat!("OpenHub/", env!("CARGO_PKG_VERSION")))
                    .build()
                    .get(url)
                    .call()
                    .map_err(|e| Error::Network(e.to_string()))?;
                let len = resp.header("content-length").and_then(|v| v.parse().ok());
                Ok((Box::new(resp.into_reader()), len))
            }
        }
    }

    pub fn read_small(&self) -> Result<Vec<u8>> {
        let (r, _) = self.open()?;
        let mut out = Vec::new();
        r.take(MAX_CATALOG + 1).read_to_end(&mut out)?;
        if out.len() as u64 > MAX_CATALOG {
            return Err(Error::Refused("catalogue larger than 16 MiB".into()));
        }
        Ok(out)
    }
}

impl std::fmt::Display for Source {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Source::Https(u) => write!(f, "{u}"),
            Source::Local(p) => write!(f, "{}", p.display()),
        }
    }
}
