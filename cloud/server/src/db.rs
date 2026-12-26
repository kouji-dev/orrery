//! The store: SQLite (rusqlite) for one node, self-host, dev and tests, or
//! Postgres for a control plane of several replicas (plan 13, decision 0015
//! §6), chosen by `CLOUD_DATABASE_URL` (`sqlite://…` | `postgres://…`). Both
//! speak through [`crate::sql::Connection`]. Migrations are the SQL files in
//! `cloud/server/migrations` (Postgres: `migrations/postgres`, the same schema
//! with BIGINT, BYTEA and in-place CHECK changes), applied in order and
//! recorded in `_migrations`.
//!
//! On SQLite one connection sits behind a mutex, so every [`Db::call`] runs
//! alone. On Postgres every call is one SERIALIZABLE transaction, run again
//! when Postgres reports a serialization failure: the calls still behave as
//! if they ran one at a time, across replicas, so the lease CAS, the handoff
//! state machine, the outbox upserts and presence keep the guarantees they
//! had on SQLite.

use std::sync::{Arc, Mutex};

use crate::error::{ApiError, ApiResult};
pub use crate::sql::Connection;
use crate::sql::Pg;

macro_rules! migrations {
    ($dir:literal: $($name:literal)*) => {
        &[$(($name, include_str!(concat!("../migrations/", $dir, $name, ".sql")))),*]
    };
}

const MIGRATIONS: &[(&str, &str)] = migrations!("": "0001_init" "0002_production"
    "0003_observability" "0004_node_auth" "0005_signin_binding" "0006_account_closing"
    "0007_pair_source" "0008_session_hibernated" "0009_install_extension"
    "0010_session_ctx_pct" "0011_machine_overrides" "0012_local_changes" "0013_sessions_sync"
    "0014_handoffs" "0015_session_unsynced" "0016_relay_presence" "0017_jobs" "0018_session_snapshots"
    "0019_hosts_identity" "0020_config_history" "0021_magic_code" "0022_unpaid" "0023_audit_log");

const PG_MIGRATIONS: &[(&str, &str)] = migrations!("postgres/": "0001_init" "0002_production"
    "0003_observability" "0004_node_auth" "0005_signin_binding" "0006_account_closing"
    "0007_pair_source" "0008_session_hibernated" "0009_install_extension"
    "0010_session_ctx_pct" "0011_machine_overrides" "0012_local_changes" "0013_sessions_sync"
    "0014_handoffs" "0015_session_unsynced" "0016_relay_presence" "0017_jobs" "0018_session_snapshots"
    "0019_hosts_identity" "0020_config_history" "0021_magic_code" "0022_unpaid" "0023_audit_log");

/// Every table, parents first (what `migrate-to-postgres` copies, in order).
pub const TABLES: &[&str] = &[
    "accounts",
    "tokens",
    "magic_links",
    "oauth_states",
    "pairings",
    "machines",
    "machine_sessions",
    "vault_keys",
    "config_keys",
    "config_deliveries",
    "instances",
    "instance_steps",
    "hosts",
    "machine_join_tokens",
    "account_events",
    "config_history",
    "audit_log",
    "billing_customers",
    "billing_items",
    "push_subscriptions",
    "node_commands",
    "ssh_keys",
    "instance_ssh_keys",
    "billing_cards",
    "billing_events",
    "session_logs",
    "node_auth_nonces",
    "node_auth_seen",
    "machine_local_changes",
    "config_uploads",
    "session_keys",
    "synced_sessions",
    "session_entries",
    "session_forks",
    "session_blobs",
    "session_tombstones",
    "handoffs",
    "handoff_bundles",
    "session_snapshots",
    "jobs",
];

/// Calls a Postgres store runs at once per replica (`CLOUD_DB_POOL`).
const PG_POOL: usize = 10;
/// Tries of one call that keeps meeting serialization failures.
const PG_TRIES: u32 = 20;

#[derive(Clone)]
pub struct Db(Arc<Backend>);

enum Backend {
    Sqlite(Mutex<Connection>),
    Pg(PgPool),
}

struct PgPool {
    cfg: tokio_postgres::Config,
    schema: Option<String>,
    idle: Mutex<Vec<Connection>>,
    permits: Arc<tokio::sync::Semaphore>,
    /// The event listener ([`Db::listen`]) runs.
    listening: std::sync::atomic::AtomicBool,
}

impl Db {
    pub fn open(url: &str) -> Result<Self, String> {
        if url.starts_with("postgres://") || url.starts_with("postgresql://") {
            return open_pg(url);
        }
        let path = url
            .strip_prefix("sqlite://")
            .or_else(|| url.strip_prefix("sqlite:"))
            .unwrap_or(url);
        let conn = if path == ":memory:" {
            rusqlite::Connection::open_in_memory()
        } else {
            rusqlite::Connection::open(path)
        }
        .map_err(|e| format!("open database `{path}`: {e}"))?;
        conn.execute_batch("PRAGMA foreign_keys = ON; PRAGMA busy_timeout = 5000;")
            .map_err(|e| e.to_string())?;
        if path != ":memory:" {
            conn.execute_batch("PRAGMA journal_mode = WAL;")
                .map_err(|e| e.to_string())?;
        }
        conn.set_prepared_statement_cache_capacity(256);
        migrate(&conn).map_err(|e| format!("migrate: {e}"))?;
        Ok(Self(Arc::new(Backend::Sqlite(Mutex::new(
            Connection::Sqlite(conn),
        )))))
    }

    pub fn is_postgres(&self) -> bool {
        matches!(*self.0, Backend::Pg(_))
    }

    /// Postgres: start (once) the connection that `LISTEN`s for the writes'
    /// event notifications ([`crate::events`]), dialled again when it drops.
    /// SQLite needs none.
    pub fn listen(&self) {
        let Backend::Pg(p) = &*self.0 else { return };
        if p.listening.swap(true, std::sync::atomic::Ordering::SeqCst) {
            return;
        }
        let cfg = p.cfg.clone();
        tokio::spawn(async move {
            loop {
                if let Err(e) = crate::events::listen_pg(&cfg).await {
                    tracing::warn!(error = %e, "event listener dropped; dialling again");
                }
                tokio::time::sleep(std::time::Duration::from_secs(1)).await;
            }
        });
    }

    /// Run `f` with a connection on the blocking pool. On Postgres `f` is one
    /// transaction and may run more than once (a serialization failure rolls
    /// it back first), so it touches nothing but the database.
    pub async fn call<R, F>(&self, mut f: F) -> ApiResult<R>
    where
        R: Send + 'static,
        F: FnMut(&mut Connection) -> ApiResult<R> + Send + 'static,
    {
        let db = self.0.clone();
        let permit = match &*db {
            Backend::Pg(p) => Some(
                p.permits
                    .clone()
                    .acquire_owned()
                    .await
                    .map_err(|e| ApiError::internal(format!("db pool: {e}")))?,
            ),
            Backend::Sqlite(_) => None,
        };
        let rt = tokio::runtime::Handle::current();
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            match &*db {
                Backend::Sqlite(conn) => {
                    let mut guard = conn.lock().unwrap_or_else(|p| p.into_inner());
                    f(&mut guard)
                }
                Backend::Pg(pool) => pool.run(&rt, &mut f),
            }
        })
        .await
        .map_err(|e| ApiError::internal(format!("db task: {e}")))?
    }
}

impl PgPool {
    fn connect(&self, rt: &tokio::runtime::Handle) -> Result<Connection, String> {
        let (client, conn) = rt
            .block_on(self.cfg.connect(tokio_postgres::NoTls))
            .map_err(|e| format!("connect to postgres: {e}"))?;
        rt.spawn(async move {
            if let Err(e) = conn.await {
                tracing::warn!(error = %e, "postgres connection closed");
            }
        });
        if let Some(s) = &self.schema {
            rt.block_on(client.batch_execute(&format!("SET search_path TO \"{s}\"")))
                .map_err(|e| format!("postgres search_path: {e}"))?;
        }
        Ok(Connection::Pg(Pg::new(client, rt.clone())))
    }

    fn run<R, F>(&self, rt: &tokio::runtime::Handle, f: &mut F) -> ApiResult<R>
    where
        F: FnMut(&mut Connection) -> ApiResult<R>,
    {
        let idle = self.idle.lock().unwrap_or_else(|p| p.into_inner()).pop();
        let mut conn = match idle {
            Some(c) => c,
            None => self.connect(rt).map_err(ApiError::internal)?,
        };
        let r = in_transaction(&mut conn, f);
        if !pg(&conn).client.is_closed() {
            self.idle
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .push(conn);
        }
        r
    }
}

fn pg(c: &Connection) -> &Pg {
    match c {
        Connection::Pg(p) => p,
        Connection::Sqlite(_) => unreachable!("a Postgres pool holds Postgres connections"),
    }
}

/// One SERIALIZABLE transaction around `f`, tried again on a serialization
/// failure. What `f` wrote is committed even when it returns an error, as
/// SQLite's autocommit keeps it; a transaction `f` opened and dropped is
/// rolled back to its savepoint.
fn in_transaction<R, F>(conn: &mut Connection, f: &mut F) -> ApiResult<R>
where
    F: FnMut(&mut Connection) -> ApiResult<R>,
{
    for attempt in 0..PG_TRIES {
        pg(conn).begin()?;
        let r = f(conn);
        let p = pg(conn);
        if !p.retry.get() {
            let failed = p.failed.get();
            match p.batch("COMMIT") {
                // A statement failed and `f` went on as if not: Postgres threw
                // the transaction away, so say so rather than report success.
                Ok(()) if failed && r.is_ok() => {
                    return Err(ApiError::internal(
                        "database: a statement failed inside the call; nothing was written",
                    ));
                }
                Ok(()) => return r,
                Err(_) if p.retry.get() => {}
                Err(e) => return Err(e.into()),
            }
        } else {
            let _ = p.batch("ROLLBACK");
        }
        // Full jitter: a random wait up to the exponential cap, so transactions
        // that collided don't retry in lockstep and collide again.
        let cap = 2u64.pow(attempt.min(8));
        let wait = u64::from(u16::from_le_bytes(crate::crypto::random_bytes::<2>())) % (cap + 1);
        std::thread::sleep(std::time::Duration::from_millis(1 + wait));
    }
    Err(ApiError::unavailable(
        "database_busy",
        "the database is busy with conflicting writes: try again in a moment",
    ))
}

/// `postgres://…[?schema=name]`: `schema` is ours (a schema per environment,
/// or per test), the rest is tokio-postgres's.
fn split_schema(url: &str) -> Result<(String, Option<String>), String> {
    let Some((base, query)) = url.split_once('?') else {
        return Ok((url.to_string(), None));
    };
    let mut schema = None;
    let rest: Vec<&str> = query
        .split('&')
        .filter(|kv| match kv.strip_prefix("schema=") {
            Some(s) => {
                schema = Some(s.to_string());
                false
            }
            None => true,
        })
        .collect();
    if let Some(s) = &schema
        && (s.is_empty()
            || !s
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_'))
    {
        return Err(format!(
            "CLOUD_DATABASE_URL: schema `{s}` must be a-z, 0-9 and _"
        ));
    }
    let url = if rest.is_empty() {
        base.to_string()
    } else {
        format!("{base}?{}", rest.join("&"))
    };
    Ok((url, schema))
}

fn open_pg(url: &str) -> Result<Db, String> {
    let (url, schema) = split_schema(url)?;
    let cfg: tokio_postgres::Config = url
        .parse()
        .map_err(|e| format!("CLOUD_DATABASE_URL: {e}"))?;
    let pool = match std::env::var("CLOUD_DB_POOL") {
        Ok(v) => v
            .parse::<usize>()
            .ok()
            .filter(|n| *n > 0)
            .ok_or_else(|| format!("CLOUD_DB_POOL `{v}`: a number above 0"))?,
        Err(_) => PG_POOL,
    };
    // Migrations on a thread of their own: `open` may be called from inside
    // the app's runtime, which a blocking connect must not stall.
    let (c2, s2) = (cfg.clone(), schema.clone());
    std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| e.to_string())?;
        rt.block_on(migrate_pg(&c2, s2.as_deref()))
    })
    .join()
    .map_err(|_| "migrate: the migration thread panicked".to_string())??;
    Ok(Db(Arc::new(Backend::Pg(PgPool {
        cfg,
        schema,
        idle: Mutex::new(Vec::new()),
        permits: Arc::new(tokio::sync::Semaphore::new(pool)),
        listening: std::sync::atomic::AtomicBool::new(false),
    }))))
}

async fn migrate_pg(cfg: &tokio_postgres::Config, schema: Option<&str>) -> Result<(), String> {
    let (client, conn) = cfg
        .connect(tokio_postgres::NoTls)
        .await
        .map_err(|e| format!("connect to postgres: {e}"))?;
    tokio::spawn(conn);
    let e = |e: tokio_postgres::Error| match e.as_db_error() {
        Some(d) => format!("migrate: {}", d.message()),
        None => format!("migrate: {e}"),
    };
    if let Some(s) = schema {
        client
            .batch_execute(&format!(
                "CREATE SCHEMA IF NOT EXISTS \"{s}\"; SET search_path TO \"{s}\""
            ))
            .await
            .map_err(e)?;
    }
    // One replica migrates at a time; the others then find nothing to do.
    client
        .batch_execute(
            "SELECT pg_advisory_lock(726173); CREATE TABLE IF NOT EXISTS _migrations (name TEXT PRIMARY KEY, applied_at BIGINT NOT NULL)",
        )
        .await
        .map_err(e)?;
    for (name, sql) in PG_MIGRATIONS {
        let done: bool = client
            .query_one(
                "SELECT EXISTS(SELECT 1 FROM _migrations WHERE name = $1)",
                &[name],
            )
            .await
            .map_err(e)?
            .get(0);
        if done {
            continue;
        }
        client
            .batch_execute(&format!(
                "BEGIN;\n{sql}\nINSERT INTO _migrations (name, applied_at) VALUES ('{name}', CAST(EXTRACT(EPOCH FROM now()) AS BIGINT));\nCOMMIT;"
            ))
            .await
            .map_err(|err| format!("{name}: {}", e(err)))?;
        tracing::info!(migration = name, "applied (postgres)");
    }
    client
        .batch_execute("SELECT pg_advisory_unlock(726173)")
        .await
        .map_err(e)?;
    Ok(())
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

fn migrate(conn: &rusqlite::Connection) -> rusqlite::Result<()> {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schema_is_ours_and_checked() {
        assert_eq!(
            split_schema("postgres://u@h/db?schema=t_1&sslmode=disable").unwrap(),
            (
                "postgres://u@h/db?sslmode=disable".into(),
                Some("t_1".into())
            )
        );
        assert_eq!(
            split_schema("postgres://u@h/db").unwrap(),
            ("postgres://u@h/db".into(), None)
        );
        assert!(split_schema("postgres://u@h/db?schema=a\"b").is_err());
    }

    /// A database of the release before keeps its rows, and an account already
    /// past due starts with no notice counted against it.
    #[test]
    fn an_existing_database_takes_the_newer_migrations() {
        let db = rusqlite::Connection::open_in_memory().unwrap();
        db.execute_batch("PRAGMA foreign_keys = ON; CREATE TABLE _migrations (name TEXT PRIMARY KEY, applied_at INTEGER NOT NULL)")
            .unwrap();
        for (name, sql) in MIGRATIONS.iter().take_while(|(n, _)| *n < "0021") {
            db.execute_batch(sql).unwrap();
            db.execute("INSERT INTO _migrations VALUES (?1, 0)", [name])
                .unwrap();
        }
        db.execute_batch(
            "INSERT INTO accounts (id, email, created_at) VALUES ('a', 'a@example.com', 0);
             INSERT INTO magic_links (hash, email, created_at, expires_at) VALUES ('h', 'a@example.com', 0, 900);
             INSERT INTO billing_customers (account_id, customer_id, status) VALUES ('a', 'cus', 'past_due');
             INSERT INTO instances (id, account_id, name, size, region, provider, state, provider_cents, fee_cents, currency, created_at)
               VALUES ('i', 'a', 'box', 'cx23', 'fsn1', 'mock', 'ready', 1, 1, 'EUR', 0);",
        )
        .unwrap();
        migrate(&db).unwrap();
        migrate(&db).unwrap();
        let row: (Option<String>, i64, Option<i64>, i64) = db
            .query_row(
                "SELECT m.code_hash, m.code_tries, i.unpaid_mail_at, b.status_at
                 FROM magic_links m, instances i, billing_customers b",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .unwrap();
        assert_eq!(row, (None, 0, None, 0));
    }

    #[test]
    fn both_stores_have_every_migration_and_table() {
        fn names(m: &[(&'static str, &'static str)]) -> Vec<&'static str> {
            m.iter().map(|(n, _)| *n).collect()
        }
        assert_eq!(names(MIGRATIONS), names(PG_MIGRATIONS));
        let db = rusqlite::Connection::open_in_memory().unwrap();
        migrate(&db).unwrap();
        let mut tables: Vec<String> = db
            .prepare("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE '\\_%' ESCAPE '\\' AND name NOT LIKE 'sqlite%'")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        tables.sort();
        let mut want: Vec<String> = TABLES.iter().map(|t| t.to_string()).collect();
        want.sort();
        assert_eq!(tables, want, "TABLES lists every table");
    }
}
