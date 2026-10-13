//! `orrery-cloud rotate-key`: re-wrap every account's data key under a new
//! master key, in one transaction. Secret values are sealed with the data
//! keys, which do not change, so nothing else is rewritten.
//!
//! ```text
//! CLOUD_MASTER_KEY=<old> CLOUD_NEW_MASTER_KEY=<new> orrery-cloud rotate-key
//! ```
//!
//! Then restart the server with `CLOUD_MASTER_KEY=<new>`. If any data key
//! does not open under the old key, nothing is written. Take a backup first
//! (`cloud/README.md`, Backups): the old key opens only that backup afterwards.

use rusqlite::{Connection, params};

use crate::crypto::Vault;

/// Re-wrap all data keys; returns how many. All or nothing.
pub fn rotate_master_key(
    conn: &mut Connection,
    old: [u8; 32],
    new: [u8; 32],
) -> Result<usize, String> {
    if old == new {
        return Err("the new master key is the same as the old one".into());
    }
    let (old_v, new_v) = (Vault::new(old), Vault::new(new));
    let tx = conn.transaction().map_err(|e| e.to_string())?;
    let rows: Vec<(String, Vec<u8>, Vec<u8>)> = {
        let mut st = tx
            .prepare("SELECT account_id, wrapped_key, nonce FROM vault_keys")
            .map_err(|e| e.to_string())?;
        st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .map_err(|e| e.to_string())?
            .collect::<Result<_, _>>()
            .map_err(|e| e.to_string())?
    };
    for (account, wrapped, nonce) in &rows {
        let dek = old_v.unwrap_dek(account, wrapped, nonce).map_err(|_| {
            format!(
                "account {account}: its data key does not open under CLOUD_MASTER_KEY; nothing was changed"
            )
        })?;
        let sealed = new_v.wrap_dek(account, &dek);
        tx.execute(
            "UPDATE vault_keys SET wrapped_key = ?1, nonce = ?2 WHERE account_id = ?3",
            params![sealed.ciphertext, sealed.nonce.to_vec(), account],
        )
        .map_err(|e| e.to_string())?;
    }
    tx.commit().map_err(|e| e.to_string())?;
    Ok(rows.len())
}
