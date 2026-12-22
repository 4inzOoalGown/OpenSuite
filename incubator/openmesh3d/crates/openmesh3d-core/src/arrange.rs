#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Item {
    pub key: usize,
    pub size: [f64; 3],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    pub key: usize,
    pub at: [f64; 2],
    pub turned: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Rect {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

impl Rect {
    fn overlaps(&self, o: &Rect) -> bool {
        self.x < o.x + o.w && o.x < self.x + self.w && self.y < o.y + o.h && o.y < self.y + self.h
    }
    fn holds(&self, o: &Rect) -> bool {
        o.x >= self.x
            && o.y >= self.y
            && o.x + o.w <= self.x + self.w
            && o.y + o.h <= self.y + self.h
    }
}

const SLACK: f64 = 1e-9;

pub fn fits_alone(size: [f64; 3], build: [f64; 3], turn: bool) -> bool {
    let ok = |a: f64, b: f64| a <= b * (1.0 + SLACK);
    ok(size[2], build[2])
        && ((ok(size[0], build[0]) && ok(size[1], build[1]))
            || (turn && ok(size[1], build[0]) && ok(size[0], build[1])))
}

fn pack(items: &[Item], bed: [f64; 2], gap: f64, turn: bool) -> Vec<Placed> {
    let mut free = vec![Rect {
        x: 0.0,
        y: 0.0,
        w: (bed[0] + gap) * (1.0 + SLACK),
        h: (bed[1] + gap) * (1.0 + SLACK),
    }];
    let mut out = vec![];
    for it in items {
        let mut best: Option<([f64; 2], Rect, bool)> = None;
        for t in [false, true] {
            if t && !turn {
                continue;
            }
            let (w, h) = if t {
                (it.size[1] + gap, it.size[0] + gap)
            } else {
                (it.size[0] + gap, it.size[1] + gap)
            };
            for f in &free {
                if w > f.w || h > f.h {
                    continue;
                }
                let score = [f.y + h, f.x + w];
                if best.as_ref().map(|b| score < b.0).unwrap_or(true) {
                    best = Some((
                        score,
                        Rect {
                            x: f.x,
                            y: f.y,
                            w,
                            h,
                        },
                        t,
                    ));
                }
            }
        }
        let Some((_, r, t)) = best else { continue };
        out.push(Placed {
            key: it.key,
            at: [r.x, r.y],
            turned: t,
        });
        let mut next: Vec<Rect> = Vec::with_capacity(free.len() + 4);
        for f in free {
            if !f.overlaps(&r) {
                next.push(f);
                continue;
            }
            if r.x > f.x {
                next.push(Rect { w: r.x - f.x, ..f });
            }
            if r.x + r.w < f.x + f.w {
                next.push(Rect {
                    x: r.x + r.w,
                    w: f.x + f.w - r.x - r.w,
                    ..f
                });
            }
            if r.y > f.y {
                next.push(Rect { h: r.y - f.y, ..f });
            }
            if r.y + r.h < f.y + f.h {
                next.push(Rect {
                    y: r.y + r.h,
                    h: f.y + f.h - r.y - r.h,
                    ..f
                });
            }
        }
        let mut keep = vec![true; next.len()];
        for i in 0..next.len() {
            for j in 0..next.len() {
                if i != j && keep[i] && keep[j] && next[j].holds(&next[i]) {
                    keep[i] = false;
                }
            }
        }
        let mut k = keep.iter();
        next.retain(|_| *k.next().unwrap());
        free = next;
    }
    out
}

/// Lower-left corners on a bed centred at the origin; items that do not fit are left out
pub fn arrange(items: &[Item], build: [f64; 3], gap: f64, turn: bool) -> Vec<Placed> {
    let fit: Vec<Item> = items
        .iter()
        .copied()
        .filter(|i| fits_alone(i.size, build, turn))
        .collect();
    let bed = [build[0], build[1]];
    let keys: [fn(&Item) -> f64; 3] = [
        |i| i.size[0].max(i.size[1]),
        |i| i.size[0] * i.size[1],
        |i| i.size[1],
    ];
    let mut best: Vec<Placed> = vec![];
    for k in keys {
        let mut l = fit.clone();
        l.sort_by(|a, b| k(b).total_cmp(&k(a)).then(a.key.cmp(&b.key)));
        let p = pack(&l, bed, gap, turn);
        if p.len() > best.len() {
            best = p;
        }
        if best.len() == fit.len() {
            break;
        }
    }
    let mut hi = [0.0f64; 2];
    for p in &best {
        let s = fit.iter().find(|i| i.key == p.key).unwrap().size;
        let (w, h) = if p.turned { (s[1], s[0]) } else { (s[0], s[1]) };
        hi = [hi[0].max(p.at[0] + w), hi[1].max(p.at[1] + h)];
    }
    for p in best.iter_mut() {
        p.at = [p.at[0] - hi[0] / 2.0, p.at[1] - hi[1] / 2.0];
    }
    best
}
