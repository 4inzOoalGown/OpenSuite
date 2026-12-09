use std::fs;
use std::path::Path;

fn sources() -> Vec<(String, String)> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .map(|p| (p.display().to_string(), fs::read_to_string(&p).unwrap()))
        .collect()
}

#[test]
fn core_has_no_registry_writes_and_runs_only_the_task_query() {
    let forbidden = [
        "set_value",
        "set_raw_value",
        "create_subkey",
        "delete_subkey",
        "delete_value",
        "KEY_WRITE",
        "KEY_SET_VALUE",
        "KEY_ALL_ACCESS",
        "RegSetValue",
        "RegCreateKey",
        "RegDeleteKey",
        "/change",
        "/delete",
        "/create",
        "sc.exe",
        "netsh",
        "powershell",
        "reg.exe",
    ];
    for (path, text) in sources() {
        for f in forbidden {
            assert!(!text.contains(f), "{path} contains {f}");
        }
        if text.contains("Command::new") {
            assert!(path.ends_with("live.rs"), "{path} starts a process");
            assert!(text.contains(r#".args(["/query", "/fo", "csv", "/nh"])"#));
            assert_eq!(text.matches("Command::new").count(), 1);
        }
    }
    let live = sources()
        .into_iter()
        .find(|(p, _)| p.ends_with("live.rs"))
        .unwrap()
        .1;
    assert!(live.contains("KEY_READ | KEY_WOW64_64KEY"));
}
