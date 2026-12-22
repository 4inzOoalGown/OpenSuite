use crate::library::{library, SymbolDef};
use crate::model::{End, Page, Sym, Wire};

pub const PAGE_W: f64 = 420.0;
pub const PAGE_H: f64 = 297.0;
pub const FRAME_X0: f64 = 10.0;
pub const FRAME_X1: f64 = 410.0;
pub const FRAME_Y0: f64 = 10.0;
pub const FRAME_Y1: f64 = 287.0;
pub const RULER_H: f64 = 5.0;
pub const TITLE_H: f64 = 25.0;
pub const COLUMNS: u32 = 10;

pub fn column_of(x: f64) -> u32 {
    let w = (FRAME_X1 - FRAME_X0) / COLUMNS as f64;
    (((x - FRAME_X0) / w).floor() as i64 + 1).clamp(1, COLUMNS as i64) as u32
}

pub fn norm_rot(r: i32) -> i32 {
    r.rem_euclid(360) / 90 * 90
}

pub fn rotate(x: f64, y: f64, rot: i32) -> (f64, f64) {
    match norm_rot(rot) {
        90 => (-y, x),
        180 => (-x, -y),
        270 => (y, -x),
        _ => (x, y),
    }
}

pub fn place(s: &Sym, x: f64, y: f64) -> (f64, f64) {
    let (a, b) = rotate(x, y, s.rot);
    (round(s.x + a), round(s.y + b))
}

pub fn round(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

pub fn pin_pos(s: &Sym, def: &SymbolDef, pin: &str) -> Option<(f64, f64)> {
    def.pin(pin).map(|p| place(s, p.x, p.y))
}

pub fn end_pos(page: &Page, e: &End) -> Option<(f64, f64)> {
    match e {
        End::Free { x, y } => Some((*x, *y)),
        End::Pin { sym, pin } => {
            let s = page.symbols.iter().find(|s| &s.id == sym)?;
            pin_pos(s, library().symbol(&s.symbol)?, pin)
        }
    }
}

pub fn route(a: (f64, f64), b: (f64, f64), bend_h: bool) -> Vec<(f64, f64)> {
    if (a.0 - b.0).abs() < 1e-6 || (a.1 - b.1).abs() < 1e-6 {
        vec![a, b]
    } else if bend_h {
        vec![a, (b.0, a.1), b]
    } else {
        vec![a, (a.0, b.1), b]
    }
}

pub fn label_point(pts: &[(f64, f64)]) -> (f64, f64, bool) {
    let mut best = (pts[0].0, pts[0].1, true);
    let mut len = -1.0;
    for w in pts.windows(2) {
        let l = (w[1].0 - w[0].0).abs() + (w[1].1 - w[0].1).abs();
        if l > len {
            len = l;
            let vertical = (w[1].0 - w[0].0).abs() < 1e-6;
            best = ((w[0].0 + w[1].0) / 2.0, (w[0].1 + w[1].1) / 2.0, vertical);
        }
    }
    best
}

pub fn wire_points(page: &Page, w: &Wire) -> Option<Vec<(f64, f64)>> {
    let a = end_pos(page, &w.a)?;
    let b = end_pos(page, &w.b)?;
    Some(route(a, b, w.bend_h))
}
