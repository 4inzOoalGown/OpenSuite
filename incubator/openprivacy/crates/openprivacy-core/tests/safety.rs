use std::fs;
use std::path::Path;

fn sources() -> Vec<(String, String)> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .map(|p| {
            let text = fs::read_to_string(&p).unwrap().replace("\r\n", "\n");
            (p.display().to_string(), text)
        })
        .collect()
}

const WRITES: [&str; 9] = [
    "set_value",
    "set_raw_value",
    "create_subkey",
    "delete_value",
    "KEY_SET_VALUE",
    "KEY_WRITE",
    "KEY_ALL_ACCESS",
    "RegSetValue",
    "RegCreateKey",
];

#[test]
fn only_regwrite_writes_and_only_the_task_query_runs() {
    let always_forbidden = [
        "delete_subkey",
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
        for f in always_forbidden {
            assert!(!text.contains(f), "{path} contains {f}");
        }
        if !path.ends_with("regwrite.rs") {
            for f in WRITES {
                assert!(!text.contains(f), "{path} contains {f}");
            }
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

#[test]
fn regwrite_writes_only_allowlisted_hkcu_values() {
    let w = sources()
        .into_iter()
        .find(|(p, _)| p.ends_with("regwrite.rs"))
        .unwrap()
        .1;
    let (_, writing) = w.split_once("fn set(").unwrap();
    assert!(!writing.contains("HKEY_LOCAL_MACHINE"));
    assert!(!writing.contains("HKEY_CLASSES_ROOT"));
    assert_eq!(w.matches("RegKey::predef(HKEY_CURRENT_USER)").count(), 2);
    assert_eq!(w.matches("set_raw_value").count(), 1);
    assert_eq!(w.matches("delete_value").count(), 1);
    assert_eq!(w.matches("self.user_key(key, name)?").count(), 2);
    assert!(w.contains(r#"if root != "HKCU" || rest.is_empty()"#));
    let lib = sources()
        .into_iter()
        .find(|(p, _)| p.ends_with("lib.rs"))
        .unwrap()
        .1;
    assert!(lib.contains("if !cfg!(debug_assertions) {\n        return None;"));
    assert_eq!(lib.matches("regwrite::WinRegistry::new(").count(), 1);
    assert!(lib.contains(
        "change::catalog()\n            .into_iter()\n            .map(|s| (s.key, s.name))"
    ));
}
