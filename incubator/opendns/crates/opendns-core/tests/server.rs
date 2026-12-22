mod common;

use common::*;
use hickory_proto::op::ResponseCode;
use hickory_proto::rr::{RData, RecordType};
use opendns_core::config::{
    self, BlockMode, Category, Config, FilterList, Group, GroupPolicy, ListKind, LocalRecord,
    LogMode, RecordType as RT,
};
use opendns_core::db;
use opendns_core::engine::{cached_names_query, Engine, Proto};
use opendns_core::filter::{list_file, Filters};
use opendns_core::pause;
use opendns_core::server::{key_path, Options, ServerHandle};
use opendns_core::tls::Roots;
use std::net::{IpAddr, SocketAddr};
use std::sync::atomic::Ordering;
use std::time::Duration;

fn opts() -> Options {
    Options {
        roots: Roots::only(Vec::new()),
        watch_interval_ms: Some(100),
        ..Options::default()
    }
}

fn start(dir: &std::path::Path, c: &Config) -> ServerHandle {
    config::save(dir, c, None).unwrap();
    ServerHandle::start(dir, opts()).unwrap()
}

fn add_list(
    dir: &std::path::Path,
    c: &mut Config,
    id: &str,
    cat: Category,
    kind: ListKind,
    text: &str,
) {
    std::fs::create_dir_all(dir.join("lists")).unwrap();
    std::fs::write(list_file(dir, id), text).unwrap();
    c.lists.push(FilterList {
        id: id.into(),
        name: id.into(),
        kind,
        category: cat,
        url: format!("https://lists.invalid/{id}.txt"),
        ..FilterList::default()
    });
}

#[test]
fn resolves_over_udp_and_tcp_and_caches() {
    let up = fake_upstream();
    let d = tempfile::tempdir().unwrap();
    let h = start(d.path(), &config_with(up.addr));
    let m = udp(h.udp_addr, "a.test", RecordType::A);
    assert_eq!(m.metadata.response_code, ResponseCode::NoError);
    assert!(m.metadata.recursion_available);
    assert_eq!(ips(&m), vec!["192.0.2.1"]);
    assert_eq!(up.count.load(Ordering::SeqCst), 1);
    let m2 = udp(h.udp_addr, "A.TEST", RecordType::A);
    assert_eq!(ips(&m2), vec!["192.0.2.1"]);
    assert_eq!(
        up.count.load(Ordering::SeqCst),
        1,
        "second answer comes from the cache"
    );
    assert!(m2.answers[0].ttl <= 300);
    let t = tcp(
        h.tcp_addr.unwrap(),
        &query_msg("a.test", RecordType::AAAA, None),
    );
    assert_eq!(ips(&t), vec!["2001:db8::1"]);
    let s = h.engine.counters.view();
    assert_eq!((s.forwarded, s.cached), (2, 1));
}

#[test]
fn client_outside_the_allowlist_is_refused_on_the_socket() {
    let up = fake_upstream();
    let d = tempfile::tempdir().unwrap();
    let mut c = config_with(up.addr);
    c.exposure.allowed_clients = vec!["127.0.0.1/32".into()];
    let h = start(d.path(), &c);
    let q = query_msg("a.test", RecordType::A, Some(1232));
    let other = IpAddr::from([127, 0, 0, 2]);
    let r = udp_from(other, h.udp_addr, &q, Duration::from_secs(5))
        .expect("REFUSED answer from 127.0.0.2");
    assert_eq!(r.metadata.response_code, ResponseCode::Refused);
    assert!(r.answers.is_empty() && r.authorities.is_empty() && r.additionals.is_empty());
    let req_len = q.to_vec().unwrap().len();
    assert!(r.to_vec().unwrap().len() <= req_len, "no amplification");
    assert_eq!(
        up.count.load(Ordering::SeqCst),
        0,
        "nothing was forwarded for the refused client"
    );
    let ok = udp_from(
        IpAddr::from([127, 0, 0, 1]),
        h.udp_addr,
        &q,
        Duration::from_secs(5),
    )
    .unwrap();
    assert_eq!(ips(&ok), vec!["192.0.2.1"]);
    assert_eq!(h.engine.counters.view().refused, 1);
}

#[test]
fn public_source_is_refused_by_the_engine() {
    let up = fake_upstream();
    let mut c = config_with(up.addr);
    c.exposure.allowed_clients = vec!["192.168.1.0/24".into(), "127.0.0.0/8".into()];
    let e = Engine::new(
        c,
        std::sync::Arc::new(Filters::default()),
        Roots::only(Vec::new()),
        None,
    );
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let q = query_msg("a.test", RecordType::A, None).to_vec().unwrap();
    for src in ["8.8.8.8", "203.0.113.9", "192.168.2.1", "2001:db8::5"] {
        let r = rt
            .block_on(e.handle(&q, src.parse().unwrap(), Proto::Udp))
            .unwrap();
        let m = hickory_proto::op::Message::from_vec(&r).unwrap();
        assert_eq!(m.metadata.response_code, ResponseCode::Refused, "{src}");
        assert!(m.answers.is_empty());
    }
    assert_eq!(up.count.load(Ordering::SeqCst), 0);
    let r = rt
        .block_on(e.handle(&q, "192.168.1.20".parse().unwrap(), Proto::Udp))
        .unwrap();
    assert_eq!(
        ips(&hickory_proto::op::Message::from_vec(&r).unwrap()),
        vec!["192.0.2.1"]
    );
}

#[test]
fn public_bind_needs_the_confirmation_flag() {
    let d = tempfile::tempdir().unwrap();
    for addr in ["0.0.0.0", "::", "203.0.113.10"] {
        let mut c = Config::default();
        c.listen.address = addr.into();
        c.listen.port = 0;
        c.exposure.allowed_clients = vec!["192.168.1.0/24".into()];
        let e = ServerHandle::start_with(d.path(), c.clone(), opts())
            .err()
            .expect("refused");
        assert_eq!(e.code, "public_bind", "{addr}");
        assert_eq!(
            config::save(d.path(), &c, None).unwrap_err().code,
            "public_bind"
        );
    }
    let mut c = Config::default();
    c.exposure.allowed_clients = vec!["0.0.0.0/0".into()];
    let e = ServerHandle::start_with(
        d.path(),
        c,
        Options {
            confirm_public: true,
            ..opts()
        },
    )
    .err()
    .unwrap();
    assert_eq!(e.code, "open_resolver");
}

#[test]
fn blocklists_allowlists_and_block_modes() {
    let up = fake_upstream();
    let d = tempfile::tempdir().unwrap();
    let mut c = config_with(up.addr);
    add_list(
        d.path(),
        &mut c,
        "ads",
        Category::Ads,
        ListKind::Block,
        "# SYNTHETIC\n0.0.0.0 ads.test\n||adnet.test^\n",
    );
    add_list(
        d.path(),
        &mut c,
        "ok",
        Category::Other,
        ListKind::Allow,
        "good.adnet.test\n",
    );
    c.rules.allow.push("fine.adnet.test".into());
    c.rules.block.push("mine.test".into());
    let h = start(d.path(), &c);
    let m = udp(h.udp_addr, "ads.test", RecordType::A);
    assert_eq!(ips(&m), vec!["0.0.0.0"]);
    let m = udp(h.udp_addr, "x.adnet.test", RecordType::AAAA);
    assert_eq!(ips(&m), vec!["::"]);
    let m = udp(h.udp_addr, "x.adnet.test", RecordType::TXT);
    assert!(m.answers.is_empty() && m.metadata.response_code == ResponseCode::NoError);
    assert_eq!(
        ips(&udp(h.udp_addr, "good.adnet.test", RecordType::A)),
        vec!["192.0.2.1"]
    );
    assert_eq!(
        ips(&udp(h.udp_addr, "fine.adnet.test", RecordType::A)),
        vec!["192.0.2.1"]
    );
    assert_eq!(
        ips(&udp(h.udp_addr, "sub.mine.test", RecordType::A)),
        vec!["0.0.0.0"]
    );
    assert_eq!(
        ips(&udp(h.udp_addr, "sub.ads.test", RecordType::A)),
        vec!["192.0.2.1"],
        "hosts entries are exact"
    );
    let forwarded = up.names.lock().unwrap().clone();
    assert!(
        !forwarded
            .iter()
            .any(|n| n == "ads.test" || n == "x.adnet.test" || n == "sub.mine.test"),
        "{forwarded:?}"
    );

    let mut c2 = config::load(d.path()).unwrap();
    c2.blocking.mode = BlockMode::Nxdomain;
    config::save(d.path(), &c2, Some(c2.revision)).unwrap();
    wait_until("reload", Duration::from_secs(5), || {
        udp(h.udp_addr, "ads.test", RecordType::A)
            .metadata
            .response_code
            == ResponseCode::NXDomain
    });
}

#[test]
fn local_records_cname_chains_and_ptr() {
    let up = fake_upstream();
    let d = tempfile::tempdir().unwrap();
    let mut c = config_with(up.addr);
    let rec = |n: &str, t: RT, v: &str| LocalRecord {
        name: n.into(),
        rtype: t,
        value: v.into(),
        ttl: 120,
    };
    c.records = vec![
        rec("nas.home.arpa", RT::A, "192.168.1.5"),
        rec("nas.home.arpa", RT::AAAA, "fd00::5"),
        rec("files.home.arpa", RT::CNAME, "nas.home.arpa"),
        rec("web.home.arpa", RT::CNAME, "outside.test"),
    ];
    let h = start(d.path(), &c);
    let m = udp(h.udp_addr, "nas.home.arpa", RecordType::A);
    assert!(m.metadata.authoritative);
    assert_eq!(ips(&m), vec!["192.168.1.5"]);
    assert_eq!(
        ips(&udp(h.udp_addr, "nas.home.arpa", RecordType::AAAA)),
        vec!["fd00::5"]
    );
    let m = udp(h.udp_addr, "nas.home.arpa", RecordType::MX);
    assert!(m.answers.is_empty() && m.metadata.response_code == ResponseCode::NoError);
    let m = udp(h.udp_addr, "files.home.arpa", RecordType::A);
    assert!(matches!(m.answers[0].data, RData::CNAME(_)));
    assert_eq!(ips(&m), vec!["192.168.1.5"]);
    let m = udp(h.udp_addr, "web.home.arpa", RecordType::A);
    assert!(matches!(m.answers[0].data, RData::CNAME(_)));
    assert_eq!(ips(&m), vec!["192.0.2.1"]);
    let m = udp(h.udp_addr, "5.1.168.192.in-addr.arpa", RecordType::PTR);
    match &m.answers[0].data {
        RData::PTR(p) => assert_eq!(p.0.to_ascii(), "nas.home.arpa."),
        x => panic!("{x:?}"),
    }
    assert_eq!(up.names.lock().unwrap().clone(), vec!["outside.test"]);
}

#[test]
fn per_client_group_policies() {
    let up = fake_upstream();
    let d = tempfile::tempdir().unwrap();
    let mut c = config_with(up.addr);
    add_list(
        d.path(),
        &mut c,
        "ads",
        Category::Ads,
        ListKind::Block,
        "ads.test\n",
    );
    add_list(
        d.path(),
        &mut c,
        "trk",
        Category::Tracking,
        ListKind::Block,
        "metrics.test\n",
    );
    c.default_group = GroupPolicy {
        blocking: false,
        categories: vec![],
    };
    c.groups.push(Group {
        id: "kids".into(),
        name: "Kids".into(),
        clients: vec!["127.0.0.2/32".into()],
        policy: GroupPolicy {
            blocking: true,
            categories: vec![Category::Ads],
        },
    });
    let h = start(d.path(), &c);
    let ask = |src: [u8; 4], n: &str| {
        let q = query_msg(n, RecordType::A, Some(1232));
        ips(&udp_from(IpAddr::from(src), h.udp_addr, &q, Duration::from_secs(5)).unwrap())
    };
    assert_eq!(ask([127, 0, 0, 1], "ads.test"), vec!["192.0.2.1"]);
    assert_eq!(ask([127, 0, 0, 2], "ads.test"), vec!["0.0.0.0"]);
    assert_eq!(
        ask([127, 0, 0, 2], "metrics.test"),
        vec!["192.0.2.1"],
        "tracking not chosen for this group"
    );
}

#[test]
fn cname_cloaked_trackers_are_blocked() {
    let up = fake_upstream();
    let d = tempfile::tempdir().unwrap();
    let mut c = config_with(up.addr);
    add_list(
        d.path(),
        &mut c,
        "trk",
        Category::Tracking,
        ListKind::Block,
        "||metrics.test^\n",
    );
    let h = start(d.path(), &c);
    let m = udp(h.udp_addr, "cname-cloak.test", RecordType::A);
    assert_eq!(ips(&m), vec!["0.0.0.0"]);
    let mut c2 = config::load(d.path()).unwrap();
    c2.blocking.cname_inspection = false;
    config::save(d.path(), &c2, None).unwrap();
    h.reload_now().unwrap();
    assert_eq!(
        ips(&udp(h.udp_addr, "cname-cloak.test", RecordType::A)),
        vec!["192.0.2.99"]
    );
}

#[test]
fn large_answers_are_truncated_over_udp_and_any_is_minimal() {
    let up = fake_upstream();
    let d = tempfile::tempdir().unwrap();
    let h = start(d.path(), &config_with(up.addr));
    let q = query_msg("big.test", RecordType::TXT, None);
    let m = udp_from(
        IpAddr::from([127, 0, 0, 1]),
        h.udp_addr,
        &q,
        Duration::from_secs(5),
    )
    .unwrap();
    assert!(m.metadata.truncation);
    assert!(m.answers.is_empty());
    assert!(m.to_vec().unwrap().len() <= 512);
    let q = query_msg("big.test", RecordType::TXT, Some(4096));
    let m = udp_from(
        IpAddr::from([127, 0, 0, 1]),
        h.udp_addr,
        &q,
        Duration::from_secs(5),
    )
    .unwrap();
    assert!(
        m.metadata.truncation,
        "1232 byte server limit applies even if the client offers 4096"
    );
    let m = tcp(
        h.tcp_addr.unwrap(),
        &query_msg("big.test", RecordType::TXT, None),
    );
    assert!(!m.metadata.truncation);
    assert_eq!(m.answers.len(), 40);
    let m = udp(h.udp_addr, "a.test", RecordType::ANY);
    assert_eq!(m.answers.len(), 1);
    assert!(
        matches!(&m.answers[0].data, RData::HINFO(x) if x.cpu == b"RFC8482".to_vec().into_boxed_slice())
    );
    assert!(h.engine.counters.view().truncated >= 2);
}

#[test]
fn negative_answers_are_cached() {
    let up = fake_upstream();
    let d = tempfile::tempdir().unwrap();
    let h = start(d.path(), &config_with(up.addr));
    for _ in 0..3 {
        let m = udp(h.udp_addr, "nx.test", RecordType::A);
        assert_eq!(m.metadata.response_code, ResponseCode::NXDomain);
    }
    assert_eq!(up.count.load(Ordering::SeqCst), 1);
}

#[test]
fn per_client_rate_limit_drops_excess() {
    let up = fake_upstream();
    let d = tempfile::tempdir().unwrap();
    let mut c = config_with(up.addr);
    c.limits.rate_qps = 1;
    c.limits.rate_burst = 3;
    let h = start(d.path(), &c);
    let mut answered = 0;
    for i in 0..10 {
        let q = query_msg(&format!("r{i}.test"), RecordType::A, None);
        if udp_from(
            IpAddr::from([127, 0, 0, 1]),
            h.udp_addr,
            &q,
            Duration::from_millis(300),
        )
        .is_some()
        {
            answered += 1;
        }
    }
    assert!((3..=5).contains(&answered), "answered {answered}");
    assert!(h.engine.counters.view().rate_limited >= 5);
}

#[test]
fn upstream_failure_gives_servfail() {
    let d = tempfile::tempdir().unwrap();
    let mut c = config_with("127.0.0.1:9".parse().unwrap());
    c.limits.upstream_timeout_ms = 300;
    let h = start(d.path(), &c);
    let m = udp(h.udp_addr, "a.test", RecordType::A);
    assert_eq!(m.metadata.response_code, ResponseCode::ServFail);
    let v = h.engine.upstream_views();
    assert!(v[0].fail >= 1 && v[0].last_error.is_some());
}

#[test]
fn query_log_is_anonymised_and_off_mode_logs_nothing() {
    let up = fake_upstream();
    let d = tempfile::tempdir().unwrap();
    let mut c = config_with(up.addr);
    c.rules.block.push("blocked.test".into());
    let h = start(d.path(), &c);
    udp(h.udp_addr, "a.test", RecordType::A);
    udp(h.udp_addr, "blocked.test", RecordType::A);
    let conn = db::open(d.path()).unwrap();
    wait_until("log rows", Duration::from_secs(5), || {
        db::log_count(&conn).unwrap() == 2
    });
    let rows = db::query_log(&conn, &db::LogFilter::default()).unwrap();
    assert!(rows
        .iter()
        .all(|r| r.client.as_deref() == Some("127.0.0.0/24")));
    assert_eq!(rows[0].outcome, "blocked");
    assert_eq!(rows[0].list.as_deref(), Some("custom"));
    assert_eq!(rows[1].outcome, "forwarded");
    assert_eq!(rows[1].upstream.as_deref(), Some("fake"));
    let s = db::stats(&conn, 1, opendns_core::now_ms(), 10).unwrap();
    assert_eq!(s.hours[0].total, 2);
    assert_eq!(s.hours[0].blocked, 1);

    let mut c2 = config::load(d.path()).unwrap();
    c2.privacy.log_mode = LogMode::Off;
    config::save(d.path(), &c2, None).unwrap();
    h.reload_now().unwrap();
    udp(h.udp_addr, "b.test", RecordType::A);
    wait_until("stats", Duration::from_secs(5), || {
        db::stats(&conn, 1, opendns_core::now_ms(), 10)
            .unwrap()
            .hours[0]
            .total
            == 3
    });
    assert_eq!(
        db::log_count(&conn).unwrap(),
        2,
        "no row while logging is off"
    );
}

#[test]
fn malformed_and_non_query_packets() {
    let up = fake_upstream();
    let d = tempfile::tempdir().unwrap();
    let h = start(d.path(), &config_with(up.addr));
    let s = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    s.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
    let garbage = [
        0xab, 0xcd, 0x01, 0x00, 0x00, 0x01, 0, 0, 0, 0, 0, 0, 0xff, 0xff,
    ];
    s.send_to(&garbage, h.udp_addr).unwrap();
    let mut buf = [0u8; 512];
    let (n, _) = s.recv_from(&mut buf).unwrap();
    assert_eq!(&buf[..2], &[0xab, 0xcd]);
    assert_eq!(buf[3] & 0x0f, 1, "FORMERR");
    assert_eq!(n, 12);
    let mut upd = query_msg("a.test", RecordType::A, None);
    upd.metadata.op_code = hickory_proto::op::OpCode::Update;
    let m = udp_from(
        IpAddr::from([127, 0, 0, 1]),
        h.udp_addr,
        &upd,
        Duration::from_secs(3),
    )
    .unwrap();
    assert_eq!(m.metadata.response_code, ResponseCode::NotImp);
    let _ = SocketAddr::from(([127, 0, 0, 1], 0));
}

#[test]
fn pause_applies_at_once_for_its_group_and_ends_by_itself() {
    let up = fake_upstream();
    let d = tempfile::tempdir().unwrap();
    let mut c = config_with(up.addr);
    c.rules.block = vec!["ads.test".into(), "metrics.test".into()];
    c.exposure.allowed_clients = vec!["127.0.0.0/30".into()];
    c.records = vec![LocalRecord {
        name: "nas.home.arpa".into(),
        rtype: RT::A,
        value: "192.168.1.5".into(),
        ttl: 60,
    }];
    c.groups.push(Group {
        id: "kids".into(),
        name: "Kids".into(),
        clients: vec!["127.0.0.2/32".into()],
        policy: GroupPolicy::default(),
    });
    let h = start(d.path(), &c);
    let ask = |last: u8, n: &str| {
        let q = query_msg(n, RecordType::A, Some(1232));
        let src = IpAddr::from([127, 0, 0, last]);
        ips(&udp_from(src, h.udp_addr, &q, Duration::from_secs(5)).unwrap())
    };
    let put = |group: &str, left: i64| {
        let now = opendns_core::now_ms();
        let text = serde_json::json!({ "format": "opendns-pause", "version": 1,
            "pauses": [{ "group": group, "from": now, "until": now + left }] });
        std::fs::write(pause::pause_path(d.path()), text.to_string()).unwrap();
        h.sync_pauses();
    };
    assert_eq!(ask(1, "ads.test"), ["0.0.0.0"]);
    put("kids", 60_000);
    assert_eq!(ask(1, "ads.test"), ["0.0.0.0"]);
    assert_eq!(ask(2, "ads.test"), ["192.0.2.1"]);
    assert_eq!(
        ask(1, "ads.test"),
        ["0.0.0.0"],
        "an answer cached during a pause is not served to a filtered group"
    );
    put(pause::ALL, 3_000);
    assert_eq!(ask(1, "ads.test"), ["192.0.2.1"]);
    assert_eq!(ask(1, "cname-cloak.test"), ["192.0.2.99"]);
    assert_eq!(ask(1, "nas.home.arpa"), ["192.168.1.5"]);
    let outside = udp_from(
        IpAddr::from([127, 0, 0, 9]),
        h.udp_addr,
        &query_msg("ads.test", RecordType::A, None),
        Duration::from_secs(5),
    )
    .unwrap();
    assert_eq!(outside.metadata.response_code, ResponseCode::Refused);
    std::thread::sleep(Duration::from_millis(3_100));
    assert_eq!(ask(1, "ads.test"), ["0.0.0.0"]);
    assert_eq!(ask(1, "cname-cloak.test"), ["0.0.0.0"]);
    wait_until("ended pause removed", Duration::from_secs(5), || {
        !pause::pause_path(d.path()).exists()
    });
}

#[test]
fn rate_limit_and_ranges_hold_during_a_pause() {
    let up = fake_upstream();
    let d = tempfile::tempdir().unwrap();
    let mut c = config_with(up.addr);
    c.limits.rate_qps = 1;
    c.limits.rate_burst = 3;
    config::save(d.path(), &c, None).unwrap();
    pause::start(d.path(), pause::ALL, "5m", opendns_core::now_ms()).unwrap();
    let h = ServerHandle::start(d.path(), opts()).unwrap();
    let q = query_msg("a.test", RecordType::A, None);
    let local = IpAddr::from([127, 0, 0, 1]);
    let answers = (0..6)
        .filter(|_| udp_from(local, h.udp_addr, &q, Duration::from_millis(200)).is_some())
        .count();
    assert!((3..=5).contains(&answers), "{answers}");
    let mut bad = c.clone();
    bad.exposure.allowed_clients = vec!["0.0.0.0/0".into()];
    assert_eq!(
        config::save(d.path(), &bad, None).unwrap_err().code,
        "open_resolver"
    );
}

#[test]
fn allow_rule_wins_over_a_blocked_cname_target() {
    let up = fake_upstream();
    let d = tempfile::tempdir().unwrap();
    let mut c = config_with(up.addr);
    c.rules.block = vec!["metrics.test".into(), "cloak.test".into()];
    let h = start(d.path(), &c);
    let ask = || ips(&udp(h.udp_addr, "cname-cloak.test", RecordType::A));
    assert_eq!(ask(), ["0.0.0.0"]);
    c.rules.allow = vec!["cname-cloak.test".into()];
    config::save(d.path(), &c, None).unwrap();
    h.reload_now().unwrap();
    assert_eq!(ask(), ["192.0.2.99"]);
}

#[test]
fn cached_names_need_the_key_and_are_never_logged() {
    let up = fake_upstream();
    let d = tempfile::tempdir().unwrap();
    config::save(d.path(), &config_with(up.addr), None).unwrap();
    let o = Options {
        status_file: true,
        ..opts()
    };
    let h = ServerHandle::start(d.path(), o).unwrap();
    udp(h.udp_addr, "cname-cloak.test", RecordType::A);
    let path = key_path(d.path());
    let key = std::fs::read(&path).unwrap();
    assert_eq!(key.len(), 32);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }
    let ask = |name: &str, key: &[u8]| {
        let q = cached_names_query(name, key).unwrap();
        let local = IpAddr::from([127, 0, 0, 1]);
        udp_from(local, h.udp_addr, &q, Duration::from_secs(5)).unwrap()
    };
    let m = ask("cname-cloak.test", &key);
    assert_eq!(m.metadata.response_code, ResponseCode::NoError);
    assert_eq!(m.answers.len(), 1);
    assert!(matches!(m.answers[0].data, RData::CNAME(_)));
    let m = ask("other.test", &key);
    assert_eq!(m.metadata.response_code, ResponseCode::NXDomain);
    assert_eq!(h.engine.counters.view().total, 1);
    let mut wrong = key.clone();
    wrong[31] ^= 1;
    for k in [&wrong[..], &key[..31], &[]] {
        let m = ask("cname-cloak.test", k);
        assert_eq!(m.metadata.response_code, ResponseCode::Refused);
        assert!(m.answers.is_empty());
    }
    assert_eq!(up.count.load(Ordering::SeqCst), 1);
    h.stop();
    assert!(!path.exists());
}
