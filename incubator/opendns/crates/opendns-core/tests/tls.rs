mod common;

use common::*;
use hickory_proto::op::ResponseCode;
use hickory_proto::rr::RecordType;
use opendns_core::config::{self, Config, Upstream, UpstreamKind};
use opendns_core::server::{Options, ServerHandle};
use opendns_core::tls::Roots;
use std::sync::atomic::Ordering;

fn start(dir: &std::path::Path, ups: Vec<Upstream>, roots: Roots) -> ServerHandle {
    let mut c = Config::default();
    c.listen.port = 0;
    c.upstreams = ups;
    c.limits.upstream_timeout_ms = 3000;
    config::save(dir, &c, None).unwrap();
    ServerHandle::start(
        dir,
        Options {
            roots,
            ..Options::default()
        },
    )
    .unwrap()
}

fn dot(addr: std::net::SocketAddr, name: &str) -> Upstream {
    Upstream {
        id: "dot".into(),
        name: "Test DoT".into(),
        kind: UpstreamKind::Tls,
        address: addr.to_string(),
        server_name: name.into(),
        ..Upstream::default()
    }
}

#[test]
fn dns_over_tls_upstream_with_test_ca() {
    let p = pki(&["dot.test"]);
    let srv = dot_server(&p);
    let d = tempfile::tempdir().unwrap();
    let h = start(
        d.path(),
        vec![dot(srv.addr, "dot.test")],
        Roots::only(vec![p.ca.clone()]),
    );
    for n in ["a.test", "b.test", "c.test"] {
        let m = udp(h.udp_addr, n, RecordType::A);
        assert_eq!(ips(&m), vec!["192.0.2.1"], "{n}");
    }
    assert_eq!(srv.count.load(Ordering::SeqCst), 3);
    let v = h.engine.upstream_views();
    assert_eq!(v[0].ok, 3);
    assert_eq!(v[0].fail, 0);
}

#[test]
fn dns_over_tls_rejects_an_untrusted_certificate() {
    let p = pki(&["dot.test"]);
    let other = pki(&["dot.test"]);
    let srv = dot_server(&p);
    let d = tempfile::tempdir().unwrap();
    let h = start(
        d.path(),
        vec![dot(srv.addr, "dot.test")],
        Roots::only(vec![other.ca.clone()]),
    );
    let m = udp(h.udp_addr, "a.test", RecordType::A);
    assert_eq!(m.metadata.response_code, ResponseCode::ServFail);
    assert_eq!(
        srv.count.load(Ordering::SeqCst),
        0,
        "no query was sent over an unverified connection"
    );
    let e = h.engine.upstream_views()[0].last_error.clone().unwrap();
    assert!(
        e.contains("TLS") && e.to_lowercase().contains("certificate"),
        "{e}"
    );
}

#[test]
fn dns_over_tls_rejects_a_wrong_server_name() {
    let p = pki(&["dot.test"]);
    let srv = dot_server(&p);
    let d = tempfile::tempdir().unwrap();
    let h = start(
        d.path(),
        vec![dot(srv.addr, "other.test")],
        Roots::only(vec![p.ca.clone()]),
    );
    let m = udp(h.udp_addr, "a.test", RecordType::A);
    assert_eq!(m.metadata.response_code, ResponseCode::ServFail);
    assert_eq!(srv.count.load(Ordering::SeqCst), 0);
}

#[test]
fn dns_over_https_upstream_with_test_ca_and_bootstrap_address() {
    let p = pki(&["doh.test"]);
    let srv = https_server(&p);
    let d = tempfile::tempdir().unwrap();
    let up = Upstream {
        id: "doh".into(),
        name: "Test DoH".into(),
        kind: UpstreamKind::Https,
        url: format!("https://doh.test:{}/dns-query", srv.addr.port()),
        bootstrap: "127.0.0.1".into(),
        ..Upstream::default()
    };
    let h = start(d.path(), vec![up.clone()], Roots::only(vec![p.ca.clone()]));
    let m = udp(h.udp_addr, "a.test", RecordType::AAAA);
    assert_eq!(
        ips(&m),
        vec!["2001:db8::1"],
        "{:?}",
        h.engine.upstream_views()[0].last_error
    );
    let m = udp(h.udp_addr, "nx.test", RecordType::A);
    assert_eq!(m.metadata.response_code, ResponseCode::NXDomain);
    assert_eq!(srv.count.load(Ordering::SeqCst), 2);
    drop(h);

    let d2 = tempfile::tempdir().unwrap();
    let untrusted = pki(&["doh.test"]);
    let h = start(d2.path(), vec![up], Roots::only(vec![untrusted.ca.clone()]));
    let m = udp(h.udp_addr, "b.test", RecordType::A);
    assert_eq!(m.metadata.response_code, ResponseCode::ServFail);
    assert_eq!(srv.count.load(Ordering::SeqCst), 2);
}

#[test]
fn falls_back_to_the_next_upstream() {
    let p = pki(&["dot.test"]);
    let srv = dot_server(&p);
    let d = tempfile::tempdir().unwrap();
    let dead = Upstream {
        id: "dead".into(),
        name: "Dead".into(),
        kind: UpstreamKind::Tcp,
        address: "127.0.0.1:9".into(),
        ..Upstream::default()
    };
    let h = start(
        d.path(),
        vec![dead, dot(srv.addr, "dot.test")],
        Roots::only(vec![p.ca.clone()]),
    );
    assert_eq!(
        ips(&udp(h.udp_addr, "a.test", RecordType::A)),
        vec!["192.0.2.1"]
    );
    let v = h.engine.upstream_views();
    assert!(v[0].fail >= 1);
    assert_eq!(v[1].ok, 1);
}
