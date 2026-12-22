use super::{chunks, Engine, Request, Suggestion};
use crate::text::{self, Part};
use crate::{lang, Error, Result};
use serde_json::{json, Value};
use std::net::IpAddr;
use std::sync::Arc;
use std::time::Duration;

#[derive(Debug, Clone, PartialEq)]
pub struct Endpoint {
    pub base: String,
    pub host: String,
    pub https: bool,
    pub loopback: bool,
}

pub fn host_is_loopback(h: &str) -> bool {
    let h = h.trim_start_matches('[').trim_end_matches(']');
    h.eq_ignore_ascii_case("localhost") || h.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

impl Endpoint {
    pub fn parse(raw: &str) -> Result<Endpoint> {
        let base = raw.trim().trim_end_matches('/').to_string();
        let bad = |m: &str| Error::new("bad_url", m.to_string()).with("url", base.clone());
        let (https, rest) = if let Some(r) = base.strip_prefix("https://") {
            (true, r)
        } else if let Some(r) = base.strip_prefix("http://") {
            (false, r)
        } else {
            return Err(bad("the address must start with http:// or https://"));
        };
        let authority = rest.split('/').next().unwrap_or("");
        if authority.is_empty()
            || authority.contains('@')
            || base.contains(['?', '#'])
            || base.chars().any(|c| c.is_whitespace() || c.is_control())
        {
            return Err(bad("the address is not valid"));
        }
        let host = if let Some(v6) = authority.strip_prefix('[') {
            format!("[{}]", v6.split(']').next().unwrap_or(""))
        } else {
            authority
                .rsplit_once(':')
                .map_or(authority, |(h, _)| h)
                .to_string()
        };
        let loopback = host_is_loopback(&host);
        Ok(Endpoint {
            base,
            host,
            https,
            loopback,
        })
    }

    pub fn loopback_only(raw: &str) -> Result<Endpoint> {
        let e = Endpoint::parse(raw)?;
        if !e.loopback {
            return Err(Error::new("not_loopback", "only servers on this computer (127.0.0.1, ::1 or localhost) are allowed for this engine")
                .with("host", e.host.clone()));
        }
        Ok(e)
    }
}

pub fn test_base(raw: Option<String>) -> Option<String> {
    if !cfg!(debug_assertions) {
        return None;
    }
    let e = Endpoint::parse(&raw?).ok()?;
    e.loopback.then_some(e.base)
}

#[allow(deprecated)]
fn crypto() -> Arc<rustls::crypto::CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

fn agent(timeout: Duration) -> ureq::Agent {
    use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
    let tls = TlsConfig::builder()
        .provider(TlsProvider::Rustls)
        .root_certs(RootCerts::PlatformVerifier)
        .unversioned_rustls_crypto_provider(crypto())
        .build();
    ureq::Agent::config_builder()
        .http_status_as_error(false)
        .max_redirects(0)
        .proxy(None)
        .tls_config(tls)
        .timeout_connect(Some(Duration::from_secs(5)))
        .timeout_global(Some(timeout))
        .user_agent(concat!("OpenTranslate/", env!("CARGO_PKG_VERSION")))
        .build()
        .new_agent()
}

fn net_err(engine: &str, host: &str, e: ureq::Error) -> Error {
    Error::new(
        "engine_unreachable",
        format!("{engine}: {host} is not reachable: {e}"),
    )
    .with("engine", engine)
    .with("host", host)
    .with("detail", e.to_string())
}

fn status_err(engine: &str, host: &str, status: u16, body: &str) -> Error {
    let msg = serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| {
            v["message"]
                .as_str()
                .or(v["error"]["message"].as_str())
                .or(v["error"].as_str())
                .map(str::to_string)
        })
        .unwrap_or_default();
    let short: String = msg.chars().take(200).collect();
    let code = match status {
        401 | 403 => "engine_auth",
        429 | 456 => "engine_quota",
        _ => "engine_status",
    };
    Error::new(code, format!("{engine}: HTTP {status} {short}"))
        .with("engine", engine)
        .with("host", host)
        .with("status", status)
        .with("detail", short)
}

pub fn call(
    engine: &str,
    ep: &Endpoint,
    method: &str,
    path: &str,
    headers: &[(&str, String)],
    body: Option<&Value>,
    timeout: Duration,
) -> Result<Value> {
    let url = format!("{}{path}", ep.base);
    let a = agent(timeout);
    let res = if method == "GET" {
        let mut r = a.get(&url);
        for (k, v) in headers {
            r = r.header(*k, v.as_str());
        }
        r.call()
    } else {
        let mut r = a.post(&url).header("content-type", "application/json");
        for (k, v) in headers {
            r = r.header(*k, v.as_str());
        }
        r.send(body.map(|b| b.to_string()).unwrap_or_default().as_bytes())
    };
    let mut res = res.map_err(|e| net_err(engine, &ep.host, e))?;
    let status = res.status().as_u16();
    let text = res
        .body_mut()
        .with_config()
        .limit(16 * 1024 * 1024)
        .read_to_string()
        .map_err(|e| net_err(engine, &ep.host, e))?;
    if !(200..300).contains(&status) {
        return Err(status_err(engine, &ep.host, status, &text));
    }
    serde_json::from_str(&text).map_err(|e| {
        Error::new(
            "engine_reply",
            format!("{engine}: the answer is not valid JSON"),
        )
        .with("engine", engine)
        .with("detail", e.to_string())
    })
}

fn bad_reply(engine: &str, what: &str) -> Error {
    Error::new(
        "engine_reply",
        format!("{engine}: unexpected answer ({what})"),
    )
    .with("engine", engine)
    .with("detail", what)
}

pub struct Libre {
    pub ep: Endpoint,
    pub key: Option<String>,
    pub timeout: Duration,
}

impl Libre {
    pub fn languages(&self) -> Result<Vec<String>> {
        let v = call(
            "libre",
            &self.ep,
            "GET",
            "/languages",
            &[],
            None,
            Duration::from_secs(5),
        )?;
        Ok(v.as_array()
            .ok_or_else(|| bad_reply("libre", "languages"))?
            .iter()
            .filter_map(|l| l["code"].as_str().map(str::to_string))
            .collect())
    }
}

impl Engine for Libre {
    fn id(&self) -> &'static str {
        "libre"
    }
    fn translate(&self, r: &Request) -> Result<Vec<Suggestion>> {
        let mut out = Vec::with_capacity(r.texts.len());
        for c in chunks(r.texts, 50, 20_000) {
            let mut body = json!({ "q": &r.texts[c.clone()], "source": r.src, "target": r.tgt, "format": "text" });
            if let Some(k) = &self.key {
                body["api_key"] = json!(k);
            }
            let v = call(
                "libre",
                &self.ep,
                "POST",
                "/translate",
                &[],
                Some(&body),
                self.timeout,
            )?;
            let list: Vec<String> = match &v["translatedText"] {
                Value::Array(a) => a
                    .iter()
                    .map(|x| x.as_str().unwrap_or_default().to_string())
                    .collect(),
                Value::String(s) if c.len() == 1 => vec![s.clone()],
                _ => return Err(bad_reply("libre", "translatedText")),
            };
            if list.len() != c.len() {
                return Err(bad_reply("libre", "count"));
            }
            out.extend(list.into_iter().map(|t| Suggestion::mt("libre", t)));
        }
        Ok(out)
    }
}

pub fn to_tags(s: &str) -> String {
    let mut o = String::new();
    for p in text::parts(s) {
        match p {
            Part::Text(t) => o.push_str(&crate::xml::escape_text(t)),
            Part::Ph(n) => o.push_str(&format!("<x id=\"{n}\"/>")),
        }
    }
    o
}

pub fn from_tags(s: &str) -> String {
    let mut o = String::new();
    let mut rest = s;
    while let Some(i) = rest.find("<x id=\"") {
        o.push_str(&rest[..i]);
        let after = &rest[i + 7..];
        let q = after.find('"').unwrap_or(0);
        let n: Option<usize> = after[..q].parse().ok();
        let tail = &after[q + 1..];
        let skip = if tail.starts_with("/>") {
            2
        } else if tail.starts_with("></x>") {
            5
        } else if tail.starts_with(" />") {
            3
        } else {
            0
        };
        match n {
            Some(n) if skip > 0 => {
                o.push_str(&text::ph(n));
                rest = &tail[skip..];
            }
            _ => {
                o.push_str("<x id=\"");
                rest = after;
            }
        }
    }
    o.push_str(rest);
    unescape_html(&o)
}

fn unescape_html(s: &str) -> String {
    let mut o = String::new();
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        o.push_str(&rest[..i]);
        let after = &rest[i + 1..];
        let end = after.find(';').filter(|e| *e <= 8);
        let rep = end.and_then(|e| {
            let n = &after[..e];
            match n {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                "nbsp" => Some('\u{a0}'),
                _ => n.strip_prefix('#').and_then(|d| {
                    if let Some(h) = d.strip_prefix(['x', 'X']) {
                        u32::from_str_radix(h, 16).ok()
                    } else {
                        d.parse().ok()
                    }
                    .and_then(char::from_u32)
                }),
            }
            .map(|c| (c, e))
        });
        match rep {
            Some((c, e)) => {
                o.push(c);
                rest = &after[e + 1..];
            }
            None => {
                o.push('&');
                rest = after;
            }
        }
    }
    o.push_str(rest);
    o
}

pub struct DeepL {
    pub ep: Endpoint,
    pub key: String,
    pub timeout: Duration,
}

impl DeepL {
    pub fn base_for(key: &str) -> &'static str {
        if key.trim_end().ends_with(":fx") {
            "https://api-free.deepl.com"
        } else {
            "https://api.deepl.com"
        }
    }
}

impl Engine for DeepL {
    fn id(&self) -> &'static str {
        "deepl"
    }
    fn translate(&self, r: &Request) -> Result<Vec<Suggestion>> {
        let mut out = Vec::with_capacity(r.texts.len());
        let auth = format!("DeepL-Auth-Key {}", self.key.trim());
        for c in chunks(r.texts, 50, 30_000) {
            let texts: Vec<String> = r.texts[c.clone()].iter().map(|t| to_tags(t)).collect();
            let body = json!({
                "text": texts, "source_lang": lang::deepl_source(r.src), "target_lang": lang::deepl_target(r.tgt),
                "tag_handling": "xml", "ignore_tags": ["x"]
            });
            let v = call(
                "deepl",
                &self.ep,
                "POST",
                "/v2/translate",
                &[("authorization", auth.clone())],
                Some(&body),
                self.timeout,
            )?;
            let list = v["translations"]
                .as_array()
                .ok_or_else(|| bad_reply("deepl", "translations"))?;
            if list.len() != c.len() {
                return Err(bad_reply("deepl", "count"));
            }
            for t in list {
                out.push(Suggestion::mt(
                    "deepl",
                    from_tags(t["text"].as_str().unwrap_or_default()),
                ));
            }
        }
        Ok(out)
    }
}

pub struct Google {
    pub ep: Endpoint,
    pub key: String,
    pub timeout: Duration,
}

pub const GOOGLE_BASE: &str = "https://translation.googleapis.com";

impl Engine for Google {
    fn id(&self) -> &'static str {
        "google"
    }
    fn translate(&self, r: &Request) -> Result<Vec<Suggestion>> {
        let mut out = Vec::with_capacity(r.texts.len());
        for c in chunks(r.texts, 100, 25_000) {
            let texts: Vec<String> = r.texts[c.clone()].iter().map(|t| to_tags(t)).collect();
            let body = json!({ "q": texts, "source": lang::google(r.src), "target": lang::google(r.tgt), "format": "html" });
            let v = call(
                "google",
                &self.ep,
                "POST",
                "/language/translate/v2",
                &[("x-goog-api-key", self.key.trim().to_string())],
                Some(&body),
                self.timeout,
            )?;
            let list = v["data"]["translations"]
                .as_array()
                .ok_or_else(|| bad_reply("google", "translations"))?;
            if list.len() != c.len() {
                return Err(bad_reply("google", "count"));
            }
            for t in list {
                out.push(Suggestion::mt(
                    "google",
                    from_tags(t["translatedText"].as_str().unwrap_or_default()),
                ));
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn endpoints() {
        assert!(Endpoint::loopback_only("http://127.0.0.1:5000").is_ok());
        assert!(Endpoint::loopback_only("http://[::1]:5000/").is_ok());
        assert!(Endpoint::loopback_only("http://localhost").is_ok());
        assert_eq!(
            Endpoint::loopback_only("http://192.168.1.5:5000")
                .unwrap_err()
                .code,
            "not_loopback"
        );
        assert_eq!(
            Endpoint::loopback_only("https://libretranslate.com")
                .unwrap_err()
                .code,
            "not_loopback"
        );
        assert_eq!(
            Endpoint::loopback_only("http://user@127.0.0.1")
                .unwrap_err()
                .code,
            "bad_url"
        );
        assert_eq!(
            Endpoint::loopback_only("ftp://127.0.0.1").unwrap_err().code,
            "bad_url"
        );
        assert_eq!(
            test_base(Some("http://127.0.0.1:9".into())).as_deref(),
            Some("http://127.0.0.1:9")
        );
        assert_eq!(test_base(Some("https://api.deepl.com".into())), None);
        assert_eq!(DeepL::base_for("abc:fx"), "https://api-free.deepl.com");
    }

    #[test]
    fn tag_conversion() {
        let s = format!("A & {}b{} <c>", text::ph(1), text::ph(2));
        let t = to_tags(&s);
        assert_eq!(t, "A &amp; <x id=\"1\"/>b<x id=\"2\"/> &lt;c&gt;");
        assert_eq!(from_tags(&t), s);
        assert_eq!(
            from_tags("X <x id=\"1\"></x> &#39;y&#39;"),
            format!("X {} 'y'", text::ph(1))
        );
    }
}
