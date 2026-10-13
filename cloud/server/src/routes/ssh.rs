//! Owner SSH (decision 0008: optional). A person keeps public keys on the
//! account and picks which ones reach each instance. At creation they go into
//! cloud-init (`ssh_authorized_keys`) and the instance's firewall opens port 22;
//! with no key, port 22 stays shut. Later changes reach the instance's node
//! (`GET /node/ssh-keys`, after a relay hint) and its firewall.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use base64::Engine;
use rusqlite::{Connection, OptionalExtension, params};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::AppState;
use crate::auth::{NodeAuth, User};
use crate::error::{ApiError, ApiResult};
use crate::new_id;

const KEY_TYPES: &[&str] = &[
    "ssh-ed25519",
    "ssh-rsa",
    "ecdsa-sha2-nistp256",
    "ecdsa-sha2-nistp384",
    "ecdsa-sha2-nistp521",
    "sk-ssh-ed25519@openssh.com",
    "sk-ecdsa-sha2-nistp256@openssh.com",
];

/// A validated `authorized_keys` line and its OpenSSH fingerprint.
#[derive(Debug, PartialEq)]
pub struct ParsedKey {
    pub line: String,
    pub fingerprint: String,
    pub comment: Option<String>,
}

/// Parse `type base64 [comment]`. The comment is kept only when it is plain
/// (it lands in cloud-init YAML).
pub fn parse_public_key(s: &str) -> Result<ParsedKey, String> {
    let s = s.trim();
    if s.contains(['\n', '\r']) {
        return Err("paste one key, on one line".into());
    }
    let mut parts = s.split_whitespace();
    let (Some(kind), Some(b64)) = (parts.next(), parts.next()) else {
        return Err("a public key looks like `ssh-ed25519 AAAA… you@laptop`".into());
    };
    if !KEY_TYPES.contains(&kind) {
        return Err(format!(
            "`{kind}` is not a key type we take: use one of {}",
            KEY_TYPES.join(", ")
        ));
    }
    let blob = base64::engine::general_purpose::STANDARD
        .decode(b64)
        .map_err(|_| "the key's base64 part does not decode".to_string())?;
    // The blob starts with its own type, length-prefixed.
    let n = blob
        .get(..4)
        .map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize)
        .ok_or("the key is truncated")?;
    if blob.get(4..4 + n) != Some(kind.as_bytes()) {
        return Err("the key's type does not match its body".into());
    }
    let comment: String = parts.collect::<Vec<_>>().join(" ");
    let comment = (!comment.is_empty()).then_some(comment);
    if let Some(c) = &comment {
        if c.len() > 100
            || !c
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || " @._+-:".contains(ch))
        {
            return Err("the key's comment may hold letters, digits and @ . _ + - : only".into());
        }
    }
    let fp = base64::engine::general_purpose::STANDARD_NO_PAD.encode(Sha256::digest(&blob));
    let line = match &comment {
        Some(c) => format!("{kind} {b64} {c}"),
        None => format!("{kind} {b64}"),
    };
    Ok(ParsedKey {
        line,
        fingerprint: format!("SHA256:{fp}"),
        comment,
    })
}

/// The key lines an instance carries.
pub fn keys_for_instance(conn: &Connection, instance_id: &str) -> rusqlite::Result<Vec<String>> {
    let mut st = conn.prepare(
        "SELECT k.public_key FROM instance_ssh_keys ik JOIN ssh_keys k ON k.id = ik.key_id
         WHERE ik.instance_id = ?1 ORDER BY k.created_at",
    )?;
    st.query_map([instance_id], |r| r.get(0))?.collect()
}

/// `[{id, name, fingerprint}]` of an instance's keys.
pub fn key_refs(conn: &Connection, instance_id: &str) -> rusqlite::Result<Vec<Value>> {
    let mut st = conn.prepare(
        "SELECT k.id, k.name, k.fingerprint FROM instance_ssh_keys ik JOIN ssh_keys k ON k.id = ik.key_id
         WHERE ik.instance_id = ?1 ORDER BY k.created_at",
    )?;
    st.query_map([instance_id], |r| {
        Ok(
            json!({ "id": r.get::<_, String>(0)?, "name": r.get::<_, String>(1)?,
                   "fingerprint": r.get::<_, String>(2)? }),
        )
    })?
    .collect()
}

/// Check every id is one of the account's keys.
pub fn check_key_ids(conn: &Connection, account_id: &str, ids: &[String]) -> ApiResult<()> {
    for id in ids {
        let ok: bool = conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM ssh_keys WHERE id = ?1 AND account_id = ?2)",
            params![id, account_id],
            |r| r.get(0),
        )?;
        if !ok {
            return Err(ApiError::bad_request(
                "bad_ssh_key",
                format!("SSH key `{id}` is not one of yours: add it with POST /api/v1/ssh-keys"),
            ));
        }
    }
    Ok(())
}

pub async fn list(State(state): State<AppState>, User(p): User) -> ApiResult<Json<Value>> {
    let rows = state
        .db
        .call(move |c| {
            let mut st = c.prepare(
                "SELECT id, name, fingerprint, public_key, created_at FROM ssh_keys WHERE account_id = ?1
                 ORDER BY created_at",
            )?;
            let rows = st
                .query_map([&p.account_id], |r| {
                    Ok(json!({
                        "id": r.get::<_, String>(0)?,
                        "name": r.get::<_, String>(1)?,
                        "fingerprint": r.get::<_, String>(2)?,
                        "public_key": r.get::<_, String>(3)?,
                        "created_at": r.get::<_, i64>(4)?,
                    }))
                })?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(rows)
        })
        .await?;
    Ok(Json(json!({ "ssh_keys": rows })))
}

#[derive(Deserialize)]
pub struct AddKey {
    public_key: String,
    name: Option<String>,
}

pub async fn add(
    State(state): State<AppState>,
    User(p): User,
    Json(b): Json<AddKey>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let parsed =
        parse_public_key(&b.public_key).map_err(|e| ApiError::bad_request("bad_ssh_key", e))?;
    let name = match b.name.as_deref().map(str::trim).filter(|n| !n.is_empty()) {
        Some(n) => super::pair::clean_name(n)?,
        None => parsed.comment.clone().unwrap_or_else(|| "SSH key".into()),
    };
    let now = state.now();
    let id = new_id();
    let out =
        json!({ "id": id, "name": name, "fingerprint": parsed.fingerprint, "created_at": now });
    state
        .db
        .call(move |c| {
            let r = c.execute(
                "INSERT INTO ssh_keys (id, account_id, name, public_key, fingerprint, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![id, p.account_id, name, parsed.line, parsed.fingerprint, now],
            );
            match r {
                Ok(_) => Ok(()),
                Err(rusqlite::Error::SqliteFailure(e, _))
                    if e.code == rusqlite::ErrorCode::ConstraintViolation =>
                {
                    Err(ApiError::conflict(
                        "duplicate_key",
                        "you already added this key",
                    ))
                }
                Err(e) => Err(e.into()),
            }
        })
        .await?;
    Ok((StatusCode::CREATED, Json(out)))
}

/// Remove a key from the account and every instance that had it.
pub async fn remove(
    State(state): State<AppState>,
    User(p): User,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    let affected = state
        .db
        .call(move |c| {
            let tx = c.transaction()?;
            let mut st = tx.prepare(
                "SELECT i.machine_id FROM instance_ssh_keys ik JOIN instances i ON i.id = ik.instance_id
                 WHERE ik.key_id = ?1 AND i.machine_id IS NOT NULL",
            )?;
            let machines = st
                .query_map([&id], |r| r.get::<_, String>(0))?
                .collect::<Result<Vec<_>, _>>()?;
            drop(st);
            let n = tx.execute(
                "DELETE FROM ssh_keys WHERE id = ?1 AND account_id = ?2",
                params![id, p.account_id],
            )?;
            if n == 0 {
                return Err(ApiError::not_found("SSH key"));
            }
            tx.commit()?;
            Ok(machines)
        })
        .await?;
    for m in affected {
        let _ = state.svc.relay.hint(&m, "ssh-keys").await;
    }
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
pub struct SetKeys {
    key_ids: Vec<String>,
}

/// Replace the keys an instance carries; opens or shuts port 22 to match.
pub async fn set_for_instance(
    State(state): State<AppState>,
    User(p): User,
    Path(iid): Path<String>,
    Json(b): Json<SetKeys>,
) -> ApiResult<Json<Value>> {
    let (acct, iid2) = (p.account_id.clone(), iid.clone());
    let (machine, firewall, had) = state
        .db
        .call(move |c| {
            let tx = c.transaction()?;
            let row: Option<(String, Option<String>, Option<String>)> = tx
                .query_row(
                    "SELECT state, machine_id, provider_firewall_id FROM instances WHERE id = ?1 AND account_id = ?2",
                    params![iid2, acct],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .optional()?;
            let Some((st, machine, firewall)) = row else {
                return Err(ApiError::not_found("instance"));
            };
            if st == "destroyed" {
                return Err(ApiError::not_found("instance"));
            }
            check_key_ids(&tx, &acct, &b.key_ids)?;
            let had: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM instance_ssh_keys WHERE instance_id = ?1)",
                [&iid2],
                |r| r.get(0),
            )?;
            tx.execute("DELETE FROM instance_ssh_keys WHERE instance_id = ?1", [&iid2])?;
            for k in &b.key_ids {
                tx.execute(
                    "INSERT OR IGNORE INTO instance_ssh_keys (instance_id, key_id) VALUES (?1, ?2)",
                    params![iid2, k],
                )?;
            }
            tx.commit()?;
            Ok((machine, firewall, had))
        })
        .await?;
    let has = {
        let iid = iid.clone();
        state
            .db
            .call(move |c| {
                Ok(c.query_row(
                    "SELECT EXISTS(SELECT 1 FROM instance_ssh_keys WHERE instance_id = ?1)",
                    [iid],
                    |r| r.get::<_, bool>(0),
                )?)
            })
            .await?
    };
    if had != has {
        if let (Some(fw), Some(prov)) = (firewall, state.svc.provider.clone()) {
            prov.set_firewall_ssh(&fw, has).await.map_err(|e| {
                ApiError::upstream(format!(
                    "the keys are saved, but the firewall did not change: {e}"
                ))
            })?;
        }
    }
    if let Some(m) = &machine {
        let _ = state.svc.relay.hint(m, "ssh-keys").await;
    }
    let refs = state.db.call(move |c| Ok(key_refs(c, &iid)?)).await?;
    Ok(Json(
        json!({ "ssh_keys": refs, "port_22": if has { "open" } else { "closed" } }),
    ))
}

/// The keys this node's instance should carry in `authorized_keys`.
pub async fn node_keys(State(state): State<AppState>, node: NodeAuth) -> ApiResult<Json<Value>> {
    let keys = state
        .db
        .call(move |c| {
            let inst: Option<String> = c
                .query_row(
                    "SELECT id FROM instances WHERE machine_id = ?1 AND state != 'destroyed'",
                    [&node.machine_id],
                    |r| r.get(0),
                )
                .optional()?;
            Ok(match inst {
                Some(i) => keys_for_instance(c, &i)?,
                None => Vec::new(),
            })
        })
        .await?;
    Ok(Json(json!({ "authorized_keys": keys })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ed25519_and_refuses_junk() {
        // A real ed25519 public key (test vector, not anyone's).
        let k = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl me@laptop";
        let p = parse_public_key(k).unwrap();
        assert!(p.fingerprint.starts_with("SHA256:"));
        assert_eq!(p.comment.as_deref(), Some("me@laptop"));
        assert!(parse_public_key("ssh-dss AAAA").is_err());
        assert!(parse_public_key("ssh-ed25519 !!!").is_err());
        assert!(parse_public_key(&format!("{k}'\n- evil")).is_err());
        assert!(
            parse_public_key(
                "ssh-rsa AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl"
            )
            .is_err()
        );
    }
}
