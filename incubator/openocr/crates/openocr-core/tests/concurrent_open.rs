#[test]
fn parallel_first_opens_of_a_new_database_do_not_fail_with_database_locked() {
    let mut errs = vec![];
    for round in 0..200 {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path().to_path_buf();
        let hs: Vec<_> = (0..4)
            .map(|_| {
                let d = d.clone();
                std::thread::spawn(move || {
                    openocr_core::store::Store::open(&d.join("openocr.sqlite"))
                        .map(|_| ())
                        .map_err(|e| format!("{e:?}"))
                })
            })
            .collect();
        for h in hs {
            if let Err(e) = h.join().unwrap() {
                errs.push(format!("round {round}: {e}"));
            }
        }
    }
    assert!(
        errs.is_empty(),
        "{} errors, first: {:?}",
        errs.len(),
        errs.first()
    );
}
