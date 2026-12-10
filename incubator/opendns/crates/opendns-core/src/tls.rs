use rustls::pki_types::CertificateDer;
use rustls::{ClientConfig, RootCertStore};
use std::sync::{Arc, OnceLock};

#[derive(Debug, Clone, Default)]
pub struct Roots {
    pub extra: Vec<CertificateDer<'static>>,
    pub system: bool,
}

impl Roots {
    pub fn system() -> Roots {
        Roots {
            extra: Vec::new(),
            system: true,
        }
    }
    pub fn only(extra: Vec<CertificateDer<'static>>) -> Roots {
        Roots {
            extra,
            system: false,
        }
    }
}

fn system_store() -> &'static (RootCertStore, &'static str) {
    static S: OnceLock<(RootCertStore, &'static str)> = OnceLock::new();
    S.get_or_init(|| {
        let mut store = RootCertStore::empty();
        let native = rustls_native_certs::load_native_certs();
        let (added, _) = store.add_parsable_certificates(native.certs);
        if added > 0 {
            (store, "system")
        } else {
            let mut s = RootCertStore::empty();
            s.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
            (s, "webpki-roots")
        }
    })
}

pub fn root_source() -> &'static str {
    system_store().1
}

#[allow(deprecated)]
pub fn provider() -> Arc<rustls::crypto::CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

pub fn client_config(roots: &Roots, alpn: &[&[u8]]) -> Arc<ClientConfig> {
    let mut store = if roots.system {
        system_store().0.clone()
    } else {
        RootCertStore::empty()
    };
    for c in &roots.extra {
        let _ = store.add(c.clone());
    }
    let mut cfg = ClientConfig::builder_with_provider(provider())
        .with_safe_default_protocol_versions()
        .expect("ring supports the default protocol versions")
        .with_root_certificates(store)
        .with_no_client_auth();
    cfg.alpn_protocols = alpn.iter().map(|a| a.to_vec()).collect();
    Arc::new(cfg)
}
