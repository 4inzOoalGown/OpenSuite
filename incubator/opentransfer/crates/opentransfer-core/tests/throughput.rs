mod common;
use common::*;
use serde_json::json;
use std::io::Write;
use std::time::Instant;

#[test]
#[ignore]
fn large_file_throughput_on_loopback() {
    let mib: usize = std::env::var("OT_BENCH_MIB")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1024);
    let a = Dev::new("Alpha");
    let b = Dev::new("Bravo");
    a.receive();
    b.receive();
    pair(&a, &b);
    let f = b.dir.path().join("large.bin");
    let mut block = data(1 << 20, 42);
    let mut w = std::io::BufWriter::new(std::fs::File::create(&f).unwrap());
    for i in 0..mib {
        block[..8].copy_from_slice(&(i as u64).to_le_bytes());
        w.write_all(&block).unwrap();
    }
    w.into_inner().unwrap().sync_all().unwrap();
    let bytes = (mib as u64) << 20;
    let t0 = Instant::now();
    let id = b.call("send", json!({ "fingerprint": a.fp(), "paths": [f] }))["id"]
        .as_str()
        .unwrap()
        .to_string();
    let o = a.offer();
    let hashed = t0.elapsed();
    let t1 = Instant::now();
    a.call("offer_decide", json!({ "id": o["id"], "accept": true }));
    let tb = b.finished(&id);
    let data_phase = t1.elapsed();
    let total = t0.elapsed();
    assert_eq!(tb["status"], "completed", "{tb}");
    let ta = a.last_in(1);
    assert_eq!(ta["files"][0]["received_hash"], tb["files"][0]["hash"]);
    let got = a.down.join("large.bin");
    assert_eq!(std::fs::metadata(&got).unwrap().len(), bytes);
    let tc = Instant::now();
    assert_eq!(hash(&got), tb["files"][0]["hash"].as_str().unwrap());
    let check = tc.elapsed();
    let rate = |d: std::time::Duration| bytes as f64 / (1u64 << 20) as f64 / d.as_secs_f64();
    println!("size: {bytes} bytes ({mib} MiB)");
    println!(
        "sender hashing + offer: {:.3} s ({:.1} MiB/s)",
        hashed.as_secs_f64(),
        rate(hashed)
    );
    println!(
        "transfer after approval: {:.3} s ({:.1} MiB/s)",
        data_phase.as_secs_f64(),
        rate(data_phase)
    );
    println!(
        "total: {:.3} s ({:.1} MiB/s)",
        total.as_secs_f64(),
        rate(total)
    );
    println!(
        "independent re-hash of received file: {:.3} s",
        check.as_secs_f64()
    );
    println!("checksum: {}", tb["files"][0]["hash"].as_str().unwrap());
    std::fs::remove_file(&f).unwrap();
    std::fs::remove_file(&got).unwrap();
}
