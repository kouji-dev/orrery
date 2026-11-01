//! The Cloud outbox (platform decision 0013 §4): every local row numbered
//! once, in order; acknowledged, resent from `expected`, forked; and all of
//! it still there after the file is reopened (a node restart).

use orrery_ext_session_sqlite::SqliteSessionStore;
use orrery_ext_session_sqlite::outbox::Outbox;
use orrery_proto::UserInput;
use orrery_session::SessionStore;
use orrery_session::entry::EntryKind;
use orrery_session::turn::{NewTurn, TurnKind};

fn user(text: &str) -> NewTurn {
    NewTurn::new(TurnKind::User {
        by: orrery_proto::Origin::Person,
        input: UserInput::text(text),
    })
}

#[tokio::test]
async fn rows_are_numbered_once_pushed_in_order_and_survive_a_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("sessions.db");
    let store = SqliteSessionStore::open(&db).unwrap();
    let session = store.create("/ws", "default").await.unwrap();
    let root = store.open(session).await.unwrap().root;
    let lease = store.lease(root).await.unwrap();
    store.append(&lease, user("first")).await.unwrap();
    store
        .record(
            session,
            EntryKind::SessionStart {
                workspace: "/ws".into(),
                profile: "default".into(),
                resumed: false,
            },
        )
        .await
        .unwrap();
    let sid = session.to_string();

    let mut out = Outbox::open(&db).unwrap();
    let added = out.enqueue(&sid, "node-1").unwrap();
    // The branch, the turn, the entry (and the turn's settled event, if any).
    assert!(added >= 3, "{added}");
    let first = out.pending(&sid, 100, 1 << 20).unwrap();
    assert_eq!(
        first.iter().map(|p| p.seq).collect::<Vec<_>>(),
        (1..=added as i64).collect::<Vec<_>>()
    );
    assert_eq!(first[0].kind, "branch");
    assert_eq!(first[1].kind, "turn");
    let turn: serde_json::Value = serde_json::from_str(&first[1].body).unwrap();
    assert!(turn["payload"].to_string().contains("first"), "{turn}");
    // Nothing new: nothing added; the numbering is stable.
    assert_eq!(out.enqueue(&sid, "node-1").unwrap(), 0);

    out.set_epoch(&sid, 1).unwrap();
    out.ack(&sid, 2).unwrap();
    assert_eq!(out.pending(&sid, 100, 1 << 20).unwrap()[0].seq, 3);
    // A byte cap still sends one.
    assert_eq!(out.pending(&sid, 100, 1).unwrap().len(), 1);
    // Cloud lost one: resend from it.
    out.resend_from(&sid, 2).unwrap();
    assert_eq!(out.pending(&sid, 100, 1 << 20).unwrap()[0].seq, 2);
    // Cloud says more than this node ever assigned: clamped.
    out.resend_from(&sid, 999).unwrap();
    assert!(out.pending(&sid, 100, 1 << 20).unwrap().is_empty());
    out.resend_from(&sid, 3).unwrap();

    // A later turn gets the next seq, after a reopen (the node restarted).
    drop(out);
    store.append(&lease, user("second")).await.unwrap();
    let mut out = Outbox::open(&db).unwrap();
    let state = out.state(&sid).unwrap().unwrap();
    assert_eq!(
        (state.remote.as_str(), state.epoch, state.acked),
        ("node-1", Some(1), 2)
    );
    out.enqueue(&sid, "node-1").unwrap();
    let again = out.pending(&sid, 100, 1 << 20).unwrap();
    assert_eq!(
        again[0], first[2],
        "the same row, the same body, the same seq"
    );
    assert!(
        again
            .iter()
            .any(|p| p.kind == "turn" && p.body.contains("second"))
    );
    assert_eq!(
        again.last().unwrap().seq,
        out.state(&sid).unwrap().unwrap().assigned
    );

    // Another machine took it: the rest is a fork from acked + 1.
    out.fork(&sid).unwrap();
    out.ack(&sid, 4).unwrap();
    out.fork(&sid).unwrap(); // idempotent
    let state = out.state(&sid).unwrap().unwrap();
    assert_eq!((state.fork_from, state.fork_epoch), (Some(3), Some(1)));
    out.gone(&sid).unwrap();
    assert!(out.state(&sid).unwrap().unwrap().gone);
}

/// A handoff's target rebuilds the session from Cloud's log (decision 0014):
/// the same turns and entries, every row confirmed under the new epoch, and
/// the `handoff` entry the one new row it pushes.
#[tokio::test]
async fn a_kept_log_is_rebuilt_on_another_machine_and_pushes_only_what_is_new() {
    use orrery_ext_session_sqlite::outbox::Kept;
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("sessions.db");
    let store = SqliteSessionStore::open(&db).unwrap();
    let session = store.create("/ws", "default").await.unwrap();
    let root = store.open(session).await.unwrap().root;
    let lease = store.lease(root).await.unwrap();
    store.append(&lease, user("first")).await.unwrap();
    store.append(&lease, user("second")).await.unwrap();
    store
        .record(
            session,
            EntryKind::Command {
                name: "model".into(),
                args: None,
            },
        )
        .await
        .unwrap();
    let sid = session.to_string();
    let mut out = Outbox::open(&db).unwrap();
    out.enqueue(&sid, "node-1").unwrap();
    let sent = out.pending(&sid, 100, 1 << 20).unwrap();
    let log: Vec<Kept> = sent
        .iter()
        .map(|p| Kept {
            seq: p.seq,
            kind: p.kind.clone(),
            body: serde_json::from_str(&p.body).unwrap(),
        })
        .collect();

    let there = tempfile::tempdir().unwrap();
    let db2 = there.path().join("sessions.db");
    let new_id = orrery_proto::SessionId::new();
    let handoff = serde_json::to_vec(&EntryKind::Handoff {
        from: "pc".into(),
        to: "vps".into(),
        by: "orrery".into(),
        epoch: 2,
        via: "bundle".into(),
    })
    .unwrap();
    Outbox::import(
        &db2,
        &new_id.to_string(),
        "node-1",
        2,
        "/elsewhere",
        "default",
        &log,
        Some(("handoff", &handoff)),
    )
    .unwrap();

    let moved = SqliteSessionStore::open(&db2).unwrap();
    let opened = moved.open(new_id).await.unwrap();
    let texts = |turns: &[orrery_session::turn::TurnRow]| {
        turns
            .iter()
            .map(|t| format!("{:?}", t.kind))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        texts(&moved.turns(opened.root).await.unwrap()),
        texts(&store.turns(root).await.unwrap()),
        "the same conversation"
    );
    let kinds: Vec<String> = moved
        .entries(new_id, None)
        .await
        .unwrap()
        .iter()
        .map(|e| e.kind.tag().to_owned())
        .collect();
    assert_eq!(kinds, ["command", "handoff"], "{kinds:?}");

    let mut again = Outbox::open(&db2).unwrap();
    let state = again.state(&new_id.to_string()).unwrap().unwrap();
    assert_eq!(
        (state.epoch, state.acked),
        (Some(2), log.last().unwrap().seq)
    );
    assert_eq!(
        again.enqueue(&new_id.to_string(), "node-1").unwrap(),
        1,
        "only the handoff entry is new"
    );
    let next = again.pending(&new_id.to_string(), 100, 1 << 20).unwrap();
    assert_eq!(next.len(), 1);
    assert_eq!(next[0].seq, log.last().unwrap().seq + 1);
    assert!(next[0].body.contains("\"handoff\""), "{}", next[0].body);
}

/// A node that takes a session over opens its store while its Cloud outbox
/// is writing to the same file (platform decision 0014): the open waits for
/// the other writer, it does not fail `database is locked`.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_store_opens_while_the_outbox_writes_to_the_same_file() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("sessions.db");
    let sid = {
        let store = SqliteSessionStore::open(&db).unwrap();
        store.create("/ws", "default").await.unwrap().to_string()
    };
    let mut out = Outbox::open(&db).unwrap();
    out.enqueue(&sid, "node-1").unwrap();
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let writing = {
        let (stop, sid) = (std::sync::Arc::clone(&stop), sid.clone());
        std::thread::spawn(move || {
            let mut epoch = 0;
            while !stop.load(std::sync::atomic::Ordering::SeqCst) {
                epoch += 1;
                out.set_epoch(&sid, epoch).unwrap();
            }
        })
    };
    let opened: Vec<String> = (0..100)
        .filter_map(|_| SqliteSessionStore::open(&db).err().map(|e| e.to_string()))
        .collect();
    stop.store(true, std::sync::atomic::Ordering::SeqCst);
    writing.join().unwrap();
    assert!(
        opened.is_empty(),
        "{} of 100 opens failed: {:?}",
        opened.len(),
        opened.first()
    );
}
