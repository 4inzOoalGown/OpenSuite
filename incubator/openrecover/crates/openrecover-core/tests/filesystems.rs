mod fixtures;

use fixtures::{all_files, sha, Rng, PLENTY};
use openrecover_core::fs::{
    self, analyze, fs_recover, Analysis, Confidence, Entry, FsType, Layout, Note, Overwrite, Scheme,
};
use openrecover_core::{service, Error, Outcome};
use serde_json::json;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

struct Img {
    _dir: tempfile::TempDir,
    path: PathBuf,
    out: PathBuf,
}

fn images() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/images")
}

fn image(name: &str) -> Img {
    let dir = tempfile::tempdir().unwrap();
    let mut gz = flate2::read::GzDecoder::new(
        std::fs::File::open(images().join(format!("{name}.gz"))).unwrap(),
    );
    let mut b = Vec::new();
    gz.read_to_end(&mut b).unwrap();
    let path = dir.path().join(name);
    std::fs::write(&path, b).unwrap();
    let out = dir.path().join("out");
    std::fs::create_dir(&out).unwrap();
    Img {
        _dir: dir,
        path,
        out,
    }
}

struct Expect {
    partition: u32,
    path: String,
    size: u64,
    sha: String,
    state: String,
}

fn expected(img: &str) -> Vec<Expect> {
    std::fs::read_to_string(images().join("expected.tsv"))
        .unwrap()
        .lines()
        .skip(1)
        .map(|l| l.split('\t').collect::<Vec<_>>())
        .filter(|c| c[0] == img)
        .map(|c| Expect {
            partition: c[1].parse().unwrap(),
            path: c[2].into(),
            size: c[3].parse().unwrap(),
            sha: c[4].into(),
            state: c[5].into(),
        })
        .collect()
}

fn run(p: &Path) -> Analysis {
    analyze(p, None, &AtomicBool::new(false), &mut |_| {}).unwrap()
}

fn entries(a: &Analysis, part: u32) -> Vec<&Entry> {
    a.volumes
        .iter()
        .find(|v| v.partition == part)
        .unwrap()
        .entries
        .iter()
        .collect()
}

fn find<'a>(a: &'a Analysis, part: u32, path: &str) -> &'a Entry {
    entries(a, part)
        .into_iter()
        .find(|e| e.path.as_deref() == Some(path))
        .unwrap_or_else(|| panic!("{path} not listed in partition {part}"))
}

fn recover_all(img: &Img, a: &Analysis, part: u32) -> fs::FsReport {
    let ids: Vec<u64> = entries(a, part)
        .iter()
        .filter(|e| !e.dir)
        .map(|e| e.id)
        .collect();
    fs_recover(
        &img.path,
        &img.out,
        part,
        &ids,
        &AtomicBool::new(false),
        PLENTY,
        &mut |_| {},
    )
    .unwrap()
}

fn same_path(listed: &str, want: &str) -> bool {
    let (ld, ln) = listed.rsplit_once('/').unwrap();
    let (wd, wn) = want.rsplit_once('/').unwrap();
    let mut w = wn.chars();
    w.next();
    ld == wd && (ln == wn || ln == format!("_{}", w.as_str()))
}

fn check_recovered(img: &Img, name: &str, a: &Analysis) -> usize {
    let mut checked = 0;
    let exp = expected(name);
    let mut parts: Vec<u32> = exp.iter().map(|e| e.partition).collect();
    parts.dedup();
    for part in parts {
        let rep = recover_all(img, a, part);
        assert_eq!(rep.outcome, Outcome::Completed);
        let dir = PathBuf::from(&rep.output);
        for x in exp.iter().filter(|e| e.partition == part) {
            let listed = rep
                .files
                .iter()
                .find(|f| f.path.as_deref().is_some_and(|p| same_path(p, &x.path)));
            match x.state.as_str() {
                "live" => assert!(listed.is_none(), "{} is live but listed", x.path),
                _ => {
                    let f = listed.unwrap_or_else(|| panic!("{} not recovered", x.path));
                    let b = std::fs::read(dir.join(f.file.as_ref().unwrap())).unwrap();
                    assert_eq!(b.len() as u64, x.size, "{}", x.path);
                    assert_eq!(f.sha256.as_deref(), Some(sha(&b).as_str()));
                    if x.state == "intact" {
                        assert_eq!(sha(&b), x.sha, "{} content differs", x.path);
                        assert_ne!(f.overwritten, Overwrite::Full);
                    } else {
                        assert_ne!(sha(&b), x.sha, "{} should not be intact", x.path);
                        assert_eq!(f.confidence, Confidence::Low, "{}", x.path);
                    }
                    checked += 1;
                }
            }
        }
        let csv = std::fs::read_to_string(dir.join("manifest.csv")).unwrap();
        assert_eq!(csv.lines().count(), rep.files.len() + 1);
        assert!(all_files(&dir)
            .iter()
            .all(|p| !p.to_string_lossy().ends_with(".part")));
    }
    checked
}

#[test]
fn mbr_with_primary_and_logical_partitions() {
    let img = image("mbr-fat.img");
    let a = run(&img.path);
    let t = &a.table;
    assert_eq!(t.scheme, Scheme::Mbr);
    let p: Vec<_> = t
        .partitions
        .iter()
        .map(|p| {
            (
                p.index,
                p.start,
                p.length,
                p.fs,
                p.label.clone(),
                p.type_id.clone(),
            )
        })
        .collect();
    assert_eq!(
        p,
        vec![
            (
                1,
                2048 * 512,
                81920 * 512,
                FsType::Fat32,
                Some("OR-FAT32".into()),
                "0x0C".into()
            ),
            (
                5,
                88064 * 512,
                14336 * 512,
                FsType::Fat16,
                Some("OR-FAT16".into()),
                "0x06".into()
            ),
        ]
    );
    assert!(t.partitions.iter().all(|p| p.supported));
    assert!(t.warnings.is_empty(), "{:?}", t.warnings);
}

#[test]
fn gpt_partitions_and_backup_header() {
    let img = image("gpt-ntfs.img");
    let a = run(&img.path);
    assert_eq!(a.table.scheme, Scheme::Gpt);
    let p = &a.table.partitions;
    assert_eq!(p.len(), 2);
    assert_eq!(
        (p[0].index, p[0].start, p[0].fs),
        (1, 1 << 20, FsType::Ntfs)
    );
    assert_eq!(p[0].name.as_deref(), Some("OR-NTFS"));
    assert_eq!(p[0].label.as_deref(), Some("OR-NTFS"));
    assert_eq!(p[0].type_name, "Microsoft basic data");
    assert_eq!(p[0].cluster_size, Some(4096));
    assert_eq!(
        (p[1].fs, p[1].type_name.as_str(), p[1].start),
        (FsType::Fat16, "EFI system", 67584 * 512)
    );
    assert!(a.table.warnings.is_empty());

    let mut b = std::fs::read(&img.path).unwrap();
    b[512 + 100] ^= 0xFF;
    b[512 + 16] ^= 0x01;
    std::fs::write(&img.path, &b).unwrap();
    let a = run(&img.path);
    assert_eq!(a.table.scheme, Scheme::Gpt);
    assert_eq!(a.table.partitions.len(), 2);
    assert!(
        a.table.warnings.iter().any(|w| w.contains("backup header")),
        "{:?}",
        a.table.warnings
    );
}

#[test]
fn fat32_deleted_files_names_paths_and_states() {
    let img = image("mbr-fat.img");
    let a = run(&img.path);
    let v = a.volumes.iter().find(|v| v.partition == 1).unwrap();
    assert_eq!((v.fs, v.cluster_size), (FsType::Fat32, 512));

    let small = find(&a, 1, "/_mall.txt");
    assert!(small.notes.contains(&Note::FirstCharUnknown));
    assert_eq!((small.size, small.clusters, small.allocated), (280, 1, 0));
    assert_eq!(
        (small.confidence, small.overwritten),
        (Confidence::High, Overwrite::None)
    );
    assert_eq!(small.layout, Layout::ContiguousAssumed);
    assert!(small.local_time && small.modified.is_some());

    let r = find(&a, 1, "/Docs/Résumé final 2026.txt");
    assert!(!r.notes.contains(&Note::FirstCharUnknown));
    assert_eq!((r.size, r.confidence), (5040, Confidence::Medium));
    assert!(r.notes.contains(&Note::ContiguityAssumed));

    let old = find(&a, 1, "/Old");
    assert!(old.dir && !old.recoverable);
    let inold = find(&a, 1, "/Old/Sub/_nold.txt");
    assert!(inold.notes.contains(&Note::InDeletedFolder));

    let frag = find(&a, 1, "/_rag.txt");
    assert_eq!(frag.overwritten, Overwrite::Partial);
    assert!(frag.allocated > 0 && frag.allocated < frag.clusters);
    assert_eq!(frag.confidence, Confidence::Low);

    let victim = find(&a, 1, "/_ictim.txt");
    assert_eq!(victim.overwritten, Overwrite::Full);
    assert_eq!(victim.allocated, victim.clusters);

    assert!(entries(&a, 1)
        .iter()
        .all(|e| !e.path.as_deref().unwrap_or("").contains("keep")));
    assert!(entries(&a, 1)
        .iter()
        .all(|e| !e.path.as_deref().unwrap_or("").contains("newfile")));

    let logical = entries(&a, 5);
    assert_eq!(logical.len(), 2);
    assert!(logical
        .iter()
        .any(|e| e.path.as_deref() == Some("/Bericht März.txt")));
}

#[test]
fn fat_recovery_matches_the_original_files() {
    let img = image("mbr-fat.img");
    let a = run(&img.path);
    let n = check_recovered(&img, "mbr-fat.img", &a);
    assert_eq!(n, 8);
}

#[test]
fn fat12_without_partition_table() {
    let img = image("floppy-fat12.img");
    let a = run(&img.path);
    assert_eq!(a.table.scheme, Scheme::None);
    assert_eq!(a.table.partitions[0].fs, FsType::Fat12);
    assert_eq!(a.table.partitions[0].label.as_deref(), Some("OR-FLOPPY"));
    let e = find(&a, 1, "/Holiday photo list.txt");
    assert_eq!(e.confidence, Confidence::Medium);
    assert_eq!(check_recovered(&img, "floppy-fat12.img", &a), 1);
}

#[test]
fn ntfs_deleted_files_runs_paths_and_states() {
    let img = image("gpt-ntfs.img");
    let a = run(&img.path);
    let v = a.volumes.iter().find(|v| v.partition == 1).unwrap();
    assert_eq!(
        (v.fs, v.cluster_size, v.label.as_deref()),
        (FsType::Ntfs, 4096, Some("OR-NTFS"))
    );

    let tiny = find(&a, 1, "/tiny.txt");
    assert_eq!(
        (tiny.layout, tiny.size, tiny.confidence),
        (Layout::Resident, 136, Confidence::High)
    );

    let frag = find(&a, 1, "/frag.txt");
    assert_eq!(frag.layout, Layout::Runs);
    assert!(frag.runs.len() >= 2, "{:?}", frag.runs);
    assert_eq!(
        (frag.confidence, frag.overwritten, frag.allocated),
        (Confidence::High, Overwrite::None, 0)
    );
    assert_eq!(frag.clusters, 38500u64.div_ceil(4096));
    assert!(!frag.local_time);
    let year_2020 = 1_577_836_800;
    assert!(frag.created.unwrap() > year_2020 && frag.modified.unwrap() > year_2020);

    let inold = find(&a, 1, "/Old/Sub/inold.txt");
    assert!(inold.notes.contains(&Note::InDeletedFolder));
    assert!(find(&a, 1, "/Old/Sub").dir);

    let victim = find(&a, 1, "/victim.txt");
    assert_eq!(
        (victim.overwritten, victim.confidence),
        (Overwrite::Full, Confidence::Low)
    );

    for live in ["/keep.txt", "/spacer.txt", "/filler.bin"] {
        assert!(entries(&a, 1)
            .iter()
            .all(|e| e.path.as_deref() != Some(live)));
    }
    assert_eq!(check_recovered(&img, "gpt-ntfs.img", &a), 6);
}

#[test]
fn ntfs_without_partition_table_and_many_runs() {
    let img = image("ntfs-whole.img");
    let a = run(&img.path);
    assert_eq!(a.table.scheme, Scheme::None);
    let many = find(&a, 1, "/many.txt");
    assert!(many.runs.len() > 5, "{:?}", many.runs);
    assert_eq!(many.confidence, Confidence::High);
    assert_eq!(check_recovered(&img, "ntfs-whole.img", &a), 1);
}

#[test]
fn the_image_is_never_written_and_raw_devices_are_refused() {
    let img = image("gpt-ntfs.img");
    let before = sha(&std::fs::read(&img.path).unwrap());
    let mtime = std::fs::metadata(&img.path).unwrap().modified().unwrap();
    let mut perm = std::fs::metadata(&img.path).unwrap().permissions();
    perm.set_readonly(true);
    std::fs::set_permissions(&img.path, perm).unwrap();
    let a = run(&img.path);
    recover_all(&img, &a, 1);
    service::dispatch(
        &img.out,
        "fs_preview",
        &json!({ "source": img.path, "partition": 1, "id": find(&a, 1, "/frag.txt").id }),
        &AtomicBool::new(false),
        PLENTY,
        &mut |_| {},
    )
    .unwrap();
    assert_eq!(sha(&std::fs::read(&img.path).unwrap()), before);
    assert_eq!(
        std::fs::metadata(&img.path).unwrap().modified().unwrap(),
        mtime
    );

    for dev in ["/dev/sda", r"\\.\PhysicalDrive0", "/dev/null"] {
        let e = analyze(Path::new(dev), None, &AtomicBool::new(false), &mut |_| {}).unwrap_err();
        assert!(e.to_string().contains("Make an image first"), "{e}");
        let e = fs_recover(
            Path::new(dev),
            &img.out,
            1,
            &[1],
            &AtomicBool::new(false),
            PLENTY,
            &mut |_| {},
        )
        .unwrap_err();
        assert!(e.to_string().contains("Make an image first"), "{e}");
    }
    let e = fs_recover(
        &img.path,
        &img.path,
        1,
        &[1],
        &AtomicBool::new(false),
        PLENTY,
        &mut |_| {},
    )
    .unwrap_err();
    assert!(matches!(e, Error::Refused(_)), "{e}");
}

#[test]
fn repeated_runs_never_overwrite_and_duplicates_get_the_entry_id() {
    let img = image("mbr-fat.img");
    let a = run(&img.path);
    let id = find(&a, 1, "/_mall.txt").id;
    let r1 = fs_recover(
        &img.path,
        &img.out,
        1,
        &[id, id],
        &AtomicBool::new(false),
        PLENTY,
        &mut |_| {},
    )
    .unwrap();
    let r2 = fs_recover(
        &img.path,
        &img.out,
        1,
        &[id],
        &AtomicBool::new(false),
        PLENTY,
        &mut |_| {},
    )
    .unwrap();
    assert_ne!(r1.output, r2.output);
    assert_eq!(r1.files.len(), 1);
    assert_eq!(r1.files[0].sha256, r2.files[0].sha256);
    assert_eq!(r1.files[0].file.as_deref(), Some("partition-1/_mall.txt"));
    assert_eq!(
        fs::recover::relative_name(
            1,
            &Entry {
                path: Some("/a/CON.txt".into()),
                ..find(&a, 1, "/_mall.txt").clone()
            }
        ),
        "partition-1/a/_CON.txt"
    );
    assert_eq!(fs::recover::clean_component("a:b?.txt. "), "a_b_.txt");

    let folder = find(&a, 1, "/Old").id;
    let r = fs_recover(
        &img.path,
        &img.out,
        1,
        &[folder, 12345],
        &AtomicBool::new(false),
        PLENTY,
        &mut |_| {},
    )
    .unwrap();
    assert!(r
        .files
        .iter()
        .all(|f| f.error.is_some() && f.sha256.is_none()));
}

#[test]
fn no_space_and_cancel_stop_cleanly() {
    let img = image("mbr-fat.img");
    let a = run(&img.path);
    let ids: Vec<u64> = entries(&a, 1)
        .iter()
        .filter(|e| !e.dir)
        .map(|e| e.id)
        .collect();
    let tight: &openrecover_core::output::FreeSpace = &|_: &Path| Ok(64 << 20);
    let r = fs_recover(
        &img.path,
        &img.out,
        1,
        &ids,
        &AtomicBool::new(false),
        tight,
        &mut |_| {},
    )
    .unwrap();
    assert_eq!(r.outcome, Outcome::NoSpace);
    assert!(r.files.is_empty());

    let cancel = AtomicBool::new(false);
    let mut copies = 0;
    let r = fs_recover(&img.path, &img.out, 1, &ids, &cancel, PLENTY, &mut |p| {
        if p.stage == "copy" {
            copies += 1;
            if copies == 3 {
                cancel.store(true, Ordering::SeqCst);
            }
        }
    })
    .unwrap();
    assert_eq!(r.outcome, Outcome::Cancelled);
    assert_eq!(r.files.len(), 2);
    let dir = PathBuf::from(&r.output);
    assert!(all_files(&dir)
        .iter()
        .all(|p| !p.to_string_lossy().ends_with(".part")));
    assert!(dir.join("manifest.json").exists());

    let cancel = AtomicBool::new(true);
    assert!(matches!(
        analyze(&img.path, None, &cancel, &mut |_| {}),
        Err(Error::Cancelled)
    ));
}

#[test]
fn service_commands_history_and_preview() {
    let img = image("gpt-ntfs.img");
    let data = img.out.join("data");
    let no = AtomicBool::new(false);
    let d = |cmd: &str, args: serde_json::Value| {
        service::dispatch(&data, cmd, &args, &no, PLENTY, &mut |_| {})
    };
    let a = d("fs_analyze", json!({ "source": img.path })).unwrap();
    assert_eq!(a["table"]["scheme"], "gpt");
    let frag = a["volumes"][0]["entries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["name"] == "frag.txt")
        .unwrap()
        .clone();
    let pv = d(
        "fs_preview",
        json!({ "source": img.path, "partition": 1, "id": frag["id"] }),
    )
    .unwrap();
    let head: String = "nfrag 000001 openrecover test line\n"
        .bytes()
        .map(|b| format!("{b:02x}"))
        .collect();
    assert!(pv["hex"].as_str().unwrap().starts_with(&head));
    assert_eq!(pv["length"], 256);
    let mut ticks = 0;
    let r = service::dispatch(
        &data,
        "fs_recover",
        &json!({ "source": img.path, "output": img.out, "partition": 1, "ids": [frag["id"]] }),
        &no,
        PLENTY,
        &mut |_| ticks += 1,
    )
    .unwrap();
    assert!(ticks > 1);
    assert_eq!(r["mode"], "filesystem");
    assert_eq!(r["files"][0]["confidence"], "high");
    let h = d("history", json!({})).unwrap();
    assert_eq!(
        (h[0]["mode"].as_str(), h[0]["partition"].as_u64()),
        (Some("filesystem"), Some(1))
    );
    let l = d("load_run", json!({ "id": r["id"] })).unwrap();
    assert_eq!(l["files"], r["files"]);
    assert!(d(
        "fs_preview",
        json!({ "source": img.path, "partition": 9, "id": 1 })
    )
    .unwrap_err()
    .contains("not found"));
    assert!(d(
        "fs_preview",
        json!({ "source": img.path, "partition": 1, "id": 1u64 << 40 })
    )
    .is_err());
}

#[test]
fn damaged_images_do_not_panic() {
    for name in ["mbr-fat.img", "gpt-ntfs.img", "floppy-fat12.img"] {
        let img = image(name);
        let orig = std::fs::read(&img.path).unwrap();
        let mut rng = Rng::new(7);
        for round in 0..40 {
            let mut b = orig.clone();
            for _ in 0..200 {
                let limit = if round % 2 == 0 { 4 << 20 } else { b.len() };
                let i = (rng.next() as usize) % limit.min(b.len());
                b[i] = rng.next() as u8;
            }
            if round % 5 == 4 {
                b.truncate(b.len() / 2);
            }
            std::fs::write(&img.path, &b).unwrap();
            let _ = analyze(&img.path, None, &AtomicBool::new(false), &mut |_| {});
        }
    }
}
