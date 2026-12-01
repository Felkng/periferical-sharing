use anyhow::{Context, Result};
use common::protocol::cert_fingerprint_full;
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, ServerName, UnixTime};
use rustls::{ClientConfig, DigitallySignedStruct, ServerConfig, SignatureScheme};
use std::fs;
use std::io::BufReader;
use std::path::Path;
use std::sync::{Arc, Mutex};

pub struct TlsIdentity {
    pub fingerprint: String,
    pub server_config: Arc<ServerConfig>,
}

pub fn load_or_create_identity(data_dir: &Path, device_id: &str) -> Result<TlsIdentity> {
    fs::create_dir_all(data_dir)?;
    let cert_path = data_dir.join("cert.pem");
    let key_path = data_dir.join("key.pem");

    if !cert_path.exists() || !key_path.exists() {
        let subject_alt_names = vec![
            format!("{device_id}.peripherical-sharing.local"),
            "localhost".to_string(),
        ];
        let certified = rcgen::generate_simple_self_signed(subject_alt_names)
            .context("failed generating self-signed TLS certificate")?;
        fs::write(&cert_path, certified.cert.pem())?;
        fs::write(&key_path, certified.key_pair.serialize_pem())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&key_path, fs::Permissions::from_mode(0o600));
        }
    }

    let cert_bytes = fs::read(&cert_path)?;
    let key_bytes = fs::read(&key_path)?;

    let mut cert_reader = BufReader::new(&cert_bytes[..]);
    let certs: Vec<CertificateDer<'static>> = rustls_pemfile::certs(&mut cert_reader)
        .collect::<std::result::Result<Vec<_>, _>>()
        .context("failed parsing cert.pem")?;
    let first_cert = certs
        .first()
        .context("cert.pem contained no certificates")?;
    let fingerprint = cert_fingerprint_full(first_cert.as_ref());

    let mut key_reader = BufReader::new(&key_bytes[..]);
    let key: PrivateKeyDer<'static> = rustls_pemfile::private_key(&mut key_reader)
        .context("failed reading key.pem")?
        .context("key.pem contained no private key")?;

    let server_config = ServerConfig::builder()
        .with_no_client_auth()
        .with_single_cert(certs, key)
        .context("failed building rustls ServerConfig")?;

    Ok(TlsIdentity {
        fingerprint,
        server_config: Arc::new(server_config),
    })
}

/// Custom verifier for self-signed peer certs that captures the peer's SHA-256 fingerprint
/// so the application handshake can verify it against trusted peers or present it for pairing.
#[derive(Debug)]
struct FingerprintCapturingVerifier {
    captured_fingerprint: Arc<Mutex<Option<String>>>,
}

impl ServerCertVerifier for FingerprintCapturingVerifier {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> std::result::Result<ServerCertVerified, rustls::Error> {
        let fp = cert_fingerprint_full(end_entity.as_ref());
        if let Ok(mut guard) = self.captured_fingerprint.lock() {
            *guard = Some(fp);
        }
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &DigitallySignedStruct,
    ) -> std::result::Result<HandshakeSignatureValid, rustls::Error> {
        Ok(HandshakeSignatureValid::assertion())
    }

    fn verify_tls13_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &DigitallySignedStruct,
    ) -> std::result::Result<HandshakeSignatureValid, rustls::Error> {
        Ok(HandshakeSignatureValid::assertion())
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        rustls::crypto::ring::default_provider()
            .signature_verification_algorithms
            .supported_schemes()
    }
}

pub fn build_client_config() -> (Arc<ClientConfig>, Arc<Mutex<Option<String>>>) {
    let captured = Arc::new(Mutex::new(None));
    let verifier = Arc::new(FingerprintCapturingVerifier {
        captured_fingerprint: captured.clone(),
    });
    let cfg = ClientConfig::builder()
        .dangerous()
        .with_custom_certificate_verifier(verifier)
        .with_no_client_auth();
    (Arc::new(cfg), captured)
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    #[test]
    fn generates_and_reloads_tls_identity() {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let dir = std::env::temp_dir().join(format!("ps_tls_test_{}", Uuid::new_v4()));
        let id1 = load_or_create_identity(&dir, "dev-1").unwrap();
        let id2 = load_or_create_identity(&dir, "dev-1").unwrap();
        assert_eq!(id1.fingerprint, id2.fingerprint);
        assert_eq!(id1.fingerprint.len(), 64);
        let _ = fs::remove_dir_all(&dir);
    }
}
