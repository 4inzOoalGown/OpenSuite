mod common;
use common::*;
use opentransfer_core::code::{self, Invite};
use opentransfer_core::identity::Identity;
use opentransfer_core::proto::{self, Msg, OfferFile};
use opentransfer_core::tls;
use serde_json::json;

#[test]
fn pair_then_transfer_file_and_folder_with_matching_checksums() {
    let a = Dev::new("Alpha");
    let b = Dev::new("Bravo");
    a.receive();
    b.receive();
    pair(&a, &b);
    assert!(a.has_event("paired") && b.has_event("paired"));
    let pa = a.peer(&b.fp()).unwrap();
    let pb = b.peer(&a.fp()).unwrap();
    assert_eq!(pa["name"], "Bravo");
    assert_eq!(pb["name"], "Alpha");
    assert_eq!(pa["sas"], pb["sas"]);

    let src = b.dir.path().join("src");
    std::fs::create_dir_all(&src).unwrap();
    let file = src.join("report.bin");
    let bytes = data(3 * (1 << 20) + 12345, 7);
    std::fs::write(&file, &bytes).unwrap();
    let id = b.call("send", json!({ "fingerprint": a.fp(), "paths": [file] }))["id"]
        .as_str()
        .unwrap()
        .to_string();
    let o = a.offer();
    assert_eq!(o["peer_fp"], b.fp());
    assert_eq!(o["peer_name"], "Bravo");
    assert_eq!(o["total"], bytes.len());
    assert_eq!(o["files"][0]["path"], "report.bin");
    assert_eq!(o["dest_root"], a.down.display().to_string());
    assert!(
        !a.down.join("report.bin").exists(),
        "nothing written before approval"
    );
    a.call("offer_decide", json!({ "id": o["id"], "accept": true }));
    let tb = b.finished(&id);
    let ta = a.last_in(1);
    assert_eq!(tb["status"], "completed", "{tb}");
    assert_eq!(ta["status"], "completed", "{ta}");
    let got = std::fs::read(a.down.join("report.bin")).unwrap();
    assert_eq!(got, bytes);
    let want = blake3::hash(&bytes).to_hex().to_string();
    assert_eq!(tb["files"][0]["hash"], want);
    assert_eq!(ta["files"][0]["received_hash"], want);
    assert_eq!(tb["files"][0]["status"], "verified");
    assert_eq!(ta["checksum"], tb["checksum"]);
    assert!(ta["checksum"].is_string());
    assert!(files_under(&a.down).iter().all(|f| !f.ends_with(".part")));

    let folder = src.join("Album");
    std::fs::create_dir_all(folder.join("2026/Juni")).unwrap();
    std::fs::create_dir_all(folder.join("empty")).unwrap();
    std::fs::write(folder.join("cover.jpg"), data(70_000, 1)).unwrap();
    std::fs::write(folder.join("2026/Juni/a.raw"), data(2 * (1 << 20), 2)).unwrap();
    std::fs::write(folder.join("2026/notes.txt"), b"").unwrap();
    let id = b.call("send", json!({ "fingerprint": a.fp(), "paths": [folder] }))["id"]
        .as_str()
        .unwrap()
        .to_string();
    let o = a.offer();
    assert_eq!(o["file_count"], 3);
    a.call("offer_decide", json!({ "id": o["id"], "accept": true }));
    assert_eq!(b.finished(&id)["status"], "completed");
    let ta = a.last_in(2);
    assert_eq!(ta["status"], "completed");
    assert_eq!(ta["checksum"], b.finished(&id)["checksum"]);
    for f in ["cover.jpg", "2026/Juni/a.raw", "2026/notes.txt"] {
        assert_eq!(
            hash(&a.down.join("Album").join(f)),
            hash(&folder.join(f)),
            "{f}"
        );
    }
    assert!(a.down.join("Album/empty").is_dir());

    let id = b.call("send", json!({ "fingerprint": a.fp(), "paths": [file] }))["id"]
        .as_str()
        .unwrap()
        .to_string();
    let o = a.offer();
    assert_eq!(
        o["files"][0]["dest"],
        a.down.join("report (1).bin").display().to_string()
    );
    a.call("offer_decide", json!({ "id": o["id"], "accept": true }));
    assert_eq!(b.finished(&id)["status"], "completed");
    assert_eq!(std::fs::read(a.down.join("report.bin")).unwrap(), bytes);
    assert_eq!(std::fs::read(a.down.join("report (1).bin")).unwrap(), bytes);

    let id = b.call("send", json!({ "fingerprint": a.fp(), "paths": [folder] }))["id"]
        .as_str()
        .unwrap()
        .to_string();
    let o = a.offer();
    assert!(o["files"][0]["dest"]
        .as_str()
        .unwrap()
        .contains("Album (1)"));
    a.call("offer_decide", json!({ "id": o["id"], "accept": true }));
    assert_eq!(b.finished(&id)["status"], "completed");
    assert!(a.down.join("Album (1)/2026/Juni/a.raw").is_file());
}

#[test]
fn recipient_decline_and_sender_withdraw_leave_nothing() {
    let a = Dev::new("Alpha");
    let b = Dev::new("Bravo");
    a.receive();
    b.receive();
    pair(&a, &b);
    let f = b.dir.path().join("x.txt");
    std::fs::write(&f, b"hello").unwrap();
    let id = b.call("send", json!({ "fingerprint": a.fp(), "paths": [f] }))["id"]
        .as_str()
        .unwrap()
        .to_string();
    let o = a.offer();
    a.call("offer_decide", json!({ "id": o["id"], "accept": false }));
    let t = b.finished(&id);
    assert_eq!(t["status"], "declined");
    assert_eq!(t["error"]["params"]["reason"], "declined");
    assert_eq!(a.last_in(1)["status"], "declined");
    assert!(files_under(&a.down).is_empty());

    let id = b.call("send", json!({ "fingerprint": a.fp(), "paths": [f] }))["id"]
        .as_str()
        .unwrap()
        .to_string();
    a.offer();
    b.call("cancel", json!({ "id": id }));
    assert_eq!(b.finished(&id)["status"], "cancelled");
    a.wait_state("offer withdrawn", |s| {
        s["offers"].as_array().unwrap().is_empty() && s["transfers"].as_array().unwrap().is_empty()
    });
    assert_eq!(a.last_in(2)["status"], "cancelled_by_peer");
    assert!(files_under(&a.down).is_empty());

    a.call("set_receive", json!({ "enabled": false }));
    let st = a.state();
    assert_eq!(st["listening"], json!(null));
    let id = b.call("send", json!({ "fingerprint": a.fp(), "paths": [f] }))["id"]
        .as_str()
        .unwrap()
        .to_string();
    let t = b.finished(&id);
    assert!(
        t["status"] == "failed" || t["status"] == "interrupted",
        "{t}"
    );
    assert!(
        ["unreachable", "network"].contains(&t["error"]["code"].as_str().unwrap()),
        "{t}"
    );
}

#[test]
fn identities_are_verified_on_both_sides() {
    let a = Dev::new("Alpha");
    let b = Dev::new("Bravo");
    let c = Dev::new("Charlie");
    let m = Dev::new("Mallory");
    let a_addr = a.receive();
    b.receive();
    c.receive();
    let m_addr = m.receive();
    pair(&a, &b);
    pair(&c, &b);
    let f = c.dir.path().join("f.txt");
    std::fs::write(&f, b"secret").unwrap();

    let db = opentransfer_core::db::Db::open(&c.dir.path().join("data")).unwrap();
    db.add_peer(&opentransfer_core::db::Peer {
        fingerprint: a.fp(),
        name: "Alpha (not paired)".into(),
        address: a_addr.clone(),
        paired_at: 0,
        last_seen: None,
    })
    .unwrap();
    c.h.node().reload_trust().unwrap();
    let id = c.call("send", json!({ "fingerprint": a.fp(), "paths": [f] }))["id"]
        .as_str()
        .unwrap()
        .to_string();
    let t = c.finished(&id);
    assert_eq!(t["error"]["code"], "peer_refused", "{t}");
    assert_eq!(t["status"], "failed");
    assert!(a
        .events()
        .iter()
        .any(|e| e["kind"] == "unpaired_refused" && e["peer"] == c.fp()));
    assert!(a.state()["offers"].as_array().unwrap().is_empty());

    let wrong = "ab".repeat(32);
    db.add_peer(&opentransfer_core::db::Peer {
        fingerprint: wrong.clone(),
        name: "Alpha with wrong key".into(),
        address: a_addr.clone(),
        paired_at: 0,
        last_seen: None,
    })
    .unwrap();
    let id = c.call("send", json!({ "fingerprint": wrong, "paths": [f] }))["id"]
        .as_str()
        .unwrap()
        .to_string();
    let t = c.finished(&id);
    assert_eq!(t["error"]["code"], "fingerprint_mismatch", "{t}");
    assert_eq!(t["error"]["params"]["actual"], a.fp());
    assert!(c.has_event("fingerprint_mismatch"));

    b.call(
        "peer_update",
        json!({ "fingerprint": a.fp(), "address": m_addr }),
    );
    let g = b.dir.path().join("g.txt");
    std::fs::write(&g, b"for alpha only").unwrap();
    let id = b.call("send", json!({ "fingerprint": a.fp(), "paths": [g] }))["id"]
        .as_str()
        .unwrap()
        .to_string();
    let t = b.finished(&id);
    assert_eq!(t["error"]["code"], "fingerprint_mismatch", "{t}");
    assert_eq!(t["error"]["params"]["actual"], m.fp());
    assert!(m.state()["offers"].as_array().unwrap().is_empty());
    assert!(m.history().is_empty());
    assert!(files_under(&m.down).is_empty());
    b.call(
        "peer_update",
        json!({ "fingerprint": a.fp(), "address": a_addr }),
    );

    a.call("unpair", json!({ "fingerprint": b.fp() }));
    assert!(a.peer(&b.fp()).is_none());
    assert!(a.has_event("unpaired"));
    let id = b.call("send", json!({ "fingerprint": a.fp(), "paths": [g] }))["id"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(b.finished(&id)["error"]["code"], "peer_refused");
    assert!(files_under(&a.down).is_empty());
}

#[test]
fn pairing_refuses_wrong_code_wrong_key_and_rejection() {
    let a = Dev::new("Alpha");
    let b = Dev::new("Bravo");
    let m = Dev::new("Mallory");
    a.receive();
    let good = invite(&a);
    let inv = code::decode(&good).unwrap();
    let mut bad = inv.clone();
    bad.token[0] ^= 1;
    let id = b.call("pair", json!({ "code": code::encode(&bad) }))["id"]
        .as_str()
        .unwrap()
        .to_string();
    let p = pairing(&b, "failed");
    assert_eq!(p["id"], id);
    assert_eq!(p["error"]["code"], "pair_refused");
    assert_eq!(p["error"]["params"]["reason"], "wrong_code");
    assert!(a
        .events()
        .iter()
        .any(|e| e["kind"] == "pair_refused" && e["detail"]["reason"] == "wrong_code"));
    assert!(a.peer(&b.fp()).is_none());

    let m_addr: std::net::SocketAddr = m.receive().parse().unwrap();
    let mitm = Invite {
        addr: m_addr,
        ..inv.clone()
    };
    m.call("invite_start", json!({ "address": "127.0.0.1" }));
    let id = b.call("pair", json!({ "code": code::encode(&mitm) }))["id"].clone();
    let p = pairing_id(&b, &id, "failed");
    assert_eq!(p["error"]["code"], "fingerprint_mismatch");
    assert!(m.peer(&b.fp()).is_none());
    m.call("invite_cancel", json!({}));

    b.call("pair", json!({ "code": good }));
    let pa = pairing(&a, "confirm");
    let pb = pairing(&b, "confirm");
    assert_eq!(pa["sas"], pb["sas"]);
    b.call("pair_decide", json!({ "id": pb["id"], "accept": true }));
    a.call("pair_decide", json!({ "id": pa["id"], "accept": false }));
    pairing(&a, "rejected");
    pairing(&b, "rejected_by_peer");
    assert!(a.peer(&b.fp()).is_none());
    assert!(b.peer(&a.fp()).is_none());

    let third = invite(&a);
    let mut t = code::decode(&third).unwrap();
    for i in 0..3u8 {
        t.token[1] ^= 1 << i;
        let id = b.call("pair", json!({ "code": code::encode(&t) }))["id"].clone();
        let p = pairing_id(&b, &id, "failed");
        assert_eq!(p["error"]["params"]["reason"], "wrong_code");
        t.token[1] ^= 1 << i;
    }
    a.wait_state("invite closed after 3 wrong codes", |s| {
        s["invite"].is_null()
    });
    let id = b.call("pair", json!({ "code": third }))["id"].clone();
    let p = pairing_id(&b, &id, "failed");
    assert_eq!(p["error"]["code"], "peer_refused", "{p}");
    assert_eq!(
        b.err("pair", json!({ "code": "OT1-HELLO" })).code,
        "bad_code"
    );
    let own = invite(&b);
    assert_eq!(b.err("pair", json!({ "code": own })).code, "pair_self");
}

fn malicious_offer(
    a: &Dev,
    b: &Dev,
    a_addr: &str,
    files: Vec<OfferFile>,
    dirs: Vec<String>,
) -> Msg {
    let id = Identity::load_or_create(&b.dir.path().join("data")).unwrap();
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    rt.block_on(async {
        let (cfg, _) = tls::client_config(&id, &a.fp(), tls::ALPN_TRANSFER).unwrap();
        let ep = quinn::Endpoint::client("127.0.0.1:0".parse().unwrap()).unwrap();
        let conn = ep
            .connect_with(cfg, a_addr.parse().unwrap(), tls::SERVER_NAME)
            .unwrap()
            .await
            .unwrap();
        let (mut s, mut r) = conn.open_bi().await.unwrap();
        let total = files.iter().map(|f| f.size).sum();
        proto::write_msg(
            &mut s,
            &Msg::Offer {
                id: "x".into(),
                name: "evil".into(),
                files,
                dirs,
                total,
            },
        )
        .await
        .unwrap();
        let m = proto::read_msg(&mut r).await.unwrap().unwrap();
        conn.close(0u32.into(), b"");
        m
    })
}

#[test]
fn unsafe_paths_in_offers_are_refused_before_asking() {
    let a = Dev::new("Alpha");
    let b = Dev::new("Bravo");
    let a_addr = a.receive();
    b.receive();
    pair(&a, &b);
    let h = "0".repeat(64);
    let attacks = [
        "../evil.txt",
        "../../.bashrc",
        "/etc/cron.d/x",
        "C:/Windows/System32/x.dll",
        "ok/../../x",
        "..\\..\\x",
        "CON",
        "aux.txt",
        "a/./b",
        "x:stream",
        ".opentransfer-partial/x.part",
        "",
    ];
    for p in attacks {
        let m = malicious_offer(
            &a,
            &b,
            &a_addr,
            vec![OfferFile {
                path: p.into(),
                size: 1,
                hash: h.clone(),
            }],
            vec![],
        );
        assert_eq!(
            m,
            Msg::Decline {
                reason: "unsafe_path".into()
            },
            "{p}"
        );
    }
    let m = malicious_offer(
        &a,
        &b,
        &a_addr,
        vec![OfferFile {
            path: "fine.txt".into(),
            size: 1,
            hash: h.clone(),
        }],
        vec!["../d".into()],
    );
    assert_eq!(
        m,
        Msg::Decline {
            reason: "unsafe_path".into()
        }
    );
    let m = malicious_offer(
        &a,
        &b,
        &a_addr,
        vec![
            OfferFile {
                path: "a.txt".into(),
                size: 1,
                hash: h.clone(),
            },
            OfferFile {
                path: "A.TXT".into(),
                size: 1,
                hash: h.clone(),
            },
        ],
        vec![],
    );
    assert_eq!(
        m,
        Msg::Decline {
            reason: "unsafe_path".into()
        }
    );
    let m = malicious_offer(
        &a,
        &b,
        &a_addr,
        vec![OfferFile {
            path: "big.bin".into(),
            size: u64::MAX / 4,
            hash: h.clone(),
        }],
        vec![],
    );
    assert_eq!(
        m,
        Msg::Decline {
            reason: "no_space".into()
        }
    );
    assert!(a.state()["offers"].as_array().unwrap().is_empty());
    let refused = a
        .events()
        .iter()
        .filter(|e| e["kind"] == "offer_refused")
        .count();
    assert_eq!(refused, attacks.len() + 3);
    assert!(a.history().iter().all(|t| t["status"] == "refused"));
    assert!(files_under(&a.down).is_empty());
    assert!(!a.dir.path().join("evil.txt").exists());
}
