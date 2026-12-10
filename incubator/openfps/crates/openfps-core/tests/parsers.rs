use openfps_core::capture::{detect, split_csv, Format};
use openfps_core::{mangohud, presentmon};
use std::path::PathBuf;

fn fixture(name: &str) -> String {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name);
    std::fs::read_to_string(p).unwrap()
}

const MH: &str = "Synthetic Game_2026-12-03_12-00-00.csv";

#[test]
fn csv_splitting_handles_quotes() {
    assert_eq!(
        split_csv("a,\"b,c\",\"d\"\"e\"\r"),
        vec!["a", "b,c", "d\"e"]
    );
    assert_eq!(split_csv(" x , y "), vec!["x", "y"]);
}

#[test]
fn formats_are_detected() {
    assert_eq!(detect(&fixture("presentmon-1x.csv")), Format::PresentMon);
    assert_eq!(detect(&fixture("presentmon-2x.csv")), Format::PresentMon);
    assert_eq!(detect(&fixture(MH)), Format::MangoHud);
    assert_eq!(detect(&fixture("mangohud-sampled.csv")), Format::MangoHud);
    assert_eq!(
        detect(&fixture("Synthetic Game_2026-12-03_12-00-00_summary.csv")),
        Format::MangoHudSummary
    );
    assert_eq!(detect(&fixture("unknown.csv")), Format::Unknown);
    assert_eq!(detect(""), Format::Unknown);
}

#[test]
fn presentmon_1x_groups_processes_and_counts_dropped() {
    let f = presentmon::parse(&fixture("presentmon-1x.csv")).unwrap();
    assert_eq!(f.version, "1.x");
    assert_eq!(f.ft_column, "msBetweenPresents");
    assert_eq!(f.bad_rows, 1);
    assert_eq!(f.processes.len(), 2);
    let g = &f.processes[0];
    assert_eq!(
        (g.app.as_str(), g.pid, g.frames, g.dropped),
        ("game.exe", 1234, 10, 1)
    );
    assert_eq!(
        g.frametimes,
        vec![10.0, 10.0, 10.0, 10.0, 10.0, 30.0, 10.0, 10.0, 25.0, 10.0]
    );
    assert_eq!(f.processes[1].app, "dwm.exe");
    assert_eq!(f.processes[1].frames, 4);
    let c = presentmon::to_capture(&f, Some("dwm.exe"), "x.csv").unwrap();
    assert_eq!(c.frametimes.len(), 4);
    let c = presentmon::to_capture(&f, None, "x.csv").unwrap();
    assert_eq!(c.app, "game.exe");
    assert!(c.warnings.contains(&"bad_rows:1".to_string()));
    assert!(presentmon::to_capture(&f, Some("missing.exe"), "x").is_err());
}

#[test]
fn presentmon_2x_uses_ms_between_presents_and_displayed_time() {
    let f = presentmon::parse(&fixture("presentmon-2x.csv")).unwrap();
    assert_eq!(f.version, "2.x");
    assert_eq!(f.ft_column, "MsBetweenPresents");
    let g = &f.processes[0];
    assert_eq!(g.app, "Synthetic Racer.exe");
    assert_eq!(g.frames, 100);
    assert_eq!(g.skipped, 1);
    assert_eq!(g.dropped, 1);
    assert_eq!(f.processes[1].key(), "Launcher.exe:5150");
    let c = presentmon::to_capture(&f, Some("Launcher.exe:5150"), "x").unwrap();
    assert_eq!(c.frametimes.len(), 3);
}

#[test]
fn presentmon_errors_are_clear() {
    assert_eq!(presentmon::parse("a,b\n1,2\n").unwrap_err().code, "format");
    assert_eq!(
        presentmon::parse("Application,MsBetweenPresents\n")
            .unwrap_err()
            .code,
        "empty"
    );
    assert_eq!(
        presentmon::parse("Application,MsBetweenPresents\ngame.exe,NA\n")
            .unwrap_err()
            .code,
        "empty"
    );
}

#[test]
fn presentmon_stream_filters_and_skips_own_windows() {
    let mut s = presentmon::Stream::new(None);
    assert_eq!(
        s.push_line("Application,ProcessID,MsBetweenPresents,DisplayedTime"),
        None
    );
    assert_eq!(s.push_line("dwm.exe,1,16.6,16.6"), None);
    assert_eq!(s.push_line("openfps-app.exe,2,16.6,16.6"), None);
    assert_eq!(s.push_line("game.exe,3,7.5,NA"), Some((7.5, true)));
    assert_eq!(s.push_line("other.exe,4,5.0,5.0"), None);
    assert_eq!(s.push_line("game.exe,3,8.5,8.5"), Some((8.5, false)));
    assert_eq!(s.app.as_deref(), Some("game.exe"));
    let mut f = presentmon::Stream::new(Some("Other.EXE".into()));
    f.push_line("Application,ProcessID,MsBetweenPresents");
    assert_eq!(f.push_line("game.exe,3,7.5"), None);
    assert_eq!(f.push_line("other.exe,4,5.0"), Some((5.0, false)));
}

#[test]
fn mangohud_log_with_system_header() {
    let c = mangohud::parse(&fixture(MH), MH, "/tmp/x").unwrap();
    assert_eq!(c.app, "Synthetic Game");
    assert_eq!(c.frametimes.len(), 150);
    assert!(!c.sampled);
    let sys = c.system.unwrap();
    assert_eq!(sys.cpu, "Synthetic CPU 8-Core");
    assert_eq!(sys.gpus, vec!["Synthetic GPU"]);
    assert_eq!(sys.extra["ram"], "32768 MB");
    assert_eq!(sys.driver.as_deref(), Some("Mesa 24.0.0 (synthetic)"));
    assert_eq!(
        c.unavailable.get("gpu_temp").map(String::as_str),
        Some("MangoHud logged 0 for the whole run (not supported or not enabled)")
    );
    assert!(c.samples.len() >= 2 && c.samples.len() <= 4);
    let s0 = &c.samples[0];
    assert_eq!(s0.gpu_util, Some(95.0));
    assert!(s0.gpu_temp.is_none());
    assert_eq!(s0.vram_used, Some((2.5 * 1024.0 * 1024.0 * 1024.0) as u64));
}

#[test]
fn mangohud_sampled_rows_are_flagged() {
    let c = mangohud::parse(
        &fixture("mangohud-sampled.csv"),
        "mangohud-sampled.csv",
        "x",
    )
    .unwrap();
    assert!(c.sampled);
    assert!(c.warnings.contains(&"sampled".to_string()));
    assert!(c.warnings.contains(&"bad_rows:1".to_string()));
    assert_eq!(c.app, "mangohud-sampled");
    assert!(c.system.is_none());
    assert!(!c.unavailable.contains_key("cpu"));
    assert_eq!(c.samples.len(), 5);
}

#[test]
fn mangohud_rejects_summary_and_garbage() {
    let s = fixture("Synthetic Game_2026-12-03_12-00-00_summary.csv");
    assert_eq!(
        mangohud::parse(&s, "x_summary.csv", "x").unwrap_err().code,
        "mangohud_summary"
    );
    assert_eq!(
        mangohud::parse("hello\n", "x.csv", "x").unwrap_err().code,
        "format"
    );
    assert_eq!(
        mangohud::parse("fps,frametime\n", "x.csv", "x")
            .unwrap_err()
            .code,
        "empty"
    );
}

#[test]
fn mangohud_file_names() {
    assert_eq!(
        mangohud::app_from_file_name("Cyber Game_2026-01-02_03-04-05.csv"),
        "Cyber Game"
    );
    assert_eq!(mangohud::app_from_file_name("vkcube.csv"), "vkcube");
    assert_eq!(mangohud::app_from_file_name("a_b.csv"), "a_b");
}

#[test]
fn mangohud_stream_skips_system_lines() {
    let mut s = mangohud::Stream::default();
    let text = fixture(MH);
    let frames: Vec<f32> = text.lines().filter_map(|l| s.push_line(l)).collect();
    assert_eq!(frames.len(), 150);
    assert_eq!(s.bad_rows, 0);
}
