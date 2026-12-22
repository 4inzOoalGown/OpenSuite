use openbim_core::ifc;
use openbim_core::rooms::{collect, list, storey_table, Room};
use openbim_core::service::Host;
use openbim_core::sheet::Cell;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn text() -> String {
    std::fs::read_to_string(fixture("architecture.ifc"))
        .unwrap()
        .replace("\r\n", "\n")
}

fn rooms(src: &str) -> Vec<Room> {
    list(&ifc::load(src.as_bytes(), 24).unwrap())
}

fn with(src: &str, lines: &str) -> String {
    src.replacen(
        "ENDSEC;\nEND-ISO",
        &format!("{}\nENDSEC;\nEND-ISO", lines.trim()),
        1,
    )
}

fn line<'a>(src: &'a str, id: &str) -> &'a str {
    src.lines()
        .find(|l| l.starts_with(&format!("{id}=")))
        .unwrap()
}

fn close(v: Option<f64>, x: f64) {
    assert!((v.unwrap() - x).abs() < 1e-6, "{v:?} is not {x}");
}

#[test]
fn a_room_without_quantities_is_calculated() {
    let r = rooms(&text());
    assert_eq!(r.len(), 1);
    let r = &r[0];
    assert_eq!(
        (r.number.as_str(), r.name.as_str(), r.storey.as_str()),
        ("001", "Living room", "EG")
    );
    close(r.area.value, 72.96);
    close(r.height.value, 2.75);
    close(r.volume.value, 200.64);
    assert!(r.area.calculated && r.height.calculated && r.volume.calculated);
}

#[test]
fn file_values_come_first_and_wall_areas_are_never_the_floor() {
    let src = with(
        &text(),
        "#90001=IFCQUANTITYAREA('NetWallArea',$,$,95.);
#90002=IFCQUANTITYAREA('GrossFloorArea',$,$,80.);
#90003=IFCQUANTITYAREA('NetFloorArea',$,$,71.5);
#90004=IFCQUANTITYLENGTH('NetPerimeter',$,$,34.4);
#90005=IFCQUANTITYVOLUME('NetVolume',$,$,0.);
#90006=IFCELEMENTQUANTITY('2abcdefghijklmnopqrstu',$,'Qto_SpaceBaseQuantities',$,$,(#90001,#90002,#90003,#90004,#90005));
#90007=IFCRELDEFINESBYPROPERTIES('2abcdefghijklmnopqrstv',$,$,$,(#331),#90006);",
    );
    let r = rooms(&src).remove(0);
    close(r.area.value, 71.5);
    assert!(!r.area.calculated && r.area.basis == "NetFloorArea");
    close(r.height.value, 2.75);
    assert!(r.height.calculated);
    close(r.volume.value, 200.64);
    assert!(r.volume.calculated && !r.conflict);
    let walls = src
        .replace("'GrossFloorArea'", "'NetCeilingArea'")
        .replace("'NetFloorArea'", "'GrossWallArea'");
    let r = rooms(&walls).remove(0);
    assert!(r.area.calculated);
    close(r.area.value, 72.96);
}

#[test]
fn a_slanted_or_missing_body_has_no_floor_area() {
    let src = text();
    let shape = line(&src, "#327").to_string();
    let none = src.replace("$,#330,#327,'Living room'", "$,#330,$,'Living room'");
    let r = rooms(&none).remove(0);
    assert_eq!(
        (r.area.value, r.area.missing, r.volume.missing),
        (None, Some("no_geometry"), Some("no_geometry"))
    );
    assert!(shape.contains("IFCPRODUCTDEFINITIONSHAPE"));
    let solid = src
        .lines()
        .rfind(|l| {
            l.contains("IFCEXTRUDEDAREASOLID")
                && l[1..].split('=').next().unwrap().parse::<u32>().unwrap() < 327
        })
        .unwrap();
    let args: Vec<&str> = solid.split(',').collect();
    let slanted = src.replace(
        solid,
        &with_direction(solid, args[args.len() - 2], "#90001"),
    );
    let slanted = with(&slanted, "#90001=IFCDIRECTION((0.6,0.,0.8));");
    let r = rooms(&slanted).remove(0);
    assert_eq!((r.area.value, r.area.missing), (None, Some("shape")));
    close(r.volume.value, 72.96 * 2.75 * 0.8);
}

fn with_direction(l: &str, old: &str, new: &str) -> String {
    let at = l.rfind(old).unwrap();
    format!("{}{new}{}", &l[..at], &l[at + old.len()..])
}

#[test]
fn rooms_are_sorted_by_storey_and_number_and_summed() {
    let base = rooms(&text()).remove(0);
    let room = |n: &str, storey: &str, z: f64, guid: &str, area: Option<f64>| {
        let mut r = Room {
            number: n.into(),
            storey: storey.into(),
            elevation: Some(z),
            guid: guid.into(),
            ..base.clone()
        };
        r.area.value = area;
        r
    };
    let a = [
        room("10", "OG", 3.0, "a", Some(10.0)),
        room("9", "OG", 3.0, "b", Some(5.0)),
        room("R2", "UG", -3.0, "c", None),
    ];
    let b = [room("9", "OG", 403.0, "b", Some(5.0))];
    let r = collect(&[("m1", &a), ("m2", &b)]);
    let order: Vec<&str> = r.rooms.iter().map(|r| r.number.as_str()).collect();
    assert_eq!(order, ["R2", "9", "9", "10"]);
    assert_eq!(r.twice, 1);
    let t = storey_table(&r.rooms, true);
    assert_eq!(t.rows.len(), 3);
    assert_eq!(t.rows[0][4], Cell::Num(1.0));
    assert_eq!(t.rows[1][..2], ["OG".into(), 3.into()]);
    assert_eq!(t.rows[1][3], Cell::Num(20.0));
    assert_eq!(t.rows[2][3], Cell::Num(20.0));
}

#[test]
fn rooms_through_the_service_with_export() {
    let dir = tempfile::tempdir().unwrap();
    let h = Host::new(dir.path().join("data"));
    let call = |cmd: &str, args: Value| h.dispatch(cmd, &args);
    let e = call("add_model", json!({ "path": fixture("architecture.ifc") })).unwrap();
    let id = e["entry"]["id"].as_str().unwrap();
    let r = call("rooms", json!({ "models": [id] })).unwrap();
    assert_eq!(r["rooms"][0]["model"], id);
    let index = r["rooms"][0]["index"].clone();
    let m = call("room_mesh", json!({ "id": id, "index": index })).unwrap();
    assert_eq!(m["pos"].as_array().unwrap().len(), 36);
    assert!(call("room_mesh", json!({ "id": id, "index": 0 })).is_err());
    let out = dir.path().join("rooms");
    let args = |f: &str, only: Value| json!({ "models": [id], "path": out, "format": f, "only": only, "lang": "de" });
    call("export_rooms", args("csv", Value::Null)).unwrap();
    let csv = std::fs::read_to_string(out.with_extension("csv")).unwrap();
    assert!(
        csv.contains("EG;001;Living room;;72.96;berechnet;2.75;berechnet;200.64;berechnet;0;"),
        "{csv}"
    );
    assert!(call("export_rooms", args("csv", Value::Null)).is_err());
    let x = call("export_rooms", args("xlsx", json!([]))).unwrap();
    assert_eq!(x["rows"], 0);
}
