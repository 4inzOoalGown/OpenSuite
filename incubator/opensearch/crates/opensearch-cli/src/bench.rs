use anyhow::{bail, Result};
use opensearch_core::{Backend, Index, Query, Sort, WatchOptions, Watcher};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

#[cfg(unix)]
fn usage() -> Option<(f64, u64)> {
    let mut u: libc::rusage = unsafe { std::mem::zeroed() };
    if unsafe { libc::getrusage(libc::RUSAGE_SELF, &mut u) } != 0 {
        return None;
    }
    let cpu = |t: libc::timeval| t.tv_sec as f64 + t.tv_usec as f64 / 1e6;
    let rss = if cfg!(target_os = "macos") {
        u.ru_maxrss as u64
    } else {
        u.ru_maxrss as u64 * 1024
    };
    Some((cpu(u.ru_utime) + cpu(u.ru_stime), rss))
}

#[cfg(not(unix))]
fn usage() -> Option<(f64, u64)> {
    None
}

fn cpu_since(before: Option<(f64, u64)>) -> String {
    match (before, usage()) {
        (Some(b), Some(a)) => format!("{:.2} s", a.0 - b.0),
        _ => "not measured on this platform".into(),
    }
}

fn dir_of(tree: &Path, i: usize) -> PathBuf {
    let per_dir = 100;
    tree.join(format!(
        "d{:03}/s{:03}",
        i / (per_dir * 50),
        (i / per_dir) % 50
    ))
}

fn make_tree(dir: &Path, files: usize) -> Result<()> {
    let marker = dir.join(format!(".bench-{files}"));
    if marker.exists() {
        return Ok(());
    }
    let exts = [
        "txt", "pdf", "rs", "jpg", "docx", "xlsx", "md", "png", "zip", "json",
    ];
    let words = [
        "report", "invoice", "photo", "draft", "backup", "notes", "plan", "scan", "export", "final",
    ];
    for i in 0..files {
        let d = dir_of(dir, i);
        if i % 100 == 0 {
            std::fs::create_dir_all(&d)?;
        }
        let name = format!(
            "{}-{:06}.{}",
            words[(i * 7) % words.len()],
            i,
            exts[(i * 3) % exts.len()]
        );
        std::fs::write(d.join(name), &[b'x'; 16][..(i % 16)])?;
    }
    std::fs::write(marker, b"")?;
    Ok(())
}

fn q(text: &str) -> Query {
    Query {
        text: text.into(),
        ..Default::default()
    }
}

fn percentile(sorted: &[f64], p: f64) -> f64 {
    let i = ((sorted.len() as f64 - 1.0) * p).round() as usize;
    sorted[i.min(sorted.len() - 1)]
}

fn total(ix: &Index, query: &Query) -> u64 {
    ix.search(query).map(|r| r.total).unwrap_or(u64::MAX)
}

struct Phase<'a> {
    ix: &'a Index,
    w: &'a Watcher,
}

impl Phase<'_> {
    fn run(
        &self,
        label: &str,
        ops: impl FnOnce() -> Result<usize>,
        done: impl Fn(&Index) -> bool,
        verify: impl Fn(&Index) -> bool,
    ) -> Result<()> {
        let before = self.w.status();
        let t = Instant::now();
        let n = ops()?;
        let ops_ms = t.elapsed().as_secs_f64() * 1000.0;
        let last = Instant::now();
        while !done(self.ix) {
            if last.elapsed() > Duration::from_secs(120) {
                bail!(
                    "{label}: index did not catch up within 120 s: {:?}",
                    self.w.status()
                );
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        let lat = last.elapsed().as_secs_f64() * 1000.0;
        self.w.wait_idle(Duration::from_secs(60));
        let after = self.w.status();
        if !verify(self.ix) {
            bail!("{label}: index does not match the file system after the watcher finished: {after:?}");
        }
        println!(
            "  {label:<34} {n:>6} ops in {ops_ms:>7.0} ms; index complete {lat:>6.0} ms after the last change; apply {:>5} ms in {} batches ({} events)",
            after.totals.ms - before.totals.ms,
            after.batches - before.batches,
            after.totals.events - before.totals.events,
        );
        Ok(())
    }
}

pub fn run(files: usize, dir: &Path, repeat: usize, changes: usize, clean: bool) -> Result<()> {
    let start = usage();
    let tree = dir.join("tree");
    let data = dir.join("data");
    let t = Instant::now();
    make_tree(&tree, files)?;
    println!(
        "tree: {files} files under {} (prepared in {:.1} s)",
        tree.display(),
        t.elapsed().as_secs_f64()
    );
    if data.exists() {
        std::fs::remove_dir_all(&data)?;
    }
    let mut ix = Index::open(&data)?;
    println!("sqlite {}", ix.sqlite_version()?);
    let root = ix.add_root(&tree)?;
    let before = usage();
    let t = Instant::now();
    let rep = ix.scan(&root, &AtomicBool::new(false), &mut |_| {})?;
    let full = t.elapsed();
    println!(
        "full index: {} entries in {:.2} s ({} errors), cpu {}",
        rep.seen,
        full.as_secs_f64(),
        rep.errors,
        cpu_since(before)
    );
    let before = usage();
    let t = Instant::now();
    let again = ix.scan(&root, &AtomicBool::new(false), &mut |_| {})?;
    println!(
        "unchanged rescan: {} entries in {:.2} s, {} rows written, cpu {}",
        again.seen,
        t.elapsed().as_secs_f64(),
        again.added + again.updated + again.removed,
        cpu_since(before)
    );
    ix.conn_checkpoint()?;
    println!(
        "index size: {:.1} MB",
        ix.stats()?.index_bytes as f64 / 1048576.0
    );
    for (part, bytes) in ix.size_breakdown()? {
        println!("  {part:<28} {:>7.1} MB", bytes as f64 / 1048576.0);
    }

    let cursor_page = {
        let mut c = Query {
            text: "report".into(),
            limit: 200,
            ..Default::default()
        };
        for _ in 0..49 {
            c.cursor = ix.search(&c)?.next;
        }
        c
    };
    const AUTO: u8 = 0;
    const SCAN: u8 = 1;
    const FORCED: u8 = 2;
    let queries: Vec<(&str, Query, u8)> = vec![
        ("substring 'report'", q("report"), AUTO),
        ("substring 'report' (scan)", q("report"), SCAN),
        ("substring 'report' (trigram forced)", q("report"), FORCED),
        ("two terms 'invoice 0042'", q("invoice 0042"), AUTO),
        ("two terms 'invoice 0042' (scan)", q("invoice 0042"), SCAN),
        ("rare 'final-099'", q("final-099"), AUTO),
        ("rare 'final-099' (scan)", q("final-099"), SCAN),
        ("trigram substring 'oto-01234'", q("oto-01234"), AUTO),
        ("trigram substring 'oto-01234' (scan)", q("oto-01234"), SCAN),
        ("glob '*.pdf'", q("*.pdf"), AUTO),
        ("glob '*.pdf' (trigram forced)", q("*.pdf"), FORCED),
        ("short term 'pd' (scan fallback)", q("pd"), AUTO),
        (
            "extension filter pdf, sorted by size",
            Query {
                exts: vec!["pdf".into()],
                sort: Sort::Size,
                desc: true,
                ..Default::default()
            },
            AUTO,
        ),
        (
            "regex '^scan-0\\d+1\\.jpg$'",
            Query {
                text: r"^scan-0\d+1\.jpg$".into(),
                regex: true,
                ..Default::default()
            },
            AUTO,
        ),
        ("all entries, first page", Query::default(), AUTO),
        (
            "'report' page 50 by offset",
            Query {
                text: "report".into(),
                offset: 9800,
                limit: 200,
                ..Default::default()
            },
            AUTO,
        ),
        ("'report' page 50 by cursor", cursor_page, AUTO),
    ];
    println!("search latency over {repeat} runs (page of 200, includes total count):");
    for (label, query, mode) in queries {
        ix.set_trigram(mode != SCAN);
        ix.set_trigram_cutoff(if mode == FORCED { None } else { Some(20) });
        let mut ms: Vec<f64> = Vec::with_capacity(repeat);
        let mut plan = None;
        for _ in 0..repeat {
            let t = Instant::now();
            let r = ix.search(&query)?;
            ms.push(t.elapsed().as_secs_f64() * 1000.0);
            plan = Some(r.plan);
        }
        ms.sort_by(|a, b| a.total_cmp(b));
        let total = ix.search(&query)?.total;
        println!(
            "  {label:<40} {total:>7} hits  {:<8} median {:>7.2} ms  p95 {:>7.2} ms  max {:>7.2} ms",
            format!("{:?}", plan.unwrap_or_default()).to_lowercase(),
            ms[ms.len() / 2],
            percentile(&ms, 0.95),
            ms[ms.len() - 1]
        );
    }
    ix.set_trigram(true);
    ix.set_trigram_cutoff(Some(20));

    if changes > 0 {
        let opts = WatchOptions {
            debounce: Duration::from_millis(400),
            backend: Backend::Native,
            ..Default::default()
        };
        let t = Instant::now();
        let w = Watcher::start(&data, opts, None)?;
        if !w.wait_idle(Duration::from_secs(600)) {
            bail!(
                "watcher did not finish its initial reconcile: {:?}",
                w.status()
            );
        }
        let st = w.status();
        println!(
            "watcher (native, 400 ms debounce): started and reconciled in {:.2} s ({} errors)",
            t.elapsed().as_secs_f64(),
            st.errors
        );
        let n = changes.min(files);
        let spread = (files / n).max(1);
        let target =
            |i: usize, stem: &str| dir_of(&tree, i * spread).join(format!("{stem}-{i:05}.txt"));
        let p = Phase { ix: &ix, w: &w };
        p.run(
            "create files",
            || {
                for i in 0..n {
                    std::fs::write(target(i, "watch-new"), b"x")?;
                }
                Ok(n)
            },
            |ix| total(ix, &q("watch-new-")) == n as u64,
            |ix| total(ix, &q("watch-new-")) == n as u64,
        )?;
        p.run(
            "modify files",
            || {
                for i in 0..n {
                    std::fs::write(target(i, "watch-new"), [b'y'; 32])?;
                }
                Ok(n)
            },
            |ix| {
                total(
                    ix,
                    &Query {
                        text: "watch-new-".into(),
                        min_size: Some(32),
                        ..Default::default()
                    },
                ) == n as u64
            },
            |ix| {
                total(
                    ix,
                    &Query {
                        text: "watch-new-".into(),
                        min_size: Some(32),
                        ..Default::default()
                    },
                ) == n as u64
            },
        )?;
        p.run(
            "rename files",
            || {
                for i in 0..n {
                    std::fs::rename(target(i, "watch-new"), target(i, "watch-ren"))?;
                }
                Ok(n)
            },
            |ix| total(ix, &q("watch-ren-")) == n as u64 && total(ix, &q("watch-new-")) == 0,
            |ix| total(ix, &q("watch-ren-")) == n as u64 && total(ix, &q("watch-new-")) == 0,
        )?;
        p.run(
            "delete files",
            || {
                for i in 0..n {
                    std::fs::remove_file(target(i, "watch-ren"))?;
                }
                Ok(n)
            },
            |ix| total(ix, &q("watch-ren-")) == 0,
            |ix| total(ix, &q("watch-ren-")) == 0,
        )?;
        let from = dir_of(&tree, 0);
        let to = from.with_file_name("s000-moved");
        let kids = std::fs::read_dir(&from)?.count() as u64;
        let last = std::fs::read_dir(&from)?
            .filter_map(|e| e.ok().map(|e| e.file_name()))
            .max()
            .unwrap_or_default();
        let has = |ix: &Index, p: &Path| ix.contains(&p.to_string_lossy()).unwrap_or(false);
        p.run(
            &format!("rename a folder of {kids} files"),
            || {
                std::fs::rename(&from, &to)?;
                Ok(1)
            },
            |ix| has(ix, &to.join(&last)) && !has(ix, &from),
            |ix| total(ix, &q("d000/s000-moved/")) == kids,
        )?;
        p.run(
            "rename it back",
            || {
                std::fs::rename(&to, &from)?;
                Ok(1)
            },
            |ix| has(ix, &from.join(&last)) && !has(ix, &to),
            |ix| total(ix, &q("d000/s000-moved")) == 0 && total(ix, &q("d000/s000/")) == kids,
        )?;
        let st = w.stop();
        println!(
            "watcher totals: {} batches, {} events, +{} ~{} -{} renamed {}, {} errors",
            st.batches,
            st.totals.events,
            st.totals.added,
            st.totals.updated,
            st.totals.removed,
            st.totals.renamed,
            st.errors
        );
    }
    println!("cpu time of the whole run: {}", cpu_since(start));
    match usage() {
        Some((_, rss)) => println!(
            "peak resident memory of this process: {:.1} MB",
            rss as f64 / 1048576.0
        ),
        None => println!("peak memory: not measured on this platform"),
    }
    if clean {
        std::fs::remove_dir_all(dir.join("tree"))?;
        std::fs::remove_dir_all(&data)?;
        println!("removed {}", dir.display());
    }
    Ok(())
}
