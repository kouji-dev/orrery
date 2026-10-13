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
