mod fixtures;

use fixtures::*;
use openrecover_core::output::{self, FreeSpace, MARGIN};
use openrecover_core::{manifest, recover, service, Error, Kind, Options, Outcome, Status};
use serde_json::json;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

fn sample() -> Image {
    let mut img = Image::new(21);
    let mut rng = Rng::new(22);
    img.filler(10_000);
    img.put(Kind::Png, &png(&mut rng, 20_000));
    img.filler(1000);
    img.put(Kind::Jpeg, &jpeg(&mut rng, 30_000));
    img.filler(1000);
    img.put(Kind::Bmp, &bmp(&mut rng, 1024, 1024));
    img.filler(1000);
    img.put(Kind::Gif, &gif(&mut rng, 2000));
    img.filler(1000);
    img
}

fn run_dirs(out: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(out)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    v.sort();
    v
}

fn no_part_files(root: &Path) {
    let parts: Vec<_> = all_files(root)
        .into_iter()
        .filter(|p| p.to_string_lossy().ends_with(".part"))
        .collect();
    assert!(parts.is_empty(), "{parts:?}");
}

fn manifest_matches_disk(dir: &Path) -> usize {
    let r = manifest::read(dir).unwrap();
    let mut listed: Vec<String> = r.files.iter().map(|f| f.file.clone()).collect();
    for f in &r.files {
        let b = std::fs::read(dir.join(&f.file)).unwrap();
        assert_eq!(b.len() as u64, f.length);
        assert_eq!(sha(&b), f.sha256);
    }
    listed.push(manifest::JSON.into());
    listed.push(manifest::CSV.into());
    listed.sort();
    assert_eq!(files_in(dir), listed);
    r.files.len()
}

#[test]
fn the_source_is_never_written() {
    let img = sample();
    let fx = setup(&img.data);
    let before = std::fs::metadata(&fx.image).unwrap();
    let h0 = sha(&std::fs::read(&fx.image).unwrap());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&fx.image, std::fs::Permissions::from_mode(0o444)).unwrap();
    }
    std::thread::sleep(std::time::Duration::from_millis(20));
    let r = run(&fx);
    assert_eq!(r.files.len(), 4);
    let dir = PathBuf::from(&r.output);
    let after = std::fs::metadata(&fx.image).unwrap();
    assert_eq!(sha(&std::fs::read(&fx.image).unwrap()), h0);
    assert_eq!(before.modified().unwrap(), after.modified().unwrap());
    assert_eq!(before.len(), after.len());
    assert!(dir.starts_with(std::fs::canonicalize(&fx.out).unwrap()));
    assert_eq!(files_in(fx.dir.path()), vec!["disk.img", "out"]);
}

#[test]
fn existing_files_are_never_overwritten() {
    let t = tempfile::tempdir().unwrap();
    let dest = t.path().join("000000000000.png");
    std::fs::write(&dest, b"keep me").unwrap();
    let e = output::write_new(t.path(), "000000000000.png", b"new").unwrap_err();
    assert!(e.to_string().contains("never overwrites"), "{e}");
    assert_eq!(std::fs::read(&dest).unwrap(), b"keep me");
    let src = t.path().join("src.bin");
    std::fs::write(&src, vec![7u8; 5000]).unwrap();
    let f = std::fs::File::open(&src).unwrap();
    let e = output::copy_out(
        &f,
        0,
        5000,
        t.path(),
        "000000000000.png",
        &AtomicBool::new(false),
        &mut |_| {},
    )
    .unwrap_err();
    assert!(matches!(e, Error::Refused(_)), "{e}");
    assert_eq!(std::fs::read(&dest).unwrap(), b"keep me");
    std::fs::write(t.path().join("a.part"), b"x").unwrap();
    output::finalize(&t.path().join("a.part"), &dest).unwrap_err();
    assert_eq!(std::fs::read(&dest).unwrap(), b"keep me");
    no_part_files_except(t.path(), "a.part");

    let img = sample();
    let fx = setup(&img.data);
    let a = run(&fx);
    let first = std::fs::read(Path::new(&a.output).join(&a.files[0].file)).unwrap();
    let b = run(&fx);
    assert_ne!(a.output, b.output);
    assert_eq!(run_dirs(&fx.out).len(), 2);
    assert_eq!(
        std::fs::read(Path::new(&a.output).join(&a.files[0].file)).unwrap(),
        first
    );
    assert_eq!(manifest_matches_disk(Path::new(&a.output)), 4);
    assert_eq!(manifest_matches_disk(Path::new(&b.output)), 4);
}

fn no_part_files_except(dir: &Path, allowed: &str) {
    for n in files_in(dir) {
        assert!(!n.ends_with(".part") || n == allowed, "{n}");
    }
}

#[test]
fn cancel_while_copying_leaves_no_partial_file() {
    let img = sample();
    let fx = setup(&img.data);
    let cancel = AtomicBool::new(false);
    let bmp_at = img.placed[2].0;
    let mut seen_written = false;
    let r = recover(
        &fx.image,
        &fx.out,
        &Options::default(),
        &cancel,
        PLENTY,
        &mut |p| {
            if p.copying == Some(bmp_at) {
                if p.written > 0 {
                    seen_written = true;
                }
                cancel.store(true, Ordering::SeqCst);
            }
        },
    )
    .unwrap();
    assert_eq!(r.outcome, Outcome::Cancelled);
    assert_eq!(r.files.len(), 2);
    assert!(r.files.iter().all(|f| f.offset < bmp_at));
    let dir = PathBuf::from(&r.output);
    no_part_files(&fx.out);
    assert_eq!(manifest_matches_disk(&dir), 2);
    assert!(!files_in(&dir).iter().any(|n| n.ends_with(".bmp")));
    let _ = seen_written;
}

#[test]
fn cancel_in_the_middle_of_a_large_copy() {
    let mut img = Image::new(23);
    let mut rng = Rng::new(24);
    img.filler(100);
    img.put(Kind::Bmp, &bmp(&mut rng, 2048, 1024));
    let fx = setup(&img.data);
    let cancel = AtomicBool::new(false);
    let mut written = 0;
    let opts = Options {
        tick_ms: 0,
        ..Options::default()
    };
    let r = recover(&fx.image, &fx.out, &opts, &cancel, PLENTY, &mut |p| {
        if p.written >= 2 << 20 {
            written = p.written;
            cancel.store(true, Ordering::SeqCst);
        }
    })
    .unwrap();
    assert_eq!(r.outcome, Outcome::Cancelled);
    assert!((2 << 20..3 << 20).contains(&written), "{written}");
    assert!(r.files.is_empty());
    no_part_files(&fx.out);
    assert_eq!(manifest_matches_disk(Path::new(&r.output)), 0);
}

#[test]
fn cancel_before_scanning_finds_nothing() {
    let img = sample();
    let fx = setup(&img.data);
    let r = recover(
        &fx.image,
        &fx.out,
        &Options::default(),
        &AtomicBool::new(true),
        PLENTY,
        &mut |_| {},
    )
    .unwrap();
    assert_eq!(
        (r.outcome, r.files.len(), r.scanned),
        (Outcome::Cancelled, 0, 0)
    );
    no_part_files(&fx.out);
}

#[test]
fn insufficient_space_stops_with_a_clear_error() {
    let img = sample();
    let fx = setup(&img.data);
    let tiny: &FreeSpace = &|_: &Path| Ok(MARGIN - 1);
    let e = recover(
        &fx.image,
        &fx.out,
        &Options::default(),
        &AtomicBool::new(false),
        tiny,
        &mut |_| {},
    )
    .unwrap_err();
    assert!(matches!(e, Error::NoSpace { .. }), "{e}");
    assert!(e.to_string().contains("not enough free space"), "{e}");
    assert!(
        run_dirs(&fx.out).is_empty(),
        "nothing written before the check"
    );

    let bmp_len = img.placed[2].2.len() as u64;
    let some: &FreeSpace = &move |_: &Path| Ok(MARGIN + bmp_len - 1);
    let r = recover(
        &fx.image,
        &fx.out,
        &Options::default(),
        &AtomicBool::new(false),
        some,
        &mut |_| {},
    )
    .unwrap();
    assert_eq!(r.outcome, Outcome::NoSpace);
    let msg = r.error.clone().unwrap();
    assert!(
        msg.contains("not enough free space") && msg.contains("64.0 MiB"),
        "{msg}"
    );
    assert_eq!(r.files.len(), 2, "files before the large one were written");
    no_part_files(&fx.out);
    assert_eq!(manifest_matches_disk(Path::new(&r.output)), 2);
}

#[test]
fn raw_devices_and_other_non_files_are_refused() {
    let t = tempfile::tempdir().unwrap();
    let out = t.path();
    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut paths: Vec<PathBuf> = [
        "/dev/sda",
        "/dev/nvme0n1",
        "/dev/null",
        r"\\.\PhysicalDrive0",
        "//./PhysicalDrive1",
        r"\\.\C:",
        r"\\?\GLOBALROOT\Device\Harddisk0\Partition1",
    ]
    .iter()
    .map(PathBuf::from)
    .collect();
    #[cfg(unix)]
    {
        let l = t.path().join("link.img");
        std::os::unix::fs::symlink("/dev/null", &l).unwrap();
        paths.push(l);
    }
    for p in &paths {
        let e = recover(
            p,
            out,
            &Options::default(),
            &AtomicBool::new(false),
            PLENTY,
            &mut |_| {},
        )
        .unwrap_err();
        let s = e.to_string();
        assert!(
            s.contains("raw device") && s.contains("Make an image first"),
            "{p:?}: {s}"
        );
        let e = openrecover_core::source::check_source(p)
            .unwrap_err()
            .to_string();
        assert!(e.contains("Make an image first"), "{e}");
    }
    let e = recover(
        t.path(),
        out,
        &Options::default(),
        &AtomicBool::new(false),
        PLENTY,
        &mut |_| {},
    )
    .unwrap_err();
    assert!(e.to_string().contains("not a regular file"), "{e}");
    let empty = t.path().join("empty.img");
    std::fs::write(&empty, b"").unwrap();
    let e = recover(
        &empty,
        out,
        &Options::default(),
        &AtomicBool::new(false),
        PLENTY,
        &mut |_| {},
    )
    .unwrap_err();
    assert!(e.to_string().contains("empty"), "{e}");
    assert_eq!(
        files_in(t.path())
            .iter()
            .filter(|n| n.starts_with("recovered-"))
            .count(),
        0
    );
    assert!(
        openrecover_core::source::check_source(Path::new(r"\\?\C:\images\disk.img"))
            .unwrap_err()
            .to_string()
            .contains("does not exist")
    );
}

#[test]
fn output_folder_checks() {
    let img = sample();
    let fx = setup(&img.data);
    let go = |out: &Path| {
        recover(
            &fx.image,
            out,
            &Options::default(),
            &AtomicBool::new(false),
            PLENTY,
            &mut |_| {},
        )
        .unwrap_err()
        .to_string()
    };
    assert!(
        go(&fx.image).contains("is the image itself"),
        "{}",
        go(&fx.image)
    );
    assert!(go(&fx.out.join("missing")).contains("does not exist"));
    let file = fx.dir.path().join("file.txt");
    std::fs::write(&file, b"x").unwrap();
    assert!(go(&file).contains("is not a folder"));
    assert!(
        go(Path::new("/dev/shm/../null")).contains("device path")
            || go(Path::new("/dev/null")).contains("device path")
    );
    let e = recover(
        &fx.image,
        &fx.out,
        &Options {
            kinds: vec![],
            ..Options::default()
        },
        &AtomicBool::new(false),
        PLENTY,
        &mut |_| {},
    )
    .unwrap_err();
    assert!(e.to_string().contains("at least one file type"));
    #[cfg(unix)]
    if !is_root() {
        use std::os::unix::fs::PermissionsExt;
        let ro = fx.dir.path().join("ro");
        std::fs::create_dir(&ro).unwrap();
        std::fs::set_permissions(&ro, std::fs::Permissions::from_mode(0o555)).unwrap();
        assert!(go(&ro).contains("not writable"), "{}", go(&ro));
    }
}

#[cfg(unix)]
fn is_root() -> bool {
    std::fs::metadata("/proc/self")
        .map(|m| std::os::unix::fs::MetadataExt::uid(&m) == 0)
        .unwrap_or(false)
}

#[test]
fn manifest_lists_every_file_in_json_and_csv() {
    let img = sample();
    let fx = setup(&img.data);
    let r = run(&fx);
    let dir = PathBuf::from(&r.output);
    let j: serde_json::Value =
        serde_json::from_slice(&std::fs::read(dir.join("manifest.json")).unwrap()).unwrap();
    assert_eq!(j["outcome"], "completed");
    assert_eq!(j["files"].as_array().unwrap().len(), 4);
    let f0 = &j["files"][0];
    assert_eq!(f0["type"], "png");
    assert_eq!(f0["status"], "complete");
    assert_eq!(f0["end"], "footer");
    assert_eq!(f0["offset"], img.placed[0].0);
    assert_eq!(f0["length"], img.placed[0].2.len());
    assert_eq!(f0["sha256"], sha(&img.placed[0].2));
    assert_eq!(j["files"][2]["end"], "length_field");
    let csv = std::fs::read_to_string(dir.join("manifest.csv")).unwrap();
    let lines: Vec<&str> = csv.lines().collect();
    assert_eq!(
        lines[0],
        "offset,offset_hex,length,type,status,end,sha256,file,integrity"
    );
    assert_eq!(lines.len(), 5);
    let (off, _, b) = &img.placed[1];
    assert_eq!(
        lines[2],
        format!(
            "{off},0x{off:x},{},jpeg,complete,footer,{},{off:012x}.jpg,structure_valid",
            b.len(),
            sha(b)
        )
    );
    assert_eq!(manifest_matches_disk(&dir), 4);
    assert!(r.files.iter().all(|f| f.status == Status::Complete));
}

#[test]
fn service_records_history_and_serves_previews() {
    let img = sample();
    let fx = setup(&img.data);
    let data = fx.dir.path().join("data");
    let no = AtomicBool::new(false);
    let d = |cmd: &str, args: serde_json::Value| {
        service::dispatch(&data, cmd, &args, &no, PLENTY, &mut |_| {})
    };
    let defaults = d("defaults", json!({})).unwrap();
    assert_eq!(defaults["kinds"].as_array().unwrap().len(), 15);
    assert_eq!(defaults["margin"], MARGIN);
    let s = d("check_source", json!({ "path": fx.image })).unwrap();
    assert_eq!(s["size"], img.data.len());
    assert!(d("check_source", json!({ "path": "/dev/sda" }))
        .unwrap_err()
        .contains("Make an image first"));
    let o = d("check_output", json!({ "path": fx.out })).unwrap();
    assert_eq!(o["free"], 1u64 << 40);
    let mut ticks = 0;
    let r = service::dispatch(
        &data,
        "recover",
        &json!({ "source": fx.image, "output": fx.out, "kinds": ["png", "gif"], "caps": { "png": 1000000 } }),
        &no,
        PLENTY,
        &mut |_| ticks += 1,
    )
    .unwrap();
    assert!(ticks >= 2);
    assert_eq!(r["files"].as_array().unwrap().len(), 2);
    assert_eq!(r["caps"]["png"], 1_000_000);
    let id = r["id"].as_str().unwrap();
    let h = d("history", json!({})).unwrap();
    assert_eq!(h[0]["id"], id);
    assert_eq!(
        (h[0]["found"].as_u64(), h[0]["complete"].as_u64()),
        (Some(2), Some(2))
    );
    let l = d("load_run", json!({ "id": id })).unwrap();
    assert_eq!(l["files"], r["files"]);
    let png_at = img.placed[0].0;
    let p = d("preview", json!({ "id": id, "offset": png_at })).unwrap();
    assert_eq!(
        p["hex"].as_str().unwrap(),
        output::hex(&img.placed[0].2[..256])
    );
    let t = d("thumbnail", json!({ "id": id, "offset": png_at })).unwrap();
    assert!(t
        .as_str()
        .unwrap()
        .starts_with("data:image/png;base64,iVBORw0KGgo"));
    assert!(d("preview", json!({ "id": id, "offset": 5 }))
        .unwrap_err()
        .contains("no recovered file"));
    assert!(d("thumbnail", json!({ "id": "nope", "offset": png_at }))
        .unwrap_err()
        .contains("unknown run"));
    assert!(d("frobnicate", json!({}))
        .unwrap_err()
        .contains("unknown command"));
}

#[test]
fn offsets_beyond_4_gib_in_a_sparse_image() {
    let t = tempfile::tempdir().unwrap();
    let image = t.path().join("big.img");
    let mut rng = Rng::new(31);
    let p = png(&mut rng, 3000);
    let at = (4u64 << 30) + 12_345;
    {
        use std::io::{Seek, SeekFrom, Write};
        let mut f = std::fs::File::create(&image).unwrap();
        f.seek(SeekFrom::Start(at)).unwrap();
        f.write_all(&p).unwrap();
        f.set_len(at + p.len() as u64 + 1000).unwrap();
    }
    let out = t.path().join("out");
    std::fs::create_dir(&out).unwrap();
    let opts = Options {
        kinds: vec![Kind::Png],
        ..Options::default()
    };
    let r = recover(
        &image,
        &out,
        &opts,
        &AtomicBool::new(false),
        PLENTY,
        &mut |_| {},
    )
    .unwrap();
    assert_eq!(r.scanned, at + p.len() as u64 + 1000);
    assert_eq!(r.files.len(), 1);
    assert_eq!((r.files[0].offset, r.files[0].length), (at, p.len() as u64));
    assert_eq!(r.files[0].file, format!("{at:012x}.png"));
    assert_eq!(r.files[0].sha256, sha(&p));
}
