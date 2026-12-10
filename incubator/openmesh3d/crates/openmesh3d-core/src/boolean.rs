use crate::error::{Error, Result};
use crate::mesh::Mesh;
use crate::repair::weld_map;
use crate::topo::Topo;
use boolmesh::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Op {
    Union,
    Difference,
    Intersection,
}

impl Op {
    pub fn parse(s: &str) -> Option<Op> {
        match s {
            "union" => Some(Op::Union),
            "difference" => Some(Op::Difference),
            "intersection" => Some(Op::Intersection),
            _ => None,
        }
    }
}

pub fn closed_manifold(m: &Mesh) -> bool {
    if m.nf() == 0 {
        return false;
    }
    let t = Topo::build(m);
    (0..t.edges.len()).all(|e| t.edges[e].count == 2 && t.is_consistent(e))
}

pub fn boolean(a: &Mesh, b: &Mesh, op: Op) -> Result<Mesh> {
    for (name, m) in [("a", a), ("b", b)] {
        if !closed_manifold(m) {
            return Err(Error::new(
                "boolean_needs_closed",
                "Boolean operations need closed, manifold, consistently oriented meshes",
            )
            .with("operand", name));
        }
        if m.signed_volume() <= 0.0 {
            return Err(Error::new(
                "boolean_needs_outward",
                "Normals must point outward (positive volume)",
            )
            .with("operand", name));
        }
    }
    let to = |m: &Mesh| -> (Vec<f64>, Vec<usize>) {
        (
            m.v.iter().flat_map(|p| p.iter().copied()).collect(),
            m.f.iter()
                .flat_map(|t| t.iter().map(|&i| i as usize))
                .collect(),
        )
    };
    let (pa, ia) = to(a);
    let (pb, ib) = to(b);
    let opt = match op {
        Op::Union => OpType::Add,
        Op::Difference => OpType::Subtract,
        Op::Intersection => OpType::Intersect,
    };
    let res = std::panic::catch_unwind(
        move || -> std::result::Result<(Vec<[f64; 3]>, Vec<[u32; 3]>), String> {
            let ma = Manifold::new(&pa, &ia)?;
            let mb = Manifold::new(&pb, &ib)?;
            let r = compute_boolean(&ma, &mb, opt)?;
            let v: Vec<[f64; 3]> = r.ps.iter().map(|p| [p.x, p.y, p.z]).collect();
            let idx: Vec<u32> = r.hs.iter().map(|h| h.tail as u32).collect();
            let f = idx.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect();
            Ok((v, f))
        },
    );
    let (v, f) = match res {
        Ok(Ok(x)) => x,
        Ok(Err(e)) => {
            return Err(Error::new(
                "boolean_failed",
                format!("Boolean operation failed: {e}"),
            ))
        }
        Err(_) => {
            return Err(Error::new(
                "boolean_failed",
                "Boolean operation failed (internal error in the boolean library)",
            ))
        }
    };
    let mut m = Mesh::new(v, f);
    m.validate()?;
    let mut w = weld_map(&m, 0.0);
    w.apply(&mut m);
    Ok(m)
}
