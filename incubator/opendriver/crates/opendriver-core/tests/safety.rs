use std::fs;
use std::path::Path;

#[test]
fn core_never_installs_or_changes_drivers() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let forbidden = [
        "Command::new",
        "pnputil",
        "devcon",
        "UpdateDriverForPlugAndPlayDevices",
        "DiInstallDriver",
        "SetupDiCallClassInstaller",
        "SetupCopyOEMInf",
        "modprobe",
        "insmod",
        "rmmod",
        "/bind",
        "/unbind",
        "new_id",
        "remove_id",
        "reqwest",
        "http://",
        "https://",
        "exec_method",
    ];
    for e in fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        let text = fs::read_to_string(&p).unwrap();
        for f in forbidden {
            assert!(!text.contains(f), "{} contains {f}", p.display());
        }
    }
}
