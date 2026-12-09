use openprivacy_core::linux::{self, LinuxPaths};
use openprivacy_core::model::{EntryState, Platform, ReadStatus, State};
use openprivacy_core::text::{Lang, Tx};
use std::fs;

fn tree() -> (tempfile::TempDir, LinuxPaths) {
    let d = tempfile::tempdir().unwrap();
    let p = LinuxPaths {
        config_home: d.path().join("home/.config"),
        config_dirs: vec![d.path().join("etc/xdg")],
        data_home: d.path().join("home/.local/share"),
    };
    fs::create_dir_all(p.config_home.join("autostart")).unwrap();
    fs::create_dir_all(p.config_dirs[0].join("autostart")).unwrap();
    fs::write(
        p.config_home.join("autostart/fixture-sync.desktop"),
        "[Desktop Entry]\nType=Application\nName=Fixture Sync\nExec=/opt/fixture/sync --tray\n",
    )
    .unwrap();
    fs::write(
        p.config_home.join("autostart/fixture-updater.desktop"),
        "[Desktop Entry]\nName=Fixture Updater\nExec=fixture-updater\nHidden=true\n",
    )
    .unwrap();
    fs::write(
        p.config_dirs[0].join("autostart/fixture-updater.desktop"),
        "[Desktop Entry]\nName=Fixture Updater (system)\nExec=fixture-updater\n",
    )
    .unwrap();
    fs::write(
        p.config_dirs[0].join("autostart/fixture-applet.desktop"),
        "[Desktop Entry]\nName=Fixture Applet\nName[de]=Fixture-Applet\nExec=fixture-applet\nOnlyShowIn=GNOME;\nX-GNOME-Autostart-enabled=false\n",
    )
    .unwrap();
    fs::write(
        p.config_home.join("mimeapps.list"),
        "[Added Associations]\nx-scheme-handler/https=other.desktop;\n[Default Applications]\nx-scheme-handler/https=fixture-browser.desktop;\nx-scheme-handler/http=fixture-browser.desktop;\n",
    )
    .unwrap();
    (d, p)
}

#[test]
fn xdg_autostart_entries_with_user_override() {
    let (_d, p) = tree();
    let it = linux::autostart(&p, &Tx(Lang::En));
    assert_eq!(it.platform, Platform::Linux);
    assert_eq!(it.value, "3 entries, 2 switched off");
    let get = |n: &str| it.entries.iter().find(|e| e.name == n).unwrap();
    assert_eq!(get("Fixture Sync").state, EntryState::Enabled);
    assert_eq!(get("Fixture Sync").value, "/opt/fixture/sync --tray");
    let upd = get("Fixture Updater");
    assert_eq!(upd.state, EntryState::Disabled);
    assert!(upd
        .detail
        .as_deref()
        .unwrap()
        .contains("Replaces the system entry"));
    assert!(!it
        .entries
        .iter()
        .any(|e| e.name == "Fixture Updater (system)"));
    let applet = get("Fixture Applet");
    assert_eq!(applet.state, EntryState::Disabled);
    assert!(applet
        .detail
        .as_deref()
        .unwrap()
        .contains("Only in: GNOME;"));
}

#[test]
fn xdg_default_browser() {
    let (_d, p) = tree();
    let it = linux::browser(&p, &Tx(Lang::En));
    assert_eq!(
        (it.state, it.value.as_str()),
        (State::Info, "fixture-browser.desktop")
    );
    assert!(it.sources.iter().any(|s| s.status == ReadStatus::Missing));
}

#[test]
fn missing_folders_are_reported() {
    let d = tempfile::tempdir().unwrap();
    let p = LinuxPaths {
        config_home: d.path().join("none"),
        config_dirs: vec![d.path().join("none2")],
        data_home: d.path().join("none3"),
    };
    let inv = openprivacy_core::linux_inventory(&p, Lang::De);
    assert!(inv
        .notice
        .as_deref()
        .unwrap()
        .starts_with("Nur-Windows-Inventar"));
    assert_eq!(inv.items[0].value, "0 Einträge, 0 ausgeschaltet");
    assert!(inv.items[0]
        .sources
        .iter()
        .all(|s| s.status == ReadStatus::Missing));
    assert_eq!(inv.items[1].state, State::NotSet);
}

#[test]
fn desktop_parser() {
    let e = linux::parse_desktop(
        "x.desktop",
        "# c\n[Other]\nName=No\n[Desktop Entry]\nExec=a b\n",
    );
    assert_eq!(e.name, "x");
    assert_eq!(e.exec, "a b");
    assert!(e.enabled);
}
