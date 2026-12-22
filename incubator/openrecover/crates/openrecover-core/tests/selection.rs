mod fixtures;

use fixtures::*;
use openrecover_core::manifest::Item;
use openrecover_core::output::MARGIN;
use openrecover_core::source::Reader;
use openrecover_core::{
    preview, recover_selected, scan, service, Error, Kind, Options, Outcome, Progress, Report,
};
use serde_json::{json, Value};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

fn sample() -> Image {
    let mut img = Image::new(301);
    let mut rng = Rng::new(302);
    img.filler(3_000);
    img.put(Kind::Png, &png(&mut rng, 9_000));
    img.filler(3_000);
    img.put(Kind::Docx, &office(&mut rng, Kind::Docx, 5_000));
    img.filler(3_000);
    img.put(Kind::Mp4, &mp4(&mut rng, 20_000, b"mp42", false));
    img.filler(3_000);
    img.put(Kind::Gif, &gif(&mut rng, 900));
    img.filler(3_000);
    img
}

fn list(fx: &Fx) -> Report {
    scan(
        &fx.image,
        &Options::default(),
        &AtomicBool::new(false),
        &mut |_| {},
    )
    .unwrap()
}

fn items(r: &Report, kinds: &[Kind]) -> Vec<Item> {
    r.files
        .iter()
        .filter(|f| kinds.contains(&f.kind))
        .map(|f| Item {
            offset: f.offset,
            length: f.length,
            kind: f.kind,
        })
        .collect()
}

#[test]
fn a_scan_lists_files_live_and_writes_nothing() {
    let img = sample();
    let fx = setup(&img.data);
    let mut live = vec![];
    let opts = Options {
        chunk: 4096,
        tick_ms: 0,
        ..Options::default()
    };
    let mut early = 0;
    let r = scan(
        &fx.image,
        &opts,
        &AtomicBool::new(false),
        &mut |p: &Progress| {
            live.extend(p.fresh.clone());
            if p.scanned < p.total {
                early = live.len();
            }
        },
    )
    .unwrap();
    assert_eq!(r.outcome, Outcome::Completed);
    assert_eq!((r.id.as_str(), r.output.as_str()), ("", ""));
    assert_eq!(live, r.files);
    assert_eq!(early, 4);
    assert_eq!(r.files.len(), 4);
    assert!(r
        .files
        .iter()
        .all(|f| f.sha256.is_empty() && f.file.is_empty()));
    assert_eq!(files_in(&fx.out), Vec::<String>::new());
    assert_eq!(files_in(fx.dir.path()), ["disk.img", "out"]);
}

#[test]
fn a_cancelled_scan_keeps_what_was_found() {
    let img = sample();
    let fx = setup(&img.data);
    let stop = AtomicBool::new(false);
    let opts = Options {
        chunk: 4096,
        tick_ms: 0,
        ..Options::default()
    };
    let r = scan(&fx.image, &opts, &stop, &mut |p| {
        if !p.fresh.is_empty() {
            stop.store(true, Ordering::Relaxed);
        }
    })
    .unwrap();
    assert_eq!(r.outcome, Outcome::Cancelled);
    assert_eq!(r.files.len(), 1);
}

fn choose(fx: &Fx, chosen: &[Item], by_type: bool) -> Report {
    recover_selected(
        &fx.image,
        &fx.out,
        &Options::default(),
        chosen,
        by_type,
        &AtomicBool::new(false),
        PLENTY,
        &mut |_| {},
    )
    .unwrap()
}

#[test]
fn only_the_chosen_files_are_written_and_recorded() {
    let img = sample();
    let fx = setup(&img.data);
    let mut chosen = items(&list(&fx), &[Kind::Docx, Kind::Gif]);
    chosen.reverse();
    chosen.push(chosen[0].clone());
    let r = choose(&fx, &chosen, false);
    assert_eq!(r.outcome, Outcome::Completed);
    let dir = Path::new(&r.output);
    let names: Vec<&str> = r.files.iter().map(|f| f.file.as_str()).collect();
    let mut want = vec![names[0], names[1], "manifest.csv", "manifest.json"];
    want.sort();
    assert_eq!(files_in(dir), want);
    for (f, i) in r.files.iter().zip([1, 3]) {
        assert_eq!(f.offset, img.placed[i].0);
        assert_eq!(f.sha256, sha(&img.placed[i].2));
        assert_eq!(std::fs::read(dir.join(&f.file)).unwrap(), img.placed[i].2);
    }
    let m: Value =
        serde_json::from_slice(&std::fs::read(dir.join("manifest.json")).unwrap()).unwrap();
    let s = &m["selection"];
    assert_eq!((&s["files"], &s["by_type"]), (&json!(2), &json!(false)));
    assert_eq!(s["bytes"], img.placed[1].2.len() + img.placed[3].2.len());
    assert_eq!(
        s["items"][0],
        json!({ "offset": img.placed[1].0, "length": img.placed[1].2.len(), "type": "docx" })
    );
    assert_eq!(sha(&std::fs::read(&fx.image).unwrap()), sha(&img.data));

    let again = choose(&fx, &chosen, true);
    assert_ne!(again.output, r.output);
    let dir = Path::new(&again.output);
    assert_eq!(
        files_in(dir),
        ["docx", "gif", "manifest.csv", "manifest.json"]
    );
    assert_eq!(again.files[0].file, format!("docx/{}", r.files[0].file));
    assert_eq!(
        sha(&std::fs::read(dir.join(&again.files[1].file)).unwrap()),
        r.files[1].sha256
    );
}

#[test]
fn a_changed_image_or_false_selection_writes_no_file() {
    let img = sample();
    let fx = setup(&img.data);
    let mut chosen = items(&list(&fx), &[Kind::Png, Kind::Gif]);
    chosen[1].length += 1;
    let mut data = img.data.clone();
    data[img.placed[0].0 as usize + 3] = 0;
    std::fs::write(&fx.image, &data).unwrap();
    let r = choose(&fx, &chosen, false);
    assert_eq!(files_in(Path::new(&r.output)).len(), 2);
    for f in &r.files {
        assert!(f.error.as_ref().unwrap().contains("scan again"));
        assert!(f.file.is_empty() && f.integrity.is_none());
    }
    let bad = |i: &[Item], src: &Path| {
        recover_selected(
            src,
            &fx.out,
            &Options::default(),
            i,
            false,
            &AtomicBool::new(false),
            PLENTY,
            &mut |_| {},
        )
        .unwrap_err()
        .to_string()
    };
    chosen[0].offset = u64::MAX;
    assert!(bad(&chosen, &fx.image).contains("scan again"));
    assert!(bad(&[], &fx.image).contains("choose at least one"));
    assert!(bad(&chosen, Path::new("/dev/sda")).contains("raw device"));
    let e = scan(
        Path::new("/dev/sda"),
        &Options::default(),
        &AtomicBool::new(false),
        &mut |_| {},
    );
    assert!(e.unwrap_err().to_string().contains("raw device"));
}

#[test]
fn the_whole_selection_must_fit_before_anything_is_written() {
    let img = sample();
    let fx = setup(&img.data);
    let chosen = items(&list(&fx), &[Kind::Png, Kind::Mp4]);
    let total: u64 = chosen.iter().map(|x| x.length).sum();
    let free = move |_: &Path| Ok(MARGIN + total - 1);
    let e = recover_selected(
        &fx.image,
        &fx.out,
        &Options::default(),
        &chosen,
        false,
        &AtomicBool::new(false),
        &free,
        &mut |_| {},
    );
    assert!(matches!(e, Err(Error::NoSpace { .. })));
    assert_eq!(files_in(&fx.out), Vec::<String>::new());
}

fn dispatch(fx: &Fx, cmd: &str, args: Value) -> Result<Value, String> {
    let data = fx.dir.path().join("data");
    let no = AtomicBool::new(false);
    service::dispatch(&data, cmd, &args, &no, PLENTY, &mut |_| {})
}

#[test]
fn the_service_scans_previews_and_recovers_a_selection() {
    let img = sample();
    let fx = setup(&img.data);
    let s = dispatch(&fx, "scan", json!({ "source": fx.image })).unwrap();
    assert!(!fx.dir.path().join("data").exists());
    let look = |i: usize| {
        let f = &s["files"][i];
        dispatch(
            &fx,
            "preview_file",
            json!({ "source": fx.image, "offset": f["offset"], "length": f["length"] }),
        )
        .unwrap()
    };
    let p = look(0);
    assert!(p["image"]
        .as_str()
        .unwrap()
        .starts_with("data:image/png;base64,iVBOR"));
    assert_eq!(p["facts"]["pixels"], json!([32, 32]));
    assert_eq!(p["hex"].as_str().unwrap().len(), 512);
    let p = look(1);
    assert_eq!(p["facts"]["entries"], 3);
    assert_eq!(p["facts"]["names"][1], "word/document.xml");
    assert!(p["image"].is_null() && p["text"].is_null());
    let p = look(2);
    assert_eq!(p["facts"]["duration_ms"], 12_500);
    assert_eq!(p["facts"]["recorded"], 3_800_000_000u64 - 2_082_844_800);
    assert!(!fx.dir.path().join("data").exists());
    assert_eq!(files_in(&fx.out), Vec::<String>::new());

    let r = dispatch(
        &fx,
        "recover_selected",
        json!({ "source": fx.image, "output": fx.out, "by_type": true, "kinds": s["kinds"], "caps": s["caps"],
            "items": [{ "offset": s["files"][0]["offset"], "length": s["files"][0]["length"], "type": "png" }] }),
    )
    .unwrap();
    assert_eq!(r["files"].as_array().unwrap().len(), 1);
    let id = r["id"].as_str().unwrap();
    let back = dispatch(&fx, "load_run", json!({ "id": id })).unwrap();
    assert_eq!(back["selection"], r["selection"]);
    let at = &r["files"][0]["offset"];
    let t = dispatch(&fx, "thumbnail", json!({ "id": id, "offset": at })).unwrap();
    assert!(t.as_str().unwrap().starts_with("data:image/png"));
    let e = dispatch(
        &fx,
        "preview_file",
        json!({ "source": "/dev/sda", "offset": 0, "length": 10 }),
    );
    assert!(e.unwrap_err().contains("raw device"));
}

fn look(b: &[u8]) -> preview::Preview {
    let fx = setup(b);
    let no = AtomicBool::new(false);
    preview::carved(&fx.image, 0, b.len() as u64, &no).unwrap()
}

#[test]
fn text_is_shown_as_text_and_markup_is_never_an_image() {
    for b in [
        "<svg xmlns='http://www.w3.org/2000/svg'><script>alert(1)</script></svg>",
        "<html><img src=x onerror=alert(1)></html>",
        "Grüsse aus Zürich\n",
    ] {
        let p = look(b.as_bytes());
        assert_eq!(p.text.as_deref(), Some(b));
        assert!(p.image.is_none());
        assert_eq!(p.facts.encoding, Some("UTF-8"));
    }
    let p = look(b"Z\xFCrich und Gen\xE8ve sind St\xE4dte");
    assert_eq!(p.text.as_deref(), Some("Zürich und Genève sind Städte"));
    let wide: Vec<u8> = "\u{FEFF}Text"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    assert_eq!(look(&wide).facts.encoding, Some("UTF-16"));
    let long = "äö".repeat(40_000);
    let p = look(long.as_bytes());
    assert!(p.cut && p.text.unwrap().len() <= preview::TEXT_MAX);
    let p = look(&[b"a", "ä".repeat(40_000).as_bytes()].concat());
    assert!(p.cut && !p.text.unwrap().contains('\u{FFFD}'));
}

#[test]
fn other_data_gives_a_hint_and_hex_only() {
    let p = look(&[0; 5_000]);
    assert_eq!(p.hint, Some(preview::Hint::Zeros));
    assert!(p.text.is_none() && p.image.is_none());
    let p = look(&Rng::new(9).bytes(5_000));
    assert!(p.text.is_none() && p.image.is_none() && p.kind.is_none());
    assert_eq!(p.hex.len(), 512);
    let mut huge = png(&mut Rng::new(1), 100);
    huge[16..24].copy_from_slice(&[0, 0, 0xFF, 0xFF, 0, 0, 0xFF, 0xFF]);
    let p = look(&huge);
    assert_eq!(p.hint, Some(preview::Hint::TooManyPixels));
    assert!(p.image.is_none());
    let mut g = gif(&mut Rng::new(1), 100);
    let at = g.windows(3).position(|w| w == [0x2C, 0, 0]).unwrap();
    g[at + 5..at + 9].fill(0xFF);
    assert_eq!(look(&g).hint, Some(preview::Hint::TooManyPixels));
}

#[test]
fn image_sizes_are_read_from_every_picture_type() {
    let mut rng = Rng::new(3);
    let size = |b: &[u8]| look(b).facts.pixels;
    assert_eq!(size(&jpeg(&mut rng, 500)), Some((64, 64)));
    assert_eq!(size(&gif(&mut rng, 500)), Some((16, 16)));
    assert_eq!(size(&bmp(&mut rng, 33, 21)), Some((33, 21)));
    let mut webp = b"RIFF\x1A\0\0\0WEBPVP8L\x0E\0\0\0\x2F\x4F\xC0\x0E\0".to_vec();
    webp.resize(34, 0);
    assert_eq!(size(&webp), Some((80, 60)));
    assert!(look(&webp).image.unwrap().starts_with("data:image/webp"));
    let p = look(&wav(&mut rng, 44_100));
    assert!(p.image.is_none() && p.hint.is_none());
    assert_eq!(p.facts.duration_ms, Some(1000));
    let p = look(&mp3(&mut rng, 100, true, false));
    assert_eq!(
        (p.facts.sample_rate, p.facts.channels),
        (Some(44_100), Some(2))
    );
    assert_eq!(p.facts.duration_ms, Some(2_612));
    assert_eq!(
        look(&heic(&mut rng, 500)).facts.brand.as_deref(),
        Some("heic")
    );
    let z = named_zip(&[("a\x07.txt", vec![1; 9]), ("b", vec![])], true);
    let f = look(&z).facts;
    assert_eq!(
        (f.entries, f.names),
        (Some(2), vec!["a_.txt".to_string(), "b".into()])
    );
}

#[test]
fn a_file_in_pieces_reads_like_one_file() {
    use openrecover_core::output::Seg;
    let data = Rng::new(77).bytes(3 << 20);
    let fx = setup(&data);
    let f = std::fs::File::open(&fx.image).unwrap();
    let segs = [
        Seg::Disk {
            off: 2 << 20,
            len: 700_001,
        },
        Seg::Zero(5_000),
        Seg::Bytes(b"in the record".to_vec()),
        Seg::Disk {
            off: 17,
            len: 1_500_000,
        },
    ];
    let mut want = data[2 << 20..(2 << 20) + 700_001].to_vec();
    want.resize(want.len() + 5_000, 0);
    want.extend(b"in the record");
    want.extend(&data[17..1_500_017]);
    let no = AtomicBool::new(false);
    let mut r = Reader::over(&f, &segs, &no);
    assert_eq!(r.len, want.len() as u64);
    let mut got = vec![];
    r.each(0, r.len, |s| got.extend_from_slice(s)).unwrap();
    assert_eq!(sha(&got), sha(&want));
    for at in [0, 699_990, 700_500, 705_003, 2_205_010] {
        assert_eq!(r.get(at, 4).unwrap(), Some(&want[at as usize..][..4]));
    }
    assert_eq!(r.get(u64::MAX - 1, 4).unwrap(), None);
}
