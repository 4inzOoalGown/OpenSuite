use openmonitor_core::{rate, to_csv, Avail, History, Monitor, Sample, Temp, CSV_HEADER};

fn fake(at_ms: u64, temps: Option<Vec<f32>>) -> Sample {
    Sample {
        at_ms,
        cpu: 12.345,
        cores: vec![10.0, 14.7],
        mem_used: 4 << 30,
        mem_total: 16 << 30,
        swap_used: 0,
        swap_total: 0,
        disk_read_bps: 1024.4,
        disk_write_bps: 0.0,
        net_rx_bps: 2048.0,
        net_tx_bps: 512.6,
        temps: match temps {
            Some(v) => Avail::Available {
                value: v
                    .into_iter()
                    .enumerate()
                    .map(|(i, c)| Temp {
                        label: format!("t{i}"),
                        celsius: c,
                    })
                    .collect(),
            },
            None => Avail::Unavailable {
                reason: "none".into(),
            },
        },
        gpu: Avail::Unavailable { reason: "x".into() },
        self_cpu: 0.25,
        self_rss: 1,
        sample_ms: 1.0,
    }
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
fn live_sample_on_this_computer() {
    let mut m = Monitor::new();
    std::thread::sleep(std::time::Duration::from_millis(250));
    let s = m.sample();
    assert!(!s.cores.is_empty());
    assert!((0.0..=100.0).contains(&s.cpu), "{}", s.cpu);
    assert!(s.mem_total > 0 && s.mem_used <= s.mem_total);
    assert!(s.disk_read_bps >= 0.0 && s.net_rx_bps >= 0.0);
    assert!(matches!(s.gpu, Avail::Unavailable { .. }));
    if let Avail::Available { value } = &s.temps {
        assert!(value.iter().all(|t| t.celsius > -50.0 && t.celsius < 150.0));
    }
}
