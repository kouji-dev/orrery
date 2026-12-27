//! The node's half of a handoff: the bundle and its refusals on real git
//! repositories, and two nodes moving one session through a fake Cloud
//! (the control plane's routes, in memory: `cloud/server` tests the real
//! state machine). Fixture data only; no model, no network beyond loopback.

use super::*;
use axum::extract::{Path as UrlPath, State};
use axum::routing::{get, post};
use orrery_harness::session_store::LocalStore;
use orrery_harness::session_store::outbox::Outbox;
use orrery_session::SessionStore;
use orrery_session::turn::{NewTurn, TurnKind};
use std::collections::HashMap;

/// A file's text, whatever line endings this machine's git checks out.
fn read(path: impl AsRef<Path>) -> String {
    std::fs::read_to_string(path).unwrap().replace("\r\n", "\n")
}

fn run(dir: &Path, args: &[&str]) -> String {
    let out = std::process::Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.name=t", "-c", "user.email=t@e"])
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

/// A repository with two committed files.
fn repo(dir: &Path) {
    std::fs::create_dir_all(dir).unwrap();
    run(dir, &["init", "-q", "-b", "main"]);
    std::fs::write(dir.join("a.txt"), "a\n").unwrap();
    std::fs::write(dir.join("b.txt"), "b\n").unwrap();
    run(dir, &["add", "-A"]);
    run(dir, &["commit", "-q", "-m", "first"]);
}

/// The session's worktree on `agent/<session>`, as `sessions.new` makes it.
fn worktree(repo: &Path, root: &Path, session: &str) -> PathBuf {
    let ws = root.join("worktrees").join(session);
    std::fs::create_dir_all(root.join("worktrees")).unwrap();
    run(
        repo,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            &branch_for(session),
            "--",
            &ws.display().to_string(),
            "HEAD",
        ],
    );
    ws
}

/// Work in progress: a change, a deletion, a new untracked file.
fn wip(ws: &Path) {
    std::fs::write(ws.join("a.txt"), "a, changed\n").unwrap();
    std::fs::remove_file(ws.join("b.txt")).unwrap();
    std::fs::create_dir_all(ws.join("src")).unwrap();
    std::fs::write(ws.join("src/new.rs"), "fn main() {}\n").unwrap();
}

const S: &str = "0199f000-aaaa-7bbb-8ccc-0000000000ab";

#[test]
fn an_untracked_env_file_is_refused_naming_the_fix_and_skipping_moves_on() {
    let dir = tempfile::tempdir().unwrap();
    repo(dir.path());
    std::fs::write(dir.path().join(".env.local"), "TOKEN=x\n").unwrap();
    std::fs::write(dir.path().join("notes.md"), "n\n").unwrap();
    let p = plan(dir.path(), Untracked::Include).unwrap();
    assert_eq!(p.untracked, [".env.local", "notes.md"]);
    assert_eq!(p.refused.len(), 1, "{:?}", p.refused);
    let line = p.refused[0].line();
    assert!(
        line.starts_with(".env.local: looks like a secret"),
        "{line}"
    );
    assert!(
        line.contains(".gitignore") && line.contains("--skip-untracked"),
        "{line}"
    );
    // Leaving the untracked files here moves the rest.
    assert!(
        plan(dir.path(), Untracked::Skip)
            .unwrap()
            .refused
            .is_empty()
    );
    // Ignored, it is not even listed.
    std::fs::write(dir.path().join(".gitignore"), ".env*\n").unwrap();
    let p = plan(dir.path(), Untracked::Include).unwrap();
    assert!(
        p.refused.is_empty() && !p.untracked.iter().any(|f| f == ".env.local"),
        "{p:?}"
    );
    for (name, is) in [
        ("id_ed25519", true),
        ("certs/server.pem", true),
        ("credentials.json", true),
        ("src/main.rs", false),
        ("environment.md", false),
    ] {
        assert_eq!(secret(name), is, "{name}");
    }
}

#[test]
fn a_snapshot_never_carries_an_untracked_secret() {
    // A hibernation snapshot includes untracked files without a plan: the
    // secrets still stay out (G77).
    let src = tempfile::tempdir().unwrap();
    let repo_dir = src.path().join("repo");
    repo(&repo_dir);
    let ws = worktree(&repo_dir, &src.path().join("root"), S);
    wip(&ws);
    std::fs::write(
        ws.join(".env.local"),
        "TOKEN=x
",
    )
    .unwrap();
    std::fs::create_dir_all(ws.join("keys")).unwrap();
    std::fs::write(
        ws.join("keys/id_rsa"),
        "key
",
    )
    .unwrap();
    let snap = snapshot(&ws, S, Untracked::Include).unwrap();
    let files = run(&ws, &["ls-tree", "-r", "--name-only", &snap.commit]);
    assert!(files.contains("src/new.rs"), "{files}");
    assert!(
        !files.contains(".env.local") && !files.contains("id_rsa"),
        "{files}"
    );
    assert_eq!(snap.files, 3, "{snap:?}");
    assert!(ws.join(".env.local").exists(), "the file itself stays");
}

#[test]
fn a_bundle_moves_the_tree_and_the_target_has_the_wip_uncommitted_on_the_session_branch() {
    let (src, there) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let repo_dir = src.path().join("repo");
    repo(&repo_dir);
    let ws = worktree(&repo_dir, &src.path().join("root"), S);
    wip(&ws);
    let head = run(&ws, &["rev-parse", "HEAD"]);
    let snap = snapshot(&ws, S, Untracked::Include).unwrap();
    assert_eq!(snap.parent.as_deref(), Some(head.as_str()));
    assert_eq!(snap.files, 3, "{snap:?}");
    // The person's index and branch are as they were.
    assert_eq!(run(&ws, &["rev-parse", "HEAD"]), head);
    assert_eq!(run(&ws, &["diff", "--cached", "--name-only"]), "");
    let file = src.path().join("s.bundle");
    bundle(&ws, S, &snap, &file).unwrap();
    assert!(
        run(&ws, &["for-each-ref", "refs/orrery"]).is_empty(),
        "the ref is not left behind"
    );

    // Another machine, which never saw the repository.
    let meta = json!({ "repo": "/nowhere/on/this/machine", "snapshot": snap.commit, "parent": snap.parent });
    let placed = place(there.path(), S, &meta, &Source::Bundle(&file), None).unwrap();
    let got = &placed.workspace;
    assert_eq!(read(got.join("a.txt")), "a, changed\n");
    assert!(!got.join("b.txt").exists());
    assert_eq!(read(got.join("src/new.rs")), "fn main() {}\n");
    assert_eq!(
        tree_of(got, S, Untracked::Include).unwrap().0,
        snap.tree,
        "the same tree"
    );
    assert_eq!(
        run(got, &["rev-parse", "HEAD"]),
        head,
        "the WIP is not committed"
    );
    assert_eq!(
        run(got, &["rev-parse", "--abbrev-ref", "HEAD"]),
        branch_for(S)
    );
    let status = run(got, &["status", "--porcelain"]);
    assert!(
        status.contains("M a.txt") && status.contains("D b.txt") && status.contains("?? src/"),
        "{status}"
    );
    assert_eq!(placed.repo.as_ref().unwrap().branch, branch_for(S));
}

#[test]
fn coming_back_is_refused_when_the_tree_here_changed_and_overwrites_nothing() {
    let (home, there) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let repo_dir = home.path().join("repo");
    repo(&repo_dir);
    let root = home.path().join("root");
    let ws = worktree(&repo_dir, &root, S);
    wip(&ws);
    // It leaves: the snapshot, and how the worktree was.
    let snap = snapshot(&ws, S, Untracked::Include).unwrap();
    let left = Left {
        session: S.into(),
        workspace: ws.clone(),
        commit: snap.commit.clone(),
        tree: snap.tree.clone(),
        left_at: 1,
        prepared: None,
    };
    run(&ws, &["checkout", "-q", "--detach"]);
    // It works elsewhere and comes back with one more change.
    let file = there.path().join("s.bundle");
    let meta = json!({ "repo": repo_dir.display().to_string(), "snapshot": snap.commit, "parent": snap.parent });
    bundle(&ws, S, &snap, &file).unwrap();
    let away = place(
        &there.path().join("root"),
        S,
        &meta,
        &Source::Bundle(&file),
        None,
    )
    .unwrap();
    std::fs::write(away.workspace.join("c.txt"), "from the cloud\n").unwrap();
    let back = snapshot(&away.workspace, S, Untracked::Include).unwrap();
    run(&away.workspace, &["checkout", "-q", "--detach"]);
    let file2 = there.path().join("back.bundle");
    bundle(&away.workspace, S, &back, &file2).unwrap();
    let meta2 = json!({ "repo": repo_dir.display().to_string(), "snapshot": back.commit, "parent": back.parent });

    // Meanwhile someone edited the worktree here.
    std::fs::write(ws.join("a.txt"), "edited here\n").unwrap();
    let f = place(&root, S, &meta2, &Source::Bundle(&file2), Some(&left)).unwrap_err();
    assert_eq!(f.code, "tree_changed", "{f:?}");
    assert_eq!(f.files, ["a.txt"]);
    assert!(
        f.message.contains("nothing was overwritten"),
        "{}",
        f.message
    );
    assert_eq!(read(ws.join("a.txt")), "edited here\n");

    // As it was left, the move back lands, with the other machine's change.
    std::fs::write(ws.join("a.txt"), "a, changed\n").unwrap();
    let home_again = place(&root, S, &meta2, &Source::Bundle(&file2), Some(&left)).unwrap();
    assert_eq!(home_again.workspace, ws);
    assert_eq!(read(ws.join("c.txt")), "from the cloud\n");
    assert_eq!(tree_of(&ws, S, Untracked::Include).unwrap().0, back.tree);
    assert_eq!(
        run(&ws, &["rev-parse", "--abbrev-ref", "HEAD"]),
        branch_for(S)
    );
}

#[test]
fn the_banner_fits_forty_columns_and_says_who_and_when() {
    let b = banner("vps", "orrery", 14 * 3600 + 5 * 60);
    assert_eq!(b, "Moved to vps by orrery at 14:05 UTC");
    assert!(b.chars().count() <= 40);
}

// ------------------------------------------------------- two nodes, a fake Cloud

#[derive(Default)]
struct Fake {
    jobs: HashMap<String, Value>,
    bundle: Vec<u8>,
    log: Vec<Value>,
    /// The session's kept snapshot (plan 13) and its `meta`.
    snapshot: Option<(Vec<u8>, Value)>,
}
type Shared = Arc<Mutex<Fake>>;

fn edit(c: &Shared, id: &str, f: impl FnOnce(&mut Value)) -> axum::Json<Value> {
    let mut c = c.lock().unwrap();
    let job = c.jobs.get_mut(id).expect("a job");
    f(job);
    axum::Json(job.clone())
}

async fn fake_cloud() -> (String, Shared) {
    let shared: Shared = Arc::default();
    let api = axum::Router::new()
        .route(
            "/node/handoffs/:id",
            get(
                |State(c): State<Shared>, UrlPath(id): UrlPath<String>| async move {
                    axum::Json(c.lock().unwrap().jobs[&id].clone())
                },
            ),
        )
        .route(
            "/node/handoffs/:id/progress",
            post(
                |State(c): State<Shared>,
                 UrlPath(id): UrlPath<String>,
                 axum::Json(b): axum::Json<Value>| async move {
                    edit(&c, &id, |j| j["step"] = b["step"].clone())
                },
            ),
        )
        .route(
            "/node/handoffs/:id/bundle",
            get(|State(c): State<Shared>| async move { c.lock().unwrap().bundle.clone() }).put(
                |State(c): State<Shared>, body: axum::body::Bytes| async move {
                    c.lock().unwrap().bundle = body.to_vec();
                    axum::http::StatusCode::NO_CONTENT
                },
            ),
        )
        .route(
            "/node/handoffs/:id/ready",
            post(
                |State(c): State<Shared>,
                 UrlPath(id): UrlPath<String>,
                 axum::Json(b): axum::Json<Value>| async move {
                    edit(&c, &id, |j| {
                        j["state"] = json!("ready");
                        j["via"] = b["via"].clone();
                        j["meta"] = b["meta"].clone();
                        j["last_seq"] = b["last_seq"].clone();
                    })
                },
            ),
        )
        .route(
            "/node/handoffs/:id/claim",
            post(
                |State(c): State<Shared>, UrlPath(id): UrlPath<String>| async move {
                    edit(&c, &id, |j| {
                        j["state"] = json!("claimed");
                        j["epoch"] = json!(j["from_epoch"].as_i64().unwrap() + 1);
                    })
                },
            ),
        )
        .route(
            "/node/handoffs/:id/done",
            post(
                |State(c): State<Shared>, UrlPath(id): UrlPath<String>| async move {
                    edit(&c, &id, |j| {
                        j["state"] = json!("done");
                        j["step"] = json!(format!(
                            "attached on {}",
                            j["target"]["name"].as_str().unwrap()
                        ));
                    })
                },
            ),
        )
        .route(
            "/node/handoffs/:id/fail",
            post(
                |State(c): State<Shared>,
                 UrlPath(id): UrlPath<String>,
                 axum::Json(b): axum::Json<Value>| async move {
                    edit(&c, &id, |j| {
                        j["state"] = json!("failed");
                        j["code"] = b["code"].clone();
                        j["error"] = b["message"].clone();
                        j["detail"] = b["detail"].clone();
                    })
                },
            ),
        )
        .route(
            "/node/handoffs/:id/refuse",
            post(
                |State(c): State<Shared>,
                 UrlPath(id): UrlPath<String>,
                 axum::Json(b): axum::Json<Value>| async move {
                    edit(&c, &id, |j| {
                        j["state"] = json!("failed");
                        j["code"] = b["code"].clone();
                        j["error"] = b["message"].clone();
                        j["detail"] = b["detail"].clone();
                    })
                },
            ),
        )
        .route(
            "/node/sessions/:id/snapshot",
            get(|State(c): State<Shared>| async move {
                c.lock()
                    .unwrap()
                    .snapshot
                    .clone()
                    .map(|s| s.0)
                    .unwrap_or_default()
            })
            .put(
                |State(c): State<Shared>,
                 axum::extract::Query(q): axum::extract::Query<HashMap<String, String>>,
                 body: axum::body::Bytes| async move {
                    let meta = serde_json::from_str(&q["meta"]).unwrap();
                    c.lock().unwrap().snapshot = Some((body.to_vec(), meta));
                    axum::http::StatusCode::NO_CONTENT
                },
            ),
        )
        .route(
            "/node/sessions/:id/handoff",
            post(|State(c): State<Shared>| async move {
                let j = job("own", ("ma", "pc"), ("mb", "vps"), 1);
                c.lock().unwrap().jobs.insert("own".into(), j.clone());
                axum::Json(j)
            }),
        )
        .route(
            "/node/sessions/:id/log",
            get(|State(c): State<Shared>| async move {
                axum::Json(json!({ "entries": c.lock().unwrap().log.clone(), "next": null }))
            }),
        )
        .with_state(Arc::clone(&shared));
    let app = axum::Router::new().nest("/api/v1", api);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (url, shared)
}

#[derive(Default)]
struct FakeHost {
    root: PathBuf,
    adopted: Mutex<Vec<(HostRecord, String)>>,
    released: Mutex<Vec<String>>,
    /// A container session (no ledger row), as `ContainerMoves` gives it.
    boxed: Mutex<Option<HostRecord>>,
}

impl Host for FakeHost {
    fn root(&self) -> PathBuf {
        self.root.clone()
    }
    fn adopt(&self, record: HostRecord, line: String) {
        self.adopted.lock().unwrap().push((record, line));
    }
    fn release(&self, id: &str, moved: Value) {
        assert_eq!(moved["session"], id, "{moved}");
        self.released.lock().unwrap().push(id.to_owned());
    }
    fn record(&self, id: &str) -> Option<HostRecord> {
        self.boxed.lock().unwrap().clone().filter(|r| r.id == id)
    }
}

/// One node: its directory, its host, its table with the session it holds.
struct Machine {
    node: Arc<Node>,
    host: Arc<FakeHost>,
    sessions: Arc<Sessions>,
}

fn machine(url: &str, dir: &Path) -> Machine {
    let host = Arc::new(FakeHost {
        root: dir.join("root"),
        ..FakeHost::default()
    });
    let sessions = Arc::new(Sessions::new());
    let mut node = Node::new(
        Api::new(url, Arc::new(Mutex::new("ocn".into()))),
        dir.to_path_buf(),
        Arc::clone(&sessions),
        Some(Arc::clone(&host) as Arc<dyn Host>),
    );
    node.flush_for = Duration::from_secs(5);
    Machine {
        node: Arc::new(node),
        host,
        sessions,
    }
}

/// Hold `record` on `m` as the node does: the ledger row and a live hub.
fn hold(m: &Machine, dir: &Path, record: &HostRecord) -> orrery_transport::Hub {
    HostLedger::open(dir).put(record.clone());
    let hub = orrery_transport::Hub::new(&record.id);
    let control: Arc<dyn orrery_transport::listener::ControlHandler> =
        Arc::new(|_: orrery_proto::Request| Ok(Value::Null));
    m.sessions.insert(orrery_transport::node::NodeSession::new(
        record.id.clone(),
        hub.clone(),
        control,
    ));
    hub
}

/// What `cloud_sync` does: every row numbered and confirmed. Returns the kept log.
fn synced(record: &HostRecord, epoch: i64) -> Vec<Value> {
    let mut o = Outbox::open(&record.store.join("sessions.db")).unwrap();
    o.enqueue(&record.kernel, &record.id).unwrap();
    o.set_epoch(&record.kernel, epoch).unwrap();
    let rows = o.pending(&record.kernel, 1000, 64 << 20).unwrap();
    let last = o.state(&record.kernel).unwrap().unwrap().assigned;
    o.ack(&record.kernel, last).unwrap();
    rows.iter()
        .map(|p| json!({ "seq": p.seq, "kind": p.kind, "body": serde_json::from_str::<Value>(&p.body).unwrap() }))
        .collect()
}

fn job(id: &str, from: (&str, &str), to: (&str, &str), epoch: i64) -> Value {
    json!({
        "id": id, "session_id": S, "state": "asked", "from_epoch": epoch, "requested_by": "orrery",
        "source": { "machine_id": from.0, "name": from.1 },
        "target": { "machine_id": to.0, "name": to.1 },
        "untracked": "include",
    })
}

async fn wait_for(cloud: &Shared, id: &str, state: &str) {
    // Up to a minute: it returns as soon as the state is reached, and 10 s ran out when the
    // whole gate ran beside it (three moves stopped at `asked`, harness-v0.5.0's first run).
    for _ in 0..1200 {
        if cloud.lock().unwrap().jobs[id]["state"] == state {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!(
        "job {id} never reached `{state}`: {}",
        cloud.lock().unwrap().jobs[id]
    );
}

fn moved_events(hub: &orrery_transport::Hub) -> Vec<Value> {
    hub.attach(None)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|f| match f.event {
            orrery_agui::AguiEvent::Custom { name, value } if name == MOVED_EVENT => Some(value),
            _ => None,
        })
        .collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_nodes_move_a_session_there_and_back_and_a_crash_mid_move_keeps_it_here() {
    let (url, cloud) = fake_cloud().await;
    let (a_dir, b_dir) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (a, b) = (machine(&url, a_dir.path()), machine(&url, b_dir.path()));

    // A holds the session: a worktree with work in progress, two turns stored.
    let repo_dir = a_dir.path().join("repo");
    repo(&repo_dir);
    let ws = worktree(&repo_dir, &a.host.root, S);
    wip(&ws);
    let store = a_dir.path().join("store");
    std::fs::create_dir_all(&store).unwrap();
    let db = LocalStore::open(store.join("sessions.db")).unwrap();
    let kernel = db
        .create(&ws.display().to_string(), "default")
        .await
        .unwrap();
    let root_branch = db.open(kernel).await.unwrap().root;
    let lease = db.lease(root_branch).await.unwrap();
    for text in ["fix the build", "and the tests"] {
        db.append(
            &lease,
            NewTurn::new(TurnKind::User {
                by: orrery_proto::Origin::Person,
                input: orrery_proto::UserInput::text(text),
            }),
        )
        .await
        .unwrap();
    }
    let record = HostRecord {
        id: S.into(),
        kernel: kernel.to_string(),
        prepared: Prepared {
            workspace: ws.clone(),
            source: Some(repo_dir.clone()),
            repo: Some(orrery_transport::node::RepoInfo {
                repo: repo_dir.display().to_string(),
                branch: branch_for(S),
                workspace: ws.display().to_string(),
            }),
            made: true,
            profile: Some("default".into()),
            cwd: None,
        },
        agent: "default".into(),
        store: store.clone(),
        ran: true,
        ..HostRecord::default()
    };
    let a_hub = hold(&a, a_dir.path(), &record);
    cloud.lock().unwrap().log = synced(&record, 1);

    // 1. A crash mid-move: the target never finishes, Cloud fails the job
    //    (its deadline), and the session is A's as it was.
    cloud
        .lock()
        .unwrap()
        .jobs
        .insert("h0".into(), job("h0", ("ma", "pc"), ("mb", "vps"), 1));
    let giving = {
        let (node, j) = (
            Arc::clone(&a.node),
            cloud.lock().unwrap().jobs["h0"].clone(),
        );
        tokio::spawn(async move { node.give(&j).await })
    };
    wait_for(&cloud, "h0", "ready").await;
    assert_eq!(
        run(&ws, &["status", "--porcelain", "--branch"])
            .lines()
            .next()
            .unwrap(),
        "## HEAD (no branch)",
        "detached while it moves"
    );
    let _ = edit(&cloud, "h0", |j| {
        j["state"] = json!("failed");
        j["error"] = json!("timed out while vps was taking the session over; it went back to pc");
    });
    giving.await.unwrap();
    assert_eq!(
        run(&ws, &["rev-parse", "--abbrev-ref", "HEAD"]),
        branch_for(S),
        "back on its branch"
    );
    assert_eq!(
        read(ws.join("a.txt")),
        "a, changed\n",
        "the work is untouched"
    );
    assert!(a.host.released.lock().unwrap().is_empty());
    assert!(moved_events(&a_hub).is_empty());

    // 2. The move: same tree, same history, the cursor's epoch one up.
    cloud
        .lock()
        .unwrap()
        .jobs
        .insert("h1".into(), job("h1", ("ma", "pc"), ("mb", "vps"), 1));
    let giving = {
        let (node, j) = (
            Arc::clone(&a.node),
            cloud.lock().unwrap().jobs["h1"].clone(),
        );
        tokio::spawn(async move { node.give(&j).await })
    };
    wait_for(&cloud, "h1", "ready").await;
    // While it moves, a prompt or a command here is refused (`moving`), never forked.
    assert_eq!(a.node.moving_to(&a_hub).as_deref(), Some("vps"));
    let ready = cloud.lock().unwrap().jobs["h1"].clone();
    let kept = cloud.lock().unwrap().log.len();
    assert_eq!(
        ready["last_seq"], kept,
        "the whole log is in Cloud before the move"
    );
    b.node.take(&ready).await;
    let done = cloud.lock().unwrap().jobs["h1"].clone();
    assert_eq!(done["state"], "done", "{done}");
    giving.await.unwrap();

    let (moved, line) = b.host.adopted.lock().unwrap()[0].clone();
    assert!(
        line.starts_with("Moved here from pc by orrery at "),
        "{line}"
    );
    assert_eq!(
        moved.prepared.profile.as_deref(),
        Some("default"),
        "it was named, so its rules are a named profile's there too"
    );
    let there = &moved.prepared.workspace;
    let snap_tree = tree_of(&ws, S, Untracked::Include).unwrap().0;
    assert_eq!(
        tree_of(there, S, Untracked::Include).unwrap().0,
        snap_tree,
        "the same tree"
    );
    assert_eq!(
        run(there, &["rev-parse", "--abbrev-ref", "HEAD"]),
        branch_for(S)
    );
    let copy = LocalStore::open(moved.store.join("sessions.db")).unwrap();
    let opened = copy.open(moved.kernel.parse().unwrap()).await.unwrap();
    let said = |rows: Vec<orrery_session::turn::TurnRow>| {
        rows.iter()
            .map(|t| format!("{:?}", t.kind))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        said(copy.turns(opened.root).await.unwrap()),
        said(db.turns(root_branch).await.unwrap()),
        "the same history"
    );
    let state = Outbox::open(&moved.store.join("sessions.db"))
        .unwrap()
        .state(&moved.kernel)
        .unwrap()
        .unwrap();
    assert_eq!(state.epoch, Some(2), "the cursor's epoch");
    assert_eq!(state.acked, kept as i64, "nothing pushed twice");
    let handed = copy.entries(opened.session, None).await.unwrap();
    assert!(handed.iter().any(|e| matches!(&e.kind, orrery_session::entry::EntryKind::Handoff { from, to, by, epoch: 2, .. } if from == "ma" && to == "mb" && by == "orrery")), "{handed:?}");
    // A told its clients, and let the session go.
    let told = moved_events(&a_hub);
    assert_eq!(told.len(), 1, "{told:?}");
    assert_eq!(
        (told[0]["machine"].as_str(), told[0]["epoch"].as_i64()),
        (Some("mb"), Some(2))
    );
    assert_eq!(*a.host.released.lock().unwrap(), [S.to_owned()]);
    assert_eq!(
        a.node.moving_to(&a_hub),
        None,
        "no longer moving once it left"
    );
    let left = read_left(a_dir.path());
    assert_eq!(left.len(), 1);
    assert!(
        left[0].left_at > 0 && left[0].prepared.as_ref().is_some_and(|p| p.workspace == ws),
        "{left:?}"
    );

    // 3. The move back is refused while A's worktree changed since it left.
    let b_hub = hold(&b, b_dir.path(), &moved);
    let _ = b_hub;
    std::fs::write(there.join("c.txt"), "from vps\n").unwrap();
    cloud.lock().unwrap().log = synced(&moved, 2);
    cloud
        .lock()
        .unwrap()
        .jobs
        .insert("h2".into(), job("h2", ("mb", "vps"), ("ma", "pc"), 2));
    std::fs::write(ws.join("a.txt"), "edited on pc meanwhile\n").unwrap();
    let giving = {
        let (node, j) = (
            Arc::clone(&b.node),
            cloud.lock().unwrap().jobs["h2"].clone(),
        );
        tokio::spawn(async move { node.give(&j).await })
    };
    wait_for(&cloud, "h2", "ready").await;
    let ready = cloud.lock().unwrap().jobs["h2"].clone();
    a.node.take(&ready).await;
    let failed = cloud.lock().unwrap().jobs["h2"].clone();
    assert_eq!(
        (failed["state"].as_str(), failed["code"].as_str()),
        (Some("failed"), Some("tree_changed")),
        "{failed}"
    );
    assert_eq!(failed["detail"]["files"], json!(["a.txt"]));
    giving.await.unwrap();
    assert_eq!(
        read(ws.join("a.txt")),
        "edited on pc meanwhile\n",
        "nothing overwritten"
    );
    assert!(
        b.host.released.lock().unwrap().is_empty(),
        "the session stays on vps"
    );
    assert_eq!(
        run(there, &["rev-parse", "--abbrev-ref", "HEAD"]),
        branch_for(S),
        "and on its branch there"
    );

    // 4. A's worktree is kept for the move back until `node.retain_days`,
    //    then removed; never while it holds work done since it left.
    let now = unix_now();
    sweep_left(a_dir.path(), 3600, now);
    assert!(ws.exists(), "kept inside the retention");
    sweep_left(a_dir.path(), 3600, now + 7200);
    assert!(ws.exists(), "changed since it left: kept");
    std::fs::write(ws.join("a.txt"), "a, changed\n").unwrap();
    sweep_left(a_dir.path(), 3600, now + 7200);
    assert!(!ws.exists(), "removed past it");
    assert!(read_left(a_dir.path()).is_empty());
    // vps's worktree of the same repository stays listed; pc's is gone.
    let slashed = |p: &Path| p.display().to_string().replace('\\', "/").to_lowercase();
    assert!(
        !run(&repo_dir, &["worktree", "list"])
            .replace('\\', "/")
            .to_lowercase()
            .contains(&slashed(&ws)),
        "and off the repository's worktrees"
    );
}

/// An offline source's session taken over (`via = "none"`): the workspace
/// did not move, and the line says what the target starts from instead.
#[test]
fn an_offline_takeover_says_the_workspace_did_not_move_and_where_it_starts() {
    let home = tempfile::tempdir().unwrap();
    let origin = home.path().join("origin");
    repo(&origin);
    run(&origin, &["branch", &branch_for(S)]);
    let mirror = home.path().join("mirror");
    run(
        home.path(),
        &[
            "clone",
            "-q",
            &origin.display().to_string(),
            &mirror.display().to_string(),
        ],
    );
    let root = home.path().join("root");
    let meta = json!({ "repo": mirror.display().to_string() });
    let (p, said) = place_offline(&root, S, &meta, "pc");
    assert_eq!(
        said,
        format!(
            "workspace not moved: pc was offline; its last pushed state is on branch {}",
            branch_for(S)
        )
    );
    assert_eq!(read(p.workspace.join("a.txt")), "a\n");
    assert_eq!(
        run(&p.workspace, &["rev-parse", "--abbrev-ref", "HEAD"]),
        branch_for(S)
    );
    // No repository known: an empty workspace, and the line says so.
    let (p, said) = place_offline(&home.path().join("root2"), S, &json!({}), "pc");
    assert!(
        said.starts_with(
            "workspace not moved: pc was offline, and its repository is not known here"
        ),
        "{said}"
    );
    assert!(p.workspace.join(".git").exists());
}

/// A session id of its own: the tests run at once, and a snapshot's
/// temporary index is named after its session.
const C: &str = "0199f000-aaaa-7bbb-8ccc-0000000000cd";

/// Session ids of their own (the tests run at once).
const K: &str = "0199f000-aaaa-7bbb-8ccc-0000000000ef";
const K2: &str = "0199f000-aaaa-7bbb-8ccc-0000000000f0";

/// An offline source's job as Cloud opens it when it keeps a snapshot.
fn snapshot_job(id: &str, session: &str, meta: Value) -> Value {
    json!({
        "id": id, "session_id": session, "state": "ready", "from_epoch": 1, "requested_by": "web",
        "via": "snapshot", "meta": meta,
        "source": { "machine_id": "ma", "name": "pc" },
        "target": { "machine_id": "mb", "name": "vps" },
    })
}

/// Plan 13: a hibernated session's snapshot is kept in Cloud, and a machine
/// taking the session over from its offline source starts from it, saying
/// so; a snapshot that does not apply there falls back to the offline start.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_kept_snapshot_is_uploaded_and_an_offline_takeover_starts_from_it() {
    let (url, cloud) = fake_cloud().await;
    let (a_dir, b_dir) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (a, b) = (machine(&url, a_dir.path()), machine(&url, b_dir.path()));
    let repo_dir = a_dir.path().join("repo");
    repo(&repo_dir);
    let ws = worktree(&repo_dir, &a.host.root, K);
    wip(&ws);

    // What the node does past `hibernate_hours`: bundle, then keep it in Cloud.
    let snap = snapshot(&ws, K, Untracked::Include).unwrap();
    let file = a_dir.path().join("snapshot.bundle");
    bundle(&ws, K, &snap, &file).unwrap();
    let prepared = Prepared {
        workspace: ws.clone(),
        repo: Some(orrery_transport::node::RepoInfo {
            repo: "/nowhere/on/this/machine".into(),
            branch: branch_for(K),
            workspace: ws.display().to_string(),
        }),
        ..Prepared::default()
    };
    let m = meta(&ws, &snap, &prepared, "default", None);
    a.node.keep_snapshot(K, &file, &m).await.unwrap();
    let (kept, mut kept_meta) = cloud.lock().unwrap().snapshot.clone().unwrap();
    assert_eq!(kept, std::fs::read(&file).unwrap());
    assert_eq!(kept_meta["snapshot"], json!(snap.commit), "{kept_meta}");
    assert_eq!(kept_meta["parent"], json!(snap.parent));

    // pc is offline; vps takes the session over from the snapshot and the log.
    cloud.lock().unwrap().log = vec![
        json!({ "seq": 1, "kind": "branch", "body": { "id": "0199f000-aaaa-7bbb-8ccc-0000000000b1", "parent_branch": null } }),
    ];
    kept_meta["snapshot_at"] = json!(unix_now() - 3 * 3600);
    let j = snapshot_job("h1", K, kept_meta.clone());
    cloud.lock().unwrap().jobs.insert("h1".into(), j.clone());
    b.node.take(&j).await;
    let done = cloud.lock().unwrap().jobs["h1"].clone();
    assert_eq!(done["state"], "done", "{done}");
    let (moved, line) = b.host.adopted.lock().unwrap()[0].clone();
    assert!(
        line.ends_with(
            "pc was offline: starting from its workspace as snapshotted 3 h ago, kept in Cloud"
        ),
        "{line}"
    );
    let there = &moved.prepared.workspace;
    assert_eq!(
        tree_of(there, K, Untracked::Include).unwrap().0,
        snap.tree,
        "the snapshot's tree"
    );
    assert_eq!(
        run(there, &["rev-parse", "--abbrev-ref", "HEAD"]),
        branch_for(K)
    );
    let copy = LocalStore::open(moved.store.join("sessions.db")).unwrap();
    let opened = copy.open(moved.kernel.parse().unwrap()).await.unwrap();
    let handed = copy.entries(opened.session, None).await.unwrap();
    assert!(
        handed.iter().any(|e| matches!(&e.kind, orrery_session::entry::EntryKind::Handoff { via, .. } if via == "snapshot")),
        "{handed:?}"
    );

    // A snapshot whose commit is not in its bundle: the offline start, and why.
    kept_meta["snapshot"] = json!("0000000000000000000000000000000000000001");
    let j = snapshot_job("h2", K2, kept_meta);
    cloud.lock().unwrap().jobs.insert("h2".into(), j.clone());
    b.node.take(&j).await;
    assert_eq!(cloud.lock().unwrap().jobs["h2"]["state"], "done");
    let (_, line) = b.host.adopted.lock().unwrap()[1].clone();
    assert!(
        line.contains("the snapshot Cloud keeps did not apply here (")
            && line.contains("workspace not moved: pc was offline"),
        "{line}"
    );
}

/// Plan 12 step 3's gap: a container session (Docker's or a pod's) moves
/// as a host session does. It has no ledger row: the host gives it stopped,
/// its clone (or its pod's workspace copied out) and its `serve`'s store.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_container_session_moves_from_its_clone_and_its_serves_store() {
    let (url, cloud) = fake_cloud().await;
    let (a_dir, b_dir) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (a, b) = (machine(&url, a_dir.path()), machine(&url, b_dir.path()));
    let repo_dir = a_dir.path().join("repo");
    repo(&repo_dir);
    // A container node's clone of its own (decision 0046 §2), work in progress.
    let ws = a.host.root.join("clones").join(C);
    std::fs::create_dir_all(a.host.root.join("clones")).unwrap();
    run(
        &a.host.root,
        &[
            "clone",
            "-q",
            "--local",
            "--",
            &repo_dir.display().to_string(),
            &ws.display().to_string(),
        ],
    );
    run(&ws, &["checkout", "-q", "-b", &branch_for(C)]);
    wip(&ws);
    // Its `serve`'s store, in `container-state/<id>`.
    let store = a_dir.path().join("container-state").join(C);
    std::fs::create_dir_all(&store).unwrap();
    let db = LocalStore::open(store.join("sessions.db")).unwrap();
    let kernel = db.create("/work", "default").await.unwrap();
    let root_branch = db.open(kernel).await.unwrap().root;
    let lease = db.lease(root_branch).await.unwrap();
    db.append(
        &lease,
        NewTurn::new(TurnKind::User {
            by: orrery_proto::Origin::Person,
            input: orrery_proto::UserInput::text("in the container"),
        }),
    )
    .await
    .unwrap();
    let record = HostRecord {
        id: C.into(),
        kernel: kernel.to_string(),
        prepared: Prepared {
            workspace: ws.clone(),
            repo: Some(orrery_transport::node::RepoInfo {
                repo: repo_dir.display().to_string(),
                branch: branch_for(C),
                workspace: ws.display().to_string(),
            }),
            made: true,
            ..Prepared::default()
        },
        agent: "default".into(),
        store: store.clone(),
        ran: true,
        ..HostRecord::default()
    };
    *a.host.boxed.lock().unwrap() = Some(record.clone());
    // On the table, not in the ledger.
    let hub = orrery_transport::Hub::new(C);
    let control: Arc<dyn orrery_transport::listener::ControlHandler> =
        Arc::new(|_: orrery_proto::Request| Ok(Value::Null));
    a.sessions.insert(orrery_transport::node::NodeSession::new(
        C,
        hub.clone(),
        control,
    ));
    cloud.lock().unwrap().log = synced(&record, 1);

    cloud.lock().unwrap().jobs.insert("c1".into(), {
        let mut j = job("c1", ("ma", "vps"), ("mb", "pc"), 1);
        j["session_id"] = json!(C);
        j
    });
    let giving = {
        let (node, j) = (
            Arc::clone(&a.node),
            cloud.lock().unwrap().jobs["c1"].clone(),
        );
        tokio::spawn(async move { node.give(&j).await })
    };
    wait_for(&cloud, "c1", "ready").await;
    let ready = cloud.lock().unwrap().jobs["c1"].clone();
    b.node.take(&ready).await;
    assert_eq!(cloud.lock().unwrap().jobs["c1"]["state"], "done");
    giving.await.unwrap();
    let (moved, _) = b.host.adopted.lock().unwrap()[0].clone();
    assert_eq!(
        tree_of(&moved.prepared.workspace, C, Untracked::Include)
            .unwrap()
            .0,
        tree_of(&ws, C, Untracked::Include).unwrap().0,
        "the container's tree, work in progress and all"
    );
    let copy = LocalStore::open(moved.store.join("sessions.db")).unwrap();
    let opened = copy.open(moved.kernel.parse().unwrap()).await.unwrap();
    assert_eq!(
        copy.turns(opened.root).await.unwrap().len(),
        1,
        "the serve's history"
    );
    assert_eq!(*a.host.released.lock().unwrap(), [C.to_owned()]);
    assert_eq!(moved_events(&hub).len(), 1, "its clients told");
}

/// `/handoff` in the session itself (the TUI's flow): that flow is the
/// session's run in flight, and it waits for the move. The source must not
/// wait for the run to end first, or it waits for itself until the deadline.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_session_asking_for_its_own_move_is_not_held_for_its_own_run() {
    let (url, cloud) = fake_cloud().await;
    let dir = tempfile::tempdir().unwrap();
    let a = machine(&url, dir.path());
    let repo_dir = dir.path().join("repo");
    repo(&repo_dir);
    let ws = worktree(&repo_dir, &a.host.root, S);
    let store = dir.path().join("store");
    std::fs::create_dir_all(&store).unwrap();
    let db = LocalStore::open(store.join("sessions.db")).unwrap();
    let kernel = db
        .create(&ws.display().to_string(), "default")
        .await
        .unwrap();
    let record = HostRecord {
        id: S.into(),
        kernel: kernel.to_string(),
        prepared: Prepared {
            workspace: ws.clone(),
            source: Some(repo_dir.clone()),
            repo: None,
            made: true,
            profile: None,
            cwd: None,
        },
        agent: "default".into(),
        store,
        ran: true,
        ..HostRecord::default()
    };
    let hub = hold(&a, dir.path(), &record);
    cloud.lock().unwrap().log = synced(&record, 1);
    hub.publish_agui(vec![orrery_agui::AguiEvent::RunStarted {
        thread_id: S.into(),
        run_id: "the-handoff-flow".into(),
    }]);
    assert_eq!(a.sessions.get(S).unwrap().state(), "running");

    let asked = a
        .node
        .ask(S, "vps", Some(Untracked::Include), "orrery")
        .await
        .unwrap();
    let giving = {
        let node = Arc::clone(&a.node);
        tokio::spawn(async move { node.give(&asked).await })
    };
    wait_for(&cloud, "own", "ready").await;
    let _ = edit(&cloud, "own", |j| j["state"] = json!("failed"));
    giving.await.unwrap();
}
