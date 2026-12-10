mod common;

use common::{call, closed_port, code, fake_server, host, ok};
use serde_json::json;

#[test]
fn libre_translate_on_loopback() {
    let fake = fake_server();
    let d = tempfile::tempdir().unwrap();
    let h = host(d.path(), None);
    assert_eq!(
        code(
            &h,
            "translate_text",
            json!({ "text": "Hi.", "src": "en", "tgt": "de", "engine": "libre" })
        ),
        "engine_unavailable"
    );
    let mut s = ok(&h, "settings", json!({}));
    s["engines"]["libre_url"] = json!(fake.url);
    ok(&h, "save_settings", json!({ "settings": s }));
    let t = ok(&h, "engine_test", json!({ "engine": "libre" }));
    assert_eq!(t["languages"], json!(["en", "de"]));
    ok(
        &h,
        "tm_add",
        json!({ "src": "en", "tgt": "de", "source": "Known.", "target": "Bekannt." }),
    );
    let r = ok(
        &h,
        "translate_text",
        json!({ "text": "Known. Two ⟦1⟧ here. 2026", "src": "en", "tgt": "de", "engine": "libre" }),
    );
    let segs = r["segments"].as_array().unwrap();
    assert_eq!(
        (segs[0]["engine"].as_str(), segs[0]["target"].as_str()),
        (Some("tm"), Some("Bekannt."))
    );
    assert_eq!(
        (
            segs[1]["engine"].as_str(),
            segs[1]["target"].as_str(),
            segs[1]["status"].as_str()
        ),
        (Some("libre"), Some("LT[Two ⟦1⟧ here.]"), Some("draft"))
    );
    assert_eq!(
        (segs[2]["engine"].as_str(), segs[2]["target"].as_str()),
        (Some("copy"), Some("2026"))
    );
    let log = fake.log.lock().unwrap().clone();
    let tr: Vec<_> = log.iter().filter(|r| r.path == "/translate").collect();
    assert_eq!(tr.len(), 1);
    let body: serde_json::Value = serde_json::from_str(&tr[0].body).unwrap();
    assert_eq!(body["q"], json!(["Two ⟦1⟧ here."]));
    assert_eq!(
        (body["source"].as_str(), body["target"].as_str()),
        (Some("en"), Some("de"))
    );
    s["engines"]["libre_url"] = json!(closed_port());
    ok(&h, "save_settings", json!({ "settings": s }));
    assert_eq!(
        code(
            &h,
            "translate_text",
            json!({ "text": "New text.", "src": "en", "tgt": "de", "engine": "libre" })
        ),
        "engine_unreachable"
    );
}

#[cfg(unix)]
#[test]
fn local_command_engine() {
    let Some(tr) = ["/usr/bin/tr", "/bin/tr"]
        .into_iter()
        .find(|p| std::path::Path::new(p).is_file())
    else {
        return;
    };
    let d = tempfile::tempdir().unwrap();
    let h = host(d.path(), None);
    let mut s = ok(&h, "settings", json!({}));
    s["engines"]["command"] = json!({ "program": tr, "args": ["a-z", "A-Z"], "timeout_s": 10 });
    ok(&h, "save_settings", json!({ "settings": s }));
    assert_eq!(
        ok(&h, "engine_test", json!({ "engine": "command" }))["sample"],
        "HELLO."
    );
    let r = ok(
        &h,
        "translate_text",
        json!({ "text": "one. Two.", "src": "en", "tgt": "de", "engine": "command" }),
    );
    assert_eq!(r["target"], "ONE. TWO.");
    s["engines"]["command"]["program"] = json!("/nonexistent/bergamot");
    ok(&h, "save_settings", json!({ "settings": s }));
    let e = ok(&h, "engines", json!({}));
    assert_eq!(e[2]["reason"], "not_installed");
}

#[test]
fn cloud_engines_need_opt_in_key_and_confirmation() {
    let fake = fake_server();
    let d = tempfile::tempdir().unwrap();
    let h = host(d.path(), Some(fake.url.clone()));
    assert_eq!(ok(&h, "info", json!({}))["test_cloud_base"], true);
    let args = json!({ "text": "Hello ⟦1⟧ & you.", "src": "en", "tgt": "de", "engine": "deepl", "allow_cloud": true });
    assert_eq!(
        call(&h, "translate_text", args.clone()).unwrap_err().params["reason"],
        "disabled"
    );
    let mut s = ok(&h, "settings", json!({}));
    s["engines"]["deepl_enabled"] = json!(true);
    s["engines"]["google_enabled"] = json!(true);
    ok(&h, "save_settings", json!({ "settings": s }));
    assert_eq!(
        call(&h, "translate_text", args.clone()).unwrap_err().params["reason"],
        "no_key"
    );
    assert_eq!(
        code(
            &h,
            "set_key",
            json!({ "engine": "deepl", "key": "secret-key-1:fx" })
        ),
        "keychain_unavailable"
    );
    assert_eq!(
        ok(
            &h,
            "set_key",
            json!({ "engine": "deepl", "key": "secret-key-1:fx", "allow_plaintext": true })
        )["stored"],
        "file"
    );
    ok(
        &h,
        "set_key",
        json!({ "engine": "google", "key": "g-key-2", "allow_plaintext": true }),
    );
    assert_eq!(ok(&h, "engines", json!({}))[3]["key"], "file");
    assert_eq!(ok(&h, "info", json!({}))["plaintext_keys"], true);

    let mut no = args.clone();
    no["allow_cloud"] = json!(false);
    assert_eq!(code(&h, "translate_text", no), "cloud_confirm_required");
    assert!(fake.log.lock().unwrap().is_empty());

    let r = ok(&h, "translate_text", args.clone());
    assert_eq!(r["target"], "DL[Hello ⟦1⟧ & you.]");
    assert_eq!(r["segments"][0]["status"], "draft");
    let mut g = args.clone();
    g["engine"] = json!("google");
    g["text"] = json!("Second text.");
    assert_eq!(ok(&h, "translate_text", g)["target"], "GT[Second text.]");
    {
        let log = fake.log.lock().unwrap();
        let dl = &log[0];
        assert_eq!(dl.path, "/v2/translate");
        assert_eq!(
            dl.header("authorization"),
            Some("DeepL-Auth-Key secret-key-1:fx")
        );
        let body: serde_json::Value = serde_json::from_str(&dl.body).unwrap();
        assert_eq!(body["text"], json!(["Hello <x id=\"1\"/> &amp; you."]));
        assert_eq!(
            (
                body["source_lang"].as_str(),
                body["target_lang"].as_str(),
                body["tag_handling"].as_str()
            ),
            (Some("EN"), Some("DE"), Some("xml"))
        );
        let gt = &log[1];
        assert_eq!(gt.path, "/language/translate/v2");
        assert_eq!(gt.header("x-goog-api-key"), Some("g-key-2"));
        assert!(log.iter().all(|r| !r.path.contains("key")));
    }

    let p = d.path().join("doc.txt");
    std::fs::write(&p, "First sentence. Second sentence.").unwrap();
    let id = ok(
        &h,
        "open_document",
        json!({ "path": p.display().to_string(), "src": "en", "tgt": "de" }),
    )["id"]
        .as_i64()
        .unwrap();
    let before = fake.log.lock().unwrap().len();
    let e = call(&h, "pretranslate", json!({ "doc": id, "engine": "deepl" })).unwrap_err();
    assert_eq!(e.code, "confirm_required");
    assert_eq!(e.params["segments"], 2);
    assert_eq!(e.params["host"], "127.0.0.1");
    assert_eq!(fake.log.lock().unwrap().len(), before);
    assert_eq!(
        code(
            &h,
            "pretranslate",
            json!({ "doc": id, "engine": "deepl", "confirm": "0000" })
        ),
        "confirm_required"
    );
    let r = ok(
        &h,
        "pretranslate",
        json!({ "doc": id, "engine": "deepl", "confirm": e.params["fingerprint"] }),
    );
    assert_eq!(r["translated"], 2);
    let full = ok(&h, "document", json!({ "id": id }));
    assert_eq!(full["segments"][1]["target"], "DL[Second sentence.]");

    let out = d.path().join("out");
    std::fs::create_dir(&out).unwrap();
    let b = json!({ "paths": [p.display().to_string()], "src": "en", "tgt": "de", "engine": "google", "out_dir": out.display().to_string() });
    let e = call(&h, "batch", b.clone()).unwrap_err();
    assert_eq!(
        (e.code, e.params["files"].as_i64()),
        ("confirm_required", Some(1))
    );
    let mut b2 = b.clone();
    b2["confirm"] = e.params["fingerprint"].clone();
    let r = ok(&h, "batch", b2);
    assert_eq!(r["results"][0]["ok"], true, "{r}");
    assert_eq!(
        std::fs::read_to_string(out.join("doc.de.txt")).unwrap(),
        "GT[First sentence.] GT[Second sentence.]"
    );

    ok(&h, "delete_key", json!({ "engine": "deepl" }));
    ok(&h, "delete_key", json!({ "engine": "google" }));
    assert!(!d
        .path()
        .join("data")
        .join("credentials-PLAINTEXT.json")
        .exists());
}

#[test]
fn cloud_errors_are_reported_without_the_key() {
    let d = tempfile::tempdir().unwrap();
    let h = host(d.path(), Some(closed_port()));
    let mut s = ok(&h, "settings", json!({}));
    s["engines"]["deepl_enabled"] = json!(true);
    ok(&h, "save_settings", json!({ "settings": s }));
    ok(
        &h,
        "set_key",
        json!({ "engine": "deepl", "key": "very-secret", "allow_plaintext": true }),
    );
    let e = call(
        &h,
        "translate_text",
        json!({ "text": "Hi.", "src": "en", "tgt": "de", "engine": "deepl", "allow_cloud": true }),
    )
    .unwrap_err();
    assert_eq!(e.code, "engine_unreachable");
    assert!(!e.to_json().contains("very-secret"));
    let h2 = host(d.path(), Some("https://api.deepl.com".into()));
    assert_eq!(ok(&h2, "info", json!({}))["test_cloud_base"], false);
}
