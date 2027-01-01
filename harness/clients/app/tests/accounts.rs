//! The person's accounts of an agent, through the window's own calls. No agent runs: a script stands for one, whose
//! `auth status` says yes when the folder it is given holds `signed-in` (always, when `mixed` lies beside the script; it
//! fails with no answer, when `lost` does). It
//! prints a word that must be kept nowhere, and notes the folder and the names of the variables it saw. One Orrery home at
//! a time, since the app reads it from its environment. A second script gives the keys, and no key here is a real one: each
//! begins with `planted`.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use nsh_engine::{EngineConfig, HostChannel};
use nsh_testing::Headless;
use orrery_app::account_key::LIMIT;
use orrery_app::accounts;
use orrery_app::host::Core;
use orrery_app::node::Node;
use parking_lot::{Mutex, MutexGuard};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt as _, AsyncWriteExt as _, BufReader};

const PRINTED: &str = "someone@example.test";

const MANIFEST: &str = r#"api = "orrery-ext/2"
runtime = "none"

[extension]
id = "standin"
version = "0.1.0"

[[provides.launchers]]
id      = "standin"
title   = "Stand In"
command = "./standin.cmd"

[provides.accounts.standin]
folder = "STANDIN_DIR"
usual  = "~/.standin-of-a-test"
ready  = ["auth", "status"]
signed-out = '"in": false'
unset  = ["STANDIN_KEY"]

[requires]
spawn = ["./standin.cmd"]
"#;

const CMD: &str = "@echo off\r
echo someone@example.test\r
>>\"%~dp0seen\" echo %STANDIN_DIR%\r
if defined STANDIN_KEY >>\"%~dp0seen\" echo STANDIN_KEY\r
if defined ORRERY_SESSION >>\"%~dp0seen\" echo ORRERY_SESSION\r
if exist \"%~dp0mixed\" exit /b 0\r
if exist \"%STANDIN_DIR:/=\\%\\signed-in\" exit /b 0\r
if not exist \"%~dp0lost\" echo {\"in\":false}\r
exit /b 1\r
";

const SH: &str = r#"#!/bin/sh
here=$(dirname "$0")
echo someone@example.test
echo "$STANDIN_DIR" >>"$here/seen"
[ -z "$STANDIN_KEY" ] || echo STANDIN_KEY >>"$here/seen"
[ -z "$ORRERY_SESSION" ] || echo ORRERY_SESSION >>"$here/seen"
[ -e "$here/mixed" ] && exit 0
[ -e "$STANDIN_DIR/signed-in" ] && exit 0
[ -e "$here/lost" ] || echo '{"in":false}'
exit 1
"#;

/// What gives keys, in place of `gh`: it notes its words, its folder and the variables of Orrery's it has in
/// `<first word>.given` (one file each: several run at once, and Windows lets one write), then says what lies beside it in
/// `<first word>.out` and `.err`, fails when `.fail` is there and never ends when `.hang` is.
const GIVER_CMD: &str = "@echo off\r
>>\"%~dp0%~1.given\" echo word %~1\r
>>\"%~dp0%~1.given\" echo word %~2\r
>>\"%~dp0%~1.given\" echo cwd %CD%\r
set ORRERY_ >>\"%~dp0%~1.given\" 2>nul\r
if exist \"%~dp0%~1.hang\" ping -n 60 127.0.0.1 >nul\r
if exist \"%~dp0%~1.out\" type \"%~dp0%~1.out\"\r
if exist \"%~dp0%~1.err\" type \"%~dp0%~1.err\" 1>&2\r
if exist \"%~dp0%~1.fail\" exit /b 1\r
exit /b 0\r
";

const GIVER_SH: &str = r#"#!/bin/sh
here=$(dirname "$0")
echo "word $1" >>"$here/$1.given"
echo "word $2" >>"$here/$1.given"
echo "cwd $(pwd)" >>"$here/$1.given"
env | grep '^ORRERY_' >>"$here/$1.given"
[ -e "$here/$1.hang" ] && sleep 60
[ -e "$here/$1.out" ] && cat "$here/$1.out"
[ -e "$here/$1.err" ] && cat "$here/$1.err" >&2
[ -e "$here/$1.fail" ] && exit 1
exit 0
"#;

const SHELL: &str = r#"import { host, signal, Text } from "nsh";
const calls: [string, unknown][] = CALLS;
export default function Shell() {
  const said = signal("asking");
  (async () => {
    const out: unknown[] = [];
    for (const [name, data] of calls)
      out.push(await host.call(name, data).then((v: unknown) => ({ ok: v ?? null }), (e: any) => ({ no: String(e?.message ?? e) })));
    host.post("test.done", out);
    said.set("done");
  })();
  return <Text>{said()}</Text>;
}
"#;

struct World {
    dir: tempfile::TempDir,
    core: Core,
    rt: tokio::runtime::Runtime,
    /// The accounts the desktop was told of, and whether they came or went.
    told: Arc<Mutex<Vec<(String, bool)>>>,
    _one: MutexGuard<'static, ()>,
}

fn world() -> World {
    world_of("STANDIN_DIR")
}

/// The world of an agent whose folder is in the variable `folder`.
fn world_of(folder: &str) -> World {
    world_from(folder, MANIFEST)
}

/// The world of an agent whose sign-in does not move: each account has its key in `STANDIN_TOKEN`.
fn keyed_world() -> World {
    let ready = "ready  = [\"auth\", \"status\"]\nsigned-out = '\"in\": false'\n";
    let key = "key = \"STANDIN_TOKEN\"\nkey-example = \"$WORK_KEY\"\n";
    assert!(MANIFEST.contains(ready));
    let w = world_from("STANDIN_DIR", &MANIFEST.replace(ready, key));
    let giver = w.at("giver.cmd");
    std::fs::write(&giver, if cfg!(windows) { GIVER_CMD } else { GIVER_SH }).unwrap();
    runs(&giver);
    w
}

/// Makes `script` a program.
fn runs(script: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(script, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    assert!(script.is_file());
}

fn world_from(folder: &str, manifest: &str) -> World {
    static ONE: Mutex<()> = Mutex::new(());
    let one = ONE.lock();
    let dir = tempfile::tempdir().unwrap();
    let ext = dir.path().join("home/extensions/standin");
    std::fs::create_dir_all(&ext).unwrap();
    std::fs::create_dir_all(dir.path().join("ws")).unwrap();
    let named = |text: &str| text.replace("STANDIN_DIR", folder);
    std::fs::write(ext.join("orrery.toml"), named(manifest)).unwrap();
    let script = ext.join("standin.cmd");
    std::fs::write(&script, named(if cfg!(windows) { CMD } else { SH })).unwrap();
    runs(&script);
    // SAFETY: the tests of this file hold `ONE`.
    unsafe {
        std::env::set_var("ORRERY_HOME", dir.path().join("home"));
        // No launcher that came with a build of this machine.
        std::env::set_var("ORRERY_HARNESS_BIN", dir.path().join("none"));
        std::env::set_var("ORRERY_SESSION", "s-outer");
        std::env::set_var("STANDIN_KEY", "a-key");
        for name in [folder, "STANDIN_TOKEN", "WORK_KEY"] {
            std::env::remove_var(name);
        }
    }
    // An answer of the test before, for another folder of the same name.
    orrery_app::extensions::forget_detected();
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    let core = Core::new(rt.handle().clone(), dir.path().join("ws"));
    core.serve_shell();
    let told: Arc<Mutex<Vec<(String, bool)>>> = Arc::default();
    let heard = Arc::clone(&told);
    let hear =
        move |a: &orrery_config::ade::Account, there| heard.lock().push((a.name.clone(), there));
    accounts::serve(&core, Arc::new(hear));
    World {
        dir,
        core,
        rt,
        told,
        _one: one,
    }
}

impl World {
    fn at(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    fn file(&self) -> PathBuf {
        self.at("home/config-ade.toml")
    }

    /// The folder `name` as the person writes it.
    fn typed(&self, name: &str) -> String {
        self.at(name).display().to_string()
    }

    /// A file with the account `Work` in the folder `work`, which is made when `there`.
    fn work(&self, there: bool) {
        if there {
            std::fs::create_dir(self.at("work")).unwrap();
        }
        let row = format!(
            "# mine\n[[new-session.accounts]]\nagent = \"standin\"\nname = \"Work\"\nfolder = '{}'\n",
            self.typed("work")
        );
        std::fs::write(self.file(), row).unwrap();
    }

    /// The command of the script that gives keys, asked for `what`.
    fn giver(&self, what: &str) -> Value {
        json!([self.typed("giver.cmd"), what, "two words $HOME"])
    }

    /// What that script says for `what`: on its output, on its error output, and whether it fails.
    fn gives(&self, what: &str, out: &str, err: &str, fails: bool) {
        std::fs::write(self.at(&format!("{what}.out")), out).unwrap();
        std::fs::write(self.at(&format!("{what}.err")), err).unwrap();
        let fail = self.at(&format!("{what}.fail"));
        if fails {
            std::fs::write(fail, "").unwrap();
        } else {
            let _ = std::fs::remove_file(fail);
        }
    }

    /// What the script noted since the last look: nothing when it did not run.
    fn given(&self) -> Vec<String> {
        let mut lines = Vec::new();
        for file in std::fs::read_dir(self.dir.path()).unwrap().flatten() {
            let file = file.path();
            if file.extension().is_some_and(|e| e == "given") {
                let text = std::fs::read_to_string(&file).unwrap();
                lines.extend(text.lines().map(|l| l.trim_end().to_owned()));
                std::fs::remove_file(file).unwrap();
            }
        }
        lines
    }

    /// Adds the account `name` to the file by hand, in a folder of that name which is there; `key` as in the file.
    fn keyed(&self, name: &str, key: &Value) {
        std::fs::create_dir_all(self.at(name)).unwrap();
        let mut text = std::fs::read_to_string(self.file()).unwrap_or_default();
        text += &format!(
            "[[new-session.accounts]]\nagent = \"standin\"\nname = \"{name}\"\nfolder = '{}'\nkey = {key}\n",
            self.typed(name)
        );
        std::fs::write(self.file(), text).unwrap();
    }

    fn beside_script(&self, name: &str) -> PathBuf {
        self.at("home/extensions/standin").join(name)
    }

    /// What the script noted since the last look.
    fn seen(&self) -> Vec<String> {
        let file = self.beside_script("seen");
        let text = std::fs::read_to_string(&file).unwrap_or_default();
        let _ = std::fs::remove_file(file);
        text.lines().map(|l| l.trim_end().to_owned()).collect()
    }

    /// The calls, one after the other: each its answer, or its refusal read.
    fn calls(&self, calls: &Value) -> Vec<Result<Value, Value>> {
        let ui = self.at("ui");
        std::fs::create_dir_all(ui.join("views")).unwrap();
        std::fs::write(
            ui.join("views/panel.tsx"),
            SHELL.replace("CALLS", &calls.to_string()),
        )
        .unwrap();
        let channel = HostChannel::clone(&self.core.shell);
        let (tx, rx) = std::sync::mpsc::channel::<Value>();
        channel.handle("test.done", move |call| {
            let _ = tx.send(call.data().clone());
        });
        let mut config = EngineConfig::new(
            orrery_app::bundles::view(&ui, "views/panel.tsx")
                .expect("it compiles")
                .with_policy(orrery_app::bundles::policy(
                    r#"{ "host": ["orrery.*", "test.*"] }"#,
                )),
        );
        config.host = channel;
        config.ui_sets = vec![nsh_base::registry()];
        config.viewport = nsh_core::Size::new(nsh_core::Points(400.0), nsh_core::Points(200.0));
        let mut app = Headless::start(config).expect("the script starts");
        app.wait_for("text:done").unwrap();
        let out = rx.recv_timeout(Duration::from_secs(5)).unwrap();
        out.as_array()
            .unwrap()
            .iter()
            .map(|r| match r["no"].as_str() {
                None => Ok(r["ok"].clone()),
                Some(no) => {
                    let json = &no[no.find('{').unwrap_or(0)..];
                    Err(serde_json::from_str(json).unwrap_or_else(|_| json!(no)))
                }
            })
            .collect()
    }

    fn call(&self, name: &str, data: Value) -> Result<Value, Value> {
        self.calls(&json!([[name, data]])).remove(0)
    }

    fn add(&self, data: Value) -> Result<Value, Value> {
        self.call("orrery.accountAdd", data)
    }

    fn signed_in(&self, name: Option<&str>) -> Value {
        let asked = json!({ "agent": "standin", "name": name });
        self.call("orrery.accountState", asked).unwrap()["signedIn"].clone()
    }

    /// The app's node, which says it answers `requests` (`None`: it does not say), and the terminals it was told to open.
    fn node(&self, requests: Option<Value>) -> Arc<Mutex<Vec<Value>>> {
        let opened: Arc<Mutex<Vec<Value>>> = Arc::default();
        let opens = Arc::clone(&opened);
        let node = self.rt.block_on(async {
            let (app, node) = tokio::io::duplex(1 << 16);
            let (app_r, app_w) = tokio::io::split(app);
            let (node_r, mut node_w) = tokio::io::split(node);
            tokio::spawn(async move {
                let mut lines = BufReader::new(node_r).lines();
                let _hello = lines.next_line().await;
                let hello = b"{\"format\":\"json\",\"protocol\":\"1.0\"}\n";
                node_w.write_all(hello).await.unwrap();
                while let Ok(Some(line)) = lines.next_line().await {
                    let mut raw: Value = serde_json::from_str(&line).unwrap();
                    let id = raw["id"].take();
                    let value = match raw["t"].as_str().unwrap() {
                        "node.info" => requests.clone().map(|r| json!({ "build": "b", "requests": r })),
                        "terminal.open" => {
                            opens.lock().push(raw.clone());
                            Some(json!({ "terminal": "t-1", "without": ["STANDIN_KEY"] }))
                        }
                        _ => Some(json!({})),
                    };
                    let reply = match value {
                        Some(v) => json!({ "t": "reply", "reqId": id, "ok": true, "value": v }),
                        None => json!({ "t": "reply", "reqId": id, "ok": false, "error": "unknown variant `node.info`, expected one of `x`" }),
                    };
                    let _ = node_w.write_all(format!("{reply}\n").as_bytes()).await;
                }
            });
            let node = Node::lines(app_r, app_w, self.core.listener()).await.unwrap();
            node.learn().await;
            node
        });
        *self.core.node.lock() = Some(node);
        opened
    }
}

fn open(account: Option<&str>) -> Value {
    let mut request =
        json!({ "t": "terminal.open", "command": "standin", "args": [], "name": "payments-api" });
    if let Some(name) = account {
        request["launcher"] = json!("standin");
        request["account"] = json!(name);
    }
    request
}

/// One that takes accounts.
fn current() -> Option<Value> {
    Some(json!([
        "node.info",
        "terminal.open",
        "terminal.open.account"
    ]))
}

/// One that takes their keys too.
fn takes_keys() -> Option<Value> {
    let mut all = current().unwrap();
    all.as_array_mut()
        .unwrap()
        .push(json!("terminal.open.account.key"));
    Some(all)
}

/// Whether a file under `dir` holds `word`, the agent's own script aside.
fn holds(dir: &Path, word: &str) -> bool {
    std::fs::read_dir(dir).unwrap().flatten().any(|e| {
        let p = e.path();
        if p.is_dir() {
            return holds(&p, word);
        }
        let script = p.ends_with("standin.cmd");
        !script && String::from_utf8_lossy(&std::fs::read(p).unwrap()).contains(word)
    })
}

/// The refusal's code and its whole words.
fn no(r: Result<Value, Value>) -> (String, String) {
    let e = r.unwrap_err();
    let word = |k: &str| e["refused"][k].as_str().unwrap_or_default().to_owned();
    (
        e["code"].as_str().unwrap_or_default().to_owned(),
        format!("{}. {}", word("why"), word("fix")),
    )
}

fn opens_nothing_on(requests: Option<Value>) {
    let w = world();
    w.work(true);
    let opened = w.node(requests);
    let (code, words) = no(w.call("orrery.request", open(Some("Work"))));
    assert_eq!(code, "account-service");
    assert_eq!(
        words,
        "This computer's Orrery service is older than the app and would use your usual account. Restart the service, then start payments-api again"
    );
    assert!(opened.lock().is_empty());
    // The usual account goes on as it did.
    w.call("orrery.request", open(None)).unwrap();
    assert_eq!(opened.lock().len(), 1);
}

#[test]
fn a_node_that_does_not_list_accounts_opens_nothing() {
    opens_nothing_on(Some(json!(["node.info", "terminal.open"])));
}

#[test]
fn a_node_that_says_nothing_opens_nothing() {
    opens_nothing_on(None);
}

#[test]
fn a_name_becomes_the_folder_and_what_would_win_is_taken_away() {
    let w = world();
    w.work(true);
    let opened = w.node(current());
    let r = w.calls(&json!([
        ["orrery.request", open(None)],
        ["orrery.request", open(Some("Work"))],
    ]));
    assert_eq!(r[1].as_ref().unwrap()["without"], json!(["STANDIN_KEY"]));
    let folder = w.typed("work").replace('\\', "/");
    let mut plain = open(None);
    plain["id"] = Value::Null;
    let mut on_work = plain.clone();
    on_work["account"] =
        json!({ "name": "Work", "env": { "STANDIN_DIR": folder }, "unset": ["STANDIN_KEY"] });
    assert_eq!(
        *opened.lock(),
        [plain, on_work],
        "the first is as it always was"
    );
    assert!(w.seen().is_empty(), "nothing is asked of the agent");
}

#[test]
fn a_folder_that_is_gone_opens_nothing() {
    let w = world();
    w.work(false);
    let opened = w.node(current());
    let (code, words) = no(w.call("orrery.request", open(Some("Work"))));
    assert_eq!(code, "account-folder");
    assert!(
        words.contains("Work's folder") && words.contains("is not there"),
        "{words}"
    );
    // "Make it": the row that is there gets its folder.
    let made = json!({ "agent": "standin", "name": "Work", "folder": w.typed("work") });
    let before = std::fs::read_to_string(w.file()).unwrap();
    assert_eq!(
        w.add(made).unwrap(),
        json!({ "account": "Work", "signedIn": false })
    );
    assert_eq!(std::fs::read_to_string(w.file()).unwrap(), before);
    assert!(opened.lock().is_empty());
    w.call("orrery.request", open(Some("Work"))).unwrap();
    assert_eq!(opened.lock().len(), 1);
}

#[test]
fn an_unknown_account_opens_nothing() {
    let w = world();
    w.work(true);
    let row = |name: &str, rest: &str| {
        format!("[[new-session.accounts]]\nagent = \"standin\"\nname = \"{name}\"\n{rest}")
    };
    let mut text = std::fs::read_to_string(w.file()).unwrap();
    text += &row("Wrong", "folder = \"work\"\n");
    text += &row("Personal", "usual = true\n");
    text += &row("Halved", "");
    std::fs::write(w.file(), text).unwrap();
    let opened = w.node(current());
    let (code, words) = no(w.call("orrery.request", open(Some("Client"))));
    assert_eq!(code, "account-unknown");
    assert!(
        words.starts_with("No account Client of Stand In in your file"),
        "{words}"
    );
    let (code, words) = no(w.call("orrery.request", open(Some("Wrong"))));
    assert_eq!(code, "account-unknown");
    assert!(words.contains("whole path"), "{words}");
    // Its `folder` line is gone: that makes it no name of the usual one.
    let (code, words) = no(w.call("orrery.request", open(Some("Halved"))));
    assert_eq!(code, "account-unknown");
    assert!(words.contains("no `folder`"), "{words}");
    // Not a name: nothing the window could write there reaches the node.
    let mut planted = open(Some("Work"));
    planted["account"] = json!({ "name": "Work", "env": { "PATH": "x" }, "unset": [] });
    assert_eq!(no(w.call("orrery.request", planted)).0, "account-unknown");
    let far = json!({ "machine": "box", "request": open(Some("Work")) });
    assert_eq!(
        no(w.call("orrery.machineRequest", far)).0,
        "account-machine"
    );
    assert!(opened.lock().is_empty());
    // The name of the usual one is no account of its own.
    w.call("orrery.request", open(Some("Personal"))).unwrap();
    let opened = opened.lock();
    assert!(opened[0].get("account").is_none() && opened[0].get("launcher").is_none());
    drop(opened);
    // The window is told which row does not hold, and where the usual folder is, not what is taken away.
    let list = w.call("orrery.sessions", Value::Null).unwrap();
    let rows = &list["ownDefaults"]["accounts"];
    assert!(
        rows[1]["why"].as_str().unwrap().contains("whole path"),
        "{rows}"
    );
    assert_eq!((rows[0].get("why"), rows[2].get("why")), (None, None));
    let launchers = w
        .call("orrery.launchers", json!({ "probe": false }))
        .unwrap();
    assert_eq!(
        launchers[0]["account"],
        json!({ "usual": "~/.standin-of-a-test" })
    );
}

#[test]
fn an_agent_that_mixes_two_folders_adds_nothing() {
    let w = world();
    std::fs::write(w.beside_script("mixed"), "").unwrap();
    let work = json!({ "agent": "standin", "name": "Work", "folder": w.typed("work") });
    let words = no(w.add(work.clone())).1;
    assert!(
        words.starts_with("Stand In says it is signed in with an empty folder")
            && words.ends_with("Nothing was added"),
        "{words}"
    );
    assert!(!w.at("work").exists() && !w.file().exists());
    assert!(!w.at("home/tmp/account").exists(), "the folder it tried in");
    // One that fails with no answer (no such command) proves nothing, whatever its exit code.
    std::fs::remove_file(w.beside_script("mixed")).unwrap();
    std::fs::write(w.beside_script("lost"), "").unwrap();
    let words = no(w.add(work.clone())).1;
    assert!(
        words.contains("could not be checked") && words.contains("did not say whether"),
        "{words}"
    );
    assert!(!w.at("work").exists() && !w.file().exists());
    // A program that is not there says nothing: nothing is added either.
    std::fs::remove_file(w.beside_script("standin.cmd")).unwrap();
    let words = no(w.add(work)).1;
    assert!(words.contains("standin.cmd auth status"), "{words}");
    assert!(!w.at("work").exists() && !w.file().exists());
    assert!(w.told.lock().is_empty());
}

#[test]
fn adding_makes_the_folder_and_keeps_one_that_is_there() {
    let w = world();
    let new = json!({ "agent": "standin", "name": "Work", "folder": w.typed("work"), "usual": "Personal" });
    assert_eq!(
        w.add(new).unwrap(),
        json!({ "account": "Work", "signedIn": false })
    );
    assert!(w.at("work").is_dir());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = |name: &str| w.at(name).metadata().unwrap().permissions().mode() & 0o777;
        assert_eq!(mode("work"), 0o700, "nobody else's");
    }
    // One that is there and signed in already is used as it is.
    std::fs::create_dir(w.at("client")).unwrap();
    std::fs::write(w.at("client/signed-in"), "kept").unwrap();
    let there = json!({ "agent": "standin", "name": "Client", "folder": w.typed("client") });
    assert_eq!(
        w.add(there).unwrap(),
        json!({ "account": "Client", "signedIn": true })
    );
    assert_eq!(
        std::fs::read_to_string(w.at("client/signed-in")).unwrap(),
        "kept"
    );
    let c = orrery_config::ade::AdeConfig::read(&w.file()).unwrap();
    let rows: Vec<_> = c
        .new_session
        .accounts
        .iter()
        .map(|a| (a.name.as_str(), a.folder.is_some()))
        .collect();
    assert_eq!(
        rows,
        [("Personal", false), ("Work", true), ("Client", true)]
    );
    assert_eq!(
        *w.told.lock(),
        [("Work".to_owned(), true), ("Client".to_owned(), true)]
    );
    // Refused before the agent is asked: a name that is taken, a folder that is, one of Orrery's.
    w.seen();
    let before = std::fs::read_to_string(w.file()).unwrap();
    for (name, folder) in [
        ("work", w.typed("other")),
        ("Other", w.typed("work")),
        ("Other", w.typed("home/other")),
    ] {
        let r = w.add(json!({ "agent": "standin", "name": name, "folder": folder }));
        assert!(no(r).1.ends_with("Nothing was added"), "{name} {folder}");
    }
    assert!(w.seen().is_empty() && !w.at("other").exists());
    assert_eq!(std::fs::read_to_string(w.file()).unwrap(), before);
}

#[test]
fn a_probes_output_is_not_kept() {
    let w = world();
    let log = w.at("home/desktop.log");
    orrery_app::log::init(log, Vec::new());
    orrery_app::log::set_trace(true);
    let r = w.add(json!({ "agent": "standin", "name": "Work", "folder": w.typed("work") }));
    assert!(!r.unwrap().to_string().contains(PRINTED));
    // The empty folder, then the account's: neither with a key, nor as a session's program.
    let folder = |name: &str| w.typed(name).replace('\\', "/");
    let trial = w.at("home").join("tmp").join("account");
    let trial = trial.display().to_string().replace('\\', "/");
    assert_eq!(w.seen(), [trial, folder("work")]);
    assert!(!holds(w.dir.path(), PRINTED));
    // The usual account is asked as a session would start on it.
    assert_eq!(w.signed_in(None), false);
    let seen = w.seen();
    assert!(seen.contains(&"STANDIN_KEY".to_owned()), "{seen:?}");
    assert!(!seen.contains(&"ORRERY_SESSION".to_owned()), "{seen:?}");
}

#[test]
fn a_no_is_asked_again_and_a_yes_is_kept_a_minute() {
    let w = world();
    w.work(true);
    assert_eq!(w.signed_in(Some("Work")), false);
    std::fs::write(w.at("work/signed-in"), "").unwrap();
    assert_eq!(w.signed_in(Some("Work")), true);
    assert_eq!(w.seen().len(), 2);
    assert_eq!(w.signed_in(Some("Work")), true);
    assert!(w.seen().is_empty(), "not asked again");
    // Its folder is gone: asked, the agent could make it.
    std::fs::remove_dir_all(w.at("work")).unwrap();
    assert_eq!(w.signed_in(Some("Work")), false);
    assert!(w.seen().is_empty());
    // Made again, it is another one: the yes of before is not its.
    std::fs::create_dir(w.at("work")).unwrap();
    assert_eq!(w.signed_in(Some("Work")), false);
    std::fs::write(w.at("work/signed-in"), "").unwrap();
    assert_eq!(w.signed_in(Some("Work")), true);
    std::fs::remove_dir_all(w.at("work")).unwrap();
    let made = json!({ "agent": "standin", "name": "Work", "folder": w.typed("work") });
    w.add(made).unwrap();
    assert_eq!(w.signed_in(Some("Work")), false);
}

#[test]
fn a_command_gives_the_session_its_key() {
    let w = keyed_world();
    w.keyed("Work", &w.giver("work"));
    w.gives("work", "planted-one\n", "a note of its own\n", false);
    let opened = w.node(takes_keys());
    w.call("orrery.request", open(Some("Work"))).unwrap();
    let account = opened.lock().pop().unwrap()["account"].take();
    let folder = w.typed("Work").replace('\\', "/");
    assert_eq!(
        account,
        json!({
            "name": "Work", "env": { "STANDIN_DIR": folder, "STANDIN_TOKEN": "planted-one" },
            "unset": ["STANDIN_KEY"], "key": "STANDIN_TOKEN",
        })
    );
    // Its words as they are, in an empty folder of Orrery's, with no variable of Orrery's.
    let given = w.given();
    assert_eq!(given[..2], ["word work", "word two words $HOME"]);
    assert_eq!(given.len(), 3, "{given:?}");
    let cwd = Path::new(given[2].strip_prefix("cwd ").unwrap());
    let real = |p: &Path| p.canonicalize().unwrap();
    assert!(real(cwd).starts_with(real(&w.at("home"))), "{cwd:?}");
    assert!(std::fs::read_dir(cwd).unwrap().next().is_none());
    // The next start asks again.
    w.gives("work", "planted-two\n", "", false);
    w.call("orrery.request", open(Some("Work"))).unwrap();
    let again = opened.lock().pop().unwrap();
    assert_eq!(again["account"]["env"]["STANDIN_TOKEN"], "planted-two");
    w.given();
    // The usual account has no key to get.
    w.call("orrery.request", open(None)).unwrap();
    assert!(opened.lock()[0].get("account").is_none() && w.given().is_empty());
    let launchers = w
        .call("orrery.launchers", json!({ "probe": false }))
        .unwrap();
    assert_eq!(
        launchers[0]["account"],
        json!({ "usual": "~/.standin-of-a-test", "key": { "variable": "STANDIN_TOKEN", "example": "$WORK_KEY" } })
    );
}

#[test]
fn a_variable_gives_the_session_its_key() {
    let w = keyed_world();
    w.keyed("Work", &json!("$WORK_KEY"));
    // SAFETY: the tests of this file hold `ONE`.
    unsafe { std::env::set_var("WORK_KEY", "planted-one") };
    let opened = w.node(takes_keys());
    w.call("orrery.request", open(Some("Work"))).unwrap();
    let opened = opened.lock();
    let account = &opened[0]["account"];
    assert_eq!(account["env"]["STANDIN_TOKEN"], "planted-one");
    assert_eq!(account["key"], "STANDIN_TOKEN");
}

#[test]
fn a_key_that_cannot_be_had_opens_nothing() {
    let w = keyed_world();
    w.gives(
        "fails",
        "planted-key\n",
        "\nno token for ghp_abcDEF123.\nplanted-second\n",
        true,
    );
    w.gives("silent", "", "", false);
    w.gives("lines", "planted-key\nplanted-more\n", "", false);
    w.gives("much", &"planted-key".repeat(100_000), "", false);
    w.gives("hangs", "planted-key\n", "", false);
    std::fs::write(w.at("hangs.hang"), "").unwrap();
    let cases = [
        (
            "fails",
            w.giver("fails"),
            "`giver.cmd` ended with an error: no token for",
        ),
        ("silent", w.giver("silent"), "`giver.cmd` printed nothing"),
        ("lines", w.giver("lines"), "`giver.cmd` printed no key"),
        ("much", w.giver("much"), "`giver.cmd` said too much"),
        (
            "hangs",
            w.giver("hangs"),
            "`giver.cmd` did not answer in 1 s and was ended",
        ),
        (
            "gone",
            json!(["orrery-no-such-program", "x"]),
            "`orrery-no-such-program` was not found",
        ),
        ("unset", json!("$WORK_KEY"), "$WORK_KEY is not set"),
        (
            "own",
            json!("$STANDIN_TOKEN"),
            "$STANDIN_TOKEN is what your usual account uses",
        ),
    ];
    for (name, key, _) in &cases {
        w.keyed(name, key);
    }
    let opened = w.node(takes_keys());
    for (name, _, why) in &cases {
        let was = *LIMIT.lock();
        if *name == "hangs" {
            *LIMIT.lock() = Duration::from_secs(1);
        }
        let r = w.call("orrery.request", open(Some(name)));
        *LIMIT.lock() = was;
        let (code, words) = no(r);
        assert_eq!(code, "account-key", "{name}: {words}");
        let begins = format!("{name}'s key could not be had: {why}");
        assert!(words.starts_with(&begins), "{words}");
        assert!(words.ends_with("in Edit session"), "{words}");
        for kept_back in ["planted", "abcDEF123"] {
            assert!(!words.contains(kept_back), "{words}");
        }
    }
    assert!(opened.lock().is_empty());
}

/// It would drop the key's name, and keep the key where it keeps what a terminal was opened with.
#[test]
fn a_node_that_takes_no_key_opens_nothing() {
    let w = keyed_world();
    w.keyed("Work", &w.giver("work"));
    w.gives("work", "planted-one\n", "", false);
    let opened = w.node(current());
    let (code, words) = no(w.call("orrery.request", open(Some("Work"))));
    assert_eq!(code, "account-service", "{words}");
    assert!(opened.lock().is_empty());
    assert!(w.given().is_empty(), "nor is its key asked for");
}

#[test]
fn an_account_with_the_key_of_another_is_not_added() {
    let w = keyed_world();
    w.keyed("Work", &w.giver("work"));
    w.gives("work", "planted-one\n", "", false);
    w.gives("same", "planted-one\n", "", false);
    w.gives("fails", "", "no oauth token found.\n", true);
    w.gives("other", "planted-other\n", "", false);
    // SAFETY: the tests of this file hold `ONE`.
    unsafe {
        std::env::set_var("STANDIN_TOKEN", "planted-usual");
        std::env::set_var("WORK_KEY", "planted-usual");
    }
    let before = std::fs::read_to_string(w.file()).unwrap();
    let new = |key: Value| {
        json!({ "agent": "standin", "name": "Other", "folder": w.typed("other"), "key": key, "usual": "Personal" })
    };
    let refused = |key: Value| {
        let words = no(w.add(new(key))).1;
        assert!(!w.at("other").exists(), "{words}");
        assert_eq!(std::fs::read_to_string(w.file()).unwrap(), before);
        words
    };
    assert_eq!(
        refused(w.giver("same")),
        "This key is the one of Work, so both would be one account. Nothing was added"
    );
    assert_eq!(
        refused(json!(" $WORK_KEY ")),
        "This key is the one of Personal, so both would be one account. Nothing was added"
    );
    assert_eq!(
        refused(w.giver("fails")),
        "`giver.cmd` ended with an error: no oauth token found. Nothing was added"
    );
    // Pasted in place of where it comes from: it is not said back.
    assert_eq!(
        refused(json!("planted-pasted")),
        "That command was not found. If you pasted a key, put it in a variable and type its name, like $WORK_KEY. Nothing was added"
    );
    assert!(refused(Value::Null).contains("no `key`"));
    // With that of Work unknown, nobody can say that they are two.
    w.gives("work", "", "no oauth token found.\n", true);
    let words = refused(w.giver("other"));
    assert!(
        words.starts_with("The key of Work could not be had"),
        "{words}"
    );
    w.gives("work", "planted-one\n", "", false);
    assert!(w.told.lock().is_empty());

    assert_eq!(
        w.add(new(w.giver("other"))).unwrap(),
        json!({ "account": "Other", "signedIn": null })
    );
    assert!(w.at("other").is_dir());
    let c = orrery_config::ade::AdeConfig::read(&w.file()).unwrap();
    let row = c.new_session.accounts.last().unwrap();
    assert_eq!(json!(row)["key"], w.giver("other"));
    assert!(w.seen().is_empty(), "its agent is asked nothing");
    // The folder of a row that is there, and a removed row again: no key is asked for.
    w.given();
    std::fs::remove_dir(w.at("other")).unwrap();
    let there = std::fs::read_to_string(w.file()).unwrap();
    w.add(new(w.giver("other"))).unwrap();
    assert!(w.at("other").is_dir());
    assert_eq!(std::fs::read_to_string(w.file()).unwrap(), there);
    let other = json!({ "agent": "standin", "name": "Other" });
    w.call("orrery.accountRemove", other).unwrap();
    let mut back = new(w.giver("other"));
    back["back"] = json!(true);
    w.add(back).unwrap();
    assert_eq!(std::fs::read_to_string(w.file()).unwrap(), there);
    assert!(w.given().is_empty());
}

#[test]
fn a_key_is_kept_nowhere() {
    let w = keyed_world();
    orrery_app::log::init(w.at("home/desktop.log"), Vec::new());
    orrery_app::log::set_trace(true);
    w.gives("work", "planted-one\n", "", false);
    // SAFETY: the tests of this file hold `ONE`.
    unsafe { std::env::set_var("WORK_KEY", "planted-two") };
    let new = |name: &str, key: Value| json!({ "agent": "standin", "name": name, "folder": w.typed(name), "key": key });
    let opened = w.node(takes_keys());
    let said = w.calls(&json!([
        ["orrery.accountAdd", new("Work", w.giver("work"))],
        ["orrery.accountAdd", new("Client", json!("$WORK_KEY"))],
        ["orrery.request", open(Some("Work"))],
        ["orrery.request", open(Some("Client"))],
        [
            "orrery.accountState",
            json!({ "agent": "standin", "name": "Work" })
        ],
        ["orrery.sessions", null],
    ]));
    assert_eq!(opened.lock().len(), 2, "{said:?}");
    for answer in &said {
        let answer = answer.as_ref().unwrap().to_string();
        assert!(!answer.contains("planted"), "{answer}");
    }
    for dir in ["home", "Work", "Client"] {
        assert!(!holds(&w.at(dir), "planted"), "{dir}");
    }
    // Another test of this process may have been the first to say where the log is.
    let log = orrery_app::log::path().unwrap();
    let log = std::fs::read_to_string(log).unwrap_or_default();
    assert!(!log.contains("planted"));
}

#[test]
fn a_key_row_that_does_not_fit_its_agent_starts_nothing() {
    for (keyed, why) in [(true, "it has no `key`"), (false, "remove `key`")] {
        let w = if keyed { keyed_world() } else { world() };
        if keyed {
            w.work(true);
        } else {
            w.keyed("Work", &json!("$WORK_KEY"));
        }
        let opened = w.node(takes_keys());
        let (code, words) = no(w.call("orrery.request", open(Some("Work"))));
        assert_eq!(code, "account-unknown");
        assert!(words.contains(why), "{words}");
        assert!(opened.lock().is_empty());
        let list = w.call("orrery.sessions", Value::Null).unwrap();
        let said = list["ownDefaults"]["accounts"][0]["why"].as_str();
        assert!(said.unwrap().contains(why), "{list}");
    }
}

/// Work was removed with sessions on it: a usual account called Work would take them.
#[test]
fn the_usual_account_takes_no_name_that_sessions_use() {
    let w = world();
    for on in [
        "[[sessions]]\nname = \"s\"\nrun = \"standin\"\naccount = \"Work\"\n",
        "[[folders]]\nname = \"f\"\naccount = { standin = \"Work\" }\n",
    ] {
        std::fs::write(w.file(), on).unwrap();
        let usual = json!({ "agent": "standin", "name": "Work" });
        let beside =
            json!({ "agent": "standin", "name": "New", "folder": w.typed("new"), "usual": "Work" });
        for named in [usual, beside] {
            let words = no(w.add(named)).1;
            assert!(
                words.contains("they would start on the usual one"),
                "{words}"
            );
        }
        assert_eq!(std::fs::read_to_string(w.file()).unwrap(), on);
        assert!(!w.at("new").exists());
    }
    // One that was the usual one's comes back, and any other name goes.
    let back = json!({ "agent": "standin", "name": "Work", "back": true });
    w.add(back).unwrap();
    assert!(
        std::fs::read_to_string(w.file())
            .unwrap()
            .contains("usual = true")
    );
}

/// The app started from a terminal of a session on Work.
#[test]
fn an_app_started_in_a_session_is_on_the_usual_account() {
    // A variable of its own: what was taken out is remembered for the app's life, and the other tests' app has it still.
    let w = world_of("LEFT_DIR");
    let usual = || {
        let list = w
            .call("orrery.launchers", json!({ "probe": false }))
            .unwrap();
        (
            list[0]["account"]["usual"].clone(),
            list[0]["account"]["unsure"].clone(),
        )
    };
    // The person's own export: it is their usual folder.
    let mine = w.typed("mine");
    // SAFETY: the tests of this file hold `ONE`.
    unsafe { std::env::set_var("LEFT_DIR", &mine) };
    accounts::leave_a_session();
    assert_eq!(usual(), (json!(mine), Value::Null));
    // SAFETY: as above.
    unsafe { std::env::set_var("ORRERY_ACCOUNT_VARS", "LEFT_DIR,PATH") };
    accounts::leave_a_session();
    // The one of today may have been `mine`: nothing here can know, so it is said.
    assert_eq!(usual(), (json!("~/.standin-of-a-test"), json!("LEFT_DIR")));
    assert_eq!(w.signed_in(None), false);
    assert!(!w.seen().contains(&mine), "nor what it asks");
    assert!(std::env::var_os("PATH").is_some());
    // SAFETY: as above.
    unsafe { std::env::remove_var("ORRERY_ACCOUNT_VARS") };
}

#[test]
fn a_write_that_fails_leaves_no_folder() {
    let w = world();
    std::fs::write(w.file(), "[new-session]\naccounts = []\n").unwrap();
    let new = |name: &str| json!({ "agent": "standin", "name": "Work", "folder": w.typed(name) });
    std::fs::create_dir(w.at("mine")).unwrap();
    for name in ["work", "mine"] {
        let words = no(w.add(new(name))).1;
        assert!(words.contains("on one line"), "{words}");
    }
    assert!(!w.at("work").exists());
    assert!(w.at("mine").exists(), "it was there");
}

#[test]
fn removing_keeps_the_comments_around_it() {
    let w = world();
    let row = |name: &str| {
        format!(
            "# {name}'s\n[[new-session.accounts]]\nagent = \"standin\"\nname = \"{name}\"\nfolder = '{}'\n",
            w.typed(name)
        )
    };
    let text = format!(
        "[new-session]\n# run = \"claude\"\n\n{}{}\n# the end\n",
        row("Work"),
        row("Client")
    );
    std::fs::write(w.file(), &text).unwrap();
    for name in ["Work", "Client"] {
        let one = json!({ "agent": "standin", "name": name });
        w.call("orrery.accountRemove", one).unwrap();
    }
    assert_eq!(
        std::fs::read_to_string(w.file()).unwrap(),
        "[new-session]\n# run = \"claude\"\n\n# Work's\n# Client's\n\n# the end\n"
    );
}

#[test]
fn removing_leaves_the_folder() {
    let w = world();
    w.work(true);
    std::fs::write(w.at("work/signed-in"), "kept").unwrap();
    let work = json!({ "agent": "standin", "name": "Work" });
    assert_eq!(
        w.call("orrery.accountRemove", work.clone()).unwrap(),
        json!({})
    );
    assert_eq!(
        std::fs::read_to_string(w.at("work/signed-in")).unwrap(),
        "kept"
    );
    let text = std::fs::read_to_string(w.file()).unwrap();
    assert!(!text.contains("new-session"), "{text}");
    assert_eq!(*w.told.lock(), [("Work".to_owned(), false)]);
    assert!(w.call("orrery.accountRemove", work).is_err(), "it is gone");
    // Its Undo writes the row again and asks the agent nothing; what the row must hold is still checked.
    w.seen();
    let back = |folder: &str| json!({ "agent": "standin", "name": "Work", "folder": folder, "back": true });
    assert!(w.add(back("work")).is_err(), "not a whole path");
    let folder = w.typed("work");
    assert_eq!(
        w.add(back(&folder)).unwrap(),
        json!({ "account": "Work", "signedIn": null })
    );
    assert!(std::fs::read_to_string(w.file()).unwrap().contains("Work"));
    assert!(w.seen().is_empty());
    assert_eq!(w.told.lock().pop(), Some(("Work".to_owned(), true)));
    // One that does not hold goes too, and the folder it is on, another's, is left alone.
    let usual = "[[new-session.accounts]]\nagent = \"standin\"\nname = \"Work\"\nfolder = \"~/.standin-of-a-test\"\n";
    std::fs::write(w.file(), usual).unwrap();
    w.call(
        "orrery.accountRemove",
        json!({ "agent": "standin", "name": "Work" }),
    )
    .unwrap();
    assert_eq!(w.told.lock().len(), 1);
}
