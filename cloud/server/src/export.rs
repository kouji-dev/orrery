//! `orrery-cloud migrate-to-postgres --from <sqlite> --to <postgres-url>`
//! (plan 13): the one-time move of a SQLite store into Postgres, for a
//! control plane that grows past one replica.
//!
//! Both stores are brought to the latest migration first (the same schema),
//! then every table is copied in [`crate::db::TABLES`] order (parents before
//! children) inside one Postgres transaction, and each table's row count is
//! checked on both sides before it commits. The target must be empty; the
//! server must be stopped while it runs.

use rusqlite::types::Value;

use crate::db::{Db, TABLES};
use crate::error::ApiError;

/// Copy `from` (a SQLite path or `sqlite://` URL) into `to` (a `postgres://`
/// URL). Returns each table and its row count.
///
/// # Errors
///
/// Either store does not open, the target is not empty, a row does not copy,
/// or a count differs (nothing is written then).
pub async fn sqlite_to_postgres(from: &str, to: &str) -> Result<Vec<(String, i64)>, String> {
    if !(to.starts_with("postgres://") || to.starts_with("postgresql://")) {
        return Err(format!("--to `{to}` is not a postgres:// URL"));
    }
    let path = from
        .strip_prefix("sqlite://")
        .or_else(|| from.strip_prefix("sqlite:"))
        .unwrap_or(from)
        .to_string();
    if !std::path::Path::new(&path).is_file() {
        return Err(format!("--from `{path}`: no such SQLite file"));
    }
    // Brings the file to the latest migration, as the server would.
    drop(Db::open(&path)?);
    let target = Db::open(to)?;
    target
        .call(move |pg| {
            let src = rusqlite::Connection::open_with_flags(
                &path,
                rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
            )
            .map_err(|e| ApiError::internal(format!("open `{path}`: {e}")))?;
            let tx = pg.transaction()?;
            for t in TABLES {
                let n: i64 = tx.query_row(&format!("SELECT COUNT(*) FROM {t}"), [], |r| r.get(0))?;
                if n > 0 {
                    return Err(ApiError::conflict(
                        "target_not_empty",
                        format!("the Postgres store already has rows in `{t}`: export into an empty one; nothing was written"),
                    ));
                }
            }
            let mut counts = Vec::new();
            for t in TABLES {
                let cols: Vec<String> = src
                    .prepare(&format!("SELECT name FROM pragma_table_info('{t}') ORDER BY cid"))?
                    .query_map([], |r| r.get(0))?
                    .collect::<rusqlite::Result<_>>()?;
                let list = cols.join(", ");
                let marks: Vec<String> = (1..=cols.len()).map(|i| format!("?{i}")).collect();
                let insert = format!("INSERT INTO {t} ({list}) VALUES ({})", marks.join(", "));
                // shortcut: one statement per row; fine for a one-time export, batch it if a store grows to millions of rows.
                let mut st = src.prepare(&format!("SELECT {list} FROM {t}"))?;
                let mut rows = st.query([])?;
                let mut copied = 0i64;
                while let Some(r) = rows.next()? {
                    let vals = (0..cols.len())
                        .map(|i| r.get::<_, Value>(i))
                        .collect::<rusqlite::Result<Vec<_>>>()?;
                    tx.execute(&insert, vals).map_err(|e| {
                        ApiError::internal(format!("copy a row of `{t}`: {e}"))
                    })?;
                    copied += 1;
                }
                let want: i64 = src.query_row(&format!("SELECT COUNT(*) FROM {t}"), [], |r| r.get(0))?;
                let got: i64 = tx.query_row(&format!("SELECT COUNT(*) FROM {t}"), [], |r| r.get(0))?;
                if want != copied || got != want {
                    return Err(ApiError::internal(format!(
                        "`{t}`: {want} rows in SQLite, {copied} read, {got} in Postgres; nothing was written"
                    )));
                }
                counts.push((t.to_string(), got));
            }
            tx.commit()?;
            Ok(counts)
        })
        .await
        .map_err(|e| e.message)
}
