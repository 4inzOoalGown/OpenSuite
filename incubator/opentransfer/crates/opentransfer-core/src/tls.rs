use crate::identity::{fingerprint_of, Identity};
use crate::{Error, Result};
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{verify_tls12_signature, verify_tls13_signature, CryptoProvider};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::server::danger::{ClientCertVerified, ClientCertVerifier};
use rustls::{CertificateError, DigitallySignedStruct, DistinguishedName, SignatureScheme};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub const ALPN_TRANSFER: &[u8] = b"opentransfer/1";
pub const ALPN_PAIR: &[u8] = b"opentransfer-pair/1";
pub const SERVER_NAME: &str = "opentransfer";
pub const PIN_MIN: usize = 24;

pub trait Trust: Send + Sync + std::fmt::Debug {
    fn allows(&self, fingerprint: &str) -> bool;
    fn refused(&self, fingerprint: &str);
}

#[allow(deprecated)]
fn provider() -> Arc<CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

fn bad(e: CertificateError) -> rustls::Error {
    rustls::Error::InvalidCertificate(e)
}

#[derive(Debug)]
pub struct PinnedServer {
    pinned: String,
    provider: Arc<CryptoProvider>,
    pub seen: Arc<Mutex<Option<String>>>,
}

impl ServerCertVerifier for PinnedServer {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp: &[u8],
        _now: UnixTime,
    ) -> std::result::Result<ServerCertVerified, rustls::Error> {
        let fp = fingerprint_of(end_entity).map_err(|_| bad(CertificateError::BadEncoding))?;
        *self.seen.lock().unwrap_or_else(|e| e.into_inner()) = Some(fp.clone());
        if !intermediates.is_empty() || self.pinned.len() < PIN_MIN || !fp.starts_with(&self.pinned)
        {
            return Err(bad(CertificateError::ApplicationVerificationFailure));
        }
        Ok(ServerCertVerified::assertion())
    }
    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> std::result::Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls12_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }
    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> std::result::Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls13_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }
    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.provider
            .signature_verification_algorithms
            .supported_schemes()
    }
}

#[derive(Debug)]
pub struct PinnedClients {
    trust: Arc<dyn Trust>,
    provider: Arc<CryptoProvider>,
}

impl ClientCertVerifier for PinnedClients {
    fn root_hint_subjects(&self) -> &[DistinguishedName] {
        &[]
    }
    fn verify_client_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        _now: UnixTime,
    ) -> std::result::Result<ClientCertVerified, rustls::Error> {
        let fp = fingerprint_of(end_entity).map_err(|_| bad(CertificateError::BadEncoding))?;
        if !intermediates.is_empty() || !self.trust.allows(&fp) {
            self.trust.refused(&fp);
            return Err(bad(CertificateError::ApplicationVerificationFailure));
        }
        Ok(ClientCertVerified::assertion())
    }
    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> std::result::Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls12_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }
    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> std::result::Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls13_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }
    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.provider
            .signature_verification_algorithms
            .supported_schemes()
    }
}

fn transport() -> Arc<quinn::TransportConfig> {
    let mut t = quinn::TransportConfig::default();
    t.max_idle_timeout(Some(
        quinn::IdleTimeout::try_from(Duration::from_secs(30)).expect("idle timeout"),
    ));
    t.keep_alive_interval(Some(Duration::from_secs(4)));
    t.stream_receive_window(quinn::VarInt::from_u32(16 << 20));
    t.receive_window(quinn::VarInt::from_u32(32 << 20));
    t.send_window(32 << 20);
    t.max_concurrent_bidi_streams(quinn::VarInt::from_u32(4));
    t.max_concurrent_uni_streams(quinn::VarInt::from_u32(4));
    Arc::new(t)
}

fn tls_err(e: impl std::fmt::Display) -> Error {
    Error::new("tls", e.to_string())
}

pub fn server_config(id: &Identity, trust: Arc<dyn Trust>) -> Result<quinn::ServerConfig> {
    let p = provider();
    let mut c = rustls::ServerConfig::builder_with_provider(p.clone())
        .with_protocol_versions(&[&rustls::version::TLS13])
        .map_err(tls_err)?
        .with_client_cert_verifier(Arc::new(PinnedClients { trust, provider: p }))
        .with_single_cert(vec![id.cert.clone()], id.key_der())
        .map_err(tls_err)?;
    c.alpn_protocols = vec![ALPN_TRANSFER.to_vec(), ALPN_PAIR.to_vec()];
    c.send_tls13_tickets = 0;
    c.session_storage = Arc::new(rustls::server::NoServerSessionStorage {});
    let q = quinn::crypto::rustls::QuicServerConfig::try_from(c).map_err(tls_err)?;
    let mut s = quinn::ServerConfig::with_crypto(Arc::new(q));
    s.transport_config(transport());
    Ok(s)
}

pub fn client_config(
    id: &Identity,
    pinned: &str,
    alpn: &[u8],
) -> Result<(quinn::ClientConfig, Arc<Mutex<Option<String>>>)> {
    if pinned.len() < PIN_MIN || !pinned.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(Error::invalid("fingerprint", "fingerprint too short"));
    }
    let p = provider();
    let seen = Arc::new(Mutex::new(None));
    let v = PinnedServer {
        pinned: pinned.to_string(),
        provider: p.clone(),
        seen: seen.clone(),
    };
    let mut c = rustls::ClientConfig::builder_with_provider(p)
        .with_protocol_versions(&[&rustls::version::TLS13])
        .map_err(tls_err)?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(v))
        .with_client_auth_cert(vec![id.cert.clone()], id.key_der())
        .map_err(tls_err)?;
    c.alpn_protocols = vec![alpn.to_vec()];
    c.resumption = rustls::client::Resumption::disabled();
    let q = quinn::crypto::rustls::QuicClientConfig::try_from(c).map_err(tls_err)?;
    let mut cc = quinn::ClientConfig::new(Arc::new(q));
    cc.transport_config(transport());
    Ok((cc, seen))
}

pub fn peer_fingerprint(c: &quinn::Connection) -> Option<String> {
    let id = c.peer_identity()?;
    let certs = id.downcast::<Vec<CertificateDer<'static>>>().ok()?;
    certs.first().and_then(|c| fingerprint_of(c).ok())
}
