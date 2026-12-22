use crate::blocks::{make, Block, Selection};
use crate::model::*;
use crate::render::tr;
use crate::sample::B;

struct D {
    b: B,
    pg: usize,
}

impl D {
    fn new() -> D {
        let mut b = B::new("");
        let pg = b.page("1", PageType::Circuit, "");
        b.p.pages[pg].function.clear();
        b.p.pages[pg].location.clear();
        D { b, pg }
    }
    fn dev(&mut self, product: &str, component: &str) -> String {
        self.b.device("", "", product, component)
    }
    fn sym(&mut self, symbol: &str, x: f64, y: f64, dev: Option<&str>, name: &str) -> String {
        self.b.sym(self.pg, symbol, x, y, dev, name)
    }
    fn wire(&mut self, a: (&str, &str), b: (&str, &str)) {
        self.b.wire(self.pg, a, b);
    }
    fn wire_h(&mut self, a: (&str, &str), b: (&str, &str)) {
        let id = self.b.wire(self.pg, a, b);
        self.b.wire_mut(self.pg, &id).bend_h = true;
    }
    fn junction(&mut self, x: f64, y: f64) -> String {
        self.sym("junction", x, y, None, "")
    }
    fn text(&mut self, x: f64, y: f64, size: f64, text: &str) {
        let id = self.b.p.next_id("g");
        self.b.p.pages[self.pg].graphics.push(Graphic::Text {
            id,
            x,
            y,
            text: text.into(),
            size,
            rot: 0,
        });
    }
    fn frame(&mut self, x: f64, y: f64, w: f64, h: f64, title: &str) {
        let id = self.b.p.next_id("g");
        self.b.p.pages[self.pg].graphics.push(Graphic::Frame {
            id,
            x,
            y,
            w,
            h,
            title: title.into(),
        });
    }
    fn supply(&mut self, q: &str) -> String {
        let q = self.sym("breaker_3", 30.0, 50.0, Some(q), "");
        for (i, pin) in ["1", "3", "5"].into_iter().enumerate() {
            let x = 30.0 + 10.0 * i as f64;
            let l = self.sym("potential", x, 25.0, None, ["L1", "L2", "L3"][i]);
            self.wire((&l, "P"), (&q, pin));
        }
        q
    }
    fn block(self, id: &str, name: &str, description: &str) -> Block {
        let page = &self.b.p.pages[self.pg];
        let sel = Selection {
            symbols: page.symbols.iter().map(|s| s.id.clone()).collect(),
            wires: page.wires.iter().map(|s| s.id.clone()).collect(),
            graphics: page.graphics.iter().map(|s| s.id().to_string()).collect(),
        };
        let mut b = make(&self.b.p, &page.id, &sel).expect("built-in block");
        b.id = format!("builtin-{id}");
        b.name = name.into();
        b.description = description.into();
        b.example = true;
        b
    }
}

const OUT: [&str; 3] = ["2", "4", "6"];
const IN: [&str; 3] = ["1", "3", "5"];
const MOTOR: [&str; 3] = ["U1", "V1", "W1"];

fn title(lang: &str, en: &str, de: &str) -> String {
    if lang == "de" {
        format!("{de} (Beispiel)")
    } else {
        format!("{en} (example)")
    }
}

fn direct(lang: &str) -> Block {
    let mut d = D::new();
    let (q1, k1, m1) = (
        d.dev("Q1", "gen-mpcb-3p"),
        d.dev("K1", "gen-ct-3p-1no"),
        d.dev("M1", "gen-motor-3ph"),
    );
    let (s1, s2) = (d.dev("S1", "gen-pb-nc"), d.dev("S2", "gen-pb-no"));
    let q = d.supply(&q1);
    let k = d.sym("contact_power_3", 30.0, 90.0, Some(&k1), "");
    let m = d.sym("motor_3", 40.0, 135.0, Some(&m1), "");
    for i in 0..3 {
        d.wire((&q, OUT[i]), (&k, IN[i]));
        d.wire((&k, OUT[i]), (&m, MOTOR[i]));
    }
    let p = d.sym("potential", 110.0, 25.0, None, "24V");
    let qa = d.sym("contact_no", 110.0, 40.0, Some(&q1), "");
    let stop = d.sym("pushbutton_nc", 110.0, 65.0, Some(&s1), "");
    let j1 = d.junction(110.0, 80.0);
    let start = d.sym("pushbutton_no", 110.0, 95.0, Some(&s2), "");
    let hold = d.sym("contact_no", 130.0, 95.0, Some(&k1), "");
    let j2 = d.junction(110.0, 110.0);
    let coil = d.sym("coil", 110.0, 130.0, Some(&k1), "");
    let zero = d.sym("potential", 95.0, 145.0, None, "0V");
    d.wire((&p, "P"), (&qa, "13"));
    d.wire((&qa, "14"), (&stop, "11"));
    d.wire((&stop, "12"), (&j1, "J"));
    d.wire((&j1, "J"), (&start, "13"));
    d.wire_h((&j1, "J"), (&hold, "13"));
    d.wire((&start, "14"), (&j2, "J"));
    d.wire_h((&j2, "J"), (&hold, "14"));
    d.wire((&j2, "J"), (&coil, "A1"));
    d.wire((&coil, "A2"), (&zero, "P"));
    d.frame(
        10.0,
        10.0,
        145.0,
        140.0,
        &title(lang, "Direct-on-line starter", "Direktstarter"),
    );
    d.block(
        "direct",
        tr(lang, "Direct-on-line motor starter", "Motor-Direktstarter"),
        tr(
            lang,
            "Generic example: breaker, contactor and motor with start/stop control at 24 V. Not dimensioned.",
            "Allgemeines Beispiel: Schalter, Schütz und Motor mit Ein/Aus-Steuerung an 24 V. Nicht dimensioniert.",
        ),
    )
}

struct Branch {
    x: f64,
    start: String,
    hold: String,
    own: String,
    lock: String,
}

fn head(d: &mut D, x: f64, q: &str, stop: &str) -> String {
    let p = d.sym("potential", x, 25.0, None, "24V");
    let qa = d.sym("contact_no", x, 40.0, Some(q), "");
    let stop = d.sym("pushbutton_nc", x, 65.0, Some(stop), "");
    let j = d.junction(x, 80.0);
    d.wire((&p, "P"), (&qa, "13"));
    d.wire((&qa, "14"), (&stop, "11"));
    d.wire((&stop, "12"), (&j, "J"));
    j
}

fn branch(d: &mut D, top: &str, br: &Branch) -> (String, String) {
    let side = d.junction(br.x + 20.0, 80.0);
    let start = d.sym("pushbutton_no", br.x, 95.0, Some(&br.start), "");
    let hold = d.sym("contact_no", br.x + 20.0, 95.0, Some(&br.hold), "");
    let j = d.junction(br.x, 110.0);
    let lock = d.sym("contact_nc", br.x, 125.0, Some(&br.lock), "");
    let coil = d.sym("coil", br.x, 150.0, Some(&br.own), "");
    d.wire((top, "J"), (&side, "J"));
    d.wire((top, "J"), (&start, "13"));
    d.wire((&side, "J"), (&hold, "13"));
    d.wire((&start, "14"), (&j, "J"));
    d.wire_h((&j, "J"), (&hold, "14"));
    d.wire((&j, "J"), (&lock, "21"));
    d.wire((&lock, "22"), (&coil, "A1"));
    (side, coil)
}

fn zero_rail(d: &mut D, coils: &[(String, f64)], y: f64) {
    let zero = d.sym("potential", coils[0].1 - 15.0, y, None, "0V");
    let mut last = (zero, "P");
    for (coil, x) in coils {
        let j = d.junction(*x, y);
        d.wire((&last.0, last.1), (&j, "J"));
        d.wire((coil, "A2"), (&j, "J"));
        last = (j, "J");
    }
}

fn reversing(lang: &str) -> Block {
    let mut d = D::new();
    let q1 = d.dev("Q1", "gen-mpcb-3p");
    let k1 = d.dev("K1", "gen-ct-3p-1no1nc");
    let k2 = d.dev("K2", "gen-ct-3p-1no1nc");
    let m1 = d.dev("M1", "gen-motor-3ph");
    let s1 = d.dev("S1", "gen-pb-nc");
    let s2 = d.dev("S2", "gen-pb-no");
    let s3 = d.dev("S3", "gen-pb-no");
    let q = d.supply(&q1);
    let a = d.sym("contact_power_3", 30.0, 105.0, Some(&k1), "");
    let b = d.sym("contact_power_3", 80.0, 105.0, Some(&k2), "");
    let m = d.sym("motor_3", 40.0, 160.0, Some(&m1), "");
    let mut low = vec![];
    for i in 0..3 {
        let x = 30.0 + 10.0 * i as f64;
        let top = d.junction(x, 70.0 + 5.0 * i as f64);
        d.wire((&q, OUT[i]), (&top, "J"));
        d.wire((&top, "J"), (&a, IN[i]));
        d.wire_h((&top, "J"), (&b, IN[i]));
        let bottom = d.junction(x, 125.0 + 5.0 * i as f64);
        d.wire((&a, OUT[i]), (&bottom, "J"));
        d.wire((&bottom, "J"), (&m, MOTOR[i]));
        low.push(bottom);
    }
    for i in 0..3 {
        d.wire((&b, OUT[i]), (&low[2 - i], "J"));
    }
    let top = head(&mut d, 150.0, &q1, &s1);
    let first = Branch {
        x: 150.0,
        start: s2,
        hold: k1.clone(),
        own: k1.clone(),
        lock: k2.clone(),
    };
    let second = Branch {
        x: 220.0,
        start: s3,
        hold: k2.clone(),
        own: k2,
        lock: k1,
    };
    let (side, c1) = branch(&mut d, &top, &first);
    let next = d.junction(220.0, 80.0);
    d.wire((&side, "J"), (&next, "J"));
    let (_, c2) = branch(&mut d, &next, &second);
    zero_rail(&mut d, &[(c1, 150.0), (c2, 220.0)], 170.0);
    d.frame(
        10.0,
        10.0,
        260.0,
        165.0,
        &title(lang, "Reversing starter", "Wendeschaltung"),
    );
    d.block(
        "reversing",
        tr(lang, "Reversing starter", "Wendeschaltung"),
        tr(
            lang,
            "Generic example: two contactors with contact interlock, start in both directions at 24 V. Not dimensioned.",
            "Allgemeines Beispiel: zwei Schütze mit Kontaktverriegelung, Start in beide Richtungen an 24 V. Nicht dimensioniert.",
        ),
    )
}

fn star_delta(lang: &str) -> Block {
    let mut d = D::new();
    let q1 = d.dev("Q1", "gen-mpcb-3p");
    let k1 = d.dev("K1", "gen-ct-3p-1no1nc");
    let k2 = d.dev("K2", "gen-ct-3p-1no1nc");
    let k3 = d.dev("K3", "gen-ct-3p-1no1nc");
    let k4 = d.dev("K4", "gen-relay-2no2nc");
    let m1 = d.dev("M1", "gen-motor-3ph");
    let x1 = d.dev("X1", "gen-terminal-2.5");
    let s1 = d.dev("S1", "gen-pb-nc");
    let s2 = d.dev("S2", "gen-pb-no");
    let q = d.supply(&q1);
    let line = d.sym("contact_power_3", 30.0, 105.0, Some(&k1), "");
    let delta = d.sym("contact_power_3", 80.0, 105.0, Some(&k2), "");
    let star = d.sym("contact_power_3", 130.0, 160.0, Some(&k3), "");
    let m = d.sym("motor_3", 40.0, 160.0, Some(&m1), "");
    for i in 0..3 {
        let step = 5.0 * i as f64;
        let top = d.junction(30.0 + 2.0 * step, 70.0 + step);
        d.wire((&q, OUT[i]), (&top, "J"));
        d.wire((&top, "J"), (&line, IN[i]));
        d.wire_h((&top, "J"), (&delta, IN[i]));
        d.wire((&line, OUT[i]), (&m, MOTOR[i]));
        let low = d.junction(80.0 + 2.0 * step, 125.0 + step);
        let end = d.sym(
            "terminal",
            80.0 + 2.0 * step,
            165.0 - 2.0 * step,
            Some(&x1),
            ["W2", "U2", "V2"][i],
        );
        d.wire((&delta, OUT[i]), (&low, "J"));
        d.wire((&low, "J"), (&end, "a"));
        d.wire_h((&low, "J"), (&star, IN[i]));
    }
    d.wire((&star, "2"), (&star, "4"));
    d.wire((&star, "4"), (&star, "6"));
    d.text(
        66.0,
        180.0,
        2.0,
        tr(
            lang,
            "U2, V2, W2: second winding\nends of the motor",
            "U2, V2, W2: zweite Wicklungs-\nenden des Motors",
        ),
    );
    let top = head(&mut d, 190.0, &q1, &s1);
    let side = d.junction(210.0, 80.0);
    let start = d.sym("pushbutton_no", 190.0, 95.0, Some(&s2), "");
    let hold = d.sym("contact_no", 210.0, 95.0, Some(&k1), "");
    d.wire((&top, "J"), (&start, "13"));
    d.wire((&top, "J"), (&side, "J"));
    d.wire((&side, "J"), (&hold, "13"));
    let xs = [190.0, 230.0, 270.0, 310.0];
    let mut rail = vec![d.junction(xs[0], 110.0)];
    d.wire((&start, "14"), (&rail[0], "J"));
    let join = d.junction(210.0, 110.0);
    d.wire((&rail[0], "J"), (&join, "J"));
    d.wire((&hold, "14"), (&join, "J"));
    let mut last = join;
    for x in &xs[1..] {
        let j = d.junction(*x, 110.0);
        d.wire((&last, "J"), (&j, "J"));
        last = j.clone();
        rail.push(j);
    }
    let mut coils = vec![];
    for (i, dev) in [&k1, &k4, &k3, &k2].into_iter().enumerate() {
        let coil = d.sym("coil", xs[i], 180.0, Some(dev), "");
        if i < 2 {
            d.wire((&rail[i], "J"), (&coil, "A1"));
        } else {
            let (timed, pins, other) = if i == 2 {
                ("contact_nc", ("21", "22"), &k2)
            } else {
                ("contact_no", ("13", "14"), &k3)
            };
            let t = d.sym(timed, xs[i], 125.0, Some(&k4), "");
            let lock = d.sym("contact_nc", xs[i], 150.0, Some(other), "");
            d.wire((&rail[i], "J"), (&t, pins.0));
            d.wire((&t, pins.1), (&lock, "21"));
            d.wire((&lock, "22"), (&coil, "A1"));
        }
        coils.push((coil, xs[i]));
    }
    zero_rail(&mut d, &coils, 205.0);
    d.text(
        232.0,
        160.0,
        2.0,
        tr(
            lang,
            "Time relay, both\ncontacts delayed",
            "Zeitrelais, beide\nKontakte verzögert",
        ),
    );
    d.frame(
        10.0,
        10.0,
        335.0,
        200.0,
        &title(lang, "Star-delta starter", "Stern-Dreieck-Anlauf"),
    );
    d.block(
        "star-delta",
        tr(lang, "Star-delta starter", "Stern-Dreieck-Anlauf"),
        tr(
            lang,
            "Generic example with a time relay. The motor symbol has three connections, so the second winding ends are drawn as terminals U2, V2, W2. Not dimensioned.",
            "Allgemeines Beispiel mit Zeitrelais. Das Motorsymbol hat drei Anschlüsse, darum sind die zweiten Wicklungsenden als Klemmen U2, V2, W2 gezeichnet. Nicht dimensioniert.",
        ),
    )
}

fn light(lang: &str) -> Block {
    let mut d = D::new();
    let f1 = d.dev("F1", "gen-mcb-1p");
    let s1 = d.dev("S1", "gen-pb-no");
    let h1 = d.dev("H1", "gen-lamp-24v");
    let p = d.sym("potential", 40.0, 25.0, None, "24V");
    let f = d.sym("breaker_1", 40.0, 40.0, Some(&f1), "");
    let s = d.sym("pushbutton_no", 40.0, 65.0, Some(&s1), "");
    let h = d.sym("lamp", 40.0, 90.0, Some(&h1), "");
    let z = d.sym("potential", 25.0, 105.0, None, "0V");
    d.wire((&p, "P"), (&f, "1"));
    d.wire((&f, "2"), (&s, "13"));
    d.wire((&s, "14"), (&h, "X1"));
    d.wire((&h, "X2"), (&z, "P"));
    d.frame(
        10.0,
        10.0,
        60.0,
        100.0,
        &title(lang, "Light with switch", "Licht mit Schalter"),
    );
    d.block(
        "light",
        tr(lang, "Light with switch", "Licht mit Schalter"),
        tr(
            lang,
            "Generic example at 24 V. The library has no latching switch, so a pushbutton symbol stands for it. Not dimensioned.",
            "Allgemeines Beispiel an 24 V. Die Bibliothek hat keinen rastenden Schalter, darum steht ein Taster-Symbol dafür. Nicht dimensioniert.",
        ),
    )
}

pub fn blocks(lang: &str) -> Vec<Block> {
    vec![direct(lang), star_delta(lang), reversing(lang), light(lang)]
}
