#![cfg(windows)]

use openhub_core::local;
use std::process::Command;
use std::time::Duration;

const UNINSTALL: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall";

struct Key(String);

impl Key {
    fn new(name: &str, values: &[(&str, &str)]) -> Key {
        let k = format!(r"{UNINSTALL}\{name}");
        for (v, d) in values {
            let st = Command::new("reg")
                .args(["add", k.as_str(), "/v", *v, "/t", "REG_SZ", "/d", *d, "/f"])
                .output()
                .unwrap();
            assert!(
                st.status.success(),
                "reg add {v}: {}",
                String::from_utf8_lossy(&st.stderr)
            );
        }
        Key(k)
    }
}

impl Drop for Key {
    fn drop(&mut self) {
        let _ = Command::new("reg")
            .args(["delete", self.0.as_str(), "/f"])
            .output();
    }
}

#[test]
fn an_app_from_the_real_uninstall_list_is_listed_and_started_and_a_bad_entry_is_not() {
    if std::env::var("CI").as_deref() != Ok("true") {
        eprintln!(
            "skipped: writes a temporary entry into this user's uninstall list; runs only in CI"
        );
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let folder = tmp.path().join("OpenCalc");
    std::fs::create_dir_all(&folder).unwrap();
    let exe = folder.join("opencalc-app.exe");
    let sys = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    std::fs::copy(format!(r"{sys}\System32\whoami.exe"), &exe).unwrap();
    let id = std::process::id();
    let exe_s = exe.display().to_string();
    let folder_s = folder.display().to_string();
    let uninst_s = format!("\"{}\"", folder.join("uninstall.exe").display());
    let whoami_s = format!(r"{sys}\System32\whoami.exe");
    let net_s = tmp.path().join("OpenNet").display().to_string();
    let _good = Key::new(
        &format!("OpenHubTest-{id}-calc"),
        &[
            ("DisplayName", "OpenCalc"),
            ("DisplayVersion", "0.1.0"),
            ("DisplayIcon", exe_s.as_str()),
            ("InstallLocation", folder_s.as_str()),
            ("UninstallString", uninst_s.as_str()),
        ],
    );
    let _bad = Key::new(
        &format!("OpenHubTest-{id}-net"),
        &[
            ("DisplayName", "OpenNet"),
            ("DisplayIcon", whoami_s.as_str()),
            ("InstallLocation", net_s.as_str()),
        ],
    );

    let l = local::local_apps();
    assert!(l.supported, "{:?}", l.reason);
    assert!(!l.test_data);
    let calc = l
        .apps
        .iter()
        .find(|a| a.name == "OpenCalc")
        .expect("OpenCalc listed");
    assert_eq!(calc.exe, exe_s);
    assert_eq!(calc.version.as_deref(), Some("0.1.0"));
    assert_eq!(calc.scope, "user");
    assert!(
        l.apps.iter().all(|a| a.name != "OpenNet"),
        "an entry whose program lies outside its folder is not listed"
    );
    let net = l
        .skipped
        .iter()
        .find(|s| s.name == "OpenNet")
        .expect("OpenNet reported as skipped");
    assert!(
        net.reason.contains("not directly in the install folder"),
        "{}",
        net.reason
    );

    let (app, launched) = local::launch_local("opencalc", Duration::from_secs(10)).unwrap();
    assert_eq!(app.name, "OpenCalc");
    assert_eq!(launched.path, exe);
    assert!(!launched.running, "whoami ends right away with code 0");

    let e = local::launch_local("OpenNet", Duration::from_secs(1)).unwrap_err();
    assert!(
        e.to_string().contains("not installed on this computer"),
        "{e}"
    );
}
