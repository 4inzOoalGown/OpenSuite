use openmonitor_core::alerts::{default_rules, notice_text, Engine, Metric, Rule};
use openmonitor_core::record::{part_path, Recorder};
use openmonitor_core::service::Service;
use openmonitor_core::stats::history_stats;
use openmonitor_core::{
    rate, to_csv, to_csv_full, Avail, CsvLayout, DiskSample, GpuReading, History, Monitor,
    NetSample, Sample, Temp, CSV_HEADER,
};
use serde_json::json;

fn fake(at_ms: u64, temps: Option<Vec<f32>>) -> Sample {
    Sample {
        at_ms,
        unix_ms: 1_796_826_645_000 + at_ms,
        cpu: 12.345,
        cores: vec![10.0, 14.7],
        core_mhz: vec![2400, 0],
        cpu_mhz: Avail::ok(2400.0),
        cpu_temp: Avail::un("cputemp.none", "none"),
        cpu_power_w: Avail::un("power.missing", "none"),
        mem_used: 4 << 30,
        mem_total: 16 << 30,
        mem_available: 12 << 30,
        swap_used: 0,
        swap_total: 0,
        disk_read_bps: 1024.4,
        disk_write_bps: 0.0,
        net_rx_bps: 2048.0,
        net_tx_bps: 512.6,
        disks: vec![DiskSample {
            name: "/dev/sda1".into(),
            mount: "/".into(),
            fs: "ext4".into(),
            total: 1000,
            available: 250,
            read_bps: 1024.4,
            write_bps: 0.0,
        }],
        nets: vec![NetSample {
            name: "eth0".into(),
            rx_bps: 2048.0,
            tx_bps: 512.6,
            rx_total: 1,
            tx_total: 2,
        }],
        temps: match temps {
            Some(v) => Avail::ok(
                v.into_iter()
                    .enumerate()
                    .map(|(i, c)| Temp {
                        label: format!("t{i}"),
                        celsius: c,
                    })
                    .collect(),
            ),
            None => Avail::un("temps.none", "none"),
        },
        gpu: Avail::un("gpu.none", "x"),
        self_cpu: 0.25,
        self_rss: 1,
        sample_ms: 1.0,
    }
}

fn with_gpu(mut s: Sample, util: f32) -> Sample {
    let mut g = GpuReading::new("card0".into(), "Radeon, Pro".into(), "AMD", "amdgpu sysfs");
    g.util = Avail::ok(util);
    g.temp_c = Avail::ok(60.0);
    g.vram_used = Avail::ok(1 << 30);
    s.gpu = Avail::ok(vec![g]);
    s
}

#[test]
fn csv_has_a_header_and_leaves_missing_temperatures_empty() {
    let csv = to_csv(&[fake(1000, Some(vec![41.0, 55.5])), fake(2000, None)]);
    let lines: Vec<&str> = csv.lines().collect();
    assert_eq!(lines[0], CSV_HEADER);
    assert_eq!(
        lines[1],
        "1000,12.3,4294967296,17179869184,0,1024,0,2048,513,55.5,0.25"
    );
    assert_eq!(
        lines[2],
        "2000,12.3,4294967296,17179869184,0,1024,0,2048,513,,0.25"
    );
    assert_eq!(lines[0].split(',').count(), lines[2].split(',').count());
}

#[test]
fn full_csv_keeps_the_old_columns_first() {
    let a = fake(1000, Some(vec![41.0]));
    let mut b = with_gpu(fake(2000, None), 37.5);
    b.disks.push(DiskSample {
        name: "/dev/nvme0n1p2".into(),
        mount: "/home".into(),
        fs: "btrfs".into(),
        total: 10,
        available: 5,
        read_bps: 5.0,
        write_bps: 6.0,
    });
    let csv = to_csv_full(&[a, b]);
    let lines: Vec<&str> = csv.lines().collect();
    assert!(lines[0].starts_with(&format!("{CSV_HEADER},unix_time_ms,cpu_mhz_avg,")));
    assert!(lines[0].contains(",core0_percent,core1_percent,core0_mhz,core1_mhz,"));
    assert!(lines[0].contains(",disk[/dev/sda1]_read_bytes_per_s,disk[/dev/sda1]_write_bytes_per_s,disk[/dev/sda1]_free_bytes,"));
    assert!(lines[0].contains(",net[eth0]_rx_bytes_per_s,net[eth0]_tx_bytes_per_s,"));
    assert!(lines[0].ends_with(",\"gpu0[Radeon, Pro]_fan_percent\""));
    assert!(lines[1].starts_with("1000,12.3,4294967296,17179869184,0,1024,0,2048,513,41,0.25,1796826646000,2400,,,12884901888,0,10.0,14.7,2400,,1024,0,250,,,,2048,513,"));
    assert!(lines[1].ends_with(",,,,,,,"));
    assert!(lines[2].ends_with(",5,6,5,2048,513,37.5,60,1073741824,,,,"));
    let cols = |l: &str| {
        let mut n = 1;
        let mut q = false;
        for c in l.chars() {
            match c {
                '"' => q = !q,
                ',' if !q => n += 1,
                _ => {}
            }
        }
        n
    };
    assert_eq!(cols(lines[0]), cols(lines[1]));
    assert_eq!(cols(lines[0]), cols(lines[2]));
    assert_eq!(CsvLayout::from_samples(&[fake(1, None)]).cores, 2);
}

#[test]
fn history_keeps_the_newest_samples() {
    let mut h = History::new(3);
    for i in 1..=5 {
        h.push(fake(i * 1000, None));
    }
    let at: Vec<u64> = h.samples.iter().map(|s| s.at_ms).collect();
    assert_eq!(at, [3000, 4000, 5000]);
    assert_eq!(h.since(4000).len(), 1);
}

#[test]
fn rates_never_divide_by_zero() {
    assert_eq!(rate(100, 0.0), 0.0);
    assert_eq!(rate(100, 0.5), 200.0);
}

#[test]
fn statistics_over_the_window() {
    let mut a = with_gpu(fake(1000, Some(vec![40.0, 70.0])), 10.0);
    a.cpu = 10.0;
    let mut b = with_gpu(fake(2000, Some(vec![50.0])), 30.0);
    b.cpu = 30.0;
    let mut c = fake(3000, None);
    c.cpu = 50.0;
    let st = history_stats(&[a, b, c]);
    let get = |k: &str| {
        st.iter()
            .find(|s| s.key == k)
            .unwrap_or_else(|| panic!("{k}"))
    };
    let cpu = get("cpu");
    assert_eq!(
        (cpu.min, cpu.max, cpu.avg, cpu.last, cpu.count),
        (10.0, 50.0, 30.0, 50.0, 3)
    );
    assert_eq!(get("mem_pct").avg, 25.0);
    let t0 = get("temp:t0");
    assert_eq!((t0.min, t0.max, t0.avg, t0.count), (40.0, 50.0, 45.0, 2));
    assert_eq!(get("temp:t1").count, 1);
    assert_eq!(get("gpu_util:card0").avg, 20.0);
    assert_eq!(get("gpu_util:card0").label, "Radeon, Pro");
    assert!(st
        .iter()
        .all(|s| s.key != "swap_used" && s.key != "cpu_power"));
    assert!(history_stats(&[]).is_empty());
}

fn rule(id: u32, metric: Metric, threshold: f64, seconds: u32) -> Rule {
    Rule {
        id,
        metric,
        threshold,
        seconds,
        enabled: true,
    }
}

#[test]
fn alerts_fire_after_the_duration_and_rearm() {
    let mut e = Engine::new(vec![
        rule(1, Metric::Cpu, 80.0, 2),
        rule(2, Metric::DiskFree, 30.0, 0),
        rule(3, Metric::Temperature, 60.0, 0),
    ]);
    let at = |ms: u64, cpu: f32| {
        let mut s = fake(ms, Some(vec![55.0, 65.0]));
        s.cpu = cpu;
        s
    };
    let ev = e.evaluate(&at(0, 90.0));
    assert_eq!(ev.len(), 2);
    assert_eq!(
        (ev[0].metric, ev[0].subject.as_str(), ev[0].value),
        (Metric::DiskFree, "/", 25.0)
    );
    assert_eq!(
        (ev[1].metric, ev[1].subject.as_str()),
        (Metric::Temperature, "t1")
    );
    assert!(e.evaluate(&at(1000, 95.0)).is_empty());
    let ev = e.evaluate(&at(2000, 91.0));
    assert_eq!(ev.len(), 1);
    assert_eq!((ev[0].rule, ev[0].value, ev[0].seq), (1, 91.0, 3));
    assert!(e.evaluate(&at(3000, 99.0)).is_empty());
    e.evaluate(&at(4000, 10.0));
    e.evaluate(&at(5000, 90.0));
    assert!(e.evaluate(&at(6000, 90.0)).is_empty());
    assert_eq!(e.evaluate(&at(7000, 90.0)).len(), 1);
    assert_eq!(e.events_since(0).len(), 4);
    assert_eq!(e.events_since(3).len(), 1);
    e.clear();
    assert!(e.events_since(0).is_empty());

    let mut off = Engine::new(vec![Rule {
        enabled: false,
        ..rule(1, Metric::Cpu, 1.0, 0)
    }]);
    assert!(off.evaluate(&at(0, 99.0)).is_empty());
    let mut g = Engine::new(vec![
        rule(9, Metric::GpuUtil, 50.0, 0),
        rule(10, Metric::Memory, 20.0, 0),
    ]);
    let ev = g.evaluate(&with_gpu(fake(0, None), 75.0));
    assert_eq!(ev.len(), 2);
    assert_eq!(ev[0].subject, "Radeon, Pro");
    assert_eq!(ev[1].value, 25.0);
    assert_eq!(default_rules().len(), 4);
}

#[test]
fn notice_text_names_the_measurement_in_both_languages() {
    let mut e = Engine::new(vec![
        rule(1, Metric::Cpu, 10.0, 0),
        rule(2, Metric::DiskFree, 30.0, 0),
    ]);
    let ev = e.evaluate(&fake(0, None));
    let (title, body) = notice_text("de", &ev);
    assert_eq!(title, "OpenMonitor: Warnung");
    assert_eq!(
        body,
        "Prozessorlast: 12.3 % (über 10 %)\nFreier Speicherplatz (/): 25 % (unter 30 %)"
    );
    let (title, body) = notice_text("en", &ev[1..]);
    assert_eq!(title, "OpenMonitor: Alert");
    assert_eq!(body, "Free disk space (/): 25 % (below 30 %)");
    let many = vec![ev[0].clone(); 7];
    let (_, body) = notice_text("de", &many);
    assert_eq!(body.lines().count(), 5);
    assert!(body.ends_with("und 3 weitere"));
}

fn wait_for(f: impl Fn() -> bool) -> bool {
    let end = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while !f() {
        if std::time::Instant::now() > end {
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    true
}

#[test]
fn a_firing_rule_notifies_once_even_while_hidden() {
    use openmonitor_core::throttle::Hidden;
    use std::sync::{Arc, Mutex};
    let s = Service::new(None);
    let seen = Arc::new(Mutex::new(Vec::<String>::new()));
    let log = seen.clone();
    s.set_notifier(Arc::new(move |t: &str, b: &str| {
        log.lock().unwrap().push(format!("{t}|{b}"));
    }));
    s.set_notify(true, Some("de".into()));
    s.set_alert_rules(vec![rule(1, Metric::Cpu, -1.0, 0)])
        .unwrap();
    s.start(250, false);
    s.set_hidden(Hidden::Tray, true);
    assert!(s.throttle().background);
    assert!(wait_for(|| !seen.lock().unwrap().is_empty()));
    s.set_hidden(Hidden::Tray, false);
    let n = s.samples(-1).len();
    assert!(wait_for(|| s.samples(-1).len() >= n + 3));
    let got = seen.lock().unwrap().clone();
    assert_eq!(got.len(), 1, "{got:?}");
    assert!(got[0].starts_with("OpenMonitor: Warnung|Prozessorlast: "));
    assert_eq!(s.alert_events(0).len(), 1);

    let off = s.set_notify(false, None);
    assert!(!off.enabled && off.lang == "de");
    s.set_alert_rules(vec![rule(2, Metric::Cpu, -1.0, 0)])
        .unwrap();
    assert!(wait_for(|| s.alert_events(0).len() == 2));
    let n = s.samples(-1).len();
    assert!(wait_for(|| s.samples(-1).len() >= n + 2));
    assert_eq!(seen.lock().unwrap().len(), 1);
    s.stop();
}

#[test]
fn a_failing_notification_does_not_stop_alerts_or_sampling() {
    let s = Service::new(None);
    s.set_notifier(std::sync::Arc::new(|_: &str, _: &str| {
        panic!("no notification service (expected in this test)")
    }));
    s.set_alert_rules(vec![rule(1, Metric::Cpu, -1.0, 0)])
        .unwrap();
    s.start(250, false);
    assert!(wait_for(|| s.samples(-1).len() >= 4));
    assert_eq!(s.alert_events(0).len(), 1);
    assert!(s.set_notify(true, None).enabled);
    s.stop();
}

#[test]
fn alert_rules_persist_in_the_data_folder() {
    let d = tempfile::tempdir().unwrap();
    let s = Service::new(Some(d.path().to_path_buf()));
    assert_eq!(s.alert_rules(), default_rules());
    let rules = vec![rule(7, Metric::GpuTemperature, 80.0, 5)];
    s.set_alert_rules(rules.clone()).unwrap();
    assert!(d.path().join("alerts.json").exists());
    assert_eq!(
        Service::new(Some(d.path().to_path_buf())).alert_rules(),
        rules
    );
    assert!(s
        .set_alert_rules(vec![
            rule(1, Metric::Cpu, 1.0, 0),
            rule(1, Metric::Cpu, 2.0, 0)
        ])
        .is_err());
    std::fs::write(d.path().join("alerts.json"), "not json").unwrap();
    assert_eq!(
        Service::new(Some(d.path().to_path_buf())).alert_rules(),
        default_rules()
    );
}

#[test]
fn recorder_rotates_by_size() {
    let d = tempfile::tempdir().unwrap();
    let base = d.path().join("rec/m.csv");
    let mut r = Recorder::create(&base, 64 * 1024).unwrap();
    let mut n = 0;
    while r.status().part < 3 {
        r.write(&fake(n * 1000, None)).unwrap();
        n += 1;
    }
    let st = r.status();
    assert_eq!(st.part, 3);
    assert_eq!(st.rows, n);
    assert_eq!(part_path(&base, 2), d.path().join("rec/m-2.csv"));
    let mut rows = 0;
    for p in 1..=3 {
        let text = std::fs::read_to_string(part_path(&base, p)).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert!(lines[0].starts_with(CSV_HEADER), "part {p}");
        assert!(text.len() as u64 <= 64 * 1024, "part {p} {}", text.len());
        rows += lines.len() - 1;
    }
    assert_eq!(rows as u64, n);
    assert!(
        Recorder::create(&base, 1).is_err(),
        "never overwrites a file"
    );
}

#[test]
fn service_records_exports_and_reports() {
    let d = tempfile::tempdir().unwrap();
    let s = Service::new(Some(d.path().to_path_buf()));
    assert!(s.dispatch("nope", &json!({})).is_err());
    let info = s.dispatch("info", &json!({})).unwrap();
    assert!(info["cpu"]["logical_cores"].as_u64().unwrap() >= 1);
    assert!(!info["gpu_providers"].as_array().unwrap().is_empty());
    let st = s.dispatch("record_start", &json!({"max_mb": 1})).unwrap();
    assert_eq!(st["active"], true);
    assert!(st["file"].as_str().unwrap().contains("recordings"));
    assert_eq!(
        s.dispatch("start", &json!({"interval_ms": 10})).unwrap(),
        250
    );
    let p = s
        .dispatch(
            "set_processes",
            &json!({"enabled": true, "interval_ms": 500}),
        )
        .unwrap();
    assert_eq!(p["interval_ms"], 500);
    let end = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while (s.samples(-1).len() < 3 || s.processes(Default::default(), true, None).rows.is_empty())
        && std::time::Instant::now() < end
    {
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let procs = s
        .dispatch(
            "processes",
            &json!({"sort": "memory", "desc": true, "limit": 5}),
        )
        .unwrap();
    let rows = procs["rows"].as_array().unwrap();
    assert!(!rows.is_empty() && rows.len() <= 5);
    assert!(rows[0]["rss"].as_u64() >= rows[rows.len() - 1]["rss"].as_u64());
    s.dispatch("set_processes", &json!({"enabled": false}))
        .unwrap();
    assert_eq!(s.processes(Default::default(), true, None).rows.len(), 0);
    s.dispatch("stop", &json!({})).unwrap();
    let n = s.samples(-1).len();
    assert!(n >= 3);
    let stats = s.dispatch("stats", &json!({})).unwrap();
    assert_eq!(stats[0]["key"], "cpu");
    assert_eq!(stats[0]["count"].as_u64().unwrap() as usize, n);
    let st = s.dispatch("record_stop", &json!({})).unwrap();
    assert_eq!(st["active"], false);
    assert_eq!(st["rows"].as_u64().unwrap() as usize, n);
    let text = std::fs::read_to_string(st["file"].as_str().unwrap()).unwrap();
    assert_eq!(text.lines().count(), n + 1);
    let csv = s.dispatch("export_csv", &json!({})).unwrap();
    assert!(csv.as_str().unwrap().starts_with(CSV_HEADER));
    let out = d.path().join("export.csv");
    s.dispatch("save_csv", &json!({"path": out})).unwrap();
    assert_eq!(
        std::fs::read_to_string(&out).unwrap(),
        csv.as_str().unwrap()
    );
    assert!(Service::new(None).record_start(None, None).is_err());
}

#[test]
fn live_sample_on_this_computer() {
    let mut m = Monitor::new();
    std::thread::sleep(std::time::Duration::from_millis(250));
    let s = m.sample();
    assert!(!s.cores.is_empty());
    assert_eq!(s.cores.len(), s.core_mhz.len());
    assert!((0.0..=100.0).contains(&s.cpu), "{}", s.cpu);
    assert!(s.mem_total > 0 && s.mem_used <= s.mem_total);
    assert!(s.disk_read_bps >= 0.0 && s.net_rx_bps >= 0.0);
    assert!(s.nets.iter().all(|n| n.name != "lo"));
    let sum: f64 = s.disks.iter().map(|d| d.read_bps).sum();
    assert_eq!(sum, s.disk_read_bps);
    match &s.gpu {
        Avail::Available { value } => assert!(!value.is_empty()),
        Avail::Unavailable { code, reason } => assert!(!code.is_empty() && !reason.is_empty()),
    }
    if let Avail::Available { value } = &s.temps {
        assert!(value.iter().all(|t| t.celsius > -50.0 && t.celsius < 150.0));
    }
    if let Avail::Available { value } = &s.cpu_power_w {
        assert!(*value >= 0.0);
    }
}

#[cfg(target_os = "linux")]
#[test]
fn long_process_names_are_not_cut_at_fifteen_characters() {
    let dir = std::env::temp_dir().join(format!("om-names-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let exe = dir.join("openmonitor-long-name-check");
    std::fs::write(&exe, "#!/bin/sh\nsleep 5\n").unwrap();
    std::fs::set_permissions(&exe, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    let mut child = std::process::Command::new(&exe).spawn().unwrap();
    std::thread::sleep(std::time::Duration::from_millis(200));
    let rows = openmonitor_core::procs::ProcMonitor::new().refresh();
    child.kill().ok();
    child.wait().ok();
    std::fs::remove_dir_all(&dir).ok();
    let row = rows
        .iter()
        .find(|r| r.pid == child.id())
        .expect("child listed");
    assert_eq!(row.name, "openmonitor-long-name-check");
}

#[test]
fn history_never_grows_past_its_cap() {
    let mut h = History::new(50);
    for i in 1..=500 {
        h.push(fake(i * 1000, None));
        assert!(h.samples.len() <= 50);
    }
    let full = h.approx_bytes();
    assert!(full >= 50 * std::mem::size_of::<openmonitor_core::Sample>());
    h.set_cap(10);
    let at: Vec<u64> = h.samples.iter().map(|s| s.at_ms).collect();
    assert_eq!(at, (491..=500).map(|i| i * 1000).collect::<Vec<_>>());
    assert!(h.approx_bytes() < full / 2);
    h.push(fake(501_000, None));
    assert_eq!(h.samples.len(), 10);
    assert_eq!(h.samples.front().unwrap().at_ms, 492_000);
    h.set_cap(0);
    assert_eq!(h.cap, 1);
    assert_eq!(h.samples.len(), 1);
}
