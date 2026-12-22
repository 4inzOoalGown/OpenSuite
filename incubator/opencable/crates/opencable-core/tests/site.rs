use opencable_core::analysis::analyse;
use opencable_core::drums;
use opencable_core::labels;
use opencable_core::model::*;
use opencable_core::service::Host;
use opencable_core::{store, xlsx};
use serde_json::{json, Value};
use std::io::Read;
use std::path::PathBuf;

fn host() -> (tempfile::TempDir, Host) {
    let d = tempfile::tempdir().unwrap();
    let h = Host::new(d.path().join("data"));
    (d, h)
}

fn ok(h: &Host, cmd: &str, args: Value) -> Value {
    h.run(cmd, &args).unwrap_or_else(|e| panic!("{cmd}: {e:?}"))
}

fn code(h: &Host, cmd: &str, args: Value) -> String {
    h.run(cmd, &args).unwrap_err().code.to_string()
}

fn sample() -> (tempfile::TempDir, Host) {
    let (d, h) = host();
    ok(&h, "new", json!({ "sample": true }));
    (d, h)
}

fn cable(h: &Host, id: &str) -> Cable {
    h.project().cable(id).unwrap().clone()
}

fn old_file() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/project-v1.json")
}

fn contains(new: &Value, old: &Value, path: &str) {
    match (new, old) {
        (Value::Object(n), Value::Object(o)) => {
            for (k, v) in o {
                let here = format!("{path}.{k}");
                contains(n.get(k).unwrap_or_else(|| panic!("{here} lost")), v, &here);
            }
        }
        (Value::Array(n), Value::Array(o)) => {
            assert_eq!(n.len(), o.len(), "{path}");
            for (i, (n, o)) in n.iter().zip(o).enumerate() {
                contains(n, o, &format!("{path}[{i}]"));
            }
        }
        _ => assert_eq!(new, old, "{path}"),
    }
}

fn read(p: &std::path::Path) -> Value {
    serde_json::from_slice(&std::fs::read(p).unwrap()).unwrap()
}

struct Drawn {
    texts: Vec<String>,
    codes: Vec<(f64, f64, String)>,
}

fn unescape(raw: &[u8]) -> (String, usize) {
    let (mut out, mut i) = (String::new(), 0);
    while raw[i] != b')' {
        if raw[i] != b'\\' {
            out.push(raw[i] as char);
            i += 1;
        } else if raw[i + 1].is_ascii_digit() {
            let v = std::str::from_utf8(&raw[i + 1..i + 4]).unwrap();
            out.push(u8::from_str_radix(v, 8).unwrap() as char);
            i += 4;
        } else {
            out.push(raw[i + 1] as char);
            i += 2;
        }
    }
    (out, i)
}

fn decode_qr(rects: &[[i64; 3]]) -> String {
    let size = rects.iter().map(|r| r[0] + r[2]).max().unwrap();
    let px = 4;
    let side = ((size + 8) * px) as usize;
    let mut img = rqrr::PreparedImage::prepare_from_greyscale(side, side, |x, y| {
        let mx = x as i64 / px - 4;
        let my = size - 1 - (y as i64 / px - 4);
        let dark = rects
            .iter()
            .any(|r| r[1] == my && mx >= r[0] && mx < r[0] + r[2]);
        if dark {
            0
        } else {
            255
        }
    });
    let grids = img.detect_grids();
    assert_eq!(grids.len(), 1, "one code");
    grids[0].decode().unwrap().1
}

fn pages(pdf: &[u8]) -> Vec<Drawn> {
    assert!(pdf.starts_with(b"%PDF-1.4") && pdf.ends_with(b"%%EOF\n"));
    let find = |from: usize, what: &[u8]| {
        pdf[from..]
            .windows(what.len())
            .position(|w| w == what)
            .map(|i| i + from)
    };
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(i) = find(at, b"/FlateDecode >>\nstream\n") {
        let from = i + b"/FlateDecode >>\nstream\n".len();
        let end = find(from, b"\nendstream\nendobj").unwrap();
        let mut body = Vec::new();
        flate2::read::ZlibDecoder::new(&pdf[from..end])
            .read_to_end(&mut body)
            .unwrap();
        let mut page = Drawn {
            texts: vec![],
            codes: vec![],
        };
        let mut open: Option<(f64, f64, Vec<[i64; 3]>)> = None;
        for line in body.split(|&b| b == b'\n') {
            let text = String::from_utf8_lossy(line);
            if let Some(i) = text.find(" Td (") {
                page.texts.push(unescape(&line[i + 5..]).0);
            } else if text.ends_with(" cm") {
                let v: Vec<&str> = text.split(' ').collect();
                open = Some((v[5].parse().unwrap(), v[6].parse().unwrap(), vec![]));
            } else if let Some((_, _, l)) = open.as_mut().filter(|_| text.ends_with(" 1 re")) {
                let v: Vec<i64> = text
                    .split(' ')
                    .take(3)
                    .map(|x| x.parse().unwrap())
                    .collect();
                l.push([v[0], v[1], v[2]]);
            } else if text == "Q" {
                let (x, y, l) = open.take().unwrap();
                page.codes.push((x, y, decode_qr(&l)));
            }
        }
        out.push(page);
        at = end;
    }
    out
}

#[test]
fn file_of_the_previous_version_opens_and_keeps_everything() {
    let (d, h) = host();
    let old = read(&old_file());
    assert_eq!(old["version"], 1);
    ok(&h, "open", json!({ "path": old_file() }));
    let f = d.path().join("again.json");
    ok(&h, "save", json!({ "path": f }));
    assert_eq!(read(&f), old, "saving without changes changes nothing");

    let steps = ok(&h, "progress", json!({}));
    assert_eq!(steps["total"]["done"], json!([3, 1, 1, 0]));
    let plan = ok(&h, "drum_plan", json!({}));
    let own = &plan["drums"][0];
    assert_eq!(
        (&own["drum"], &own["known"]),
        (&json!("D-01"), &json!(false))
    );
    assert_eq!(own["cuts"].as_array().unwrap().len(), 2);

    ok(
        &h,
        "set_step",
        json!({ "ids": ["W3"], "step": "tested", "done": true, "date": "2026-12-22", "by": "Muster" }),
    );
    ok(
        &h,
        "upsert_drum",
        json!({ "drum": { "name": "NYM", "type_id": "T2", "length_m": 100, "count": 2 } }),
    );
    ok(&h, "assign_drums", json!({}));
    ok(&h, "save", json!({ "path": f }));
    let new = read(&f);
    assert_eq!(new["version"], 2, "older programs refuse the new data");
    let mut expect = old.clone();
    expect["version"] = json!(2);
    expect["next_id"] = new["next_id"].clone();
    for (i, c) in expect["cables"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .enumerate()
    {
        if c["drum"] == "" {
            c["drum"] = new["cables"][i]["drum"].clone();
        }
    }
    contains(&new, &expect, "");
    assert_eq!(store::load(&f).unwrap(), h.project());

    ok(&h, "assign_drums", json!({ "clear": true }));
    let id = h.project().drums[0].id.clone();
    ok(&h, "delete_drum", json!({ "id": id }));
    ok(
        &h,
        "set_step",
        json!({ "ids": ["W3"], "step": "tested", "done": false }),
    );
    ok(&h, "save", json!({ "path": f }));
    let mut back = read(&f);
    back["next_id"] = old["next_id"].clone();
    assert_eq!(back, old, "without new data it is the old format again");
}

#[test]
fn damaged_drums_are_refused() {
    let base = || read(&old_file());
    for (drums, want) in [
        (
            json!([{ "id": "D1", "name": "A", "type_id": "T1", "length_m": 10, "count": 4000000000u32 }]),
            "too_many_drums",
        ),
        (
            json!([{ "id": "D1", "name": "A", "type_id": "T1", "length_m": -1, "count": 1 }]),
            "not_positive",
        ),
        (
            json!([{ "id": "D1", "name": "A", "type_id": "T1", "length_m": 1e300, "count": 1 }]),
            "length_max",
        ),
        (
            json!([{ "id": "D1", "name": "A", "type_id": "T1", "length_m": 1, "count": 0 }]),
            "invalid",
        ),
        (
            json!([{ "id": "D1", "name": "A", "type_id": "T1", "length_m": 1, "count": 2 }, { "id": "D2", "name": "a-2", "type_id": "T1", "length_m": 1, "count": 1 }]),
            "duplicate_drum",
        ),
        (
            json!([{ "id": "W1", "name": "A", "type_id": "T1", "length_m": 1, "count": 1 }]),
            "duplicate_id",
        ),
    ] {
        let mut v = base();
        v["version"] = json!(2);
        v["drums"] = drums;
        let e = store::parse(&serde_json::to_vec(&v).unwrap()).unwrap_err();
        assert_eq!(e.code, want);
    }
}

fn add_drum(h: &Host, name: &str, ty: &str, len: f64, count: u32) -> String {
    ok(
        h,
        "upsert_drum",
        json!({ "drum": { "name": name, "type_id": ty, "length_m": len, "count": count } }),
    )["result"]
        .as_str()
        .unwrap()
        .to_string()
}

#[test]
fn drums_are_filled_and_fixed_cables_stay() {
    let (_d, h) = sample();
    let lengths = |ty: &str| -> Vec<(String, f64)> {
        let p = h.project();
        let a = analyse(&p);
        p.cables
            .iter()
            .zip(a.routes)
            .filter(|(c, _)| c.type_id == ty)
            .map(|(c, r)| (c.id.clone(), r.length_m))
            .collect()
    };
    let t2 = lengths("T2");
    let total: f64 = t2.iter().map(|x| x.1).sum();
    let plan = ok(&h, "drum_plan", json!({}));
    let order = |plan: &Value| {
        plan["order"]
            .as_array()
            .unwrap()
            .iter()
            .find(|o| o["type_id"] == "T2")
            .cloned()
    };
    let o = order(&plan).unwrap();
    assert_eq!(o["cables"], t2.len());
    assert!((o["length_m"].as_f64().unwrap() - total).abs() < 0.01);
    assert_eq!(o["drum_length_m"], Value::Null);
    assert_eq!(plan["unrouted"], 1);

    let longest = t2.iter().map(|x| x.1).fold(0.0, f64::max);
    add_drum(&h, "B", "T2", (longest * 2.0).ceil(), 2);
    let fixed = t2[0].0.clone();
    ok(
        &h,
        "set_cable_field",
        json!({ "ids": [fixed], "field": "drum", "value": "b-2" }),
    );
    let r = ok(&h, "assign_drums", json!({}));
    assert!(r["result"]["assigned"].as_u64().unwrap() >= 2, "{r}");
    assert_eq!(cable(&h, &fixed).drum, "b-2");
    assert!(!cable(&h, &fixed).drum_auto);
    let plan = ok(&h, "drum_plan", json!({}));
    assert_eq!(plan["pending"], 0);
    for d in plan["drums"].as_array().unwrap() {
        assert_eq!(d["over"], false, "{d}");
        assert!(d["rest_m"].as_f64().unwrap() >= 0.0);
    }
    let o = order(&plan).unwrap();
    let on: usize = plan["drums"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["cuts"].as_array().unwrap().len())
        .sum();
    assert_eq!(on + o["cables"].as_u64().unwrap() as usize, t2.len());
    assert!(o["drums"].as_u64().unwrap() >= 1);
    assert_eq!(o["too_long"], 0);

    let p = h.project();
    let auto = p.cables.iter().find(|c| c.drum_auto).unwrap().clone();
    ok(
        &h,
        "set_cable_field",
        json!({ "ids": [auto.id], "field": "extra_reserve_m", "value": 5000 }),
    );
    let plan = ok(&h, "drum_plan", json!({}));
    assert!(plan["pending"].as_u64().unwrap() > 0, "assignment is stale");
    assert!(plan["drums"]
        .as_array()
        .unwrap()
        .iter()
        .any(|d| d["over"] == true));
    ok(&h, "assign_drums", json!({}));
    assert_eq!(cable(&h, &auto.id).drum, "");
    let plan = ok(&h, "drum_plan", json!({}));
    assert!(plan["drums"]
        .as_array()
        .unwrap()
        .iter()
        .all(|d| d["over"] == false));
    assert_eq!(order(&plan).unwrap()["too_long"], 1);

    let auto = h
        .project()
        .cables
        .iter()
        .find(|c| c.drum_auto)
        .unwrap()
        .clone();
    ok(
        &h,
        "set_cable_field",
        json!({ "ids": [auto.id], "field": "status", "value": "pulled" }),
    );
    assert_eq!(ok(&h, "drum_plan", json!({}))["pending"], 0);
    ok(&h, "assign_drums", json!({ "clear": true }));
    assert_eq!(
        cable(&h, &auto.id).drum,
        auto.drum,
        "pulled cables keep their drum"
    );
    assert_eq!(cable(&h, &fixed).drum, "b-2");
    assert!(h.project().cables.iter().filter(|c| c.drum_auto).count() <= 1);
}

#[test]
fn renaming_and_deleting_drums() {
    let (_d, h) = sample();
    let id = add_drum(&h, "D", "T2", 500.0, 1);
    ok(&h, "assign_drums", json!({}));
    let on = |label: &str| {
        h.project()
            .cables
            .iter()
            .filter(|c| c.drum == label)
            .count()
    };
    let n = on("D");
    assert!(n > 5);
    ok(
        &h,
        "upsert_drum",
        json!({ "drum": { "id": id, "name": "E", "type_id": "T2", "length_m": 500, "count": 2 } }),
    );
    assert_eq!((on("D"), on("E-1")), (0, n));
    let first = h
        .project()
        .cables
        .iter()
        .find(|c| c.drum_auto)
        .unwrap()
        .id
        .clone();
    ok(&h, "fix_drum", json!({ "ids": [first], "fixed": true }));
    assert_eq!(code(&h, "delete_drum", json!({ "id": id })), "drum_in_use");
    ok(&h, "fix_drum", json!({ "ids": [first], "fixed": false }));
    ok(&h, "delete_drum", json!({ "id": id }));
    assert_eq!(on("E-1") + on("E-2"), 0);
    assert_eq!(
        code(
            &h,
            "upsert_drum",
            json!({ "drum": { "name": "X", "type_id": "T99", "length_m": 5, "count": 1 } })
        ),
        "not_found"
    );
    add_drum(&h, "X", "T2", 5.0, 1);
    assert_eq!(
        code(
            &h,
            "upsert_drum",
            json!({ "drum": { "name": "x", "type_id": "T2", "length_m": 5, "count": 1 } })
        ),
        "duplicate_drum"
    );
    let r = ok(&h, "duplicate_cable", json!({ "id": first }));
    assert!(!cable(&h, r["result"]["id"].as_str().unwrap()).drum_auto);
}

#[test]
fn assignment_equals_a_plain_best_fit_decreasing_and_never_overfills() {
    let mut seed = 42u64;
    let mut below = |n: u64| {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (seed >> 33) % n
    };
    for round in 0..40 {
        let mut p = opencable_core::sample::synthetic(60 + round * 5, 40, round as u64 + 1);
        for (i, ty) in ["T1", "T2", "T3", "T4", "T5", "T6", "T7", "T8"]
            .iter()
            .enumerate()
        {
            p.drums.push(Drum {
                id: format!("X{i}"),
                name: format!("D{i}"),
                type_id: ty.to_string(),
                length_m: 20.0 + below(200) as f64 + below(1000) as f64 / 1000.0,
                count: 1 + below(4) as u32,
            });
        }
        let a = opencable_core::analysis::route_all(&mut p).0;
        for c in p.cables.iter_mut() {
            if below(10) == 0 {
                c.drum = format!("D{}", below(8));
            }
        }
        let before = p.clone();
        drums::assign(&mut p, &a);
        let mm = |v: f64| (v * 1000.0).round() as i64;
        let mut units: Vec<(String, String, i64)> = p
            .drums
            .iter()
            .flat_map(|d| {
                d.labels()
                    .into_iter()
                    .map(move |l| (l, d.type_id.clone(), mm(d.length_m)))
            })
            .collect();
        let mut open = Vec::new();
        for (i, c) in before.cables.iter().enumerate() {
            if a.routes[i].state != opencable_core::analysis::RouteState::Routed {
                continue;
            }
            if c.drum.is_empty() {
                open.push(i);
            } else {
                assert_eq!(p.cables[i].drum, c.drum, "manual assignment stays");
                if let Some(u) = units.iter_mut().find(|u| u.0 == c.drum) {
                    u.2 -= mm(a.routes[i].length_m);
                }
            }
        }
        open.sort_by(|&x, &y| {
            mm(a.routes[y].length_m)
                .cmp(&mm(a.routes[x].length_m))
                .then_with(|| {
                    opencable_core::analysis::natural_cmp(&p.cables[x].tag, &p.cables[y].tag)
                })
        });
        for i in open {
            let need = mm(a.routes[i].length_m);
            let best = units
                .iter_mut()
                .filter(|u| u.1 == p.cables[i].type_id && u.2 >= need)
                .min_by_key(|u| u.2);
            match best {
                Some(u) => {
                    assert_eq!(p.cables[i].drum, u.0);
                    u.2 -= need;
                }
                None => assert_eq!(p.cables[i].drum, ""),
            }
        }
        for d in drums::plan(&p, &a).drums {
            let manual: f64 = d
                .cuts
                .iter()
                .filter(|c| c.fixed)
                .filter_map(|c| c.length_m)
                .sum();
            if d.over {
                assert!(manual > d.length_m.unwrap() && d.cuts.iter().all(|c| c.fixed));
            }
        }
    }
}

#[test]
fn cutting_list_exports() {
    let (d, h) = sample();
    add_drum(&h, "Ring Öl", "T2", 100.0, 3);
    ok(&h, "assign_drums", json!({}));
    let export = |kind: &str, lang: &str| {
        let f = d.path().join(kind);
        let r = ok(
            &h,
            "export",
            json!({ "kind": kind, "path": f, "lang": lang, "delimiter": ";" }),
        );
        (std::fs::read(&f).unwrap(), r)
    };
    let text = String::from_utf8(export("csv_cutting", "de").0).unwrap();
    assert!(
        text.starts_with("\u{feff}Trommel;Nr.;Kennzeichen;"),
        "{text}"
    );
    assert!(text.contains("Ring Öl-1;1;"), "{text}");
    let x = xlsx::read(&export("xlsx_cutting", "de").0).unwrap();
    assert_eq!(
        x.iter().map(|s| s.0.as_str()).collect::<Vec<_>>(),
        ["Zuschnittliste", "Trommeln", "Zu bestellen"]
    );
    assert_eq!(x[0].1.len(), 1 + 48);
    assert_eq!(x[1].1.len(), 1 + 3);
    let all = xlsx::read(&export("xlsx", "en").0).unwrap();
    assert_eq!(all.len(), 8);
    let pdf = pages(&export("pdf_cutting", "de").0);
    let texts: Vec<&str> = pdf
        .iter()
        .flat_map(|p| p.texts.iter().map(String::as_str))
        .collect();
    let joined = texts.join("|");
    assert!(joined.contains("Best Fit Decreasing"), "{joined}");
    assert!(
        joined.contains("kann weniger Trommeln brauchen"),
        "{joined}"
    );
    assert!(joined.contains("Trommel Ring Öl-1"), "{joined}");
    for c in h.project().cables {
        assert!(texts.contains(&c.tag.as_str()), "{} is in the PDF", c.tag);
    }
    assert!(!joined.to_lowercase().contains("optimal"));
}

#[test]
fn steps_and_status_stay_in_line() {
    let (_d, h) = sample();
    let set = |step: &str, done: bool, date: &str| {
        ok(
            &h,
            "set_step",
            json!({ "ids": ["W1"], "step": step, "done": done, "date": date, "by": "A. Muster" }),
        )
    };
    let status = |v: &str| {
        ok(
            &h,
            "set_cable_field",
            json!({ "ids": ["W1"], "field": "status", "value": v }),
        )
    };
    let done = || cable(&h, "W1").steps().map(|s| s.map(|d| d.date));
    assert_eq!(
        code(&h, "set_actual", json!({ "id": "W1", "length_m": 10 })),
        "not_pulled"
    );

    set("end_a", true, "2026-12-01");
    assert_eq!(cable(&h, "W1").status, Status::Pulled);
    assert_eq!(
        done(),
        [Some("".into()), Some("2026-12-01".into()), None, None]
    );
    let tag = cable(&h, "W1").tag;
    let route = cable(&h, "W1").route;
    set("pulled", true, "2026-11-30");
    set("end_b", true, "2026-12-02");
    assert_eq!(cable(&h, "W1").status, Status::Connected);
    ok(&h, "set_actual", json!({ "id": "W1", "length_m": 21.5 }));
    set("tested", true, "2026-12-03");
    let p = ok(&h, "progress", json!({}));
    assert_eq!(p["total"]["done"], json!([1, 1, 1, 1]));
    assert_eq!(p["total"]["finished"], 1);
    let row = p["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["cable"] == "W1")
        .unwrap();
    let diff = 21.5 - row["planned_m"].as_f64().unwrap();
    assert!((row["diff_m"].as_f64().unwrap() - diff).abs() < 1e-6);
    assert_eq!(
        p["systems"]
            .as_array()
            .unwrap()
            .iter()
            .map(|g| g["cables"].as_u64().unwrap())
            .sum::<u64>(),
        48
    );
    assert_eq!(
        p["categories"]
            .as_array()
            .unwrap()
            .iter()
            .map(|g| g["cables"].as_u64().unwrap())
            .sum::<u64>(),
        48
    );

    let mut whole = serde_json::to_value(cable(&h, "W1")).unwrap();
    whole["notes"] = json!("x");
    whole.as_object_mut().unwrap().remove("install");
    ok(&h, "upsert_cable", json!({ "cable": whole }));
    assert_eq!(
        done()[3],
        Some("2026-12-03".into()),
        "an edit keeps the steps"
    );

    ok(
        &h,
        "set_settings",
        json!({ "settings": { "numbering": { "pattern": "Z{n}", "start": 1 } } }),
    );
    ok(&h, "renumber", json!({}));
    assert_eq!(cable(&h, "W1").tag, tag);
    assert_eq!(cable(&h, "W1").route, route);
    assert!(cable(&h, "W2").tag.starts_with('Z'));

    set("end_a", false, "");
    assert_eq!(cable(&h, "W1").status, Status::Pulled);
    assert_eq!(
        done(),
        [
            Some("2026-11-30".into()),
            None,
            Some("2026-12-02".into()),
            Some("2026-12-03".into())
        ]
    );
    status("connected");
    assert_eq!(done()[1], Some("".into()));
    assert_eq!(done()[2], Some("2026-12-02".into()));
    status("pulled");
    assert_eq!(done()[1..3], [None, None]);
    assert_eq!(cable(&h, "W1").actual_m(), Some(21.5));
    status("planned");
    assert_eq!(cable(&h, "W1").install, None);
    ok(&h, "undo", json!({}));
    assert_eq!(cable(&h, "W1").actual_m(), Some(21.5));
    status("connected");
    status("planned");
    status("connected");
    assert_eq!(
        cable(&h, "W1").install,
        None,
        "the status alone needs no new data"
    );

    for (date, by, want) in [
        ("2026-02-30", "", "invalid"),
        ("01.02.2026", "", "invalid"),
        ("", &"x".repeat(81) as &str, "too_long"),
        ("", "a\u{7}", "control_chars"),
    ] {
        assert_eq!(
            code(
                &h,
                "set_step",
                json!({ "ids": ["W1"], "step": "pulled", "done": true, "date": date, "by": by })
            ),
            want
        );
    }
    for v in [0.0, -1.0, 1e9] {
        assert!(h
            .run("set_actual", &json!({ "id": "W1", "length_m": v }))
            .is_err());
    }
}

#[test]
fn measured_length_counts_on_the_drum_and_steps_do_not_reroute() {
    let (_d, h) = sample();
    add_drum(&h, "D", "T2", 200.0, 1);
    let p = h.project();
    let id = p
        .cables
        .iter()
        .find(|c| c.type_id == "T2")
        .unwrap()
        .id
        .clone();
    ok(
        &h,
        "set_cable_field",
        json!({ "ids": [id], "field": "drum", "value": "D" }),
    );
    ok(
        &h,
        "set_step",
        json!({ "ids": [id], "step": "pulled", "done": true }),
    );
    let ms = ok(&h, "snapshot", json!({}))["analysis"]["ms"].clone();
    ok(&h, "set_actual", json!({ "id": id, "length_m": 77.25 }));
    let d = ok(&h, "drum_plan", json!({}))["drums"][0].clone();
    assert_eq!(d["used_m"], 77.25);
    assert_eq!(d["cuts"][0]["measured"], true);
    ok(
        &h,
        "set_step",
        json!({ "ids": [id], "step": "end_a", "done": true }),
    );
    let s = ok(&h, "snapshot", json!({}));
    assert_eq!(s["analysis"]["ms"], ms, "routing was not needed");
    let mut fresh = h.project();
    let a = opencable_core::analysis::route_all(&mut fresh).0;
    assert_eq!(fresh, h.project());
    assert_eq!(
        s["analysis"]["routes"],
        serde_json::to_value(a.routes).unwrap()
    );
}

#[test]
fn labels_carry_a_readable_code_on_the_right_place() {
    let (d, h) = sample();
    let mut c = serde_json::to_value(cable(&h, "W1")).unwrap();
    c["tag"] = json!("=HV01+Ä(é)\\Ω/1");
    ok(&h, "upsert_cable", json!({ "cable": c }));
    let f = d.path().join("l.pdf");
    let sheet = json!({ "cols": 4, "rows": 8, "start": 3, "gap_x_mm": 2, "left_mm": 10 });
    let r = ok(
        &h,
        "export",
        json!({ "kind": "pdf_labels", "path": f, "lang": "de", "sheet": sheet }),
    );
    assert_eq!(
        r["replaced"], 2,
        "the sign outside the font is reported for both ends"
    );
    let pdf = pages(&std::fs::read(&f).unwrap());
    assert_eq!(pdf.len(), (96 + 2usize).div_ceil(32));
    assert_eq!(pdf[0].codes.len(), 30);
    let codes: Vec<String> = pdf
        .iter()
        .flat_map(|p| p.codes.iter().map(|c| c.2.clone()))
        .collect();
    let mut tags: Vec<String> = h.project().cables.iter().map(|c| c.tag.clone()).collect();
    tags.sort_by(|a, b| opencable_core::analysis::natural_cmp(a, b));
    let want: Vec<String> = tags.iter().flat_map(|t| [t.clone(), t.clone()]).collect();
    assert_eq!(codes, want);
    assert!(pdf[0].texts.iter().any(|t| t.starts_with("Von: =")));

    let mm = 72.0 / 25.4;
    let cell = (210.0 - 10.0 - 6.0 - 3.0 * 2.0) / 4.0;
    let (x, y, _) = &pdf[0].codes[0];
    let left = (10.0 + 2.0 * (cell + 2.0)) * mm;
    assert!(*x > left && *x < left + cell * mm, "third column: {x}");
    assert!(*y > (297.0 - 12.0 - 34.2) * mm, "first row: {y}");

    let p = ok(&h, "labels", json!({ "sheet": sheet, "lang": "de" }));
    assert_eq!(
        (p["labels"].as_u64(), p["pages"].as_u64()),
        (Some(96), Some(4))
    );
    assert_eq!(p["first"].as_array().unwrap().len(), 30);
}

#[test]
fn label_order_filter_csv_and_limits() {
    let (d, h) = sample();
    let p = h.project();
    let walk = labels::build(
        &p,
        &labels::Sheet {
            order: labels::LabelOrder::Walk,
            ..Default::default()
        },
    );
    assert_eq!(walk.len(), 96);
    let mut places: Vec<&str> = walk.iter().map(|l| l.at.as_str()).collect();
    places.dedup();
    let used: std::collections::HashSet<&str> = places.iter().copied().collect();
    assert_eq!(places.len(), used.len(), "each place is visited once");
    let f = d.path().join("l.csv");
    let csv = |exact: bool| {
        ok(
            &h,
            "export",
            json!({ "kind": "csv_labels", "path": f, "lang": "en", "exact": exact, "sheet": { "system": "F", "order": "walk" } }),
        );
        std::fs::read_to_string(&f).unwrap()
    };
    let safe = csv(false);
    assert_eq!(safe.lines().count(), 11);
    assert!(safe.contains(",'=FD01,"), "{safe}");
    assert!(csv(true).contains(",=FD01,"));
    for (sheet, want) in [
        (json!({ "cols": 0 }), "invalid"),
        (json!({ "cols": 40 }), "labels_too_small"),
        (json!({ "start": 31 }), "invalid"),
        (
            json!({ "rows": 4000000000u32, "cols": 4000000000u32 }),
            "invalid",
        ),
        (json!({ "left_mm": -1 }), "invalid"),
        (json!({ "page_width_mm": 1e12 }), "invalid"),
        (json!({ "system": "nope" }), "no_labels"),
    ] {
        assert_eq!(
            code(
                &h,
                "export",
                json!({ "kind": "pdf_labels", "path": f, "sheet": sheet })
            ),
            want
        );
    }
    for (w, hgt) in [(12.0f64, 5.0), (30.0, 9.0), (100.0, 5.0), (60.0, 200.0)] {
        let s = json!({ "page_width_mm": w.max(20.0) , "page_height_mm": hgt * 5.0, "cols": 1, "rows": 5, "top_mm": 0, "bottom_mm": 0, "left_mm": 0, "right_mm": w.max(20.0) - w, "qr": true });
        ok(
            &h,
            "export",
            json!({ "kind": "pdf_labels", "path": f, "sheet": s }),
        );
        let pages = pages(&std::fs::read(&f).unwrap());
        assert_eq!(pages.iter().map(|p| p.codes.len()).sum::<usize>(), 96);
    }
}
