//! One connection type over SQLite (rusqlite) and Postgres (tokio-postgres),
//! with rusqlite's API: the routes keep writing `c.query_row(sql, params![..],
//! |r| r.get(0))` and `?N` placeholders, and run on either store (plan 13).
//!
//! Parameters are rusqlite's `ToSql` values and errors are `rusqlite::Error`,
//! so `params!`, `OptionalExtension` and `rusqlite::Result` stay as they were.
//! On Postgres a statement's SQL is translated first ([`translate`]): `?N`
//! become `$N`, plus the two JSON functions the queries use. Integers are
//! BIGINT there (`migrations/postgres`), so a value reads back as it does
//! from SQLite.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::marker::PhantomData;
use std::ops::{Deref, DerefMut};

use rusqlite::types::{FromSql, FromSqlError, ToSqlOutput, Value, ValueRef};

/// Which store a connection talks to.
pub enum Connection {
    Sqlite(rusqlite::Connection),
    Pg(Pg),
}

/// A Postgres connection, driven from a blocking-pool thread through the
/// runtime's handle (the socket's task runs on the runtime).
pub struct Pg {
    pub(crate) client: tokio_postgres::Client,
    pub(crate) rt: tokio::runtime::Handle,
    /// Prepared statements by translated SQL.
    stmts: RefCell<HashMap<String, tokio_postgres::Statement>>,
    /// Open savepoints (every `Db::call` is one transaction; `transaction()`
    /// inside it is a savepoint).
    depth: Cell<u32>,
    /// A statement hit a serialization failure or deadlock: the whole call
    /// is rolled back and run again.
    pub(crate) retry: Cell<bool>,
    /// A statement failed since `BEGIN` (Postgres then refuses the rest).
    pub(crate) failed: Cell<bool>,
}

impl Pg {
    pub(crate) fn new(client: tokio_postgres::Client, rt: tokio::runtime::Handle) -> Self {
        Self {
            client,
            rt,
            stmts: RefCell::default(),
            depth: Cell::new(0),
            retry: Cell::new(false),
            failed: Cell::new(false),
        }
    }

    /// Open the call's transaction.
    pub(crate) fn begin(&self) -> rusqlite::Result<()> {
        self.retry.set(false);
        self.failed.set(false);
        self.depth.set(0);
        self.batch("BEGIN ISOLATION LEVEL SERIALIZABLE")
    }

    pub(crate) fn batch(&self, sql: &str) -> rusqlite::Result<()> {
        self.rt
            .block_on(self.client.batch_execute(sql))
            .map_err(|e| self.err(e))
    }

    /// Prepared once per connection. A parameter Postgres cannot type from
    /// the query alone (`?2 IS NULL OR id = ?2`, or a `?3` the SQL skips:
    /// SQLite takes both) is
    /// typed from the value bound to it, and the statement prepared again
    /// (inside a savepoint, so the failed try leaves the transaction usable).
    fn statement(&self, sql: &str, vals: &[Value]) -> rusqlite::Result<tokio_postgres::Statement> {
        use tokio_postgres::types::Type;
        let sql = translate(sql);
        if let Some(s) = self.stmts.borrow().get(&sql) {
            return Ok(s.clone());
        }
        let mut types = vec![Type::UNKNOWN; vals.len()];
        self.batch("SAVEPOINT orrery_prepare")?;
        let st = loop {
            match self.rt.block_on(self.client.prepare_typed(&sql, &types)) {
                Ok(st) => break st,
                Err(e) => {
                    self.batch("ROLLBACK TO SAVEPOINT orrery_prepare")?;
                    let untyped = e
                        .as_db_error()
                        .filter(|d| matches!(d.code().code(), "42P08" | "42P18"))
                        .and_then(|d| d.message().rsplit('$').next()?.parse::<usize>().ok())
                        .filter(|n| (1..=types.len()).contains(n) && types[n - 1] == Type::UNKNOWN);
                    if let Some(n) = untyped {
                        types[n - 1] = match &vals[n - 1] {
                            Value::Integer(_) => Type::INT8,
                            Value::Real(_) => Type::FLOAT8,
                            Value::Blob(_) => Type::BYTEA,
                            Value::Text(_) | Value::Null => Type::TEXT,
                        };
                        continue;
                    }
                    let _ = self.batch("RELEASE SAVEPOINT orrery_prepare");
                    // The statement in the message: a dialect gap names its query.
                    return Err(match self.err(e) {
                        rusqlite::Error::SqliteFailure(c, Some(m)) => {
                            let q = sql.split_whitespace().collect::<Vec<_>>().join(" ");
                            rusqlite::Error::SqliteFailure(c, Some(format!("{m}, in `{q}`")))
                        }
                        e => e,
                    });
                }
            }
        };
        self.batch("RELEASE SAVEPOINT orrery_prepare")?;
        self.stmts.borrow_mut().insert(sql, st.clone());
        Ok(st)
    }

    fn query(&self, sql: &str, params: Vec<Value>) -> rusqlite::Result<Vec<Vec<Value>>> {
        let st = self.statement(sql, &params)?;
        let vals: Vec<PgVal> = params.into_iter().map(PgVal).collect();
        let refs: Vec<&(dyn tokio_postgres::types::ToSql + Sync)> = vals
            .iter()
            .map(|v| v as &(dyn tokio_postgres::types::ToSql + Sync))
            .collect();
        let rows = self
            .rt
            .block_on(self.client.query(&st, &refs))
            .map_err(|e| self.err(e))?;
        rows.iter()
            .map(|r| {
                (0..r.len())
                    .map(|i| {
                        r.try_get::<_, PgVal>(i)
                            .map(|v| v.0)
                            .map_err(|e| self.err(e))
                    })
                    .collect()
            })
            .collect()
    }

    fn execute(&self, sql: &str, params: Vec<Value>) -> rusqlite::Result<usize> {
        let st = self.statement(sql, &params)?;
        let vals: Vec<PgVal> = params.into_iter().map(PgVal).collect();
        let refs: Vec<&(dyn tokio_postgres::types::ToSql + Sync)> = vals
            .iter()
            .map(|v| v as &(dyn tokio_postgres::types::ToSql + Sync))
            .collect();
        self.rt
            .block_on(self.client.execute(&st, &refs))
            .map(|n| n as usize)
            .map_err(|e| self.err(e))
    }

    /// A Postgres error as rusqlite's: a constraint violation keeps its code
    /// (callers match `ErrorCode::ConstraintViolation`), a serialization
    /// failure marks the call for a retry.
    pub(crate) fn err(&self, e: tokio_postgres::Error) -> rusqlite::Error {
        use tokio_postgres::error::SqlState;
        let code = e.code().cloned();
        let retry = matches!(
            code,
            Some(SqlState::T_R_SERIALIZATION_FAILURE) | Some(SqlState::T_R_DEADLOCK_DETECTED)
        );
        if retry {
            self.retry.set(true);
        }
        self.failed.set(true);
        let sqlite = match &code {
            Some(c) if c.code().starts_with("23") => rusqlite::ffi::SQLITE_CONSTRAINT,
            _ if retry => rusqlite::ffi::SQLITE_BUSY,
            _ => rusqlite::ffi::SQLITE_ERROR,
        };
        let msg = match e.as_db_error() {
            Some(d) => format!("postgres {}: {}", d.code().code(), d.message()),
            None => format!("postgres: {e}"),
        };
        rusqlite::Error::SqliteFailure(rusqlite::ffi::Error::new(sqlite), Some(msg))
    }
}

/// `?N` → `$N` (a bare `?` takes the next number), outside string literals;
/// `json_each(?N)` and `json_extract(k.value, '$')` as Postgres says them.
pub fn translate(sql: &str) -> String {
    let mut out = String::with_capacity(sql.len() + 16);
    let mut chars = sql.chars().peekable();
    let (mut quoted, mut next) = (false, 0u32);
    while let Some(c) = chars.next() {
        if c == '\'' {
            quoted = !quoted;
        } else if c == '?' && !quoted {
            let mut n = String::new();
            while let Some(d) = chars.peek().filter(|d| d.is_ascii_digit()) {
                n.push(*d);
                chars.next();
            }
            if n.is_empty() {
                next += 1;
                n = next.to_string();
            }
            out.push('$');
            out.push_str(&n);
            continue;
        }
        out.push(c);
    }
    let mut out = out.replace(
        "json_extract(k.value, '$')",
        "(CAST(k.value AS jsonb) #>> '{}')",
    );
    while let Some(i) = out.find("json_each($") {
        let n: String = out[i + 11..]
            .chars()
            .take_while(char::is_ascii_digit)
            .collect();
        let end = i + 11 + n.len() + 1;
        out.replace_range(
            i..end,
            &format!("json_array_elements_text(CAST(${n} AS text)::json)"),
        );
    }
    out
}

// ------------------------------------------------------------ params

/// What a statement takes: the shapes rusqlite takes (`params![..]`, `[x]`, `[]`).
pub trait Params {
    fn values(self) -> rusqlite::Result<Vec<Value>>;
}

fn value(p: &dyn rusqlite::ToSql) -> rusqlite::Result<Value> {
    Ok(match p.to_sql()? {
        ToSqlOutput::Borrowed(v) => match v {
            ValueRef::Null => Value::Null,
            ValueRef::Integer(i) => Value::Integer(i),
            ValueRef::Real(f) => Value::Real(f),
            ValueRef::Text(t) => Value::Text(String::from_utf8_lossy(t).into_owned()),
            ValueRef::Blob(b) => Value::Blob(b.to_vec()),
        },
        ToSqlOutput::Owned(v) => v,
        _ => {
            return Err(rusqlite::Error::ToSqlConversionFailure(
                "unsupported parameter".into(),
            ));
        }
    })
}

/// Values already read (a row copied from one store to the other).
impl Params for Vec<Value> {
    fn values(self) -> rusqlite::Result<Vec<Value>> {
        Ok(self)
    }
}

impl Params for &[&dyn rusqlite::ToSql] {
    fn values(self) -> rusqlite::Result<Vec<Value>> {
        self.iter().map(|p| value(*p)).collect()
    }
}

impl<const N: usize> Params for &[&dyn rusqlite::ToSql; N] {
    fn values(self) -> rusqlite::Result<Vec<Value>> {
        self.iter().map(|p| value(*p)).collect()
    }
}

impl Params for [&(dyn rusqlite::ToSql + Send + Sync); 0] {
    fn values(self) -> rusqlite::Result<Vec<Value>> {
        Ok(Vec::new())
    }
}

macro_rules! array_params {
    ($($n:literal)*) => {$(
        impl<T: rusqlite::ToSql> Params for [T; $n] {
            fn values(self) -> rusqlite::Result<Vec<Value>> {
                self.iter().map(|p| value(p)).collect()
            }
        }
    )*};
}
array_params!(1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16);

// ------------------------------------------------------------ rows

/// Column values of one row, read with rusqlite's `FromSql`.
pub struct Row<'a> {
    vals: Vec<Value>,
    _p: PhantomData<&'a ()>,
}

/// A column index (only numbers: no query reads a column by name).
pub trait RowIndex {
    fn index(&self) -> usize;
}

impl RowIndex for usize {
    fn index(&self) -> usize {
        *self
    }
}

impl Row<'_> {
    fn new(vals: Vec<Value>) -> Self {
        Self {
            vals,
            _p: PhantomData,
        }
    }

    pub fn get<I: RowIndex, T: FromSql>(&self, idx: I) -> rusqlite::Result<T> {
        let i = idx.index();
        let v = self
            .vals
            .get(i)
            .ok_or(rusqlite::Error::InvalidColumnIndex(i))?;
        T::column_result(ValueRef::from(v)).map_err(|e| match e {
            FromSqlError::InvalidType => {
                rusqlite::Error::InvalidColumnType(i, String::new(), v.data_type())
            }
            FromSqlError::OutOfRange(n) => rusqlite::Error::IntegralValueOutOfRange(i, n),
            e => rusqlite::Error::FromSqlConversionFailure(i, v.data_type(), Box::new(e)),
        })
    }
}

fn sqlite_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Vec<Value>> {
    (0..r.as_ref().column_count())
        .map(|i| r.get::<_, Value>(i))
        .collect()
}

// ------------------------------------------------------------ connection

impl Connection {
    pub fn is_postgres(&self) -> bool {
        matches!(self, Self::Pg(_))
    }

    pub fn execute<P: Params>(&self, sql: &str, params: P) -> rusqlite::Result<usize> {
        let vals = params.values()?;
        match self {
            Self::Sqlite(c) => c
                .prepare_cached(sql)?
                .execute(rusqlite::params_from_iter(vals)),
            Self::Pg(p) => p.execute(sql, vals),
        }
    }

    pub fn execute_batch(&self, sql: &str) -> rusqlite::Result<()> {
        match self {
            Self::Sqlite(c) => c.execute_batch(sql),
            Self::Pg(p) => p.batch(sql),
        }
    }

    pub fn query_row<T, P, F>(&self, sql: &str, params: P, f: F) -> rusqlite::Result<T>
    where
        P: Params,
        F: FnOnce(&Row<'_>) -> rusqlite::Result<T>,
    {
        let vals = params.values()?;
        match self {
            Self::Sqlite(c) => {
                let mut st = c.prepare_cached(sql)?;
                let mut rows = st.query(rusqlite::params_from_iter(vals))?;
                match rows.next()? {
                    Some(r) => f(&Row::new(sqlite_row(r)?)),
                    None => Err(rusqlite::Error::QueryReturnedNoRows),
                }
            }
            Self::Pg(p) => match p.query(sql, vals)?.into_iter().next() {
                Some(r) => f(&Row::new(r)),
                None => Err(rusqlite::Error::QueryReturnedNoRows),
            },
        }
    }

    pub fn prepare(&self, sql: &str) -> rusqlite::Result<Statement<'_>> {
        Ok(Statement {
            conn: self,
            sql: sql.to_string(),
        })
    }

    /// All rows, mapped.
    fn query_all<T, P, F>(&self, sql: &str, params: P, mut f: F) -> rusqlite::Result<Vec<T>>
    where
        P: Params,
        F: FnMut(&Row<'_>) -> rusqlite::Result<T>,
    {
        let vals = params.values()?;
        let rows = match self {
            Self::Sqlite(c) => {
                let mut st = c.prepare_cached(sql)?;
                let mut rows = st.query(rusqlite::params_from_iter(vals))?;
                let mut out = Vec::new();
                while let Some(r) = rows.next()? {
                    out.push(sqlite_row(r)?);
                }
                out
            }
            Self::Pg(p) => p.query(sql, vals)?,
        };
        rows.into_iter().map(|r| f(&Row::new(r))).collect()
    }

    /// SQLite: `BEGIN`. Postgres: a savepoint in the call's transaction.
    pub fn transaction(&mut self) -> rusqlite::Result<Transaction<'_>> {
        let sp = match self {
            Self::Sqlite(c) => {
                c.execute_batch("BEGIN DEFERRED")?;
                None
            }
            Self::Pg(p) => {
                let d = p.depth.get() + 1;
                p.batch(&format!("SAVEPOINT sp{d}"))?;
                p.depth.set(d);
                Some(d)
            }
        };
        Ok(Transaction {
            conn: self,
            sp,
            done: false,
        })
    }
}

/// A statement to run once or many times (`query_map`, `execute`).
pub struct Statement<'a> {
    conn: &'a Connection,
    sql: String,
}

impl Statement<'_> {
    pub fn query_map<T, P, F>(
        &mut self,
        params: P,
        f: F,
    ) -> rusqlite::Result<std::vec::IntoIter<rusqlite::Result<T>>>
    where
        P: Params,
        F: FnMut(&Row<'_>) -> rusqlite::Result<T>,
    {
        let mut f = f;
        let rows = self.conn.query_all(&self.sql, params, |r| Ok(f(r)))?;
        Ok(rows.into_iter())
    }

    pub fn execute<P: Params>(&mut self, params: P) -> rusqlite::Result<usize> {
        self.conn.execute(&self.sql, params)
    }

    pub fn query_row<T, P, F>(&mut self, params: P, f: F) -> rusqlite::Result<T>
    where
        P: Params,
        F: FnOnce(&Row<'_>) -> rusqlite::Result<T>,
    {
        self.conn.query_row(&self.sql, params, f)
    }
}

/// Rolled back when dropped without [`Transaction::commit`].
pub struct Transaction<'a> {
    conn: &'a mut Connection,
    sp: Option<u32>,
    done: bool,
}

impl Transaction<'_> {
    pub fn commit(mut self) -> rusqlite::Result<()> {
        self.done = true;
        match (&*self.conn, self.sp) {
            (Connection::Pg(p), Some(d)) => {
                p.depth.set(d - 1);
                p.batch(&format!("RELEASE SAVEPOINT sp{d}"))
            }
            (c, _) => c.execute_batch("COMMIT"),
        }
    }

    pub fn rollback(mut self) -> rusqlite::Result<()> {
        self.done = true;
        self.undo()
    }

    fn undo(&self) -> rusqlite::Result<()> {
        match (&*self.conn, self.sp) {
            (Connection::Pg(p), Some(d)) => {
                p.depth.set(d - 1);
                p.batch(&format!(
                    "ROLLBACK TO SAVEPOINT sp{d}; RELEASE SAVEPOINT sp{d}"
                ))
            }
            (c, _) => c.execute_batch("ROLLBACK"),
        }
    }
}

impl Drop for Transaction<'_> {
    fn drop(&mut self) {
        if !self.done {
            let _ = self.undo();
        }
    }
}

impl Deref for Transaction<'_> {
    type Target = Connection;
    fn deref(&self) -> &Connection {
        self.conn
    }
}

impl DerefMut for Transaction<'_> {
    fn deref_mut(&mut self) -> &mut Connection {
        self.conn
    }
}

// ------------------------------------------------------------ Postgres values

/// A SQLite value sent as, or read from, the Postgres type at hand.
#[derive(Debug)]
struct PgVal(Value);

type BoxErr = Box<dyn std::error::Error + Sync + Send>;

impl tokio_postgres::types::ToSql for PgVal {
    fn to_sql(
        &self,
        ty: &tokio_postgres::types::Type,
        out: &mut bytes::BytesMut,
    ) -> Result<tokio_postgres::types::IsNull, BoxErr> {
        use tokio_postgres::types::{IsNull, Type};
        match &self.0 {
            Value::Null => Ok(IsNull::Yes),
            Value::Integer(i) => {
                if *ty == Type::INT8 {
                    i.to_sql(ty, out)
                } else if *ty == Type::INT4 {
                    i32::try_from(*i)?.to_sql(ty, out)
                } else if *ty == Type::INT2 {
                    i16::try_from(*i)?.to_sql(ty, out)
                } else if *ty == Type::BOOL {
                    (*i != 0).to_sql(ty, out)
                } else if *ty == Type::FLOAT8 {
                    (*i as f64).to_sql(ty, out)
                } else {
                    i.to_string().as_str().to_sql(ty, out)
                }
            }
            Value::Real(f) => {
                if *ty == Type::FLOAT4 {
                    (*f as f32).to_sql(ty, out)
                } else if *ty == Type::FLOAT8 {
                    f.to_sql(ty, out)
                } else {
                    f.to_string().as_str().to_sql(ty, out)
                }
            }
            Value::Text(s) => {
                if *ty == Type::JSONB {
                    out.extend_from_slice(&[1]);
                }
                if *ty == Type::BYTEA {
                    return s.as_bytes().to_sql(ty, out);
                }
                out.extend_from_slice(s.as_bytes());
                Ok(IsNull::No)
            }
            Value::Blob(b) => b.as_slice().to_sql(ty, out),
        }
    }

    fn accepts(_: &tokio_postgres::types::Type) -> bool {
        true
    }

    tokio_postgres::types::to_sql_checked!();
}

impl<'a> tokio_postgres::types::FromSql<'a> for PgVal {
    fn from_sql(ty: &tokio_postgres::types::Type, raw: &'a [u8]) -> Result<Self, BoxErr> {
        use tokio_postgres::types::Type;
        Ok(PgVal(if *ty == Type::INT8 {
            Value::Integer(i64::from_sql(ty, raw)?)
        } else if *ty == Type::INT4 {
            Value::Integer(i32::from_sql(ty, raw)?.into())
        } else if *ty == Type::INT2 {
            Value::Integer(i16::from_sql(ty, raw)?.into())
        } else if *ty == Type::BOOL {
            Value::Integer(bool::from_sql(ty, raw)?.into())
        } else if *ty == Type::FLOAT8 {
            Value::Real(f64::from_sql(ty, raw)?)
        } else if *ty == Type::FLOAT4 {
            Value::Real(f32::from_sql(ty, raw)?.into())
        } else if *ty == Type::BYTEA {
            Value::Blob(raw.to_vec())
        } else if *ty == Type::NUMERIC {
            numeric(raw)?
        } else if *ty == Type::JSONB {
            Value::Text(String::from_utf8(
                raw.get(1..).unwrap_or_default().to_vec(),
            )?)
        } else {
            Value::Text(String::from_utf8(raw.to_vec())?)
        }))
    }

    fn from_sql_null(_: &tokio_postgres::types::Type) -> Result<Self, BoxErr> {
        Ok(PgVal(Value::Null))
    }

    fn accepts(_: &tokio_postgres::types::Type) -> bool {
        true
    }
}

/// Postgres NUMERIC (what `SUM` of a BIGINT gives): an integer when it has no
/// scale, else a float.
// shortcut: through f64, exact below 2^53; enough for sums of cents and counts.
fn numeric(raw: &[u8]) -> Result<Value, BoxErr> {
    let rd = |i: usize| -> Result<u16, BoxErr> {
        raw.get(i..i + 2)
            .map(|b| u16::from_be_bytes([b[0], b[1]]))
            .ok_or_else(|| "short NUMERIC".into())
    };
    let (n, weight, sign, scale) = (rd(0)?, rd(2)? as i16, rd(4)?, rd(6)?);
    if sign == 0xC000 {
        return Ok(Value::Null);
    }
    let mut f = 0f64;
    for i in 0..usize::from(n) {
        f += f64::from(rd(8 + 2 * i)?) * 10000f64.powi(i32::from(weight) - i as i32);
    }
    if sign == 0x4000 {
        f = -f;
    }
    Ok(if scale == 0 {
        Value::Integer(f as i64)
    } else {
        Value::Real(f)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placeholders_and_json_translate_outside_literals() {
        assert_eq!(
            translate("SELECT '?1' , ?1, ?, ? FROM t WHERE a = ?12"),
            "SELECT '?1' , $1, $1, $2 FROM t WHERE a = $12"
        );
        assert_eq!(
            translate("DELETE FROM x WHERE k NOT IN (SELECT value FROM json_each(?2))"),
            "DELETE FROM x WHERE k NOT IN (SELECT value FROM json_array_elements_text(CAST($2 AS text)::json))"
        );
        assert_eq!(
            translate("SELECT json_extract(k.value, '$') FROM config_keys k"),
            "SELECT (CAST(k.value AS jsonb) #>> '{}') FROM config_keys k"
        );
    }

    #[test]
    fn numeric_reads_integers_and_fractions() {
        // 12345678 = [1234, 5678], weight 1; -1.5 = [1, 5000], weight 0, scale 1.
        let int = [0, 2, 0, 1, 0, 0, 0, 0, 0x04, 0xD2, 0x16, 0x2E];
        assert_eq!(numeric(&int).unwrap(), Value::Integer(12_345_678));
        let frac = [0, 2, 0, 0, 0x40, 0, 0, 1, 0, 1, 0x13, 0x88];
        assert_eq!(numeric(&frac).unwrap(), Value::Real(-1.5));
    }

    #[test]
    fn sqlite_rows_read_as_rusqlite_reads_them() {
        let mut c = Connection::Sqlite(rusqlite::Connection::open_in_memory().unwrap());
        c.execute_batch("CREATE TABLE t (a INTEGER, b TEXT, c BLOB)")
            .unwrap();
        let tx = c.transaction().unwrap();
        tx.execute(
            "INSERT INTO t VALUES (?1, ?2, ?3)",
            rusqlite::params![1, "x", vec![1u8]],
        )
        .unwrap();
        tx.execute("INSERT INTO t VALUES (?1, ?2, NULL)", [2, 3])
            .unwrap();
        tx.commit().unwrap();
        let n: i64 = c
            .query_row("SELECT COUNT(*) FROM t", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 2);
        let rows: Vec<(bool, Option<Vec<u8>>)> = c
            .prepare("SELECT a, c FROM t ORDER BY a")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(rows, vec![(true, Some(vec![1])), (true, None)]);
        assert!(matches!(
            c.query_row("SELECT a FROM t WHERE a = 9", [], |r| r.get::<_, i64>(0)),
            Err(rusqlite::Error::QueryReturnedNoRows)
        ));
        // Dropped without commit: rolled back.
        {
            let tx = c.transaction().unwrap();
            tx.execute("DELETE FROM t", []).unwrap();
        }
        let n: i64 = c
            .query_row("SELECT COUNT(*) FROM t", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 2);
    }
}
