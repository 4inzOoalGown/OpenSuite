use openlauncher_core::env::Os;
use openlauncher_core::stores::{epic, gog, heroic, lutris, steam, Launch};
use std::path::{Path, PathBuf};

fn fixture(p: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(p);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

#[test]
fn steam_library_folders_both_layouts() {
    assert_eq!(
        steam::library_paths(&fixture("steam/libraryfolders.vdf")).unwrap(),
        vec!["C:\\Program Files (x86)\\Steam", "D:\\SteamLibrary"]
    );
    assert_eq!(
        steam::library_paths(&fixture("steam/libraryfolders_legacy.vdf")).unwrap(),
        vec!["/mnt/games/SteamLibrary", "/media/usb/Steam"]
    );
    assert!(steam::library_paths("\"other\" { }").unwrap().is_empty());
    assert!(steam::library_paths("\"libraryfolders\" {").is_err());
}

#[test]
fn steam_app_manifests() {
    let m = steam::parse_manifest(&fixture("steam/appmanifest_620.acf")).unwrap();
    assert_eq!(m.appid, "620");
    assert_eq!(m.name.as_deref(), Some("Portal 2"));
    assert_eq!(m.installdir.as_deref(), Some("Portal 2"));
    assert_eq!(m.size_on_disk, Some(12_884_901_888));
    assert_eq!(m.state_flags, Some(4));
    assert_eq!(m.build_id.as_deref(), Some("9876543"));
    let u = steam::parse_manifest(&fixture("steam/appmanifest_updating.acf")).unwrap();
    assert_eq!(u.name.as_deref(), Some("Half-Life \"Source\" Test"));
    assert_eq!(u.state_flags, Some(1026));
    let e = steam::parse_manifest(&fixture("steam/appmanifest_broken.acf")).unwrap_err();
    assert!(e.contains("unterminated"), "{e}");
    assert!(
        steam::parse_manifest("\"AppState\" { \"appid\" \"12; rm\" }")
            .unwrap_err()
            .contains("invalid appid")
    );
    assert!(steam::parse_manifest("\"AppState\" { \"name\" \"x\" }")
        .unwrap_err()
        .contains("no appid"));
    assert_eq!(steam::url("620"), "steam://rungameid/620");
}

#[test]
fn epic_manifests() {
    let g = epic::parse_item(&fixture("epic/game.item")).unwrap();
    assert_eq!(g.app_name, "SampleRacer");
    assert_eq!(g.display_name.as_deref(), Some("Sample Racer"));
    assert_eq!(
        g.install_location.as_deref(),
        Some("C:\\Program Files\\Epic Games\\SampleRacer")
    );
    assert_eq!(g.install_size, Some(5_368_709_120));
    assert!(!g.dlc && !g.incomplete);
    assert_eq!(
        epic::url(&g),
        "com.epicgames.launcher://apps/abc123ns%3A0123456789abcdef0123456789abcdef%3ASampleRacer?action=launch&silent=true"
    );
    assert!(epic::parse_item(&fixture("epic/dlc.item")).unwrap().dlc);
    let i = epic::parse_item(&fixture("epic/incomplete.item")).unwrap();
    assert!(i.incomplete);
    assert_eq!(
        epic::url(&i),
        "com.epicgames.launcher://apps/PuzzleHall?action=launch&silent=true"
    );
    assert!(epic::parse_item(&fixture("epic/bad.item"))
        .unwrap_err()
        .contains("invalid AppName"));
    assert!(epic::parse_item("not json")
        .unwrap_err()
        .contains("not valid JSON"));
}

#[test]
fn gog_info_files() {
    let i = gog::parse_info(&fixture("gog/goggame-1207658924.info")).unwrap();
    assert_eq!(i.game_id, "1207658924");
    assert_eq!(i.name.as_deref(), Some("Sample Quest"));
    assert!(!i.dlc);
    let t = i.task.clone().unwrap();
    assert_eq!(t.path, "bin\\quest.exe");
    assert_eq!(t.working_dir.as_deref(), Some("bin"));
    let dir = PathBuf::from("/games/Sample Quest");
    assert_eq!(
        gog::exec_launch(&dir, &t, Os::Windows),
        Launch::Exec {
            program: dir.join("bin").join("quest.exe").display().to_string(),
            args: vec!["-skipintro".into(), "-lang".into(), "en us".into()],
            cwd: Some(dir.join("bin").display().to_string()),
        }
    );
    assert_eq!(
        gog::exec_launch(&dir, &t, Os::Linux),
        Launch::None {
            reason: "windows_program".into()
        }
    );
    assert!(
        gog::parse_info(&fixture("gog/goggame-1207658999.info"))
            .unwrap()
            .dlc
    );
    assert!(gog::parse_info("{\"gameId\":\"1; x\"}").is_err());
    assert_eq!(
        gog::parse_gameinfo(&fixture("gog/gameinfo")),
        Some((
            "Linux Sample Adventure".to_string(),
            Some("2.0.0.3".to_string())
        ))
    );
    assert_eq!(gog::parse_gameinfo("\n"), None);
}

#[test]
fn heroic_files() {
    let l = heroic::parse_legendary(&fixture("heroic/legendary_installed.json")).unwrap();
    assert_eq!(l.len(), 1);
    assert_eq!(l[0].app_name, "Kestrel");
    assert_eq!(l[0].title.as_deref(), Some("Kestrel Flight"));
    assert_eq!(l[0].size, Some(21_474_836_480));
    let g = heroic::parse_gog_installed(&fixture("heroic/gog_installed.json")).unwrap();
    assert_eq!(
        g.iter().map(|x| x.app_name.as_str()).collect::<Vec<_>>(),
        ["1453375253", "1129934535"]
    );
    let titles = heroic::parse_gog_titles(&fixture("heroic/gog_library.json"));
    assert_eq!(
        titles.get("1453375253").map(String::as_str),
        Some("Lantern Keeper")
    );
    assert_eq!(
        heroic::url("legendary", "Kestrel"),
        "heroic://launch?appName=Kestrel&runner=legendary"
    );
    assert!(heroic::parse_gog_installed("{}").is_err());
    assert!(heroic::parse_legendary("[]").is_err());
}

#[test]
fn lutris_configs() {
    let c = lutris::parse_config(&fixture("lutris/sample-runner-1700000000.yml")).unwrap();
    assert_eq!(
        c.exe.as_deref(),
        Some("/home/player/Games/sample-runner/drive_c/Games/Runner/runner.exe")
    );
    assert_eq!(c.args.as_deref(), Some("-windowed"));
    assert_eq!(c.runner.as_deref(), Some("wine"));
    assert_eq!(
        c.working_dir.as_deref(),
        Some("/home/player/Games/sample-runner/drive_c/Games/Runner")
    );
    let n = lutris::parse_config(&fixture("lutris/native-puzzle-1700000123.yml")).unwrap();
    assert_eq!(n.runner.as_deref(), Some("linux"));
    assert!(
        lutris::parse_config(&fixture("lutris/broken-1700000200.yml"))
            .unwrap_err()
            .contains("not valid YAML")
    );
    assert_eq!(
        lutris::slug_from_file("sample-runner-1700000000").as_deref(),
        Some("sample-runner")
    );
    assert_eq!(lutris::slug_from_file("quake").as_deref(), Some("quake"));
    assert_eq!(lutris::slug_from_file("Bad Name-1"), None);
    assert_eq!(lutris::url("sample-runner"), "lutris:rungame/sample-runner");
}
