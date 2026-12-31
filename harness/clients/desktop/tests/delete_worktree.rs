//! Delete of a session New session made a worktree for, with real git in a temp repository: the question says what is
//! in the worktree, the tick is offered only when it may go, and what goes is what was said (`lookAt` and `remove` in
//! `ui/lifecycle.ts`, over `git_in`, what the host runs).

use crate::common;
use crate::common::sessions as store;

use std::{
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU32, Ordering},
    },
};

use common::*;
use nsh_engine::HostCall;
use nsh_testing::Headless;
use serde_json::{Value, json};
use store::*;

const BOTH: &str = "label:Also remove its worktree and branch fix";
const WORKTREE: &str = "label:Also remove its worktree";

/// A repository with one commit and a worktree on `fix` beside it, in a temp folder removed after.
struct Repo(PathBuf);

impl Repo {
    fn new(branch: &str) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let n = NEXT.fetch_add(1, Ordering::SeqCst);
        let at =
            std::env::temp_dir().join(format!("orrery-delete-worktree-{}-{n}", std::process::id()));
        std::fs::create_dir_all(at.join("shop")).unwrap();
        let me = Self(at);
        git(&me.top(), &["init", "-q", "-b", branch]);
        std::fs::write(me.top().join(".gitignore"), ".env\n/ignored\n").unwrap();
        commit(&me.top());
        git(&me.top(), &["worktree", "add", "-q", "-b", "fix", "../fix"]);
        me
    }
    fn top(&self) -> PathBuf {
        self.0.join("shop")
    }
    fn worktree(&self) -> PathBuf {
        self.0.join("fix")
    }
    /// The worktree as a session's row writes it.
    fn dir(&self) -> String {
        self.worktree().to_string_lossy().replace('\\', "/")
    }
    fn has_branch(&self) -> bool {
        !git(&self.top(), &["branch", "--list", "fix"]).is_empty()
    }
}

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn git(folder: &Path, args: &[&str]) -> String {
    let out = std::process::Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@example.test"])
        .args(["-c", "commit.gpgsign=false", "-C"])
        .arg(folder)
        .args(args)
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{args:?}: {err}");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn commit(folder: &Path) {
    git(folder, &["add", "."]);
    git(folder, &["commit", "-qm", "a change"]);
}

/// `orrery.git` as the host answers it, `fix` being a worktree Orrery made.
fn answer(repo_dir: &str, d: &Value) -> Result<Value, String> {
    let args: Vec<String> = serde_json::from_value(d["args"].clone()).unwrap();
    let made = [(repo_dir.to_owned(), "fix".to_owned())];
    orrery_app::fsops::git_in(d["folder"].as_str().unwrap(), &args, &made)
}

/// The session `fix` in the repository's worktree, running, with `more` sessions beside it, and its Delete pressed.
fn asked(node: &Node, repo: &Repo, more: Value) -> (Store, Headless) {
    let dir = repo.dir();
    node.on("git", move |d| answer(&dir, d));
    let made = [(repo.dir(), "fix".to_owned())];
    node.on("worktree", move |d| {
        orrery_app::fsops::worktree_holds(d["folder"].as_str().unwrap(), &made).map(|mut v| {
            v["keys"] = json!([]);
            v
        })
    });
    node.terminals(json!([agent("t-01", "fix", &repo.dir(), "running")]));
    let mut list = vec![
        json!({ "name": "fix", "dir": repo.dir(), "branch": "fix", "run": "claude", "worktree": true }),
    ];
    list.extend(more.as_array().unwrap().clone());
    let (folders, sessions) = homed(json!(list));
    let store = Store::new(node, folders, sessions);
    node.answer(
        "tabs",
        json!({ "tabs": [{ "panes": ["fix"], "shown": true }], "dropped": [] }),
    );
    let mut app = start_desktop(node);
    app.wait_for("label:Tab fix").unwrap();
    act(&mut app, "Delete session…");
    app.wait_for("text:Delete session fix?").unwrap();
    (store, app)
}

/// Presses `item` in the menu of the session's tab.
fn act(app: &mut Headless, item: &str) {
    app.right_click("label:Tab fix").unwrap();
    app.press(&format!("id:menu >> label:{item}")).unwrap();
}

/// The question says why the worktree stays, offers no tick, and Delete leaves it on disk.
fn stays(repo: &Repo, why: &str) {
    let node = Node::new();
    let (store, mut app) = asked(&node, repo, json!([]));
    app.wait_for(why).unwrap();
    no_tick(&app);
    yes(&mut app);
    store.wait(&mut app, "sessionRemove", |_| true);
    assert!(repo.worktree().exists());
    assert!(repo.has_branch());
}

fn no_tick(app: &Headless) {
    for tick in [BOTH, WORKTREE] {
        assert!(app.screen().id(tick).is_err(), "{tick} is offered");
    }
}

fn yes(app: &mut Headless) {
    app.press("text:/^Delete$/").unwrap();
}

#[test]
fn the_tick_removes_the_worktree_and_its_merged_branch() {
    let (node, repo) = (Node::new(), Repo::new("main"));
    std::fs::write(repo.worktree().join(".env"), "KEY=1").unwrap();
    let (store, mut app) = asked(&node, &repo, json!([]));
    app.wait_for("text:1 file that git ignores, such as .env, goes with its worktree for good.")
        .unwrap();
    app.press(BOTH).unwrap();
    assert!(node.calls("request:terminal.close").is_empty());
    yes(&mut app);
    store.wait(&mut app, "sessionRemove", |d| d["name"] == "fix");
    app.wait_for("text:/Removed the worktree and branch fix \\(was [0-9a-f]+\\)/")
        .unwrap();
    assert!(!repo.worktree().exists());
    assert!(!repo.has_branch());
}

#[test]
fn commits_not_merged_keep_the_branch() {
    let (node, repo) = (Node::new(), Repo::new("main"));
    std::fs::write(repo.worktree().join("a.txt"), "a").unwrap();
    commit(&repo.worktree());
    // Another branch has it too: `git branch -d` refuses all the same.
    git(&repo.top(), &["branch", "other", "fix"]);
    let (store, mut app) = asked(&node, &repo, json!([]));
    app.wait_for("text:1 commit of branch fix is not merged, so the branch stays.")
        .unwrap();
    assert!(app.screen().id(BOTH).is_err());
    app.press(WORKTREE).unwrap();
    yes(&mut app);
    store.wait(&mut app, "sessionRemove", |_| true);
    app.wait_for("text:/Removed the worktree$/").unwrap();
    assert!(!repo.worktree().exists());
    assert!(repo.has_branch());
}

#[test]
fn uncommitted_files_offer_no_tick_and_stop_nothing() {
    let (node, repo) = (Node::new(), Repo::new("main"));
    std::fs::write(repo.worktree().join("a.txt"), "a").unwrap();
    let (store, mut app) = asked(&node, &repo, json!([]));
    app.wait_for("text:Its worktree stays: 1 file is not committed.")
        .unwrap();
    no_tick(&app);
    node.never(&mut app, "request:terminal.close", |_| true);
    // Delete still works, and leaves the worktree as the line says.
    yes(&mut app);
    store.wait(&mut app, "sessionRemove", |_| true);
    assert!(repo.worktree().join("a.txt").exists());
    assert!(repo.has_branch());
}

#[test]
fn a_file_written_while_it_stops_asks_again() {
    let (node, repo) = (Node::new(), Repo::new("main"));
    let late = repo.worktree().join("late.txt");
    node.on("request:terminal.close", move |_| {
        std::fs::write(&late, "its last words").unwrap();
        Ok(Value::Null)
    });
    let (store, mut app) = asked(&node, &repo, json!([]));
    app.press(BOTH).unwrap();
    yes(&mut app);
    app.wait_for("text:/fix is stopped. Its worktree changed meanwhile, so nothing was deleted/")
        .unwrap();
    app.wait_for("text:Its worktree stays: 1 file is not committed.")
        .unwrap();
    no_tick(&app);
    store.never(&mut app, "sessionRemove");
    assert!(repo.worktree().join("late.txt").exists());
    assert!(repo.has_branch());
}

#[test]
fn a_repository_with_no_main_and_no_remote() {
    let (node, repo) = (Node::new(), Repo::new("trunk"));
    let (store, mut app) = asked(&node, &repo, json!([]));
    app.press(BOTH).unwrap();
    yes(&mut app);
    store.wait(&mut app, "sessionRemove", |_| true);
    assert!(!repo.worktree().exists());
    assert!(!repo.has_branch());
}

#[test]
fn a_shared_folder_offers_no_tick() {
    let (node, repo) = (Node::new(), Repo::new("main"));
    let inside = format!("{}/src", repo.dir());
    let (_store, mut app) = asked(&node, &repo, json!([{ "name": "tests", "dir": inside }]));
    app.wait_for("text:Its worktree stays: 1 other session works in it.")
        .unwrap();
    no_tick(&app);
    node.never(&mut app, "git", |d| d["args"][0] == "status");
}

#[test]
fn commits_on_no_branch_keep_the_worktree() {
    let repo = Repo::new("main");
    git(&repo.worktree(), &["checkout", "-q", "--detach"]);
    std::fs::write(repo.worktree().join("a.txt"), "a").unwrap();
    commit(&repo.worktree());
    stays(
        &repo,
        "text:Its worktree stays: 1 commit in it is on no branch.",
    );
}

#[test]
fn edits_git_was_told_not_to_look_at_keep_the_worktree() {
    let repo = Repo::new("main");
    git(
        &repo.worktree(),
        &["update-index", "--skip-worktree", ".gitignore"],
    );
    std::fs::write(repo.worktree().join(".gitignore"), "mine\n").unwrap();
    stays(
        &repo,
        "text:/^Its worktree stays: 1 file is marked so that git/",
    );
}

#[test]
fn a_repository_in_an_ignored_folder_keeps_the_worktree() {
    let repo = Repo::new("main");
    let clone = repo.worktree().join("ignored").join("clone");
    std::fs::create_dir_all(&clone).unwrap();
    git(&clone, &["init", "-q"]);
    stays(
        &repo,
        "text:Its worktree stays: ignored/clone in it is a repository of its own.",
    );
}

/// Git for Windows empties the folder a junction leads to.
#[cfg(windows)]
#[test]
fn a_junction_that_leads_outside_keeps_the_worktree() {
    let repo = Repo::new("main");
    let outside = repo.0.join("other");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("kept.txt"), "k").unwrap();
    let made = std::process::Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .args([repo.worktree().join("ignored"), outside.clone()])
        .output()
        .unwrap();
    assert!(made.status.success(), "{made:?}");
    stays(&repo, "text:/^Its worktree stays: ignored in it leads to/");
    assert!(outside.join("kept.txt").exists());
}

/// Merged here, not in the branch it follows: git keeps the branch, and the session goes all the same.
#[test]
fn a_branch_git_will_not_delete_is_said_and_the_session_goes() {
    let (node, repo) = (Node::new(), Repo::new("main"));
    git(&repo.top(), &["branch", "old"]);
    std::fs::write(repo.worktree().join("a.txt"), "a").unwrap();
    commit(&repo.worktree());
    git(&repo.top(), &["merge", "-q", "fix"]);
    git(&repo.top(), &["branch", "--set-upstream-to=old", "fix"]);
    let (store, mut app) = asked(&node, &repo, json!([]));
    app.press(BOTH).unwrap();
    yes(&mut app);
    store.wait(&mut app, "sessionRemove", |_| true);
    app.wait_for("text:/Removed the worktree. Branch fix stays: .*not fully merged/")
        .unwrap();
    assert!(!repo.worktree().exists());
    assert!(repo.has_branch());
}

#[test]
fn while_it_is_removed_it_says_so_and_nothing_starts_or_deletes_it() {
    let (node, repo) = (Node::new(), Repo::new("main"));
    let (store, mut app) = asked(&node, &repo, json!([]));
    app.wait_for(BOTH).unwrap();
    // Git's removal is kept waiting until the test lets it go.
    let held: Arc<Mutex<Option<HostCall>>> = Arc::default();
    let (keep, dir) = (held.clone(), repo.dir());
    node.channel.handle("orrery.git", move |call| {
        if call.data()["args"][1] == "remove" {
            *keep.lock().unwrap() = Some(call);
        } else {
            let answer = answer(&dir, call.data());
            call.reply(answer);
        }
    });
    app.press(BOTH).unwrap();
    yes(&mut app);
    app.wait_for("text:Being deleted").unwrap();
    app.wait_for("text:Removing its worktree…").unwrap();
    assert!(app.screen().id("text:Start session").is_err());
    let closes = node.calls("request:terminal.close").len();
    for item in ["Start session", "Delete session…"] {
        act(&mut app, item);
        app.wait_for("text:/fix is being deleted: wait until that is over/")
            .unwrap();
    }
    assert!(app.screen().id("text:Delete session fix?").is_err());
    assert!(node.calls("request:terminal.open").is_empty());
    assert_eq!(node.calls("request:terminal.close").len(), closes);
    store.never(&mut app, "sessionRemove");
    let call = held.lock().unwrap().take().expect("git was asked");
    let done = answer(&repo.dir(), call.data());
    call.reply(done);
    store.wait(&mut app, "sessionRemove", |_| true);
    assert_eq!(store.calls("sessionRemove").len(), 1);
    assert!(!repo.worktree().exists());
}

/// Windows: a program that still runs there keeps every file, and the line says which folder.
#[cfg(windows)]
#[test]
fn a_program_left_in_the_worktree_keeps_it_whole() {
    let (node, repo) = (Node::new(), Repo::new("main"));
    let (store, mut app) = asked(&node, &repo, json!([]));
    app.wait_for(BOTH).unwrap();
    // As a program opens its folder: nothing else may delete it.
    let held = {
        use std::os::windows::fs::OpenOptionsExt as _;
        std::fs::OpenOptions::new()
            .read(true)
            .share_mode(3)
            .open(repo.worktree().join(".gitignore"))
            .unwrap()
    };
    app.press(BOTH).unwrap();
    yes(&mut app);
    app.wait_for("text:/fix is stopped and kept, and its worktree is whole: a program still uses/")
        .unwrap();
    drop(held);
    store.never(&mut app, "sessionRemove");
    assert!(repo.worktree().join(".gitignore").exists());
    assert!(repo.has_branch());
}
