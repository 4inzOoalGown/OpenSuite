use crate::geom::*;
use crate::step::{Entity, StepFile, V};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Unit {
    pub name: String,
    pub scale: f64,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct MapConversion {
    pub eastings: f64,
    pub northings: f64,
    pub orthogonal_height: f64,
    pub x_axis_abscissa: Option<f64>,
    pub x_axis_ordinate: Option<f64>,
    pub scale: Option<f64>,
    pub rotation_deg: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ProjectedCrs {
    pub name: String,
    pub description: Option<String>,
    pub geodetic_datum: Option<String>,
    pub vertical_datum: Option<String>,
    pub map_projection: Option<String>,
    pub map_zone: Option<String>,
    pub map_unit: Option<String>,
    pub map_unit_scale: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Crs {
    pub map_conversion: Option<MapConversion>,
    pub projected_crs: Option<ProjectedCrs>,
    pub site_ref_latitude: Option<f64>,
    pub site_ref_longitude: Option<f64>,
    pub site_ref_elevation: Option<f64>,
    pub site_placement: Option<P3>,
    pub true_north_deg: Option<f64>,
    pub world_origin: Option<P3>,
    pub context_precision: Option<f64>,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpatialNode {
    pub id: u64,
    pub guid: String,
    pub ty: String,
    pub name: String,
    pub long_name: Option<String>,
    pub elevation: Option<f64>,
    pub parent: Option<usize>,
    pub children: Vec<usize>,
    pub elements: Vec<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct GeomInfo {
    pub kind: String,
    pub items: Vec<String>,
    pub unsupported: Vec<String>,
    pub notes: Vec<String>,
    pub triangles: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Element {
    pub id: u64,
    pub guid: String,
    pub ty: String,
    pub category: String,
    pub discipline: String,
    pub name: String,
    pub object_type: Option<String>,
    pub tag: Option<String>,
    pub predefined: Option<String>,
    pub type_name: Option<String>,
    pub spatial: Option<usize>,
    pub storey: Option<usize>,
    pub host: Option<u32>,
    pub geom: GeomInfo,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Prop {
    pub set: String,
    pub name: String,
    pub value: String,
    pub kind: String,
}

pub struct Model {
    pub file: StepFile,
    pub schema: String,
    pub unit: Unit,
    pub area_scale: f64,
    pub volume_scale: f64,
    pub crs: Crs,
    pub spatial: Vec<SpatialNode>,
    pub elements: Vec<Element>,
    pub meshes: Vec<Tri>,
    pub openings: Vec<(u32, Aabb)>,
    pub fills: HashSet<(u32, u32)>,
    pub warnings: Vec<String>,
    pub prop_index: HashMap<u64, Vec<u64>>,
    pub type_of: HashMap<u64, u64>,
    pub material_of: HashMap<u64, u64>,
    pub placements: HashMap<u64, Mat4>,
    pub elem_index: HashMap<u64, u32>,
}

pub const SUPPORTED_SCHEMAS: &[&str] = &["IFC2X3", "IFC4"];

pub fn discipline(cat: &str) -> &'static str {
    match cat {
        "IFCCOLUMN"
        | "IFCBEAM"
        | "IFCMEMBER"
        | "IFCPLATE"
        | "IFCFOOTING"
        | "IFCPILE"
        | "IFCREINFORCINGBAR"
        | "IFCREINFORCINGMESH"
        | "IFCTENDON"
        | "IFCSTRUCTURALMEMBER" => "structural",
        "IFCDUCTSEGMENT"
        | "IFCDUCTFITTING"
        | "IFCAIRTERMINAL"
        | "IFCDAMPER"
        | "IFCFAN"
        | "IFCUNITARYEQUIPMENT"
        | "IFCAIRTOAIRHEATRECOVERY"
        | "IFCCOIL"
        | "IFCDUCTSILENCER"
        | "IFCFILTER"
        | "IFCBOILER"
        | "IFCCHILLER"
        | "IFCPUMP"
        | "IFCSPACEHEATER"
        | "IFCPIPESEGMENT"
        | "IFCPIPEFITTING"
        | "IFCVALVE"
        | "IFCSANITARYTERMINAL"
        | "IFCTANK"
        | "IFCFLOWTERMINAL"
        | "IFCFLOWSEGMENT"
        | "IFCFLOWFITTING"
        | "IFCFLOWCONTROLLER"
        | "IFCFLOWMOVINGDEVICE"
        | "IFCENERGYCONVERSIONDEVICE"
        | "IFCDISTRIBUTIONFLOWELEMENT"
        | "IFCDISTRIBUTIONELEMENT"
        | "IFCFLOWSTORAGEDEVICE"
        | "IFCFLOWTREATMENTDEVICE" => "mep_hvac",
        "IFCCABLECARRIERSEGMENT"
        | "IFCCABLECARRIERFITTING"
        | "IFCCABLESEGMENT"
        | "IFCCABLEFITTING"
        | "IFCLIGHTFIXTURE"
        | "IFCLAMP"
        | "IFCOUTLET"
        | "IFCSWITCHINGDEVICE"
        | "IFCELECTRICDISTRIBUTIONBOARD"
        | "IFCELECTRICAPPLIANCE"
        | "IFCJUNCTIONBOX"
        | "IFCPROTECTIVEDEVICE"
        | "IFCSENSOR"
        | "IFCALARM"
        | "IFCAUDIOVISUALAPPLIANCE"
        | "IFCCOMMUNICATIONSAPPLIANCE"
        | "IFCELECTRICGENERATOR"
        | "IFCTRANSFORMER" => "electrical",
        _ => "architectural",
    }
}

const GENERIC_FLOW: &[&str] = &[
    "IFCFLOWSEGMENT",
    "IFCFLOWFITTING",
    "IFCFLOWTERMINAL",
    "IFCFLOWCONTROLLER",
    "IFCFLOWMOVINGDEVICE",
    "IFCENERGYCONVERSIONDEVICE",
    "IFCFLOWSTORAGEDEVICE",
    "IFCFLOWTREATMENTDEVICE",
    "IFCDISTRIBUTIONFLOWELEMENT",
    "IFCDISTRIBUTIONCONTROLELEMENT",
    "IFCBUILDINGELEMENTPROXY",
];

const SPATIAL: &[&str] = &[
    "IFCPROJECT",
    "IFCSITE",
    "IFCBUILDING",
    "IFCBUILDINGSTOREY",
    "IFCSPACE",
];

pub fn s(v: Option<&V>) -> Option<String> {
    v.and_then(V::as_str)
        .map(str::to_string)
        .filter(|x| !x.is_empty())
}

fn display(v: &V) -> String {
    match v {
        V::Null | V::Derived => String::new(),
        V::Int(i) => i.to_string(),
        V::Real(r) => {
            let t = format!("{:.6}", r);
            let t = t.trim_end_matches('0').trim_end_matches('.').to_string();
            if t == "-0" {
                "0".into()
            } else {
                t
            }
        }
        V::Str(s) => s.clone(),
        V::Enum(e) => match e.as_str() {
            "T" => "true".into(),
            "F" => "false".into(),
            "U" => "unknown".into(),
            _ => e.clone(),
        },
        V::Ref(r) => format!("#{r}"),
        V::Bin(b) => b.clone(),
        V::List(l) => l.iter().map(display).collect::<Vec<_>>().join(", "),
        V::Typed(_, a) => a.iter().map(display).collect::<Vec<_>>().join(", "),
    }
}

fn value_kind(v: &V) -> String {
    match v {
        V::Typed(t, _) => t.trim_start_matches("IFC").to_ascii_lowercase(),
        V::Int(_) => "integer".into(),
        V::Real(_) => "real".into(),
        V::Str(_) => "text".into(),
        V::Enum(_) => "enum".into(),
        _ => String::new(),
    }
}

pub struct Ctx<'a> {
    pub f: &'a StepFile,
    pub scale: f64,
    pub segs: usize,
    pub placements: HashMap<u64, Mat4>,
    pub geom_cache: HashMap<u64, (Tri, GeomInfo)>,
}

impl<'a> Ctx<'a> {
    fn e(&self, id: u64) -> Option<&'a Entity> {
        self.f.get(id)
    }
    fn t(&self, e: &Entity) -> &'a str {
        let f: &'a StepFile = self.f;
        f.type_name(e)
    }
    fn point(&self, v: Option<&V>) -> Option<P3> {
        let e = self.e(v?.as_ref()?)?;
        let c = e.args.first()?.f64s();
        Some([
            c.first().copied()? * self.scale,
            c.get(1).copied().unwrap_or(0.0) * self.scale,
            c.get(2).copied().unwrap_or(0.0) * self.scale,
        ])
    }
    fn dir(&self, v: Option<&V>) -> Option<P3> {
        let e = self.e(v?.as_ref()?)?;
        let c = e.args.first()?.f64s();
        Some([
            c.first().copied()?,
            c.get(1).copied().unwrap_or(0.0),
            c.get(2).copied().unwrap_or(0.0),
        ])
    }
    pub fn axis3(&self, v: Option<&V>) -> Mat4 {
        let Some(e) = v.and_then(V::as_ref).and_then(|id| self.e(id)) else {
            return Mat4::IDENTITY;
        };
        match self.t(e) {
            "IFCAXIS2PLACEMENT3D" => {
                let o = self.point(e.args.first()).unwrap_or([0.; 3]);
                let (x, y, z) = frame(self.dir(e.args.get(1)), self.dir(e.args.get(2)));
                Mat4::from_axes(x, y, z, o)
            }
            "IFCAXIS2PLACEMENT2D" => {
                let o = self.point(e.args.first()).unwrap_or([0.; 3]);
                let (x, y, z) = frame(Some([0., 0., 1.]), self.dir(e.args.get(1)));
                Mat4::from_axes(x, y, z, o)
            }
            _ => Mat4::IDENTITY,
        }
    }
    pub fn placement(&mut self, id: u64, depth: u32) -> Mat4 {
        if let Some(m) = self.placements.get(&id) {
            return *m;
        }
        let Some(e) = self.e(id) else {
            return Mat4::IDENTITY;
        };
        let m = if self.t(e) == "IFCLOCALPLACEMENT" && depth < 64 {
            let parent = e
                .args
                .first()
                .and_then(V::as_ref)
                .map(|p| self.placement(p, depth + 1))
                .unwrap_or(Mat4::IDENTITY);
            parent.mul(&self.axis3(e.args.get(1)))
        } else {
            Mat4::IDENTITY
        };
        self.placements.insert(id, m);
        m
    }
    fn points2(&self, v: &V) -> Vec<P2> {
        v.refs()
            .iter()
            .filter_map(|&r| {
                let c = self.e(r)?.args.first()?.f64s();
                Some([c.first()? * self.scale, c.get(1)? * self.scale])
            })
            .collect()
    }
    fn curve2(&self, id: u64, info: &mut GeomInfo) -> Option<Vec<P2>> {
        let e = self.e(id)?;
        match self.t(e) {
            "IFCPOLYLINE" => Some(self.points2(e.args.first()?)),
            "IFCINDEXEDPOLYCURVE" => {
                let pl = self.e(e.args.first()?.as_ref()?)?;
                let coords: Vec<P2> = pl
                    .args
                    .first()?
                    .as_list()
                    .iter()
                    .map(|p| {
                        let c = p.f64s();
                        [
                            c.first().copied().unwrap_or(0.0) * self.scale,
                            c.get(1).copied().unwrap_or(0.0) * self.scale,
                        ]
                    })
                    .collect();
                let at = |i: i64| coords.get((i - 1).max(0) as usize).copied();
                let segs = e
                    .args
                    .get(1)
                    .map(|s| s.as_list().to_vec())
                    .unwrap_or_default();
                if segs.is_empty() {
                    return Some(coords);
                }
                let mut out: Vec<P2> = Vec::new();
                for sg in segs {
                    let V::Typed(k, a) = sg else { continue };
                    let ix: Vec<i64> = a
                        .first()
                        .map(|l| l.as_list().iter().filter_map(V::as_i64).collect())
                        .unwrap_or_default();
                    if k == "IFCARCINDEX" && ix.len() == 3 {
                        let (Some(p1), Some(p2), Some(p3)) = (at(ix[0]), at(ix[1]), at(ix[2]))
                        else {
                            continue;
                        };
                        out.extend(arc3(p1, p2, p3, self.segs));
                        info.notes.push("arc_tessellated".into());
                    } else {
                        for i in ix {
                            if let Some(p) = at(i) {
                                out.push(p);
                            }
                        }
                    }
                }
                Some(out)
            }
            "IFCCIRCLE" => {
                info.notes.push("arc_tessellated".into());
                let m = self.axis3(e.args.first());
                let r = e.args.get(1)?.as_f64()? * self.scale;
                Some(
                    circle(r, self.segs)
                        .iter()
                        .map(|p| {
                            let q = m.apply([p[0], p[1], 0.0]);
                            [q[0], q[1]]
                        })
                        .collect(),
                )
            }
            "IFCCOMPOSITECURVE" => {
                let mut out = Vec::new();
                for sid in e.args.first()?.refs() {
                    let sg = self.e(sid)?;
                    let pc = sg.args.get(2)?.as_ref()?;
                    let mut pts = self.curve2(pc, info)?;
                    if sg.args.get(1).and_then(V::as_enum) == Some("F") {
                        pts.reverse();
                    }
                    out.extend(pts);
                }
                Some(out)
            }
            other => {
                info.unsupported.push(other.to_string());
                None
            }
        }
    }
    pub fn profile(&self, id: u64, info: &mut GeomInfo) -> Option<Profile> {
        let e = self.e(id)?;
        let ty = self.t(e);
        let a = &e.args;
        let num = |i: usize| a.get(i).and_then(V::as_f64).map(|x| x * self.scale);
        let pos = self.axis3(a.get(2));
        let place = |p: Profile| -> Profile {
            let f = |q: &P2| {
                let r = pos.apply([q[0], q[1], 0.0]);
                [r[0], r[1]]
            };
            Profile {
                outer: p.outer.iter().map(f).collect(),
                holes: p.holes.iter().map(|h| h.iter().map(f).collect()).collect(),
            }
        };
        let rect = |w: f64, h: f64| {
            vec![
                [-w / 2., -h / 2.],
                [w / 2., -h / 2.],
                [w / 2., h / 2.],
                [-w / 2., h / 2.],
            ]
        };
        let fillet = |i: usize, info: &mut GeomInfo| {
            if a.get(i).and_then(V::as_f64).unwrap_or(0.0) > 0.0 {
                info.notes.push("fillet_ignored".into());
            }
        };
        let p = match ty {
            "IFCRECTANGLEPROFILEDEF" => place(Profile {
                outer: rect(num(3)?, num(4)?),
                holes: vec![],
            }),
            "IFCROUNDEDRECTANGLEPROFILEDEF" => {
                info.notes.push("fillet_ignored".into());
                place(Profile {
                    outer: rect(num(3)?, num(4)?),
                    holes: vec![],
                })
            }
            "IFCRECTANGLEHOLLOWPROFILEDEF" => {
                let (w, h, t) = (num(3)?, num(4)?, num(5)?);
                fillet(6, info);
                fillet(7, info);
                place(Profile {
                    outer: rect(w, h),
                    holes: vec![rect(w - 2. * t, h - 2. * t)],
                })
            }
            "IFCCIRCLEPROFILEDEF" => {
                info.notes.push("arc_tessellated".into());
                place(Profile {
                    outer: circle(num(3)?, self.segs),
                    holes: vec![],
                })
            }
            "IFCCIRCLEHOLLOWPROFILEDEF" => {
                let (r, t) = (num(3)?, num(4)?);
                info.notes.push("arc_tessellated".into());
                place(Profile {
                    outer: circle(r, self.segs),
                    holes: vec![circle(r - t, self.segs)],
                })
            }
            "IFCISHAPEPROFILEDEF" => {
                let (w, d, tw, tf) = (num(3)?, num(4)?, num(5)?, num(6)?);
                fillet(7, info);
                let (x, y, h) = (w / 2., d / 2., tw / 2.);
                place(Profile {
                    outer: vec![
                        [-x, -y],
                        [x, -y],
                        [x, -y + tf],
                        [h, -y + tf],
                        [h, y - tf],
                        [x, y - tf],
                        [x, y],
                        [-x, y],
                        [-x, y - tf],
                        [-h, y - tf],
                        [-h, -y + tf],
                        [-x, -y + tf],
                    ],
                    holes: vec![],
                })
            }
            "IFCLSHAPEPROFILEDEF" => {
                let (d, w, t) = (num(3)?, num(4).unwrap_or(num(3)?), num(5)?);
                fillet(6, info);
                let (x, y) = (w / 2., d / 2.);
                place(Profile {
                    outer: vec![
                        [-x, -y],
                        [x, -y],
                        [x, -y + t],
                        [-x + t, -y + t],
                        [-x + t, y],
                        [-x, y],
                    ],
                    holes: vec![],
                })
            }
            "IFCUSHAPEPROFILEDEF" => {
                let (d, w, tw, tf) = (num(3)?, num(4)?, num(5)?, num(6)?);
                fillet(7, info);
                let (x, y) = (w / 2., d / 2.);
                place(Profile {
                    outer: vec![
                        [-x, -y],
                        [x, -y],
                        [x, -y + tf],
                        [-x + tw, -y + tf],
                        [-x + tw, y - tf],
                        [x, y - tf],
                        [x, y],
                        [-x, y],
                    ],
                    holes: vec![],
                })
            }
            "IFCTSHAPEPROFILEDEF" => {
                let (d, w, tw, tf) = (num(3)?, num(4)?, num(5)?, num(6)?);
                fillet(7, info);
                let (x, y, h) = (w / 2., d / 2., tw / 2.);
                place(Profile {
                    outer: vec![
                        [-h, -y],
                        [h, -y],
                        [h, y - tf],
                        [x, y - tf],
                        [x, y],
                        [-x, y],
                        [-x, y - tf],
                        [-h, y - tf],
                    ],
                    holes: vec![],
                })
            }
            "IFCARBITRARYCLOSEDPROFILEDEF" => Profile {
                outer: self.curve2(a.get(2)?.as_ref()?, info)?,
                holes: vec![],
            },
            "IFCARBITRARYPROFILEDEFWITHVOIDS" => {
                let outer = self.curve2(a.get(2)?.as_ref()?, info)?;
                let mut holes = Vec::new();
                for h in a.get(3).map(V::refs).unwrap_or_default() {
                    holes.push(self.curve2(h, info)?);
                }
                Profile { outer, holes }
            }
            "IFCDERIVEDPROFILEDEF" => {
                let parent = self.profile(a.get(2)?.as_ref()?, info)?;
                let m = self.cto(a.get(3));
                let f = |q: &P2| {
                    let r = m.apply([q[0], q[1], 0.0]);
                    [r[0], r[1]]
                };
                Profile {
                    outer: parent.outer.iter().map(f).collect(),
                    holes: parent
                        .holes
                        .iter()
                        .map(|h| h.iter().map(f).collect())
                        .collect(),
                }
            }
            other => {
                info.unsupported.push(other.to_string());
                return None;
            }
        };
        Some(p)
    }
    fn cto(&self, v: Option<&V>) -> Mat4 {
        let Some(e) = v.and_then(V::as_ref).and_then(|id| self.e(id)) else {
            return Mat4::IDENTITY;
        };
        let a = &e.args;
        let three = self.t(e).contains("3D");
        let x = self.dir(a.first()).unwrap_or([1., 0., 0.]);
        let y0 = self.dir(a.get(1));
        let o = self.point(a.get(2)).unwrap_or([0.; 3]);
        let s = a.get(3).and_then(V::as_f64).unwrap_or(1.0);
        let z0 = if three { self.dir(a.get(4)) } else { None };
        let (s2, s3) = if self.t(e).contains("NONUNIFORM") {
            let i = if three { 5 } else { 4 };
            (
                a.get(i).and_then(V::as_f64).unwrap_or(s),
                a.get(i + 1).and_then(V::as_f64).unwrap_or(s),
            )
        } else {
            (s, s)
        };
        let z = z0
            .or_else(|| y0.map(|y| cross(x, y)))
            .unwrap_or([0., 0., 1.]);
        let (xx, yy, zz) = frame(Some(z), Some(x));
        let yy = match y0 {
            Some(y) if !three => norm(y).unwrap_or(yy),
            _ => yy,
        };
        Mat4::from_axes(scale(xx, s), scale(yy, s2), scale(zz, s3), o)
    }
    fn loop3(&self, id: u64) -> Option<Vec<P3>> {
        let e = self.e(id)?;
        match self.t(e) {
            "IFCPOLYLOOP" => e
                .args
                .first()?
                .refs()
                .iter()
                .map(|&p| self.point(Some(&V::Ref(p))))
                .collect(),
            _ => None,
        }
    }
    fn faces(&self, ids: &[u64], out: &mut Tri, info: &mut GeomInfo) {
        for &fid in ids {
            let Some(fe) = self.e(fid) else { continue };
            let mut outer: Option<Vec<P3>> = None;
            let mut holes: Vec<Vec<P3>> = Vec::new();
            for bid in fe.args.first().map(V::refs).unwrap_or_default() {
                let Some(b) = self.e(bid) else { continue };
                let Some(lp) = b.args.first().and_then(V::as_ref) else {
                    continue;
                };
                let Some(mut pts) = self.loop3(lp) else {
                    info.unsupported.push(
                        self.e(lp)
                            .map(|x| self.t(x).to_string())
                            .unwrap_or_default(),
                    );
                    continue;
                };
                if b.args.get(1).and_then(V::as_enum) == Some("F") {
                    pts.reverse();
                }
                if self.t(b) == "IFCFACEOUTERBOUND" && outer.is_none() {
                    outer = Some(pts);
                } else {
                    holes.push(pts);
                }
            }
            let outer = match outer {
                Some(o) => o,
                None if !holes.is_empty() => holes.remove(0),
                None => continue,
            };
            if !face(out, &outer, &holes) {
                info.notes.push("face_triangulation_fallback".into());
            }
        }
    }
    fn coord_list(&self, id: u64) -> Vec<P3> {
        self.e(id)
            .and_then(|e| e.args.first())
            .map(|l| {
                l.as_list()
                    .iter()
                    .map(|p| {
                        let c = p.f64s();
                        [
                            c.first().copied().unwrap_or(0.) * self.scale,
                            c.get(1).copied().unwrap_or(0.) * self.scale,
                            c.get(2).copied().unwrap_or(0.) * self.scale,
                        ]
                    })
                    .collect()
            })
            .unwrap_or_default()
    }
    pub fn item(&mut self, id: u64, info: &mut GeomInfo, depth: u32) -> Option<Tri> {
        let e = self.e(id)?;
        let ty = self.t(e).to_string();
        if depth > 16 {
            return None;
        }
        if !info.items.contains(&ty) {
            info.items.push(ty.clone());
        }
        let a = &e.args;
        match ty.as_str() {
            "IFCEXTRUDEDAREASOLID" => {
                let prof = self.profile(a.first()?.as_ref()?, info)?;
                let pos = self.axis3(a.get(1));
                let dir = self.dir(a.get(2)).and_then(norm).unwrap_or([0., 0., 1.]);
                let depth = a.get(3)?.as_f64()? * self.scale;
                let (t, fb) = extrude(&prof, dir, depth);
                if fb {
                    info.notes.push("profile_triangulation_fallback".into());
                }
                let mut out = Tri {
                    closed: true,
                    ..Default::default()
                };
                out.append(&t, &pos);
                Some(out)
            }
            "IFCFACETEDBREP" | "IFCFACETEDBREPWITHVOIDS" => {
                let mut out = Tri {
                    closed: true,
                    ..Default::default()
                };
                let shell = self.e(a.first()?.as_ref()?)?;
                let faces = shell.args.first()?.refs();
                self.faces(&faces, &mut out, info);
                for vid in a.get(1).map(V::refs).unwrap_or_default() {
                    if let Some(v) = self.e(vid) {
                        let fs = v.args.first().map(V::refs).unwrap_or_default();
                        self.faces(&fs, &mut out, info);
                    }
                }
                Some(out)
            }
            "IFCSHELLBASEDSURFACEMODEL" | "IFCFACEBASEDSURFACEMODEL" => {
                let mut out = Tri::default();
                for sid in a.first()?.refs() {
                    let sh = self.e(sid)?;
                    let fs = sh.args.first()?.refs();
                    self.faces(&fs, &mut out, info);
                }
                Some(out)
            }
            "IFCTRIANGULATEDFACESET" | "IFCTRIANGULATEDIRREGULARNETWORK" => {
                let pts = self.coord_list(a.first()?.as_ref()?);
                let closed = a.get(2).and_then(V::as_enum) == Some("T");
                let pn: Vec<i64> = a
                    .get(4)
                    .map(|l| l.as_list().iter().filter_map(V::as_i64).collect())
                    .unwrap_or_default();
                let map = |i: i64| -> Option<u32> {
                    let j = if pn.is_empty() {
                        i
                    } else {
                        *pn.get((i - 1).max(0) as usize)?
                    };
                    let k = (j - 1) as usize;
                    (k < pts.len()).then_some(k as u32)
                };
                let mut idx = Vec::new();
                for t in a.get(3)?.as_list() {
                    let c: Vec<i64> = t.as_list().iter().filter_map(V::as_i64).collect();
                    if c.len() == 3 {
                        if let (Some(x), Some(y), Some(z)) = (map(c[0]), map(c[1]), map(c[2])) {
                            idx.extend([x, y, z]);
                        }
                    }
                }
                Some(Tri {
                    pos: pts,
                    idx,
                    closed,
                })
            }
            "IFCPOLYGONALFACESET" => {
                let pts = self.coord_list(a.first()?.as_ref()?);
                let closed = a.get(1).and_then(V::as_enum) == Some("T");
                let pn: Vec<i64> = a
                    .get(3)
                    .map(|l| l.as_list().iter().filter_map(V::as_i64).collect())
                    .unwrap_or_default();
                let get = |i: i64| -> Option<P3> {
                    let j = if pn.is_empty() {
                        i
                    } else {
                        *pn.get((i - 1).max(0) as usize)?
                    };
                    pts.get((j - 1) as usize).copied()
                };
                let mut out = Tri {
                    closed,
                    ..Default::default()
                };
                for fid in a.get(2)?.refs() {
                    let fe = self.e(fid)?;
                    let o: Vec<P3> = fe
                        .args
                        .first()?
                        .as_list()
                        .iter()
                        .filter_map(V::as_i64)
                        .filter_map(get)
                        .collect();
                    let holes: Vec<Vec<P3>> = if self.t(fe) == "IFCINDEXEDPOLYGONALFACEWITHVOIDS" {
                        fe.args
                            .get(1)
                            .map(|l| {
                                l.as_list()
                                    .iter()
                                    .map(|h| {
                                        h.as_list()
                                            .iter()
                                            .filter_map(V::as_i64)
                                            .filter_map(get)
                                            .collect()
                                    })
                                    .collect()
                            })
                            .unwrap_or_default()
                    } else {
                        vec![]
                    };
                    if !face(&mut out, &o, &holes) {
                        info.notes.push("face_triangulation_fallback".into());
                    }
                }
                Some(out)
            }
            "IFCMAPPEDITEM" => {
                let src = self.e(a.first()?.as_ref()?)?;
                let origin = self.axis3(src.args.first());
                let target = self.cto(a.get(1));
                let rep = src.args.get(1)?.as_ref()?;
                let full = target.mul(&origin);
                let (t, sub) = self.representation(rep, depth + 1);
                for x in sub.items {
                    if !info.items.contains(&x) {
                        info.items.push(x);
                    }
                }
                info.unsupported.extend(sub.unsupported);
                info.notes.extend(sub.notes);
                let mut out = Tri {
                    closed: t.closed,
                    ..Default::default()
                };
                out.append(&t, &full);
                Some(out)
            }
            "IFCBOOLEANRESULT" | "IFCBOOLEANCLIPPINGRESULT" => {
                let op = a.first().and_then(V::as_enum).unwrap_or("");
                let first = self.item(a.get(1)?.as_ref()?, info, depth + 1)?;
                if op == "UNION" {
                    let mut out = first;
                    if let Some(sec) = a
                        .get(2)
                        .and_then(V::as_ref)
                        .and_then(|r| self.item(r, info, depth + 1))
                    {
                        out.append(&sec, &Mat4::IDENTITY);
                    }
                    out.closed = false;
                    info.notes.push("boolean_union_overlapping".into());
                    Some(out)
                } else {
                    info.notes
                        .push(format!("boolean_{}_ignored", op.to_ascii_lowercase()));
                    Some(first)
                }
            }
            "IFCSWEPTDISKSOLID" => {
                let r = a.get(1)?.as_f64()? * self.scale;
                let inner = a.get(2).and_then(V::as_f64).map(|x| x * self.scale);
                let path = self.curve3(a.first()?.as_ref()?, info)?;
                info.notes.push("arc_tessellated".into());
                if a.get(3).map(|v| !v.is_null()).unwrap_or(false)
                    || a.get(4).map(|v| !v.is_null()).unwrap_or(false)
                {
                    info.notes.push("sweep_parameters_ignored".into());
                }
                Some(sweep_disk(&path, r, inner, self.segs.min(16)))
            }
            "IFCBOUNDINGBOX" => {
                let c = self.point(a.first())?;
                let d = [
                    a.get(1)?.as_f64()? * self.scale,
                    a.get(2)?.as_f64()? * self.scale,
                    a.get(3)?.as_f64()? * self.scale,
                ];
                Some(Tri::box_mesh(&Aabb {
                    min: c,
                    max: add(c, d),
                }))
            }
            _ => {
                info.unsupported.push(ty);
                None
            }
        }
    }
    fn curve3(&self, id: u64, info: &mut GeomInfo) -> Option<Vec<P3>> {
        let e = self.e(id)?;
        match self.t(e) {
            "IFCPOLYLINE" => e
                .args
                .first()?
                .refs()
                .iter()
                .map(|&p| self.point(Some(&V::Ref(p))))
                .collect(),
            "IFCINDEXEDPOLYCURVE" => {
                let pts = self.coord_list(e.args.first()?.as_ref()?);
                let segs = e
                    .args
                    .get(1)
                    .map(|s| s.as_list().to_vec())
                    .unwrap_or_default();
                if segs.is_empty() {
                    return Some(pts);
                }
                let mut out = Vec::new();
                for sg in segs {
                    if let V::Typed(k, a) = sg {
                        if k != "IFCLINEINDEX" {
                            info.unsupported.push(k);
                            return None;
                        }
                        for i in a
                            .first()
                            .map(|l| l.as_list().iter().filter_map(V::as_i64).collect::<Vec<_>>())
                            .unwrap_or_default()
                        {
                            if let Some(p) = pts.get((i - 1).max(0) as usize) {
                                if out.last() != Some(p) {
                                    out.push(*p);
                                }
                            }
                        }
                    }
                }
                Some(out)
            }
            other => {
                info.unsupported.push(other.to_string());
                None
            }
        }
    }
    pub fn representation(&mut self, rep: u64, depth: u32) -> (Tri, GeomInfo) {
        if let Some(c) = self.geom_cache.get(&rep) {
            return c.clone();
        }
        let mut info = GeomInfo::default();
        let mut out = Tri {
            closed: true,
            ..Default::default()
        };
        let items = self
            .e(rep)
            .and_then(|e| e.args.get(3))
            .map(V::refs)
            .unwrap_or_default();
        let mut any = false;
        for it in items {
            match self.item(it, &mut info, depth) {
                Some(t) => {
                    if !t.closed {
                        out.closed = false;
                    }
                    out.append(&t, &Mat4::IDENTITY);
                    any = true;
                }
                None => {
                    if info.unsupported.is_empty() {
                        info.unsupported.push(
                            self.e(it)
                                .map(|x| self.t(x).to_string())
                                .unwrap_or_else(|| format!("#{it}")),
                        );
                    }
                }
            }
        }
        if !any {
            out.closed = false;
        }
        info.unsupported.sort();
        info.unsupported.dedup();
        info.notes.sort();
        info.notes.dedup();
        let r = (out, info);
        self.geom_cache.insert(rep, r.clone());
        r
    }
}

fn arc3(p1: P2, p2: P2, p3: P2, segs: usize) -> Vec<P2> {
    let (ax, ay, bx, by, cx, cy) = (p1[0], p1[1], p2[0], p2[1], p3[0], p3[1]);
    let d = 2.0 * (ax * (by - cy) + bx * (cy - ay) + cx * (ay - by));
    if d.abs() < 1e-12 {
        return vec![p1, p2, p3];
    }
    let ux = ((ax * ax + ay * ay) * (by - cy)
        + (bx * bx + by * by) * (cy - ay)
        + (cx * cx + cy * cy) * (ay - by))
        / d;
    let uy = ((ax * ax + ay * ay) * (cx - bx)
        + (bx * bx + by * by) * (ax - cx)
        + (cx * cx + cy * cy) * (bx - ax))
        / d;
    let r = ((ax - ux).powi(2) + (ay - uy).powi(2)).sqrt();
    let a1 = (ay - uy).atan2(ax - ux);
    let a2 = (by - uy).atan2(bx - ux);
    let a3 = (cy - uy).atan2(cx - ux);
    let tau = std::f64::consts::TAU;
    let norm_a = |a: f64| ((a % tau) + tau) % tau;
    let ccw = norm_a(a2 - a1) < norm_a(a3 - a1);
    let sweep = if ccw {
        norm_a(a3 - a1)
    } else {
        -norm_a(a1 - a3)
    };
    let n = ((sweep.abs() / tau * segs as f64).ceil() as usize).max(2);
    (0..=n)
        .map(|i| {
            let a = a1 + sweep * i as f64 / n as f64;
            [ux + r * a.cos(), uy + r * a.sin()]
        })
        .collect()
}

fn unit_scale(f: &StepFile) -> (Unit, Vec<String>) {
    let mut warn = Vec::new();
    let def = Unit {
        name: "metre (assumed)".into(),
        scale: 1.0,
        source: "default".into(),
    };
    let Some(proj) = f.of_type("IFCPROJECT").next() else {
        warn.push("no IfcProject: length unit assumed to be metre".into());
        return (def, warn);
    };
    let Some(ua) = proj.args.get(8).and_then(V::as_ref).and_then(|r| f.get(r)) else {
        warn.push("IfcProject has no units: metre assumed".into());
        return (def, warn);
    };
    for u in ua.args.first().map(V::refs).unwrap_or_default() {
        let Some(e) = f.get(u) else { continue };
        let ty = f.type_name(e);
        if e.args.get(1).and_then(V::as_enum) != Some("LENGTHUNIT") {
            continue;
        }
        if ty == "IFCSIUNIT" {
            let prefix = e.args.get(2).and_then(V::as_enum);
            let name = e.args.get(3).and_then(V::as_enum).unwrap_or("METRE");
            let p = match prefix {
                Some("MILLI") => 1e-3,
                Some("CENTI") => 1e-2,
                Some("DECI") => 1e-1,
                Some("KILO") => 1e3,
                Some("MICRO") => 1e-6,
                _ => 1.0,
            };
            let label = format!(
                "{}{}",
                prefix.map(|x| x.to_ascii_lowercase()).unwrap_or_default(),
                name.to_ascii_lowercase()
            );
            return (
                Unit {
                    name: label,
                    scale: p,
                    source: format!("#{}", e.id),
                },
                warn,
            );
        }
        if ty == "IFCCONVERSIONBASEDUNIT" {
            let name = e.args.get(2).and_then(V::as_str).unwrap_or("").to_string();
            let factor = e
                .args
                .get(3)
                .and_then(V::as_ref)
                .and_then(|m| f.get(m))
                .and_then(|m| {
                    let v = m.args.first()?.as_f64()?;
                    let base = f.get(m.args.get(1)?.as_ref()?)?;
                    let p = match base.args.get(2).and_then(V::as_enum) {
                        Some("MILLI") => 1e-3,
                        Some("CENTI") => 1e-2,
                        _ => 1.0,
                    };
                    Some(v * p)
                });
            match factor {
                Some(s) => {
                    return (
                        Unit {
                            name: name.to_ascii_lowercase(),
                            scale: s,
                            source: format!("#{}", e.id),
                        },
                        warn,
                    )
                }
                None => {
                    warn.push(format!(
                        "conversion based unit {name} could not be resolved: metre assumed"
                    ));
                    return (def, warn);
                }
            }
        }
    }
    warn.push("no length unit in IfcUnitAssignment: metre assumed".into());
    (def, warn)
}

fn si_prefix(p: Option<&str>) -> f64 {
    match p {
        Some("NANO") => 1e-9,
        Some("MICRO") => 1e-6,
        Some("MILLI") => 1e-3,
        Some("CENTI") => 1e-2,
        Some("DECI") => 1e-1,
        Some("DECA") => 1e1,
        Some("HECTO") => 1e2,
        Some("KILO") => 1e3,
        Some("MEGA") => 1e6,
        _ => 1.0,
    }
}

fn unit_to_si(f: &StepFile, id: u64, kind: &str, depth: u32) -> Option<f64> {
    let e = f.get(id)?;
    if depth > 4 || e.args.get(1).and_then(V::as_enum) != Some(kind) {
        return None;
    }
    let s = match f.type_name(e) {
        "IFCSIUNIT" => {
            let p = si_prefix(e.args.get(2).and_then(V::as_enum));
            match e.args.get(3).and_then(V::as_enum)? {
                "METRE" => p,
                "SQUARE_METRE" => p * p,
                "CUBIC_METRE" => p * p * p,
                _ => return None,
            }
        }
        "IFCCONVERSIONBASEDUNIT" | "IFCCONVERSIONBASEDUNITWITHOFFSET" => {
            let m = f.get(e.args.get(3)?.as_ref()?)?;
            m.args.first()?.as_f64()? * unit_to_si(f, m.args.get(1)?.as_ref()?, kind, depth + 1)?
        }
        _ => return None,
    };
    (s.is_finite() && s > 0.0).then_some(s)
}

fn area_volume_scale(f: &StepFile, length: f64) -> (f64, f64) {
    let units: Vec<u64> = f
        .of_type("IFCPROJECT")
        .next()
        .and_then(|p| p.args.get(8))
        .and_then(V::as_ref)
        .and_then(|u| f.get(u))
        .and_then(|u| u.args.first())
        .map(V::refs)
        .unwrap_or_default();
    let find = |kind: &str| units.iter().find_map(|u| unit_to_si(f, *u, kind, 0));
    (
        find("AREAUNIT").unwrap_or(length * length),
        find("VOLUMEUNIT").unwrap_or(length * length * length),
    )
}

fn quantity_si(m: &Model, q: &Entity, kind: &str) -> Option<f64> {
    let v = q.args.get(3).and_then(V::as_f64)?;
    let (unit, scale) = match kind {
        "length" => ("LENGTHUNIT", m.unit.scale),
        "area" => ("AREAUNIT", m.area_scale),
        "volume" => ("VOLUMEUNIT", m.volume_scale),
        _ => return Some(v),
    };
    match q.args.get(2).and_then(V::as_ref) {
        Some(u) => Some(v * unit_to_si(&m.file, u, unit, 0)?),
        None => Some(v * scale),
    }
}

#[derive(Debug, Clone)]
pub struct FileQuantity {
    pub set: String,
    pub name: String,
    pub kind: String,
    pub value: Option<f64>,
    pub from_type: bool,
}

pub fn element_quantities(m: &Model, id: u64) -> Vec<FileQuantity> {
    let f = &m.file;
    let own = m.prop_index.get(&id).into_iter().flatten().copied();
    let typed = m
        .type_of
        .get(&id)
        .and_then(|t| f.get(*t))
        .and_then(|t| t.args.get(5))
        .map(V::refs)
        .unwrap_or_default();
    let mut out = Vec::new();
    for (d, from_type) in own
        .map(|d| (d, false))
        .chain(typed.into_iter().map(|d| (d, true)))
    {
        let Some(set) = f.get(d).filter(|s| f.type_name(s) == "IFCELEMENTQUANTITY") else {
            continue;
        };
        for q in set.args.get(5).map(V::refs).unwrap_or_default() {
            let Some(qe) = f.get(q) else { continue };
            let Some(kind) = f.type_name(qe).strip_prefix("IFCQUANTITY") else {
                continue;
            };
            let kind = kind.to_ascii_lowercase();
            out.push(FileQuantity {
                set: s(set.args.get(2)).unwrap_or_default(),
                name: s(qe.args.first()).unwrap_or_default(),
                value: quantity_si(m, qe, &kind),
                kind,
                from_type,
            });
        }
    }
    out
}

#[derive(Debug, Clone, Copy, Default)]
pub struct BodyShape {
    pub items: usize,
    pub extrusion: Option<P3>,
    pub sweep_length: Option<f64>,
}

pub fn element_placement(m: &Model, id: u64) -> Mat4 {
    m.file
        .get(id)
        .and_then(|e| e.args.get(5))
        .and_then(V::as_ref)
        .and_then(|p| m.placements.get(&p))
        .copied()
        .unwrap_or(Mat4::IDENTITY)
}

pub fn body_shape(m: &Model, id: u64) -> BodyShape {
    let f = &m.file;
    let ctx = Ctx {
        f,
        scale: m.unit.scale,
        segs: 8,
        placements: HashMap::new(),
        geom_cache: HashMap::new(),
    };
    let mut out = BodyShape::default();
    let mut mx = element_placement(m, id);
    let reps = f
        .get(id)
        .and_then(|e| e.args.get(6))
        .and_then(V::as_ref)
        .and_then(|r| f.get(r))
        .and_then(|e| e.args.get(2))
        .map(V::refs)
        .unwrap_or_default();
    let named = |n: &str| {
        reps.iter().copied().find(|r| {
            f.get(*r)
                .and_then(|e| e.args.get(1))
                .and_then(V::as_str)
                .is_some_and(|x| x.eq_ignore_ascii_case(n))
        })
    };
    let mut rep = named("body").or_else(|| named("facetation"));
    for _ in 0..16 {
        let items = rep
            .and_then(|r| f.get(r))
            .and_then(|e| e.args.get(3))
            .map(V::refs)
            .unwrap_or_default();
        out.items = items.len();
        let [only] = items.as_slice() else {
            return out;
        };
        let Some(e) = f.get(*only) else { return out };
        match f.type_name(e) {
            "IFCMAPPEDITEM" => {
                let Some(src) = e.args.first().and_then(V::as_ref).and_then(|r| f.get(r)) else {
                    return out;
                };
                mx = mx.mul(&ctx.cto(e.args.get(1)).mul(&ctx.axis3(src.args.first())));
                rep = src.args.get(1).and_then(V::as_ref);
            }
            "IFCEXTRUDEDAREASOLID" => {
                let pos = ctx.axis3(e.args.get(1));
                let dir = ctx
                    .dir(e.args.get(2))
                    .and_then(norm)
                    .unwrap_or([0., 0., 1.]);
                out.extrusion = e
                    .args
                    .get(3)
                    .and_then(V::as_f64)
                    .map(|d| mx.mul(&pos).apply_dir(scale(dir, d * ctx.scale)));
                return out;
            }
            "IFCSWEPTDISKSOLID" => {
                out.sweep_length = e
                    .args
                    .first()
                    .and_then(V::as_ref)
                    .and_then(|c| ctx.curve3(c, &mut GeomInfo::default()))
                    .map(|p| {
                        p.windows(2)
                            .map(|w| len(mx.apply_dir(sub(w[1], w[0]))))
                            .sum()
                    });
                return out;
            }
            _ => return out,
        }
    }
    out
}

fn compound_angle(v: Option<&V>) -> Option<f64> {
    let l: Vec<f64> = v?.as_list().iter().filter_map(V::as_f64).collect();
    if l.is_empty() {
        return None;
    }
    let sign = if l.iter().any(|x| *x < 0.0) {
        -1.0
    } else {
        1.0
    };
    let parts = [1.0, 60.0, 3600.0, 3_600_000_000.0];
    Some(sign * l.iter().zip(parts).map(|(x, p)| x.abs() / p).sum::<f64>())
}

fn read_crs(f: &StepFile, unit: &Unit, site: Option<&Entity>, ctx: &mut Ctx) -> Crs {
    let mut c = Crs::default();
    if let Some(m) = f.of_type("IFCMAPCONVERSION").next() {
        let a = &m.args;
        let ab = a.get(5).and_then(V::as_f64);
        let or = a.get(6).and_then(V::as_f64);
        c.map_conversion = Some(MapConversion {
            eastings: a.get(2).and_then(V::as_f64).unwrap_or(0.0),
            northings: a.get(3).and_then(V::as_f64).unwrap_or(0.0),
            orthogonal_height: a.get(4).and_then(V::as_f64).unwrap_or(0.0),
            x_axis_abscissa: ab,
            x_axis_ordinate: or,
            scale: a.get(7).and_then(V::as_f64),
            rotation_deg: or.unwrap_or(0.0).atan2(ab.unwrap_or(1.0)).to_degrees(),
        });
        if let Some(p) = a.get(1).and_then(V::as_ref).and_then(|r| f.get(r)) {
            let pa = &p.args;
            let mu = pa.get(6).and_then(V::as_ref).and_then(|r| f.get(r));
            let (mu_name, mu_scale) = match mu {
                Some(u) if f.type_name(u) == "IFCSIUNIT" => {
                    let pre = u.args.get(2).and_then(V::as_enum);
                    (
                        Some(format!(
                            "{}{}",
                            pre.unwrap_or("").to_ascii_lowercase(),
                            u.args
                                .get(3)
                                .and_then(V::as_enum)
                                .unwrap_or("")
                                .to_ascii_lowercase()
                        )),
                        Some(if pre == Some("MILLI") { 1e-3 } else { 1.0 }),
                    )
                }
                Some(u) => (u.args.get(2).and_then(V::as_str).map(str::to_string), None),
                None => (None, None),
            };
            c.projected_crs = Some(ProjectedCrs {
                name: s(pa.first()).unwrap_or_default(),
                description: s(pa.get(1)),
                geodetic_datum: s(pa.get(2)),
                vertical_datum: s(pa.get(3)),
                map_projection: s(pa.get(4)),
                map_zone: s(pa.get(5)),
                map_unit: mu_name,
                map_unit_scale: mu_scale,
            });
        }
    } else if f.schema().starts_with("IFC2X3") {
        c.notes.push("ifc2x3_no_map_conversion".into());
    } else {
        c.notes.push("no_map_conversion".into());
    }
    if let Some(site) = site {
        c.site_ref_latitude = compound_angle(site.args.get(9));
        c.site_ref_longitude = compound_angle(site.args.get(10));
        c.site_ref_elevation = site
            .args
            .get(11)
            .and_then(V::as_f64)
            .map(|x| x * unit.scale);
        if let Some(p) = site.args.get(5).and_then(V::as_ref) {
            c.site_placement = Some(ctx.placement(p, 0).origin());
        }
    }
    for gc in f.of_type("IFCGEOMETRICREPRESENTATIONCONTEXT") {
        if gc
            .args
            .get(1)
            .and_then(V::as_str)
            .map(|x| x.eq_ignore_ascii_case("Model"))
            .unwrap_or(true)
        {
            c.context_precision = gc.args.get(3).and_then(V::as_f64);
            let m = ctx.axis3(gc.args.get(4));
            c.world_origin = Some(m.origin());
            if let Some(tn) = gc.args.get(5).and_then(V::as_ref).and_then(|r| f.get(r)) {
                let d = tn.args.first().map(V::f64s).unwrap_or_default();
                if d.len() >= 2 {
                    c.true_north_deg = Some((-d[0]).atan2(d[1]).to_degrees());
                }
            }
            break;
        }
    }
    c
}

pub fn element_props(m: &Model, id: u64) -> Vec<Prop> {
    let f = &m.file;
    let mut out = Vec::new();
    let mut defs: Vec<u64> = m.prop_index.get(&id).cloned().unwrap_or_default();
    if let Some(t) = m.type_of.get(&id).and_then(|t| f.get(*t)) {
        let from_type: Vec<u64> = t.args.get(5).map(V::refs).unwrap_or_default();
        for d in from_type {
            if !defs.contains(&d) {
                defs.push(d);
            }
        }
    }
    for d in defs {
        let Some(ps) = f.get(d) else { continue };
        let set = s(ps.args.get(2)).unwrap_or_else(|| format!("#{d}"));
        match f.type_name(ps) {
            "IFCPROPERTYSET" => {
                for p in ps.args.get(4).map(V::refs).unwrap_or_default() {
                    let Some(pe) = f.get(p) else { continue };
                    let name = s(pe.args.first()).unwrap_or_default();
                    let (value, kind) = match f.type_name(pe) {
                        "IFCPROPERTYSINGLEVALUE" => (
                            pe.args.get(2).map(display).unwrap_or_default(),
                            pe.args.get(2).map(value_kind).unwrap_or_default(),
                        ),
                        "IFCPROPERTYENUMERATEDVALUE" => (
                            pe.args.get(2).map(display).unwrap_or_default(),
                            "enumeration".into(),
                        ),
                        "IFCPROPERTYLISTVALUE" => (
                            pe.args.get(2).map(display).unwrap_or_default(),
                            "list".into(),
                        ),
                        "IFCPROPERTYBOUNDEDVALUE" => (
                            format!(
                                "{} – {}",
                                pe.args.get(3).map(display).unwrap_or_default(),
                                pe.args.get(2).map(display).unwrap_or_default()
                            ),
                            "bounded".into(),
                        ),
                        other => (
                            String::new(),
                            other.trim_start_matches("IFC").to_ascii_lowercase(),
                        ),
                    };
                    out.push(Prop {
                        set: set.clone(),
                        name,
                        value,
                        kind,
                    });
                }
            }
            "IFCELEMENTQUANTITY" => {
                for q in ps.args.get(5).map(V::refs).unwrap_or_default() {
                    let Some(qe) = f.get(q) else { continue };
                    let name = s(qe.args.first()).unwrap_or_default();
                    let ty = f.type_name(qe);
                    let kind = ty.trim_start_matches("IFCQUANTITY").to_ascii_lowercase();
                    let v = quantity_si(m, qe, &kind);
                    out.push(Prop {
                        set: set.clone(),
                        name,
                        value: v.map(|x| display(&V::Real(x))).unwrap_or_default(),
                        kind: format!("quantity_{kind}"),
                    });
                }
            }
            _ => {}
        }
    }
    out
}

pub fn materials(m: &Model, id: u64) -> Vec<String> {
    let f = &m.file;
    let Some(mat) = m
        .material_of
        .get(&id)
        .or_else(|| m.type_of.get(&id).and_then(|t| m.material_of.get(t)))
    else {
        return vec![];
    };
    let mut out = Vec::new();
    collect_materials(f, *mat, &mut out, 0);
    out.dedup();
    out
}

fn collect_materials(f: &StepFile, id: u64, out: &mut Vec<String>, depth: u32) {
    let Some(e) = f.get(id) else { return };
    if depth > 6 {
        return;
    }
    match f.type_name(e) {
        "IFCMATERIAL" => out.extend(s(e.args.first())),
        "IFCMATERIALLAYERSETUSAGE" => {
            if let Some(r) = e.args.first().and_then(V::as_ref) {
                collect_materials(f, r, out, depth + 1)
            }
        }
        "IFCMATERIALLAYERSET"
        | "IFCMATERIALLIST"
        | "IFCMATERIALCONSTITUENTSET"
        | "IFCMATERIALPROFILESET" => {
            let idx = if f.type_name(e) == "IFCMATERIALCONSTITUENTSET"
                || f.type_name(e) == "IFCMATERIALPROFILESET"
            {
                2
            } else {
                0
            };
            for r in e.args.get(idx).map(V::refs).unwrap_or_default() {
                collect_materials(f, r, out, depth + 1);
            }
        }
        "IFCMATERIALLAYER" | "IFCMATERIALPROFILE" | "IFCMATERIALCONSTITUENT" => {
            let idx = match f.type_name(e) {
                "IFCMATERIALLAYER" => 0,
                _ => 2,
            };
            if let Some(r) = e.args.get(idx).and_then(V::as_ref) {
                collect_materials(f, r, out, depth + 1)
            }
        }
        "IFCMATERIALPROFILESETUSAGE" => {
            if let Some(r) = e.args.first().and_then(V::as_ref) {
                collect_materials(f, r, out, depth + 1)
            }
        }
        _ => {}
    }
}

pub fn load(bytes: &[u8], segs: usize) -> Result<Model, crate::step::ParseError> {
    let f = crate::step::parse(bytes)?;
    Ok(build(f, segs))
}

pub fn build(f: StepFile, segs: usize) -> Model {
    let schema = f.schema();
    let mut warnings: Vec<String> = f.warnings.clone();
    if !SUPPORTED_SCHEMAS.contains(&schema.as_str()) {
        warnings.push(format!(
            "schema {schema} is not one of IFC2X3/IFC4: read with IFC4 rules, not verified"
        ));
    }
    let (unit, uw) = unit_scale(&f);
    warnings.extend(uw);
    let (area_scale, volume_scale) = area_volume_scale(&f, unit.scale);
    let mut prop_index: HashMap<u64, Vec<u64>> = HashMap::new();
    let mut type_of: HashMap<u64, u64> = HashMap::new();
    let mut material_of: HashMap<u64, u64> = HashMap::new();
    let mut contained: HashMap<u64, u64> = HashMap::new();
    let mut aggregates: HashMap<u64, u64> = HashMap::new();
    let mut voids: Vec<(u64, u64)> = Vec::new();
    let mut fills: HashMap<u64, u64> = HashMap::new();
    for e in &f.entities {
        let a = &e.args;
        match f.type_name(e) {
            "IFCRELDEFINESBYPROPERTIES" => {
                if let Some(d) = a.get(5).and_then(V::as_ref) {
                    for o in a.get(4).map(V::refs).unwrap_or_default() {
                        prop_index.entry(o).or_default().push(d);
                    }
                }
            }
            "IFCRELDEFINESBYTYPE" => {
                if let Some(t) = a.get(5).and_then(V::as_ref) {
                    for o in a.get(4).map(V::refs).unwrap_or_default() {
                        type_of.insert(o, t);
                    }
                }
            }
            "IFCRELASSOCIATESMATERIAL" => {
                if let Some(t) = a.get(5).and_then(V::as_ref) {
                    for o in a.get(4).map(V::refs).unwrap_or_default() {
                        material_of.insert(o, t);
                    }
                }
            }
            "IFCRELCONTAINEDINSPATIALSTRUCTURE" => {
                if let Some(s) = a.get(5).and_then(V::as_ref) {
                    for o in a.get(4).map(V::refs).unwrap_or_default() {
                        contained.insert(o, s);
                    }
                }
            }
            "IFCRELAGGREGATES" | "IFCRELNESTS" => {
                if let Some(p) = a.get(4).and_then(V::as_ref) {
                    for o in a.get(5).map(V::refs).unwrap_or_default() {
                        aggregates.insert(o, p);
                    }
                }
            }
            "IFCRELVOIDSELEMENT" => {
                if let (Some(h), Some(o)) =
                    (a.get(4).and_then(V::as_ref), a.get(5).and_then(V::as_ref))
                {
                    voids.push((h, o));
                }
            }
            "IFCRELFILLSELEMENT" => {
                if let (Some(o), Some(el)) =
                    (a.get(4).and_then(V::as_ref), a.get(5).and_then(V::as_ref))
                {
                    fills.insert(el, o);
                }
            }
            _ => {}
        }
    }
    let mut ctx = Ctx {
        f: &f,
        scale: unit.scale,
        segs,
        placements: HashMap::new(),
        geom_cache: HashMap::new(),
    };
    let mut spatial: Vec<SpatialNode> = Vec::new();
    let mut spatial_idx: HashMap<u64, usize> = HashMap::new();
    for ty in SPATIAL {
        for e in f.of_type(ty) {
            spatial_idx.insert(e.id, spatial.len());
            spatial.push(SpatialNode {
                id: e.id,
                guid: s(e.args.first()).unwrap_or_default(),
                ty: ty.to_string(),
                name: s(e.args.get(2)).unwrap_or_default(),
                long_name: if *ty == "IFCPROJECT" {
                    s(e.args.get(5))
                } else {
                    s(e.args.get(7))
                },
                elevation: if *ty == "IFCBUILDINGSTOREY" {
                    e.args.get(9).and_then(V::as_f64).map(|x| x * unit.scale)
                } else {
                    None
                },
                parent: None,
                children: vec![],
                elements: vec![],
            });
        }
    }
    for i in 0..spatial.len() {
        if let Some(p) = aggregates
            .get(&spatial[i].id)
            .and_then(|p| spatial_idx.get(p))
            .copied()
        {
            spatial[i].parent = Some(p);
            spatial[p].children.push(i);
        }
    }
    let storey_of = |mut i: usize, sp: &Vec<SpatialNode>| -> Option<usize> {
        for _ in 0..16 {
            if sp[i].ty == "IFCBUILDINGSTOREY" {
                return Some(i);
            }
            i = sp[i].parent?;
        }
        None
    };
    let site = f.of_type("IFCSITE").next();
    let crs = read_crs(&f, &unit, site, &mut ctx);
    let mut elements: Vec<Element> = Vec::new();
    let mut meshes: Vec<Tri> = Vec::new();
    let mut elem_index: HashMap<u64, u32> = HashMap::new();
    let mut opening_ids: HashMap<u64, Aabb> = HashMap::new();
    for e in &f.entities {
        let ty = f.type_name(e);
        if SPATIAL.contains(&ty) || !ty.starts_with("IFC") || e.args.len() < 7 {
            continue;
        }
        let Some(rep) = e.args.get(6).and_then(V::as_ref) else {
            if e.args
                .get(5)
                .and_then(V::as_ref)
                .map(|p| f.is(p, "IFCLOCALPLACEMENT"))
                .unwrap_or(false)
                && e.args
                    .first()
                    .and_then(V::as_str)
                    .map(|g| g.len() == 22)
                    .unwrap_or(false)
                && !ty.starts_with("IFCREL")
            {
                if ty == "IFCOPENINGELEMENT" {
                    continue;
                }
                let idx = elements.len() as u32;
                elem_index.insert(e.id, idx);
                elements.push(new_element(
                    &f,
                    e,
                    ty,
                    &type_of,
                    GeomInfo {
                        kind: "none".into(),
                        notes: vec!["no_representation".into()],
                        ..Default::default()
                    },
                ));
                meshes.push(Tri::default());
            }
            continue;
        };
        if !f.is(rep, "IFCPRODUCTDEFINITIONSHAPE") {
            continue;
        }
        let place = e.args.get(5).and_then(V::as_ref).map(|p| {
            if !f.is(p, "IFCLOCALPLACEMENT") {
                warnings.push(format!(
                    "#{}: placement type {} not supported, identity used",
                    e.id,
                    f.get(p).map(|x| f.type_name(x)).unwrap_or("?")
                ));
            }
            ctx.placement(p, 0)
        });
        let place = place.unwrap_or(Mat4::IDENTITY);
        let (tri, mut info) = product_geometry(&mut ctx, rep);
        let mut world = Tri {
            closed: tri.closed,
            ..Default::default()
        };
        world.append(&tri, &place);
        if ty == "IFCOPENINGELEMENT" {
            opening_ids.insert(e.id, world.aabb());
            continue;
        }
        info.triangles = world.tri_count() as u32;
        let idx = elements.len() as u32;
        elem_index.insert(e.id, idx);
        elements.push(new_element(&f, e, ty, &type_of, info));
        meshes.push(world);
    }
    let mut openings: Vec<(u32, Aabb)> = Vec::new();
    let mut fills_set: HashSet<(u32, u32)> = HashSet::new();
    let mut has_openings: HashSet<u32> = HashSet::new();
    for (host, op) in &voids {
        let Some(&hi) = elem_index.get(host) else {
            continue;
        };
        has_openings.insert(hi);
        if let Some(b) = opening_ids.get(op) {
            openings.push((hi, *b));
        }
        for (el, o) in &fills {
            if o == op {
                if let Some(&ei) = elem_index.get(el) {
                    fills_set.insert((hi.min(ei), hi.max(ei)));
                    elements[ei as usize].host = Some(hi);
                }
            }
        }
    }
    for hi in has_openings {
        elements[hi as usize]
            .geom
            .notes
            .push("openings_not_subtracted".into());
    }
    for (i, el) in elements.iter_mut().enumerate() {
        let mut sp = contained
            .get(&el.id)
            .and_then(|s| spatial_idx.get(s))
            .copied();
        let mut cur = el.id;
        for _ in 0..8 {
            if sp.is_some() {
                break;
            }
            let Some(p) = aggregates.get(&cur) else { break };
            sp = spatial_idx
                .get(p)
                .copied()
                .or_else(|| contained.get(p).and_then(|s| spatial_idx.get(s)).copied());
            cur = *p;
        }
        el.spatial = sp;
        el.storey = sp.and_then(|s| storey_of(s, &spatial));
        if let Some(s) = sp {
            spatial[s].elements.push(i as u32);
        }
    }
    for e in f.of_type("IFCSPACE") {
        if let Some(p) = e.args.get(5).and_then(V::as_ref) {
            ctx.placement(p, 0);
        }
    }
    let placements = std::mem::take(&mut ctx.placements);
    drop(ctx);
    Model {
        schema,
        unit,
        area_scale,
        volume_scale,
        crs,
        spatial,
        elements,
        meshes,
        openings,
        fills: fills_set,
        warnings,
        prop_index,
        type_of,
        material_of,
        placements,
        elem_index,
        file: f,
    }
}

fn new_element(
    f: &StepFile,
    e: &Entity,
    ty: &str,
    type_of: &HashMap<u64, u64>,
    mut info: GeomInfo,
) -> Element {
    let tyo = type_of.get(&e.id).and_then(|t| f.get(*t));
    let mut category = ty.to_string();
    if GENERIC_FLOW.contains(&ty) {
        if let Some(t) = tyo {
            let tn = f.type_name(t);
            if let Some(base) = tn.strip_suffix("TYPE") {
                let base = if base == "IFCBUILDINGELEMENTPROXY" {
                    ty
                } else {
                    base
                };
                category = base.to_string();
            }
        }
    }
    if category == "IFCWALLSTANDARDCASE" || category == "IFCWALLELEMENTEDCASE" {
        category = "IFCWALL".into();
    }
    if category == "IFCSLABSTANDARDCASE" || category == "IFCSLABELEMENTEDCASE" {
        category = "IFCSLAB".into();
    }
    if category.ends_with("STANDARDCASE") {
        category = category.trim_end_matches("STANDARDCASE").to_string();
    }
    if info.kind.is_empty() {
        info.kind = if info.triangles > 0 {
            "mesh".into()
        } else {
            "none".into()
        };
    }
    let predefined = e
        .args
        .get(8)
        .and_then(V::as_enum)
        .filter(|x| *x != "NOTDEFINED" && *x != "USERDEFINED")
        .map(str::to_string);
    Element {
        id: e.id,
        guid: s(e.args.first()).unwrap_or_default(),
        ty: ty.to_string(),
        discipline: discipline(&category).to_string(),
        category,
        name: s(e.args.get(2)).unwrap_or_default(),
        object_type: s(e.args.get(4)),
        tag: s(e.args.get(7)),
        predefined,
        type_name: tyo.and_then(|t| s(t.args.get(2))),
        spatial: None,
        storey: None,
        host: None,
        geom: info,
    }
}

pub fn space_mesh(m: &Model, id: u64) -> (Tri, GeomInfo) {
    let mut ctx = Ctx {
        f: &m.file,
        scale: m.unit.scale,
        segs: 24,
        placements: HashMap::new(),
        geom_cache: HashMap::new(),
    };
    let rep = m
        .file
        .get(id)
        .and_then(|e| e.args.get(6))
        .and_then(V::as_ref)
        .filter(|r| m.file.is(*r, "IFCPRODUCTDEFINITIONSHAPE"));
    let Some(rep) = rep else {
        let info = GeomInfo {
            kind: "none".into(),
            ..Default::default()
        };
        return (Tri::default(), info);
    };
    let (tri, info) = product_geometry(&mut ctx, rep);
    let mut world = Tri {
        closed: tri.closed,
        ..Default::default()
    };
    world.append(&tri, &element_placement(m, id));
    (world, info)
}

fn product_geometry(ctx: &mut Ctx, pds: u64) -> (Tri, GeomInfo) {
    let reps = ctx
        .f
        .get(pds)
        .and_then(|e| e.args.get(2))
        .map(V::refs)
        .unwrap_or_default();
    let ident = |ctx: &Ctx, r: u64| {
        ctx.f
            .get(r)
            .and_then(|e| e.args.get(1))
            .and_then(V::as_str)
            .unwrap_or("")
            .to_ascii_lowercase()
    };
    let body = reps
        .iter()
        .copied()
        .find(|r| ident(ctx, *r) == "body")
        .or_else(|| {
            reps.iter()
                .copied()
                .find(|r| ident(ctx, *r) == "facetation")
        });
    let bbox = reps.iter().copied().find(|r| ident(ctx, *r) == "box");
    let mut info = GeomInfo::default();
    if let Some(b) = body {
        let (t, i) = ctx.representation(b, 0);
        info = i;
        if t.tri_count() > 0 && info.unsupported.is_empty() {
            info.kind = "mesh".into();
            return (t, info);
        }
        if let Some(bx) = bbox {
            let (bt, _) = ctx.representation(bx, 0);
            if bt.tri_count() > 0 {
                info.kind = "bbox".into();
                info.notes.push("box_representation_used".into());
                if t.tri_count() > 0 {
                    info.notes.push("partial_body_replaced_by_box".into());
                }
                return (bt, info);
            }
        }
        if t.tri_count() > 0 {
            info.kind = "partial".into();
            return (t, info);
        }
        info.kind = "none".into();
        if info.unsupported.is_empty() {
            info.notes.push("empty_body".into());
        }
        return (Tri::default(), info);
    }
    if let Some(bx) = bbox {
        let (bt, _) = ctx.representation(bx, 0);
        info.items.push("IFCBOUNDINGBOX".into());
        info.kind = if bt.tri_count() > 0 {
            "bbox".into()
        } else {
            "none".into()
        };
        info.notes.push("box_representation_used".into());
        return (bt, info);
    }
    info.kind = "none".into();
    info.notes.push("no_body_representation".into());
    (Tri::default(), info)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arc_through_three_points() {
        let pts = arc3([1., 0.], [0., 1.], [-1., 0.], 24);
        assert!(pts
            .iter()
            .all(|p| ((p[0] * p[0] + p[1] * p[1]).sqrt() - 1.0).abs() < 1e-9));
        assert!(pts.iter().any(|p| p[1] > 0.99));
    }

    #[test]
    fn compound_angles() {
        assert!(
            (compound_angle(Some(&V::List(vec![V::Int(47), V::Int(30), V::Int(0)]))).unwrap()
                - 47.5)
                .abs()
                < 1e-9
        );
        assert!(
            (compound_angle(Some(&V::List(vec![V::Int(-8), V::Int(-30)]))).unwrap() + 8.5).abs()
                < 1e-9
        );
    }
}
