use crate::model::*;
use crate::numbering::{number, Mode};

pub struct B {
    pub p: Project,
}

impl B {
    pub fn new(name: &str) -> B {
        let mut p = Project {
            name: name.into(),
            ..Default::default()
        };
        for f in p.fields.iter_mut() {
            f.value = match f.key.as_str() {
                "company" => "Example Ltd (sample)".into(),
                "project" => name.into(),
                "drawn" => "OpenSchema".into(),
                "revision" => "A".into(),
                _ => String::new(),
            };
        }
        B { p }
    }
    pub fn page(&mut self, number: &str, kind: PageType, title: &str) -> usize {
        let id = self.p.next_id("p");
        self.p.pages.push(Page {
            id,
            number: number.into(),
            kind,
            title: title.into(),
            function: "A1".into(),
            location: "C1".into(),
            ..Default::default()
        });
        self.p.pages.len() - 1
    }
    pub fn device(&mut self, f: &str, l: &str, prod: &str, component: &str) -> String {
        let id = self.p.next_id("d");
        self.p.devices.push(Device {
            id: id.clone(),
            tag: Tag {
                function: f.into(),
                location: l.into(),
                product: prod.into(),
            },
            component: component.into(),
            description: String::new(),
        });
        id
    }
    pub fn sym(
        &mut self,
        pg: usize,
        symbol: &str,
        x: f64,
        y: f64,
        device: Option<&str>,
        name: &str,
    ) -> String {
        let id = self.p.next_id("s");
        self.p.pages[pg].symbols.push(Sym {
            id: id.clone(),
            symbol: symbol.into(),
            x,
            y,
            rot: 0,
            device: device.map(|d| d.to_string()),
            name: name.into(),
            pin_labels: vec![],
        });
        id
    }
    pub fn wire(&mut self, pg: usize, a: (&str, &str), b: (&str, &str)) -> String {
        let id = self.p.next_id("w");
        self.p.pages[pg].wires.push(Wire {
            id: id.clone(),
            a: End::pin(a.0, a.1),
            b: End::pin(b.0, b.1),
            number: None,
            locked: false,
            core: None,
            cross_section: String::new(),
            colour: String::new(),
            bend_h: false,
        });
        id
    }
    pub fn wire_mut(&mut self, pg: usize, id: &str) -> &mut Wire {
        self.p.pages[pg]
            .wires
            .iter_mut()
            .find(|w| w.id == id)
            .unwrap()
    }
}

pub fn blank(name: &str) -> Project {
    let mut b = B::new(name);
    b.page("1", PageType::Circuit, "");
    b.p
}

pub fn demo() -> Project {
    let mut b = B::new("Motor starter (sample)");
    let q1 = b.device("A1", "C1", "Q1", "gen-mpcb-3p");
    let k1 = b.device("A1", "C1", "K1", "gen-ct-3p-1no1nc");
    let m1 = b.device("A1", "F1", "M1", "gen-motor-3ph");
    let x1 = b.device("A1", "C1", "X1", "gen-terminal-2.5");
    let f1 = b.device("A1", "C1", "F1", "gen-mcb-1p");
    let t1 = b.device("A1", "C1", "T1", "gen-psu-24v");
    let s1 = b.device("A1", "F1", "S1", "gen-pb-nc");
    let s2 = b.device("A1", "F1", "S2", "gen-pb-no");
    let h1 = b.device("A1", "F1", "H1", "gen-lamp-24v");
    let cid = b.p.next_id("c");
    b.p.cables.push(Cable {
        id: cid.clone(),
        tag: Tag {
            function: "A1".into(),
            location: String::new(),
            product: "W1".into(),
        },
        component: "gen-cable-4g1.5".into(),
        cores: vec!["BN".into(), "BK".into(), "GY".into(), "GNYE".into()],
        length_m: Some(12.0),
    });

    let o = b.page("1", PageType::SingleLine, "Overview motor feeder");
    let bus = b.sym(o, "busbar", 100.0, 50.0, None, "");
    let oq = b.sym(o, "ov_breaker", 100.0, 80.0, Some(&q1), "");
    let ok = b.sym(o, "ov_contactor", 100.0, 120.0, Some(&k1), "");
    let om = b.sym(o, "ov_motor", 100.0, 160.0, Some(&m1), "");
    b.wire(o, (&bus, "3"), (&oq, "1"));
    b.wire(o, (&oq, "2"), (&ok, "1"));
    b.wire(o, (&ok, "2"), (&om, "1"));

    let pw = b.page("2", PageType::Circuit, "Power circuit");
    let l1 = b.sym(pw, "potential", 60.0, 35.0, None, "L1");
    let l2 = b.sym(pw, "potential", 70.0, 35.0, None, "L2");
    let l3 = b.sym(pw, "potential", 80.0, 35.0, None, "L3");
    let q = b.sym(pw, "breaker_3", 60.0, 70.0, Some(&q1), "");
    let k = b.sym(pw, "contact_power_3", 60.0, 110.0, Some(&k1), "");
    let xs: Vec<String> = (0..3)
        .map(|i| {
            b.sym(
                pw,
                "terminal",
                60.0 + 10.0 * i as f64,
                150.0,
                Some(&x1),
                &(i + 1).to_string(),
            )
        })
        .collect();
    let m = b.sym(pw, "motor_3", 70.0, 200.0, Some(&m1), "");
    let mut power = vec![];
    for (i, (l, (a, b2))) in [&l1, &l2, &l3]
        .iter()
        .zip([("1", "2"), ("3", "4"), ("5", "6")])
        .enumerate()
    {
        power.push(b.wire(pw, (l, "P"), (&q, a)));
        power.push(b.wire(pw, (&q, b2), (&k, a)));
        power.push(b.wire(pw, (&k, b2), (&xs[i], "a")));
        let mp = ["U1", "V1", "W1"][i];
        let w = b.wire(pw, (&xs[i], "b"), (&m, mp));
        let core = ["BN", "BK", "GY"][i];
        b.wire_mut(pw, &w).core = Some(CoreRef {
            cable: cid.clone(),
            core: core.into(),
        });
        power.push(w);
    }
    for w in &power {
        let w = b.wire_mut(pw, w);
        w.cross_section = "1.5".into();
        w.colour = "BK".into();
    }
    let l1b = b.sym(pw, "potential", 220.0, 35.0, None, "L1");
    let n = b.sym(pw, "potential", 230.0, 35.0, None, "N");
    let f = b.sym(pw, "breaker_1", 220.0, 70.0, Some(&f1), "");
    let t = b.sym(pw, "psu", 225.0, 120.0, Some(&t1), "");
    let p24 = b.sym(pw, "link", 220.0, 160.0, None, "24V");
    let p0 = b.sym(pw, "link", 230.0, 160.0, None, "0V");
    b.wire(pw, (&l1b, "P"), (&f, "1"));
    b.wire(pw, (&f, "2"), (&t, "L"));
    b.wire(pw, (&n, "P"), (&t, "N"));
    b.wire(pw, (&t, "+"), (&p24, "P"));
    b.wire(pw, (&t, "-"), (&p0, "P"));

    let c = b.page("3", PageType::Circuit, "Control circuit");
    let a24 = b.sym(c, "link", 60.0, 25.0, None, "24V");
    b.p.pages[c].symbols.last_mut().unwrap().rot = 180;
    let qa = b.sym(c, "contact_no", 60.0, 50.0, Some(&q1), "");
    let sa = b.sym(c, "pushbutton_nc", 60.0, 80.0, Some(&s1), "");
    let j1 = b.sym(c, "junction", 60.0, 100.0, None, "");
    let sb = b.sym(c, "pushbutton_no", 60.0, 120.0, Some(&s2), "");
    let j2 = b.sym(c, "junction", 60.0, 140.0, None, "");
    let kh = b.sym(c, "contact_no", 80.0, 120.0, Some(&k1), "");
    let kc = b.sym(c, "coil", 60.0, 170.0, Some(&k1), "");
    let a0 = b.sym(c, "link", 60.0, 205.0, None, "0V");
    let b24 = b.sym(c, "link", 140.0, 25.0, None, "24V");
    b.p.pages[c].symbols.last_mut().unwrap().rot = 180;
    let kn = b.sym(c, "contact_nc", 140.0, 60.0, Some(&k1), "");
    let h = b.sym(c, "lamp", 140.0, 110.0, Some(&h1), "");
    let b0 = b.sym(c, "link", 140.0, 205.0, None, "0V");
    b.wire(c, (&a24, "P"), (&qa, "13"));
    b.wire(c, (&qa, "14"), (&sa, "11"));
    b.wire(c, (&sa, "12"), (&j1, "J"));
    b.wire(c, (&j1, "J"), (&sb, "13"));
    b.wire(c, (&sb, "14"), (&j2, "J"));
    let hw1 = b.wire(c, (&j1, "J"), (&kh, "13"));
    let hw2 = b.wire(c, (&j2, "J"), (&kh, "14"));
    b.wire_mut(c, &hw1).bend_h = true;
    b.wire_mut(c, &hw2).bend_h = true;
    b.wire(c, (&j2, "J"), (&kc, "A1"));
    b.wire(c, (&kc, "A2"), (&a0, "P"));
    b.wire(c, (&b24, "P"), (&kn, "21"));
    b.wire(c, (&kn, "22"), (&h, "X1"));
    b.wire(c, (&h, "X2"), (&b0, "P"));
    for w in b.p.pages[c].wires.iter_mut() {
        w.cross_section = "0.75".into();
        w.colour = "DBU".into();
    }

    let tp = b.page("4", PageType::Terminal, "Terminal diagram -X1");
    b.p.pages[tp].strip = x1.clone();

    let pr = b.page("5", PageType::Principle, "Principle: motor control");
    let bx1 = b.sym(pr, "box", 80.0, 60.0, None, "Supply 400 V");
    let bx2 = b.sym(pr, "box", 80.0, 100.0, Some(&q1), "");
    let bx3 = b.sym(pr, "box", 80.0, 140.0, Some(&k1), "");
    let bx4 = b.sym(pr, "ov_motor", 80.0, 180.0, Some(&m1), "");
    b.wire(pr, (&bx1, "2"), (&bx2, "1"));
    b.wire(pr, (&bx2, "2"), (&bx3, "1"));
    b.wire(pr, (&bx3, "2"), (&bx4, "1"));

    let _ = number(&mut b.p, Mode::All);
    b.p
}
