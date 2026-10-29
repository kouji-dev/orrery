//! The TLS a client end dials with: the platform's roots, plus the extra CA
//! named by `ORRERY_TLS_CA` or `[cloud] tls_ca` (see `orrery_config::tls`).

use std::path::PathBuf;
use std::sync::Arc;

use rustls::pki_types::CertificateDer;
use rustls::pki_types::pem::PemObject as _;

use crate::error::TransportError;

fn io(why: String) -> TransportError {
    TransportError::Io(std::io::Error::other(why))
}

/// The extra CA's file and its PEM text, when one is configured.
///
/// # Errors
///
/// The configuration does not read, or the file named does not.
pub fn extra_ca() -> Result<Option<(PathBuf, Vec<u8>)>, TransportError> {
    let Some(path) = orrery_config::tls::tls_ca().map_err(io)? else {
        return Ok(None);
    };
    let pem = std::fs::read(&path).map_err(|e| {
        io(format!(
            "the CA to trust, {} (`ORRERY_TLS_CA` or `cloud.tls_ca`): {e}",
            path.display()
        ))
    })?;
    Ok(Some((path, pem)))
}

/// The extra CA's certificates, empty when none is configured.
///
/// # Errors
///
/// As [`extra_ca`], or the file holds no PEM certificate.
pub fn extra_roots() -> Result<Vec<CertificateDer<'static>>, TransportError> {
    let Some((path, pem)) = extra_ca()? else {
        return Ok(Vec::new());
    };
    let certs: Vec<CertificateDer<'static>> = CertificateDer::pem_slice_iter(&pem)
        .collect::<Result<_, _>>()
        .map_err(|e| io(format!("{}: {e}", path.display())))?;
    if certs.is_empty() {
        return Err(io(format!(
            "{}: no `-----BEGIN CERTIFICATE-----` in it (`ORRERY_TLS_CA` / `cloud.tls_ca` names a PEM CA file)",
            path.display()
        )));
    }
    Ok(certs)
}

/// A rustls client config over the platform's roots and the extra CA, ring as
/// the provider.
///
/// # Errors
///
/// As [`extra_roots`], or the platform verifier would not start.
pub fn client_config() -> Result<rustls::ClientConfig, TransportError> {
    use rustls_platform_verifier::ConfigVerifierExt as _;
    let _ = rustls::crypto::ring::default_provider().install_default();
    let extra = extra_roots()?;
    if extra.is_empty() {
        return rustls::ClientConfig::with_platform_verifier().map_err(|e| io(e.to_string()));
    }
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let verifier =
        rustls_platform_verifier::Verifier::new_with_extra_roots(extra, Arc::clone(&provider))
            .map_err(|e| io(e.to_string()))?;
    Ok(rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|e| io(e.to_string()))?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(verifier))
        .with_no_client_auth())
}
