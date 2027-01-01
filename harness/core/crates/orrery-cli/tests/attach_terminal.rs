//! `orrery attach <name>` on a session of the app (decision 0224): a terminal the node holds, opened in another one.
//!
//! The other one is a node's too: `orrery attach` runs in it, on a real pseudo-terminal, and its screen is what the
//! node says it is.

mod common;

use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

use base64::Engine as _;
use common::{FINAL_TAIL, base, home_with, workspace};
use orrery_transport::frame::Hello;
use orrery_transport::listener::ws;
use serde_json::{Value, json};

const B64: base64::engine::GeneralPurpose = base64::engine::general_purpose::STANDARD;
const ORRERY: &str = env!("CARGO_BIN_EXE_orrery");

fn sandboxed<'a>(cmd: &'a mut Command, home: &Path) -> &'a mut Command {
    cmd.env("ORRERY_SHIPPED_DIR", common::shipped())
        .env_remove("ORRERY_HOME")
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("ProgramData", home.join("ProgramData"))
        .env("NO_COLOR", "1")
        .env_remove("ORRERY_ENDPOINT")
        .env_remove("ORRERY_TOKEN")
        .env_remove("ORRERY_NODE_TOKEN")
        .env_remove("ORRERY_NODE_ID")
        .env_remove("ORRERY_SESSION")
        .env_remove("ORRERY_TERMINAL")
}

/// A foreground `orrery node run` in a home of its own.
struct Node {
    child: Child,
    http: String,
    dir: tempfile::TempDir,
    home: tempfile::TempDir,
}

impl Drop for Node {
    fn drop(&mut self) {
        // Asked first, so the programs in its terminals end with it.
        let _ = self.try_post(&json!({ "t": "node.stop" }));
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if matches!(self.child.try_wait(), Ok(Some(_))) {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Node {
    fn start(config: &str) -> Self {
        let (dir, home) = (workspace(), home_with(config));
        let mut args = base(dir.path(), &["text-turn.jsonl"]);
        args.extend(["node".to_owned(), "run".to_owned()]);
        let mut child = sandboxed(&mut Command::new(ORRERY), home.path())
            .args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("the orrery binary runs");
        let mut out = BufReader::new(child.stdout.take().unwrap());
        let (mut pipe, mut http) = (String::new(), String::new());
        out.read_line(&mut pipe).unwrap();
        out.read_line(&mut http).unwrap();
        let http = http.trim().to_owned();
        assert!(http.starts_with("http://127.0.0.1:"), "{pipe}{http}");
        Node {
            child,
            http,
            dir,
            home,
        }
    }

    /// The whole HTTP answer.
    fn try_post(&self, body: &Value) -> std::io::Result<String> {
        let host = self.http.trim_start_matches("http://");
        let body = body.to_string();
        let mut socket = std::net::TcpStream::connect(host)?;
        write!(
            socket,
            "POST /control HTTP/1.1\r\nHost: {host}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )?;
        let mut answer = String::new();
        socket.read_to_string(&mut answer)?;
        Ok(answer)
    }

    /// What the node answers: the value itself, a refusal being another status.
    fn post(&self, body: &Value) -> Value {
        let answer = self.try_post(body).expect("the node answers");
        assert!(answer.starts_with("HTTP/1.1 200"), "{body}: {answer}");
        let (_, value) = answer.split_once("\r\n\r\n").expect("a body");
        serde_json::from_str(value).unwrap_or_else(|e| panic!("{e}: {answer}"))
    }

    /// Open a terminal called `name`, 80 by 24, and answer its id.
    fn open(&self, name: &str, command: &str, args: &[&str]) -> String {
        let opened = self.post(&json!({
            "t": "terminal.open", "id": "o", "name": name, "command": command, "args": args,
            "cwd": self.dir.path(), "cols": 80, "rows": 24,
        }));
        opened["terminal"].as_str().expect("an id").to_owned()
    }

    /// A shell a person could type in, that has said `first`.
    fn shell(&self, name: &str) -> String {
        let id = if cfg!(windows) {
            self.open(name, "cmd", &["/k"])
        } else {
            self.open(name, "sh", &[])
        };
        self.type_in(&id, &says("fir", "st"));
        id
    }

    fn type_in(&self, id: &str, keys: &str) {
        self.post(&json!({
            "t": "terminal.input", "id": "i", "terminal": id, "data": B64.encode(keys),
        }));
    }

    fn row(&self, id: &str) -> Value {
        let list = self.post(&json!({ "t": "terminal.list", "id": "l" }));
        let rows = list["terminals"].as_array().expect("a list");
        rows.iter()
            .find(|r| r["terminal"] == id)
            .unwrap_or_else(|| panic!("{id}: {list}"))
            .clone()
    }

    /// What the terminal shows and its scrollback, with no escape sequence and no blank: where a line wraps and how a
    /// gap is drawn are the pseudo-terminal's.
    async fn screen(&self, id: &str) -> String {
        let url = self.http.replace("http://", "ws://") + "/ws";
        let client = ws::connect(&url, Hello::default(), None)
            .await
            .expect("the node's WebSocket");
        let (_frames, requests) = client.into_split();
        let reply = requests
            .raw(json!({ "t": "terminal.attach", "id": "a", "terminal": id, "v": 2 }))
            .await
            .expect("attached");
        let bytes = B64
            .decode(reply["snapshot"].as_str().expect("a snapshot"))
            .expect("base64");
        plain(&String::from_utf8_lossy(&bytes))
    }

    async fn until_shows(&self, id: &str, text: &str) {
        let wanted: String = text.split_whitespace().collect();
        let started = Instant::now();
        loop {
            let screen = self.screen(id).await;
            if screen.contains(&wanted) {
                return;
            }
            assert!(
                started.elapsed() < Duration::from_secs(30),
                "never {wanted:?}: {screen}"
            );
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    /// The exit code of the program in `id`, once it ended.
    async fn code(&self, id: &str) -> i64 {
        let started = Instant::now();
        loop {
            let row = self.row(id);
            if row["state"] == "exited" {
                return row["exit"].as_i64().expect("a code");
            }
            if started.elapsed() > Duration::from_secs(30) {
                panic!("it still runs: {}", self.screen(id).await);
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    fn orrery(&self, args: &[&str]) -> Output {
        orrery(self.dir.path(), self.home.path(), args, &[])
    }
}

fn orrery(dir: &Path, home: &Path, args: &[&str], env: &[(&str, &str)]) -> Output {
    sandboxed(&mut Command::new(ORRERY), home)
        .envs(env.iter().copied())
        .arg("--workspace")
        .arg(dir)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .expect("the orrery binary runs")
}

/// A line that prints `a` and `b` as one word, which the line itself does not hold.
fn says(a: &str, b: &str) -> String {
    let nothing = if cfg!(windows) { "^" } else { "\"\"" };
    format!("echo {a}{nothing}{b}\r")
}

fn plain(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\x1b' {
            if !c.is_control() && !c.is_whitespace() {
                out.push(c);
            }
            continue;
        }
        match chars.next() {
            Some('[') => {
                chars.by_ref().find(|c| ('\x40'..='\x7e').contains(c));
            }
            Some(']') => {
                let mut last = ' ';
                for c in chars.by_ref() {
                    if c == '\x07' || (last == '\x1b' && c == '\\') {
                        break;
                    }
                    last = c;
                }
            }
            Some('(') => {
                chars.next();
            }
            _ => {}
        }
    }
    out
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// Refused as misuse, saying each of `words`.
fn refused(out: &Output, words: &[&str]) {
    let said = stderr(out);
    assert_eq!(out.status.code(), Some(2), "{said}{}", stdout(out));
    for word in words {
        assert!(said.contains(word), "no {word:?} in {said}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn attach_shows_a_session_live_takes_keys_and_leaves_it_running() {
    let node = Node::start("");
    let shop = node.shell("shop");
    node.until_shows(&shop, "first").await;
    let here = node.open("here", ORRERY, &["attach", "shop"]);
    node.until_shows(&here, "shop · Ctrl+Q leaves it running").await;
    node.until_shows(&here, "first").await;
    node.type_in(&here, &says("sec", "ond"));
    node.until_shows(&shop, "second").await;
    node.until_shows(&here, "second").await;
    // What another client types shows here too.
    node.type_in(&shop, &says("thi", "rd"));
    node.until_shows(&here, "third").await;

    node.type_in(&here, "\x11");
    assert_eq!(node.code(&here).await, 0);
    node.until_shows(&here, "left shop: it goes on running").await;
    node.until_shows(&here, "back to it orrery attach shop").await;
    assert_ne!(node.row(&shop)["state"], "exited");
    node.type_in(&shop, &says("four", "th"));
    node.until_shows(&shop, "fourth").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_session_that_ends_ends_the_attach_and_says_its_code() {
    let node = Node::start("");
    let shop = node.shell("shop");
    node.until_shows(&shop, "first").await;
    let here = node.open("here", ORRERY, &["attach", "SHOP"]);
    node.until_shows(&here, "first").await;
    node.type_in(&here, "exit 3\r");
    assert_eq!(node.code(&here).await, 0);
    node.until_shows(&here, "shop ended with code 3").await;
    assert_eq!(node.row(&shop)["exit"], 3);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_leave_key_is_the_one_in_config() {
    let node = Node::start("[attach]\nleave = \"ctrl+g\"\n");
    let shop = node.shell("shop");
    node.until_shows(&shop, "first").await;
    let here = node.open("here", ORRERY, &["attach", "shop"]);
    node.until_shows(&here, "shop · Ctrl+G leaves it running").await;
    node.until_shows(&here, "first").await;
    // The usual key is the program's now: the line after it still gets there.
    node.type_in(&here, "\x11\r");
    node.type_in(&here, &says("sec", "ond"));
    node.until_shows(&shop, "second").await;
    node.type_in(&here, "\x07");
    assert_eq!(node.code(&here).await, 0);
    node.until_shows(&here, "left shop: it goes on running").await;

    std::fs::write(
        node.home.path().join(".orrery/config.toml"),
        "[attach]\nleave = \"q\"\n",
    )
    .unwrap();
    refused(&node.orrery(&["attach", "shop"]), &["leave", "ctrl+"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_lost_node_gives_the_terminal_back() {
    let mut lost = Node::start("");
    let shop = lost.shell("shop");
    lost.until_shows(&shop, "first").await;
    let node = Node::start("");
    let url = format!("{}?session=shop", lost.http);
    let here = node.open("here", ORRERY, &["attach", &url]);
    node.until_shows(&here, "first").await;
    // Killed, not asked to stop: nobody says goodbye.
    lost.child.kill().unwrap();
    assert_eq!(node.code(&here).await, 6);
    node.until_shows(&here, "lost the node").await;
    node.until_shows(&here, "orrery node status").await;
}

#[test]
fn list_names_sessions_in_words_and_json() {
    let node = Node::start("");
    let none = tempfile::tempdir().unwrap();
    let off = orrery(none.path(), none.path(), &["attach", "--list"], &[]);
    refused(&off, &["no node is running", "orrery node up"]);

    let shop = node.shell("shop");
    let (one, two) = (node.shell("twin"), node.shell("Twin"));
    let out = node.orrery(&["attach", "--list"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let said = stdout(&out);
    let row = said.lines().find(|l| l.starts_with("shop ")).expect(&said);
    let words: Vec<&str> = row.split_whitespace().collect();
    assert_eq!(words[1], "running", "{said}");
    assert_eq!(words[2], if cfg!(windows) { "cmd" } else { "sh" }, "{said}");
    assert!(
        said.contains(&format!("twin ({one})")) && said.contains(&format!("Twin ({two})")),
        "two with one name open by id: {said}"
    );
    assert!(
        said.contains("open one  orrery attach shop      Ctrl+Q leaves it running"),
        "{said}"
    );

    let out = node.orrery(&["attach", "--list", "--json"]);
    let listed: Value = serde_json::from_slice(&out.stdout).expect("one JSON object");
    assert_eq!(listed["terminals"][0]["terminal"], shop.as_str());
    assert_eq!(listed["terminals"][0]["name"], "shop");
    let own = listed["sessions"][0]["id"].as_str().expect("Orrery's own");
    assert!(said.contains(own), "{said}");

    let by_url = node.orrery(&["attach", "--list", &node.http]);
    assert!(
        stdout(&by_url).contains(&format!("orrery attach \"{}?session=shop\"", node.http)),
        "{}{}",
        stdout(&by_url),
        stderr(&by_url)
    );
    refused(
        &node.orrery(&["attach", "--list", "shop"]),
        &["orrery attach --list shop/"],
    );
}

#[test]
fn a_terminal_is_refused_where_nobody_can_type() {
    let node = Node::start("");
    let shop = node.shell("shop");
    for args in [
        &["attach", "shop"][..],
        &["attach", "shop", "-p", "hi"],
        &["attach", "shop", "--since", "1"],
    ] {
        refused(
            &node.orrery(args),
            &["is a terminal", "orrery attach shop", "terminal.*"],
        );
    }
    let out = node.orrery(&["--json", "attach", "shop"]);
    assert_eq!(out.status.code(), Some(2));
    let said: Value = serde_json::from_slice(&out.stdout).expect("one JSON object");
    assert_eq!(said["reason"], "terminal", "{said}");

    // In itself it would draw itself for ever.
    let (dir, home) = (node.dir.path(), node.home.path());
    let inside = [("ORRERY_TERMINAL", shop.as_str())];
    refused(
        &orrery(dir, home, &["attach", "shop"], &inside),
        &["itself", "in another terminal"],
    );
    // Another node's terminal may have the same id.
    let elsewhere = [inside[0], ("ORRERY_NODE_ID", "another")];
    refused(
        &orrery(dir, home, &["attach", "shop"], &elsewhere),
        &["is a terminal"],
    );
}

#[test]
fn names_that_are_not_one_running_session_are_refused() {
    let node = Node::start("");
    node.shell("shop");
    let (one, two) = (node.shell("twin"), node.shell("twin"));
    std::fs::write(
        node.home.path().join(".orrery/config-ade.toml"),
        "[machines.box]\nssh = \"me@box\"\n[[sessions]]\nname = \"old\"\n[[sessions]]\nname = \"far\"\nmachine = \"box\"\n",
    )
    .unwrap();
    let attach = |name: &str| node.orrery(&["attach", name]);
    refused(
        &attach("nope"),
        &["no session called `nope`", "orrery attach shop"],
    );
    refused(
        &attach("twin"),
        &[&format!("orrery attach {one}"), &format!("orrery attach {two}")],
    );
    refused(&attach("old"), &["stopped", "in the app"]);
    refused(&attach("far"), &["orrery attach box/far"]);
    // By id, and in any case: found, so what is refused is this pipe.
    refused(&attach(&one), &["is a terminal"]);
    refused(&attach("SHOP"), &["is a terminal"]);
    refused(&attach("local/shop"), &["is a terminal"]);
}

#[test]
fn a_session_id_still_opens_orrerys_own_session() {
    let node = Node::start("");
    node.shell("shop");
    let list = node.post(&json!({ "t": "sessions.list", "id": "s" }));
    let id = list["sessions"][0]["id"].as_str().expect("its first");
    let out = node.orrery(&["attach", id, "--ui", "json", "-p", "hi"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(stdout(&out).contains(FINAL_TAIL), "{}", stdout(&out));
}

/// The address comes from the person's own file, and what goes over it is `orrery node --stdio`.
#[cfg(unix)]
#[test]
fn an_ssh_machine_is_reached_over_its_own_line() {
    use std::os::unix::fs::PermissionsExt as _;
    let there = Node::start("");
    there.shell("shop");
    let (dir, home, bin) = (workspace(), home_with(""), tempfile::tempdir().unwrap());
    std::fs::write(
        home.path().join(".orrery/config-ade.toml"),
        "[machines.box]\nssh = \"me@box\"\n",
    )
    .unwrap();
    let ssh = bin.path().join("ssh");
    std::fs::write(
        &ssh,
        "#!/bin/sh\nwhile [ \"$1\" != -- ]; do shift; done\n\
         [ \"$2 $3 $4 $5\" = 'me@box orrery node --stdio' ] || { echo \"asked $*\" >&2; exit 1; }\n\
         echo 'Welcome to box'\nHOME=\"$THERE\" exec \"$ORRERY\" node --stdio\n",
    )
    .unwrap();
    std::fs::set_permissions(&ssh, std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = format!(
        "{}:{}",
        bin.path().display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let other = there.home.path().display().to_string();
    let env = [
        ("PATH", path.as_str()),
        ("THERE", other.as_str()),
        ("ORRERY", ORRERY),
    ];
    let run = |args: &[&str]| orrery(dir.path(), home.path(), args, &env);

    let out = run(&["attach", "--list", "box/"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(
        stdout(&out).contains("orrery attach box/shop"),
        "{}",
        stdout(&out)
    );
    refused(
        &run(&["attach", "box/shop"]),
        &["is a terminal", "orrery attach box/shop"],
    );
    // Orrery's own sessions do not open over it.
    refused(
        &run(&["attach", "box/new"]),
        &["over SSH", "ssh me@box", "orrery attach --list box/"],
    );

    // A repository's file names no address: it could run a command.
    std::fs::remove_file(home.path().join(".orrery/config-ade.toml")).unwrap();
    std::fs::create_dir_all(dir.path().join(".orrery")).unwrap();
    std::fs::write(
        dir.path().join(".orrery/config-ade.toml"),
        "[machines.box]\nssh = \"me@box\"\n",
    )
    .unwrap();
    refused(&run(&["attach", "box/shop"]), &["orrery login"]);
}
