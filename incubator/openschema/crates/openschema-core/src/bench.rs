use crate::model::*;
use crate::sample::B;

pub fn generate(pages: usize, wires_per_page: usize) -> Project {
    let mut b = B::new("Generated benchmark project (synthetic)");
    let cols = 10usize;
    let chain = (wires_per_page / cols).max(2) - 1;
    let strip_kinds = ["terminal", "contact_no", "terminal", "contact_nc"];
    let mut devs: Vec<Vec<String>> = vec![];
    for p in 0..pages {
        devs.push(
            (0..cols)
                .map(|c| {
                    b.device(
                        "A1",
                        "C1",
                        &format!("K{}", p * cols + c + 1),
                        "gen-relay-2no2nc",
                    )
                })
                .collect(),
        );
    }
    let strips: Vec<String> = (0..pages)
        .map(|p| b.device("A1", "C1", &format!("X{}", p + 1), "gen-terminal-2.5"))
        .collect();
    for p in 0..pages {
        let pg = b.page(
            &(p + 1).to_string(),
            PageType::Circuit,
            &format!("Generated page {}", p + 1),
        );
        let mut term = 0;
        for c in 0..cols {
            let x = 30.0 + 40.0 * c as f64;
            let top = if p == 0 {
                b.sym(pg, "potential", x, 22.0, None, "24V")
            } else {
                let s = b.sym(pg, "link", x, 22.0, None, &format!("L{}.{}", p, c + 1));
                b.p.pages[pg].symbols.last_mut().unwrap().rot = 180;
                s
            };
            let mut prev = (top, "P".to_string());
            let mut contacts = 0usize;
            for i in 0..chain {
                let y = 40.0 + (i as f64) * (200.0 / chain as f64).min(23.0);
                let last = i + 1 == chain;
                let (sym, dev, name, a, z) = if last {
                    ("coil", Some(devs[p][c].clone()), String::new(), "A1", "A2")
                } else {
                    match strip_kinds[i % 4] {
                        "terminal" => {
                            term += 1;
                            (
                                "terminal",
                                Some(strips[p].clone()),
                                term.to_string(),
                                "a",
                                "b",
                            )
                        }
                        k => {
                            contacts += 1;
                            let d = devs[p][(c + contacts) % cols].clone();
                            if k == "contact_no" {
                                ("contact_no", Some(d), String::new(), "13", "14")
                            } else {
                                ("contact_nc", Some(d), String::new(), "21", "22")
                            }
                        }
                    }
                };
                let s = b.sym(pg, sym, x, y, dev.as_deref(), &name);
                b.wire(pg, (&prev.0, &prev.1), (&s, a));
                prev = (s, z.to_string());
            }
            let bottom = if p + 1 == pages {
                b.sym(pg, "potential", x, 255.0, None, "0V")
            } else {
                b.sym(pg, "link", x, 255.0, None, &format!("L{}.{}", p + 1, c + 1))
            };
            b.wire(pg, (&prev.0, &prev.1), (&bottom, "P"));
        }
    }
    b.p
}
