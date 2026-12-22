mod fixtures;

use fixtures::*;
use openrecover_core::{End, Integrity, Kind, Options, Outcome, Recovered, Report, Status};
use std::collections::BTreeMap;

fn by_offset(r: &Report, off: u64) -> &Recovered {
    r.files
        .iter()
        .find(|f| f.offset == off)
        .unwrap_or_else(|| panic!("nothing at {off}: {:#?}", r.files))
}

fn assert_exact(fx: &Fx, r: &Report, img: &Image) {
    assert_eq!(
        r.files.len(),
        img.placed.len(),
        "{:#?}",
        r.files
            .iter()
            .map(|f| (f.offset, f.kind, f.length, f.status, f.end))
            .collect::<Vec<_>>()
    );
    for (off, k, bytes) in &img.placed {
        let f = by_offset(r, *off);
        assert_eq!(f.kind, *k, "{off}");
        assert_eq!(f.length, bytes.len() as u64, "{k:?} at {off}");
        assert_eq!(f.status, Status::Complete, "{k:?} at {off}");
        let want = if *k == Kind::Png {
            Integrity::Verified
        } else {
            Integrity::StructureValid
        };
        assert_eq!(f.integrity, Some(want), "{k:?} at {off}");
        assert_eq!(f.sha256, sha(bytes));
        let on_disk = std::fs::read(std::path::Path::new(&r.output).join(&f.file)).unwrap();
        assert_eq!(&on_disk, bytes);
    }
    let _ = fx;
}

fn sample(img: &mut Image) {
    let mut rng = Rng::new(7);
    img.filler(70_000);
    let thumb = jpeg(&mut rng, 900);
    img.put(Kind::Jpeg, &jpeg_with(&mut rng, 40_000, Some(&thumb)));
    img.filler(5_000);
    img.put(Kind::Png, &png(&mut rng, 30_000));
    img.zeros(4096);
    img.put(Kind::Gif, &gif(&mut rng, 3_000));
    img.filler(12_345);
    img.put(Kind::Pdf, &pdf(&mut rng, 20_000));
    img.filler(999);
    img.put(Kind::Zip, &zip(&mut rng, &[5_000, 0, 12_000]));
    img.filler(3);
    img.put(Kind::Bmp, &bmp(&mut rng, 33, 21));
    img.zeros(512);
    img.put(Kind::Wav, &wav(&mut rng, 10_000));
    img.filler(40_000);
}

#[test]
fn every_type_is_recovered_complete_with_hash_and_end() {
    let mut img = Image::new(1);
    sample(&mut img);
    let fx = setup(&img.data);
    let r = run(&fx);
    assert_eq!(r.outcome, Outcome::Completed);
    assert_eq!(r.scanned, img.data.len() as u64);
    assert_exact(&fx, &r, &img);
    let ends: Vec<(Kind, End)> = r.files.iter().map(|f| (f.kind, f.end)).collect();
    assert_eq!(
        ends,
        vec![
            (Kind::Jpeg, End::Footer),
            (Kind::Png, End::Footer),
            (Kind::Gif, End::Footer),
            (Kind::Pdf, End::Footer),
            (Kind::Zip, End::Footer),
            (Kind::Bmp, End::LengthField),
            (Kind::Wav, End::LengthField),
        ]
    );
    let names: Vec<&str> = r.files.iter().map(|f| f.file.as_str()).collect();
    assert_eq!(names[0], format!("{:012x}.jpg", r.files[0].offset));
    assert!(names[6].ends_with(".wav"));
}

#[test]
fn small_chunks_find_headers_split_across_boundaries() {
    let mut img = Image::new(2);
    let mut rng = Rng::new(3);
    let c = 4096usize;
    img.pad_to(c - 1);
    img.put(Kind::Jpeg, &jpeg(&mut rng, 9_000));
    img.pad_to(5 * c - 4);
    img.put(Kind::Png, &png(&mut rng, 10_000));
    img.pad_to(10 * c - 3);
    img.put(Kind::Gif, &gif(&mut rng, 600));
    img.pad_to(12 * c - 2);
    img.put(Kind::Pdf, &pdf(&mut rng, 3_000));
    img.pad_to(14 * c - 2);
    img.put(Kind::Zip, &zip(&mut rng, &[7_000]));
    img.pad_to(17 * c - 1);
    img.put(Kind::Bmp, &bmp(&mut rng, 40, 40));
    img.pad_to(19 * c - 2);
    img.put(Kind::Wav, &wav(&mut rng, 5_000));
    img.pad_to(23 * c - 7);
    img.put(Kind::Png, &png(&mut rng, 100));
    img.filler(100);
    let fx = setup(&img.data);
    let opts = Options {
        chunk: c,
        ..Options::default()
    };
    let r = run_opts(&fx, &opts);
    assert_exact(&fx, &r, &img);
}

#[test]
fn files_at_the_very_start_and_end_of_the_image() {
    let mut img = Image::new(4);
    let mut rng = Rng::new(5);
    img.put(Kind::Png, &png(&mut rng, 500));
    img.filler(3000);
    img.put(Kind::Gif, &gif(&mut rng, 500));
    let fx = setup(&img.data);
    assert_exact(&fx, &run(&fx), &img);
}

#[test]
fn truncated_files_are_reported_as_truncated() {
    let mut img = Image::new(6);
    let mut rng = Rng::new(8);
    img.filler(10_000);
    let p = png(&mut rng, 40_000);
    let png_at = img.raw(&p[..20_000]);
    img.filler(20_000);
    let pdf_at = img.raw(b"%PDF-1.7\n1 0 obj\n<< >>\nendobj\n");
    img.filler(300_000);
    let j = jpeg(&mut rng, 50_000);
    let jpg_at = img.raw(&j[..30_000]);
    let fx = setup(&img.data);
    let mut caps = BTreeMap::new();
    caps.insert(Kind::Pdf, 100_000);
    let r = run_opts(
        &fx,
        &Options {
            caps,
            ..Options::default()
        },
    );
    assert_eq!(r.files.len(), 3, "{:#?}", r.files);
    let png = by_offset(&r, png_at);
    assert_eq!((png.status, png.end), (Status::Truncated, End::InvalidData));
    assert_eq!(png.integrity, Some(Integrity::Partial));
    assert!(png.length < 20_000 && png.length > 8_000, "{}", png.length);
    let pdf = by_offset(&r, pdf_at);
    assert_eq!(
        (pdf.status, pdf.end, pdf.length),
        (Status::Truncated, End::MaxSize, 100_000)
    );
    let jpg = by_offset(&r, jpg_at);
    assert_eq!((jpg.status, jpg.end), (Status::Truncated, End::EndOfImage));
    assert_eq!(jpg.length, 30_000);
}

#[test]
fn declared_size_beyond_the_image_is_cut_at_the_end() {
    let mut img = Image::new(9);
    let mut rng = Rng::new(10);
    img.filler(1000);
    let w = wav(&mut rng, 20_000);
    let at = img.raw(&w);
    img.filler(1000);
    let b = bmp(&mut rng, 100, 100);
    let bmp_at = img.raw(&b[..b.len() / 2]);
    let fx = setup(&img.data);
    let r = run(&fx);
    assert_eq!(r.files.len(), 2);
    let f = by_offset(&r, at);
    assert_eq!((f.status, f.end), (Status::Complete, End::LengthField));
    let f = by_offset(&r, bmp_at);
    let half = (b.len() / 2) as u64;
    assert_eq!(
        (f.status, f.end, f.length),
        (Status::Truncated, End::EndOfImage, half)
    );
}

#[test]
fn false_positive_headers_are_rejected() {
    let mut img = Image::new(11);
    img.filler(4 << 20);
    for junk in [
        &b"\xFF\xD8\xFF\xE0\x00\x10JFIF"[..],
        b"\xFF\xD8\xFF\xDB\x00\x05\x01\x02\x03\xAB\xCD",
        b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR\0\0\0\x10\0\0\0\x10\x08\x02\0\0\0\xDE\xAD\xBE\xEF",
        b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDX",
        b"GIF89a\x10\0\x10\0\0\0\0\x99",
        b"GIF87a\0\0\0\0",
        b"%PDF-x.y",
        b"PK\x03\x04\x14\0\0\0\x63\x00",
        b"BM\x36\x10\0\0\0\0\0\0\x36\0\0\0\x28\0\0\0",
        b"BM\x00\x00\x01\x00\x00\x00\x00\x00\x36\x00\x00\x00\x28\x00\x00\x00\x10\x00\x00\x00\x10\x00\x00\x00\x01\x00\x07\x00",
        b"RIFF\x24\x08\0\0WAVEfmt ",
        b"RIFF\x24\x08\0\0ABCD",
        b"RIFF\x24\x08\0\0WAVE\x01\x02\x03\x04",
    ] {
        img.raw(junk);
        img.filler(5_000);
    }
    let fx = setup(&img.data);
    let r = run(&fx);
    assert!(
        r.files.is_empty(),
        "{:#?}",
        r.files
            .iter()
            .map(|f| (f.offset, f.kind, f.length, f.status, f.end))
            .collect::<Vec<_>>()
    );
}

#[test]
fn fragmented_files_are_never_reported_complete() {
    let mut img = Image::new(12);
    let mut rng = Rng::new(13);
    let gap = |rng: &mut Rng| rng.bytes(20_000);
    let frag = |img: &mut Image, rng: &mut Rng, b: Vec<u8>, split: usize| {
        let at = img.raw(&b[..split]);
        let g = gap(rng);
        img.raw(&g);
        img.raw(&b[split..]);
        img.filler(3000);
        at
    };
    img.filler(1000);
    let j = jpeg(&mut rng, 60_000);
    let jl = j.len();
    let jpg = frag(&mut img, &mut rng, j, jl / 2);
    let p = png(&mut rng, 50_000);
    let png_at = frag(&mut img, &mut rng, p, 25_000);
    let z = zip(&mut rng, &[30_000, 30_000]);
    let zip_at = frag(&mut img, &mut rng, z, 20_000);
    let d = pdf(&mut rng, 30_000);
    let pdf_at = frag(&mut img, &mut rng, d, 10_000);
    let g = gif(&mut rng, 30_000);
    let gif_at = frag(&mut img, &mut rng, g, 10_000);
    let fx = setup(&img.data);
    let r = run(&fx);
    for (at, k) in [
        (jpg, Kind::Jpeg),
        (png_at, Kind::Png),
        (zip_at, Kind::Zip),
        (pdf_at, Kind::Pdf),
        (gif_at, Kind::Gif),
    ] {
        let f = by_offset(&r, at);
        assert_eq!(f.kind, k);
        assert_eq!(f.status, Status::Truncated, "{k:?} {f:?}");
    }
    assert!(
        r.files.iter().all(|f| f.status == Status::Truncated),
        "{:#?}",
        r.files
    );
}

#[test]
fn embedded_thumbnails_and_zip_members_are_not_reported_twice() {
    let mut img = Image::new(14);
    let mut rng = Rng::new(15);
    let inner = jpeg(&mut rng, 2000);
    img.filler(2000);
    img.put(Kind::Jpeg, &jpeg_with(&mut rng, 20_000, Some(&inner)));
    img.filler(2000);
    img.put(Kind::Zip, &zip(&mut rng, &[1000, 2000, 3000, 4000]));
    img.filler(2000);
    let fx = setup(&img.data);
    assert_exact(&fx, &run(&fx), &img);
}

#[test]
fn type_selection_and_max_size_are_honoured() {
    let mut img = Image::new(16);
    sample(&mut img);
    let fx = setup(&img.data);
    let mut caps = BTreeMap::new();
    caps.insert(Kind::Jpeg, 10_000);
    let r = run_opts(
        &fx,
        &Options {
            kinds: vec![Kind::Jpeg, Kind::Wav],
            caps,
            ..Options::default()
        },
    );
    let got: Vec<_> = r.files.iter().map(|f| (f.kind, f.status, f.end)).collect();
    assert_eq!(
        got,
        vec![
            (Kind::Jpeg, Status::Truncated, End::MaxSize),
            (Kind::Jpeg, Status::Complete, End::Footer),
            (Kind::Wav, Status::Complete, End::LengthField),
        ]
    );
    assert_eq!(r.files[0].length, 10_000);
    assert!(
        r.files[1].offset > r.files[0].offset && r.files[1].offset < r.files[0].offset + 10_000
    );
    assert_eq!(r.caps[&Kind::Jpeg], 10_000);
    assert_eq!(r.caps[&Kind::Wav], Kind::Wav.default_cap());
}

#[test]
fn pdf_end_stops_at_the_next_pdf_header() {
    let mut img = Image::new(17);
    let mut rng = Rng::new(18);
    img.filler(500);
    let a = img.raw(b"%PDF-1.3\n1 0 obj\n<< >>\nendobj\n");
    img.zeros(1000);
    img.put(Kind::Pdf, &pdf(&mut rng, 2000));
    img.zeros(1000);
    let fx = setup(&img.data);
    let r = run(&fx);
    let f = by_offset(&r, a);
    assert_eq!(
        (f.status, f.end, f.length),
        (Status::Truncated, End::NextHeader, 1030)
    );
    let (off, _, b) = &img.placed[0];
    let g = by_offset(&r, *off);
    assert_eq!((g.status, g.length), (Status::Complete, b.len() as u64));
}
