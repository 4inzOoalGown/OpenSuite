mod common;
use common::*;
use openlauncher_core::env::{Env, Os};
use openlauncher_core::stores::{scan_all, Extra, Launch, StoreId, StoreReport};
use std::collections::BTreeMap;

fn report(s: &[StoreReport], id: StoreId) -> &StoreReport {
    s.iter().find(|r| r.store == id).unwrap()
}

#[test]
fn empty_home_lists_every_searched_path_as_not_found() {
    for os in [Os::Linux, Os::Windows, Os::Macos] {
        let d = tempfile::tempdir().unwrap();
        let s = scan_all(&Env::under(d.path(), os), &Extra::new());
        assert!(s.games.is_empty());
        assert_eq!(s.stores.len(), 5);
        for r in &s.stores {
            assert!(!r.found, "{os:?} {:?}", r.store);
            assert!(r
                .searched
                .iter()
                .all(|x| !x.found && x.path.starts_with(&d.path().display().to_string())));
        }
        let steam = report(&s.stores, StoreId::Steam);
        assert!(!steam.searched.is_empty(), "{os:?}");
        match os {
            Os::Linux => {
                assert!(steam
                    .searched
                    .iter()
                    .any(|x| x.path.contains("com.valvesoftware.Steam")));
                assert_eq!(report(&s.stores, StoreId::Epic).note, Some("epic_linux"));
                assert!(report(&s.stores, StoreId::Epic).searched.is_empty());
            }
            Os::Windows => {
                assert!(steam.searched[0].path.contains("Program Files (x86)"));
                assert!(report(&s.stores, StoreId::Epic).searched[0]
                    .path
                    .contains("ProgramData"));
                assert_eq!(
                    report(&s.stores, StoreId::Lutris).note,
                    Some("lutris_linux")
                );
            }
            Os::Macos => assert!(steam.searched[0].path.contains("Application Support")),
        }
    }
}

#[test]
fn linux_fake_home_finds_steam_heroic_lutris_and_gog() {
    let d = tempfile::tempdir().unwrap();
    linux_home(d.path());
    let before = snapshot(d.path());
    let s = scan_all(&Env::under(d.path(), Os::Linux), &Extra::new());
    let keys: Vec<&str> = s.games.iter().map(|g| g.key.as_str()).collect();
    assert_eq!(
        keys,
        [
            "steam:620",
            "steam:70",
            "gog:dir:Linux Adventure",
            "gog:1207658924",
            "heroic:legendary:Kestrel",
            "heroic:gog:1453375253",
            "heroic:gog:1129934535",
            "lutris:native-puzzle",
            "lutris:sample-runner"
        ]
    );
    let steam = report(&s.stores, StoreId::Steam);
    assert!(steam.found);
    assert_eq!(steam.games, 2);
    assert!(steam
        .problems
        .iter()
        .any(|p| p.path.ends_with("appmanifest_999.acf") && p.message.contains("unterminated")));
    assert!(steam
        .problems
        .iter()
        .any(|p| p.path.contains("missing") && p.message.contains("not readable")));
    let portal = &s.games[0];
    assert_eq!(portal.name, "Portal 2");
    assert_eq!(portal.reported_size, Some(12_884_901_888));
    assert_eq!(
        portal.launch,
        Launch::Url {
            url: "steam://rungameid/620".into()
        }
    );
    assert!(portal.install_dir.as_ref().unwrap().ends_with("Portal 2"));
    assert_eq!(s.games[1].issues, vec!["not_fully_installed"]);
    let lutris = report(&s.stores, StoreId::Lutris);
    assert_eq!(lutris.games, 2);
    assert!(lutris
        .problems
        .iter()
        .any(|p| p.path.ends_with("broken-1700000200.yml")));
    let runner = s
        .games
        .iter()
        .find(|g| g.key == "lutris:sample-runner")
        .unwrap();
    assert_eq!(
        runner.launch,
        Launch::Url {
            url: "lutris:rungame/sample-runner".into()
        }
    );
    assert_eq!(runner.runner.as_deref(), Some("wine"));
    let lantern = s
        .games
        .iter()
        .find(|g| g.key == "heroic:gog:1453375253")
        .unwrap();
    assert_eq!(lantern.name, "Lantern Keeper");
    let unknown = s
        .games
        .iter()
        .find(|g| g.key == "heroic:gog:1129934535")
        .unwrap();
    assert_eq!(unknown.name, "1129934535");
    assert_eq!(unknown.issues, vec!["name_missing"]);
    let quest = s.games.iter().find(|g| g.key == "gog:1207658924").unwrap();
    assert_eq!(
        quest.launch,
        Launch::None {
            reason: "windows_program".into()
        }
    );
    let adv = s
        .games
        .iter()
        .find(|g| g.key == "gog:dir:Linux Adventure")
        .unwrap();
    assert_eq!(adv.name, "Linux Sample Adventure");
    assert!(matches!(&adv.launch, Launch::Exec { program, .. } if program.ends_with("start.sh")));
    let epic = report(&s.stores, StoreId::Epic);
    assert!(!epic.found);
    assert_eq!(snapshot(d.path()), before, "store files must not change");
}

#[test]
fn windows_fake_layout_finds_steam_epic_and_gog() {
    let d = tempfile::tempdir().unwrap();
    windows_home(d.path());
    let s = scan_all(&Env::under(d.path(), Os::Windows), &Extra::new());
    let keys: Vec<&str> = s.games.iter().map(|g| g.key.as_str()).collect();
    assert_eq!(
        keys,
        [
            "steam:620",
            "epic:SampleRacer",
            "epic:PuzzleHall",
            "gog:1207658924"
        ]
    );
    let epic = report(&s.stores, StoreId::Epic);
    assert!(epic.found);
    assert_eq!(epic.problems.len(), 1);
    assert!(epic.problems[0].path.ends_with("bad.item"));
    let quest = s.games.iter().find(|g| g.store == StoreId::Gog).unwrap();
    match &quest.launch {
        Launch::Exec { program, args, cwd } => {
            assert!(program.ends_with("quest.exe"));
            assert_eq!(args, &["-skipintro", "-lang", "en us"]);
            assert!(cwd.as_ref().unwrap().ends_with("bin"));
        }
        other => panic!("{other:?}"),
    }
    assert!(!report(&s.stores, StoreId::Heroic).found);
    assert!(!report(&s.stores, StoreId::Lutris).found);
}

#[test]
fn extra_folders_are_searched_and_marked() {
    let d = tempfile::tempdir().unwrap();
    let lib = d.path().join("ExternalDrive/SteamLibrary");
    put(
        &lib.join("steamapps/appmanifest_620.acf"),
        &fixture("steam/appmanifest_620.acf"),
    );
    let games = d.path().join("MyGames");
    put(
        &games.join("Quest/goggame-1207658924.info"),
        &fixture("gog/goggame-1207658924.info"),
    );
    let mut extra: Extra = BTreeMap::new();
    extra.insert(StoreId::Steam, vec![lib.clone()]);
    extra.insert(StoreId::Gog, vec![games.clone(), d.path().join("nope")]);
    let s = scan_all(&Env::under(d.path(), Os::Linux), &extra);
    assert_eq!(
        s.games.iter().map(|g| g.key.as_str()).collect::<Vec<_>>(),
        ["steam:620", "gog:1207658924"]
    );
    let gog = report(&s.stores, StoreId::Gog);
    assert!(gog
        .searched
        .iter()
        .any(|x| x.extra && x.found && x.path.ends_with("MyGames")));
    assert!(gog
        .searched
        .iter()
        .any(|x| x.extra && !x.found && x.path.ends_with("nope")));
}
