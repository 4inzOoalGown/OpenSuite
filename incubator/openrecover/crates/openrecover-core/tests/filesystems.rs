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
    ["expected.tsv", "expected-more.tsv"]
        .iter()
        .flat_map(|f| {
            std::fs::read_to_string(images().join(f))
                .unwrap()
                .lines()
                .skip(1)
                .map(String::from)
                .collect::<Vec<_>>()
        })
        .map(|l| l.split('\t').map(String::from).collect::<Vec<_>>())
        .filter(|c| c[0] == img)
        .map(|c| Expect {
            partition: c[1].parse().unwrap(),
            path: c[2].clone(),
            size: c[3].parse().unwrap(),
            sha: c[4].clone(),
            state: c[5].clone(),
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
        .filter(|e| !e.dir && !e.live)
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
            let listed = if x.state == "orphan" {
                rep.files
                    .iter()
                    .find(|f| f.path.is_none() && f.size == x.size)
            } else {
                rep.files
                    .iter()
                    .find(|f| f.path.as_deref().is_some_and(|p| same_path(p, &x.path)))
            };
            match x.state.as_str() {
                "wiped" => assert!(listed.is_none(), "{} was wiped but is listed", x.path),
                "live" => assert!(listed.is_none(), "{} is live but listed", x.path),
                "chain_lost" => {
                    let f = listed.unwrap_or_else(|| panic!("{} not listed", x.path));
                    assert!(f.sha256.is_none() && f.error.is_some(), "{}", x.path);
                    assert_eq!(f.layout, Layout::ChainLost);
                }
                _ => {
                    let f = listed.unwrap_or_else(|| panic!("{} not recovered", x.path));
                    let b = std::fs::read(dir.join(f.file.as_ref().unwrap())).unwrap();
                    assert_eq!(b.len() as u64, x.size, "{}", x.path);
                    assert_eq!(f.sha256.as_deref(), Some(sha(&b).as_str()));
                    if x.state == "intact" || x.state == "orphan" {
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
    for name in [
        "mbr-fat.img",
        "gpt-ntfs.img",
        "floppy-fat12.img",
        "exfat.img",
        "mbr-mixed.img",
    ] {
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

#[test]
fn exfat_deleted_files_names_paths_and_states() {
    let img = image("exfat.img");
    let a = run(&img.path);
    assert_eq!(a.table.scheme, Scheme::None);
    let p = &a.table.partitions[0];
    assert_eq!(
        (p.fs, p.supported, p.cluster_size),
        (FsType::Exfat, true, Some(4096))
    );
    let v = &a.volumes[0];
    assert_eq!(
        (v.fs, v.label.as_deref(), v.cluster_size),
        (FsType::Exfat, Some("OR-EXFAT"), 4096)
    );
    assert!(v.warnings.is_empty(), "{:?}", v.warnings);
    assert!(v.free_clusters.unwrap() > 1000);

    let small = find(&a, 1, "/small.txt");
    assert_eq!(
        (small.layout, small.size, small.confidence, small.clusters),
        (Layout::Runs, 288, Confidence::High, 1)
    );
    assert!(!small.local_time && small.modified.unwrap() > 1_577_836_800);
    let contig = find(&a, 1, "/Docs/contig.txt");
    assert_eq!(contig.runs.len(), 1);
    assert_eq!((contig.clusters, contig.confidence), (9, Confidence::High));
    let long = find(&a, 1, "/A rather long file name for the exFAT tests.txt");
    assert_eq!(long.name.chars().count(), 47);
    find(&a, 1, "/Docs/Résumé final 2026.txt");
    assert!(find(&a, 1, "/Old").dir);
    let inold = find(&a, 1, "/Old/Sub/inold.txt");
    assert!(inold.notes.contains(&Note::InDeletedFolder));

    let frag = find(&a, 1, "/frag.txt");
    assert_eq!(frag.layout, Layout::ChainLost);
    assert!(!frag.recoverable && frag.notes.contains(&Note::ChainLost));
    assert_eq!(frag.confidence, Confidence::Low);

    let victim = find(&a, 1, "/victim.txt");
    assert_eq!(
        (victim.overwritten, victim.confidence, victim.allocated),
        (Overwrite::Full, Confidence::Low, 3)
    );
    for live in ["/keep.txt", "/blocker.txt", "/New/newfile.txt", "/New"] {
        assert!(entries(&a, 1)
            .iter()
            .all(|e| e.path.as_deref() != Some(live)));
    }
    assert!(entries(&a, 1)
        .iter()
        .all(|e| !e.notes.contains(&Note::ChecksumMismatch)));
    assert_eq!(check_recovered(&img, "exfat.img", &a), 6);
}

fn exfat_geometry(b: &[u8]) -> (usize, usize, usize) {
    let bps = 1usize << b[108];
    let cs = bps << b[109];
    let fat = u32::from_le_bytes(b[80..84].try_into().unwrap()) as usize * bps;
    let heap = u32::from_le_bytes(b[88..92].try_into().unwrap()) as usize * bps;
    (cs, fat, heap)
}

#[test]
fn exfat_fragmented_file_with_an_intact_fat_chain() {
    let img = image("exfat.img");
    let mut b = std::fs::read(&img.path).unwrap();
    let (_, fat, _) = exfat_geometry(&b);
    let a = run(&img.path);
    let frag = find(&a, 1, "/frag.txt").clone();
    let stream = frag.id as usize + 32;
    let first = u32::from_le_bytes(b[stream + 20..stream + 24].try_into().unwrap());
    assert_eq!(b[stream + 1] & 2, 0, "frag.txt should use a FAT chain");
    let chain = [first, first + 2, first + 3, first + 4];
    for w in chain.windows(2) {
        b[fat + w[0] as usize * 4..fat + w[0] as usize * 4 + 4]
            .copy_from_slice(&w[1].to_le_bytes());
    }
    let last = fat + chain[3] as usize * 4;
    b[last..last + 4].copy_from_slice(&u32::MAX.to_le_bytes());
    std::fs::write(&img.path, &b).unwrap();

    let a = run(&img.path);
    let f = find(&a, 1, "/frag.txt");
    assert_eq!(f.layout, Layout::Runs);
    assert_eq!(f.runs.len(), 2, "{:?}", f.runs);
    assert!(f.notes.contains(&Note::ChainFromFreedFat));
    assert_eq!(f.confidence, Confidence::Medium);
    let rep = fs_recover(
        &img.path,
        &img.out,
        1,
        &[f.id],
        &AtomicBool::new(false),
        PLENTY,
        &mut |_| {},
    )
    .unwrap();
    let want = expected("exfat.img")
        .into_iter()
        .find(|e| e.path == "/frag.txt")
        .unwrap();
    assert_eq!(rep.files[0].sha256.as_deref(), Some(want.sha.as_str()));
    assert_eq!(rep.files[0].size, want.size);
}

#[test]
fn exfat_damaged_set_and_boot_region_are_reported() {
    let img = image("exfat.img");
    let a = run(&img.path);
    let small = find(&a, 1, "/small.txt").clone();
    let mut b = std::fs::read(&img.path).unwrap();
    b[small.id as usize + 64 + 2] ^= 0x01;
    b[100] ^= 0xFF;
    std::fs::write(&img.path, &b).unwrap();
    let a = run(&img.path);
    let v = &a.volumes[0];
    assert!(
        v.warnings
            .iter()
            .any(|w| w.contains("boot region checksum")),
        "{:?}",
        v.warnings
    );
    let e = v.entries.iter().find(|e| e.id == small.id).unwrap();
    assert!(e.notes.contains(&Note::ChecksumMismatch));
    assert_eq!(e.confidence, Confidence::Low);
    assert_ne!(e.name, "small.txt");
}

#[test]
fn mixed_mbr_exfat_ext4_and_a_partition_beyond_the_image_end() {
    let img = image("mbr-mixed.img");
    let a = run(&img.path);
    let t = &a.table;
    assert_eq!(t.scheme, Scheme::Mbr);
    let p: Vec<_> = t
        .partitions
        .iter()
        .map(|p| {
            (
                p.index,
                p.fs,
                p.supported,
                p.start,
                p.length,
                p.declared_length,
            )
        })
        .collect();
    assert_eq!(
        p,
        vec![
            (1, FsType::Exfat, true, 2048 * 512, 16384 * 512, 16384 * 512),
            (
                3,
                FsType::Empty,
                false,
                38912 * 512,
                10240 * 512,
                16384 * 512
            ),
            (5, FsType::Ext, true, 20480 * 512, 16384 * 512, 16384 * 512),
        ]
    );
    assert!(t.partitions[1]
        .note
        .as_deref()
        .unwrap()
        .contains("beyond the end of the image"));
    assert!(
        t.warnings
            .iter()
            .any(|w| w == "partition 3 extends 3145728 bytes beyond the end of the image"),
        "{:?}",
        t.warnings
    );
    assert_eq!(a.volumes[0].label.as_deref(), Some("OR-MIXED"));
    assert_eq!(t.partitions[2].label.as_deref(), Some("OR-EXT4"));
    assert_eq!(check_recovered(&img, "mbr-mixed.img", &a), 3);
}

#[test]
fn gpt_with_lost_backup_header_and_lost_partition_table() {
    let img = image("gpt-trunc.img");
    let a = run(&img.path);
    assert_eq!(a.table.scheme, Scheme::Gpt);
    assert_eq!(a.table.partitions[0].fs, FsType::Exfat);
    assert!(
        a.table
            .warnings
            .iter()
            .any(|w| w.contains("backup GPT header") && w.contains("truncated")),
        "{:?}",
        a.table.warnings
    );

    let img = image("mbr-mixed.img");
    let mut b = std::fs::read(&img.path).unwrap();
    b[..512].fill(0);
    std::fs::write(&img.path, &b).unwrap();
    let a = run(&img.path);
    assert_eq!(a.table.scheme, Scheme::None);
    let found: Vec<_> = a
        .table
        .partitions
        .iter()
        .map(|p| (p.fs, p.start, p.length, p.found_by))
        .collect();
    assert_eq!(
        found,
        vec![
            (FsType::Exfat, 1 << 20, 8 << 20, fs::Found::Signature),
            (FsType::Ext, 10 << 20, 8 << 20, fs::Found::Signature),
        ]
    );
    assert!(a
        .table
        .warnings
        .iter()
        .any(|w| w.contains("found by searching")));
    let photo = find(&a, 1, "/photo.txt");
    assert_eq!(photo.confidence, Confidence::High);
    find(&a, 2, "/sparse.bin");
}

#[test]
fn ext4_live_files_deleted_inodes_and_wiped_entries() {
    let img = image("mbr-mixed.img");
    let a = run(&img.path);
    let v = a.volumes.iter().find(|v| v.partition == 5).unwrap();
    assert_eq!(
        (v.fs, v.cluster_size, v.label.as_deref()),
        (FsType::Ext, 1024, Some("OR-EXT4"))
    );
    assert!(v.warnings.is_empty(), "{:?}", v.warnings);
    let exp = expected("mbr-mixed.img");
    for x in exp.iter().filter(|x| x.partition == 5 && x.state == "live") {
        let e = find(&a, 5, &x.path);
        assert!(e.live && e.recoverable && e.inode.is_some(), "{}", x.path);
        assert_eq!(e.size, x.size);
    }
    let sparse = find(&a, 5, "/sparse.bin");
    assert!(!sparse.live && sparse.recoverable);
    assert!(sparse.notes.contains(&Note::Sparse));
    assert!(sparse.runs.iter().filter(|r| r.lcn.is_some()).count() > 4);
    assert_eq!((sparse.confidence, sparse.allocated), (Confidence::High, 0));
    let orphan = entries(&a, 5)
        .into_iter()
        .find(|e| e.path.is_none())
        .unwrap();
    assert!(orphan.notes.contains(&Note::PathUnknown));
    assert_eq!(orphan.size, 17500);
    let alias = find(&a, 5, "/alias.txt");
    assert!(alias.notes.contains(&Note::InodeReused) && !alias.recoverable);
    assert_eq!(alias.inode, find(&a, 5, "/keep.txt").inode);
    for wiped in ["/gone.txt", "/Old", "/Old/inold.txt", "/before.txt"] {
        assert!(entries(&a, 5)
            .iter()
            .all(|e| e.path.as_deref() != Some(wiped)));
    }

    let live: Vec<u64> = entries(&a, 5)
        .iter()
        .filter(|e| e.live && !e.dir)
        .map(|e| e.id)
        .collect();
    let rep = fs_recover(
        &img.path,
        &img.out,
        5,
        &live,
        &AtomicBool::new(false),
        PLENTY,
        &mut |_| {},
    )
    .unwrap();
    for x in exp.iter().filter(|x| x.partition == 5 && x.state == "live") {
        let f = rep
            .files
            .iter()
            .find(|f| f.path.as_deref() == Some(x.path.as_str()))
            .unwrap();
        assert_eq!(f.sha256.as_deref(), Some(x.sha.as_str()), "{}", x.path);
    }
}

#[test]
fn ext4_cleared_extents_are_not_recovered() {
    let img = image("mbr-mixed.img");
    let a = run(&img.path);
    let sparse = find(&a, 5, "/sparse.bin").clone();
    let ino = sparse.inode.unwrap();
    let mut b = std::fs::read(&img.path).unwrap();
    let part = 20480 * 512usize;
    let sb = part + 1024;
    let u32at = |b: &[u8], o: usize| u32::from_le_bytes(b[o..o + 4].try_into().unwrap()) as usize;
    let ipg = u32at(&b, sb + 40);
    let isz = u16::from_le_bytes(b[sb + 88..sb + 90].try_into().unwrap()) as usize;
    let gd = part + 2 * 1024 + (ino - 1) as usize / ipg * 32;
    let it = u32at(&b, gd + 8);
    let inode = part + it * 1024 + (ino - 1) as usize % ipg * isz;
    b[inode + 40 + 2..inode + 40 + 4].fill(0);
    std::fs::write(&img.path, &b).unwrap();
    let a = run(&img.path);
    let e = find(&a, 5, "/sparse.bin");
    assert!(e.notes.contains(&Note::ExtentsCleared));
    assert!(!e.recoverable && e.layout == Layout::Unreadable);
}

#[test]
fn integrity_levels_are_never_intact_from_structure_alone() {
    use openrecover_core::integrity::{check_file, fs_file};
    use openrecover_core::{Integrity, Kind};
    let img = image("mbr-fat.img");
    let a = run(&img.path);
    let rep = recover_all(&img, &a, 1);
    let level = |p: &str| {
        rep.files
            .iter()
            .find(|f| f.path.as_deref() == Some(p))
            .unwrap()
            .integrity
    };
    assert_eq!(level("/_mall.txt"), Some(Integrity::Unverified));
    assert_eq!(
        level("/Docs/Résumé final 2026.txt"),
        Some(Integrity::FragmentedUnknown)
    );
    assert_eq!(level("/_ictim.txt"), Some(Integrity::Partial));
    assert_eq!(level("/_rag.txt"), Some(Integrity::Partial));
    let csv = std::fs::read_to_string(PathBuf::from(&rep.output).join("manifest.csv")).unwrap();
    assert!(csv
        .lines()
        .next()
        .unwrap()
        .ends_with(",integrity,format,live"));
    assert!(csv.contains(",fragmented_unknown,"));

    let mut rng = Rng::new(5);
    let dir = tempfile::tempdir().unwrap();
    let no = AtomicBool::new(false);
    let png = fixtures::png(&mut rng, 3000);
    let jpg = fixtures::jpeg(&mut rng, 3000);
    let mut cut = png.clone();
    cut.truncate(png.len() - 20);
    let base = find(&a, 1, "/_mall.txt").clone();
    for (name, data, want_kind, solo, assumed) in [
        (
            "a.png",
            &png,
            Kind::Png,
            Integrity::Verified,
            Integrity::Verified,
        ),
        (
            "a.jpg",
            &jpg,
            Kind::Jpeg,
            Integrity::StructureValid,
            Integrity::FragmentedUnknown,
        ),
        (
            "cut.png",
            &cut,
            Kind::Png,
            Integrity::Partial,
            Integrity::Partial,
        ),
    ] {
        let p = dir.path().join(name);
        std::fs::write(&p, data).unwrap();
        let c = check_file(&p, &no).unwrap().unwrap();
        assert_eq!(c.kind, want_kind);
        let mut e = Entry {
            size: data.len() as u64,
            clusters: 1,
            ..base.clone()
        };
        assert_eq!(fs_file(&e, Some(&c)), solo, "{name}");
        e.clusters = 4;
        assert_eq!(fs_file(&e, Some(&c)), assumed, "{name} with assumed layout");
    }
    let t = dir.path().join("plain.txt");
    std::fs::write(&t, b"hello").unwrap();
    assert!(check_file(&t, &no).unwrap().is_none());
}

fn attrlist_entry(a: &Analysis) -> Entry {
    entries(a, 1)
        .into_iter()
        .find(|e| e.size == 1_258_000)
        .expect("the file with an attribute list is listed")
        .clone()
}

fn recover_one(img: &Img, e: &Entry) -> fs::FsRecovered {
    fs_recover(
        &img.path,
        &img.out,
        1,
        &[e.id],
        &AtomicBool::new(false),
        PLENTY,
        &mut |_| {},
    )
    .unwrap()
    .files
    .remove(0)
}

#[test]
fn ntfs_data_split_over_an_extension_record() {
    let img = image("ntfs-attrlist.img");
    let want = expected("ntfs-attrlist.img")
        .into_iter()
        .find(|x| x.state == "attrlist")
        .unwrap();
    let a = run(&img.path);
    let e = attrlist_entry(&a);
    assert_eq!(e.name, format!("record {}", e.id));
    assert!(e.notes.contains(&Note::PathUnknown));
    assert!(e.notes.contains(&Note::AttributeListUnreadable));
    assert!(!e.notes.contains(&Note::RunsIncomplete));
    assert_eq!(e.confidence, Confidence::High);
    let f = recover_one(&img, &e);
    assert_eq!(f.sha256.as_deref(), Some(want.sha.as_str()));

    let mut b = std::fs::read(&img.path).unwrap();
    let list = (0..b.len() / 4096)
        .map(|c| c * 4096)
        .find(|&o| {
            b[o..].starts_with(&[0x10, 0, 0, 0, 0x20, 0])
                && b[o + 16..o + 20] == (e.id as u32).to_le_bytes()
        })
        .expect("attribute list cluster");
    let mut ext = vec![0x80, 0, 0, 0, 0x20, 0, 0, 0x1A];
    ext.extend(115u64.to_le_bytes());
    ext.extend(((e.id + 2) | 2 << 48).to_le_bytes());
    ext.extend([0u8; 8]);
    b[list + 32..list + 64].copy_from_slice(&ext);
    std::fs::write(&img.path, &b).unwrap();
    let a = run(&img.path);
    let e = attrlist_entry(&a);
    assert!(e.notes.contains(&Note::AttributeList), "{:?}", e.notes);
    assert!(!e.notes.contains(&Note::AttributeListUnreadable));
    assert_eq!(
        recover_one(&img, &e).sha256.as_deref(),
        Some(want.sha.as_str())
    );
    let pv = service::dispatch(
        &img.out,
        "fs_preview",
        &json!({ "source": img.path, "partition": 1, "id": e.id }),
        &AtomicBool::new(false),
        PLENTY,
        &mut |_| {},
    )
    .unwrap();
    assert_eq!(pv["length"], 256);
}

#[test]
fn a_file_preview_reads_only_the_image_and_names_the_integrity_level() {
    let img = image("gpt-ntfs.img");
    let image = img.path.clone();
    let before = std::fs::read(&image).unwrap();
    let no = AtomicBool::new(false);
    let a = fs::analyze(&image, Some(1), &no, &mut |_| {}).unwrap();
    let find = |n: &str| a.volumes[0].entries.iter().find(|e| e.name == n).unwrap();
    let frag = find("frag.txt");
    assert_eq!(
        frag.integrity,
        Some(openrecover_core::Integrity::Unverified)
    );
    let p = openrecover_core::preview::entry(&image, 1, frag.id, &no).unwrap();
    assert!(p.text.unwrap().starts_with("nfrag"));
    assert_eq!((p.length, p.cut), (38_500, false));
    assert_eq!(p.integrity, Some(openrecover_core::Integrity::Unverified));
    let lost = find("victim.txt");
    assert_eq!(lost.integrity, Some(openrecover_core::Integrity::Partial));
    let p = openrecover_core::preview::entry(&image, 1, lost.id, &no).unwrap();
    assert_eq!(p.integrity, Some(openrecover_core::Integrity::Partial));
    let folder = a.volumes[0].entries.iter().find(|e| e.dir).unwrap();
    let p = openrecover_core::preview::entry(&image, 1, folder.id, &no).unwrap();
    assert!(p.hint.is_some() && p.hex.is_empty() && p.integrity.is_none());
    assert_eq!(std::fs::read(&image).unwrap(), before);
    assert_eq!(all_files(&img.out).len(), 0);
}

#[test]
fn a_selection_is_recorded_and_sorted_by_type() {
    let img = image("gpt-ntfs.img");
    let image = img.path.clone();
    let no = AtomicBool::new(false);
    let a = fs::analyze(&image, Some(1), &no, &mut |_| {}).unwrap();
    let e = a.volumes[0]
        .entries
        .iter()
        .find(|e| e.name == "frag.txt")
        .unwrap();
    let r = fs::fs_recover_selected(
        &image,
        &img.out,
        1,
        &[e.id, e.id],
        true,
        &no,
        PLENTY,
        &mut |_| {},
    )
    .unwrap();
    assert_eq!(r.files.len(), 1);
    assert_eq!(r.files[0].file.as_deref(), Some("partition-1/txt/frag.txt"));
    let m: serde_json::Value = serde_json::from_slice(
        &std::fs::read(std::path::Path::new(&r.output).join("manifest.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(
        m["selection"],
        serde_json::json!({ "by_type": true, "files": 1, "bytes": 38_500, "ids": [e.id] })
    );
    for (name, folder) in [
        ("a.JPG", "jpg"),
        ("archive.tar.gz", "gz"),
        (".profile", "_other"),
        ("no", "_other"),
        ("x.../..", "_other"),
        ("a.con", "_con"),
        ("a.b c", "_other"),
    ] {
        assert_eq!(fs::recover::type_folder(name), folder, "{name}");
    }
}
