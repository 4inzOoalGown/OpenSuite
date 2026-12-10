use openprint_core::gcode::{check, grams_from_mm, parse_duration, TempLimits, MAX_FINDINGS};
use openprint_core::printer::safe_name;

const L: TempLimits = TempLimits {
    nozzle_max: Some(260.0),
    bed_max: Some(100.0),
    chamber_max: None,
};

#[test]
fn clean_slicer_output_passes_and_metadata_is_read() {
    let c = check(include_str!("common/sliced.gcode").as_bytes(), L);
    assert!(c.findings.is_empty(), "{:?}", c.findings);
    assert_eq!(c.meta.slicer.as_deref(), Some("PrusaSlicer"));
    assert_eq!(c.meta.filament_mm, Some(3200.5));
    assert_eq!(c.meta.filament_g, Some(9.55));
    assert_eq!(c.meta.est_time_s, Some(3723.0));
    assert_eq!(c.meta.material.as_deref(), Some("PLA"));
    assert_eq!(c.meta.nozzle_diameter, Some(0.4));
    assert_eq!(c.meta.max_nozzle, Some(215.0));
    assert_eq!(c.meta.max_bed, Some(60.0));
    assert_eq!(c.sha256.len(), 64);
}

#[test]
fn dangerous_commands_are_reported_with_line_numbers() {
    let src = "G28\nM500\nM502\nM303 E0 S210 C8\nM211 S0\nM92 E415\nM201 X9000\nM203 X500\nM104 S300\nM140 S130\nM302 P1\nSAVE_CONFIG\nSET_HEATER_TEMPERATURE HEATER=extruder TARGET=290\nM997\nM211 S1\nM104 S250\n";
    let c = check(src.as_bytes(), L);
    let got: Vec<(usize, &str, &str)> = c
        .findings
        .iter()
        .map(|f| (f.line, f.code.as_str(), f.rule.as_str()))
        .collect();
    assert_eq!(
        got,
        vec![
            (2, "M500", "firmware_save"),
            (3, "M502", "factory_reset"),
            (4, "M303", "autotune"),
            (5, "M211", "soft_endstops_off"),
            (6, "M92", "steps_change"),
            (7, "M201", "motion_limits"),
            (8, "M203", "motion_limits"),
            (9, "M104", "temp_above_limit"),
            (10, "M140", "temp_above_limit"),
            (11, "M302", "cold_extrusion"),
            (12, "SAVE_CONFIG", "firmware_save"),
            (13, "SET_HEATER_TEMPERATURE", "temp_above_limit"),
            (14, "M997", "firmware_update"),
        ]
    );
    assert_eq!(c.findings[7].value, Some(300.0));
    assert_eq!(c.findings[7].limit, Some(260.0));
    assert!(c.blocked());
}

#[test]
fn comments_are_ignored_but_line_numbers_and_checksums_are_not() {
    let src = "; M500 only a comment\nG1 X1 ; M502 in a comment\n(M303 in parentheses) G1 X2\nN10 M500*23\nm0500\n  M104 R275 T0\nM109 S260\n";
    let c = check(src.as_bytes(), L);
    let got: Vec<(usize, &str)> = c
        .findings
        .iter()
        .map(|f| (f.line, f.code.as_str()))
        .collect();
    assert_eq!(got, vec![(4, "M500"), (5, "M500"), (6, "M104")]);
}

#[test]
fn chamber_without_limit_and_unreadable_temperatures_are_flagged() {
    let c = check(b"M141 S60\nM104 Sabc\nM141 S0\n", L);
    let got: Vec<&str> = c.findings.iter().map(|f| f.rule.as_str()).collect();
    assert_eq!(got, vec!["chamber_unknown_limit", "temp_unreadable"]);
    let with = TempLimits {
        chamber_max: Some(70.0),
        ..L
    };
    assert!(check(b"M141 S60\n", with).findings.is_empty());
}

#[test]
fn findings_are_capped() {
    let src = "M500\n".repeat(MAX_FINDINGS + 50);
    let c = check(src.as_bytes(), L);
    assert_eq!(c.findings.len(), MAX_FINDINGS);
    assert_eq!(c.more_findings, 50);
    assert_eq!(c.total(), MAX_FINDINGS + 50);
}

#[test]
fn cura_and_simplify3d_metadata() {
    let c = check(b";FLAVOR:Marlin\n;TIME:5400\n;Filament used: 2.5m\n;Generated with Cura_SteamEngine 5.7.0\n", L);
    assert_eq!(c.meta.est_time_s, Some(5400.0));
    assert_eq!(c.meta.filament_mm, Some(2500.0));
    let s = check(
        b";   Filament length: 1234.5 mm (1.23 m)\n;   Plastic weight: 3.70 g (0.01 lb)\n",
        L,
    );
    assert_eq!(s.meta.filament_mm, Some(1234.5));
    assert_eq!(s.meta.filament_g, Some(3.7));
}

#[test]
fn filament_weight_and_duration_helpers() {
    let g = grams_from_mm(1000.0, 1.75, 1.24);
    assert!((g - 2.9825).abs() < 0.001, "{g}");
    assert_eq!(parse_duration("1d 2h 3m 4s"), Some(93784.0));
    assert_eq!(parse_duration("42m 7s"), Some(2527.0));
    assert_eq!(parse_duration("soon"), None);
}

#[test]
fn upload_names_are_restricted() {
    assert_eq!(
        safe_name("/tmp/x/Benchy_0.2mm PLA.gcode").unwrap(),
        "Benchy_0.2mm PLA.gcode"
    );
    assert_eq!(safe_name("C:\\prints\\part.GCO").unwrap(), "part.GCO");
    assert_eq!(safe_name("../evil.gcode").unwrap(), "evil.gcode");
    assert_eq!(safe_name("model.bgcode").unwrap_err().code, "not_gcode");
    assert_eq!(safe_name("model.stl").unwrap_err().code, "not_gcode");
    assert_eq!(safe_name(".hidden.gcode").unwrap_err().code, "invalid");
    assert_eq!(safe_name("a\"b.gcode").unwrap_err().code, "invalid");
}
