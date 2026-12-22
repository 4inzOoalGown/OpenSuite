use openfps_core::stats::{
    self, compute, decimate, deltas, fps_per_second, percentile, stutter_flags,
};

fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-3, "{a} != {b}");
}

#[test]
fn nearest_rank_percentiles() {
    let v: Vec<f64> = (1..=10).map(|x| x as f64).collect();
    close(percentile(&v, 50.0), 5.0);
    close(percentile(&v, 90.0), 9.0);
    close(percentile(&v, 95.0), 10.0);
    close(percentile(&v, 99.0), 10.0);
    close(percentile(&v, 0.0), 1.0);
    close(percentile(&[], 50.0), 0.0);
}

#[test]
fn hand_computed_ten_frames() {
    let ft = [10.0, 10.0, 10.0, 10.0, 10.0, 30.0, 10.0, 10.0, 25.0, 10.0];
    let s = compute(&ft);
    assert_eq!(s.frames, 10);
    close(s.duration_ms, 135.0);
    close(s.avg_fps, 10_000.0 / 135.0);
    close(s.ft_avg, 13.5);
    close(s.ft_p50, 10.0);
    close(s.ft_p90, 25.0);
    close(s.ft_p95, 30.0);
    close(s.ft_p99, 30.0);
    close(s.low1_fps, 1000.0 / 30.0);
    close(s.low01_fps, 1000.0 / 30.0);
    close(s.ft_min, 10.0);
    close(s.ft_max, 30.0);
    close(s.ft_stddev, 50.25f64.sqrt());
    assert_eq!(s.stutters, 2);
    close(s.stutter_ms, 55.0);
}

#[test]
fn hand_computed_hundred_frames() {
    let mut ft = vec![8.0f32; 100];
    ft[40] = 20.0;
    ft[80] = 20.0;
    let s = compute(&ft);
    close(s.avg_fps, 100_000.0 / 824.0);
    close(s.ft_p99, 20.0);
    close(s.low1_fps, 50.0);
    close(s.low01_fps, 50.0);
    close(s.ft_p95, 8.0);
    assert_eq!(s.stutters, 2);
    let mut ft = vec![8.0f32; 1000];
    ft[500] = 40.0;
    let s = compute(&ft);
    close(s.ft_p99, 8.0);
    close(s.low1_fps, 125.0);
    close(s.ft_p999, 8.0);
    ft[700] = 40.0;
    let s = compute(&ft);
    close(s.ft_p999, 40.0);
    close(s.low01_fps, 25.0);
}

#[test]
fn stutter_needs_history_and_uses_window() {
    assert_eq!(
        stutter_flags(&[10.0, 50.0, 10.0]),
        vec![false, false, false]
    );
    let mut ft = vec![10.0f32; 40];
    ft.extend([
        20.5, 20.5, 20.5, 20.5, 20.5, 20.5, 20.5, 20.5, 20.5, 20.5, 20.5, 20.5, 20.5, 20.5, 20.5,
        20.5, 41.5,
    ]);
    let f = stutter_flags(&ft);
    assert!(f[40] && f[54]);
    assert!(!f[55]);
    assert!(f[56]);
    assert_eq!(f.iter().filter(|x| **x).count(), 16);
}

#[test]
fn empty_input() {
    let s = compute(&[]);
    assert_eq!(s.frames, 0);
    assert_eq!(s.avg_fps, 0.0);
}

#[test]
fn fps_per_second_bins() {
    let ft = vec![10.0f32; 250];
    let v = fps_per_second(&ft);
    assert_eq!(v.len(), 3);
    close(v[0], 100.0);
    close(v[1], 100.0);
    close(v[2], 100.0);
    let v = fps_per_second(&[400.0, 400.0, 400.0]);
    assert_eq!(v, vec![2.0, 1.0 * 1000.0 / 200.0]);
}

#[test]
fn decimation_keeps_extremes() {
    let mut ft = vec![10.0f32; 100_000];
    ft[54_321] = 99.0;
    ft[7] = 1.0;
    let b = decimate(&ft, 1000);
    assert_eq!(b.len(), 1000);
    assert!(b.iter().any(|(_, hi)| *hi == 99.0));
    assert!(b.iter().any(|(lo, _)| *lo == 1.0));
    assert_eq!(decimate(&ft[..3], 10).len(), 3);
}

#[test]
fn comparison_deltas() {
    let a = compute(&[10.0; 100]);
    let b = compute(&[8.0; 100]);
    let d = deltas(&a, &b);
    let avg = d.iter().find(|x| x.key == "avg_fps").unwrap();
    close(avg.a, 100.0);
    close(avg.b, 125.0);
    close(avg.pct.unwrap(), 25.0);
    assert_eq!(avg.better.as_deref(), Some("b"));
    let ft = d.iter().find(|x| x.key == "ft_avg").unwrap();
    assert_eq!(ft.better.as_deref(), Some("b"));
    let fr = d.iter().find(|x| x.key == "frames").unwrap();
    assert_eq!(fr.better, None);
    let c = stats::percentile_curve(&[10.0, 20.0]);
    assert_eq!(c.first().unwrap().1, 10.0);
    assert_eq!(c.last().unwrap().1, 20.0);
}
