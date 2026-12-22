use crate::db::{Db, Settings};
use crate::identity::{self, Identity};
use crate::net::{self, Node};
use crate::{paths, text, Error, Result};
use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use std::net::{IpAddr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::Arc;

struct Inner {
    rt: Option<tokio::runtime::Runtime>,
    node: Arc<Node>,
    data: PathBuf,
}

impl Drop for Inner {
    fn drop(&mut self) {
        if let Some(rt) = self.rt.take() {
            {
                let _g = rt.enter();
                self.node.shutdown();
            }
            rt.shutdown_background();
        }
    }
}

#[derive(Clone)]
pub struct Host {
    inner: Arc<Inner>,
}

fn arg<T: DeserializeOwned>(args: &Value, key: &str) -> Result<Option<T>> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => serde_json::from_value(v.clone())
            .map(Some)
            .map_err(|e| Error::invalid(key, format!("{key}: {e}"))),
    }
}

fn req<T: DeserializeOwned>(args: &Value, key: &str) -> Result<T> {
    arg(args, key)?.ok_or_else(|| Error::required(key))
}

fn recipients(args: &Value) -> Result<Vec<String>> {
    match arg::<Vec<String>>(args, "fingerprints")? {
        Some(v) => Ok(v),
        None => Ok(vec![req(args, "fingerprint")?]),
    }
}

fn check_name(field: &str, s: &str) -> Result<String> {
    let t = s.trim();
    if t.is_empty() {
        return Err(Error::required(field));
    }
    if t.chars().count() > 64 {
        return Err(
            Error::new("too_long", format!("{field}: at most 64 characters"))
                .with("field", field)
                .with("max", 64),
        );
    }
    if t.chars().any(|c| c.is_control()) {
        return Err(Error::new(
            "control_chars",
            format!("{field} contains control characters"),
        )
        .with("field", field));
    }
    Ok(t.to_string())
}

impl Host {
    pub fn open(data: PathBuf) -> Result<Host> {
        let id = Identity::load_or_create(&data)?;
        let db = Arc::new(Db::open(&data)?);
        let node = Arc::new(Node::new(id, db)?);
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("opentransfer")
            .enable_all()
            .build()
            .map_err(|e| Error::new("runtime", e.to_string()))?;
        Ok(Host {
            inner: Arc::new(Inner {
                rt: Some(rt),
                node,
                data,
            }),
        })
    }

    pub fn node(&self) -> &Arc<Node> {
        &self.inner.node
    }

    pub fn data(&self) -> &Path {
        &self.inner.data
    }

    pub fn link(&self, id: &str) -> Result<text::Link> {
        text::link(&self.inner.node.text(id)?)
            .ok_or_else(|| Error::new("no_link", "the text is not a web address"))
    }

    pub fn dispatch(&self, cmd: &str, args: &Value) -> std::result::Result<Value, String> {
        self.run(cmd, args).map_err(|e| e.to_json())
    }

    pub fn run(&self, cmd: &str, args: &Value) -> Result<Value> {
        let rt = self.inner.rt.as_ref().expect("runtime");
        let _g = rt.enter();
        let node = &self.inner.node;
        let db = &node.db;
        Ok(match cmd {
            "info" => {
                let s = db.settings()?;
                json!({
                    "version": env!("CARGO_PKG_VERSION"),
                    "data": self.inner.data.display().to_string(),
                    "db": db.path.display().to_string(),
                    "key_file": self.inner.data.join(identity::KEY_FILE).display().to_string(),
                    "os": if cfg!(windows) { "windows" } else if cfg!(target_os = "macos") { "macos" } else { "linux" },
                    "name": s.device_name,
                    "fingerprint": node.id.fingerprint,
                    "short": identity::short(&node.id.fingerprint),
                })
            }
            "state" => node.snapshot(),
            "settings" => serde_json::to_value(db.settings()?).unwrap_or(Value::Null),
            "save_settings" => {
                let old = db.settings()?;
                let mut s: Settings = req(args, "settings")?;
                s.device_name = check_name("device_name", &s.device_name)?;
                let dir = PathBuf::from(s.download_dir.trim());
                if !dir.is_absolute() {
                    return Err(Error::new(
                        "not_absolute",
                        format!("not an absolute path: {}", s.download_dir),
                    )
                    .with("path", s.download_dir.clone())
                    .with("field", "download_dir"));
                }
                s.download_dir = dir.display().to_string();
                s.listen_addr = s.listen_addr.trim().to_string();
                s.listen_addr
                    .parse::<IpAddr>()
                    .map_err(|_| Error::invalid("listen_addr", "not an IP address"))?;
                db.save_settings(&s)?;
                let listening = node.listening().is_some();
                if listening && (old.port != s.port || old.listen_addr != s.listen_addr) {
                    let receive = node.snapshot()["receive"] == json!(true);
                    if receive {
                        node.set_receive(false)?;
                        node.set_receive(true)?;
                    }
                }
                node.update_discovery();
                serde_json::to_value(db.settings()?).unwrap_or(Value::Null)
            }
            "set_receive" => {
                let on: bool = req(args, "enabled")?;
                node.set_receive(on)?;
                db.log(
                    if on { "receive_on" } else { "receive_off" },
                    None,
                    json!({ "address": node.listening().map(|a| a.to_string()) }),
                );
                node.snapshot()
            }
            "invite_start" => {
                let a: Option<String> = arg(args, "address")?;
                let ip = match a.filter(|x| !x.trim().is_empty()) {
                    Some(x) => Some(
                        x.trim()
                            .parse::<IpAddr>()
                            .map_err(|_| Error::invalid("address", "not an IP address"))?,
                    ),
                    None => None,
                };
                node.invite_start(ip)?
            }
            "invite_cancel" => {
                node.invite_cancel()?;
                Value::Null
            }
            "pair" => {
                let code: String = req(args, "code")?;
                json!({ "id": node.pair_start(&code)? })
            }
            "pair_decide" => {
                node.pair_decide(&req::<String>(args, "id")?, req(args, "accept")?)?;
                Value::Null
            }
            "pair_dismiss" => {
                node.pair_dismiss(&req::<String>(args, "id")?);
                Value::Null
            }
            "peers" => {
                let own = &node.id.fingerprint;
                Value::Array(
                    db.peers()?
                        .into_iter()
                        .map(|p| {
                            let mut v = serde_json::to_value(&p).unwrap_or(Value::Null);
                            v["short"] = json!(identity::short(&p.fingerprint));
                            v["sas"] = json!(identity::sas(own, &p.fingerprint));
                            v
                        })
                        .collect(),
                )
            }
            "peer_update" => {
                let fp: String = req(args, "fingerprint")?;
                let name = arg::<String>(args, "name")?
                    .map(|n| check_name("name", &n))
                    .transpose()?;
                let address = arg::<String>(args, "address")?
                    .map(|a| {
                        a.trim()
                            .parse::<SocketAddr>()
                            .map(|x| x.to_string())
                            .map_err(|_| {
                                Error::invalid(
                                    "address",
                                    "expected IP address and port, for example 192.168.1.20:47231",
                                )
                            })
                    })
                    .transpose()?;
                if !db.update_peer(&fp, name.as_deref(), address.as_deref())? {
                    return Err(Error::not_found("peer", fp));
                }
                Value::Null
            }
            "unpair" => {
                let fp: String = req(args, "fingerprint")?;
                if !node.unpair(&fp)? {
                    return Err(Error::not_found("peer", fp));
                }
                Value::Null
            }
            "preview" => {
                let p: Vec<String> = req(args, "paths")?;
                let paths: Vec<PathBuf> = p.iter().map(PathBuf::from).collect();
                for x in &paths {
                    if !x.is_absolute() {
                        return Err(Error::new(
                            "not_absolute",
                            format!("not an absolute path: {}", x.display()),
                        )
                        .with("path", x.display().to_string()));
                    }
                }
                let s = paths::collect(&paths)?;
                json!({
                    "files": s.files.len(),
                    "dirs": s.dirs.len(),
                    "total": s.files.iter().map(|f| f.size).sum::<u64>(),
                    "skipped": s.skipped,
                    "items": s.files.iter().take(200).collect::<Vec<_>>(),
                })
            }
            "send" => {
                let p: Vec<String> = req(args, "paths")?;
                let paths: Vec<PathBuf> = p.iter().map(|x| PathBuf::from(x.trim())).collect();
                let ids = node.send(&recipients(args)?, &paths)?;
                json!({ "id": ids[0], "ids": ids })
            }
            "send_text" => {
                let t: String = req(args, "text")?;
                let ids = node.send_text(&recipients(args)?, &t)?;
                json!({ "id": ids[0], "ids": ids })
            }
            "text" => {
                let t = node.text(&req::<String>(args, "id")?)?;
                serde_json::to_value(text::view(&t)).unwrap_or(Value::Null)
            }
            "text_save" => {
                let name: String = req(args, "name")?;
                let p = node.text_save(&req::<String>(args, "id")?, name.trim())?;
                json!({ "path": p.display().to_string() })
            }
            "offer_decide" => {
                node.offer_decide(&req::<String>(args, "id")?, req(args, "accept")?)?;
                Value::Null
            }
            "cancel" => {
                node.cancel(&req::<String>(args, "id")?)?;
                Value::Null
            }
            "history" => {
                let limit = arg::<usize>(args, "limit")?.unwrap_or(500).min(5000);
                Value::Array(
                    db.transfers(limit)?
                        .iter()
                        .filter(|t| !node.is_live(&t.id))
                        .map(|t| net::transfer_json(t, t.done_bytes, None))
                        .collect(),
                )
            }
            "clear_history" => {
                node.clear_texts();
                json!({ "removed": db.clear_history()? })
            }
            "events" => {
                let limit = arg::<usize>(args, "limit")?.unwrap_or(200).min(5000);
                serde_json::to_value(db.events(limit)?).unwrap_or(Value::Null)
            }
            "addresses" => json!(net::local_addresses()
                .iter()
                .map(|a| a.to_string())
                .collect::<Vec<_>>()),
            _ => {
                return Err(
                    Error::new("unknown_command", format!("unknown command {cmd}"))
                        .with("cmd", cmd),
                )
            }
        })
    }
}
