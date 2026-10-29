//! Postgres only (plan 13, decision 0015 §6): what holds across replicas,
//! and the one-time export. Skipped unless `CLOUD_TEST_DATABASE_URL` names a
//! Postgres (`postgres://postgres:pw@127.0.0.1:55432/postgres`); each test
//! takes a schema of its own. The other suites run on it the same way.

use orrery_cloud::db::{Db, TABLES};
use orrery_cloud::jobs::{self, PROVISION};

fn pg() -> Option<String> {
    let url = std::env::var("CLOUD_TEST_DATABASE_URL").ok()?;
    if !url.starts_with("postgres") {
        return None;
    }
    let sep = if url.contains('?') { '&' } else { '?' };
    Some(format!(
        "{url}{sep}schema=t_{}",
        uuid::Uuid::new_v4().simple()
    ))
}

macro_rules! need_pg {
    () => {
        match pg() {
            Some(u) => u,
            None => {
                eprintln!("skipped: set CLOUD_TEST_DATABASE_URL=postgres://… to run");
                return;
            }
        }
    };
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_replicas_lose_no_update_and_never_share_a_lease() {
    let url = need_pg!();
    // Two pools on one store: two control-plane replicas.
    let replicas = [Db::open(&url).unwrap(), Db::open(&url).unwrap()];
    assert!(replicas[0].is_postgres());
    replicas[0]
        .call(|c| {
            c.execute_batch("INSERT INTO accounts (id, created_at) VALUES ('a', 0)")?;
            jobs::enqueue(c, PROVISION, "i-1", 0, 0)?;
            Ok(())
        })
        .await
        .unwrap();

    // Read, then write what was read plus one: from both replicas at once.
    // Each call is one serializable transaction, retried on a conflict, so
    // no increment is lost (as behind SQLite's one mutex).
    let mut tasks = Vec::new();
    for i in 0..40 {
        let db = replicas[i % 2].clone();
        tasks.push(tokio::spawn(async move {
            db.call(|c| {
                let n: i64 =
                    c.query_row("SELECT created_at FROM accounts WHERE id = 'a'", [], |r| {
                        r.get(0)
                    })?;
                c.execute(
                    "UPDATE accounts SET created_at = ?1 WHERE id = 'a'",
                    [n + 1],
                )?;
                Ok(())
            })
            .await
        }));
    }
    for t in tasks {
        t.await.unwrap().unwrap();
    }
    let n: i64 = replicas[1]
        .call(|c| {
            Ok(
                c.query_row("SELECT created_at FROM accounts WHERE id = 'a'", [], |r| {
                    r.get(0)
                })?,
            )
        })
        .await
        .unwrap();
    assert_eq!(n, 40);

    // Twenty claims race for one job: one wins (SKIP LOCKED, then the CAS).
    let mut tasks = Vec::new();
    for i in 0..20 {
        let db = replicas[i % 2].clone();
        tasks.push(tokio::spawn(async move {
            db.call(move |c| Ok(jobs::claim(c, &format!("r{i}"), 10, None)?))
                .await
                .unwrap()
        }));
    }
    let mut won = 0;
    for t in tasks {
        won += usize::from(t.await.unwrap().is_some());
    }
    assert_eq!(won, 1);
}

#[tokio::test]
async fn migrate_to_postgres_copies_every_table_and_checks_the_counts() {
    let url = need_pg!();
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("cloud.db").display().to_string();
    let src = Db::open(&file).unwrap();
    src.call(|c| {
        c.execute_batch(
            "INSERT INTO accounts (id, email, github_id, created_at) VALUES ('a-1', 'a@example.com', 99, 5), ('a-2', NULL, NULL, 6);
             INSERT INTO machines (id, account_id, name, kind, relay_online, created_at) VALUES ('m-1', 'a-1', 'box', 'computer', 1, 7);
             INSERT INTO machine_sessions (machine_id, session_id, state, updated_at, cost_usd) VALUES ('m-1', 's-1', 'running', 8, 1.25);
             INSERT INTO vault_keys (account_id, wrapped_key, nonce, created_at) VALUES ('a-1', X'00FF10', X'0102', 9);
             INSERT INTO jobs (kind, label, state, run_at, created_at, updated_at) VALUES ('reconcile', '', 'pending', 0, 0, 0);",
        )?;
        Ok(())
    })
    .await
    .unwrap();
    drop(src);

    let counts = orrery_cloud::export::sqlite_to_postgres(&file, &url)
        .await
        .unwrap();
    assert_eq!(counts.len(), TABLES.len());
    let count = |t: &str| counts.iter().find(|(n, _)| n == t).unwrap().1;
    assert_eq!(
        (
            count("accounts"),
            count("machines"),
            count("machine_sessions"),
            count("vault_keys"),
            count("jobs")
        ),
        (2, 1, 1, 1, 1)
    );

    // What arrived reads back as it was written: integers, nulls, floats, bytes.
    let pg = Db::open(&url).unwrap();
    let got = pg
        .call(|c| {
            let a: (Option<String>, Option<i64>) = c.query_row(
                "SELECT email, github_id FROM accounts WHERE id = 'a-2'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?;
            let cost: f64 =
                c.query_row("SELECT cost_usd FROM machine_sessions", [], |r| r.get(0))?;
            let key: Vec<u8> =
                c.query_row("SELECT wrapped_key FROM vault_keys", [], |r| r.get(0))?;
            let online: bool =
                c.query_row("SELECT relay_online FROM machines", [], |r| r.get(0))?;
            Ok((a, cost, key, online))
        })
        .await
        .unwrap();
    assert_eq!(got, ((None, None), 1.25, vec![0, 255, 16], true));

    // Once only: a second export into the same store is refused, nothing written.
    let e = orrery_cloud::export::sqlite_to_postgres(&file, &url)
        .await
        .unwrap_err();
    assert!(e.contains("already has rows"), "{e}");
}
