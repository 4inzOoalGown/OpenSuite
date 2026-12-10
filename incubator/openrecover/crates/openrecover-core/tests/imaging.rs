mod fixtures;

use fixtures::{sha, Rng, PLENTY};
use openrecover_core::imaging::{
    self, create, create_from, log_path, open_source, part_path, ReadAt, DEVICES_DISABLED,
};
use openrecover_core::{Error, Outcome};
use std::cell::Cell;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

struct Setup {
    dir: tempfile::TempDir,
    src: PathBuf,
    data: Vec<u8>,
}

fn setup(len: usize) -> Setup {
    let dir = tempfile::tempdir().unwrap();
    let data = Rng::new(11).bytes(len);
    let src = dir.path().join("disk.img");
    std::fs::write(&src, &data).unwrap();
    Setup { dir, src, data }
}

fn no() -> AtomicBool {
    AtomicBool::new(false)
}

#[test]
fn image_is_copied_hashed_verified_and_the_source_is_unchanged() {
    let s = setup(5 * 1024 * 1024 + 300);
    let mut perm = std::fs::metadata(&s.src).unwrap().permissions();
    perm.set_readonly(true);
    std::fs::set_permissions(&s.src, perm).unwrap();
    let mtime = std::fs::metadata(&s.src).unwrap().modified().unwrap();
    let dest = s.dir.path().join("copy.img");
    let mut ticks = 0;
    let r = create(&s.src, &dest, false, &no(), PLENTY, &mut |_| ticks += 1).unwrap();
    assert_eq!(r.outcome, Outcome::Completed);
    assert!(ticks >= 6);
    let want = sha(&s.data);
    assert_eq!(r.sha256.as_deref(), Some(want.as_str()));
    assert_eq!((r.verified, r.source_unchanged), (Some(true), Some(true)));
    assert_eq!(
        (r.size, r.copied, r.bad_bytes),
        (s.data.len() as u64, s.data.len() as u64, 0)
    );
    assert_eq!(sha(&std::fs::read(&dest).unwrap()), want);
    let sum = std::fs::read_to_string(s.dir.path().join("copy.img.sha256")).unwrap();
    assert_eq!(sum, format!("{want}  copy.img\n"));
    let rep: serde_json::Value =
        serde_json::from_slice(&std::fs::read(s.dir.path().join("copy.img.imaging.json")).unwrap())
            .unwrap();
    assert_eq!(rep["sha256"], want);
    assert_eq!(rep["source"]["size"], s.data.len());
    #[cfg(unix)]
    assert!(rep["source"]["inode"].as_u64().is_some());
    assert!(!part_path(&dest).exists() && !log_path(&dest).exists());
    assert_eq!(sha(&std::fs::read(&s.src).unwrap()), want);
    assert_eq!(
        std::fs::metadata(&s.src).unwrap().modified().unwrap(),
        mtime
    );

    let e = create(&s.src, &dest, false, &no(), PLENTY, &mut |_| {}).unwrap_err();
    assert!(e.to_string().contains("never overwrites"), "{e}");
}

#[test]
fn destinations_that_would_touch_the_source_are_refused() {
    let s = setup(64 * 1024);
    let before = sha(&s.data);
    let run = |d: &Path| create(&s.src, d, false, &no(), PLENTY, &mut |_| {});
    let e = run(&s.src).unwrap_err();
    assert!(e.to_string().contains("source itself"), "{e}");
    let rel = s.dir.path().join(".").join("disk.img");
    assert!(run(&rel).unwrap_err().to_string().contains("source itself"));
    #[cfg(unix)]
    {
        let link = s.dir.path().join("hard.img");
        std::fs::hard_link(&s.src, &link).unwrap();
        assert!(run(&link).is_err());
        let sym = s.dir.path().join("out.img.part");
        std::os::unix::fs::symlink(&s.src, &sym).unwrap();
        let e = run(&s.dir.path().join("out.img")).unwrap_err();
        assert!(e.to_string().contains("source itself"), "{e}");
    }
    let e = run(&s.dir.path().join("missing").join("x.img")).unwrap_err();
    assert!(e.to_string().contains("does not exist"), "{e}");
    for dev in [
        "/dev/sda",
        r"\\.\PhysicalDrive0",
        "/dev/null",
        "//./PhysicalDrive1",
    ] {
        let e = create(
            Path::new(dev),
            &s.dir.path().join("d.img"),
            false,
            &no(),
            PLENTY,
            &mut |_| {},
        )
        .unwrap_err();
        assert!(e.to_string().contains(DEVICES_DISABLED), "{dev}: {e}");
    }
    let e = create(
        &s.src,
        Path::new("/dev/sdb"),
        false,
        &no(),
        PLENTY,
        &mut |_| {},
    )
    .unwrap_err();
    assert!(e.to_string().contains("device path"), "{e}");
    let tight: &openrecover_core::output::FreeSpace = &|_: &Path| Ok(1 << 20);
    let dest = s.dir.path().join("big.img");
    let e = create(&s.src, &dest, false, &no(), tight, &mut |_| {}).unwrap_err();
    assert!(matches!(e, Error::NoSpace { .. }), "{e}");
    assert!(!part_path(&dest).exists());
    assert_eq!(sha(&std::fs::read(&s.src).unwrap()), before);
}

struct Flaky<'a> {
    data: &'a [u8],
    bad: Vec<(u64, u64)>,
    calls: Cell<usize>,
}

impl ReadAt for Flaky<'_> {
    fn read_at(&self, buf: &mut [u8], off: u64) -> io::Result<usize> {
        self.calls.set(self.calls.get() + 1);
        let end = off + buf.len() as u64;
        if self.bad.iter().any(|&(a, b)| off < b && a < end) {
            return Err(io::Error::other("simulated unreadable sector"));
        }
        let n = buf.len().min(self.data.len().saturating_sub(off as usize));
        buf[..n].copy_from_slice(&self.data[off as usize..off as usize + n]);
        Ok(n)
    }
}

#[test]
fn read_errors_are_mapped_and_written_as_zeros() {
    let s = setup(3 * 1024 * 1024);
    let (f, id) = open_source(&s.src).unwrap();
    drop(f);
    let bad = vec![(1_000_448, 1_000_448 + 1024), (2_097_152, 2_097_152 + 512)];
    let src = Flaky {
        data: &s.data,
        bad: bad.clone(),
        calls: Cell::new(0),
    };
    let dest = s.dir.path().join("bad.img");
    let r = create_from(&src, &id, &dest, false, 1 << 20, &no(), PLENTY, &mut |_| {}).unwrap();
    assert_eq!(r.outcome, Outcome::Completed);
    let got: Vec<(u64, u64)> = r.bad.iter().map(|b| (b.offset, b.length)).collect();
    assert_eq!(got, vec![(1_000_448, 1024), (2_097_152, 512)]);
    assert!(r.bad[0].error.contains("simulated"));
    assert_eq!(r.bad_bytes, 1536);
    let mut want = s.data.clone();
    for (a, b) in bad {
        want[a as usize..b as usize].fill(0);
    }
    assert_eq!(std::fs::read(&dest).unwrap(), want);
    assert_eq!(r.sha256.unwrap(), sha(&want));

    let short = Flaky {
        data: &s.data[..1_500_000],
        bad: vec![],
        calls: Cell::new(0),
    };
    let r = create_from(
        &short,
        &id,
        &s.dir.path().join("short.img"),
        false,
        1 << 20,
        &no(),
        PLENTY,
        &mut |_| {},
    )
    .unwrap();
    assert_eq!(r.outcome, Outcome::Failed);
    assert!(r.error.unwrap().contains("ended early"));
}

#[test]
fn cancel_then_resume_and_interrupted_images() {
    let s = setup(4 * 1024 * 1024 + 4096);
    let want = sha(&s.data);
    let dest = s.dir.path().join("res.img");
    let cancel = no();
    let r = create(&s.src, &dest, false, &cancel, PLENTY, &mut |p| {
        if p.copied >= 2 << 20 {
            cancel.store(true, Ordering::SeqCst);
        }
    })
    .unwrap();
    assert_eq!(r.outcome, Outcome::Cancelled);
    assert!(r.copied >= 2 << 20 && r.copied < s.data.len() as u64);
    assert!(part_path(&dest).exists() && !dest.exists());
    let log = imaging::status(&dest).unwrap();
    assert_eq!(log.copied, r.copied);
    let e = create(&s.src, &dest, false, &no(), PLENTY, &mut |_| {}).unwrap_err();
    assert!(e.to_string().contains("interrupted image"), "{e}");

    let mut part = std::fs::OpenOptions::new()
        .append(true)
        .open(part_path(&dest))
        .unwrap();
    io::Write::write_all(&mut part, &[0xEE; 7000]).unwrap();
    drop(part);
    let r2 = create(&s.src, &dest, true, &no(), PLENTY, &mut |_| {}).unwrap();
    assert_eq!(r2.outcome, Outcome::Completed);
    assert_eq!(r2.resumed_from, Some(r.copied));
    assert_eq!(r2.sha256.as_deref(), Some(want.as_str()));
    assert_eq!(sha(&std::fs::read(&dest).unwrap()), want);

    let e = create(
        &s.src,
        &s.dir.path().join("none.img"),
        true,
        &no(),
        PLENTY,
        &mut |_| {},
    )
    .unwrap_err();
    assert!(e.to_string().contains("nothing to resume"), "{e}");

    let dest2 = s.dir.path().join("changed.img");
    let cancel = no();
    create(&s.src, &dest2, false, &cancel, PLENTY, &mut |_| {
        cancel.store(true, Ordering::SeqCst)
    })
    .unwrap();
    let mut perm = std::fs::metadata(&s.src).unwrap().permissions();
    #[allow(clippy::permissions_set_readonly_false)]
    perm.set_readonly(false);
    std::fs::set_permissions(&s.src, perm).unwrap();
    let mut more = s.data.clone();
    more.extend([1u8; 512]);
    std::fs::write(&s.src, &more).unwrap();
    let e = create(&s.src, &dest2, true, &no(), PLENTY, &mut |_| {}).unwrap_err();
    assert!(e.to_string().contains("no longer matches"), "{e}");
}

#[cfg(target_os = "linux")]
#[test]
fn a_real_loop_device_is_refused() {
    let s = setup(1 << 20);
    let out = std::process::Command::new("losetup")
        .args(["-f", "--show", "-r"])
        .arg(&s.src)
        .output();
    let dev = match out {
        Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout).trim().to_string(),
        _ => {
            println!(
                "note: losetup not available or not permitted; loop device refusal not tested"
            );
            return;
        }
    };
    let e = create(
        Path::new(&dev),
        &s.dir.path().join("loop.img"),
        false,
        &no(),
        PLENTY,
        &mut |_| {},
    );
    let _ = std::process::Command::new("losetup")
        .args(["-d", &dev])
        .status();
    let e = e.unwrap_err();
    assert!(e.to_string().contains(DEVICES_DISABLED), "{e}");
    assert!(!s.dir.path().join("loop.img.part").exists());
}
