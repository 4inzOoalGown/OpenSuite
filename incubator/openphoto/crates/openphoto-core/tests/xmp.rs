use openphoto_core::service::Host;
use openphoto_core::xmp::{self, parse};
use openphoto_core::{catalog, synth};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

struct T {
    _dir: tempfile::TempDir,
    root: PathBuf,
    out: PathBuf,
    host: Host,
}

fn setup() -> T {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("photos");
    synth::fixtures(&root).unwrap();
    T {
        root,
        out: dir.path().join("out"),
        host: Host::new(dir.path().join("data")),
        _dir: dir,
    }
}

impl T {
    fn call(&self, cmd: &str, args: Value) -> Value {
        self.host
            .run(cmd, &args, &|_| {})
            .unwrap_or_else(|e| panic!("{cmd}: {}", e.to_json()))
    }
    fn import(&self) -> Value {
        self.call("import", json!({ "path": self.root }))
    }
    fn photo(&self, name: &str) -> catalog::Photo {
        let c = self.host.db().unwrap();
        catalog::photos(&c, &catalog::Filter::default())
            .unwrap()
            .into_iter()
            .find(|p| p.name == name && p.copy_name.is_none())
            .unwrap()
    }
    fn side(&self, name: &str, text: &str) {
        std::fs::write(self.root.join(name), text).unwrap();
    }
}

fn wrap(attrs: &str, body: &str) -> String {
    format!(
        r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:xmp="http://ns.adobe.com/xap/1.0/" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:crs="http://ns.adobe.com/camera-raw-settings/1.0/" xmlns:darktable="http://darktable.sf.net/" {attrs}>{body}</rdf:Description></rdf:RDF></x:xmpmeta>"#
    )
}

fn fields(p: &catalog::Photo) -> (i64, i64, String, String, String, Vec<String>) {
    (
        p.rating,
        p.flag,
        p.label.clone(),
        p.title.clone(),
        p.caption.clone(),
        p.keywords.clone(),
    )
}

#[test]
fn reads_attribute_and_element_forms_and_ignores_everything_else() {
    let s = parse(
        wrap(
            r#"xmp:Rating="3" xmp:Label="Grün" crs:Exposure2012="+2.00""#,
            r#"<dc:title><rdf:Alt><rdf:li xml:lang="en">Other</rdf:li><rdf:li xml:lang="x-default">A &amp; B &#x263A;</rdf:li></rdf:Alt></dc:title>
               <crs:Look><rdf:Description crs:Name="x"><dc:title>Nested</dc:title></rdf:Description></crs:Look>
               <dc:subject><rdf:Bag><rdf:li> Bern </rdf:li><rdf:li>bern</rdf:li><rdf:li><![CDATA[a<b]]></rdf:li></rdf:Bag></dc:subject>"#,
        )
        .as_bytes(),
    )
    .unwrap();
    assert_eq!((s.rating, s.rejected), (Some(3), Some(false)));
    assert_eq!(s.label.as_deref(), Some("green"));
    assert_eq!(s.title.as_deref(), Some("A & B ☺"));
    assert_eq!(s.caption, None);
    assert_eq!(s.keywords.unwrap(), ["Bern", "a<b"]);

    let s = parse(
        ("\u{feff}".to_string()
            + &wrap(
                "",
                "<xmp:Rating>-1</xmp:Rating><xmp:Label>Yellow</xmp:Label><dc:description>Plain</dc:description>",
            ))
            .as_bytes(),
    )
    .unwrap();
    assert_eq!((s.rating, s.rejected), (None, Some(true)));
    assert_eq!(s.label.as_deref(), Some("yellow"));
    assert_eq!(s.caption.as_deref(), Some("Plain"));

    let s = parse(
        wrap(
            r#"xmp:Rating="2""#,
            "<darktable:colorlabels><rdf:Seq><rdf:li>3</rdf:li></rdf:Seq></darktable:colorlabels>",
        )
        .as_bytes(),
    )
    .unwrap();
    assert_eq!(s.label.as_deref(), Some("blue"));
}

#[test]
fn values_the_catalogue_cannot_hold_are_skipped_and_named() {
    let long = "x".repeat(2001);
    let s = parse(
        wrap(
            r#"xmp:Rating="9" xmp:Label="Second""#,
            &format!("<dc:title>{long}</dc:title><dc:subject><rdf:Bag><rdf:li>ok</rdf:li><rdf:li>{}</rdf:li></rdf:Bag></dc:subject>", "k".repeat(101)),
        )
        .as_bytes(),
    )
    .unwrap();
    assert_eq!(s.skipped, ["rating", "label", "title", "keywords"]);
    assert_eq!((s.rating, s.label, s.title), (None, None, None));
    assert_eq!(s.keywords.unwrap(), ["ok"]);
    let many: String = (0..1001)
        .map(|i| format!("<rdf:li>k{i}</rdf:li>"))
        .collect();
    let s = parse(
        wrap(
            r#"xmp:CreatorTool="OpenPhoto 0.1.0""#,
            &format!("<dc:subject><rdf:Bag>{many}</rdf:Bag></dc:subject>"),
        )
        .as_bytes(),
    )
    .unwrap();
    assert_eq!((s.keywords, s.skipped), (None, vec!["keywords"]));
    for bad in ["NaN", "inf", "-2", "5.5", "four"] {
        let s = parse(wrap(&format!("xmp:Rating=\"{bad}\""), "").as_bytes()).unwrap();
        assert_eq!((s.rating, s.rejected), (None, None), "{bad}");
    }
}

#[test]
fn hostile_and_broken_files_are_errors() {
    let code = |b: &[u8]| parse(b).unwrap_err().code;
    assert_eq!(code(b""), "xmp_invalid");
    assert_eq!(code(b"<a/>"), "xmp_invalid");
    assert_eq!(code(b"\xff\xfe<\0a\0"), "xmp_invalid");
    let ok = wrap(r#"xmp:Rating="3""#, "<dc:title>T</dc:title>");
    let bomb = format!(
        "<!DOCTYPE x [<!ENTITY a \"aaaa\"><!ENTITY f SYSTEM \"file:///etc/passwd\">]>{}",
        ok.replace(">T<", ">&f;&a;<")
    );
    assert_eq!(code(bomb.as_bytes()), "xmp_invalid");
    assert_eq!(code(ok.replace(">T<", ">&f;<").as_bytes()), "xmp_invalid");
    assert_eq!(code(ok.replace(">T<", ">&#0;<").as_bytes()), "xmp_invalid");
    let deep = format!("{}{}", "<b>".repeat(100), "</b>".repeat(100));
    assert_eq!(code(wrap("", &deep).as_bytes()), "xmp_invalid");
    for i in 0..ok.len() {
        assert!(parse(&ok.as_bytes()[..i]).is_err(), "cut at {i}");
        let mut b = ok.clone().into_bytes();
        for v in [b'<', b'&', b'"', 0, 0xff] {
            b[i] = v;
            let _ = parse(&b);
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let big = dir.path().join("big.xmp");
    std::fs::File::create(&big)
        .unwrap()
        .set_len(xmp::MAX_BYTES + 1)
        .unwrap();
    assert_eq!(xmp::read(&big).unwrap_err().code, "too_large");
}

#[test]
fn import_fills_the_catalogue_from_sidecars_and_reports_broken_ones() {
    let t = setup();
    t.side(
        "gradient.xmp",
        &wrap(
            r#"xmp:Rating="4" xmp:Label="Red""#,
            "<dc:title>From sidecar</dc:title><dc:subject><rdf:Bag><rdf:li>Aare</rdf:li></rdf:Bag></dc:subject>",
        ),
    );
    t.side("patches.png.xmp", &wrap(r#"xmp:Rating="-1""#, ""));
    t.side("day2/noise.xmp", "<x:xmpmeta");
    let r = t.import();
    assert_eq!(
        r["added"].as_array().unwrap().len(),
        if cfg!(feature = "raw") { 5 } else { 4 }
    );
    assert_eq!(r["sidecars"], 2);
    let issues = r["sidecar_issues"].as_array().unwrap();
    assert_eq!(issues.len(), 1, "{issues:?}");
    assert_eq!(issues[0]["code"], "xmp_invalid");
    assert!(issues[0]["path"].as_str().unwrap().ends_with("noise.xmp"));
    let g = t.photo("gradient.jpg");
    assert_eq!(
        (g.rating, g.label.as_str(), g.title.as_str()),
        (4, "red", "From sidecar")
    );
    assert_eq!(g.keywords, ["Aare"]);
    let p = t.photo("patches.png");
    assert_eq!((p.rating, p.flag), (0, -1));
    let d = t.call("photo", json!({ "id": p.id }));
    assert_eq!(d["sidecar"], true, "darktable naming counts as a sidecar");
    assert_eq!(d["edit"], json!(openphoto_core::edit::Edit::default()));

    let off = Host::new(t.out.join("data"));
    let r = off
        .run(
            "import",
            &json!({ "path": t.root, "read_xmp": false }),
            &|_| {},
        )
        .unwrap();
    assert_eq!(
        (r["sidecars"].as_i64(), r["sidecar_issues"].clone()),
        (Some(0), json!([]))
    );
    let l = off
        .run("photos", &json!({ "filter": { "min_rating": 1 } }), &|_| {})
        .unwrap();
    assert_eq!(l, json!([]));
}

#[test]
fn write_and_read_back_is_lossless() {
    let t = setup();
    t.import();
    let id = t.photo("gradient.jpg").id;
    let cases = [
        json!({ "rating": 5, "flag": 0, "label": "purple", "title": "  Zürich <&> \"quoted\" ]]> ", "caption": "Line 1\r\nLine 2\n\tTab\r\u{85}\u{2028}😀" }),
        json!({ "rating": 4, "flag": -1, "label": "", "title": "&amp; &#10;", "caption": "" }),
        json!({ "rating": 0, "flag": 0, "label": "green", "title": "", "caption": "x" }),
    ];
    let words = json!(["Bern", "a & b", "<tag>", "Été", "with, comma"]);
    for (i, case) in cases.iter().enumerate() {
        let mut set = case.clone();
        set["ids"] = json!([id]);
        t.call("set_meta", set);
        let old = json!(t.photo("gradient.jpg").keywords);
        t.call("keywords", json!({ "ids": [id], "remove": old }));
        if i != 2 {
            t.call("keywords", json!({ "ids": [id], "add": words }));
        }
        let before = fields(&t.photo("gradient.jpg"));
        t.call("write_xmp", json!({ "ids": [id], "overwrite": true }));
        let r = t.call("read_xmp", json!({ "ids": [id] }));
        assert_eq!(r["changes"], json!([]), "case {i}: {r}");
        assert_eq!(
            (r["unchanged"].as_i64(), r["issues"].clone()),
            (Some(1), json!([]))
        );

        let fresh = T {
            host: Host::new(t.out.join(format!("fresh{i}"))),
            root: t.root.clone(),
            out: t.out.clone(),
            _dir: tempfile::tempdir().unwrap(),
        };
        fresh.import();
        assert_eq!(fields(&fresh.photo("gradient.jpg")), before, "case {i}");
        let fid = fresh.photo("gradient.jpg").id;
        fresh.call(
            "set_meta",
            json!({ "ids": [fid], "rating": 1, "flag": 0, "label": "blue", "title": "x1", "caption": "y1" }),
        );
        fresh.call("keywords", json!({ "ids": [fid], "add": ["extra"] }));
        fresh.call("read_xmp", json!({ "ids": [fid], "apply": true }));
        assert_eq!(
            fields(&fresh.photo("gradient.jpg")),
            before,
            "case {i} again"
        );
    }
}

#[test]
fn reading_for_known_photos_shows_the_changes_first() {
    let t = setup();
    t.import();
    let (g, p, n) = (
        t.photo("gradient.jpg"),
        t.photo("patches.png"),
        t.photo("noise.png"),
    );
    t.call(
        "set_meta",
        json!({ "ids": [g.id], "rating": 1, "flag": 1, "title": "Mine", "caption": "Keep" }),
    );
    let copy = t.call("virtual_copy", json!({ "id": g.id }))["id"].clone();
    t.side(
        "gradient.xmp",
        &wrap(r#"xmp:Rating="5""#, "<dc:title>Theirs</dc:title>"),
    );
    t.side("gradient.jpg.xmp", &wrap(r#"xmp:Rating="2""#, ""));
    t.side("day2/noise.xmp", "broken");
    let ids = json!([g.id, p.id, n.id, copy]);
    let r = t.call("read_xmp", json!({ "ids": ids }));
    assert_eq!(r["applied"], false);
    assert_eq!(r["changes"].as_array().unwrap().len(), 1);
    assert_eq!(r["changes"][0]["fields"], json!(["rating", "title"]));
    assert_eq!(
        (r["missing"].as_i64(), r["skipped_copies"].clone()),
        (Some(1), json!([copy]))
    );
    assert_eq!(r["issues"][0]["code"], "xmp_invalid");
    assert_eq!(t.photo("gradient.jpg").title, "Mine", "nothing stored yet");
    let r = t.call("read_xmp", json!({ "ids": ids, "apply": true }));
    assert_eq!(r["changes"].as_array().unwrap().len(), 1);
    let now = t.photo("gradient.jpg");
    assert_eq!(
        (
            now.rating,
            now.flag,
            now.title.as_str(),
            now.caption.as_str()
        ),
        (5, 1, "Theirs", "Keep"),
        "pick flag and fields missing in the sidecar stay"
    );
    let r = t.call("read_xmp", json!({ "ids": ids, "apply": true }));
    assert_eq!(
        (r["changes"].clone(), r["unchanged"].as_i64()),
        (json!([]), Some(1))
    );
    let e = t
        .host
        .run("read_xmp", &json!({ "ids": [999] }), &|_| {})
        .unwrap_err();
    assert_eq!(e.code, "not_found");
}

fn packet(path: &Path) -> Option<Vec<u8>> {
    use image::ImageDecoder;
    let mut d = image::ImageReader::open(path)
        .unwrap()
        .with_guessed_format()
        .unwrap()
        .into_decoder()
        .unwrap();
    d.xmp_metadata().unwrap()
}

#[test]
fn exports_carry_an_xmp_packet_only_with_all_metadata() {
    let t = setup();
    t.import();
    let id = t.photo("gradient.jpg").id;
    t.call(
        "set_meta",
        json!({ "ids": [id], "rating": 4, "label": "blue", "title": "Tïtle", "caption": "a < b" }),
    );
    t.call("keywords", json!({ "ids": [id], "add": ["Aare", "Bern"] }));
    let export = |format: &str, meta: &str| {
        let r = t.call("export", json!({ "ids": [id], "settings": { "dir": t.out, "format": format, "metadata": meta, "template": format!("{{name}}-{meta}") } }));
        assert_eq!(r["warnings"], json!([]));
        PathBuf::from(r["written"][0]["path"].as_str().unwrap())
    };
    for format in ["jpeg", "png"] {
        let all = export(format, "all");
        let s = parse(&packet(&all).expect(format)).unwrap();
        assert_eq!(
            (s.rating, s.label.as_deref(), s.title.as_deref()),
            (Some(4), Some("blue"), Some("Tïtle"))
        );
        assert_eq!(s.caption.as_deref(), Some("a < b"));
        assert_eq!(s.keywords.unwrap(), ["Aare", "Bern"]);
        let plain = export(format, "none");
        assert_eq!(
            image::open(&all).unwrap(),
            image::open(&plain).unwrap(),
            "same pixels"
        );
        assert!(openphoto_core::meta::read(&all).unwrap().make.is_some());
        assert_eq!(packet(&plain), None);
        assert_eq!(packet(&export(format, "copyright")), None);
    }
    let bytes = std::fs::read(export("tiff", "all")).unwrap();
    assert!(!bytes.windows(9).any(|w| w == b"x:xmpmeta"));

    let many: Vec<String> = (0..900)
        .map(|i| format!("{i:03}{}", "k".repeat(90)))
        .collect();
    t.call("keywords", json!({ "ids": [id], "add": many }));
    let r = t.call(
        "export",
        json!({ "ids": [id], "settings": { "dir": t.out, "template": "long" } }),
    );
    assert_eq!(r["written"].as_array().unwrap().len(), 1);
    assert_eq!(r["warnings"][0]["code"], "xmp_too_long");
    assert!(image::open(t.out.join("long.jpg")).is_ok());
}
