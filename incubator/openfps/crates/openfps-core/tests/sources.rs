use openfps_core::sources::{self, FrameSource, MangoHudTail, Spec};
use std::io::Write;
use std::time::{Duration, Instant};

fn drain(src: &mut dyn FrameSource, want: usize) -> Vec<f32> {
    let end = Instant::now() + Duration::from_secs(10);
    let mut out = Vec::new();
    while out.len() < want && Instant::now() < end {
        out.extend(src.poll().unwrap());
        std::thread::sleep(Duration::from_millis(20));
    }
    out
}

#[test]
fn mangohud_tail_follows_a_growing_log() {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("old_summary.csv"), "0.1% Min FPS\n").unwrap();
    let mut t = MangoHudTail::new(d.path().to_path_buf());
    assert!(t.poll().unwrap().is_empty());
    let p = d.path().join("Tail Game_2026-12-03_12-00-00.csv");
    let mut f = std::fs::File::create(&p).unwrap();
    writeln!(
        f,
        "os,cpu,gpu,ram,kernel,driver,cpuscheduler\nx,y,z,1,k,d,s\nfps,frametime,cpu_load,elapsed"
    )
    .unwrap();
    write!(f, "60,16.5,10,16500000\n60,16.").unwrap();
    f.flush().unwrap();
    assert_eq!(drain(&mut t, 1), vec![16.5]);
    writeln!(f, "7,10,33200000\n30,33.3,10,66500000").unwrap();
    f.flush().unwrap();
    assert_eq!(drain(&mut t, 2), vec![16.7, 33.3]);
    assert_eq!(t.app().as_deref(), Some("Tail Game"));
}

#[test]
fn missing_programs_and_folders_are_reported() {
    let e = sources::open(
        &Spec::PresentMon {
            program: String::new(),
            process: None,
            extra_args: None,
            launcher_args: vec![],
        },
        false,
    )
    .err()
    .unwrap();
    assert_eq!(e.code, "presentmon.not_set");
    let e = sources::open(
        &Spec::PresentMon {
            program: "/no/such/PresentMon.exe".into(),
            process: None,
            extra_args: None,
            launcher_args: vec![],
        },
        false,
    )
    .err()
    .unwrap();
    assert_eq!(e.code, "presentmon.missing");
    let e = sources::open(
        &Spec::MangoHud {
            folder: "/no/such/folder".into(),
        },
        false,
    )
    .err()
    .unwrap();
    assert_eq!(e.code, "mangohud.folder");
}

#[test]
fn presentmon_arguments() {
    let a = sources::presentmon_args(Some(" game.exe "), Some("--v2_metrics"));
    assert_eq!(
        a,
        [
            "--output_stdout",
            "--no_console_stats",
            "--stop_existing_session",
            "--session_name",
            "OpenFPS",
            "--process_name",
            "game.exe",
            "--v2_metrics"
        ]
    );
    assert!(!sources::presentmon_args(None, None).contains(&"--process_name".to_string()));
    assert!(!sources::presentmon_args(Some(" "), None)
        .iter()
        .any(|x| x.contains("restart_as_admin")));
}

#[cfg(unix)]
fn script(dir: &std::path::Path, body: &str) -> std::path::PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let p = dir.join("fake-presentmon.sh");
    std::fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    p
}

#[cfg(unix)]
#[test]
fn command_source_streams_presentmon_csv_from_stdout() {
    let d = tempfile::tempdir().unwrap();
    let p = script(d.path(), "echo \"$@\" > \"$(dirname \"$0\")/args.txt\"\necho 'Application,ProcessID,MsBetweenPresents'\necho 'dwm.exe,1,16.6'\necho 'game.exe,2,7.0'\necho 'game.exe,2,9.0'\nsleep 5");
    let spec = Spec::PresentMon {
        program: p.display().to_string(),
        process: None,
        extra_args: None,
        launcher_args: vec![],
    };
    let mut src = sources::open(&spec, false).unwrap();
    assert_eq!(drain(src.as_mut(), 2), vec![7.0, 9.0]);
    assert_eq!(src.app().as_deref(), Some("game.exe"));
    src.stop();
    let args = std::fs::read_to_string(d.path().join("args.txt")).unwrap();
    assert!(
        args.contains("--output_stdout") && args.contains("--session_name OpenFPS"),
        "{args}"
    );
}

#[cfg(unix)]
#[test]
fn command_source_classifies_access_denied() {
    let d = tempfile::tempdir().unwrap();
    let p = script(
        d.path(),
        "echo 'error: failed to start trace session (access denied).' >&2\nexit 1",
    );
    let spec = Spec::PresentMon {
        program: p.display().to_string(),
        process: Some("game.exe".into()),
        extra_args: None,
        launcher_args: vec![],
    };
    let mut src = sources::open(&spec, false).unwrap();
    let end = Instant::now() + Duration::from_secs(10);
    let err = loop {
        match src.poll() {
            Err(e) => break e,
            Ok(_) => {
                assert!(Instant::now() < end);
                std::thread::sleep(Duration::from_millis(20));
            }
        }
    };
    assert_eq!(err.code, "presentmon.denied");
    assert!(err.message.contains("access denied"));
}
