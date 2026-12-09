#![cfg(windows)]

use openhub_core::authenticode::{check, Signature};
use openhub_core::shortcut;

#[test]
fn shortcut_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("app").join("demo.exe");
    std::fs::create_dir_all(target.parent().unwrap()).unwrap();
    std::fs::write(&target, b"MZ").unwrap();
    let lnk = dir.path().join(shortcut::file_name("Demo: <test>"));
    assert_eq!(lnk.file_name().unwrap(), "Demo_ _test_.lnk");
    shortcut::create(&lnk, &target, target.parent().unwrap(), "Demo").unwrap();
    assert!(lnk.is_file());
    let back = shortcut::target_of(&lnk).unwrap();
    assert_eq!(
        shortcut::shell_path(&back.canonicalize().unwrap()),
        shortcut::shell_path(&target.canonicalize().unwrap())
    );
}

#[test]
fn an_unsigned_program_is_reported_as_unsigned() {
    let me = std::env::current_exe().unwrap();
    let s = check(&me);
    eprintln!("{}: {s}", me.display());
    assert_eq!(s, Signature::Unsigned);
}

#[test]
fn a_tampered_signed_program_is_not_valid() {
    let Some(signed) = signed_sample() else {
        eprintln!("no signed sample found on this machine; skipped");
        return;
    };
    let s = check(&signed);
    eprintln!("{}: {s}", signed.display());
    assert!(matches!(s, Signature::Valid { .. }), "{s:?}");
    let dir = tempfile::tempdir().unwrap();
    let copy = dir.path().join("copy.exe");
    let mut data = std::fs::read(&signed).unwrap();
    let n = data.len();
    data[n / 3] ^= 0x55;
    std::fs::write(&copy, data).unwrap();
    let s = check(&copy);
    eprintln!("tampered copy: {s}");
    assert!(matches!(s, Signature::Invalid { .. }), "{s:?}");
}

fn signed_sample() -> Option<std::path::PathBuf> {
    let pf = std::env::var_os("ProgramFiles")?;
    let base = std::path::PathBuf::from(pf);
    [
        "PowerShell\\7\\pwsh.exe",
        "Git\\cmd\\git.exe",
        "Microsoft\\Edge\\Application\\msedge.exe",
    ]
    .iter()
    .map(|p| base.join(p))
    .find(|p| p.is_file() && matches!(check(p), Signature::Valid { .. }))
}
