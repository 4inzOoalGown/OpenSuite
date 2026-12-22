mod common;

use common::*;
use hickory_proto::rr::RecordType;
use opendns_core::config::{self, Category, Config, FilterList, ListKind, ListSource};
use opendns_core::db;
use opendns_core::filter::list_file;
use opendns_core::server::{Options, ServerHandle};
use opendns_core::tls::Roots;
use opendns_core::updater::update_all;
use std::time::Duration;

const LIST_V1: &str = "# SYNTHETIC TEST LIST\n0.0.0.0 ads.test\n0.0.0.0 banner.test\n";
const LIST_V2: &str = "# SYNTHETIC TEST LIST v2\n||ads.test^\n||popup.test^\n||third.test^\n";

fn list(id: &str, url: String) -> FilterList {
    FilterList {
        id: id.into(),
        name: id.into(),
        kind: ListKind::Block,
        category: Category::Ads,
        source: ListSource::Url,
        url,
        ..FilterList::default()
    }
}

fn run(
    dir: &std::path::Path,
    c: &Config,
    roots: &Roots,
    only: Option<&str>,
) -> Vec<opendns_core::updater::UpdateResult> {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    rt.block_on(update_all(dir, c, roots, only))
}

#[test]
fn download_validate_conditional_and_keep_last_good() {
    let p = pki(&["lists.test", "127.0.0.1"]);
    let srv = https_server(&p);
    let roots = Roots::only(vec![p.ca.clone()]);
    let base = format!("https://127.0.0.1:{}", srv.addr.port());
    srv.routes
        .lock()
        .unwrap()
        .insert("/ads.txt".into(), Route::ok(LIST_V1, Some("\"v1\"")));
    let d = tempfile::tempdir().unwrap();
    let mut c = Config::default();
    c.lists.push(list("ads", format!("{base}/ads.txt")));
    config::save(d.path(), &c, None).unwrap();

    let r = run(d.path(), &c, &roots, None);
    assert_eq!(r[0].outcome, "updated");
    assert_eq!(r[0].entries, Some(2));
    assert_eq!(
        std::fs::read_to_string(list_file(d.path(), "ads")).unwrap(),
        LIST_V1
    );

    let r = run(d.path(), &c, &roots, None);
    assert_eq!(r[0].outcome, "not_modified");
    assert!(srv
        .requests
        .lock()
        .unwrap()
        .last()
        .unwrap()
        .contains("inm=\"v1\""));

    srv.routes.lock().unwrap().insert(
        "/ads.txt".into(),
        Route::ok(
            "<!DOCTYPE html><html><body>maintenance</body></html>",
            Some("\"v2\""),
        ),
    );
    let r = run(d.path(), &c, &roots, None);
    assert_eq!(r[0].outcome, "failed");
    assert_eq!(r[0].error_code.as_deref(), Some("list_format"));
    assert!(r[0].kept_previous);
    assert_eq!(
        std::fs::read_to_string(list_file(d.path(), "ads")).unwrap(),
        LIST_V1,
        "last good list kept"
    );
    let conn = db::open(d.path()).unwrap();
    let st = db::list_state(&conn, "ads").unwrap();
    assert_eq!(st.entries, Some(2));
    assert_eq!(st.error_code.as_deref(), Some("list_format"));

    srv.routes
        .lock()
        .unwrap()
        .insert("/ads.txt".into(), Route::ok(LIST_V2, Some("\"v3\"")));
    let r = run(d.path(), &c, &roots, None);
    assert_eq!(r[0].outcome, "updated");
    assert_eq!(r[0].entries, Some(3));
    let st = db::list_state(&conn, "ads").unwrap();
    assert_eq!(st.etag.as_deref(), Some("\"v3\""));
    assert!(st.error.is_none());
}

#[test]
fn size_limit_status_errors_and_untrusted_server() {
    let p = pki(&["127.0.0.1"]);
    let srv = https_server(&p);
    let roots = Roots::only(vec![p.ca.clone()]);
    let base = format!("https://127.0.0.1:{}", srv.addr.port());
    let big = "ads.test\n".repeat(150_000);
    srv.routes
        .lock()
        .unwrap()
        .insert("/big.txt".into(), Route::ok(&big, None));
    srv.routes.lock().unwrap().insert(
        "/gone.txt".into(),
        Route {
            status: 500,
            headers: vec![],
            body: b"x".to_vec(),
            etag: None,
        },
    );
    srv.routes.lock().unwrap().insert(
        "/redir.txt".into(),
        Route {
            status: 302,
            headers: vec![("location".into(), "http://127.0.0.1:9/plain.txt".into())],
            body: vec![],
            etag: None,
        },
    );
    let d = tempfile::tempdir().unwrap();
    let mut c = Config::default();
    c.updates.max_list_mib = 1;
    c.lists = vec![
        list("big", format!("{base}/big.txt")),
        list("gone", format!("{base}/gone.txt")),
        list("redir", format!("{base}/redir.txt")),
    ];
    let r = run(d.path(), &c, &roots, None);
    assert_eq!(r[0].error_code.as_deref(), Some("list_too_large"));
    assert_eq!(r[1].error_code.as_deref(), Some("http_status"));
    assert_eq!(r[2].outcome, "failed");
    assert!(!list_file(d.path(), "big").exists());

    let other = pki(&["127.0.0.1"]);
    let r = run(d.path(), &c, &Roots::only(vec![other.ca]), Some("gone"));
    assert_eq!(r[0].error_code.as_deref(), Some("download_failed"));
    assert!(
        r[0].error
            .as_deref()
            .unwrap()
            .to_lowercase()
            .contains("certificate"),
        "{:?}",
        r[0].error
    );
}

#[test]
fn local_file_source() {
    let d = tempfile::tempdir().unwrap();
    let src = d.path().join("my-list.txt");
    std::fs::write(&src, "# SYNTHETIC\nlocal-ads.test\n*.wild.test\n").unwrap();
    let mut c = Config::default();
    c.lists.push(FilterList {
        id: "mine".into(),
        name: "Mine".into(),
        source: ListSource::File,
        path: src.display().to_string(),
        ..FilterList::default()
    });
    let r = run(d.path(), &c, &Roots::only(vec![]), None);
    assert_eq!(r[0].outcome, "updated");
    assert_eq!(r[0].entries, Some(2));
}

#[test]
fn running_service_picks_up_updated_lists() {
    let p = pki(&["127.0.0.1"]);
    let srv = https_server(&p);
    let up = fake_upstream();
    let roots = Roots::only(vec![p.ca.clone()]);
    let base = format!("https://127.0.0.1:{}", srv.addr.port());
    srv.routes
        .lock()
        .unwrap()
        .insert("/ads.txt".into(), Route::ok(LIST_V1, None));
    let d = tempfile::tempdir().unwrap();
    let mut c = config_with(up.addr);
    c.lists.push(list("ads", format!("{base}/ads.txt")));
    config::save(d.path(), &c, None).unwrap();
    let h = ServerHandle::start(
        d.path(),
        Options {
            roots: roots.clone(),
            watch_interval_ms: Some(100),
            ..Options::default()
        },
    )
    .unwrap();
    assert_eq!(
        ips(&udp(h.udp_addr, "popup.test", RecordType::A)),
        vec!["192.0.2.1"]
    );
    srv.routes
        .lock()
        .unwrap()
        .insert("/ads.txt".into(), Route::ok(LIST_V2, None));
    assert_eq!(run(d.path(), &c, &roots, None)[0].outcome, "updated");
    wait_until("list reload", Duration::from_secs(5), || {
        ips(&udp(h.udp_addr, "x.popup.test", RecordType::A)) == vec!["0.0.0.0"]
    });
}
