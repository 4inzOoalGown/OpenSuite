use crate::ifc::Model;
use crate::project::Transform;
use crate::step::{fmt_real, V};

pub fn transformed_copy(src: &[u8], m: &Model, t: &Transform) -> (String, usize) {
    let f = &m.file;
    let mut roots: Vec<(usize, usize, u64, String)> = Vec::new();
    for e in f.of_type("IFCLOCALPLACEMENT") {
        if e.args.first().map(V::is_null).unwrap_or(true) {
            let rel = e
                .args
                .get(1)
                .map(|v| v.to_string())
                .unwrap_or_else(|| "$".into());
            roots.push((e.span.0, e.span.1, e.id, rel));
        }
    }
    roots.sort_by_key(|r| r.0);
    let base = f.max_id() + 1;
    let k = m.unit.scale;
    let mx = t.matrix();
    let o = mx.origin();
    let (s, c) = t.rz_deg.to_radians().sin_cos();
    let new = format!(
        "/* OpenBIM transformed copy: translation ({}, {}, {}) m, rotation {} deg about Z */\n#{}=IFCCARTESIANPOINT(({},{},{}));\n#{}=IFCDIRECTION((0.,0.,1.));\n#{}=IFCDIRECTION(({},{},0.));\n#{}=IFCAXIS2PLACEMENT3D(#{},#{},#{});\n#{}=IFCLOCALPLACEMENT($,#{});\n",
        fmt_real(t.tx), fmt_real(t.ty), fmt_real(t.tz), fmt_real(t.rz_deg),
        base, fmt_real(o[0] / k), fmt_real(o[1] / k), fmt_real(o[2] / k),
        base + 1,
        base + 2, fmt_real(c), fmt_real(s),
        base + 3, base, base + 1, base + 2,
        base + 4, base + 3
    );
    let mut out = String::with_capacity(src.len() + new.len() + roots.len() * 8);
    let mut pos = 0;
    for (a, b, id, rel) in &roots {
        out.push_str(&String::from_utf8_lossy(&src[pos..*a]));
        out.push_str(&format!("#{id}=IFCLOCALPLACEMENT(#{},{rel});", base + 4));
        pos = *b;
    }
    let last = f
        .entities
        .iter()
        .map(|e| e.span.1)
        .max()
        .unwrap_or(pos)
        .max(pos);
    out.push_str(&String::from_utf8_lossy(&src[pos..last]));
    out.push('\n');
    out.push_str(&new);
    out.push_str(&String::from_utf8_lossy(&src[last..]));
    (out, roots.len())
}
