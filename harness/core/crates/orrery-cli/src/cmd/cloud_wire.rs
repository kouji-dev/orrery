//! Plan 14's wire from the node (platform decisions 0022, 0025, 0026): the
//! host fingerprint, and the calls `orrery_relay::cloud::Cloud` does not make
//! yet (`/machines/join`, `/node/config/push`, and every join and heartbeat
//! with a `fingerprint`).

use std::path::Path;

use orrery_relay::cloud::CloudError;
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};

/// `{ host, home }`, both `sha256_hex`: the OS machine id and the canonical
/// node home path. The raw id never leaves the computer; Cloud salts both per
/// account before it stores them.
#[must_use]
pub fn fingerprint(home: &Path) -> Value {
    let host = os_machine_id().map_or_else(
        || sha256_hex(&format!("unknown:{}", super::host_name())),
        |id| sha256_hex(&id),
    );
    json!({ "host": host, "home": sha256_hex(&canonical(home)) })
}

fn sha256_hex(text: &str) -> String {
    Sha256::digest(text.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The path as the file system names it, without Windows' `\\?\`.
fn canonical(path: &Path) -> String {
    let full = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let text = full.display().to_string();
    text.strip_prefix(r"\\?\")
        .map_or(text.clone(), str::to_owned)
}

/// Windows `HKLM\SOFTWARE\Microsoft\Cryptography\MachineGuid`, Linux
/// `/etc/machine-id` (else `/var/lib/dbus/machine-id`), macOS
/// `IOPlatformUUID`. `None` when unreadable.
fn os_machine_id() -> Option<String> {
    let id = if cfg!(windows) {
        let out = orrery_ext_api::proc::command("reg")
            .args([
                "query",
                r"HKLM\SOFTWARE\Microsoft\Cryptography",
                "/v",
                "MachineGuid",
            ])
            .output()
            .ok()?;
        reg_value(&String::from_utf8_lossy(&out.stdout), "MachineGuid")
    } else if cfg!(target_os = "macos") {
        let out = orrery_ext_api::proc::command("ioreg")
            .args(["-rd1", "-c", "IOPlatformExpertDevice"])
            .output()
            .ok()?;
        ioreg_uuid(&String::from_utf8_lossy(&out.stdout))
    } else {
        ["/etc/machine-id", "/var/lib/dbus/machine-id"]
            .iter()
            .find_map(|f| std::fs::read_to_string(f).ok())
    }?;
    let id = id.trim().to_owned();
    (!id.is_empty()).then_some(id)
}

/// `    MachineGuid    REG_SZ    <id>` from `reg query`.
fn reg_value(out: &str, name: &str) -> Option<String> {
    out.lines().find_map(|l| {
        let mut parts = l.split_whitespace();
        (parts.next() == Some(name) && parts.next()?.starts_with("REG_"))
            .then(|| parts.collect::<Vec<_>>().join(" "))
    })
}

/// `"IOPlatformUUID" = "<id>"` from `ioreg`.
fn ioreg_uuid(out: &str) -> Option<String> {
    let line = out.lines().find(|l| l.contains("\"IOPlatformUUID\""))?;
    let value = line.split('=').nth(1)?.trim().trim_matches('"');
    Some(value.to_owned())
}

/// `POST <api><path>` with JSON, the answer as JSON (`{}` when empty). An
/// error answer is a [`CloudError::Api`] with its `error` code, as
/// `orrery_relay::cloud::Cloud` reads one.
///
/// # Errors
///
/// As any Cloud call.
pub async fn post(
    cloud_url: &str,
    path: &str,
    bearer: Option<&str>,
    body: &Value,
) -> Result<Value, CloudError> {
    let api = orrery_relay::cloud::api_base(cloud_url);
    let mut req = orrery_relay::cloud::http_client()
        .post(format!("{api}{path}"))
        .json(body);
    if let Some(token) = bearer {
        req = req.bearer_auth(token);
    }
    let response = req.send().await.map_err(|e| CloudError::Network {
        url: format!("{api}{path}"),
        why: e.to_string(),
    })?;
    let status = response.status().as_u16();
    let text = response.text().await.unwrap_or_default();
    let answer: Value = if text.trim().is_empty() {
        json!({})
    } else {
        serde_json::from_str(&text).unwrap_or(Value::Null)
    };
    if (200..300).contains(&status) {
        return Ok(answer);
    }
    Err(CloudError::Api {
        status,
        code: answer["error"].as_str().unwrap_or("http_error").to_owned(),
        message: answer["message"]
            .as_str()
            .map_or_else(|| format!("HTTP {status} from {path}"), str::to_owned),
    })
}

/// Whether Cloud said this node's key runs on another computer (0025 §3).
#[must_use]
pub fn key_in_use(e: &CloudError) -> bool {
    e.code() == Some("key_in_use")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fingerprint_is_two_hex_hashes_stable_per_home() {
        let a = tempfile::tempdir().unwrap();
        let b = tempfile::tempdir().unwrap();
        let fa = fingerprint(a.path());
        let fb = fingerprint(b.path());
        for f in [&fa, &fb] {
            for part in ["host", "home"] {
                let hex = f[part].as_str().unwrap();
                assert_eq!(hex.len(), 64, "{f}");
                assert!(hex.chars().all(|c| c.is_ascii_hexdigit()), "{f}");
            }
        }
        assert_eq!(fa["host"], fb["host"], "one computer, one host");
        assert_ne!(fa["home"], fb["home"], "two homes, two machines");
        assert_eq!(fingerprint(a.path()), fa, "stable");
        assert_ne!(
            fa["host"].as_str().unwrap(),
            sha256_hex(""),
            "never the hash of nothing"
        );
    }

    #[test]
    fn the_os_ids_are_read_from_reg_and_ioreg() {
        let reg = "\r\nHKEY_LOCAL_MACHINE\\SOFTWARE\\Microsoft\\Cryptography\r\n    MachineGuid    REG_SZ    1f2e-33\r\n\r\n";
        assert_eq!(reg_value(reg, "MachineGuid").as_deref(), Some("1f2e-33"));
        assert_eq!(reg_value("nothing", "MachineGuid"), None);
        let io = "+-o J314sAP  <class IOPlatformExpertDevice>\n    {\n      \"IOPlatformUUID\" = \"AB-CD\"\n    }";
        assert_eq!(ioreg_uuid(io).as_deref(), Some("AB-CD"));
        assert_eq!(
            sha256_hex("abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
