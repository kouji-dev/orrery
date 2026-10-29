//! `[cloud] tls_ca`: one more certificate authority to trust when this
//! machine dials the relay or the control plane over TLS (platform plan 02).
//!
//! ```toml
//! [cloud]
//! tls_ca = "~/.orrery/dev-ca.pem"   # a PEM file of one or more CA certificates
//! ```
//!
//! For a relay or cloud whose certificate a public authority did not sign: a
//! dev stack, a company CA. The platform's own roots stay trusted; this adds
//! to them. `ORRERY_TLS_CA=<path>` does the same for one process and wins
//! over the key (decision 0003: the key and the variable are the same
//! setting).
//!
//! Read from the **user layer only** (`~/.orrery/config.toml`): which
//! authorities this machine trusts is the machine's call, never a
//! repository's.

use std::path::PathBuf;

/// The variable that names the extra CA for one process.
pub const TLS_CA_VAR: &str = "ORRERY_TLS_CA";

/// `cloud.tls_ca` from a configuration table.
///
/// # Errors
///
/// A key with a value of the wrong kind, naming the key and the fix.
pub fn from_config(config: &toml::Table) -> Result<Option<PathBuf>, String> {
    let Some(cloud) = config.get("cloud") else {
        return Ok(None);
    };
    let Some(cloud) = cloud.as_table() else {
        return Err("`cloud` must be a table: `[cloud]`".to_owned());
    };
    match cloud.get("tls_ca") {
        None => Ok(None),
        Some(v) => v
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .map(|s| Some(crate::node::expand_home(s)))
            .ok_or_else(|| {
                format!(
                    "`cloud.tls_ca = {v}`: write the path of a PEM file, e.g. \"~/.orrery/ca.pem\""
                )
            }),
    }
}

/// The extra CA this process trusts: `ORRERY_TLS_CA`, else `cloud.tls_ca`
/// in `~/.orrery/config.toml`, else none.
///
/// # Errors
///
/// The user's `config.toml` does not parse, or the key is not a path.
pub fn tls_ca() -> Result<Option<PathBuf>, String> {
    if let Some(v) = std::env::var_os(TLS_CA_VAR).filter(|v| !v.is_empty()) {
        return Ok(Some(crate::node::expand_home(&v.to_string_lossy())));
    }
    let Some(file) = crate::layer::user_dir().map(|d| d.join(crate::CONFIG_FILE)) else {
        return Ok(None);
    };
    let Ok(text) = std::fs::read_to_string(&file) else {
        return Ok(None);
    };
    let table: toml::Table =
        toml::from_str(&text).map_err(|e| format!("{}: {e}", file.display()))?;
    from_config(&table).map_err(|e| format!("{}: {e}", file.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tls_ca_key_reads_a_path_and_refuses_a_number() {
        let t: toml::Table = toml::from_str("[cloud]\ntls_ca = \"/etc/ca.pem\"\n").unwrap();
        assert_eq!(from_config(&t).unwrap(), Some(PathBuf::from("/etc/ca.pem")));
        assert_eq!(from_config(&toml::Table::new()).unwrap(), None);
        let t: toml::Table = toml::from_str("[cloud]\ntls_ca = 3\n").unwrap();
        assert!(from_config(&t).unwrap_err().contains("PEM file"));
    }
}
