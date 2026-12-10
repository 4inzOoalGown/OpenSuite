use crate::pack::read_trailer;
use crate::repo::{parse_id, BlobReader, Repo};
use crate::report::{Op, Outcome, Progress, Report};
use crate::snapshot::{valid_rel, Kind, Snapshot};
use crate::{hex, Env, Error, Result};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::atomic::Ordering;
use std::time::Instant;

#[derive(Debug, Clone, Default)]
pub struct Options {
    pub snapshots: Vec<String>,
    pub read_data: bool,
    pub sample_percent: Option<u8>,
}

pub fn verify(repo: &Repo, o: &Options, env: &mut Env) -> Result<Report> {
    let _lock = repo.lock_if_writable(true)?;
    let started = Instant::now();
    let mut rep = Report::new(
        Op::Verify,
        &repo.root.display().to_string(),
        &repo.config.id,
    );
    let mut prog = Progress {
        op: "verify".into(),
        phase: "metadata".into(),
        ..Default::default()
    };
    (env.progress)(&prog);
    let ix = repo.load_index()?;
    for p in &ix.problems {
        rep.problem("index_damaged", "", p.clone());
    }
    let on_disk: HashMap<String, u64> = repo.all_packs()?.into_iter().collect();
    let indexed: HashSet<&str> = ix.files.iter().map(|(_, p)| p.as_str()).collect();
    for p in ix.packs.iter() {
        if !on_disk.contains_key(p) {
            rep.problem(
                "pack_missing",
                p,
                "pack file listed in the index is missing",
            );
        }
    }
    for p in on_disk.keys() {
        if !indexed.contains(p.as_str()) {
            rep.problem(
                "unindexed_pack",
                p,
                "pack without index (left by an interrupted backup); removed by prune",
            );
        }
    }
    for t in repo.tmp_files() {
        rep.problem(
            "temporary_file",
            &t.display().to_string(),
            "temporary file left by an interrupted operation; removed by prune",
        );
    }

    let all = repo.list("snapshots")?;
    let ids: Vec<String> = if o.snapshots.is_empty() {
        all.clone()
    } else {
        o.snapshots
            .iter()
            .map(|s| repo.resolve_snapshot(s))
            .collect::<Result<_>>()?
    };
    let mut snaps: Vec<(String, Snapshot)> = Vec::new();
    let mut damaged: BTreeMap<String, String> = BTreeMap::new();
    for id in &ids {
        match repo.load_snapshot(id) {
            Ok(s) => {
                if let Some(bad) = s.entries.iter().find(|e| !valid_rel(&e.path)) {
                    damaged.insert(id.clone(), format!("unsafe path {:?}", bad.path));
                }
                snaps.push((id.clone(), s));
            }
            Err(Error::Destination(m)) => return Err(Error::Destination(m)),
            Err(e) => {
                damaged.insert(id.clone(), e.to_string());
            }
        }
    }
    let mut needed: HashSet<[u8; 32]> = HashSet::new();
    let mut bad_ids = 0u64;
    for (id, s) in &snaps {
        for e in &s.entries {
            for c in &e.chunks {
                match parse_id(c) {
                    Some(x) => {
                        needed.insert(x);
                    }
                    None => {
                        bad_ids += 1;
                        damaged
                            .entry(id.clone())
                            .or_insert_with(|| format!("invalid chunk id in {}", e.path));
                    }
                }
            }
        }
    }
    let _ = bad_ids;
    let mut bad: HashMap<[u8; 32], String> = HashMap::new();
    for id in &needed {
        match ix.map.get(id) {
            None => {
                bad.insert(*id, "missing: not in any index".into());
            }
            Some(l) if !on_disk.contains_key(&ix.packs[l.pack as usize]) => {
                bad.insert(
                    *id,
                    format!("missing: pack {} does not exist", ix.packs[l.pack as usize]),
                );
            }
            _ => {}
        }
    }
    let missing = bad.len() as u64;

    let mut checked = 0u64;
    let mut bytes = 0u64;
    let mut sampled = 0u64;
    let full = o.read_data && o.sample_percent.is_none_or(|p| p >= 100);
    let res: Result<()> = (|| {
        if !o.read_data {
            return Ok(());
        }
        prog.phase = "data".into();
        let mut by_pack: BTreeMap<u32, Vec<([u8; 32], crate::repo::Loc)>> = BTreeMap::new();
        for id in &needed {
            if let Some(l) = ix.map.get(id) {
                if !bad.contains_key(id) {
                    by_pack.entry(l.pack).or_default().push((*id, *l));
                }
            }
        }
        if let Some(pc) = o.sample_percent.filter(|p| *p < 100) {
            let keys: Vec<u32> = by_pack.keys().copied().collect();
            let want = ((keys.len() * pc.max(1) as usize).div_ceil(100)).max(1);
            let mut order: Vec<(u64, u32)> = keys
                .into_iter()
                .map(|k| {
                    let mut b = [0u8; 8];
                    getrandom::fill(&mut b).expect("system random number generator");
                    (u64::from_le_bytes(b), k)
                })
                .collect();
            order.sort();
            let keep: HashSet<u32> = order.into_iter().take(want).map(|(_, k)| k).collect();
            by_pack.retain(|k, _| keep.contains(k));
        }
        sampled = by_pack.len() as u64;
        prog.files_total = by_pack.len() as u64;
        prog.bytes_total = by_pack
            .values()
            .flatten()
            .map(|(_, l)| l.length as u64)
            .sum();
        let mut reader = BlobReader::new(repo);
        let mut tick = Instant::now();
        for (pack, mut blobs) in by_pack {
            let pid = ix.packs[pack as usize].clone();
            prog.current = pid.clone();
            match read_trailer(repo, &pid) {
                Ok(t) => {
                    let tset: HashSet<(&str, u64)> =
                        t.iter().map(|b| (b.id.as_str(), b.offset)).collect();
                    let hexes: Vec<(String, u64)> =
                        blobs.iter().map(|(id, l)| (hex(id), l.offset)).collect();
                    if hexes
                        .iter()
                        .any(|(h, off)| !tset.contains(&(h.as_str(), *off)))
                    {
                        rep.problem(
                            "pack_trailer_mismatch",
                            &pid,
                            "the pack trailer does not list all blobs of the index",
                        );
                    }
                }
                Err(Error::Destination(m)) => return Err(Error::Destination(m)),
                Err(e) => rep.problem("pack_trailer_damaged", &pid, e.to_string()),
            }
            blobs.sort_by_key(|(_, l)| l.offset);
            for (id, l) in blobs {
                if env.cancel.load(Ordering::Relaxed) {
                    return Err(Error::Cancelled);
                }
                match reader.read(&ix, &id) {
                    Ok(_) => {}
                    Err(Error::Destination(m)) => return Err(Error::Destination(m)),
                    Err(e) => {
                        bad.insert(id, e.to_string());
                    }
                }
                checked += 1;
                bytes += l.length as u64;
                prog.bytes_done += l.length as u64;
                if tick.elapsed().as_millis() >= 100 {
                    tick = Instant::now();
                    prog.elapsed_ms = started.elapsed().as_millis() as i64;
                    (env.progress)(&prog);
                }
            }
            prog.files_done += 1;
        }
        Ok(())
    })();

    let mut affected = 0u64;
    for (id, s) in &snaps {
        let mut n = 0;
        for e in s.entries.iter().filter(|e| e.kind == Kind::File) {
            let hit = e
                .chunks
                .iter()
                .filter_map(|c| parse_id(c))
                .find(|c| bad.contains_key(c));
            if let Some(c) = hit {
                n += 1;
                affected += 1;
                rep.problem(
                    "file_damaged",
                    &format!("{}:{}", &id[..8], e.path),
                    format!("chunk {} {}", hex(&c[..8]), bad[&c]),
                );
            }
        }
        if n > 0 {
            damaged
                .entry(id.clone())
                .or_insert_with(|| format!("{n} files have damaged or missing data"));
        }
    }
    for (id, why) in &damaged {
        rep.problem("snapshot_damaged", id, why.clone());
    }
    let mut chunk_list: Vec<_> = bad.iter().collect();
    chunk_list.sort_by_key(|(k, _)| **k);
    for (id, why) in chunk_list {
        rep.problem(
            if why.starts_with("missing") {
                "chunk_missing"
            } else {
                "chunk_damaged"
            },
            &hex(id),
            why.clone(),
        );
    }

    let mut marked = 0u64;
    match &res {
        Ok(()) => {
            for id in &ids {
                if damaged.contains_key(id) {
                    repo.unmark_verified(id);
                } else if full && repo.mark_verified(id, &rep.id).is_ok() {
                    marked += 1;
                }
            }
            let hard = rep
                .problems
                .iter()
                .any(|p| !matches!(p.kind.as_str(), "unindexed_pack" | "temporary_file"));
            rep.outcome = if hard {
                Outcome::Damaged
            } else if rep.problems_total > 0 {
                Outcome::Warnings
            } else {
                Outcome::Completed
            };
        }
        Err(e) => rep.fail(e),
    }
    rep.stat("snapshots", ids.len() as u64, "count");
    rep.stat("snapshots_damaged", damaged.len() as u64, "count");
    rep.stat("packs", on_disk.len() as u64, "count");
    rep.stat("chunks", needed.len() as u64, "count");
    rep.stat("chunks_checked", checked, "count");
    rep.stat("bytes_checked", bytes, "bytes");
    rep.stat(
        "chunks_damaged",
        bad.len() as u64 - missing.min(bad.len() as u64),
        "count",
    );
    rep.stat("chunks_missing", missing, "count");
    rep.stat("files_affected", affected, "count");
    rep.stat("snapshots_verified", marked, "count");
    if !full && o.read_data {
        rep.stat("packs_sampled", sampled, "count");
    }
    rep.details = serde_json::json!({ "read_data": o.read_data, "sample_percent": o.sample_percent, "snapshots": ids, "damaged_snapshots": damaged });
    rep.finish();
    prog.done = true;
    prog.phase = "done".into();
    prog.elapsed_ms = started.elapsed().as_millis() as i64;
    (env.progress)(&prog);
    Ok(rep)
}
