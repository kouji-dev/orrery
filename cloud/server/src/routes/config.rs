//! Config sync (decision 0007). What the web app sets is a `config.toml` key
//! (harness decision 0003): a dotted key under `providers`, `extensions`,
//! `agents`, `permissions`, `profile`, `mcp_servers` or `skills`, in the user
//! layer or one machine's layer; plus `profiles.default` (harness decision
//! 0061) and `cloud.retention.days` (decision 0013 §9, the account's only).
//!
//! Secrets (`apiKey`, `token`, … or `secret: true`) are sealed by the vault.
//! People only ever see them masked. A node, with its node token, fetches its
//! merged `config.toml` with secrets decrypted, and every delivery is audited.

use crate::sql::Connection;
use axum::Json;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use rusqlite::{OptionalExtension, params};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::AppState;
use crate::auth::{NodeAuth, User};
use crate::crypto::{Vault, mask_hint, value_aad};
use crate::error::{ApiError, ApiResult};
use crate::new_id;

// The one `cloud.*` key that syncs: a node's own `[cloud]` (its token, the
// relay) never leaves it.
use super::sessions::RETENTION_KEY;

/// Platform decision 0017 adds `profile`, `mcp_servers` and `skills`.
pub const SECTIONS: &[&str] = &[
    "providers",
    "extensions",
    "agents",
    "permissions",
    "profile",
    "mcp_servers",
    "skills",
    "notify",
    "profiles",
    "cloud",
];
/// Account settings: the user layer only, never one machine's.
const ACCOUNT_ONLY: &[&str] = &["notify", "cloud"];

/// `notify.*` is the control plane's own setting (who gets which push, quiet
/// hours): kept in the user layer, never delivered to a node.
pub const CLOUD_ONLY: &[&str] = &["notify"];
const NOTIFY_BOOLS: &[&str] = &["needs", "done", "failed", "digest", "quiet"];
const NOTIFY_TIMES: &[&str] = &["quietStart", "quietEnd"];
const SECRET_NAMES: &[&str] = &[
    "apikey",
    "api_key",
    "token",
    "secret",
    "password",
    "clientsecret",
    "client_secret",
    "accesstoken",
    "refreshtoken",
];
pub const USER_LAYER: &str = "user";

pub fn validate_key(key: &str) -> ApiResult<()> {
    let parts: Vec<&str> = key.split('.').collect();
    let seg_ok = |s: &&str| {
        !s.is_empty()
            && s.len() <= 64
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    };
    if parts.len() < 2 || !parts.iter().all(seg_ok) {
        return Err(ApiError::bad_request(
            "bad_key",
            format!(
                "`{key}` is not a config key: use a dotted path like `providers.anthropic.apiKey`"
            ),
        ));
    }
    if !SECTIONS.contains(&parts[0]) {
        return Err(ApiError::bad_request(
            "bad_section",
            format!(
                "`{}` cannot be synced: the sections are {}",
                parts[0],
                SECTIONS.join(", ")
            ),
        ));
    }
    if parts[0] == "cloud" && key != RETENTION_KEY {
        return Err(ApiError::bad_request(
            "bad_key",
            format!("`{key}` cannot be synced: the one `cloud` key is `{RETENTION_KEY}`"),
        ));
    }
    if parts[0] == "profiles" && key != "profiles.default" {
        return Err(ApiError::bad_request(
            "bad_key",
            format!("`{key}` cannot be synced: the one `profiles` key is `profiles.default`"),
        ));
    }
    Ok(())
}

/// `cloud.retention.days` takes whole days; `profiles.default` a profile name.
fn validate_scalar(key: &str, value: &Value) -> ApiResult<()> {
    let ok = match key {
        RETENTION_KEY => value.as_i64().is_some_and(|d| (1..=3650).contains(&d)),
        "profiles.default" => value.as_str().is_some_and(|s| {
            !s.is_empty()
                && s.len() <= 64
                && s.chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        }),
        _ => return Ok(()),
    };
    if ok {
        return Ok(());
    }
    Err(ApiError::bad_request(
        "bad_value",
        if key == RETENTION_KEY {
            format!("`{key}` takes whole days, 1 to 3650 (remove it to keep sessions)")
        } else {
            format!("`{key}` takes a profile name: letters, digits, `-` and `_`")
        },
    ))
}

/// `notify.*` keys have fixed names and types (the web app's toggles).
/// The per-action permission keys a node reads (`permissions.shell = "ask"`;
/// `orrery_policy::actions` in the harness): each takes one word.
pub const PERMISSION_ACTIONS: &[&str] = &["shell", "network", "commit", "push", "pr"];

/// `permissions.<action>` takes `"allow"`, `"ask"` or `"deny"`; the lists
/// (`permissions.allow|ask|deny`) take an array of rule strings; anything
/// deeper is a subject's table (`permissions."agent:critic".deny`).
fn validate_permission(key: &str, value: &Value) -> ApiResult<()> {
    let Some(rest) = key.strip_prefix("permissions.") else {
        return Ok(());
    };
    if rest.contains('.') {
        return Ok(());
    }
    let words = || {
        ApiError::bad_request(
            "bad_value",
            format!("`{key}` takes \"allow\", \"ask\" or \"deny\""),
        )
    };
    match rest {
        "allow" | "ask" | "deny" => {
            let ok = value
                .as_array()
                .is_some_and(|a| a.iter().all(Value::is_string));
            if ok {
                Ok(())
            } else {
                Err(ApiError::bad_request(
                    "bad_value",
                    format!("`{key}` takes a list of rules, like [\"tool(git.push)\"]"),
                ))
            }
        }
        a if PERMISSION_ACTIONS.contains(&a) => match value.as_str() {
            Some("allow" | "ask" | "deny") => Ok(()),
            _ => Err(words()),
        },
        _ => Err(ApiError::bad_request(
            "bad_key",
            format!(
                "`{key}` is not a permission: use permissions.{} (\"allow\" | \"ask\" | \"deny\"), or the lists permissions.allow, .ask, .deny",
                PERMISSION_ACTIONS.join(", permissions.")
            ),
        )),
    }
}

/// A profile's `env` syncs only as references (platform decision 0017 §2):
/// `"$VAR"`, or a value sealed in the vault (`secret`). A literal would turn a
/// user-layer secret into a shared one.
fn validate_profile_env(key: &str, value: &Value, secret: bool) -> ApiResult<()> {
    let parts: Vec<&str> = key.split('.').collect();
    let values: Vec<&Value> = match parts.as_slice() {
        ["profile", _, "env", _] => vec![value],
        ["profile", _, "env"] => value
            .as_object()
            .map(|o| o.values().collect())
            .unwrap_or_else(|| vec![value]),
        ["profile", _] => match value.get("env") {
            Some(env) => return validate_profile_env(&format!("{key}.env"), env, secret),
            None => return Ok(()),
        },
        _ => return Ok(()),
    };
    let reference = |v: &Value| v.as_str().is_some_and(|s| s.trim().starts_with('$'));
    if (secret && parts.len() == 4) || values.into_iter().all(reference) {
        return Ok(());
    }
    Err(ApiError::bad_request(
        "literal_env",
        format!("`{key}` holds a value: use `$VAR` or a key in the vault"),
    ))
}

fn validate_notify(key: &str, value: &Value) -> ApiResult<()> {
    let Some(name) = key.strip_prefix("notify.") else {
        return Ok(());
    };
    let ok = if NOTIFY_BOOLS.contains(&name) {
        value.is_boolean()
    } else if NOTIFY_TIMES.contains(&name) {
        value
            .as_str()
            .is_some_and(|s| super::push::parse_hhmm(s).is_some())
    } else if name == "utcOffset" {
        value.as_i64().is_some_and(|m| (-720..=840).contains(&m))
    } else {
        return Err(ApiError::bad_request(
            "bad_key",
            format!(
                "`{key}` is not a notification setting: use notify.{}, notify.{} or notify.utcOffset",
                NOTIFY_BOOLS.join(", notify."),
                NOTIFY_TIMES.join(", notify.")
            ),
        ));
    };
    if ok {
        Ok(())
    } else {
        Err(ApiError::bad_request(
            "bad_value",
            format!(
                "`{key}` takes {}",
                if NOTIFY_TIMES.contains(&name) {
                    "a time like \"22:00\""
                } else if name == "utcOffset" {
                    "minutes from UTC, -720 to 840"
                } else {
                    "true or false"
                }
            ),
        ))
    }
}

pub fn is_secret_name(key: &str) -> bool {
    let last = key.rsplit('.').next().unwrap_or(key).to_ascii_lowercase();
    SECRET_NAMES.contains(&last.as_str())
}

pub(crate) fn json_to_toml(v: &Value) -> ApiResult<toml::Value> {
    Ok(match v {
        Value::Null => {
            return Err(ApiError::bad_request(
                "bad_value",
                "null is not a TOML value; delete the key instead",
            ));
        }
        Value::Bool(b) => toml::Value::Boolean(*b),
        Value::Number(n) => match (n.as_i64(), n.as_f64()) {
            (Some(i), _) => toml::Value::Integer(i),
            (None, Some(f)) => toml::Value::Float(f),
            _ => return Err(ApiError::bad_request("bad_value", "number out of range")),
        },
        Value::String(s) => toml::Value::String(s.clone()),
        Value::Array(a) => {
            toml::Value::Array(a.iter().map(json_to_toml).collect::<ApiResult<_>>()?)
        }
        Value::Object(o) => {
            let mut t = toml::Table::new();
            for (k, v) in o {
                t.insert(k.clone(), json_to_toml(v)?);
            }
            toml::Value::Table(t)
        }
    })
}

/// Insert `value` at the dotted `key`, replacing anything in the way, so a
/// later layer wins over an earlier one.
fn insert_path(root: &mut toml::Table, key: &str, value: toml::Value) {
    let mut parts = key.split('.').peekable();
    let mut table = root;
    while let Some(p) = parts.next() {
        if parts.peek().is_none() {
            table.insert(p.to_string(), value);
            return;
        }
        let entry = table
            .entry(p.to_string())
            .or_insert_with(|| toml::Value::Table(toml::Table::new()));
        if !entry.is_table() {
            *entry = toml::Value::Table(toml::Table::new());
        }
        table = entry.as_table_mut().expect("just made a table");
    }
}

pub(crate) struct Row {
    pub(crate) key: String,
    pub(crate) value: Option<String>,
    pub(crate) secret: bool,
    ciphertext: Option<Vec<u8>>,
    nonce: Option<Vec<u8>>,
    pub(crate) hint: Option<String>,
    updated_at: i64,
}

pub(crate) fn load_layer(
    conn: &Connection,
    account_id: &str,
    layer: &str,
) -> rusqlite::Result<Vec<Row>> {
    let mut st = conn.prepare(
        "SELECT key, value, secret, ciphertext, nonce, hint, updated_at FROM config_keys
         WHERE account_id = ?1 AND layer = ?2 ORDER BY key",
    )?;
    st.query_map(params![account_id, layer], |r| {
        Ok(Row {
            key: r.get(0)?,
            value: r.get(1)?,
            secret: r.get(2)?,
            ciphertext: r.get(3)?,
            nonce: r.get(4)?,
            hint: r.get(5)?,
            updated_at: r.get(6)?,
        })
    })?
    .collect()
}

/// A layer as people see it: secrets masked.
fn masked_value(r: &Row) -> toml::Value {
    if r.secret {
        toml::Value::String(r.hint.clone().unwrap_or_else(|| "••••".into()))
    } else {
        r.value
            .as_deref()
            .and_then(|v| serde_json::from_str::<Value>(v).ok())
            .and_then(|v| json_to_toml(&v).ok())
            .unwrap_or(toml::Value::String(String::new()))
    }
}

fn render(rows: &[&Row], value: impl Fn(&Row) -> ApiResult<toml::Value>) -> ApiResult<String> {
    let mut root = toml::Table::new();
    for r in rows {
        insert_path(&mut root, &r.key, value(r)?);
    }
    toml::to_string(&root).map_err(|e| ApiError::internal(format!("render toml: {e}")))
}

fn layer_json(rows: &[Row]) -> Vec<Value> {
    rows.iter()
        .map(|r| {
            let value = if r.secret {
                Value::Null
            } else {
                r.value.as_deref().and_then(|v| serde_json::from_str(v).ok()).unwrap_or(Value::Null)
            };
            json!({
                "key": r.key,
                "value": value,
                "secret": r.secret,
                "masked": if r.secret { Some(r.hint.clone().unwrap_or_else(|| "••••".into())) } else { None },
                "updated_at": r.updated_at,
            })
        })
        .collect()
}

/// The account's data key, created on first use.
pub(crate) fn dek(
    conn: &Connection,
    vault: &Vault,
    account_id: &str,
    now: i64,
) -> ApiResult<[u8; 32]> {
    let row: Option<(Vec<u8>, Vec<u8>)> = conn
        .query_row(
            "SELECT wrapped_key, nonce FROM vault_keys WHERE account_id = ?1",
            [account_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let (wrapped, nonce) = match row {
        Some(r) => r,
        None => {
            let s = vault.new_wrapped_dek(account_id);
            conn.execute(
                "INSERT INTO vault_keys (account_id, wrapped_key, nonce, created_at) VALUES (?1, ?2, ?3, ?4)",
                params![account_id, s.ciphertext, s.nonce.to_vec(), now],
            )?;
            (s.ciphertext, s.nonce.to_vec())
        }
    };
    vault
        .unwrap_dek(account_id, &wrapped, &nonce)
        .map_err(|e| ApiError::internal(e.to_string()))
}

pub(crate) fn ensure_machine(
    conn: &Connection,
    account_id: &str,
    machine_id: &str,
) -> ApiResult<()> {
    let ok: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM machines WHERE id = ?1 AND account_id = ?2)",
        params![machine_id, account_id],
        |r| r.get(0),
    )?;
    if ok {
        Ok(())
    } else {
        Err(ApiError::not_found("machine"))
    }
}

// ---------------------------------------------------------------- people

async fn get_layer(
    state: AppState,
    account_id: String,
    machine: Option<String>,
) -> ApiResult<Json<Value>> {
    state
        .db
        .call(move |c| {
            let layer = machine.clone().unwrap_or_else(|| USER_LAYER.into());
            if let Some(m) = &machine {
                ensure_machine(c, &account_id, m)?;
            }
            let rows = load_layer(c, &account_id, &layer)?;
            let refs: Vec<&Row> = rows.iter().collect();
            let mut out = json!({
                "layer": if machine.is_some() { "machine" } else { "user" },
                "keys": layer_json(&rows),
                "toml": render(&refs, |r| Ok(masked_value(r)))?,
            });
            if machine.is_some() {
                let user = load_layer(c, &account_id, USER_LAYER)?;
                let merged: Vec<&Row> = user.iter().chain(rows.iter()).collect();
                out["machine_id"] = json!(layer);
                out["merged_toml"] = json!(render(&merged, |r| Ok(masked_value(r)))?);
            }
            Ok(Json(out))
        })
        .await
}

pub async fn user_get(State(state): State<AppState>, User(p): User) -> ApiResult<Json<Value>> {
    get_layer(state, p.account_id, None).await
}

pub async fn machine_get(
    State(state): State<AppState>,
    User(p): User,
    Path(id): Path<String>,
) -> ApiResult<Json<Value>> {
    get_layer(state, p.account_id, Some(id)).await
}

#[derive(Deserialize)]
pub struct PutKey {
    pub(crate) key: String,
    pub(crate) value: Value,
    pub(crate) secret: Option<bool>,
}

/// `PUT /config` takes one key, or a batch saved all at once: if any key is
/// refused, none is written.
#[derive(Deserialize)]
#[serde(untagged)]
pub enum PutBody {
    Batch {
        keys: Vec<PutKey>,
        #[serde(default)]
        delete: Vec<String>,
    },
    One(PutKey),
}

/// Name the key in a refusal from inside a batch.
pub(crate) fn about(key: &str, e: ApiError) -> ApiError {
    if e.message.contains(&format!("`{key}`")) {
        e
    } else {
        ApiError::new(e.status, e.code, format!("`{key}`: {}", e.message))
    }
}

async fn put_keys(
    state: AppState,
    account_id: String,
    machine: Option<String>,
    body: PutBody,
) -> ApiResult<usize> {
    let (keys, delete) = match body {
        PutBody::Batch { keys, delete } => (keys, delete),
        PutBody::One(k) => (vec![k], Vec::new()),
    };
    if keys.is_empty() && delete.is_empty() {
        return Err(ApiError::bad_request(
            "empty_batch",
            "send `keys: [{key, value}]` and/or `delete: [key]`",
        ));
    }
    if keys.len() + delete.len() > 200 {
        return Err(ApiError::bad_request(
            "batch_too_large",
            "save at most 200 keys at once",
        ));
    }
    let now = state.now();
    let vault = state.vault.clone();
    state
        .db
        .call(move |c| {
            let tx = c.transaction()?;
            let layer = match &machine {
                Some(m) => {
                    ensure_machine(&tx, &account_id, m)?;
                    m.clone()
                }
                None => USER_LAYER.to_string(),
            };
            for k in &delete {
                tx.execute(
                    "DELETE FROM config_keys WHERE account_id = ?1 AND layer = ?2 AND key = ?3",
                    params![account_id, layer, k],
                )?;
            }
            for b in &keys {
                put_one(&tx, &vault, &account_id, &layer, b, now).map_err(|e| about(&b.key, e))?;
            }
            let written: Vec<&str> = keys.iter().map(|k| k.key.as_str()).collect();
            first_provider_is_default(&tx, &vault, &account_id, &layer, &written, &delete, now)?;
            // Dropping `tx` on any error above rolls every key back.
            tx.commit()?;
            Ok(keys.len() + delete.len())
        })
        .await
}

/// The key that names the provider sessions use.
pub const DEFAULT_PROVIDER: &str = "providers.default";

/// Platform decision 0012 §6: the first provider saved becomes the one
/// sessions use. When `written` saves a provider's key
/// (`providers.<name>.…`) and neither the user layer nor, for a machine
/// layer, that machine's layer sets `providers.default`, it is set to that
/// provider's name, in `layer`. A batch that writes or deletes
/// `providers.default` itself is left as it is.
pub(crate) fn first_provider_is_default(
    tx: &Connection,
    vault: &Vault,
    account_id: &str,
    layer: &str,
    written: &[&str],
    deleted: &[String],
    now: i64,
) -> ApiResult<()> {
    if written.contains(&DEFAULT_PROVIDER) || deleted.iter().any(|d| d == DEFAULT_PROVIDER) {
        return Ok(());
    }
    let Some(name) = written.iter().find_map(|k| {
        let mut parts = k.split('.');
        match (parts.next(), parts.next(), parts.next()) {
            (Some("providers"), Some(name), Some(_)) if name != "default" => Some(name),
            _ => None,
        }
    }) else {
        return Ok(());
    };
    let set: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM config_keys WHERE account_id = ?1 AND key = ?2 AND layer IN (?3, ?4))",
        params![account_id, DEFAULT_PROVIDER, USER_LAYER, layer],
        |r| r.get(0),
    )?;
    if set {
        return Ok(());
    }
    let key = PutKey {
        key: DEFAULT_PROVIDER.into(),
        value: Value::String((*name).to_string()),
        secret: Some(false),
    };
    put_one(tx, vault, account_id, layer, &key, now)
}

pub(crate) fn put_one(
    tx: &Connection,
    vault: &Vault,
    account_id: &str,
    layer: &str,
    b: &PutKey,
    now: i64,
) -> ApiResult<()> {
    validate_key(&b.key)?;
    validate_notify(&b.key, &b.value)?;
    validate_permission(&b.key, &b.value)?;
    validate_scalar(&b.key, &b.value)?;
    if machine_layer_refuses(layer, &b.key) {
        return Err(ApiError::bad_request(
            "user_layer_only",
            format!(
                "`{}` is an account setting: set it in the user layer (PUT /config)",
                b.key
            ),
        ));
    }
    let secret =
        !b.key.starts_with("notify.") && b.secret.unwrap_or_else(|| is_secret_name(&b.key));
    validate_profile_env(&b.key, &b.value, secret)?;
    let as_toml = json_to_toml(&b.value)?;
    if secret && !as_toml.is_str() {
        return Err(ApiError::bad_request(
            "bad_secret",
            format!("`{}` is a secret, so its value must be a string", b.key),
        ));
    }
    // A key cannot be both a value and a table in one layer.
    let clash: Option<String> = tx
        .query_row(
            "SELECT key FROM config_keys WHERE account_id = ?1 AND layer = ?2 AND key != ?3
             AND (substr(key, 1, length(?3) + 1) = ?3 || '.' OR substr(?3, 1, length(key) + 1) = key || '.')",
            params![account_id, layer, b.key],
            |r| r.get(0),
        )
        .optional()?;
    if let Some(other) = clash {
        return Err(ApiError::conflict(
            "key_clash",
            format!(
                "`{}` clashes with `{other}`: a key is either a value or a table; delete `{other}` first",
                b.key
            ),
        ));
    }
    let (value, ct, nonce, hint) = if secret {
        let plain = as_toml.as_str().unwrap_or_default();
        let key = dek(tx, vault, account_id, now)?;
        let sealed = Vault::seal(
            &key,
            &value_aad(account_id, layer, &b.key),
            plain.as_bytes(),
        );
        (
            None,
            Some(sealed.ciphertext),
            Some(sealed.nonce.to_vec()),
            Some(mask_hint(plain)),
        )
    } else {
        (Some(serde_json::to_string(&b.value)?), None, None, None)
    };
    tx.execute(
        "INSERT INTO config_keys (account_id, layer, key, value, secret, ciphertext, nonce, hint, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
         ON CONFLICT (account_id, layer, key) DO UPDATE SET value = excluded.value, secret = excluded.secret,
           ciphertext = excluded.ciphertext, nonce = excluded.nonce, hint = excluded.hint,
           updated_at = excluded.updated_at",
        params![account_id, layer, b.key, value, secret, ct, nonce, hint, now],
    )?;
    Ok(())
}

fn machine_layer_refuses(layer: &str, key: &str) -> bool {
    layer != USER_LAYER
        && ACCOUNT_ONLY
            .iter()
            .any(|s| key.split('.').next() == Some(*s))
}

/// Tell the nodes a layer reaches to fetch their configuration now (the
/// relay's `/hint {what: "config"}`), instead of at their next 5-minute
/// refresh: every machine of the account for the user layer, the one
/// machine for its own. Best effort: a node the hint misses still fetches
/// on its own.
pub(crate) async fn hint_config(state: &AppState, account_id: String, machine: Option<String>) {
    let machines = match machine {
        Some(m) => vec![m],
        None => state
            .db
            .call(move |c| {
                let mut st = c.prepare("SELECT id FROM machines WHERE account_id = ?1")?;
                let ids = st
                    .query_map([&account_id], |r| r.get::<_, String>(0))?
                    .collect::<Result<Vec<_>, _>>()?;
                Ok(ids)
            })
            .await
            .unwrap_or_default(),
    };
    for m in machines {
        if let Err(e) = state.svc.relay.hint(&m, "config").await {
            tracing::debug!(machine = %m, error = %e, "config hint not delivered");
        }
    }
}

pub async fn user_put(
    State(state): State<AppState>,
    User(p): User,
    Json(b): Json<PutBody>,
) -> ApiResult<Json<Value>> {
    let acct = p.account_id.clone();
    put_keys(state.clone(), p.account_id, None, b).await?;
    hint_config(&state, acct.clone(), None).await;
    get_layer(state, acct, None).await
}

pub async fn machine_put(
    State(state): State<AppState>,
    User(p): User,
    Path(id): Path<String>,
    Json(b): Json<PutBody>,
) -> ApiResult<Json<Value>> {
    let acct = p.account_id.clone();
    put_keys(state.clone(), p.account_id, Some(id.clone()), b).await?;
    hint_config(&state, acct.clone(), Some(id.clone())).await;
    get_layer(state, acct, Some(id)).await
}

async fn delete_key(
    state: AppState,
    account_id: String,
    layer: String,
    key: String,
) -> ApiResult<StatusCode> {
    let (acct, lay) = (account_id.clone(), layer.clone());
    let n = state
        .db
        .call(move |c| {
            Ok(c.execute(
                "DELETE FROM config_keys WHERE account_id = ?1 AND layer = ?2 AND key = ?3",
                params![acct, lay, key],
            )?)
        })
        .await?;
    if n == 0 {
        return Err(ApiError::not_found("config key"));
    }
    hint_config(&state, account_id, (layer != USER_LAYER).then_some(layer)).await;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn user_delete(
    State(state): State<AppState>,
    User(p): User,
    Path(key): Path<String>,
) -> ApiResult<StatusCode> {
    delete_key(state, p.account_id, USER_LAYER.into(), key).await
}

pub async fn machine_delete(
    State(state): State<AppState>,
    User(p): User,
    Path((id, key)): Path<(String, String)>,
) -> ApiResult<StatusCode> {
    delete_key(state, p.account_id, id, key).await
}

pub async fn deliveries(State(state): State<AppState>, User(p): User) -> ApiResult<Json<Value>> {
    let rows = state
        .db
        .call(move |c| {
            let mut st = c.prepare(
                "SELECT d.id, d.machine_id, m.name, d.delivered_at, d.key_count, d.secret_keys
                 FROM config_deliveries d LEFT JOIN machines m ON m.id = d.machine_id
                 WHERE d.account_id = ?1 ORDER BY d.delivered_at DESC LIMIT 200",
            )?;
            let rows = st
                .query_map([&p.account_id], |r| {
                    let secret_keys: String = r.get(5)?;
                    Ok(json!({
                        "id": r.get::<_, String>(0)?,
                        "machine_id": r.get::<_, String>(1)?,
                        "machine_name": r.get::<_, Option<String>>(2)?,
                        "delivered_at": r.get::<_, i64>(3)?,
                        "key_count": r.get::<_, i64>(4)?,
                        "secret_keys": serde_json::from_str::<Value>(&secret_keys).unwrap_or(json!([])),
                    }))
                })?
                .collect::<Result<Vec<_>, _>>()?;
            let uploads = super::changes::uploads(c, &p.account_id)?;
            Ok((rows, uploads))
        })
        .await?;
    let (rows, uploads) = rows;
    Ok(Json(json!({ "deliveries": rows, "uploads": uploads })))
}

// ---------------------------------------------------------------- nodes

/// `config.toml` for this node: user layer, then its machine layer on top,
/// secrets decrypted. Node token only; every call is written to the audit log.
///
/// A node that accepts JSON (`Accept: application/json, application/toml;q=0.5`,
/// plan 11) gets `{config, answers: {upload, use_cloud}, secrets}`: the same
/// TOML text, the person's answers to its local changes, and which delivered
/// keys are secrets. Anything else (an older node) gets the TOML alone.
pub async fn node_config(
    State(state): State<AppState>,
    node: NodeAuth,
    headers: HeaderMap,
) -> ApiResult<Response> {
    let wants_json = super::changes::accepts_json(&headers);
    let now = state.now();
    let vault = state.vault.clone();
    let body = state
        .db
        .call(move |c| {
            let tx = c.transaction()?;
            let cloud_only = |r: &Row| CLOUD_ONLY.iter().any(|s| r.key.split('.').next() == Some(*s));
            let mut user = load_layer(&tx, &node.account_id, USER_LAYER)?;
            user.retain(|r| !cloud_only(r));
            let mut machine = load_layer(&tx, &node.account_id, &node.machine_id)?;
            machine.retain(|r| !cloud_only(r));
            let rows: Vec<&Row> = user.iter().chain(machine.iter()).collect();
            let key = if rows.iter().any(|r| r.secret) { Some(dek(&tx, &vault, &node.account_id, now)?) } else { None };
            let account = node.account_id.clone();
            let machine_id = node.machine_id.clone();
            let toml = render(&rows, |r| {
                if !r.secret {
                    return Ok(masked_value(r));
                }
                let layer = if user.iter().any(|u| std::ptr::eq(u, r)) { USER_LAYER } else { machine_id.as_str() };
                let (Some(k), Some(ct), Some(n)) = (key.as_ref(), r.ciphertext.as_ref(), r.nonce.as_ref()) else {
                    return Err(ApiError::internal("secret row without ciphertext"));
                };
                let plain = Vault::open(k, &value_aad(&account, layer, &r.key), ct, n)
                    .map_err(|e| ApiError::internal(format!("{} ({})", e, r.key)))?;
                Ok(toml::Value::String(String::from_utf8(plain).map_err(|_| ApiError::internal("secret is not utf-8"))?))
            })?;
            let mut secret_keys: Vec<&str> = rows.iter().filter(|r| r.secret).map(|r| r.key.as_str()).collect();
            secret_keys.sort_unstable();
            secret_keys.dedup();
            let answers = super::changes::answers(&tx, &node.machine_id)?;
            tx.execute(
                "INSERT INTO config_deliveries (id, account_id, machine_id, delivered_at, key_count, secret_keys)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![new_id(), node.account_id, node.machine_id, now, rows.len() as i64, serde_json::to_string(&secret_keys)?],
            )?;
            let secrets: Vec<String> = secret_keys.iter().map(|k| (*k).to_string()).collect();
            tx.commit()?;
            Ok((toml, answers, secrets))
        })
        .await?;
    let (toml, answers, secrets) = body;
    if wants_json {
        return Ok((
            [(header::CACHE_CONTROL, "no-store")],
            Json(json!({ "config": toml, "answers": answers, "secrets": secrets })),
        )
            .into_response());
    }
    Ok((
        [
            (header::CONTENT_TYPE, "application/toml; charset=utf-8"),
            (header::CACHE_CONTROL, "no-store"),
        ],
        toml,
    )
        .into_response())
}
