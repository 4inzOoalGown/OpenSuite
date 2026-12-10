use crate::pack::{Faults, PackWriter};
use crate::repo::{parse_id, BlobReader, Repo};
use crate::report::{Op, Outcome, Progress, Report};
use crate::{Env, Error, Result};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::sync::atomic::Ordering;

pub fn protected(repo: &Repo) -> Option<String> {
    repo.last_verified().or_else(|| {
        repo.snapshot_heads()
            .ok()?
            .into_iter()
            .rev()
            .find(|(_, h)| h.is_ok())
            .map(|(id, _)| id)
    })
}

pub fn forget(repo: &Repo, ids: &[String], keep_last: Option<usize>) -> Result<Report> {
    let _lock = repo.lock(true)?;
    let mut rep = Report::new(
        Op::Forget,
        &repo.root.display().to_string(),
        &repo.config.id,
    );
    let heads = repo.snapshot_heads()?;
    let mut drop: Vec<String> = ids
        .iter()
        .map(|s| repo.resolve_snapshot(s))
        .collect::<Result<_>>()?;
    if let Some(n) = keep_last {
        let ok: Vec<&String> = heads
            .iter()
            .filter(|(_, h)| h.is_ok())
            .map(|(id, _)| id)
            .collect();
        drop.extend(
            ok.iter()
                .take(ok.len().saturating_sub(n))
                .map(|s| (*s).clone()),
        );
    }
    drop.sort();
    drop.dedup();
    let keep = protected(repo);
    let verified = repo.last_verified().is_some();
    if let Some(k) = &keep {
        if drop.contains(k) {
            if keep_last.is_some() && ids.is_empty() {
                drop.retain(|d| d != k);
                rep.problem(
                    "kept",
                    k,
                    if verified {
                        "last verified snapshot; always kept"
                    } else {
                        "newest snapshot; kept because no snapshot is verified"
                    },
                );
            } else {
                return Err(Error::Refused(format!(
                    "snapshot {} is the {}; it is never deleted. {}",
                    &k[..8],
                    if verified {
                        "last verified snapshot"
                    } else {
                        "newest snapshot and no snapshot is verified yet"
                    },
                    if verified {
                        "Verify a newer snapshot first."
                    } else {
                        "Verify the repository first."
                    }
                )));
            }
        }
    }
    for id in &drop {
        crate::fsutil::remove(&repo.root.join("snapshots").join(format!("{id}.json")))
            .map_err(|e| Error::Destination(format!("cannot delete snapshot {id}: {e}")))?;
        repo.unmark_verified(id);
    }
    rep.stat("snapshots_removed", drop.len() as u64, "count");
    rep.details = serde_json::json!({ "removed": drop, "kept": keep });
    if rep.problems_total > 0 {
        rep.outcome = Outcome::Warnings;
    }
    rep.finish();
    Ok(rep)
}

pub fn prune(repo: &Repo, env: &mut Env) -> Result<Report> {
    let _lock = repo.lock(true)?;
    let mut rep = Report::new(Op::Prune, &repo.root.display().to_string(), &repo.config.id);
    let mut prog = Progress {
        op: "prune".into(),
        phase: "metadata".into(),
        ..Default::default()
    };
    (env.progress)(&prog);
    let ix = repo.load_index()?;
    if !ix.problems.is_empty() {
        return Err(Error::Refused(format!(
            "prune refused: damaged index files ({}). Nothing was deleted.",
            ix.problems.join("; ")
        )));
    }
    let mut used: HashSet<[u8; 32]> = HashSet::new();
    for id in repo.list("snapshots")? {
        let s = repo.load_snapshot(&id).map_err(|e| {
            Error::Refused(format!(
                "prune refused: snapshot {id} cannot be read ({e}). Nothing was deleted."
            ))
        })?;
        for e in &s.entries {
            used.extend(e.chunks.iter().filter_map(|c| parse_id(c)));
        }
    }
    let on_disk: HashMap<String, u64> = repo.all_packs()?.into_iter().collect();
    let mut delete: Vec<(Option<String>, String)> = Vec::new();
    let mut repack: Vec<(String, String, Vec<[u8; 32]>)> = Vec::new();
    let (mut kept, mut removed) = (0u64, 0u64);
    for (file, pack) in &ix.files {
        let f = repo.read_index_file(file)?;
        let pno = ix.pack_pos[pack];
        let live: Vec<[u8; 32]> = f
            .blobs
            .iter()
            .filter_map(|b| parse_id(&b.id))
            .filter(|id| used.contains(id) && ix.map.get(id).is_some_and(|l| l.pack == pno))
            .collect();
        let live_bytes: u64 = f
            .blobs
            .iter()
            .filter(|b| parse_id(&b.id).is_some_and(|i| live.contains(&i)))
            .map(|b| b.length as u64)
            .sum();
        kept += live.len() as u64;
        removed += (f.blobs.len() - live.len()) as u64;
        if live.is_empty() {
            delete.push((Some(file.clone()), pack.clone()));
        } else if live_bytes * 10 < f.size * 7 {
            repack.push((file.clone(), pack.clone(), live));
        }
    }
    let indexed: HashSet<&str> = ix.files.iter().map(|(_, p)| p.as_str()).collect();
    for p in on_disk.keys() {
        if !indexed.contains(p.as_str()) {
            delete.push((None, p.clone()));
        }
    }
    let deleted = delete.len() as u64;
    let mut freed = 0u64;
    let mut new_bytes = 0u64;
    let mut left: Vec<String> = Vec::new();
    let res: Result<()> = (|| {
        if !repack.is_empty() {
            prog.phase = "repack".into();
            let mut reader = BlobReader::new(repo);
            let mut pw = PackWriter::new(repo, env.free, Faults::default());
            let mut fresh = crate::repo::Index::default();
            for (_, _, live) in &repack {
                for id in live {
                    if env.cancel.load(Ordering::Relaxed) {
                        return Err(Error::Cancelled);
                    }
                    if fresh.map.contains_key(id) {
                        continue;
                    }
                    let plain = reader.read(&ix, id).map_err(|e| {
                        Error::Refused(format!(
                            "prune stopped: {e}. Run verify. Nothing was deleted."
                        ))
                    })?;
                    pw.add(&mut fresh, *id, &plain)?;
                }
            }
            pw.finish()?;
            new_bytes = pw.bytes_written;
            for (file, pack, _) in &repack {
                delete.push((Some(file.clone()), pack.clone()));
            }
        }
        prog.phase = "delete".into();
        (env.progress)(&prog);
        for (file, _) in &delete {
            if let Some(f) = file {
                crate::fsutil::remove(&repo.root.join("index").join(format!("{f}.json")))
                    .map_err(|e| Error::Destination(format!("cannot delete index {f}: {e}")))?;
            }
        }
        for (_, pack) in &delete {
            let p = repo.pack_path(pack);
            freed += on_disk.get(pack).copied().unwrap_or(0);
            if let Err(e) = crate::fsutil::remove(&p) {
                if e.kind() != std::io::ErrorKind::NotFound {
                    return Err(Error::Destination(format!(
                        "cannot delete {}: {e}",
                        p.display()
                    )));
                }
            }
        }
        for t in repo.tmp_files() {
            let size = fs::metadata(&t).map(|m| m.len()).unwrap_or(0);
            match crate::fsutil::remove(&t) {
                Ok(()) => freed += size,
                Err(e) => left.push(format!("{}: {e}", t.display())),
            }
        }
        Ok(())
    })();
    for l in &left {
        rep.problem("temporary_file", l, "temporary file not deleted");
    }
    match res {
        Err(e) => rep.fail(&e),
        Ok(()) if rep.problems_total > 0 => rep.outcome = Outcome::Warnings,
        Ok(()) => {}
    }
    rep.stat("packs_deleted", deleted, "count");
    rep.stat("packs_repacked", repack.len() as u64, "count");
    rep.stat("chunks_kept", kept, "count");
    rep.stat("chunks_removed", removed, "count");
    rep.stat("bytes_freed", freed.saturating_sub(new_bytes), "bytes");
    rep.finish();
    prog.done = true;
    prog.phase = "done".into();
    (env.progress)(&prog);
    Ok(rep)
}
