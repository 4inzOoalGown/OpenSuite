use openprint_fake::{Auth, Fake, Kind};
use std::io::Read;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let get = |k: &str| {
        args.iter()
            .position(|a| a == k)
            .and_then(|i| args.get(i + 1))
            .cloned()
    };
    let port = |k: &str| get(k).and_then(|v| v.parse::<u16>().ok()).unwrap_or(0);
    let step = get("--step").and_then(|v| v.parse().ok()).unwrap_or(0.05);
    let key = get("--key").unwrap_or_else(|| "SYNTHETIC-KEY".into());
    let password = get("--password").unwrap_or_else(|| "synthetic-pass".into());
    let start = |kind, p, auth| Fake::start(kind, p, auth, step).expect("fake server");
    let m = start(Kind::Moonraker, port("--moonraker"), Auth::None);
    let o = start(
        Kind::OctoPrint,
        port("--octoprint"),
        Auth::ApiKey(key.clone()),
    );
    let p = start(
        Kind::PrusaLink,
        port("--prusalink"),
        Auth::Digest {
            user: "maker".into(),
            password,
        },
    );
    println!(
        "{}",
        serde_json::json!({ "moonraker": m.url, "octoprint": o.url, "prusalink": p.url })
    );
    let mut sink = Vec::new();
    let _ = std::io::stdin().read_to_end(&mut sink);
}
