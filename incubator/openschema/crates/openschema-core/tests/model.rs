use openschema_core::analysis::analyze;
use openschema_core::geom;
use openschema_core::library::library;
use openschema_core::model::*;
use openschema_core::numbering::{number, Mode};
use openschema_core::sample::{demo, B};

fn codes(p: &Project) -> Vec<&'static str> {
    analyze(p).issues.iter().map(|i| i.code).collect()
}

fn find_sym<'a>(p: &'a Project, page: usize, symbol: &str, device_tag: &str) -> &'a Sym {
    p.pages[page]
        .symbols
        .iter()
        .find(|s| {
            s.symbol == symbol
                && s.device
                    .as_deref()
                    .and_then(|d| p.device(d))
                    .map(|d| d.tag.product.as_str())
                    == Some(device_tag)
        })
        .unwrap()
}

fn wire_between<'a>(p: &'a Project, page: usize, a: &str, b: &str) -> &'a Wire {
    p.pages[page]
        .wires
        .iter()
        .find(|w| matches!((&w.a, &w.b), (End::Pin { sym: x, .. }, End::Pin { sym: y, .. }) if (x == a && y == b) || (x == b && y == a)))
        .unwrap()
}

#[test]
fn library_is_consistent() {
    let lib = library();
    assert!(lib.symbols.len() >= 20);
    for s in &lib.symbols {
        for p in &s.pins {
            assert_eq!(
                (p.x % 5.0, p.y % 5.0),
                (0.0, 0.0),
                "{} pin {} off the 5 mm grid",
                s.id,
                p.n
            );
        }
        for b in &s.bridges {
            for n in b {
                assert!(s.pin(n).is_some(), "{} bridge pin {n}", s.id);
            }
        }
        assert!(
            s.name.contains_key("en") && s.name.contains_key("de"),
            "{}",
            s.id
        );
    }
    assert!(lib.component_note.contains("Generic sample data"));
    for c in &lib.components {
        assert!(c.part.starts_with("GENERIC-"), "{}", c.id);
        assert!(c.description["en"].contains("generic sample"), "{}", c.id);
    }
}

#[test]
fn tags_follow_function_location_product_aspects() {
    let t = Tag::parse("=A1+K1-Q1");
    assert_eq!(
        (t.function.as_str(), t.location.as_str(), t.product.as_str()),
        ("A1", "K1", "Q1")
    );
    assert_eq!(t.full(), "=A1+K1-Q1");
    assert_eq!(Tag::parse("-K3").full(), "-K3");
    assert_eq!(Tag::parse("K3").product, "K3");
    let page = Page {
        function: "A1".into(),
        location: "C1".into(),
        ..Default::default()
    };
    assert_eq!(Tag::parse("=A1+C1-Q1").short_on(&page), "-Q1");
    assert_eq!(Tag::parse("=A1+F1-S1").short_on(&page), "+F1-S1");
    assert_eq!(Tag::parse("=A2+C1-Q1").short_on(&page), "=A2-Q1");
}

#[test]
fn rotation_moves_pins_and_columns_are_computed() {
    let d = library().symbol("coil").unwrap();
    let mut s = Sym {
        id: "s".into(),
        symbol: "coil".into(),
        x: 100.0,
        y: 100.0,
        rot: 0,
        device: None,
        name: String::new(),
        pin_labels: vec![],
    };
    assert_eq!(geom::pin_pos(&s, d, "A1"), Some((100.0, 90.0)));
    s.rot = 90;
    assert_eq!(geom::pin_pos(&s, d, "A1"), Some((110.0, 100.0)));
    s.rot = 270;
    assert_eq!(geom::pin_pos(&s, d, "A1"), Some((90.0, 100.0)));
    s.rot = -90;
    assert_eq!(geom::pin_pos(&s, d, "A1"), Some((90.0, 100.0)));
    assert_eq!(geom::column_of(10.0), 1);
    assert_eq!(geom::column_of(49.9), 1);
    assert_eq!(geom::column_of(50.0), 2);
    assert_eq!(geom::column_of(409.0), 10);
    assert_eq!(geom::column_of(999.0), 10);
    assert_eq!(
        geom::route((0.0, 0.0), (10.0, 20.0), false),
        vec![(0.0, 0.0), (0.0, 20.0), (10.0, 20.0)]
    );
    assert_eq!(
        geom::route((0.0, 0.0), (10.0, 20.0), true),
        vec![(0.0, 0.0), (10.0, 0.0), (10.0, 20.0)]
    );
}

#[test]
fn demo_project_is_clean() {
    let p = demo();
    let ctx = analyze(&p);
    let s = ctx.summary();
    assert_eq!(
        (s["errors"].as_u64(), s["warnings"].as_u64()),
        (Some(0), Some(0)),
        "{:#?}",
        ctx.issues
    );
    assert_eq!(s["pages"], 5);
    assert_eq!(s["numbered"], s["electrical_wires"]);
}

#[test]
fn potentials_are_derived_from_wires_terminals_junctions_links_and_potential_symbols() {
    let p = demo();
    let ctx = analyze(&p);
    let net_of = |page: usize, id: &str| {
        let wi = p.pages[page].wires.iter().position(|w| w.id == id).unwrap();
        &ctx.nets[ctx.wire_net[page][wi]]
    };
    let l1 = ctx
        .nets
        .iter()
        .find(|n| n.potentials == vec!["L1".to_string()])
        .unwrap();
    assert_eq!(
        l1.wires.len(),
        2,
        "two L1 potential symbols on page 2 are one potential"
    );
    let x1 = find_sym(&p, 1, "terminal", "X1");
    let upper = wire_between(&p, 1, &find_sym(&p, 1, "contact_power_3", "K1").id, &x1.id);
    let lower = wire_between(&p, 1, &x1.id, &find_sym(&p, 1, "motor_3", "M1").id);
    assert_eq!(
        net_of(1, &upper.id).id,
        net_of(1, &lower.id).id,
        "a terminal passes the potential through"
    );
    let coil = find_sym(&p, 2, "coil", "K1");
    let a2 = p.pages[2]
        .wires
        .iter()
        .find(|w| w.a == End::pin(&coil.id, "A2"))
        .unwrap();
    let psu = find_sym(&p, 1, "psu", "T1");
    let minus = p.pages[1]
        .wires
        .iter()
        .find(|w| w.a == End::pin(&psu.id, "-"))
        .unwrap();
    let n0 = net_of(2, &a2.id);
    assert_eq!(
        n0.id,
        net_of(1, &minus.id).id,
        "page connectors 0V join pages 2 and 3"
    );
    assert_eq!(n0.pages.len(), 2);
    let s2 = find_sym(&p, 2, "pushbutton_no", "S2");
    let k13 = find_sym(&p, 2, "contact_no", "K1");
    let w_s2 = p.pages[2]
        .wires
        .iter()
        .find(|w| w.b == End::pin(&s2.id, "13"))
        .unwrap();
    let w_k = p.pages[2]
        .wires
        .iter()
        .find(|w| w.b == End::pin(&k13.id, "13"))
        .unwrap();
    assert_eq!(
        net_of(2, &w_s2.id).id,
        net_of(2, &w_k.id).id,
        "a junction joins its wires"
    );
    let q = find_sym(&p, 1, "breaker_3", "Q1");
    let w_in = p.pages[1]
        .wires
        .iter()
        .find(|w| w.b == End::pin(&q.id, "1"))
        .unwrap();
    let w_out = p.pages[1]
        .wires
        .iter()
        .find(|w| w.a == End::pin(&q.id, "2"))
        .unwrap();
    assert_ne!(
        net_of(1, &w_in.id).id,
        net_of(1, &w_out.id).id,
        "a contact separates potentials"
    );
    assert!(
        ctx.nets
            .iter()
            .filter(|n| !n.electrical && !n.wire_refs.is_empty())
            .count()
            >= 3,
        "overview pages form their own nets"
    );
}

#[test]
fn short_circuit_between_named_potentials_is_found() {
    let mut p = demo();
    let l1 = p.pages[1]
        .symbols
        .iter()
        .find(|s| s.name == "L1")
        .unwrap()
        .id
        .clone();
    let l2 = p.pages[1]
        .symbols
        .iter()
        .find(|s| s.name == "L2")
        .unwrap()
        .id
        .clone();
    p.pages[1].wires.push(Wire {
        id: "wx".into(),
        a: End::pin(&l1, "P"),
        b: End::pin(&l2, "P"),
        number: None,
        locked: false,
        core: None,
        cross_section: String::new(),
        colour: String::new(),
        bend_h: false,
    });
    let ctx = analyze(&p);
    let sc: Vec<_> = ctx
        .issues
        .iter()
        .filter(|i| i.code == "short_circuit")
        .collect();
    assert_eq!(sc.len(), 1);
    assert_eq!(sc[0].params["names"], "L1, L2");
    assert_eq!(sc[0].severity, "error");
    assert_eq!(sc[0].page.as_deref(), Some(p.pages[1].id.as_str()));
}

#[test]
fn cross_references_and_contact_mirror() {
    let p = demo();
    let ctx = analyze(&p);
    let si = p.pages[2]
        .symbols
        .iter()
        .position(|s| s.symbol == "coil")
        .unwrap();
    let coil = &ctx.info[2][si];
    assert_eq!(coil.tag, "-K1");
    assert_eq!(coil.full, "=A1+C1-K1");
    let m: Vec<String> = coil
        .mirror
        .iter()
        .map(|m| format!("{} {} {}", m.kind, m.pins, m.at.text))
        .collect();
    assert_eq!(
        m,
        vec![
            "nc 21-22 /3.4",
            "no 13-14 /3.2",
            "power_no 1-2 3-4 5-6 /2.2"
        ]
    );
    let ci = p.pages[2]
        .symbols
        .iter()
        .position(|s| s.symbol == "contact_nc")
        .unwrap();
    assert_eq!(ctx.info[2][ci].refs[0].text, "/3.2");
    let qi = p.pages[1]
        .symbols
        .iter()
        .position(|s| s.symbol == "breaker_3")
        .unwrap();
    let q = &ctx.info[1][qi];
    assert!(
        q.refs.iter().any(|r| r.text == "/1.3"),
        "overview representation on page 1"
    );
    assert!(q
        .mirror
        .iter()
        .any(|m| m.pins == "13-14" && m.at.text == "/3.2"));
    let li = p.pages[2]
        .symbols
        .iter()
        .position(|s| s.symbol == "link" && s.name == "0V")
        .unwrap();
    let refs: Vec<&str> = ctx.info[2][li]
        .refs
        .iter()
        .map(|r| r.text.as_str())
        .collect();
    assert_eq!(refs, vec!["/2.6", "/3.4"]);
}

fn small() -> (B, usize, String) {
    let mut b = B::new("t");
    let pg = b.page("1", PageType::Circuit, "");
    let k = b.device("", "", "K1", "gen-relay-2no2nc");
    (b, pg, k)
}

#[test]
fn every_check_reports_its_location() {
    let (mut b, pg, k) = small();
    let coil = b.sym(pg, "coil", 50.0, 100.0, Some(&k), "");
    let p24 = b.sym(pg, "potential", 50.0, 50.0, None, "24V");
    b.wire(pg, (&p24, "P"), (&coil, "A1"));
    let mut nos = vec![];
    for i in 0..3 {
        nos.push(b.sym(
            pg,
            "contact_no",
            100.0 + 20.0 * i as f64,
            100.0,
            Some(&k),
            "",
        ));
    }
    b.sym(pg, "contact_nc", 200.0, 100.0, None, "");
    let k9 = b.device("", "", "K9", "gen-relay-2no2nc");
    b.sym(pg, "contact_no", 220.0, 100.0, Some(&k9), "");
    let dup = b.device("", "", "K1", "");
    b.sym(pg, "lamp", 240.0, 100.0, Some(&dup), "");
    b.sym(pg, "link", 260.0, 100.0, None, "lonely");
    let x = b.device("", "", "X1", "gen-terminal-2.5");
    b.sym(pg, "terminal", 280.0, 100.0, Some(&x), "1");
    b.sym(pg, "terminal", 290.0, 100.0, Some(&x), "1");
    b.sym(pg, "coil", 300.0, 100.0, Some(&k), "");
    b.sym(pg, "frobnicator", 320.0, 100.0, None, "");
    let w = b.wire(pg, (&nos[0], "14"), (&nos[1], "13"));
    b.wire_mut(pg, &w).b = End::Free { x: 120.0, y: 120.0 };
    let w2 = b.wire(pg, (&nos[1], "14"), (&nos[2], "ZZ"));
    let cable = b.p.next_id("c");
    b.p.cables.push(Cable {
        id: cable.clone(),
        tag: Tag::parse("-W1"),
        component: "gen-cable-3g1.5".into(),
        cores: vec!["BN".into(), "BU".into(), "GNYE".into()],
        length_m: None,
    });
    let wa = b.wire(pg, (&nos[2], "14"), (&coil, "A2"));
    let wb = b.wire(pg, (&nos[0], "13"), (&p24, "P"));
    let wc = b.wire(pg, (&nos[1], "13"), (&p24, "P"));
    b.wire_mut(pg, &wa).core = Some(CoreRef {
        cable: cable.clone(),
        core: "BN".into(),
    });
    b.wire_mut(pg, &wb).core = Some(CoreRef {
        cable: cable.clone(),
        core: "BN".into(),
    });
    b.wire_mut(pg, &wc).core = Some(CoreRef {
        cable: cable.clone(),
        core: "XX".into(),
    });
    let p = b.p;
    let ctx = analyze(&p);
    let has = |code: &str| {
        ctx.issues
            .iter()
            .find(|i| i.code == code)
            .unwrap_or_else(|| {
                panic!(
                    "missing {code}: {:#?}",
                    ctx.issues.iter().map(|i| i.code).collect::<Vec<_>>()
                )
            })
    };
    let i = has("too_many_contacts");
    assert_eq!(
        (i.params["used"].as_u64(), i.params["allowed"].as_u64()),
        (Some(3), Some(2))
    );
    assert_eq!(i.id, nos[2]);
    assert_eq!((i.x, i.y), (140.0, 100.0));
    assert_eq!(has("contact_without_main").severity, "error");
    assert_eq!(
        ctx.issues
            .iter()
            .filter(|i| i.code == "contact_without_main")
            .count(),
        1
    );
    assert!(ctx
        .issues
        .iter()
        .any(|i| i.code == "no_device" && i.x == 200.0));
    assert_eq!(has("duplicate_identifier").params["tag"], "-K1");
    assert_eq!(has("dangling_link").params["name"], "lonely");
    assert_eq!(has("duplicate_terminal").params["tag"], "-X1:1");
    assert_eq!(has("multiple_main").params["tag"], "-K1");
    assert_eq!(has("unknown_symbol").params["symbol"], "frobnicator");
    let d = has("dangling_wire");
    assert_eq!((d.id.as_str(), d.x, d.y), (w.as_str(), 120.0, 120.0));
    assert_eq!(has("broken_reference").id, w2);
    let o = has("core_overuse");
    assert_eq!(
        (o.params["core"].as_str(), o.params["count"].as_u64()),
        (Some("BN"), Some(2))
    );
    assert_eq!(has("unknown_core").params["core"], "XX");
    let u = has("unconnected_pin");
    assert!(u.page.is_some() && u.x > 0.0);
    assert_eq!(ctx.issues[0].severity, "error", "errors are listed first");
}

#[test]
fn checks_handle_empty_and_unnamed_cases() {
    let (mut b, pg, _) = small();
    let s = b.sym(pg, "link", 60.0, 60.0, None, "");
    let q = b.sym(pg, "potential", 80.0, 60.0, None, "");
    b.wire(pg, (&s, "P"), (&q, "P"));
    let c = codes(&b.p);
    assert!(
        c.contains(&"dangling_link") && c.contains(&"unnamed_potential"),
        "{c:?}"
    );
    assert!(codes(&Project::default()).is_empty());
}

#[test]
fn numbering_is_deterministic_stable_and_respects_locks() {
    let mut p = demo();
    let before: Vec<Option<String>> = p
        .pages
        .iter()
        .flat_map(|pg| pg.wires.iter().map(|w| w.number.clone()))
        .collect();
    let again = number(&mut p, Mode::All);
    assert_eq!(again.changed, 0, "re-running changes nothing");
    let after: Vec<Option<String>> = p
        .pages
        .iter()
        .flat_map(|pg| pg.wires.iter().map(|w| w.number.clone()))
        .collect();
    assert_eq!(before, after);
    let mut shuffled = demo();
    for pg in shuffled.pages.iter_mut() {
        pg.wires.reverse();
        pg.symbols.reverse();
    }
    for pg in shuffled.pages.iter_mut() {
        for w in pg.wires.iter_mut() {
            w.number = None;
        }
    }
    number(&mut shuffled, Mode::All);
    let by_id = |p: &Project| {
        let mut v: Vec<(String, Option<String>)> = p
            .pages
            .iter()
            .flat_map(|pg| pg.wires.iter().map(|w| (w.id.clone(), w.number.clone())))
            .collect();
        v.sort();
        v
    };
    assert_eq!(
        by_id(&shuffled),
        by_id(&p),
        "order of objects in the file does not matter"
    );

    let ctx = analyze(&p);
    for n in ctx.nets.iter().filter(|n| n.electrical) {
        let nums: std::collections::BTreeSet<_> = n
            .wire_refs
            .iter()
            .map(|&(pi, wi)| p.pages[pi].wires[wi].number.clone())
            .collect();
        assert_eq!(nums.len(), 1, "one number per potential");
    }
    let l1 = ctx
        .nets
        .iter()
        .find(|n| n.potentials == vec!["L1".to_string()])
        .unwrap();
    let (pi, wi) = l1.wire_refs[0];
    assert_eq!(p.pages[pi].wires[wi].number.as_deref(), Some("L1"));
    drop(ctx);

    let w = p.pages[2]
        .wires
        .iter_mut()
        .find(|w| w.number.as_deref() == Some("10"))
        .unwrap();
    w.number = Some("X99".into());
    w.locked = true;
    let wid = w.id.clone();
    number(&mut p, Mode::All);
    assert_eq!(
        p.pages[2]
            .wires
            .iter()
            .find(|w| w.id == wid)
            .unwrap()
            .number
            .as_deref(),
        Some("X99")
    );

    let k = p.next_id("s");
    p.pages[2].symbols.push(Sym {
        id: k.clone(),
        symbol: "lamp".into(),
        x: 250.0,
        y: 150.0,
        rot: 0,
        device: None,
        name: String::new(),
        pin_labels: vec![],
    });
    let id = p.next_id("w");
    let j = p.pages[2]
        .symbols
        .iter()
        .find(|s| s.symbol == "junction")
        .unwrap()
        .id
        .clone();
    p.pages[2].wires.push(Wire {
        id: id.clone(),
        a: End::pin(&j, "J"),
        b: End::pin(&k, "X1"),
        number: None,
        locked: false,
        core: None,
        cross_section: String::new(),
        colour: String::new(),
        bend_h: true,
    });
    let before: Vec<(String, Option<String>)> = by_id(&p);
    let out = number(&mut p, Mode::New);
    assert_eq!(out.numbered, 1);
    let after = by_id(&p);
    for (a, b) in before.iter().zip(after.iter()) {
        if a.0 != id {
            assert_eq!(a, b, "existing numbers kept in new-only mode");
        }
    }
    let new = p.pages[2]
        .wires
        .iter()
        .find(|w| w.id == id)
        .unwrap()
        .number
        .clone()
        .unwrap();
    let peer = p.pages[2]
        .wires
        .iter()
        .find(|w| w.id != id && (w.a == End::pin(&j, "J") || w.b == End::pin(&j, "J")))
        .unwrap();
    assert_eq!(
        Some(new),
        peer.number.clone(),
        "new wire joins an existing potential and takes its number"
    );
    assert!(!codes(&p).contains(&"duplicate_wire_number"));
}

#[test]
fn numbering_schemes() {
    let mut p = demo();
    p.numbering = Numbering {
        scheme: Scheme::PageColumn,
        prefix: String::new(),
        start: 1,
        digits: 0,
        potential_names: false,
    };
    number(&mut p, Mode::All);
    let nums: Vec<String> = p.pages[2]
        .wires
        .iter()
        .filter_map(|w| w.number.clone())
        .collect();
    assert!(
        nums.iter()
            .all(|n| n.starts_with("3.2.") || n.starts_with("3.4.") || n.starts_with("2.6.")),
        "{nums:?}"
    );
    p.numbering = Numbering {
        scheme: Scheme::Wire,
        prefix: "W".into(),
        start: 1,
        digits: 3,
        potential_names: false,
    };
    number(&mut p, Mode::All);
    let all: Vec<String> = p
        .pages
        .iter()
        .filter(|pg| pg.kind.electrical())
        .flat_map(|pg| pg.wires.iter().filter_map(|w| w.number.clone()))
        .collect();
    let uniq: std::collections::BTreeSet<_> = all.iter().collect();
    assert_eq!(uniq.len(), all.len());
    assert!(all.contains(&"W001".to_string()) && all.iter().all(|n| n.len() == 4));
    assert!(
        p.pages[0].wires.iter().all(|w| w.number.is_none()),
        "overview pages are not numbered"
    );
}

#[test]
fn generated_project_has_valid_contact_usage() {
    let p = openschema_core::bench::generate(3, 100);
    assert_eq!(p.wire_count(), 300);
    let ctx = analyze(&p);
    let s = ctx.summary();
    assert_eq!(
        s["errors"],
        0,
        "{:#?}",
        &ctx.issues[..ctx.issues.len().min(5)]
    );
}
