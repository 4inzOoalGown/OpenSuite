mod common;
use common::*;
use opentransfer_core::identity::Identity;
use opentransfer_core::proto::{self, Msg};
use opentransfer_core::tls;
use serde_json::{json, Value};
use std::path::Path;
use std::time::Duration;

fn pair_ab() -> (Dev, Dev, String) {
    let a = Dev::new("Alpha");
    let b = Dev::new("Bravo");
    let addr = a.receive();
    b.receive();
    pair(&a, &b);
    (a, b, addr)
}

fn id(v: &Value) -> String {
    v["id"].as_str().unwrap().to_string()
}

fn contains(root: &Path, needle: &str) -> bool {
    files_under(root).iter().any(|f| {
        std::fs::read(root.join(f))
            .unwrap()
            .windows(needle.len())
            .any(|w| w == needle.as_bytes())
    })
}

#[test]
fn text_needs_approval_and_leaves_no_content_in_the_history() {
    let (a, b, _) = pair_ab();
    let secret = "Zugangscode zebra-4711-quokka \u{202E}<b>x</b>";
    let sent = id(&b.call(
        "send_text",
        json!({ "fingerprint": a.fp(), "text": secret }),
    ));
    let o = a.offer();
    assert_eq!(o["kind"], "text");
    assert_eq!(o["peer_fp"], b.fp());
    assert_eq!(o["peer_name"], "Bravo");
    assert_eq!(o["total"], secret.len());
    assert!(!a.state().to_string().contains("quokka"));
    let rid = id(&o);
    assert_eq!(a.err("text", json!({ "id": rid })).code, "text_gone");
    a.call("offer_decide", json!({ "id": rid, "accept": true }));
    let tb = b.finished(&sent);
    let ta = a.finished(&rid);
    for t in [&ta, &tb] {
        assert_eq!(t["status"], "completed", "{t}");
        assert_eq!(t["kind"], "text");
        assert_eq!(t["total_bytes"], secret.len());
        assert_eq!(t["done_bytes"], secret.len());
        assert_eq!(t["files"], json!([]));
        assert!(!t.to_string().contains("quokka"));
    }
    assert_eq!(a.state()["texts"], json!([rid]));
    assert!(!a.state().to_string().contains("quokka"));
    let v = a.call("text", json!({ "id": rid }));
    assert_eq!(v["shown"], "Zugangscode zebra-4711-quokka [U+202E]<b>x</b>");
    assert_eq!(v["clean"], "Zugangscode zebra-4711-quokka <b>x</b>");
    assert_eq!(v["hidden"], 1);
    assert_eq!(v["link"], json!(null));
    assert!(files_under(&a.down).is_empty());
    for d in [&a, &b] {
        assert!(!contains(&d.dir.path().join("data"), "quokka"));
    }

    for bad in [
        "../x.txt",
        "a/b.txt",
        "CON",
        "/etc/x",
        "x:y.txt",
        "",
        "a\u{202E}.txt",
    ] {
        let e = a.err("text_save", json!({ "id": rid, "name": bad }));
        assert_eq!(e.code, "unsafe_path", "{bad}");
    }
    std::fs::create_dir_all(&a.down).unwrap();
    std::fs::write(a.down.join("Text.txt"), "mine").unwrap();
    let p = a.call("text_save", json!({ "id": rid, "name": "Text.txt" }))["path"].clone();
    let want = a.down.join("Text (1).txt");
    assert_eq!(p, want.display().to_string());
    assert_eq!(std::fs::read_to_string(&want).unwrap(), secret);
    assert_eq!(
        std::fs::read_to_string(a.down.join("Text.txt")).unwrap(),
        "mine"
    );
    assert_eq!(a.finished(&rid)["dest"], p);
    assert_eq!(files_under(&a.down), ["Text (1).txt", "Text.txt"]);

    a.call("clear_history", json!({}));
    assert_eq!(a.state()["texts"], json!([]));
    assert_eq!(a.err("text", json!({ "id": rid })).code, "text_gone");
}

#[cfg(unix)]
#[test]
fn saving_a_text_does_not_follow_symlinks() {
    let (a, b, _) = pair_ab();
    b.call(
        "send_text",
        json!({ "fingerprint": a.fp(), "text": "hello" }),
    );
    let rid = id(&a.offer());
    a.call("offer_decide", json!({ "id": rid, "accept": true }));
    a.finished(&rid);
    let outside = a.dir.path().join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::create_dir_all(&a.down).unwrap();
    std::os::unix::fs::symlink(outside.join("new.txt"), a.down.join("t.txt")).unwrap();
    let p = a.call("text_save", json!({ "id": rid, "name": "t.txt" }))["path"].clone();
    assert_eq!(p, a.down.join("t (1).txt").display().to_string());
    std::fs::remove_dir_all(a.down.join(".opentransfer-partial")).unwrap();
    std::os::unix::fs::symlink(&outside, a.down.join(".opentransfer-partial")).unwrap();
    let e = a.err("text_save", json!({ "id": rid, "name": "u.txt" }));
    assert_eq!(e.code, "unsafe_path");
    assert!(files_under(&outside).is_empty());
}

#[test]
fn text_can_be_declined_withdrawn_and_is_limited_in_length() {
    let (a, b, _) = pair_ab();
    let send =
        |text: &str| id(&b.call("send_text", json!({ "fingerprint": a.fp(), "text": text })));
    let s = send("no thanks");
    let o = a.offer();
    a.call("offer_decide", json!({ "id": o["id"], "accept": false }));
    let t = b.finished(&s);
    assert_eq!(t["status"], "declined");
    assert_eq!(t["error"]["params"]["reason"], "declined");
    assert_eq!(a.finished(&id(&o))["status"], "declined");
    assert_eq!(a.err("text", json!({ "id": o["id"] })).code, "text_gone");

    let s = send("withdrawn");
    let o = a.offer();
    b.call("cancel", json!({ "id": s }));
    assert_eq!(b.finished(&s)["status"], "cancelled");
    assert_eq!(a.finished(&id(&o))["status"], "cancelled_by_peer");
    assert!(a.state()["offers"].as_array().unwrap().is_empty());

    let full = "\u{1}".repeat(64 * 1024);
    let s = send(&full);
    let o = a.offer();
    a.call("offer_decide", json!({ "id": o["id"], "accept": true }));
    assert_eq!(b.finished(&s)["status"], "completed");
    a.finished(&id(&o));
    assert_eq!(a.call("text", json!({ "id": o["id"] }))["hidden"], 65536);

    for (text, code) in [
        ("x".repeat(64 * 1024 + 1), "text_too_long"),
        (" \n ".into(), "nothing_to_send"),
    ] {
        let e = b.err("send_text", json!({ "fingerprint": a.fp(), "text": text }));
        assert_eq!(e.code, code);
    }
    assert!(files_under(&a.down).is_empty());
}

fn raw(a: &Dev, b: &Dev, addr: &str, msgs: Vec<Msg>) -> Vec<Msg> {
    let me = Identity::load_or_create(&b.dir.path().join("data")).unwrap();
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    rt.block_on(async {
        let (cfg, _) = tls::client_config(&me, &a.fp(), tls::ALPN_TRANSFER).unwrap();
        let ep = quinn::Endpoint::client("127.0.0.1:0".parse().unwrap()).unwrap();
        let conn = ep
            .connect_with(cfg, addr.parse().unwrap(), tls::SERVER_NAME)
            .unwrap()
            .await
            .unwrap();
        let (mut s, mut r) = conn.open_bi().await.unwrap();
        for m in msgs {
            proto::write_msg(&mut s, &m).await.unwrap();
        }
        let mut out = Vec::new();
        while let Ok(Some(m)) = proto::read_msg(&mut r).await {
            out.push(m);
        }
        out
    })
}

#[test]
fn malformed_text_offers_are_refused() {
    let (a, b, addr) = pair_ab();
    let offer = |size| Msg::TextOffer {
        id: "x".into(),
        name: "evil".into(),
        size,
    };
    for size in [0, 65537, u64::MAX] {
        assert_eq!(
            raw(&a, &b, &addr, vec![offer(size)]),
            [Msg::Decline {
                reason: "invalid_offer".into()
            }]
        );
    }
    let content = Msg::Text {
        text: "pushed".into(),
    };
    let r = raw(&a, &b, &addr, vec![offer(6), content.clone()]);
    assert!(r.is_empty(), "content before approval: {r:?}");
    assert!(raw(&a, &b, &addr, vec![content.clone()]).is_empty());
    assert!(a.state()["offers"].as_array().unwrap().is_empty());
    assert_eq!(a.state()["texts"], json!([]));

    std::thread::scope(|s| {
        s.spawn(|| {
            let o = a.offer();
            a.call("offer_decide", json!({ "id": o["id"], "accept": true }));
        });
        let me = Identity::load_or_create(&b.dir.path().join("data")).unwrap();
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            let (cfg, _) = tls::client_config(&me, &a.fp(), tls::ALPN_TRANSFER).unwrap();
            let ep = quinn::Endpoint::client("127.0.0.1:0".parse().unwrap()).unwrap();
            let conn = ep
                .connect_with(cfg, addr.parse().unwrap(), tls::SERVER_NAME)
                .unwrap()
                .await
                .unwrap();
            let (mut s, mut r) = conn.open_bi().await.unwrap();
            proto::write_msg(&mut s, &offer(5)).await.unwrap();
            let m = proto::read_msg(&mut r).await.unwrap().unwrap();
            assert_eq!(m, Msg::Accept { offsets: vec![] });
            proto::write_msg(&mut s, &content).await.unwrap();
            let m = proto::read_msg(&mut r).await.unwrap().unwrap();
            assert!(matches!(m, Msg::Cancel { .. }), "{m:?}");
        });
    });
    a.wait_state("transfer closed", |s| s["transfers"] == json!([]));
    assert_eq!(a.state()["texts"], json!([]));
    assert!(a
        .history()
        .iter()
        .all(|t| t["kind"] == "text" && t["status"] != "completed"));
}

mod first_version {
    use serde::{de::DeserializeOwned, Deserialize, Serialize};

    #[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
    pub struct OfferFile {
        pub path: String,
        pub size: u64,
        pub hash: String,
    }

    #[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
    #[serde(tag = "t", rename_all = "snake_case")]
    pub enum Msg {
        PairHello {
            token: String,
            name: String,
            port: u16,
        },
        PairOk {
            name: String,
        },
        PairRefused {
            reason: String,
        },
        PairDecision {
            accept: bool,
        },
        Offer {
            id: String,
            name: String,
            files: Vec<OfferFile>,
            dirs: Vec<String>,
            total: u64,
        },
        Accept {
            offsets: Vec<u64>,
        },
        Decline {
            reason: String,
        },
        Cancel {
            reason: String,
        },
        FileDone {
            index: u32,
            hash: String,
            ok: bool,
        },
        Done {
            ok: bool,
        },
    }

    pub async fn write(s: &mut quinn::SendStream, m: &Msg) {
        let body = serde_json::to_vec(m).unwrap();
        s.write_all(&(body.len() as u32).to_be_bytes())
            .await
            .unwrap();
        s.write_all(&body).await.unwrap();
    }

    pub async fn read<T: DeserializeOwned>(r: &mut quinn::RecvStream) -> Option<T> {
        let mut len = [0u8; 4];
        r.read_exact(&mut len).await.ok()?;
        let mut body = vec![0u8; u32::from_be_bytes(len) as usize];
        r.read_exact(&mut body).await.ok()?;
        serde_json::from_slice(&body).ok()
    }
}

#[derive(Debug)]
struct Only(String);
impl tls::Trust for Only {
    fn allows(&self, fp: &str) -> bool {
        fp == self.0
    }
    fn refused(&self, _: &str) {}
}

#[test]
fn first_version_refuses_text_clearly_and_still_exchanges_files() {
    use first_version as old;
    let (a, b, a_addr) = pair_ab();
    let old_id = Identity::load_or_create(&b.dir.path().join("data")).unwrap();
    b.call("set_receive", json!({ "enabled": false }));
    let bytes = data(300_000, 5);
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    let (addr_tx, addr_rx) = std::sync::mpsc::channel();
    let cfg = tls::server_config(&old_id, std::sync::Arc::new(Only(a.fp()))).unwrap();
    let old_receiver = rt.spawn(async move {
        let ep = quinn::Endpoint::server(cfg, "127.0.0.1:0".parse().unwrap()).unwrap();
        addr_tx.send(ep.local_addr().unwrap()).unwrap();
        let conn = ep.accept().await.unwrap().await.unwrap();
        let (_s, mut r) = conn.accept_bi().await.unwrap();
        let first: Option<old::Msg> = old::read(&mut r).await;
        assert_eq!(first, None);
        conn.close(2u32.into(), b"protocol");

        let conn = ep.accept().await.unwrap().await.unwrap();
        let (mut s, mut r) = conn.accept_bi().await.unwrap();
        let Some(old::Msg::Offer { files, total, .. }) = old::read(&mut r).await else {
            panic!("file offer not understood by the first version");
        };
        assert_eq!((files.len(), files[0].size), (1, total));
        old::write(&mut s, &old::Msg::Accept { offsets: vec![0] }).await;
        let mut u = conn.accept_uni().await.unwrap();
        assert_eq!(proto::read_header(&mut u).await.unwrap(), (0, 0));
        let mut got = Vec::new();
        let mut buf = Vec::new();
        while proto::read_chunk(&mut u, &mut buf).await.unwrap().is_some() {
            got.extend_from_slice(&buf);
        }
        let hash = blake3::hash(&got).to_hex().to_string();
        assert_eq!(hash, files[0].hash);
        let done = old::Msg::FileDone {
            index: 0,
            hash,
            ok: true,
        };
        old::write(&mut s, &done).await;
        old::write(&mut s, &old::Msg::Done { ok: true }).await;
        conn.closed().await;
        got
    });
    let addr = addr_rx.recv().unwrap().to_string();
    a.call(
        "peer_update",
        json!({ "fingerprint": b.fp(), "address": addr }),
    );
    let start = std::time::Instant::now();
    let sent = id(&a.call(
        "send_text",
        json!({ "fingerprint": b.fp(), "text": "hello" }),
    ));
    let t = a.finished(&sent);
    assert_eq!(t["status"], "failed", "{t}");
    assert_eq!(t["error"]["code"], "needs_update", "{t}");
    assert!(start.elapsed() < Duration::from_secs(10));

    let f = a.dir.path().join("to-old.bin");
    std::fs::write(&f, &bytes).unwrap();
    let sent = id(&a.call("send", json!({ "fingerprint": b.fp(), "paths": [f] })));
    let t = a.finished(&sent);
    assert_eq!(t["status"], "completed", "{t}");
    assert_eq!(rt.block_on(old_receiver).unwrap(), bytes);

    let approve = std::thread::scope(|s| {
        let h = s.spawn(|| {
            let o = a.offer();
            assert_eq!(o["kind"], "files");
            a.call("offer_decide", json!({ "id": o["id"], "accept": true }));
            id(&o)
        });
        rt.block_on(async {
            let (cfg, _) = tls::client_config(&old_id, &a.fp(), tls::ALPN_TRANSFER).unwrap();
            let ep = quinn::Endpoint::client("127.0.0.1:0".parse().unwrap()).unwrap();
            let conn = ep
                .connect_with(cfg, a_addr.parse().unwrap(), tls::SERVER_NAME)
                .unwrap()
                .await
                .unwrap();
            let (mut s, mut r) = conn.open_bi().await.unwrap();
            let offer = old::Msg::Offer {
                id: "old".into(),
                name: "Bravo".into(),
                files: vec![old::OfferFile {
                    path: "from-old.bin".into(),
                    size: bytes.len() as u64,
                    hash: blake3::hash(&bytes).to_hex().to_string(),
                }],
                dirs: vec![],
                total: bytes.len() as u64,
            };
            old::write(&mut s, &offer).await;
            let m: Option<old::Msg> = old::read(&mut r).await;
            assert_eq!(m, Some(old::Msg::Accept { offsets: vec![0] }));
            let mut u = conn.open_uni().await.unwrap();
            proto::write_header(&mut u, 0, 0).await.unwrap();
            let h = *blake3::hash(&bytes).as_bytes();
            proto::write_chunk(&mut u, &bytes, &h).await.unwrap();
            proto::write_chunk(&mut u, &[], &[0; 32]).await.unwrap();
            u.finish().unwrap();
            let m: Option<old::Msg> = old::read(&mut r).await;
            assert!(matches!(m, Some(old::Msg::FileDone { ok: true, .. })));
            let m: Option<old::Msg> = old::read(&mut r).await;
            assert_eq!(m, Some(old::Msg::Done { ok: true }));
            conn.close(0u32.into(), b"done");
        });
        h.join().unwrap()
    });
    assert_eq!(a.finished(&approve)["status"], "completed");
    assert_eq!(std::fs::read(a.down.join("from-old.bin")).unwrap(), bytes);
}

#[test]
fn recipients_are_independent() {
    let s = Dev::new("Sender");
    let devs: Vec<Dev> = ["Yes", "No", "Off", "Slow"]
        .iter()
        .map(|n| Dev::new(n))
        .collect();
    s.receive();
    for d in &devs {
        d.receive();
        pair(d, &s);
    }
    let [yes, no, off, slow] = &devs[..] else {
        unreachable!()
    };
    off.call("set_receive", json!({ "enabled": false }));
    let fps: Vec<String> = devs.iter().map(|d| d.fp()).collect();
    let dir = s.dir.path().join("Album");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a.bin"), data(2_000_000, 1)).unwrap();
    std::fs::write(dir.join("b.txt"), "b").unwrap();

    for text in [false, true] {
        let r = if text {
            s.call(
                "send_text",
                json!({ "fingerprints": fps, "text": "to all" }),
            )
        } else {
            s.call("send", json!({ "fingerprints": fps, "paths": [dir] }))
        };
        let ids: Vec<String> = serde_json::from_value(r["ids"].clone()).unwrap();
        assert_eq!(ids.len(), 4);
        let accept = |d: &Dev| {
            let o = d.offer();
            d.call("offer_decide", json!({ "id": o["id"], "accept": true }));
            id(&o)
        };
        let o = no.offer();
        no.call("offer_decide", json!({ "id": o["id"], "accept": false }));
        slow.offer();
        s.call("cancel", json!({ "id": ids[3] }));
        let got = accept(yes);
        let status: Vec<Value> = ids
            .iter()
            .map(|i| s.finished(i)["status"].clone())
            .collect();
        assert_eq!(status[0], "completed");
        assert_eq!(status[1], "declined");
        assert!(status[2] == "failed" || status[2] == "interrupted");
        assert_eq!(status[3], "cancelled");
        assert_eq!(yes.finished(&got)["status"], "completed");
        for (i, d) in ids.iter().zip(&devs) {
            assert_eq!(s.finished(i)["peer_fp"], d.fp());
        }
        if text {
            assert_eq!(yes.call("text", json!({ "id": got }))["shown"], "to all");
        }
    }
    assert_eq!(files_under(&yes.down), ["Album/a.bin", "Album/b.txt"]);
    for d in [no, off, slow] {
        assert!(files_under(&d.down).is_empty(), "{}", d.name);
        assert_eq!(d.state()["texts"], json!([]));
    }

    let r = s.call(
        "send_text",
        json!({ "fingerprints": [fps[0], fps[0]], "text": "once" }),
    );
    assert_eq!(r["ids"].as_array().unwrap().len(), 1);
    let before = s.history().len();
    for bad in [json!([]), json!([fps[1], "00"])] {
        let e = s.err("send_text", json!({ "fingerprints": bad, "text": "x" }));
        assert!(["required", "not_found"].contains(&e.code), "{}", e.code);
    }
    assert_eq!(s.history().len(), before);
}
