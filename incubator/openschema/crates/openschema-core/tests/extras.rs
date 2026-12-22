use openschema_core::analysis::analyze;
use openschema_core::blocks::{self, Block, Selection};
use openschema_core::model::*;
use openschema_core::render::Item;
use openschema_core::sample::{blank, demo};
use openschema_core::{dxf, examples, pdf, render, revisions, service, store};
use serde_json::{json, Value};
use std::collections::{BTreeSet, HashSet};
use std::path::Path;

fn old_file() -> String {
    include_str!("fixtures/sample-v1.oschema").replace("\r\n", "\n")
}

fn all_of(p: &Page) -> Selection {
    Selection {
        symbols: p.symbols.iter().map(|s| s.id.clone()).collect(),
        wires: p.wires.iter().map(|s| s.id.clone()).collect(),
        graphics: p.graphics.iter().map(|s| s.id().into()).collect(),
    }
}

fn codes(p: &Project) -> Vec<(&'static str, &'static str)> {
    analyze(p)
        .issues
        .iter()
        .map(|i| (i.severity, i.code))
        .collect()
}

fn text(x: f64, y: f64, s: &str, rot: i32) -> Graphic {
    Graphic::Text {
        id: format!("g{x}"),
        x,
        y,
        text: s.into(),
        size: 3.5,
        rot,
    }
}

fn frame(id: &str, title: &str) -> Graphic {
    Graphic::Frame {
        id: id.into(),
        x: 50.0,
        y: 40.0,
        w: 60.0,
        h: 80.0,
        title: title.into(),
    }
}

fn unique_ids(p: &Project) {
    let mut ids: Vec<&str> = vec![];
    for pg in &p.pages {
        ids.extend(pg.symbols.iter().map(|s| s.id.as_str()));
        ids.extend(pg.wires.iter().map(|s| s.id.as_str()));
        ids.extend(pg.graphics.iter().map(|s| s.id()));
    }
    ids.extend(p.devices.iter().map(|s| s.id.as_str()));
    ids.extend(p.cables.iter().map(|s| s.id.as_str()));
    assert_eq!(ids.iter().collect::<HashSet<_>>().len(), ids.len());
}

#[test]
fn files_of_the_previous_version_open_and_save_unchanged() {
    let old = old_file();
    let p = store::parse(old.as_bytes()).unwrap();
    assert_eq!(p, demo());
    assert_eq!(String::from_utf8(store::to_bytes(&p)).unwrap(), old);
    let dir = tempfile::tempdir().unwrap();
    let f = dir.path().join("old.oschema");
    std::fs::write(&f, &old).unwrap();
    let mut p = store::load(&f).unwrap();
    store::save(&f, &p).unwrap();
    assert_eq!(std::fs::read_to_string(&f).unwrap(), old);

    p.pages[1].graphics.push(frame("g1", "Schaltschrank"));
    store::save(&f, &p).unwrap();
    let v: Value = serde_json::from_slice(&std::fs::read(&f).unwrap()).unwrap();
    assert_eq!(
        v["version"], 2,
        "older programs refuse instead of losing data"
    );
    let q = store::load(&f).unwrap();
    assert_eq!(q.pages, p.pages);
    let mut plain = q.clone();
    plain.pages[1].graphics.clear();
    store::save(&f, &plain).unwrap();
    assert_eq!(std::fs::read_to_string(&f).unwrap(), old);
}

#[test]
fn example_blocks_pass_the_checks_alone_and_twice() {
    for lang in ["en", "de"] {
        let list = examples::blocks(lang);
        assert_eq!(list.len(), 4);
        for b in &list {
            assert!(b.example && b.id.starts_with("builtin-"), "{}", b.id);
            assert!(b
                .graphics
                .iter()
                .any(|g| g.text().contains(if lang == "de" {
                    "(Beispiel)"
                } else {
                    "(example)"
                })));
            blocks::validate(b).unwrap();
            assert!(b.w <= 390.0 && b.h <= 240.0, "{} {}x{}", b.id, b.w, b.h);
            let mut p = blank("t");
            let first = p.pages[0].id.clone();
            blocks::insert(&mut p, &first, b, 15.0, 20.0).unwrap();
            let bad: Vec<_> = codes(&p).into_iter().filter(|c| c.0 != "info").collect();
            assert!(bad.is_empty(), "{} {bad:?}", b.id);
            let mut q = p.pages[0].clone();
            q = Page {
                id: "second".into(),
                number: "2".into(),
                symbols: vec![],
                wires: vec![],
                graphics: vec![],
                ..q
            };
            p.pages.push(q);
            blocks::insert(&mut p, "second", b, 15.0, 20.0).unwrap();
            let bad: Vec<_> = codes(&p).into_iter().filter(|c| c.0 != "info").collect();
            assert!(bad.is_empty(), "{} twice {bad:?}", b.id);
            assert!(p.pages.iter().all(|pg| pg
                .wires
                .iter()
                .all(|w| w.number.as_deref().is_some_and(|n| !n.is_empty()))));
            unique_ids(&p);
        }
    }
}

fn net_of(p: &Project, tag: &str, pin: &str) -> usize {
    let ctx = analyze(p);
    let dev = p.devices.iter().find(|d| d.tag.product == tag).unwrap();
    for (pi, pg) in p.pages.iter().enumerate() {
        for (si, s) in pg.symbols.iter().enumerate() {
            if s.device.as_deref() == Some(&dev.id) {
                if let Some(k) = ctx.defs[pi][si].and_then(|d| d.pin_index(pin)) {
                    return ctx.node_net[ctx.node_base[pi][si] + k];
                }
            }
        }
    }
    panic!("{tag}:{pin}")
}

fn example(id: &str) -> Project {
    let b = examples::blocks("en")
        .into_iter()
        .find(|b| b.id == format!("builtin-{id}"))
        .unwrap();
    let mut p = blank("t");
    let page = p.pages[0].id.clone();
    blocks::insert(&mut p, &page, &b, 15.0, 20.0).unwrap();
    p
}

fn terminal(p: &Project, name: &str) -> usize {
    let ctx = analyze(p);
    let si = p.pages[0]
        .symbols
        .iter()
        .position(|s| s.symbol == "terminal" && s.name == name)
        .unwrap();
    ctx.node_net[ctx.node_base[0][si]]
}

#[test]
fn example_blocks_are_wired_as_named() {
    let p = example("direct");
    for (k, m) in [("2", "U1"), ("4", "V1"), ("6", "W1")] {
        assert_eq!(net_of(&p, "K1", k), net_of(&p, "M1", m));
        assert_eq!(
            net_of(&p, "Q1", k),
            net_of(
                &p,
                "K1",
                ["1", "3", "5"][k.parse::<usize>().unwrap() / 2 - 1]
            )
        );
    }
    assert_eq!(net_of(&p, "S2", "14"), net_of(&p, "K1", "A1"));

    let p = example("reversing");
    for (k, a, b) in [("2", "U1", "W1"), ("4", "V1", "V1"), ("6", "W1", "U1")] {
        assert_eq!(net_of(&p, "K1", k), net_of(&p, "M1", a));
        assert_eq!(net_of(&p, "K2", k), net_of(&p, "M1", b));
    }
    for pin in ["1", "3", "5"] {
        assert_eq!(net_of(&p, "K1", pin), net_of(&p, "K2", pin));
    }
    assert_eq!(net_of(&p, "K2", "22"), net_of(&p, "K1", "A1"));
    assert_eq!(net_of(&p, "K1", "22"), net_of(&p, "K2", "A1"));

    let p = example("star-delta");
    for (i, (k, m, w)) in [("2", "U1", "W2"), ("4", "V1", "U2"), ("6", "W1", "V2")]
        .into_iter()
        .enumerate()
    {
        let input = ["1", "3", "5"][i];
        assert_eq!(net_of(&p, "K1", k), net_of(&p, "M1", m));
        assert_eq!(net_of(&p, "K2", input), net_of(&p, "K1", input));
        assert_eq!(net_of(&p, "K2", k), terminal(&p, w));
        assert_eq!(net_of(&p, "K3", input), terminal(&p, w));
        assert_eq!(net_of(&p, "K3", k), net_of(&p, "K3", "2"));
    }
    assert_eq!(net_of(&p, "K4", "A1"), net_of(&p, "K1", "A1"));
    assert_eq!(net_of(&p, "K2", "22"), net_of(&p, "K3", "A1"));
    assert_eq!(net_of(&p, "K3", "22"), net_of(&p, "K2", "A1"));

    let p = example("light");
    assert_eq!(net_of(&p, "S1", "14"), net_of(&p, "H1", "X1"));
}

#[test]
fn a_block_of_a_whole_page_gets_new_names_numbers_and_cables() {
    let mut p = demo();
    p.pages[1].graphics.push(frame("gx", "Feld 1"));
    let before = p.clone();
    let page = p.pages[1].clone();
    let b = blocks::make(&p, &page.id, &all_of(&page)).unwrap();
    assert!(b.wires.iter().all(|w| w.number.is_none() && !w.locked));
    assert_eq!(b.cables.len(), 1);
    assert_eq!(b.graphics.len(), 1);
    assert!(b.symbols.iter().all(|s| s.x >= 0.0 && s.y >= 0.0));
    let target = p.pages[2].id.clone();
    let r = blocks::insert(&mut p, &target, &b, 200.0, 20.0).unwrap();
    assert_eq!(r.symbols.len(), page.symbols.len());
    assert_eq!(r.wires.len(), page.wires.len());
    unique_ids(&p);
    let tags: Vec<&str> = p.devices.iter().map(|d| d.tag.product.as_str()).collect();
    assert_eq!(tags.iter().collect::<BTreeSet<_>>().len(), tags.len());
    assert!(r
        .renamed
        .iter()
        .any(|x| x.from == "-W1" && x.to.ends_with("-W2")));
    let motor = p.devices.last_mut().unwrap().clone();
    assert!(!motor.id.is_empty());
    assert!(p
        .devices
        .iter()
        .any(|d| d.tag.product == "M2" && d.tag.location == "F1"));
    let bad = codes(&p);
    for c in [
        "duplicate_identifier",
        "duplicate_cable",
        "duplicate_wire_number",
        "core_overuse",
        "duplicate_id",
    ] {
        assert!(bad.iter().all(|b| b.1 != c), "{c}");
    }
    assert_eq!(p.pages[1], before.pages[1]);
    assert_eq!(
        p.pages[2].wires[..before.pages[2].wires.len()],
        before.pages[2].wires[..]
    );
    let ctx = analyze(&p);
    let l1: HashSet<&str> = ctx
        .nets
        .iter()
        .filter(|n| n.potentials == ["L1"])
        .map(|n| n.id.as_str())
        .collect();
    assert_eq!(l1.len(), 1, "named potentials join");
}

#[test]
fn a_partial_selection_leaves_open_wire_ends() {
    let p = demo();
    let page = &p.pages[2];
    let coil = page.symbols.iter().find(|s| s.symbol == "coil").unwrap();
    let wires: Vec<String> = page
        .wires
        .iter()
        .filter(|w| matches!(&w.a, End::Pin { sym, .. } if *sym == coil.id))
        .map(|w| w.id.clone())
        .collect();
    assert_eq!(wires.len(), 1);
    let sel = Selection {
        symbols: vec![coil.id.clone()],
        wires,
        graphics: vec![],
    };
    let b = blocks::make(&p, &page.id, &sel).unwrap();
    assert!(matches!(b.wires[0].b, End::Free { .. }));
    assert_eq!(b.devices[0].tag.function, "");
    assert_eq!(
        blocks::make(&p, &page.id, &Selection::default())
            .unwrap_err()
            .code,
        "nothing_selected"
    );
    let mut q = p.clone();
    let t = q.pages[3].id.clone();
    assert_eq!(
        blocks::insert(&mut q, &t, &b, 0.0, 0.0).unwrap_err().code,
        "generated_page"
    );
    assert_eq!(q, p);
}

fn named(name: &str) -> Block {
    Block {
        name: name.into(),
        ..examples::blocks("en").remove(3)
    }
}

#[test]
fn the_library_saves_replaces_exports_and_deletes() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("blocks");
    assert!(blocks::list(&dir).unwrap().blocks.is_empty());
    let a = blocks::save(&dir, &named(" Licht Küche/../x "), false).unwrap();
    assert_eq!(a.name, "Licht Küche/../x");
    assert_eq!(a.id, "block-licht-k-che----x-1");
    let e = blocks::save(&dir, &named("licht küche/../X"), false).unwrap_err();
    assert_eq!(e.code, "block_exists");
    let mut other = named("licht küche/../X");
    other.description = "neu".into();
    assert_eq!(blocks::save(&dir, &other, true).unwrap().id, a.id);
    let l = blocks::list(&dir).unwrap();
    assert_eq!(
        (l.blocks.len(), l.blocks[0].description.as_str()),
        (1, "neu")
    );
    std::fs::write(dir.join("block-kaputt-1.osblock"), b"{").unwrap();
    let l = blocks::list(&dir).unwrap();
    assert_eq!(l.skipped, ["block-kaputt-1.osblock"]);
    assert_eq!(
        blocks::save(&dir, &named("kaputt"), false).unwrap().id,
        "block-kaputt-2",
        "unreadable files are not replaced"
    );
    let f = tmp.path().join("x.osblock");
    blocks::export(&f, &l.blocks[0], false).unwrap();
    assert_eq!(
        blocks::export(&f, &l.blocks[0], false).unwrap_err().code,
        "exists"
    );
    assert_eq!(blocks::read(&f).unwrap(), l.blocks[0]);
    for id in ["../x", "builtin-light", "", "nope"] {
        assert_eq!(blocks::delete(&dir, id).unwrap_err().code, "not_found");
    }
    assert!(f.is_file());
    blocks::delete(&dir, &a.id).unwrap();
    assert_eq!(blocks::list(&dir).unwrap().blocks.len(), 1);
}

#[test]
fn damaged_and_foreign_block_files_are_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let f = tmp.path().join("x.osblock");
    let good = serde_json::to_value(named("x")).unwrap();
    let try_it = |change: &dyn Fn(&mut Value)| {
        let mut v = good.clone();
        change(&mut v);
        std::fs::write(&f, serde_json::to_vec(&v).unwrap()).unwrap();
        blocks::read(&f).map(|_| ()).map_err(|e| e.code)
    };
    assert_eq!(try_it(&|_| {}), Ok(()));
    assert_eq!(
        try_it(&|v| v["format"] = json!("openschema-project")),
        Err("wrong_block_format")
    );
    assert_eq!(try_it(&|v| v["version"] = json!(9)), Err("newer_format"));
    let bad: [&dyn Fn(&mut Value); 7] = [
        &|v| v["symbols"][0]["symbol"] = json!("nope"),
        &|v| v["symbols"][0]["x"] = json!(1e300),
        &|v| v["symbols"][1]["id"] = v["symbols"][0]["id"].clone(),
        &|v| v["symbols"][1]["device"] = json!("zz"),
        &|v| v["wires"][0]["a"] = json!({ "sym": "zz", "pin": "1" }),
        &|v| v["graphics"][0]["w"] = json!("wide"),
        &|v| {
            v["wires"] = json!([]);
            v["symbols"] = json!([]);
            v["graphics"] = json!([]);
        },
    ];
    for (i, c) in bad.iter().enumerate() {
        assert_eq!(try_it(c), Err("invalid_block"), "{i}");
    }
    std::fs::write(&f, "[".repeat(100_000)).unwrap();
    assert_eq!(blocks::read(&f).unwrap_err().code, "not_json");
    let big = std::fs::File::create(&f).unwrap();
    big.set_len(blocks::MAX_BYTES + 1).unwrap();
    assert_eq!(blocks::read(&f).unwrap_err().code, "too_large");
    assert_eq!(
        blocks::read(Path::new("x.osblock")).unwrap_err().code,
        "not_absolute"
    );
}

#[test]
fn texts_and_frames_are_drawn_but_do_not_connect_anything() {
    let mut p = demo();
    let before = analyze(&p).to_json(true);
    p.pages[2].graphics = vec![
        text(200.0, 60.0, "Türe links\nzweite Zeile", 0),
        text(210.0, 90.0, "Hochkant", 270),
        frame("g3", "Schaltschrank A"),
        Graphic::Line {
            id: "g4".into(),
            x: 60.0,
            y: 25.0,
            x2: 140.0,
            y2: 25.0,
            dashed: false,
        },
    ];
    assert_eq!(analyze(&p).to_json(true), before);
    let ids = [p.pages[2].id.clone()];
    let (bytes, _) = service::pdf_bytes(&p, Some(&ids), "de").unwrap();
    let r = pdf::inspect(&bytes).unwrap();
    for t in ["Türe links", "zweite Zeile", "Hochkant", "Schaltschrank A"] {
        assert!(r.texts.iter().any(|x| x == t), "{t}");
    }
    assert!(String::from_utf8_lossy(&bytes).contains(" Tf 0 -1 -1 0 210 90 Tm"));
    let items = render::page_items(&analyze(&p), 2, "de");
    let d = dxf::write(&items, "x");
    let r = dxf::inspect(&d).unwrap();
    assert!(r.layers.iter().any(|l| l == "GRAPHICS"));
    assert!(r.texts.iter().any(|x| x == "Hochkant"));
    let s = String::from_utf8_lossy(&d);
    let i = s.find("Hochkant").unwrap();
    assert!(s[i..i + 40].contains("50\n90.0"), "{}", &s[i..i + 40]);
    let editor = render::page_items_opt(&analyze(&p), 2, "de", false);
    assert!(!editor
        .iter()
        .any(|i| matches!(i, Item::Text { s, .. } if s == "Hochkant")));
}

#[test]
fn huge_graphics_stay_bounded() {
    let mut p = blank("x");
    p.pages[0].graphics = vec![
        Graphic::Line {
            id: "a".into(),
            x: -1e300,
            y: 0.0,
            x2: 1e300,
            y2: 1e300,
            dashed: true,
        },
        Graphic::Frame {
            id: "b".into(),
            x: 1e308,
            y: 1e308,
            w: 1e308,
            h: -1e308,
            title: "x".into(),
        },
        Graphic::Text {
            id: "c".into(),
            x: 0.0,
            y: 0.0,
            text: "a\n".repeat(100_000),
            size: 1e9,
            rot: i32::MIN,
        },
    ];
    let n = render::page_items(&analyze(&p), 0, "en").len();
    assert!(n < 3000, "{n}");
}

fn freeze(p: &mut Project, index: &str) -> Revision {
    let r = revisions::freeze(p, index, "2026-12-22", "M. Muster", "Erste Ausgabe").unwrap();
    p.revisions.push(r.clone());
    r
}

#[test]
fn a_frozen_state_is_complete_and_checked() {
    let mut p = demo();
    p.pages[0].graphics.push(frame("g1", "A"));
    let r = freeze(&mut p, "B");
    let st = r.state.as_deref().unwrap();
    assert_eq!(st.pages, p.pages);
    assert_eq!(st.devices, p.devices);
    assert_eq!(st.field("revision"), "B");
    assert!(st.revisions.is_empty());
    for (i, d, n, note, code) in [
        ("b", "2026-01-01", "", "", "revision_exists"),
        ("", "2026-01-01", "", "", "required"),
        ("C", "2026-02-29", "", "", "invalid"),
        ("C", "22.12.2026", "", "", "invalid"),
        ("C\n", "é026-01-01", "", "", "invalid"),
    ] {
        assert_eq!(revisions::freeze(&p, i, d, n, note).unwrap_err().code, code);
    }
    let second = freeze(&mut p, "C");
    assert_ne!(second.id, r.id);
    let dir = tempfile::tempdir().unwrap();
    let f = dir.path().join("r.oschema");
    store::save(&f, &p).unwrap();
    let q = store::load(&f).unwrap();
    assert_eq!(q.revisions, p.revisions);
    assert!(revisions::altered(&q).is_empty());
    let mut v: Value = serde_json::from_slice(&std::fs::read(&f).unwrap()).unwrap();
    v["revisions"][0]["state"]["devices"][0]["tag"]["product"] = json!("Q9");
    std::fs::write(&f, serde_json::to_vec(&v).unwrap()).unwrap();
    let o = service::run("open", &json!({ "path": f })).unwrap();
    assert_eq!(o["altered_revisions"], json!(["B"]));

    let mut light = p.clone();
    light.revisions[0].state = None;
    light.revisions[0].stripped = true;
    assert_eq!(store::save(&f, &light).err().unwrap().code, "invalid");
    openschema_core::numbering::clear(&mut p);
    assert_eq!(p.revisions, q.revisions);
}

fn changes(old: &Project, new: &Project) -> Vec<revisions::Change> {
    revisions::compare(&analyze(old), &analyze(new), "en")
}

fn find<'a>(c: &'a [revisions::Change], kind: &str, label: &str) -> &'a revisions::Change {
    c.iter()
        .find(|x| x.kind == kind && x.label.contains(label))
        .unwrap_or_else(|| panic!("{kind} {label}: {c:#?}"))
}

#[test]
fn comparing_lists_devices_wires_and_cables_with_places() {
    let old = demo();
    assert!(changes(&old, &old).is_empty());
    let mut p = old.clone();
    let k1 = p
        .devices
        .iter_mut()
        .find(|d| d.tag.product == "K1")
        .unwrap();
    k1.component = "gen-ct-3p-1no".into();
    let h1 = p
        .devices
        .iter()
        .position(|d| d.tag.product == "H1")
        .unwrap();
    let h1 = p.devices.remove(h1).id;
    let lamp = p.pages[2]
        .symbols
        .iter()
        .position(|s| s.device.as_deref() == Some(&h1))
        .unwrap();
    let lamp = p.pages[2].symbols.remove(lamp);
    p.pages[2].wires.retain(|w| {
        ![&w.a, &w.b]
            .iter()
            .any(|e| matches!(e, End::Pin { sym, .. } if *sym == lamp.id))
    });
    let s1 = p
        .devices
        .iter()
        .find(|d| d.tag.product == "S1")
        .unwrap()
        .id
        .clone();
    let s = p.pages[2]
        .symbols
        .iter_mut()
        .find(|s| s.device.as_deref() == Some(&s1))
        .unwrap();
    s.x += 100.0;
    p.pages[1].wires[0].cross_section = "2.5".into();
    p.cables[0].length_m = Some(20.0);
    p.devices.push(Device {
        id: "dnew".into(),
        tag: Tag::parse("=A1+C1-K7"),
        component: String::new(),
        description: String::new(),
    });
    p.pages[2].symbols.push(Sym {
        id: "snew".into(),
        symbol: "coil".into(),
        x: 300.0,
        y: 100.0,
        rot: 0,
        device: Some("dnew".into()),
        name: String::new(),
        pin_labels: vec![],
    });
    p.pages[2].graphics.push(frame("gnew", "Neu"));
    let c = changes(&old, &p);
    let get = |k: &str, l: &str| {
        let x = find(&c, k, l);
        (x.change, x.at.as_str(), x.page.clone())
    };
    let pg = Some(p.pages[2].id.clone());
    assert_eq!(get("device", "-K7"), ("added", "/3.8", pg.clone()));
    assert_eq!(get("device", "-H1"), ("removed", "/3.4", pg.clone()));
    assert_eq!(get("frame", "Neu"), ("added", "/3.2", pg.clone()));
    let k = find(&c, "device", "-K1");
    assert_eq!(k.change, "changed");
    assert_eq!(
        (
            k.details.len(),
            k.details[0].field,
            k.details[0].new.as_str()
        ),
        (1, "component", "gen-ct-3p-1no")
    );
    let s = find(&c, "device", "-S1");
    assert_eq!(s.details[0].field, "place");
    assert!(s.details[0].old.starts_with("/3.2") && s.details[0].new.starts_with("/3.4"));
    let w: Vec<_> = c.iter().filter(|x| x.kind == "wire").collect();
    assert_eq!(w.iter().filter(|x| x.change == "removed").count(), 2);
    assert_eq!(w.iter().filter(|x| x.change == "changed").count(), 1);
    assert_eq!(find(&c, "cable", "-W1").details[0].new, "20");
    assert!(c.iter().all(|x| x.kind == "cable" || x.marks.len() < 9));
    assert_eq!(find(&c, "device", "-H1").marks[0].change, "removed");

    let back = changes(&p, &old);
    assert_eq!(find(&back, "device", "-K7").change, "removed");
    assert_eq!(find(&back, "device", "-H1").change, "added");
}

#[test]
fn redrawn_objects_are_recognised() {
    let old = demo();
    let mut p = old.clone();
    let w = &mut p.pages[1].wires[0];
    w.id = "wnew".into();
    std::mem::swap(&mut w.a, &mut w.b);
    let id = p.pages[1].symbols[3].id.clone();
    for w in &mut p.pages[1].wires {
        for e in [&mut w.a, &mut w.b] {
            if let End::Pin { sym, .. } = e {
                if *sym == id {
                    *sym = "s-again".into();
                }
            }
        }
    }
    p.pages[1].symbols[3].id = "s-again".into();
    assert!(changes(&old, &p).is_empty(), "{:#?}", changes(&old, &p));
    let gone = p.pages.remove(4);
    let c = changes(&old, &p);
    let x = find(&c, "page", &gone.title);
    assert_eq!((x.change, x.page.clone()), ("removed", None));
    assert!(c.iter().flat_map(|x| &x.marks).all(|m| m.page != gone.id));
}

#[test]
fn revision_table_and_comparison_as_pdf() {
    let mut p = demo();
    let r = freeze(&mut p, "A");
    let long = "Sehr lange Bemerkung zum Stand ".repeat(16);
    for i in 0..60 {
        let mut r = r.clone();
        r.index = format!("N{i}");
        r.note = long[..480].into();
        p.revisions.push(r);
    }
    p.pages.push(Page {
        id: "rev".into(),
        number: "9".into(),
        kind: PageType::Revisions,
        ..Default::default()
    });
    let ctx = analyze(&p);
    let items = render::page_items(&ctx, 5, "de");
    let texts: Vec<&str> = items
        .iter()
        .filter_map(|i| match i {
            Item::Text { s, y, .. } => {
                assert!(*y <= 287.0);
                Some(s.as_str())
            }
            _ => None,
        })
        .collect();
    assert!(texts.contains(&"N59") && texts.contains(&"22.12.2026"));
    assert!(texts.iter().any(|t| t.ends_with("ältere Stände")));
    assert!(!texts.contains(&"N1"));

    let mut old = p.clone();
    old.pages[2].symbols.clear();
    old.pages[2].wires.clear();
    old.devices.clear();
    let pages = revisions::compare_pages(&analyze(&old), &ctx, &r, "de", true);
    let bytes = pdf::write(&pages, "x");
    let i = pdf::inspect(&bytes).unwrap();
    assert_eq!(i.pages, pages.len());
    assert!(i.pages >= 3);
    assert!(i.texts.iter().any(|t| t == "Neu"));
    assert!(i
        .texts
        .iter()
        .any(|t| t.contains("Stand A (22.12.2026, M. Muster) » aktuelles")));
    assert!(!i.texts.iter().any(|t| t.contains('?')));
    let none = revisions::compare_pages(&ctx, &ctx, &r, "de", true);
    assert_eq!(none.len(), 1);
}
