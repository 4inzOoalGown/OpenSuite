mod fixtures;

use fixtures::*;
use openrecover_core::{End, Integrity, Kind, Options, Outcome, Report, Status};

fn sample() -> Image {
    let mut img = Image::new(101);
    let mut rng = Rng::new(102);
    img.filler(9_000);
    img.put(Kind::Mp4, &mp4(&mut rng, 60_000, b"mp42", false));
    img.filler(3_000);
    img.put(Kind::Mp4, &mp4(&mut rng, 30_000, b"qt  ", true));
    img.zeros(4_096);
    img.put(Kind::Heic, &heic(&mut rng, 20_000));
    for k in [Kind::Docx, Kind::Xlsx, Kind::Pptx, Kind::Odt, Kind::Epub] {
        img.filler(1_500);
        img.put(k, &office(&mut rng, k, 4_000));
    }
    img.filler(700);
    let plain = [("a.txt", rng.bytes(900)), ("word/x.xml", rng.bytes(90))];
    img.put(Kind::Zip, &named_zip(&plain, false));
    img.filler(700);
    img.put(Kind::Zip, &named_zip(&plain, true));
    img.filler(700);
    img.put(Kind::Mp3, &mp3(&mut rng, 40, true, false));
    img.zeros(512);
    img.put(Kind::Mp3, &mp3(&mut rng, 30, false, true));
    img.filler(9_000);
    img
}

fn rows(r: &Report) -> Vec<(u64, Kind, u64, Status, End)> {
    r.files
        .iter()
        .map(|f| (f.offset, f.kind, f.length, f.status, f.end))
        .collect()
}

#[test]
fn new_types_are_found_with_exact_length_and_named_by_content() {
    let img = sample();
    let fx = setup(&img.data);
    for chunk in [8 << 20, 4096, 777] {
        let r = run_opts(
            &fx,
            &Options {
                chunk,
                ..Options::default()
            },
        );
        assert_eq!(r.files.len(), img.placed.len(), "{:#?}", rows(&r));
        for (f, (off, k, b)) in r.files.iter().zip(&img.placed) {
            assert_eq!(
                (f.offset, f.kind, f.length),
                (*off, *k, b.len() as u64),
                "chunk {chunk}"
            );
            assert_eq!(f.status, Status::Complete, "{k:?}");
            assert_eq!(f.integrity, Some(Integrity::StructureValid), "{k:?}");
            assert_eq!(f.sha256, sha(b));
        }
        let ext: Vec<&str> = r.files.iter().map(|f| f.ext.as_str()).collect();
        assert_eq!(
            ext,
            [
                "mp4", "mov", "heic", "docx", "xlsx", "pptx", "odt", "epub", "zip", "zip", "mp3",
                "mp3"
            ]
        );
    }
}

#[test]
fn a_header_split_across_chunks_is_found_once() {
    let mut rng = Rng::new(5);
    for back in 1..12 {
        let mut img = Image::new(6);
        img.pad_to(8192 - back);
        img.put(Kind::Mp4, &mp4(&mut rng, 9_000, b"isom", false));
        img.filler(100);
        let fx = setup(&img.data);
        let r = run_opts(
            &fx,
            &Options {
                chunk: 4096,
                ..Options::default()
            },
        );
        assert_eq!(r.files.len(), 1, "{back}: {:?}", rows(&r));
        assert_eq!(r.files[0].status, Status::Complete);
    }
}

#[test]
fn random_and_empty_data_give_no_hits() {
    for seed in 200..204 {
        let fx = setup(&Rng::new(seed).bytes(6 << 20));
        assert_eq!(rows(&run(&fx)), []);
    }
    let fx = setup(&vec![0; 6 << 20]);
    assert_eq!(rows(&run(&fx)), []);
    let fx = setup(&vec![0xFF; 1 << 20]);
    assert_eq!(rows(&run(&fx)), []);
}

#[test]
fn headers_without_a_valid_structure_give_no_hits() {
    let mut img = Image::new(210);
    img.filler(20_000);
    for junk in [
        &b"\0\0\0\x18ftypmp42\0\0\0\0mp42isom"[..],
        b"\0\0\0\x18ftypheic\0\0\0\0mif1heic",
        b"\0\0\0\x18ftypavif\0\0\0\0mif1avif\0\0\0\x08mdat",
        b"\0\0\0\x18ftypcrx \0\0\0\0isomcrx \0\0\0\x08mdat",
        b"\0\0\0\x18ftypZZZZ\0\0\0\0YYYYXXXX\0\0\0\x08mdat",
        b"\0\0\0\x00ftypmp42\0\0\0\0mp42isom",
        b"\xFF\xFF\xFF\xFCftypmp42\0\0\0\0mp42isom",
        b"\0\0\0\x18ftypmp42\0\0\0\0mp42isom\0\0\0\x01free\xFF\xFF\xFF\xFF\xFF\xFF\xFF\xFF",
        b"ID3\x03\0\0\0\0\0\x0A",
        b"ID3\x03\0\0\x7F\x7F\x7F\x7F",
        b"ID3\x04\0\0\0\0\0\0\xFF\xFB\x90\0",
    ] {
        img.raw(junk);
        img.filler(3_000);
    }
    let fx = setup(&img.data);
    assert_eq!(rows(&run(&fx)), []);
}

#[test]
fn broken_new_types_are_never_complete() {
    let mut rng = Rng::new(220);
    let gap = rng.bytes(16_384);
    let mut files = vec![
        (Kind::Mp4, mp4(&mut rng, 40_000, b"isom", false)),
        (Kind::Heic, heic(&mut rng, 40_000)),
        (Kind::Docx, office(&mut rng, Kind::Docx, 40_000)),
        (Kind::Odt, office(&mut rng, Kind::Odt, 40_000)),
        (Kind::Mp3, mp3(&mut rng, 100, true, false)),
        (
            Kind::Zip,
            named_zip(&[("a", rng.bytes(30_000)), ("b", rng.bytes(9_000))], true),
        ),
    ];
    let mut wrong = mp4(&mut rng, 40_000, b"isom", false);
    let at = wrong.windows(4).position(|w| w == b"stco").unwrap() + 12;
    wrong[at..at + 4].copy_from_slice(&900_000u32.to_be_bytes());
    files.push((Kind::Mp4, wrong));
    for (i, (k, b)) in files.iter().enumerate() {
        // a foreign fragment in the middle, then a missing end
        let half = 20_000;
        let split = [&b[..half], &gap[..], &b[half..]].concat();
        for (what, data) in [("split", &split[..]), ("cut", &b[..half])] {
            let mut img = Image::new(230 + i as u64);
            img.filler(500);
            let off = img.raw(data);
            if what == "split" {
                img.filler(2_000);
            }
            let fx = setup(&img.data);
            let r = run(&fx);
            let f = r.files.iter().find(|f| f.offset == off);
            // a HEIC index before the image data cannot show the gap
            if *k == Kind::Heic && what == "split" {
                assert_eq!(f.unwrap().integrity, Some(Integrity::StructureValid));
                continue;
            }
            let f = f.unwrap_or_else(|| panic!("{i} {k:?} {what}: {:?}", rows(&r)));
            assert_eq!(f.kind, *k, "{i} {what}");
            assert_eq!(f.status, Status::Truncated, "{i} {k:?} {what}");
            assert_eq!(f.integrity, Some(Integrity::Partial));
            assert_eq!(r.outcome, Outcome::Completed);
        }
    }
    let mut img = Image::new(240);
    img.filler(500);
    img.raw(&files[6].1);
    img.filler(500);
    let fx = setup(&img.data);
    assert_eq!(run(&fx).files[0].status, Status::Truncated);
}

#[test]
fn an_mp3_without_a_frame_count_or_end_tag_stays_unverified() {
    let mut rng = Rng::new(250);
    let mut img = Image::new(251);
    let b = mp3(&mut rng, 25, false, false);
    img.filler(100);
    let off = img.raw(&b);
    img.zeros(3_000);
    let short = mp3(&mut rng, 25, true, false);
    let cut = img.raw(&short[..short.len() - 417 * 3]);
    img.zeros(3_000);
    let fx = setup(&img.data);
    let r = run(&fx);
    assert_eq!(
        rows(&r),
        [
            (
                off,
                Kind::Mp3,
                b.len() as u64,
                Status::Truncated,
                End::InvalidData
            ),
            (
                cut,
                Kind::Mp3,
                short.len() as u64 - 417 * 3,
                Status::Truncated,
                End::InvalidData
            ),
        ]
    );
}

#[test]
fn documents_follow_the_type_choice_and_their_own_maximum() {
    let mut rng = Rng::new(260);
    let mut img = Image::new(261);
    img.filler(400);
    img.put(Kind::Docx, &office(&mut rng, Kind::Docx, 6_000));
    img.filler(400);
    img.put(Kind::Zip, &named_zip(&[("a.txt", rng.bytes(6_000))], false));
    img.filler(400);
    let fx = setup(&img.data);
    // second member of the document
    let inner = img.placed[0].0 + 30 + 19 + 8;
    let bytes = &img.placed[0].2;
    let cd = bytes.windows(4).position(|w| w == b"PK\x01\x02").unwrap();
    let end = img.placed[0].0 + cd as u64;
    let only = |kinds: &[Kind], cap: Option<u64>| {
        let mut o = Options {
            kinds: kinds.to_vec(),
            ..Options::default()
        };
        if let Some(c) = cap {
            o.caps.insert(kinds[0], c);
        }
        run_opts(&fx, &o)
            .files
            .iter()
            .map(|f| (f.kind, f.status, f.length))
            .collect::<Vec<_>>()
    };
    let (doc, zip) = (img.placed[0].2.len() as u64, img.placed[1].2.len() as u64);
    assert_eq!(
        only(&[Kind::Docx], None),
        [(Kind::Docx, Status::Complete, doc)]
    );
    assert_eq!(
        only(&[Kind::Zip], None),
        [(Kind::Zip, Status::Complete, zip)]
    );
    assert_eq!(
        only(&[Kind::Docx, Kind::Zip], Some(3_000)),
        [
            (Kind::Docx, Status::Truncated, 3_000),
            (Kind::Zip, Status::Truncated, end - inner),
            (Kind::Zip, Status::Complete, zip)
        ],
        "a cut file does not hide what lies inside it"
    );
    // not chosen: its members are searched like any other data
    assert_eq!(only(&[Kind::Jpeg, Kind::Zip], None).len(), 2);
}

#[test]
fn damaged_files_never_panic() {
    let img = sample();
    let mut rng = Rng::new(270);
    for (_, k, b) in &img.placed {
        for round in 0..60 {
            let mut d = b.clone();
            for _ in 0..1 + round % 5 {
                let n = d.len().min(900);
                let at = rng.next() as usize % n;
                d[at] = [0, 1, 0x7F, 0xFF, rng.next() as u8][rng.next() as usize % 5];
                let end = d.len() - 1 - rng.next() as usize % n;
                d[end] = [0, 0xFF, rng.next() as u8][rng.next() as usize % 3];
            }
            d.truncate(d.len() - rng.next() as usize % (d.len() / 2));
            let fx = setup(&d);
            let r = run(&fx);
            assert_eq!(r.outcome, Outcome::Completed, "{k:?}");
            for f in &r.files {
                assert!(f.offset + f.length <= d.len() as u64);
                openrecover_core::preview::carved(
                    &fx.image,
                    f.offset,
                    f.length,
                    &std::sync::atomic::AtomicBool::new(false),
                )
                .unwrap();
            }
        }
    }
}
