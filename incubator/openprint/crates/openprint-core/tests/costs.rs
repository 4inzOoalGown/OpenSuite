mod common;

use base64::Engine;
use common::{SLICED, T};
use openprint_core::cost::{cost, supply, Rates};
use openprint_core::preview::{decode, extract, MAX_IMAGE, SCAN_BYTES};
use openprint_core::{now_ms, store};
use openprint_fake::{Auth, Fake, Kind, SNAPSHOT_PNG};
use serde_json::{json, Value};

const V1: &[u8] = include_bytes!("common/v1.sqlite");

fn near(v: &Value, want: f64) {
    let got = v.as_f64().unwrap_or_else(|| panic!("{v} is not a number"));
    assert!((got - want).abs() < 1e-6, "{got} != {want}");
}

fn thumb(tag: &str, data: &[u8]) -> String {
    let b = base64::engine::general_purpose::STANDARD.encode(data);
    let mut s = format!("; {tag} begin 160x120 {}\n", b.len());
    for l in b.as_bytes().chunks(78) {
        s.push_str(&format!("; {}\n", std::str::from_utf8(l).unwrap()));
    }
    s.push_str(&format!("; {tag} end\n"));
    s
}

fn price_settings(t: &T, currency: &str, kwh: Option<f64>) {
    let mut s = t.ok("settings", json!({}));
    s["currency"] = json!(currency);
    s["kwh_price"] = json!(kwh);
    t.ok("save_settings", json!({ "settings": s }));
}

fn price_printer(t: &T, id: i64, watts: Option<f64>, wear: Option<f64>) {
    let list = t.ok("printers", json!({}));
    let mut p = list
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == id)
        .unwrap()
        .clone();
    p["avg_w"] = json!(watts);
    p["wear_h"] = json!(wear);
    t.ok("save_printer", json!({ "printer": p }));
}

fn spool(t: &T, price: Option<f64>, remaining: f64) -> Value {
    t.ok(
        "save_spool",
        json!({ "spool": { "name": "Galaxy black", "material": "PLA", "colour": "#202020", "diameter": 1.75, "density": 1.24, "total_g": 1000, "remaining_g": remaining, "price": price } }),
    )
}

fn print(t: &T, printer: i64, name: &str, body: &str) -> Value {
    let path = t.gcode(name, body);
    let j = t.ok("queue_add", json!({ "path": path }));
    t.ok(
        "queue_start",
        json!({ "id": j["id"], "printer_id": printer, "bed_clear": true }),
    );
    t.poll_until(printer, "finished", 8);
    t.ok("history", json!({}))[0].clone()
}

#[test]
fn cost_parts_are_added_and_missing_parts_stay_unknown() {
    let full = Rates {
        currency: "CHF".into(),
        price_g: Some(0.025),
        kwh_price: Some(0.3),
        avg_w: Some(120.0),
        wear_h: Some(0.2),
    };
    let c = cost(&full, Some(100.0), Some(7200.0));
    assert!((c.filament.unwrap() - 2.5).abs() < 1e-9);
    assert!((c.energy.unwrap() - 0.072).abs() < 1e-9);
    assert!((c.wear.unwrap() - 0.4).abs() < 1e-9);
    assert!((c.total.unwrap() - 2.972).abs() < 1e-9);
    assert!(c.complete);
    let c = cost(
        &Rates {
            wear_h: None,
            ..full.clone()
        },
        Some(100.0),
        Some(7200.0),
    );
    assert!(c.complete && c.wear.is_none(), "wear is optional");
    let c = cost(&full, None, Some(3600.0));
    assert_eq!((c.filament, c.complete), (None, false));
    assert!(c.total.is_some());
    let c = cost(&full, Some(f64::INFINITY), Some(f64::NAN));
    assert_eq!(
        (c.filament, c.energy, c.wear, c.total),
        (None, None, None, None)
    );
    assert_eq!(
        cost(&Rates::default(), Some(1.0), Some(1.0)).total,
        None,
        "no prices, no cost"
    );
    assert_eq!(supply(Some(10.0), Some(9.0)), Some("short"));
    assert_eq!(supply(Some(10.0), Some(10.5)), Some("tight"));
    assert_eq!(supply(Some(10.0), Some(11.0)), Some("ok"));
    assert_eq!(supply(None, Some(11.0)), None);
    assert_eq!(supply(Some(10.0), None), None);
}

#[test]
fn prints_keep_the_prices_they_were_made_with() {
    let f = Fake::start(Kind::Moonraker, 0, Auth::None, 0.5).unwrap();
    let t = T::new();
    let id = t.add("Voron", "moonraker", &f.url, "none", None, None);
    assert_eq!(t.ok("settings", json!({}))["currency"], "CHF");

    let h = print(&t, id, "free.gcode", SLICED);
    assert_eq!(h["cost"]["total"], Value::Null, "nothing priced yet: {h}");
    assert_eq!(h["cost"]["complete"], false);

    let mut sp = spool(&t, Some(25.0), 1000.0);
    t.ok(
        "load_spool",
        json!({ "printer_id": id, "spool_id": sp["id"] }),
    );
    let h = print(&t, id, "part.gcode", SLICED);
    let g = h["filament_g"].as_f64().unwrap();
    near(&h["cost"]["filament"], g * 0.025);
    assert_eq!(h["cost"]["energy"], Value::Null);
    assert_eq!(h["cost"]["complete"], false);

    price_settings(&t, "chf", Some(0.3));
    price_printer(&t, id, Some(150.0), Some(0.5));
    let old = print(&t, id, "full.gcode", SLICED);
    let hours = old["duration_s"].as_f64().unwrap() / 3600.0;
    assert!(hours > 0.0);
    near(&old["cost"]["energy"], hours * 0.15 * 0.3);
    near(&old["cost"]["wear"], hours * 0.5);
    near(
        &old["cost"]["total"],
        g * 0.025 + hours * 0.15 * 0.3 + hours * 0.5,
    );
    assert_eq!(old["cost"]["complete"], true);
    assert_eq!(old["cost"]["currency"], "CHF");
    assert_eq!(old["material"], "PLA");

    sp["price"] = json!(80.0);
    t.ok("save_spool", json!({ "spool": sp }));
    price_settings(&t, "EUR", Some(9.0));
    price_printer(&t, id, Some(900.0), None);
    let list = t.ok("history", json!({}));
    assert_eq!(list[0], old, "later price changes do not alter old prints");
    let new = print(&t, id, "euro.gcode", SLICED);
    assert_eq!(new["cost"]["currency"], "EUR");
    assert_eq!(new["cost"]["wear"], Value::Null);

    t.ok("delete_spool", json!({ "id": sp["id"] }));
    let s = t.ok("stats", json!({ "period": "30d" }));
    assert_eq!(s["total"]["prints"], 4);
    assert_eq!(s["total"]["success_rate"], 1.0);
    assert_eq!(s["total"]["cost_incomplete"], 2);
    let cur: Vec<&str> = s["total"]["costs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["currency"].as_str().unwrap())
        .collect();
    assert_eq!(cur, ["CHF", "EUR"], "currencies are never added together");

    for (field, bad) in [
        ("currency", json!("FRANC")),
        ("currency", json!("1$x")),
        ("kwh_price", json!(-1)),
    ] {
        let mut s = t.ok("settings", json!({}));
        s[field] = bad;
        let e = t.err("save_settings", json!({ "settings": s }));
        assert_eq!(e.params["field"], field);
    }
    let mut p = t.ok("printers", json!({}))[0].clone();
    p["avg_w"] = json!(-5);
    assert_eq!(
        t.err("save_printer", json!({ "printer": p })).params["field"],
        "avg_w"
    );
}

#[test]
fn estimates_warn_about_a_short_spool_but_do_not_block() {
    let f = Fake::start(Kind::Moonraker, 0, Auth::None, 0.5).unwrap();
    let t = T::new();
    let id = t.add("Voron", "moonraker", &f.url, "none", None, None);
    let path = t.gcode("cube.gcode", SLICED);
    let j = t.ok("queue_add", json!({ "path": path }));
    assert_eq!(t.ok("queue_estimates", json!({})), json!([]), "no printer");
    t.ok("queue_assign", json!({ "id": j["id"], "printer_id": id }));
    let e = t.ok("queue_estimates", json!({}))[0].clone();
    assert_eq!(e["needed_g"], 9.55);
    assert_eq!(
        (&e["supply"], &e["remaining_g"]),
        (&Value::Null, &Value::Null)
    );
    assert_eq!(e["cost"]["total"], Value::Null);

    let sp = spool(&t, Some(20.0), 5.0);
    t.ok(
        "load_spool",
        json!({ "printer_id": id, "spool_id": sp["id"] }),
    );
    price_settings(&t, "CHF", Some(0.25));
    price_printer(&t, id, Some(100.0), None);
    let e = t.ok("estimate", json!({ "job_id": j["id"], "printer_id": id }));
    assert_eq!(e["supply"], "short");
    near(&e["cost"]["filament"], 9.55 * 0.02);
    near(&e["cost"]["energy"], 3723.0 / 3600.0 * 0.1 * 0.25);
    assert_eq!(e["cost"]["complete"], true);
    let r = t.ok("estimate", json!({ "printer_id": id }));
    assert_eq!(
        (&r["needed_g"], &r["supply"], &r["cost"]["total"]),
        (&Value::Null, &Value::Null, &Value::Null)
    );
    let r = t.ok(
        "estimate",
        json!({ "printer_id": id, "filament_mm": 1000.0, "est_time_s": 3600 }),
    );
    assert_eq!(r["supply"], "ok");

    let sent = f.state().log.len();
    t.ok("estimate", json!({ "job_id": j["id"], "printer_id": id }));
    t.ok("stats", json!({ "period": "all" }));
    assert_eq!(f.state().log.len(), sent, "nothing is sent to the printer");
    let e = t.err("queue_start", json!({ "id": j["id"], "printer_id": id }));
    assert_eq!(e.code, "bed_clear_required");
    t.ok(
        "queue_start",
        json!({ "id": j["id"], "printer_id": id, "bed_clear": true }),
    );
}

#[test]
fn thumbnails_are_read_from_the_file_and_kept_for_the_history() {
    let f = Fake::start(Kind::Moonraker, 0, Auth::None, 0.5).unwrap();
    let t = T::new();
    let id = t.add("Voron", "moonraker", &f.url, "none", None, None);
    let body = format!(
        "{}; layer_height = 0.2\n{SLICED}",
        thumb("thumbnail", SNAPSHOT_PNG)
    );
    let path = t.gcode("pic.gcode", &body);
    let c = t.ok("check_file", json!({ "path": path }));
    assert_eq!(c["preview"]["mime"], "image/png");
    assert_eq!(c["preview"]["width"], 160);
    assert_eq!(c["check"]["meta"]["layer_height"], 0.2);
    let h = print(&t, id, "pic.gcode", &body);
    assert_eq!(h["meta"]["layer_height"], 0.2);
    let sha = h["sha256"].clone();
    let j = t.ok("queue", json!({}))[0]["id"].clone();
    t.ok("queue_remove", json!({ "id": j }));
    let p = t.ok("preview", json!({ "sha256": sha }));
    assert_eq!(p["mime"], "image/png", "still there for the history");

    let other = format!("{}G28\n", thumb("thumbnail", SNAPSHOT_PNG));
    let path = t.gcode("gone.gcode", &other);
    let j = t.ok("queue_add", json!({ "path": path }));
    t.ok("queue_remove", json!({ "id": j["id"] }));
    let p = t.ok("preview", json!({ "sha256": j["sha256"] }));
    assert_eq!(p, Value::Null, "removed with the only job that used it");
}

#[test]
fn only_well_formed_small_images_are_accepted() {
    let ok = extract(thumb("thumbnail", SNAPSHOT_PNG).as_bytes()).unwrap();
    assert_eq!((ok.mime, ok.width), ("image/png", 160));
    assert_eq!(
        extract(thumb("thumbnail_JPG", SNAPSHOT_PNG).as_bytes())
            .unwrap()
            .mime,
        "image/png",
        "the type comes from the data, not from the label"
    );
    for bad in [
        b"<svg xmlns='http://www.w3.org/2000/svg' onload='x()'/>".to_vec(),
        b"<!doctype html><script>1</script>".to_vec(),
        b"qoif\0\0\0\x10\0\0\0\x10\x04\0".to_vec(),
        b"GIF89a".to_vec(),
        SNAPSHOT_PNG[..SNAPSHOT_PNG.len() / 2].to_vec(),
        SNAPSHOT_PNG[..8].to_vec(),
        vec![],
    ] {
        assert!(extract(thumb("thumbnail", &bad).as_bytes()).is_none());
    }
    let mut huge = SNAPSHOT_PNG.to_vec();
    huge[16..20].copy_from_slice(&100_000u32.to_be_bytes());
    assert!(decode(&huge).is_none(), "claimed size too large");
    let mut len = SNAPSHOT_PNG.to_vec();
    len[8..12].copy_from_slice(&u32::MAX.to_be_bytes());
    assert!(decode(&len).is_none());

    let mut tail = SNAPSHOT_PNG.to_vec();
    tail.extend_from_slice(b"<script>alert(1)</script>");
    assert!(!decode(&tail).unwrap().data.ends_with(b"</script>"));

    let jpg = [
        &[0xff, 0xd8, 0xff, 0xe0, 0, 4, 1, 2][..],
        &[0xff, 0xc0, 0, 11, 8, 0, 48, 0, 64, 1, 1, 0x11, 0],
        &[0xff, 0xda, 0, 2, 1, 2, 3, 0xff, 0xd9],
    ]
    .concat();
    let j = extract(thumb("thumbnail_JPG", &jpg).as_bytes()).unwrap();
    assert_eq!((j.mime, j.width, j.height), ("image/jpeg", 64, 48));
    for n in 0..jpg.len() {
        let _ = decode(&jpg[..n]);
    }
    for i in 0..SNAPSHOT_PNG.len().min(200) {
        let mut d = SNAPSHOT_PNG.to_vec();
        d[i] ^= 0xff;
        let _ = decode(&d);
    }

    let big = vec![0u8; MAX_IMAGE + 1];
    assert!(extract(thumb("thumbnail", &big).as_bytes()).is_none());
    assert!(
        extract(b"; thumbnail begin 1x1 4\n; !!!!\n; thumbnail end\n").is_none(),
        "not base64"
    );
    assert!(extract(b"; thumbnail begin").is_none());
    let open = thumb("thumbnail", SNAPSHOT_PNG).replace("; thumbnail end\n", "G28\n");
    assert!(extract(open.as_bytes()).is_none(), "block never closed");
    let late = format!(
        "{}{}",
        "G1 X1\n".repeat(SCAN_BYTES / 6 + 1),
        thumb("thumbnail", SNAPSHOT_PNG)
    );
    assert!(extract(late.as_bytes()).is_none(), "only the file start");
}

#[test]
fn a_database_written_by_version_1_opens_and_keeps_its_data() {
    let t = T::new();
    std::fs::create_dir_all(&t.host.data).unwrap();
    std::fs::write(t.host.data.join(store::DB_FILE), V1).unwrap();
    let s = t.ok("settings", json!({}));
    assert_eq!((&s["poll_s"], &s["temp_minutes"]), (&json!(7), &json!(45)));
    assert_eq!(s["notify_failed"], false);
    assert_eq!(
        (&s["currency"], &s["kwh_price"]),
        (&json!("CHF"), &Value::Null)
    );
    let h = t.ok("history", json!({}));
    let by = |f: &str| {
        h.as_array()
            .unwrap()
            .iter()
            .find(|x| x["file"] == f)
            .unwrap()
            .clone()
    };
    assert_eq!(h.as_array().unwrap().len(), 3);
    let cube = by("cube.gcode");
    assert_eq!(cube["cost"], Value::Null, "old prints have no cost");
    assert_eq!(cube["material"], "PLA", "from the spool");
    assert_eq!(cube["meta"]["filament_g"], 9.55);
    assert_eq!(by("hook.gcode")["material"], "PETG", "from the job");
    assert_eq!(by("running.gcode")["state"], "printing");
    let sp = t.ok("spools", json!({}))[0].clone();
    assert_eq!(sp["price"], Value::Null);
    assert!((sp["remaining_g"].as_f64().unwrap() - 992.8418811387957).abs() < 1e-9);
    assert_eq!(t.ok("printers", json!({})).as_array().unwrap().len(), 2);
    assert_eq!(t.ok("queue", json!({})).as_array().unwrap().len(), 4);
    assert_eq!(t.ok("queue_estimates", json!({}))[0]["supply"], "ok");
    let st = t.ok("stats", json!({ "period": "all" }));
    assert_eq!(st["total"]["prints"], 2);
    assert_eq!(st["total"]["success_rate"], 0.5);
    assert_eq!(st["total"]["cost_incomplete"], 2);
    let c = store::open(&t.host.data).unwrap();
    let v: i64 = c
        .pragma_query_value(None, "user_version", |r| r.get(0))
        .unwrap();
    assert_eq!(v, 2);
}

#[test]
fn a_version_1_database_can_be_opened_by_many_at_once() {
    for _ in 0..20 {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(store::DB_FILE), V1).unwrap();
        std::thread::scope(|s| {
            for _ in 0..4 {
                s.spawn(|| store::open(dir.path()).map(|_| ()).unwrap());
            }
        });
    }
}

fn insert(t: &T, printer: (i64, &str), days_ago: i64, state: &str, message: Option<&str>) {
    let c = store::open(&t.host.data).unwrap();
    let ended = now_ms() - days_ago * 86_400_000;
    c.execute(
        "INSERT INTO history (printer_id, printer_name, file, source, started, ended, state, duration_s, filament_g, material, message)
         VALUES (?1, ?2, '=cmd;x.gcode', 'app', ?3, ?4, ?5, 3600, 10, 'PLA', ?6)",
        rusqlite::params![printer.0, printer.1, ended - 3_600_000, ended, state, message],
    )
    .unwrap();
}

#[test]
fn statistics_per_printer_and_period_with_failure_reasons_and_csv() {
    let t = T::new();
    let a = t.add(
        "Voron",
        "moonraker",
        "http://127.0.0.1:9",
        "none",
        None,
        None,
    );
    let c = store::open(&t.host.data).unwrap();
    c.execute("UPDATE printers SET created = created - 200 * 86400000", [])
        .unwrap();
    insert(&t, (a, "Voron"), 1, "finished", None);
    insert(&t, (a, "Voron"), 1, "error", Some("Heater not heating"));
    insert(&t, (a, "Voron"), 2, "error", Some("Heater not heating"));
    insert(&t, (a, "Voron"), 100, "error", None);
    insert(&t, (a, "Old name"), 1000, "finished", None);
    insert(&t, (77, "Sold"), 3, "cancelled", None);
    c.execute(
        "INSERT INTO history (printer_id, printer_name, file, source, started, state) VALUES (?1, 'Voron', 'now', 'app', ?2, 'printing')",
        rusqlite::params![a, now_ms()],
    )
    .unwrap();

    let s = t.ok("stats", json!({ "period": "30d" }));
    assert_eq!(s["unit"], "day");
    assert_eq!(s["buckets"].as_array().unwrap().len(), 30);
    assert_eq!(s["total"]["prints"], 4, "a running print does not count");
    assert_eq!(s["total"]["success_rate"], 0.25);
    assert_eq!(s["printers"].as_array().unwrap().len(), 2);
    let key = format!("id:{a}");
    let s = t.ok("stats", json!({ "period": "30d", "printer": key }));
    assert_eq!(
        (&s["total"]["prints"], &s["total"]["failed"]),
        (&json!(3), &json!(2))
    );
    assert_eq!(
        s["reasons"],
        json!([{ "reason": "Heater not heating", "prints": 2 }])
    );
    let sum: u64 = s["buckets"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["prints"].as_u64().unwrap())
        .sum();
    assert_eq!(sum, 3, "every print is in one bucket");
    let s = t.ok("stats", json!({ "period": "1y", "printer": key }));
    assert_eq!(s["buckets"].as_array().unwrap().len(), 12);
    assert_eq!(s["total"]["prints"], 4);
    assert_eq!(s["reasons"][1]["reason"], Value::Null);
    let s = t.ok("stats", json!({ "period": "all" }));
    assert_eq!(
        (&s["total"]["prints"], &s["unit"]),
        (&json!(6), &json!("month"))
    );
    let sum: u64 = s["buckets"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["prints"].as_u64().unwrap())
        .sum();
    assert_eq!(sum, 6);
    assert_eq!(s["materials"][0]["grams"], 60.0);
    assert_eq!(t.err("stats", json!({ "period": "2w" })).code, "invalid");

    let dir = t.dir.path().join("out");
    std::fs::create_dir(&dir).unwrap();
    let args = json!({ "period": "30d", "folder": dir, "lang": "de" });
    let one = t.ok("stats_export", args.clone());
    assert_eq!(one["rows"], 4);
    let first = std::fs::read(one["path"].as_str().unwrap()).unwrap();
    let two = t.ok("stats_export", args);
    assert_ne!(one["path"], two["path"], "never overwrites");
    assert_eq!(std::fs::read(one["path"].as_str().unwrap()).unwrap(), first);
    let text = String::from_utf8(first).unwrap();
    assert!(text.starts_with("\u{feff}Gestartet;Beendet;"), "{text}");
    assert!(text.contains("\"'=cmd;x.gcode\""), "formula guard: {text}");
    assert!(text.contains("Heater not heating"));
    let e = t.err(
        "stats_export",
        json!({ "period": "30d", "folder": "relative" }),
    );
    assert_eq!(e.code, "not_absolute");
}
