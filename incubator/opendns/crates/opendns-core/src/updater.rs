use crate::config::{Config, FilterList, ListSource};
use crate::db::{self, ListState};
use crate::filter::{self, bump_generation, list_file};
use crate::tls::{client_config, Roots};
use crate::{now_ms, write_atomic, Error};
use serde::Serialize;
use std::path::Path;
use std::time::Duration;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct UpdateResult {
    pub id: String,
    pub outcome: &'static str,
    pub entries: Option<i64>,
    pub error: Option<String>,
    pub error_code: Option<String>,
    pub kept_previous: bool,
}

pub fn http_client(roots: &Roots) -> reqwest::Client {
    reqwest::Client::builder()
        .tls_backend_preconfigured((*client_config(roots, &[b"h2", b"http/1.1"])).clone())
        .https_only(true)
        .redirect(reqwest::redirect::Policy::custom(|a| {
            if a.url().scheme() != "https" {
                a.error("redirect to a non-https address")
            } else if a.previous().len() >= 5 {
                a.stop()
            } else {
                a.follow()
            }
        }))
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(120))
        .user_agent(concat!("OpenDNS-filter-update/", env!("CARGO_PKG_VERSION")))
        .build()
        .expect("HTTP client")
}

enum Fetched {
    Body(Vec<u8>, Option<String>, Option<String>),
    NotModified,
}

async fn fetch(
    client: &reqwest::Client,
    url: &str,
    st: &ListState,
    max: u64,
) -> Result<Fetched, Error> {
    let mut req = client.get(url.trim());
    if let Some(e) = &st.etag {
        req = req.header("if-none-match", e);
    }
    if let Some(m) = &st.last_modified {
        req = req.header("if-modified-since", m);
    }
    let mut resp = req
        .send()
        .await
        .map_err(|e| Error::new("download_failed", chain(&e)))?;
    if resp.status().as_u16() == 304 {
        return Ok(Fetched::NotModified);
    }
    if !resp.status().is_success() {
        return Err(Error::new(
            "http_status",
            format!("HTTP status {}", resp.status().as_u16()),
        )
        .with("status", resp.status().as_u16()));
    }
    if resp.content_length().is_some_and(|l| l > max) {
        return Err(too_large(max));
    }
    let h = |k: &str| {
        resp.headers()
            .get(k)
            .and_then(|v| v.to_str().ok())
            .map(str::to_string)
    };
    let etag = h("etag");
    let lm = h("last-modified");
    let mut body = Vec::new();
    while let Some(c) = resp
        .chunk()
        .await
        .map_err(|e| Error::new("download_failed", chain(&e)))?
    {
        body.extend_from_slice(&c);
        if body.len() as u64 > max {
            return Err(too_large(max));
        }
    }
    Ok(Fetched::Body(body, etag, lm))
}

fn too_large(max: u64) -> Error {
    Error::new(
        "list_too_large",
        format!("larger than {} MiB", max / (1024 * 1024)),
    )
    .with("max", max / (1024 * 1024))
}

fn chain(e: &dyn std::error::Error) -> String {
    let mut s = e.to_string();
    let mut cur = e.source();
    while let Some(c) = cur {
        s.push_str(": ");
        s.push_str(&c.to_string());
        cur = c.source();
    }
    s
}

fn read_file(path: &str, max: u64) -> Result<Vec<u8>, Error> {
    let p = Path::new(path.trim());
    let meta = std::fs::metadata(p).map_err(|e| Error::io(p, &e))?;
    if !meta.is_file() {
        return Err(Error::new("not_a_file", "not a file").with("path", p.display().to_string()));
    }
    if meta.len() > max {
        return Err(too_large(max));
    }
    std::fs::read(p).map_err(|e| Error::io(p, &e))
}

pub async fn update_one(
    client: &reqwest::Client,
    data: &Path,
    list: &FilterList,
    max: u64,
) -> UpdateResult {
    let conn = db::open(data);
    let mut st = conn
        .as_ref()
        .ok()
        .and_then(|c| db::list_state(c, &list.id).ok())
        .unwrap_or_else(|| ListState {
            id: list.id.clone(),
            ..ListState::default()
        });
    let have_previous = list_file(data, &list.id).exists();
    if !have_previous {
        st.etag = None;
        st.last_modified = None;
    }
    let now = now_ms();
    st.checked_at = Some(now);
    let fetched = match list.source {
        ListSource::Url => fetch(client, &list.url, &st, max).await,
        ListSource::File => read_file(&list.path, max).map(|b| Fetched::Body(b, None, None)),
    };
    let result = match fetched {
        Ok(Fetched::NotModified) => {
            st.error = None;
            st.error_code = None;
            UpdateResult {
                id: list.id.clone(),
                outcome: "not_modified",
                entries: st.entries,
                error: None,
                error_code: None,
                kept_previous: true,
            }
        }
        Ok(Fetched::Body(body, etag, lm)) => match validate(&body) {
            Ok(p) => match write_atomic(&list_file(data, &list.id), &body) {
                Ok(()) => {
                    st.etag = etag;
                    st.last_modified = lm;
                    st.updated_at = Some(now);
                    st.entries = Some(p.report.entries as i64);
                    st.exceptions = Some(p.report.exceptions as i64);
                    st.invalid = Some(p.report.invalid as i64);
                    st.unsupported = Some(p.report.unsupported as i64);
                    st.bytes = Some(body.len() as i64);
                    st.error = None;
                    st.error_code = None;
                    UpdateResult {
                        id: list.id.clone(),
                        outcome: "updated",
                        entries: st.entries,
                        error: None,
                        error_code: None,
                        kept_previous: false,
                    }
                }
                Err(e) => fail(&mut st, list, e, have_previous),
            },
            Err(e) => fail(&mut st, list, e, have_previous),
        },
        Err(e) => fail(&mut st, list, e, have_previous),
    };
    if let Ok(c) = &conn {
        let _ = db::put_list_state(c, &st);
    }
    result
}

fn fail(st: &mut ListState, list: &FilterList, e: Error, kept: bool) -> UpdateResult {
    st.error = Some(e.message.clone());
    st.error_code = Some(e.code.to_string());
    UpdateResult {
        id: list.id.clone(),
        outcome: "failed",
        entries: st.entries,
        error: Some(e.message),
        error_code: Some(e.code.to_string()),
        kept_previous: kept,
    }
}

fn validate(body: &[u8]) -> Result<filter::Parsed, Error> {
    let text = std::str::from_utf8(body)
        .map_err(|_| Error::new("list_format", "the list is not UTF-8 text"))?;
    let p = filter::parse(text);
    filter::check_format(text, &p)?;
    Ok(p)
}

pub async fn update_all(
    data: &Path,
    cfg: &Config,
    roots: &Roots,
    only: Option<&str>,
) -> Vec<UpdateResult> {
    let client = http_client(roots);
    let max = u64::from(cfg.updates.max_list_mib) * 1024 * 1024;
    let mut out = Vec::new();
    for l in cfg.lists.iter().filter(|l| match only {
        Some(id) => l.id == id,
        None => l.enabled,
    }) {
        out.push(update_one(&client, data, l, max).await);
    }
    if out.iter().any(|r| r.outcome == "updated") {
        bump_generation(data);
    }
    out
}

pub fn due(data: &Path, cfg: &Config, now: i64) -> bool {
    if !cfg.updates.enabled {
        return false;
    }
    let Ok(conn) = db::open(data) else {
        return false;
    };
    let interval = i64::from(cfg.updates.interval_hours) * 3_600_000;
    cfg.lists.iter().filter(|l| l.enabled).any(|l| {
        let st = db::list_state(&conn, &l.id).unwrap_or_default();
        st.checked_at.is_none_or(|c| now - c >= interval)
            || !list_file(data, &l.id).exists() && st.checked_at.is_none_or(|c| now - c >= 300_000)
    })
}
