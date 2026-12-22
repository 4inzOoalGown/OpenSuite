use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use crate::error::{Error, Result};
use crate::net::{Network, Response};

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

    pub fn open(&self, net: &Network, from: u64) -> Result<Response> {
        match self {
            Source::Local(p) => {
                let mut f = std::fs::File::open(p)
                    .map_err(|e| Error::NotFound(format!("{}: {e}", p.display())))?;
                let len = f.metadata()?.len();
                let from = from.min(len);
                f.seek(SeekFrom::Start(from))?;
                Ok(Response {
                    reader: Box::new(f),
                    length: Some(len - from),
                    offset: from,
                })
            }
            Source::Https(url) => net.get(url, from),
        }
    }

    pub fn read_small(&self, net: &Network) -> Result<Vec<u8>> {
        let r = self.open(net, 0)?.reader;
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
