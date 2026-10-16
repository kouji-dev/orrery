//! SQLite through rusqlite, run on the blocking pool. Migrations are the SQL
//! files in `cloud/server/migrations`, applied in order and recorded.

use std::sync::{Arc, Mutex};

use rusqlite::Connection;

use crate::error::{ApiError, ApiResult};

const MIGRATIONS: &[(&str, &str)] = &[
    ("0001_init", include_str!("../migrations/0001_init.sql")),
    (
        "0002_production",
        include_str!("../migrations/0002_production.sql"),
    ),
    (
        "0003_observability",
        include_str!("../migrations/0003_observability.sql"),
    ),
    (
        "0004_node_auth",
        include_str!("../migrations/0004_node_auth.sql"),
    ),
    (
        "0005_signin_binding",
        include_str!("../migrations/0005_signin_binding.sql"),
    ),
    (
        "0006_account_closing",
        include_str!("../migrations/0006_account_closing.sql"),
    ),
    (
        "0007_pair_source",
        include_str!("../migrations/0007_pair_source.sql"),
    ),
    (
        "0008_session_hibernated",
        include_str!("../migrations/0008_session_hibernated.sql"),
    ),
    (
        "0009_install_extension",
        include_str!("../migrations/0009_install_extension.sql"),
    ),
    (
        "0010_session_ctx_pct",
        include_str!("../migrations/0010_session_ctx_pct.sql"),
    ),
    (
        "0011_machine_overrides",
        include_str!("../migrations/0011_machine_overrides.sql"),
    ),
    (
        "0012_local_changes",
        include_str!("../migrations/0012_local_changes.sql"),
    ),
];

#[derive(Clone)]
pub struct Db(Arc<Mutex<Connection>>);

impl Db {
    pub fn open(url: &str) -> Result<Self, String> {
        let path = url
            .strip_prefix("sqlite://")
            .or_else(|| url.strip_prefix("sqlite:"))
            .unwrap_or(url);
        let conn = if path == ":memory:" {
            Connection::open_in_memory()
        } else {
            Connection::open(path)
        }
        .map_err(|e| format!("open database `{path}`: {e}"))?;
        conn.execute_batch("PRAGMA foreign_keys = ON; PRAGMA busy_timeout = 5000;")
            .map_err(|e| e.to_string())?;
        if path != ":memory:" {
            conn.execute_batch("PRAGMA journal_mode = WAL;")
                .map_err(|e| e.to_string())?;
        }
        migrate(&conn).map_err(|e| format!("migrate: {e}"))?;
        Ok(Self(Arc::new(Mutex::new(conn))))
    }

    /// Run `f` with the connection on the blocking pool.
    pub async fn call<R, F>(&self, f: F) -> ApiResult<R>
    where
        R: Send + 'static,
        F: FnOnce(&mut Connection) -> ApiResult<R> + Send + 'static,
    {
        let conn = self.0.clone();
        tokio::task::spawn_blocking(move || {
            let mut guard = conn.lock().unwrap_or_else(|p| p.into_inner());
            f(&mut guard)
        })
        .await
        .map_err(|e| ApiError::internal(format!("db task: {e}")))?
    }
}

/// Mark `account` as closing (security review M5), atomically with the check
/// that no instance is still being created without a server: `POST
/// /instances` and the provisioner refuse a closing account, so from here on
/// no server can appear that the closure would miss. Idempotent (a retried
/// closure keeps the first mark).
///
/// # Errors
///
/// 409 `instance_creating` naming the instances still being created (nothing
/// is marked); a database error.
pub fn mark_closing(conn: &mut Connection, account: &str, now: i64) -> ApiResult<()> {
    let tx = conn.transaction()?;
    let creating: Vec<String> = {
        let mut st = tx.prepare(
            "SELECT name FROM instances WHERE account_id = ?1 AND state = 'creating' AND provider_server_id IS NULL ORDER BY name",
        )?;
        let rows = st.query_map([account], |r| r.get(0))?;
        rows.collect::<rusqlite::Result<_>>()?
    };
    if !creating.is_empty() {
        return Err(ApiError::conflict(
            "instance_creating",
            format!(
                "{} is still being created: wait until it is ready or failed (a minute or two), then close the account; nothing changed",
                creating.join(", ")
            ),
        ));
    }
    tx.execute(
        "UPDATE accounts SET closing_at = COALESCE(closing_at, ?1) WHERE id = ?2",
        rusqlite::params![now, account],
    )?;
    tx.commit()?;
    Ok(())
}

/// Whether `account` is being closed (or is already gone): no instance may
/// be created or provisioned for it.
///
/// # Errors
///
/// A database error.
pub fn is_closing(conn: &Connection, account: &str) -> rusqlite::Result<bool> {
    let closing: Option<Option<i64>> = conn
        .query_row(
            "SELECT closing_at FROM accounts WHERE id = ?1",
            [account],
            |r| r.get(0),
        )
        .map(Some)
        .or_else(|e| match e {
            rusqlite::Error::QueryReturnedNoRows => Ok(None),
            e => Err(e),
        })?;
    Ok(!matches!(closing, Some(None)))
}

fn migrate(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch("CREATE TABLE IF NOT EXISTS _migrations (name TEXT PRIMARY KEY, applied_at INTEGER NOT NULL)")?;
    for (name, sql) in MIGRATIONS {
        let done: bool = conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM _migrations WHERE name = ?1)",
            [name],
            |r| r.get(0),
        )?;
        if done {
            continue;
        }
        conn.execute_batch(&format!(
            "BEGIN;\n{sql}\nINSERT INTO _migrations (name, applied_at) VALUES ('{name}', strftime('%s','now'));\nCOMMIT;"
        ))?;
        tracing::info!(migration = name, "applied");
    }
    Ok(())
}
