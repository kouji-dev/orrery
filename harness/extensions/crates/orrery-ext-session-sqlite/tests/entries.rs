//! The entry log and the writer lease (plan 25 steps 1, 2, 4, as plan 27
//! needs them): entries round-trip in one contiguous order, die with their
//! session, and a live writer is never displaced while a dead one is.

use orrery_ext_session_sqlite::SqliteSessionStore;
use orrery_session::{EntryKind, Holder, SessionError, SessionStore};

fn open() -> (tempfile::TempDir, SqliteSessionStore) {
    let dir = tempfile::tempdir().unwrap();
    let store = SqliteSessionStore::open(dir.path().join("sessions.db")).unwrap();
    (dir, store)
}

fn holder(pid: u32) -> Holder {
    Holder {
        pid,
        kind: "interactive".into(),
        endpoint: None,
    }
}

#[tokio::test]
async fn entries_are_contiguous_ordered_and_read_from_a_cursor() {
    let (_dir, store) = open();
    let session = store.create("/w", "default").await.unwrap();
    let kinds = [
        EntryKind::RunStart {
            run: "r1".into(),
            input: "split it".into(),
        },
        EntryKind::ExtState {
            ext: "theme".into(),
            key: "current".into(),
            value: serde_json::json!("dark"),
        },
        EntryKind::RunStop {
            run: "r1".into(),
            stop: "completed".into(),
            detail: None,
        },
    ];
    for (i, kind) in kinds.iter().enumerate() {
        assert_eq!(
            store.record(session, kind.clone()).await.unwrap(),
            i as u64 + 1
        );
    }
    let all = store.entries(session, None).await.unwrap();
    assert_eq!(all.iter().map(|e| e.seq).collect::<Vec<_>>(), [1, 2, 3]);
    assert_eq!(all[1].kind, kinds[1]);
    let after = store.entries(session, Some(2)).await.unwrap();
    assert_eq!(after.len(), 1);
    assert_eq!(after[0].seq, 3);

    // Another session's log is its own.
    let other = store.create("/w", "default").await.unwrap();
    assert_eq!(store.record(other, kinds[0].clone()).await.unwrap(), 1);
    store.delete(session).await.unwrap();
    assert!(store.entries(session, None).await.unwrap().is_empty());
    assert_eq!(store.entries(other, None).await.unwrap().len(), 1);
}

#[tokio::test]
async fn a_live_writer_is_never_displaced_and_a_dead_one_is() {
    let (_dir, store) = open();
    let session = store.create("/w", "default").await.unwrap();

    // A real process, which this test started and ends by its own handle.
    let mut child = if cfg!(windows) {
        std::process::Command::new("cmd")
            .args(["/C", "ping -n 30 127.0.0.1 > NUL"])
            .spawn()
            .unwrap()
    } else {
        std::process::Command::new("sleep")
            .arg("30")
            .spawn()
            .unwrap()
    };
    store.claim(session, holder(child.id())).await.unwrap();
    match store.claim(session, holder(std::process::id())).await {
        Err(SessionError::WriterHeld { pid, kind, .. }) => {
            assert_eq!(pid, child.id());
            assert_eq!(kind, "interactive");
        }
        other => panic!("a live holder keeps it: {other:?}"),
    }
    child.kill().unwrap();
    let _ = child.wait();
    store
        .claim(session, holder(std::process::id()))
        .await
        .expect("a dead holder's claim is taken over");
    // Claiming again as the same process is fine; releasing frees it.
    store
        .claim(session, holder(std::process::id()))
        .await
        .unwrap();
    store.release(session).await.unwrap();
}

/// A laptop that slept stops its heartbeat; the holder is still alive, so
/// `orrery --continue` must not take its session from under it.
#[tokio::test]
async fn a_quiet_heartbeat_does_not_free_a_live_holders_claim() {
    let (dir, store) = open();
    let session = store.create("/w", "default").await.unwrap();
    let mut child = if cfg!(windows) {
        std::process::Command::new("cmd")
            .args(["/C", "ping -n 30 127.0.0.1 > NUL"])
            .spawn()
            .unwrap()
    } else {
        std::process::Command::new("sleep")
            .arg("30")
            .spawn()
            .unwrap()
    };
    store.claim(session, holder(child.id())).await.unwrap();
    // An hour of silence, as after a sleep.
    rusqlite::Connection::open(dir.path().join("sessions.db"))
        .unwrap()
        .execute(
            "UPDATE writers SET heartbeat_at = heartbeat_at - 3600000",
            [],
        )
        .unwrap();
    let held = store.claim(session, holder(std::process::id())).await;
    child.kill().unwrap();
    let _ = child.wait();
    assert!(
        matches!(held, Err(SessionError::WriterHeld { .. })),
        "{held:?}"
    );
}
