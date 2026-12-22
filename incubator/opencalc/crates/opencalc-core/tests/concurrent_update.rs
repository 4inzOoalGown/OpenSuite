use opencalc_core::project::Store;

#[test]
fn parallel_name_and_notes_updates_both_persist() {
    let dir = tempfile::tempdir().unwrap();
    let store = std::sync::Arc::new(Store::new(dir.path()));
    for round in 0..100 {
        let p = store.create(&format!("Project {round}")).unwrap();
        let (a, b) = (store.clone(), store.clone());
        let (ia, ib) = (p.id.clone(), p.id.clone());
        let name = format!("Renamed {round}");
        let notes = format!("Notes {round}");
        let (n2, t2) = (name.clone(), notes.clone());
        let ha = std::thread::spawn(move || a.update(&ia, Some(&n2), None).unwrap());
        let hb = std::thread::spawn(move || b.update(&ib, None, Some(&t2)).unwrap());
        ha.join().unwrap();
        hb.join().unwrap();
        let got = store.get(&p.id).unwrap();
        assert_eq!(
            (got.name.as_str(), got.notes.as_str()),
            (name.as_str(), notes.as_str()),
            "round {round}: one update was lost"
        );
    }
}
