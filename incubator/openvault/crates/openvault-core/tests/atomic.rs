use openvault_core::crypto::{KdfParams, MIN_M_KIB};
use openvault_core::service::{Host, MemoryClipboard};
use openvault_core::store::{self, Fault, Step, STEPS};
use openvault_core::vault::Vault;
use serde_json::{json, Value};
use std::sync::Arc;

const FAST: KdfParams = KdfParams {
    m_kib: MIN_M_KIB,
    t: 1,
    p: 1,
};

fn host(dir: &std::path::Path) -> Host {
    let h = Host::system(
        dir.join("vault.ovault"),
        Arc::new(MemoryClipboard::default()),
    );
    h.run(
        "create",
        &json!({ "password": "pw-synthetic", "kdf": FAST, "allow_weak": true }),
    )
    .unwrap();
    h
}

fn add(h: &Host, title: &str) -> openvault_core::Result<Value> {
    h.run(
        "add",
        &json!({ "item": { "title": title, "password": format!("{title}-secret") } }),
    )
}

fn titles(path: &std::path::Path) -> Vec<String> {
    let b = std::fs::read(path).unwrap();
    let v = Vault::open(&b, "pw-synthetic").unwrap();
    v.payload.items.iter().map(|i| i.title.clone()).collect()
}

#[test]
fn crash_at_every_step_leaves_old_or_new_vault() {
    for step in STEPS {
        let dir = tempfile::tempdir().unwrap();
        let h = host(dir.path());
        add(&h, "first").unwrap();
        h.set_fault(Some((step, Fault::Crash)));
        let e = add(&h, "second").unwrap_err();
        assert_eq!(e.code, "crash_simulated");
        let main = dir.path().join("vault.ovault");
        let t = titles(&main);
        let renamed = matches!(step, Step::Renamed | Step::DirSynced);
        if renamed {
            assert_eq!(t, vec!["first", "second"], "{step:?}");
        } else {
            assert_eq!(t, vec!["first"], "{step:?}");
        }
        let bak = store::backup_path(&main);
        if matches!(step, Step::BackupWritten | Step::Renamed | Step::DirSynced) {
            assert_eq!(titles(&bak), vec!["first"], "{step:?}");
        }
        if !renamed {
            assert!(
                !store::stray_temp_files(&main).is_empty(),
                "a crash leaves the temp file behind ({step:?})"
            );
        }
    }
}

#[test]
fn failed_write_changes_nothing_and_cleans_up() {
    for step in [
        Step::TempWritten,
        Step::TempSynced,
        Step::TempVerified,
        Step::BackupWritten,
    ] {
        let dir = tempfile::tempdir().unwrap();
        let h = host(dir.path());
        add(&h, "first").unwrap();
        let main = dir.path().join("vault.ovault");
        let before = std::fs::read(&main).unwrap();
        h.set_fault(Some((step, Fault::Fail)));
        let e = add(&h, "second").unwrap_err();
        assert_eq!(e.code, "io", "{step:?}");
        assert_eq!(std::fs::read(&main).unwrap(), before, "{step:?}");
        assert!(store::stray_temp_files(&main).is_empty(), "{step:?}");
        let list = h.run("list", &json!({})).unwrap();
        assert_eq!(
            list["items"].as_array().unwrap().len(),
            1,
            "memory rolled back to the file ({step:?})"
        );
        h.set_fault(None);
        add(&h, "third").unwrap();
        assert_eq!(titles(&main), vec!["first", "third"]);
    }
}

#[test]
fn backup_holds_the_previous_version() {
    let dir = tempfile::tempdir().unwrap();
    let h = host(dir.path());
    let main = dir.path().join("vault.ovault");
    assert!(!store::backup_path(&main).exists());
    add(&h, "a").unwrap();
    assert_eq!(titles(&store::backup_path(&main)), Vec::<String>::new());
    add(&h, "b").unwrap();
    assert_eq!(titles(&store::backup_path(&main)), vec!["a"]);
    assert_eq!(titles(&main), vec!["a", "b"]);
}

#[test]
fn a_file_changed_by_another_program_is_not_overwritten() {
    let dir = tempfile::tempdir().unwrap();
    let h = host(dir.path());
    add(&h, "mine").unwrap();
    let main = dir.path().join("vault.ovault");
    let other = Host::system(main.clone(), Arc::new(MemoryClipboard::default()));
    other
        .run("unlock", &json!({ "password": "pw-synthetic" }))
        .unwrap();
    add(&other, "theirs").unwrap();
    let e = add(&h, "lost?").unwrap_err();
    assert_eq!(e.code, "changed_on_disk");
    assert_eq!(titles(&main), vec!["mine", "theirs"]);
    h.run("lock", &json!({})).unwrap();
    h.run("unlock", &json!({ "password": "pw-synthetic" }))
        .unwrap();
    add(&h, "again").unwrap();
    assert_eq!(titles(&main), vec!["mine", "theirs", "again"]);
}

#[cfg(unix)]
#[test]
fn files_are_private() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let h = host(dir.path());
    add(&h, "a").unwrap();
    let main = dir.path().join("vault.ovault");
    for p in [main.clone(), store::backup_path(&main)] {
        let mode = std::fs::metadata(&p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600, "{}", p.display());
    }
}
