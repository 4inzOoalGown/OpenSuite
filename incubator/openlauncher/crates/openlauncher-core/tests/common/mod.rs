#![allow(dead_code)]
use std::path::{Path, PathBuf};

pub fn fixture(p: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(p);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

pub fn put(p: &Path, text: &str) -> PathBuf {
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
    p.to_path_buf()
}

pub fn vdf_path(p: &Path) -> String {
    p.display().to_string().replace('\\', "\\\\")
}

pub fn snapshot(root: &Path) -> Vec<(PathBuf, Vec<u8>, std::time::SystemTime)> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap() {
            let e = e.unwrap();
            let t = e.file_type().unwrap();
            if t.is_dir() {
                stack.push(e.path());
            } else if t.is_file() {
                let m = e.metadata().unwrap();
                out.push((
                    e.path(),
                    std::fs::read(e.path()).unwrap(),
                    m.modified().unwrap(),
                ));
            }
        }
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

pub fn linux_home(root: &Path) {
    let home = root.join("home");
    let steam = home.join(".local/share/Steam");
    let lib2 = root.join("mnt/lib2");
    put(
        &steam.join("steamapps/libraryfolders.vdf"),
        &format!(
            "// SYNTHETIC FIXTURE\n\"libraryfolders\"\n{{\n\"0\" {{ \"path\" \"{}\" }}\n\"1\" {{ \"path\" \"{}\" }}\n\"2\" {{ \"path\" \"{}\" }}\n}}\n",
            vdf_path(&steam),
            vdf_path(&lib2),
            vdf_path(&root.join("mnt/missing"))
        ),
    );
    put(
        &steam.join("steamapps/appmanifest_620.acf"),
        &fixture("steam/appmanifest_620.acf"),
    );
    put(
        &steam.join("steamapps/appmanifest_228980.acf"),
        "\"AppState\" { \"appid\" \"228980\" \"name\" \"Steamworks Common Redistributables\" }",
    );
    std::fs::create_dir_all(steam.join("steamapps/common/Portal 2")).unwrap();
    std::fs::write(
        steam.join("steamapps/common/Portal 2/data.bin"),
        vec![7u8; 4096],
    )
    .unwrap();
    put(
        &lib2.join("steamapps/appmanifest_70.acf"),
        &fixture("steam/appmanifest_updating.acf"),
    );
    put(
        &lib2.join("steamapps/appmanifest_999.acf"),
        &fixture("steam/appmanifest_broken.acf"),
    );
    #[cfg(unix)]
    {
        std::fs::create_dir_all(home.join(".steam")).unwrap();
        std::os::unix::fs::symlink(&steam, home.join(".steam/steam")).unwrap();
    }
    let heroic = home.join(".config/heroic");
    put(
        &heroic.join("legendaryConfig/legendary/installed.json"),
        &fixture("heroic/legendary_installed.json"),
    );
    put(
        &heroic.join("gog_store/installed.json"),
        &fixture("heroic/gog_installed.json"),
    );
    put(
        &heroic.join("gog_store/library.json"),
        &fixture("heroic/gog_library.json"),
    );
    let lutris = home.join(".local/share/lutris/games");
    for f in [
        "sample-runner-1700000000.yml",
        "native-puzzle-1700000123.yml",
        "broken-1700000200.yml",
    ] {
        put(&lutris.join(f), &fixture(&format!("lutris/{f}")));
    }
    let gog = home.join("GOG Games");
    put(
        &gog.join("Sample Quest/goggame-1207658924.info"),
        &fixture("gog/goggame-1207658924.info"),
    );
    put(
        &gog.join("Sample Quest/goggame-1207658999.info"),
        &fixture("gog/goggame-1207658999.info"),
    );
    put(
        &gog.join("Linux Adventure/gameinfo"),
        &fixture("gog/gameinfo"),
    );
    put(
        &gog.join("Linux Adventure/start.sh"),
        "#!/bin/sh\n# SYNTHETIC FIXTURE\nexit 0\n",
    );
}

pub fn windows_home(root: &Path) {
    let steam = root.join("Program Files (x86)/Steam");
    put(
        &steam.join("steamapps/libraryfolders.vdf"),
        &format!(
            "\"libraryfolders\" {{ \"0\" {{ \"path\" \"{}\" }} }}",
            vdf_path(&steam)
        ),
    );
    put(
        &steam.join("steamapps/appmanifest_620.acf"),
        &fixture("steam/appmanifest_620.acf"),
    );
    let man = root.join("ProgramData/Epic/EpicGamesLauncher/Data/Manifests");
    for f in ["game.item", "dlc.item", "incomplete.item", "bad.item"] {
        put(&man.join(f), &fixture(&format!("epic/{f}")));
    }
    put(
        &root.join("Program Files (x86)/GOG Galaxy/Games/Sample Quest/goggame-1207658924.info"),
        &fixture("gog/goggame-1207658924.info"),
    );
}

pub fn vdf_str(key: &str, v: &str) -> Vec<u8> {
    [&[1], key.as_bytes(), &[0], v.as_bytes(), &[0]].concat()
}

pub fn vdf_int(key: &str, v: u32) -> Vec<u8> {
    [&[2], key.as_bytes(), &[0], &v.to_le_bytes()[..]].concat()
}

pub fn shortcuts_vdf(entries: &[Vec<u8>]) -> Vec<u8> {
    let mut out = b"\0shortcuts\0".to_vec();
    for (i, e) in entries.iter().enumerate() {
        out.extend(
            [
                &[0],
                i.to_string().as_bytes(),
                &[0],
                e,
                b"\0tags\0",
                &[8, 8],
            ]
            .concat(),
        );
    }
    out.extend([8, 8]);
    out
}

pub fn put_bytes(p: &Path, bytes: &[u8]) -> PathBuf {
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, bytes).unwrap();
    p.to_path_buf()
}
