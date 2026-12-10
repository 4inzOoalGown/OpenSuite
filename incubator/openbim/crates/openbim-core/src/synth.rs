use std::fmt::Write;

const ALPHA: &[u8; 64] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz_$";

pub fn ifc_guid(seed: u64, n: u64) -> String {
    let mut v: u128 = ((seed as u128) << 64) | n as u128;
    v &= (1u128 << 126) - 1;
    let mut out = vec![b'0'; 22];
    for i in (0..22).rev() {
        out[i] = ALPHA[(v & 63) as usize];
        v >>= 6;
    }
    out[0] = ALPHA[(out[0] as usize % 4).min(3)];
    String::from_utf8(out).unwrap_or_default()
}

pub struct Spec {
    pub storeys: usize,
    pub nx: usize,
    pub ny: usize,
}

struct W {
    s: String,
    id: u64,
    seed: u64,
    n: u64,
}

impl W {
    fn e(&mut self, body: &str) -> u64 {
        self.id += 1;
        let _ = writeln!(self.s, "#{}={};", self.id, body);
        self.id
    }
    fn guid(&mut self) -> String {
        self.n += 1;
        ifc_guid(self.seed, self.n)
    }
}

fn header(w: &mut W, name: &str) -> (u64, u64, u64, u64, u64, u64, u64) {
    let _ = writeln!(w.s, "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('ViewDefinition [ReferenceView]'),'2;1');\nFILE_NAME('{name}','2026-12-10T00:00:00',('OpenBIM synthetic generator'),('OpenBIM'),'OpenBIM','OpenBIM synth','');\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;");
    let person = w.e("IFCPERSON($,'Synthetic',$,$,$,$,$,$)");
    let org = w.e("IFCORGANIZATION($,'OpenBIM',$,$,$)");
    let po = w.e(&format!("IFCPERSONANDORGANIZATION(#{person},#{org},$)"));
    let app = w.e(&format!(
        "IFCAPPLICATION(#{org},'0.1.0','OpenBIM synth','OBSYN')"
    ));
    let oh = w.e(&format!(
        "IFCOWNERHISTORY(#{po},#{app},$,.ADDED.,1796860800,$,$,1796860800)"
    ));
    let o = w.e("IFCCARTESIANPOINT((0.,0.,0.))");
    let z = w.e("IFCDIRECTION((0.,0.,1.))");
    let x = w.e("IFCDIRECTION((1.,0.,0.))");
    let wcs = w.e(&format!("IFCAXIS2PLACEMENT3D(#{o},#{z},#{x})"));
    let ctx = w.e(&format!(
        "IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-05,#{wcs},$)"
    ));
    let body = w.e(&format!(
        "IFCGEOMETRICREPRESENTATIONSUBCONTEXT('Body','Model',*,*,*,*,#{ctx},$,.MODEL_VIEW.,$)"
    ));
    let lu = w.e("IFCSIUNIT(*,.LENGTHUNIT.,$,.METRE.)");
    let au = w.e("IFCSIUNIT(*,.PLANEANGLEUNIT.,$,.RADIAN.)");
    let ua = w.e(&format!("IFCUNITASSIGNMENT((#{lu},#{au}))"));
    let g = w.guid();
    let proj = w.e(&format!(
        "IFCPROJECT('{g}',#{oh},'Synthetic {name}',$,$,$,$,(#{ctx}),#{ua})"
    ));
    let crs = w.e("IFCPROJECTEDCRS('EPSG:2056','CH1903+ / LV95','CH1903+',$,$,$,$)");
    w.e(&format!(
        "IFCMAPCONVERSION(#{ctx},#{crs},2600000.,1200000.,400.,1.,0.,$)"
    ));
    (oh, body, wcs, z, x, o, proj)
}

pub fn generate(spec: &Spec, mep: bool, seed: u64) -> String {
    let mut w = W {
        s: String::with_capacity(spec.storeys * spec.nx * spec.ny * 1400),
        id: 0,
        seed,
        n: 0,
    };
    let name = if mep {
        "synthetic-mep.ifc"
    } else {
        "synthetic-structure.ifc"
    };
    let (oh, body, wcs, z, x, _, proj) = header(&mut w, name);
    let g = w.guid();
    let site_lp = w.e(&format!("IFCLOCALPLACEMENT($,#{wcs})"));
    let site = w.e(&format!(
        "IFCSITE('{g}',#{oh},'Site',$,$,#{site_lp},$,$,.ELEMENT.,(47,22,0),(8,32,0),400.,$,$)"
    ));
    let g = w.guid();
    let bld_lp = w.e(&format!("IFCLOCALPLACEMENT(#{site_lp},#{wcs})"));
    let bld = w.e(&format!(
        "IFCBUILDING('{g}',#{oh},'Building',$,$,#{bld_lp},$,$,.ELEMENT.,$,$,$)"
    ));
    let g = w.guid();
    w.e(&format!(
        "IFCRELAGGREGATES('{g}',#{oh},$,$,#{proj},(#{site}))"
    ));
    let g = w.guid();
    w.e(&format!(
        "IFCRELAGGREGATES('{g}',#{oh},$,$,#{site},(#{bld}))"
    ));
    let ydir = w.e("IFCDIRECTION((0.,1.,0.))");
    let p2 = w.e("IFCCARTESIANPOINT((0.,0.))");
    let a2 = w.e(&format!("IFCAXIS2PLACEMENT2D(#{p2},$)"));
    let col = w.e(&format!(
        "IFCRECTANGLEPROFILEDEF(.AREA.,'C300',#{a2},0.3,0.3)"
    ));
    let beam = w.e(&format!(
        "IFCRECTANGLEPROFILEDEF(.AREA.,'B300x500',#{a2},0.5,0.3)"
    ));
    let slab_p2 = w.e("IFCCARTESIANPOINT((3.,3.))");
    let slab_a2 = w.e(&format!("IFCAXIS2PLACEMENT2D(#{slab_p2},$)"));
    let slab = w.e(&format!(
        "IFCRECTANGLEPROFILEDEF(.AREA.,'S6000',#{slab_a2},6.,6.)"
    ));
    let duct = w.e(&format!(
        "IFCRECTANGLEPROFILEDEF(.AREA.,'D600x300',#{a2},0.3,0.6)"
    ));
    let pipe = w.e(&format!(
        "IFCCIRCLEHOLLOWPROFILEDEF(.AREA.,'DN100',#{a2},0.05,0.005)"
    ));
    let mut storeys = Vec::new();
    let mut by_cat: Vec<(&str, Vec<u64>)> = vec![
        ("IFCCOLUMN", vec![]),
        ("IFCBEAM", vec![]),
        ("IFCSLAB", vec![]),
        ("IFCDUCTSEGMENT", vec![]),
        ("IFCPIPESEGMENT", vec![]),
    ];
    let h = 3.75;
    for s in 0..spec.storeys {
        let zf = s as f64 * h;
        let sp = w.e(&format!("IFCCARTESIANPOINT((0.,0.,{zf:.3}))"));
        let sa = w.e(&format!("IFCAXIS2PLACEMENT3D(#{sp},#{z},#{x})"));
        let slp = w.e(&format!("IFCLOCALPLACEMENT(#{bld_lp},#{sa})"));
        let g = w.guid();
        let st = w.e(&format!(
            "IFCBUILDINGSTOREY('{g}',#{oh},'Level {s:02}',$,$,#{slp},$,$,.ELEMENT.,{zf:.3})"
        ));
        let mut contained = Vec::new();
        storeys.push(st);
        let place = |w: &mut W, xyz: (f64, f64, f64), axis: u64| -> u64 {
            let p = w.e(&format!(
                "IFCCARTESIANPOINT(({:.3},{:.3},{:.3}))",
                xyz.0, xyz.1, xyz.2
            ));
            let a = if axis == 0 {
                w.e(&format!("IFCAXIS2PLACEMENT3D(#{p},$,$)"))
            } else {
                let r = if axis == 1 { x } else { ydir };
                w.e(&format!("IFCAXIS2PLACEMENT3D(#{p},#{r},#{z})"))
            };
            w.e(&format!("IFCLOCALPLACEMENT(#{slp},#{a})"))
        };
        let shape = |w: &mut W, prof: u64, depth: f64| -> u64 {
            let ex = w.e(&format!(
                "IFCEXTRUDEDAREASOLID(#{prof},#{wcs},#{z},{depth:.3})"
            ));
            let sr = w.e(&format!(
                "IFCSHAPEREPRESENTATION(#{body},'Body','SweptSolid',(#{ex}))"
            ));
            w.e(&format!("IFCPRODUCTDEFINITIONSHAPE($,$,(#{sr}))"))
        };
        for i in 0..spec.nx {
            for j in 0..spec.ny {
                let (bx, by) = (i as f64 * 6.0, j as f64 * 6.0);
                if !mep {
                    let lp = place(&mut w, (bx, by, 0.0), 0);
                    let ps = shape(&mut w, col, 3.0);
                    let g = w.guid();
                    let c = w.e(&format!(
                        "IFCCOLUMN('{g}',#{oh},'C-{s}-{i}-{j}',$,$,#{lp},#{ps},$,.COLUMN.)"
                    ));
                    let lp = place(&mut w, (bx, by, 3.25), 1);
                    let ps = shape(&mut w, beam, 6.0);
                    let g = w.guid();
                    let bxe = w.e(&format!(
                        "IFCBEAM('{g}',#{oh},'BX-{s}-{i}-{j}',$,$,#{lp},#{ps},$,.BEAM.)"
                    ));
                    let lp = place(&mut w, (bx, by, 3.25), 2);
                    let ps = shape(&mut w, beam, 6.0);
                    let g = w.guid();
                    let bye = w.e(&format!(
                        "IFCBEAM('{g}',#{oh},'BY-{s}-{i}-{j}',$,$,#{lp},#{ps},$,.BEAM.)"
                    ));
                    let lp = place(&mut w, (bx, by, 3.5), 0);
                    let ps = shape(&mut w, slab, 0.25);
                    let g = w.guid();
                    let sl = w.e(&format!(
                        "IFCSLAB('{g}',#{oh},'S-{s}-{i}-{j}',$,$,#{lp},#{ps},$,.FLOOR.)"
                    ));
                    contained.extend([c, bxe, bye, sl]);
                    by_cat[0].1.push(c);
                    by_cat[1].1.extend([bxe, bye]);
                    by_cat[2].1.push(sl);
                } else {
                    let clash_d = j % 5 == 0;
                    let (len, zc) = if clash_d { (6.0, 3.1) } else { (5.2, 2.6) };
                    let lp = place(
                        &mut w,
                        (bx + if clash_d { 0.5 } else { 0.4 }, by + 3.0, zc),
                        1,
                    );
                    let ps = shape(&mut w, duct, len);
                    let g = w.guid();
                    let d = w.e(&format!("IFCDUCTSEGMENT('{g}',#{oh},'D-{s}-{i}-{j}',$,$,#{lp},#{ps},$,.RIGIDSEGMENT.)"));
                    let clash_p = i % 7 == 0;
                    let (len, zc) = if clash_p { (6.2, 3.2) } else { (5.2, 2.2) };
                    let lp = place(&mut w, (bx + 1.5, by + 0.4, zc), 2);
                    let ps = shape(&mut w, pipe, len);
                    let g = w.guid();
                    let p = w.e(&format!("IFCPIPESEGMENT('{g}',#{oh},'P-{s}-{i}-{j}',$,$,#{lp},#{ps},$,.RIGIDSEGMENT.)"));
                    contained.extend([d, p]);
                    by_cat[3].1.push(d);
                    by_cat[4].1.push(p);
                }
            }
        }
        let list: Vec<String> = contained.iter().map(|c| format!("#{c}")).collect();
        let g = w.guid();
        w.e(&format!(
            "IFCRELCONTAINEDINSPATIALSTRUCTURE('{g}',#{oh},$,$,({}),#{st})",
            list.join(",")
        ));
    }
    let sl: Vec<String> = storeys.iter().map(|c| format!("#{c}")).collect();
    let g = w.guid();
    w.e(&format!(
        "IFCRELAGGREGATES('{g}',#{oh},$,$,#{bld},({}))",
        sl.join(",")
    ));
    for (cat, ids) in by_cat {
        if ids.is_empty() {
            continue;
        }
        let pv = w.e(&format!(
            "IFCPROPERTYSINGLEVALUE('Reference',$,IFCIDENTIFIER('{}'),$)",
            cat.trim_start_matches("IFC")
        ));
        let pv2 = w.e("IFCPROPERTYSINGLEVALUE('IsExternal',$,IFCBOOLEAN(.F.),$)");
        let g = w.guid();
        let ps = w.e(&format!(
            "IFCPROPERTYSET('{g}',#{oh},'Pset_Synthetic',$,(#{pv},#{pv2}))"
        ));
        let list: Vec<String> = ids.iter().map(|c| format!("#{c}")).collect();
        let g = w.guid();
        w.e(&format!(
            "IFCRELDEFINESBYPROPERTIES('{g}',#{oh},$,$,({}),#{ps})",
            list.join(",")
        ));
    }
    w.s.push_str("ENDSEC;\nEND-ISO-10303-21;\n");
    w.s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_synthetic_models_parse_and_clash() {
        let spec = Spec {
            storeys: 1,
            nx: 3,
            ny: 6,
        };
        let s = crate::ifc::load(generate(&spec, false, 1).as_bytes(), 24).unwrap();
        let m = crate::ifc::load(generate(&spec, true, 2).as_bytes(), 24).unwrap();
        assert_eq!(s.elements.len(), 3 * 6 * 4);
        assert_eq!(m.elements.len(), 3 * 6 * 2);
        assert!(s.elements.iter().all(|e| e.geom.kind == "mesh"));
        assert!(
            m.elements.iter().all(|e| e.geom.kind == "mesh"),
            "{:?}",
            m.elements
                .iter()
                .find(|e| e.geom.kind != "mesh")
                .map(|e| &e.geom)
        );
        assert_eq!(
            s.elements[0].storey.map(|x| s.spatial[x].name.as_str()),
            Some("Level 00")
        );
        assert!(ifc_guid(7, 1).len() == 22);
    }
}
