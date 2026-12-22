#![allow(dead_code)]

use opentranslate_core::secrets::{Keychain, PlainFile, Secrets};
use opentranslate_core::service::Host;
use opentranslate_core::Error;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::sync::{Arc, Mutex};

pub fn host(dir: &Path, cloud: Option<String>) -> Host {
    let data = dir.join("data");
    Host::new(
        data.clone(),
        Secrets {
            keychain: Box::new(Keychain { disabled: true }),
            file: PlainFile::new(&data),
        },
        cloud,
    )
}

pub fn call(h: &Host, cmd: &str, args: Value) -> Result<Value, Error> {
    h.run(cmd, &args, &|_| {})
}

pub fn ok(h: &Host, cmd: &str, args: Value) -> Value {
    call(h, cmd, args.clone()).unwrap_or_else(|e| panic!("{cmd} {args}: {e:?}"))
}

pub fn code(h: &Host, cmd: &str, args: Value) -> String {
    match call(h, cmd, args) {
        Ok(v) => panic!("{cmd} should fail but returned {v}"),
        Err(e) => e.code.to_string(),
    }
}

#[derive(Debug, Clone)]
pub struct Req {
    pub method: String,
    pub path: String,
    pub headers: Vec<(String, String)>,
    pub body: String,
}

impl Req {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

pub struct Fake {
    pub url: String,
    pub log: Arc<Mutex<Vec<Req>>>,
}

fn fake_tr(prefix: &str, t: &str) -> String {
    format!("{prefix}[{t}]")
}

fn respond(r: &Req) -> (u16, String) {
    let body: Value = serde_json::from_str(&r.body).unwrap_or(Value::Null);
    match (r.method.as_str(), r.path.as_str()) {
        ("GET", "/languages") => (
            200,
            json!([{ "code": "en", "name": "English" }, { "code": "de", "name": "German" }])
                .to_string(),
        ),
        ("POST", "/translate") => {
            let q: Vec<String> = body["q"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .map(|x| fake_tr("LT", x.as_str().unwrap_or("")))
                        .collect()
                })
                .unwrap_or_default();
            (200, json!({ "translatedText": q }).to_string())
        }
        ("POST", "/v2/translate") => {
            if r.header("authorization")
                .is_none_or(|a| !a.starts_with("DeepL-Auth-Key "))
            {
                return (403, json!({ "message": "Forbidden" }).to_string());
            }
            let t: Vec<Value> = body["text"].as_array().map(|a| a.iter().map(|x| json!({ "detected_source_language": "EN", "text": fake_tr("DL", x.as_str().unwrap_or("")) })).collect()).unwrap_or_default();
            (200, json!({ "translations": t }).to_string())
        }
        ("POST", "/language/translate/v2") => {
            if r.header("x-goog-api-key").is_none() {
                return (
                    403,
                    json!({ "error": { "message": "API key missing" } }).to_string(),
                );
            }
            let t: Vec<Value> = body["q"].as_array().map(|a| a.iter().map(|x| json!({ "translatedText": fake_tr("GT", x.as_str().unwrap_or("")) })).collect()).unwrap_or_default();
            (200, json!({ "data": { "translations": t } }).to_string())
        }
        _ => (404, json!({ "error": "not found" }).to_string()),
    }
}

pub fn fake_server() -> Fake {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://127.0.0.1:{}", l.local_addr().unwrap().port());
    let log = Arc::new(Mutex::new(Vec::new()));
    let lg = log.clone();
    std::thread::spawn(move || {
        for s in l.incoming() {
            let Ok(mut s) = s else { continue };
            let mut rd = BufReader::new(s.try_clone().unwrap());
            let mut line = String::new();
            if rd.read_line(&mut line).is_err() {
                continue;
            }
            let mut it = line.split_whitespace();
            let method = it.next().unwrap_or("").to_string();
            let path = it.next().unwrap_or("").to_string();
            let mut headers = Vec::new();
            loop {
                let mut h = String::new();
                if rd.read_line(&mut h).is_err() || h.trim().is_empty() {
                    break;
                }
                if let Some((k, v)) = h.trim().split_once(':') {
                    headers.push((k.trim().to_string(), v.trim().to_string()));
                }
            }
            let len: usize = headers
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case("content-length"))
                .and_then(|(_, v)| v.parse().ok())
                .unwrap_or(0);
            let mut body = vec![0; len];
            let _ = rd.read_exact(&mut body);
            let req = Req {
                method,
                path,
                headers,
                body: String::from_utf8_lossy(&body).into_owned(),
            };
            let (code, out) = respond(&req);
            lg.lock().unwrap().push(req);
            let _ = write!(s, "HTTP/1.1 {code} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{out}", out.len());
            let _ = s.flush();
        }
    });
    Fake { url, log }
}

pub fn closed_port() -> String {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let p = l.local_addr().unwrap().port();
    drop(l);
    format!("http://127.0.0.1:{p}")
}

pub fn make_docx(body: &str) -> Vec<u8> {
    let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let o = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    w.start_file("[Content_Types].xml", o).unwrap();
    w.write_all(br#"<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="xml" ContentType="application/xml"/></Types>"#).unwrap();
    w.start_file("word/document.xml", o).unwrap();
    w.write_all(format!(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>{body}</w:body></w:document>"#).as_bytes()).unwrap();
    w.start_file("word/header1.xml", o).unwrap();
    w.write_all(br#"<?xml version="1.0" encoding="UTF-8"?><w:hdr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:p><w:r><w:t>Confidential</w:t></w:r></w:p></w:hdr>"#).unwrap();
    w.finish().unwrap().into_inner()
}

pub fn docx_part(docx: &[u8], name: &str) -> String {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(docx)).unwrap();
    let mut s = String::new();
    z.by_name(name).unwrap().read_to_string(&mut s).unwrap();
    s
}

pub fn make_zip(files: &[(&str, &str)]) -> Vec<u8> {
    let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, body) in files {
        let m = if *name == "mimetype" {
            zip::CompressionMethod::Stored
        } else {
            zip::CompressionMethod::Deflated
        };
        let o = zip::write::SimpleFileOptions::default().compression_method(m);
        w.start_file(*name, o).unwrap();
        w.write_all(body.as_bytes()).unwrap();
    }
    w.finish().unwrap().into_inner()
}
