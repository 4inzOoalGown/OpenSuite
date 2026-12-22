use openbim_core::compare::{self, Tolerance};
use openbim_core::ifc;
use openbim_core::quantities::{measure, ElementQuantity};
use openbim_core::service::Host;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

fn text(name: &str) -> String {
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    std::fs::read_to_string(p.join(name))
        .unwrap()
        .replace("\r\n", "\n")
}

fn model(s: &str) -> ifc::Model {
    ifc::load(s.as_bytes(), 24).unwrap()
}

fn at(m: &ifc::Model, name: &str) -> usize {
    m.elements
        .iter()
        .position(|e| e.name.starts_with(name))
        .unwrap_or_else(|| panic!("no element {name}"))
}

fn near(q: &ElementQuantity, k: usize, value: f64, calculated: bool, basis: &str) {
    let v = q.values[k].as_ref().unwrap();
    assert!((v.value - value).abs() < 1e-6, "{v:?} is not {value}");
    assert_eq!((v.calculated, v.basis.as_str()), (calculated, basis));
}

fn add_lines(src: &str, lines: &str) -> String {
    src.replacen(
        "ENDSEC;\nEND-ISO",
        &format!("{}\nENDSEC;\nEND-ISO", lines.trim()),
        1,
    )
}

fn id_of(src: &str, name: &str) -> String {
    let l = src
        .lines()
        .find(|l| l.contains(&format!("'{name}")))
        .unwrap();
    l.split('=').next().unwrap().to_string()
}

fn shuffled(src: &str) -> String {
    let (head, rest) = src.split_once("DATA;\n").unwrap();
    let (body, tail) = rest.split_once("ENDSEC;").unwrap();
    let mut lines: Vec<String> = body
        .lines()
        .map(|l| {
            let mut out = String::new();
            let mut it = l.split('#');
            out.push_str(it.next().unwrap());
            for part in it {
                let n = part.bytes().take_while(|b| b.is_ascii_digit()).count();
                let id: u64 = part[..n].parse().unwrap();
                out.push_str(&format!("#{}{}", 900_000 - id * 7, &part[n..]));
            }
            out
        })
        .collect();
    lines.reverse();
    format!("{head}DATA;\n{}\nENDSEC;{tail}", lines.join("\n"))
}

#[test]
fn file_values_come_first_and_calculated_values_are_marked() {
    let m = model(&text("architecture.ifc"));
    let q = measure(&m);
    let w1 = &q[at(&m, "W-01")];
    near(w1, 0, 10.0, false, "Length");
    near(w1, 1, 27.5, true, "side");
    near(w1, 2, 5.08, false, "NetVolume");
    assert!(w1.values[1].as_ref().unwrap().openings);
    assert!(!w1.values[2].as_ref().unwrap().openings);
    let w2 = &q[at(&m, "W-02")];
    near(w2, 0, 8.0, true, "wall");
    near(w2, 2, 4.4, true, "mesh");
    assert!(w2.values[2].as_ref().unwrap().openings);
    assert!(!q[at(&m, "W-04")].values[2].as_ref().unwrap().openings);
    let slab = &q[at(&m, "D-OG")];
    near(slab, 1, 79.0, true, "base");
    near(slab, 2, 19.75, true, "mesh");
    near(&q[at(&m, "Ceiling panel")], 1, 4.0, true, "base");
    assert_eq!(slab.values[0], Err("not_defined"));
    assert_eq!(q[at(&m, "Railing")].values[2], Err("no_geometry"));
    assert_eq!(q[at(&m, "Stair")].values[2], Err("not_exact"));
    near(&q[at(&m, "Table")], 2, 1.6 * 0.8 * 0.75, true, "mesh");
}

#[test]
fn approximated_geometry_is_not_measured() {
    let m = model(&text("structure.ifc"));
    let q = measure(&m);
    let c = &q[at(&m, "S-C1")];
    near(c, 0, 2.25, true, "axis");
    assert_eq!(c.values[2], Err("not_exact"));
    assert_eq!(
        q[at(&m, "S-M1")].values,
        [Err("boolean"), Err("boolean"), Err("boolean")]
    );
    let m = model(&text("mep.ifc"));
    let q = measure(&m);
    let p = &q[at(&m, "Heating pipe")];
    near(p, 0, 10.0, true, "axis");
    assert_eq!(p.values[2], Err("curved"));
    near(&q[at(&m, "Riser")], 0, 3.7, true, "axis");
    near(
        &q[at(&m, "Supply duct")],
        1,
        0.36 + 1.8 * 12.0,
        true,
        "surface",
    );
}

#[test]
fn units_and_localised_names_of_quantity_sets() {
    let s = text("structure.ifc");
    let (b1, b2) = (id_of(&s, "S-B1"), id_of(&s, "S-B2"));
    let f1 = id_of(&s, "S-F1");
    let s = s.replacen("IFCUNITASSIGNMENT((", "IFCUNITASSIGNMENT((#9001,#9002,", 1);
    let s = add_lines(
        &s,
        &format!(
            "#9001=IFCSIUNIT(*,.AREAUNIT.,$,.SQUARE_METRE.);
#9002=IFCSIUNIT(*,.VOLUMEUNIT.,$,.CUBIC_METRE.);
#9003=IFCMEASUREWITHUNIT(IFCAREAMEASURE(0.09290304),#9001);
#9004=IFCCONVERSIONBASEDUNIT($,.AREAUNIT.,'SQUARE FOOT',#9003);
#9010=IFCQUANTITYLENGTH('L\\X2\\00E4\\X0\\nge',$,$,6800.);
#9011=IFCQUANTITYVOLUME('Bruttovolumen',$,$,1.1);
#9012=IFCQUANTITYVOLUME('Netto-Volumen',$,$,1.02);
#9013=IFCQUANTITYAREA('Oberfl\\X2\\00E4\\X0\\che',$,#9004,100.);
#9014=IFCQUANTITYLENGTH('Breite',$,$,300.);
#9020=IFCELEMENTQUANTITY('0000000000000000000001',$,'Mengen aus CAD',$,$,(#9010,#9011,#9012,#9013,#9014));
#9021=IFCRELDEFINESBYPROPERTIES('0000000000000000000002',$,$,$,({b1}),#9020);
#9030=IFCQUANTITYVOLUME('Objem',$,$,1.5);
#9031=IFCQUANTITYLENGTH('Szer',$,$,300.);
#9032=IFCQUANTITYAREA('Pole',$,$,3.);
#9040=IFCELEMENTQUANTITY('0000000000000000000003',$,'Ilosci',$,$,(#9030,#9031,#9032));
#9041=IFCRELDEFINESBYPROPERTIES('0000000000000000000004',$,$,$,({b2}),#9040);
#9050=IFCQUANTITYVOLUME('Volume',$,$,-1.);
#9051=IFCQUANTITYVOLUME('GrossVolume',$,$,1.E999);
#9052=IFCELEMENTQUANTITY('0000000000000000000005',$,'BaseQuantities',$,$,(#9050,#9051,#9052));
#9053=IFCRELDEFINESBYPROPERTIES('0000000000000000000006',$,$,$,({f1}),#9052);"
        ),
    );
    let m = model(&s);
    let q = measure(&m);
    let b = &q[at(&m, "S-B1")];
    near(b, 0, 6.8, false, "Länge");
    near(b, 1, 9.290304, false, "Oberfläche");
    near(b, 2, 1.02, false, "Netto-Volumen");
    let b = &q[at(&m, "S-B2")];
    near(b, 0, 9.6, true, "axis");
    near(b, 1, 2.0 * 0.15 + 1.6 * 9.6, true, "surface");
    near(b, 2, 1.5, false, "Objem");
    near(&q[at(&m, "S-F1")], 2, 0.75, true, "mesh");
    let props = ifc::element_props(&m, m.elements[at(&m, "S-B1")].id);
    let v = |n: &str| props.iter().find(|p| p.name == n).unwrap().value.clone();
    assert_eq!(v("Bruttovolumen"), "1.1");
    assert_eq!(v("Länge"), "6.8");
}

#[test]
fn comparison_ignores_order_step_ids_and_small_numbers() {
    let a = text("architecture.ifc");
    let old = model(&a);
    let d = compare::diff(&old, &model(&shuffled(&a)));
    assert_eq!(
        (d.added.len(), d.removed.len(), d.changed.len(), d.unchanged),
        (0, 0, 0, 12),
        "{:?}",
        d.changed
    );
    assert!(d.not_comparable >= 2);
    let b = a
        .replace("'NetVolume',$,$,5.08", "'NetVolume',$,$,5.0800001")
        .replace(
            "IFCCARTESIANPOINT((1.,1.,2.6))",
            "IFCCARTESIANPOINT((1.0004,1.,2.6))",
        );
    assert_ne!(a, b);
    let new = model(&shuffled(&b));
    assert_eq!(compare::diff(&old, &new).changed.len(), 0);
    let strict = Tolerance {
        length: 0.0001,
        number: 0.0,
    };
    let d = compare::diff_with(&old, &new, &strict);
    assert_eq!(d.changed.len(), 1, "{:?}", d.changed);
    assert_eq!(d.changed[0].kinds, ["position"]);
}

#[test]
fn changes_are_separated_by_kind() {
    let a = text("architecture.ifc");
    let old = model(&a);
    let rev2 = compare::diff(&old, &model(&text("architecture-rev2.ifc")));
    let kinds = |d: &compare::Diff, n: &str| {
        d.changed
            .iter()
            .find(|c| c.name.starts_with(n))
            .map(|c| c.kinds.clone())
            .unwrap_or_default()
    };
    assert_eq!(kinds(&rev2, "W-01"), ["properties"]);
    assert_eq!(kinds(&rev2, "W-03"), ["geometry", "position"]);
    let w3 = rev2
        .changed
        .iter()
        .find(|c| c.name == "W-03 North")
        .unwrap();
    assert!(w3
        .changes
        .iter()
        .any(|c| c.field == "Openings" && c.old.starts_with("1: ") && c.new.starts_with("0")));

    let table = id_of(&a, "Table");
    let line = a
        .lines()
        .find(|l| l.starts_with(&format!("{table}=")))
        .unwrap();
    let lp = line.split(",#").nth(2).unwrap().split(',').next().unwrap();
    let lp_line = a
        .lines()
        .find(|l| l.starts_with(&format!("#{lp}=")))
        .unwrap();
    let ax = lp_line.rsplit('#').next().unwrap().trim_end_matches(");");
    let ax_line = a
        .lines()
        .find(|l| l.starts_with(&format!("#{ax}=")))
        .unwrap();
    let turned = a.replace(ax_line, &ax_line.replace(",$,$)", ",$,#9000)"));
    let turned = add_lines(&turned, "#9000=IFCDIRECTION((0.6,0.8,0.));");
    let d = compare::diff(&old, &model(&turned));
    assert_eq!(kinds(&d, "Table"), ["position"]);
    assert!(d.changed[0].rotated);

    let bigger = a.replace("(1.6,0.8,0.75)", "(1.6,0.8,0.85)");
    assert_ne!(bigger, a);
    let d = compare::diff(&old, &model(&bigger));
    assert_eq!(kinds(&d, "Table"), ["geometry"]);

    let (eg, og) = (id_of(&a, "EG'"), id_of(&a, "1.OG'"));
    let rel = a
        .lines()
        .find(|l| l.contains("CONTAINEDIN") && l.ends_with(&format!(",{eg});")))
        .unwrap();
    let moved = a.replace(rel, &rel.replace(&format!("{table},"), ""));
    let moved = add_lines(
        &moved,
        &format!("#9000=IFCRELCONTAINEDINSPATIALSTRUCTURE('0000000000000000000009',$,$,$,({table}),{og});"),
    );
    let d = compare::diff(&old, &model(&moved));
    assert_eq!(d.changed.len(), 1);
    assert_eq!(kinds(&d, "Table"), ["storey"]);
    assert_eq!(
        (
            d.changed[0].changes[0].old.as_str(),
            d.changed[0].changes[0].new.as_str()
        ),
        ("EG", "1.OG")
    );

    let renamed = a.replace("'1.OG'", "'Level 1'");
    let d = compare::diff(&old, &model(&renamed));
    assert_eq!((d.changed.len(), d.storeys.len()), (0, 1));
}

fn call(h: &Host, cmd: &str, args: Value) -> Result<Value, Value> {
    h.dispatch(cmd, &args)
        .map_err(|e| serde_json::from_str(&e).unwrap())
}

fn project() -> (tempfile::TempDir, Host, Vec<String>) {
    let dir = tempfile::tempdir().unwrap();
    let h = Host::new(dir.path().join("data"));
    let ids = ["architecture.ifc", "structure.ifc", "architecture-rev2.ifc"]
        .iter()
        .map(|n| {
            let p: PathBuf = dir.path().join(n);
            std::fs::write(&p, text(n)).unwrap();
            let r = call(&h, "add_model", json!({ "path": p })).unwrap();
            r["entry"]["id"].as_str().unwrap().to_string()
        })
        .collect();
    (dir, h, ids)
}

#[test]
fn grouping_and_exports_through_the_service() {
    let (dir, h, ids) = project();
    let models = json!([ids[0], ids[1]]);
    let by = json!([{ "k": "storey" }, { "k": "category" }]);
    let q = call(&h, "quantities", json!({ "models": models, "by": by })).unwrap();
    assert_eq!(q["total"]["count"], 19);
    let rows = q["rows"].as_array().unwrap();
    let walls = rows
        .iter()
        .find(|r| r["key"] == json!(["EG", "IFCWALL"]))
        .unwrap();
    assert_eq!(walls["count"], 4);
    let v = &walls["measures"][2];
    assert_eq!(
        (&v["file"]["n"], &v["calculated"]["n"]),
        (&json!(1), &json!(3))
    );
    assert!((v["file"]["sum"].as_f64().unwrap() - 5.08).abs() < 1e-9);
    assert!(
        (v["calculated"]["sum"].as_f64().unwrap() - 14.3).abs() < 1e-6,
        "{v}"
    );
    assert_eq!(v["calculated"]["openings"], 2);
    assert_eq!(walls["items"][&ids[0]].as_array().unwrap().len(), 4);
    assert_eq!(rows.last().unwrap()["key"][0], "1.OG");

    let props = call(&h, "quantity_props", json!({ "models": models })).unwrap();
    assert!(props
        .as_array()
        .unwrap()
        .iter()
        .any(|p| p["set"] == "Pset_WallCommon" && p["name"] == "FireRating" && p["n"] == 4));
    let by_prop = json!([{ "k": "property", "set": "Pset_WallCommon", "name": "FireRating" }]);
    let q = call(&h, "quantities", json!({ "models": models, "by": by_prop })).unwrap();
    assert_eq!(q["rows"][0]["key"], json!(["EI 30"]));
    assert_eq!(q["rows"][1]["key"], json!([null]));

    let out = dir.path().join("mengen");
    let args =
        |f: &str| json!({ "models": models, "by": by, "path": out, "format": f, "lang": "de" });
    let r = call(&h, "export_quantities", args("csv")).unwrap();
    let csv = std::fs::read_to_string(r["path"].as_str().unwrap()).unwrap();
    assert!(r["path"].as_str().unwrap().ends_with("mengen.csv"));
    assert!(
        csv.contains("Geschoss;Kategorie;Anzahl;Länge aus der Datei [m]"),
        "{csv}"
    );
    assert!(
        csv.contains("\r\nEG;Wand;4;10;1;Length (1);26;3;Wandlänge (3);0"),
        "{csv}"
    );
    assert_eq!(
        call(&h, "export_quantities", args("csv")).unwrap_err()["code"],
        "file_exists"
    );
    assert_eq!(
        std::fs::read_to_string(out.with_extension("csv")).unwrap(),
        csv
    );
    let r = call(&h, "export_quantities", args("xlsx")).unwrap();
    assert!(std::fs::read(r["path"].as_str().unwrap())
        .unwrap()
        .starts_with(b"PK"));
    assert_eq!(
        call(&h, "export_quantities", args("pdf")).unwrap_err()["code"],
        "invalid"
    );
    assert_eq!(
        call(&h, "quantities", json!({ "models": models, "by": [] })).unwrap_err()["code"],
        "invalid"
    );

    let cmp = |extra: Value| {
        let mut a = json!({ "old": ids[0], "new": ids[2], "path": dir.path().join("diff.csv"), "lang": "en" });
        a.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        call(&h, "export_compare", a)
    };
    let r = cmp(json!({})).unwrap();
    let csv = std::fs::read_to_string(dir.path().join("diff.csv")).unwrap();
    assert_eq!(
        csv.lines().count(),
        r["rows"].as_u64().unwrap() as usize + 1
    );
    assert!(
        csv.contains("Pset_WallCommon.FireRating,EI 30,EI 60"),
        "{csv}"
    );
    assert!(
        csv.contains("Centre X / Y / Z [m],5.000 / 7.900 / 1.375,5.000 / 8.400 / 1.375"),
        "{csv}"
    );
    assert_eq!(cmp(json!({})).unwrap_err()["code"], "file_exists");
    assert_eq!(
        cmp(json!({ "tolerance": { "length": -1.0, "number": 0.0 } })).unwrap_err()["code"],
        "invalid"
    );
}
