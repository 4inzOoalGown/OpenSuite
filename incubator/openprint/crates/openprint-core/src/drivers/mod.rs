pub mod moonraker;
pub mod octoprint;
pub mod prusalink;

use crate::net::{Auth, Http};
use crate::printer::{Driver, Kind};
use crate::Result;

pub fn connect(kind: Kind, url: &str, auth: Auth) -> Result<Box<dyn Driver>> {
    let http = Http::new(url, auth)?;
    Ok(match kind {
        Kind::Moonraker => Box::new(moonraker::Moonraker { http }),
        Kind::Octoprint => Box::new(octoprint::OctoPrint { http }),
        Kind::Prusalink => Box::new(prusalink::PrusaLink { http }),
    })
}

pub(crate) fn snapshot_reply(r: crate::net::Reply, what: &str) -> Result<crate::printer::Snapshot> {
    crate::net::expect_ok(&r, what)?;
    let mime = r
        .content_type
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    let mime = match mime.as_str() {
        "image/jpeg" | "image/png" | "image/webp" => mime,
        _ if r.body.starts_with(&[0xff, 0xd8]) => "image/jpeg".into(),
        _ if r.body.starts_with(b"\x89PNG") => "image/png".into(),
        _ => {
            return Err(crate::Error::new(
                "bad_reply",
                format!("{what}: the camera did not send a JPEG or PNG image"),
            ))
        }
    };
    Ok(crate::printer::Snapshot { mime, data: r.body })
}
