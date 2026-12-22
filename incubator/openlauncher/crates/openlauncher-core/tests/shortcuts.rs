mod common;
use common::*;
use openlauncher_core::env::{Env, Os};
use openlauncher_core::launch;
use openlauncher_core::stores::{scan_all, steam, Extra, Game, Launch, StoreId, StoreReport};
use std::path::Path;

const APPID: u32 = 0x8765_4321;

fn new_style(appid: u32, name: &str, dir: &Path) -> Vec<u8> {
    [
        vdf_int("appid", appid),
        vdf_str("AppName", name),
        vdf_str("Exe", &format!("\"{}\"", dir.join("run").display())),
        vdf_str("StartDir", &format!("\"{}\"", dir.display())),
        vdf_str("LaunchOptions", ""),
        vdf_int("IsHidden", 0),
    ]
    .concat()
}

fn scan(root: &Path, os: Os) -> (Vec<Game>, StoreReport) {
    let mut s = scan_all(&Env::under(root, os), &Extra::new());
    (s.games, s.stores.remove(0))
}

#[test]
fn both_spellings_hidden_and_damaged_entries() {
    let d = tempfile::tempdir().unwrap();
    let old = [
        vdf_str("appname", "Old\u{1b}[2J Style"),
        vdf_str("exe", "\"/x/old\""),
        vdf_str("StartDir", "./"),
        vdf_int("ishidden", 0),
    ]
    .concat();
    let hidden = [
        vdf_int("AppID", 5),
        vdf_str("AppName", "Secret"),
        vdf_int("IsHidden", 1),
    ]
    .concat();
    let s = steam::parse_shortcuts(&shortcuts_vdf(&[
        new_style(APPID, "Müller’s Quest", d.path()),
        old,
        hidden,
        vdf_str("Exe", "/x"),
        [vdf_int("appid", 0), vdf_str("AppName", "Zero")].concat(),
    ]))
    .unwrap();
    assert_eq!((s.list.len(), s.hidden, s.damaged), (3, 1, 1));
    assert_eq!(s.list[0].appid, Some(APPID));
    assert_eq!(s.list[0].name.as_deref(), Some("Müller’s Quest"));
    assert_eq!(
        s.list[0].start_dir.as_deref(),
        Some(d.path().to_str().unwrap())
    );
    assert_eq!(s.list[1].appid, None);
    assert_eq!(s.list[1].name.as_deref(), Some("Old [2J Style"));
    assert_eq!(s.list[1].start_dir, None);
    assert_eq!(s.list[2].appid, None);
    assert!(steam::parse_shortcuts(b"\0other\0\x08\x08")
        .unwrap_err()
        .contains("no shortcuts section"));
    assert!(steam::parse_shortcuts(b"").is_err());
    assert_eq!(
        steam::parse_shortcuts(&shortcuts_vdf(&[])).unwrap(),
        steam::Shortcuts::default()
    );
}

#[test]
fn game_id_from_the_stored_appid() {
    assert_eq!(steam::shortcut_game_id(APPID), 0x8765_4321_0200_0000);
    assert_eq!(
        steam::shortcut_game_id(u32::MAX),
        18_446_744_069_448_138_752
    );
}

#[test]
fn every_steam_user_is_read_and_nothing_is_written() {
    for os in [Os::Linux, Os::Windows, Os::Macos] {
        let d = tempfile::tempdir().unwrap();
        let env = Env::under(d.path(), os);
        let steam_dir = &steam::roots(&env)[0];
        let user = steam_dir.join("userdata");
        let game = d.path().join("My Game");
        let file = |u: &str| user.join(u).join("config").join("shortcuts.vdf");
        put_bytes(
            &file("1001"),
            &shortcuts_vdf(&[
                new_style(APPID, "My Game", &game),
                [vdf_int("appid", 7), vdf_int("IsHidden", 1)].concat(),
            ]),
        );
        put_bytes(
            &file("1002"),
            &shortcuts_vdf(&[
                new_style(APPID, "My Game", &game),
                [vdf_str("appname", "Old One"), vdf_str("exe", "/x/old")].concat(),
            ]),
        );
        put_bytes(&file("1003"), b"\0shortcuts\0\x000\0\x01AppName\0Cut");
        std::fs::create_dir_all(user.join("1004/config")).unwrap();
        put_bytes(
            &file("ac"),
            &shortcuts_vdf(&[new_style(9, "No User", &game)]),
        );
        put_bytes(
            &file("1005"),
            &vec![0; openlauncher_core::stores::MAX_FILE as usize + 1],
        );
        std::fs::create_dir_all(file("1006")).unwrap();
        let before = snapshot(d.path());
        let (games, r) = scan(d.path(), os);
        assert_eq!(
            games.iter().map(|g| g.name.as_str()).collect::<Vec<_>>(),
            ["My Game", "Old One"],
            "{os:?}"
        );
        assert!(r.found && r.games == 2);
        assert!(games
            .iter()
            .all(|g| g.added_by_user && g.store == StoreId::Steam));
        assert_eq!(games[0].key, format!("steam:shortcut:{APPID}"));
        assert_eq!(games[0].install_dir.as_deref(), game.to_str());
        let url = format!("steam://rungameid/{}", steam::shortcut_game_id(APPID));
        assert_eq!(games[0].launch, Launch::Url { url: url.clone() });
        let plan = launch::plan(&games[0].launch, Os::Windows);
        assert_eq!(plan.args, ["url.dll,FileProtocolHandler", &url]);
        assert_eq!(
            games[1].launch,
            Launch::None {
                reason: "steam_shortcut_no_id".into()
            }
        );
        let problem = |u: &str| {
            let p = file(u).display().to_string();
            r.problems
                .iter()
                .find(|x| x.path == p)
                .map(|x| x.message.clone())
                .unwrap_or_default()
        };
        assert!(problem("1003").contains("unterminated"));
        assert!(problem("1005").contains("larger than 4 MiB"));
        assert!(problem("1006").contains("not a file"));
        assert_eq!(r.problems.len(), 3);
        assert_eq!(r.skipped.len(), 1);
        assert_eq!(
            (r.skipped[0].reason, r.skipped[0].count),
            ("hidden_in_steam", 1)
        );
        let looked = |u: &str| {
            let p = file(u).display().to_string();
            r.searched.iter().find(|x| x.path == p).map(|x| x.found)
        };
        assert_eq!(looked("1001"), Some(true));
        assert_eq!(looked("1004"), Some(false));
        assert_eq!(looked("ac"), None);
        assert_eq!(snapshot(d.path()), before, "store files must not change");
    }
}

#[test]
fn a_shortcut_never_replaces_an_installed_steam_game() {
    let d = tempfile::tempdir().unwrap();
    linux_home(d.path());
    let steam_dir = d.path().join("home/.local/share/Steam");
    put_bytes(
        &steam_dir.join("userdata/1/config/shortcuts.vdf"),
        &shortcuts_vdf(&[new_style(620, "Fake Portal", d.path())]),
    );
    let (games, r) = scan(d.path(), Os::Linux);
    let steam: Vec<(&str, bool)> = games
        .iter()
        .filter(|g| g.store == StoreId::Steam)
        .map(|g| (g.key.as_str(), g.added_by_user))
        .collect();
    assert_eq!(
        steam,
        [
            ("steam:620", false),
            ("steam:70", false),
            ("steam:shortcut:620", true)
        ]
    );
    assert_eq!(r.games, 3);
}
