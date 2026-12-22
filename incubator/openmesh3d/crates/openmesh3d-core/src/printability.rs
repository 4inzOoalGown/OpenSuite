use crate::analysis::{analyze, AnalyzeOpts, Flags, Report};
use crate::measure::overhang;
use crate::mesh::Mesh;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct PrintOpts {
    pub min_wall_mm: f64,
    pub overhang_deg: f64,
    pub min_feature_mm: f64,
    pub build_mm: [f64; 3],
    pub max_overhang_percent: f64,
}

impl Default for PrintOpts {
    fn default() -> Self {
        PrintOpts {
            min_wall_mm: 0.8,
            overhang_deg: 45.0,
            min_feature_mm: 0.4,
            build_mm: [220.0, 220.0, 250.0],
            max_overhang_percent: 10.0,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Item {
    pub check: String,
    pub status: String,
    pub value: Option<f64>,
    pub limit: Option<f64>,
    pub count: Option<usize>,
    pub heuristic: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PrintReport {
    pub unit_mm: f64,
    pub items: Vec<Item>,
    pub verdict: String,
    pub overhang_faces: usize,
    pub thin_faces: usize,
}

fn item(
    check: &str,
    status: &str,
    value: Option<f64>,
    limit: Option<f64>,
    count: Option<usize>,
    heuristic: bool,
) -> Item {
    Item {
        check: check.into(),
        status: status.into(),
        value,
        limit,
        count,
        heuristic,
    }
}

pub fn check(m: &Mesh, unit_mm: f64, o: &PrintOpts) -> (PrintReport, Report, Flags, Vec<u32>) {
    let to_obj = |mm: f64| mm / unit_mm;
    let (rep, flags) = analyze(
        m,
        &AnalyzeOpts {
            min_wall: to_obj(o.min_wall_mm),
            ..Default::default()
        },
    );
    let mut items = vec![];
    let closed = rep.closed && rep.nonmanifold_edges == 0;
    items.push(item(
        "watertight",
        if closed { "ok" } else { "fail" },
        None,
        None,
        Some(rep.boundary_edges + rep.nonmanifold_edges),
        false,
    ));
    let orient_bad = rep.inconsistent_edges + rep.inward_shells;
    items.push(item(
        "orientation",
        if orient_bad == 0 { "ok" } else { "fail" },
        None,
        None,
        Some(orient_bad),
        false,
    ));
    let si = rep
        .self_intersections
        .as_ref()
        .map(|s| s.pairs)
        .unwrap_or(0);
    items.push(item(
        "self_intersections",
        if si == 0 { "ok" } else { "warn" },
        None,
        None,
        Some(si),
        false,
    ));
    let degen = rep.degenerate_faces + rep.duplicate_faces;
    items.push(item(
        "degenerate",
        if degen == 0 { "ok" } else { "warn" },
        None,
        None,
        Some(degen),
        false,
    ));
    let (tw_status, tw_val, tw_count) = match &rep.thin_wall {
        Some(t) if t.hits > 0 => (
            if t.below == 0 { "ok" } else { "warn" },
            t.min.map(|x| x * unit_mm),
            t.below,
        ),
        _ => ("unavailable", None, 0),
    };
    items.push(item(
        "min_wall",
        tw_status,
        tw_val,
        Some(o.min_wall_mm),
        Some(tw_count),
        true,
    ));
    let small = rep
        .shell_list
        .iter()
        .filter(|s| s.bbox.size.iter().fold(0.0f64, |a, x| a.max(*x)) * unit_mm < o.min_feature_mm)
        .count();
    let thin_feat = rep
        .thin_wall
        .as_ref()
        .map(|t| {
            t.min
                .map(|x| x * unit_mm < o.min_feature_mm)
                .unwrap_or(false)
        })
        .unwrap_or(false);
    items.push(item(
        "min_feature",
        if small == 0 && !thin_feat {
            "ok"
        } else {
            "warn"
        },
        None,
        Some(o.min_feature_mm),
        Some(small),
        true,
    ));
    let (ov, ov_faces) = overhang(m, o.overhang_deg);
    let pct = if ov.total_area > 0.0 {
        100.0 * ov.area / ov.total_area
    } else {
        0.0
    };
    items.push(item(
        "overhang",
        if pct <= o.max_overhang_percent {
            "ok"
        } else {
            "warn"
        },
        Some(pct),
        Some(o.max_overhang_percent),
        Some(ov.faces),
        true,
    ));
    let size = rep.bbox.as_ref().map(|b| b.size).unwrap_or([0.0; 3]);
    let fits = (0..3).all(|i| size[i] * unit_mm <= o.build_mm[i] + 1e-9);
    let maxr = (0..3)
        .map(|i| {
            if o.build_mm[i] > 0.0 {
                size[i] * unit_mm / o.build_mm[i]
            } else {
                f64::INFINITY
            }
        })
        .fold(0.0, f64::max);
    items.push(item(
        "build_volume",
        if fits { "ok" } else { "fail" },
        Some(maxr * 100.0),
        Some(100.0),
        None,
        false,
    ));
    let minz = rep.bbox.as_ref().map(|b| b.min[2]).unwrap_or(0.0) * unit_mm;
    items.push(item(
        "on_bed",
        if minz.abs() <= 1e-6 { "ok" } else { "warn" },
        Some(minz),
        Some(0.0),
        None,
        false,
    ));
    let verdict = if items.iter().any(|i| i.status == "fail") {
        "fail"
    } else if items.iter().any(|i| i.status == "warn") {
        "warn"
    } else {
        "ok"
    };
    let thin_faces = flags.thin.len();
    (
        PrintReport {
            unit_mm,
            items,
            verdict: verdict.into(),
            overhang_faces: ov_faces.len(),
            thin_faces,
        },
        rep,
        flags,
        ov_faces,
    )
}
