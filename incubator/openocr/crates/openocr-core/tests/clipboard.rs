use base64::Engine as _;
use openocr_core::clipboard::MAX_BYTES;
use openocr_core::service::{Host, Mode};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn host(dir: &Path) -> Host {
    Host::open(
        dir.join("data"),
        Mode::Inline,
        Some(dir.join("no-tesseract")),
    )
    .unwrap()
}

fn b64(bytes: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

fn call(h: &Host, cmd: &str, args: Value) -> Value {
    h.dispatch(cmd, &args, None)
        .unwrap_or_else(|e| panic!("{cmd}: {e}"))
}

fn code(h: &Host, cmd: &str, args: Value) -> String {
    let e = h.dispatch(cmd, &args, None).unwrap_err();
    let v: Value = serde_json::from_str(&e).unwrap();
    v["code"].as_str().unwrap().to_string()
}

fn time() -> Value {
    json!({ "year": 2026, "month": 12, "day": 22, "hour": 14, "minute": 5 })
}

fn paste(h: &Host, file: &str) -> i64 {
    let bytes = std::fs::read(fixture(file)).unwrap();
    let r = call(
        h,
        "import_image",
        json!({ "image": b64(&bytes), "time": time(), "lang": "en" }),
    );
    r["id"].as_i64().unwrap()
}

fn doc(h: &Host, id: i64) -> Value {
    call(h, "document", json!({ "id": id }))["doc"].clone()
}

fn doc_path(h: &Host, id: i64) -> PathBuf {
    PathBuf::from(doc(h, id)["path"].as_str().unwrap())
}

fn stored(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir.join("data/clipboard"))
        .map(|rd| {
            rd.flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

fn delete(h: &Host, id: i64) -> Value {
    call(h, "delete", json!({ "id": id }))["stored_copy"].clone()
}

#[test]
fn a_pasted_picture_becomes_a_document_and_its_copy_goes_with_it() {
    let d = tempfile::tempdir().unwrap();
    let h = host(d.path());
    let a = paste(&h, "en-sans.png");
    let row = doc(&h, a);
    assert_eq!(row["name"], "Clipboard 22.12.2026 14.05.png");
    assert_eq!(row["kind"], "png");
    assert_eq!(row["clipboard"], true);
    assert_eq!(row["status"], "new");
    let path = doc_path(&h, a);
    assert_eq!(
        std::fs::read(&path).unwrap(),
        std::fs::read(fixture("en-sans.png")).unwrap()
    );
    let img = call(&h, "page_image", json!({ "id": a, "page": 0 }));
    assert_eq!(img["width"], 2100);

    let b = paste(&h, "de-scan.jpg");
    let c = paste(&h, "en-mono.png");
    assert_eq!(
        stored(d.path()),
        [
            "Clipboard 22.12.2026 14.05 (2).png",
            "Clipboard 22.12.2026 14.05.jpg",
            "Clipboard 22.12.2026 14.05.png"
        ]
    );
    assert_eq!(paste(&h, "en-sans.png"), a);
    assert_eq!(stored(d.path()).len(), 3);

    assert_eq!(delete(&h, a), "removed");
    assert!(!path.exists());
    assert_eq!(delete(&h, c), "removed");
    assert_eq!(stored(d.path()), ["Clipboard 22.12.2026 14.05.jpg"]);
    assert_eq!(delete(&h, b), "removed");
    assert_eq!(call(&h, "documents", json!({})), json!([]));
}

#[test]
fn unusable_pictures_are_rejected_and_leave_no_file() {
    let d = tempfile::tempdir().unwrap();
    let h = host(d.path());
    let send = |image: String| {
        code(
            &h,
            "import_image",
            json!({ "image": image, "time": time() }),
        )
    };
    let png = std::fs::read(fixture("en-sans.png")).unwrap();
    let pdf = std::fs::read(fixture("scan.pdf")).unwrap();
    assert_eq!(send(b64(&pdf)), "clipboard_format");
    assert_eq!(send(b64(b"GIF89a")), "clipboard_format");
    assert_eq!(send(String::new()), "clipboard_format");
    assert_eq!(send("not base64!".into()), "invalid");
    assert_eq!(send(b64(&png[..png.len() / 2])), "decode_failed");
    let mut huge = png.clone();
    huge[16..20].copy_from_slice(&60_000u32.to_be_bytes());
    huge[20..24].copy_from_slice(&60_000u32.to_be_bytes());
    let e = send(b64(&huge));
    assert!(e == "image_too_large" || e == "decode_failed", "{e}");
    assert_eq!(send("A".repeat(MAX_BYTES / 3 * 4 + 8)), "too_large");
    let mut bad = time();
    bad["month"] = json!(13);
    assert_eq!(
        code(
            &h,
            "import_image",
            json!({ "image": b64(&png), "time": bad })
        ),
        "invalid"
    );
    assert_eq!(
        code(&h, "import_image", json!({ "image": b64(&png) })),
        "required"
    );
    assert_eq!(
        code(&h, "import_image", json!({ "time": time() })),
        "required"
    );
    assert!(stored(d.path()).is_empty());
    assert_eq!(call(&h, "documents", json!({})), json!([]));
}

#[test]
fn files_the_app_did_not_create_are_never_deleted() {
    let d = tempfile::tempdir().unwrap();
    let h = host(d.path());
    let first = paste(&h, "en-sans.png");
    let own = doc_path(&h, first);

    let foreign = own.with_file_name("Clipboard 01.01.2027 10.00.png");
    std::fs::copy(fixture("en-mono.png"), &foreign).unwrap();
    let outside = d.path().join("Clipboard 22.12.2026 14.05.png");
    std::fs::copy(fixture("en-serif.png"), &outside).unwrap();
    let r = call(
        &h,
        "import",
        json!({ "paths": [foreign, outside, own], "queue": false }),
    );
    assert_eq!(r["existing"], json!([first]));
    for id in r["added"].as_array().unwrap() {
        assert_eq!(delete(&h, id.as_i64().unwrap()), Value::Null);
    }
    assert!(foreign.exists() && outside.exists());

    std::fs::copy(fixture("en-noisy.png"), &own).unwrap();
    let r = call(&h, "import", json!({ "paths": [own], "queue": false }));
    let second = r["added"][0].as_i64().unwrap();
    assert_eq!(delete(&h, first), "kept");
    assert!(own.exists());
    assert_eq!(delete(&h, second), Value::Null);
    assert!(own.exists());
}

#[test]
fn a_manipulated_history_entry_cannot_delete_another_file() {
    let d = tempfile::tempdir().unwrap();
    let h = host(d.path());
    let victim = d.path().join("Clipboard 22.12.2026 14.05.png");
    let renamed = d.path().join("data/clipboard/holiday.png");
    let up = d
        .path()
        .join("data/clipboard/../../Clipboard 22.12.2026 14.05.png");
    std::fs::copy(fixture("en-sans.png"), &victim).unwrap();
    for target in [&victim, &renamed, &up] {
        let id = paste(&h, "en-sans.png");
        let own = doc_path(&h, id);
        if target == &renamed {
            std::fs::rename(&own, &renamed).unwrap();
        }
        let meta = std::fs::metadata(target).unwrap();
        let mtime = meta
            .modified()
            .unwrap()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis() as i64;
        rusqlite::Connection::open(d.path().join("data/openocr.sqlite3"))
            .unwrap()
            .execute(
                "UPDATE documents SET path = ?1, mtime = ?2 WHERE id = ?3",
                rusqlite::params![target.display().to_string(), mtime, id],
            )
            .unwrap();
        assert_eq!(delete(&h, id), "kept", "{}", target.display());
        assert!(target.exists());
        let _ = std::fs::remove_file(&own);
    }
}

#[cfg(unix)]
#[test]
fn a_link_in_place_of_the_stored_picture_is_not_followed() {
    let d = tempfile::tempdir().unwrap();
    let h = host(d.path());
    let id = paste(&h, "en-sans.png");
    let own = doc_path(&h, id);
    let target = d.path().join("private.png");
    std::fs::rename(&own, &target).unwrap();
    std::os::unix::fs::symlink(&target, &own).unwrap();
    assert_eq!(delete(&h, id), "kept");
    assert!(target.exists() && own.exists());

    let d = tempfile::tempdir().unwrap();
    let h = host(d.path());
    let elsewhere = d.path().join("elsewhere");
    std::fs::create_dir(&elsewhere).unwrap();
    std::os::unix::fs::symlink(&elsewhere, d.path().join("data/clipboard")).unwrap();
    let png = std::fs::read(fixture("en-sans.png")).unwrap();
    assert_eq!(
        code(
            &h,
            "import_image",
            json!({ "image": b64(&png), "time": time() })
        ),
        "not_a_folder"
    );
    assert_eq!(std::fs::read_dir(&elsewhere).unwrap().count(), 0);
}

#[test]
fn a_history_from_before_this_feature_keeps_working() {
    let d = tempfile::tempdir().unwrap();
    let old = {
        let h = host(d.path());
        let r = call(
            &h,
            "import",
            json!({ "paths": [fixture("multi.tif")], "queue": false }),
        );
        r["added"][0].as_i64().unwrap()
    };
    rusqlite::Connection::open(d.path().join("data/openocr.sqlite3"))
        .unwrap()
        .execute_batch("DROP TABLE clipboard_files")
        .unwrap();
    let h = host(d.path());
    assert_eq!(doc(&h, old)["clipboard"], false);
    let id = paste(&h, "en-sans.png");
    assert_eq!(
        call(&h, "documents", json!({})).as_array().unwrap().len(),
        2
    );
    assert_eq!(delete(&h, id), "removed");
    assert_eq!(delete(&h, old), Value::Null);
    assert!(fixture("multi.tif").exists());
}
