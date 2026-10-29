//! A development certificate authority and a relay certificate it signed,
//! for a relay serving TLS itself on a dev stack or in a test
//! (`orrery-relay gen-dev-cert`). Never for production: the CA's key is
//! thrown away, and anyone holding `ca.pem` trusts only this one relay.
//!
//! The relay serves `cert.pem` + `key.pem` (`RELAY_TLS_CERT`,
//! `RELAY_TLS_KEY`); a node or a CLI trusts `ca.pem` (`ORRERY_TLS_CA` or
//! `[cloud] tls_ca`).

use std::path::Path;

/// A dev CA and one server certificate it signed, all PEM.
#[derive(Debug, Clone)]
pub struct DevCert {
    /// The CA certificate a client trusts.
    pub ca_pem: String,
    /// The server certificate, then the CA: the chain the relay serves.
    pub cert_pem: String,
    /// The server certificate's private key.
    pub key_pem: String,
}

/// A fresh CA and a certificate for `hosts` (names or IP addresses).
///
/// # Errors
///
/// A host that is neither, or key generation failing.
pub fn generate(hosts: &[String]) -> Result<DevCert, String> {
    use rcgen::{BasicConstraints, CertificateParams, DnType, IsCa, KeyPair, KeyUsagePurpose};
    let e = |e: rcgen::Error| e.to_string();
    let ca_key = KeyPair::generate().map_err(e)?;
    let mut ca = CertificateParams::new(Vec::<String>::new()).map_err(e)?;
    ca.distinguished_name
        .push(DnType::CommonName, "Orrery dev CA");
    ca.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    ca.key_usages = vec![KeyUsagePurpose::KeyCertSign, KeyUsagePurpose::CrlSign];
    let ca_cert = ca.self_signed(&ca_key).map_err(e)?;

    let key = KeyPair::generate().map_err(e)?;
    let mut leaf = CertificateParams::new(hosts.to_vec()).map_err(e)?;
    leaf.distinguished_name
        .push(DnType::CommonName, "orrery-relay (dev)");
    leaf.use_authority_key_identifier_extension = true;
    leaf.key_usages = vec![KeyUsagePurpose::DigitalSignature];
    leaf.extended_key_usages = vec![rcgen::ExtendedKeyUsagePurpose::ServerAuth];
    let cert = leaf.signed_by(&key, &ca_cert, &ca_key).map_err(e)?;
    Ok(DevCert {
        ca_pem: ca_cert.pem(),
        cert_pem: format!("{}{}", cert.pem(), ca_cert.pem()),
        key_pem: key.serialize_pem(),
    })
}

/// Write `ca.pem`, `cert.pem` and `key.pem` into `dir`.
///
/// # Errors
///
/// As [`generate`], or a file that cannot be written.
pub fn write(dir: &Path, hosts: &[String]) -> Result<DevCert, String> {
    let made = generate(hosts)?;
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    for (name, text) in [
        ("ca.pem", &made.ca_pem),
        ("cert.pem", &made.cert_pem),
        ("key.pem", &made.key_pem),
    ] {
        let path = dir.join(name);
        std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok(made)
}
