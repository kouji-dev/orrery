//! A session moves between two real nodes (platform decision 0014, plan 12
//! step 3), end to end: the real `orrery-cloud` (CLOUD_DEV, a fresh file
//! database), the real `orrery-relay`, and two `orrery node run` processes,
//! `pc` and `vps`, each with its own home, joined with a device code and run
//! with the fixture provider. No mock, no network beyond loopback, no paid API.
//!
//! A session started on `pc` from Cloud's API runs a turn and gets work in
//! progress; `orrery handoff <session> --to vps --json` moves it. While it
//! moves, a prompt on `pc` is refused (`moving`), not forked. On `vps` the
//! tree and the history are the ones `pc` had; `pc` keeps a stub that answers
//! `moved` and lets go of the kernel. Then it moves back, with what `vps`
//! changed.
//!
//! The servers are not this package's binaries, so they are built first:
//!
//! ```text
//! cargo build -p orrery-cloud -p orrery-relay
//! cargo test -p orrery-cli --test handoff_two_nodes -- --ignored
//! ```
#![cfg(feature = "cloud")]

mod common;

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::{FINAL_TAIL, base, workspace};
use serde_json::{Value, json};

const RELAY_TOKEN: &str = "two-nodes-relay-token";

/// Every line a child printed, tagged with who printed it.
type Log = Arc<Mutex<Vec<String>>>;

/// A child that is killed (by its own handle) when the test ends.
struct Proc(Child);

impl Drop for Proc {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn exe(name: &str) -> String {
    format!("{name}{}", std::env::consts::EXE_SUFFIX)
}

/// A server binary from the target directory this test was built in, copied
/// so the shared target's own file is never held open.
fn server(name: &str, into: &Path) -> PathBuf {
    let built = Path::new(env!("CARGO_BIN_EXE_orrery")).with_file_name(exe(name));
    assert!(
        built.exists(),
        "{} is not built: `cargo build -p orrery-cloud -p orrery-relay`, then run this test again",
        built.display()
    );
    let copy = into.join(exe(name));
    std::fs::copy(&built, &copy).unwrap();
    copy
}

fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

/// Read a child's stdout and stderr into `log` as lines.
fn capture(child: &mut Child, tag: &str, log: &Log) {
    let out = child
        .stdout
        .take()
        .map(|s| Box::new(s) as Box<dyn std::io::Read + Send>);
    let err = child
        .stderr
        .take()
        .map(|s| Box::new(s) as Box<dyn std::io::Read + Send>);
    for pipe in [out, err].into_iter().flatten() {
        let (log, tag) = (Arc::clone(log), tag.to_owned());
        std::thread::spawn(move || {
            for line in BufReader::new(pipe).lines().map_while(Result::ok) {
                log.lock().unwrap().push(format!("[{tag}] {line}"));
            }
        });
    }
}

fn spawn(cmd: &mut Command, tag: &str, log: &Log) -> Proc {
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap_or_else(|e| panic!("{tag} did not start: {e}"));
    capture(&mut child, tag, log);
    Proc(child)
}

/// Wait for a line in `log` matching `f`, returning what `f` took from it.
async fn line<T>(log: &Log, what: &str, secs: u64, f: impl Fn(&str) -> Option<T>) -> T {
    let until = Instant::now() + Duration::from_secs(secs);
    loop {
        if let Some(found) = log.lock().unwrap().iter().find_map(|l| f(l)) {
            return found;
        }
        assert!(
            Instant::now() < until,
            "no {what} in {secs} s; last lines:\n{}",
            tail(log)
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

fn tail(log: &Log) -> String {
    let l = log.lock().unwrap();
    l[l.len().saturating_sub(120)..].join("\n")
}

/// One machine: a home of its own, the name it joins as, its workspace.
struct Machine {
    name: &'static str,
    home: tempfile::TempDir,
    ws: tempfile::TempDir,
}

impl Machine {
    fn new(name: &'static str) -> Self {
        let home = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(home.path().join(".orrery")).unwrap();
        std::fs::create_dir_all(home.path().join("ProgramData")).unwrap();
        Self {
            name,
            home,
            ws: workspace(),
        }
    }

    /// The binary in this machine's home, its workspace not named yet.
    fn bare(&self) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_orrery"));
        cmd.env("ORRERY_SHIPPED_DIR", common::shipped());
        let home = self.home.path();
        cmd.env("HOME", home)
            .env("USERPROFILE", home)
            .env("ProgramData", home.join("ProgramData"))
            .env("COMPUTERNAME", self.name)
            .env("HOSTNAME", self.name)
            .env("NO_COLOR", "1")
            // A join here starts no node and registers nothing at login.
            .env("ORRERY_NO_AUTOSTART", "1")
            .env_remove("ORRERY_ENDPOINT")
            .env_remove("ORRERY_TOKEN")
            .env_remove("ORRERY_NODE_TOKEN")
            .env_remove("INVOCATION_ID");
        cmd
    }

    fn orrery(&self) -> Command {
        let mut cmd = self.bare();
        cmd.arg("--workspace").arg(self.ws.path());
        cmd
    }

    /// `orrery <args>` to the end, on a blocking thread.
    async fn run(&self, args: &[&str]) -> std::process::Output {
        let mut cmd = self.orrery();
        cmd.args(args).stdin(Stdio::null());
        tokio::task::spawn_blocking(move || cmd.output().unwrap())
            .await
            .unwrap()
    }
}

fn said(out: &std::process::Output) -> String {
    format!(
        "status {:?}\nstdout: {}\nstderr: {}",
        out.status.code(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

/// The control plane, as a person's web session (a bearer) uses it.
struct Api {
    http: reqwest::Client,
    cloud: String,
    web: String,
}

impl Api {
    async fn get(&self, path: &str) -> Value {
        let r = self
            .http
            .get(format!("{}/api/v1{path}", self.cloud))
            .bearer_auth(&self.web)
            .send()
            .await
            .unwrap();
        r.json().await.unwrap_or(Value::Null)
    }

    async fn post(&self, path: &str, body: &Value) -> (u16, Value) {
        let r = self
            .http
            .post(format!("{}/api/v1{path}", self.cloud))
            .bearer_auth(&self.web)
            .json(body)
            .send()
            .await
            .unwrap();
        (r.status().as_u16(), r.json().await.unwrap_or(Value::Null))
    }
}

fn cookie(r: &reqwest::Response, name: &str) -> Option<String> {
    r.headers().get_all("set-cookie").iter().find_map(|v| {
        v.to_str()
            .ok()?
            .split(';')
            .next()?
            .strip_prefix(&format!("{name}="))
            .map(str::to_owned)
    })
}

/// Sign in by magic link: the dev mailer writes it to the server's log.
async fn sign_in(cloud: &str, log: &Log) -> String {
    let http = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .unwrap();
    let r = http
        .post(format!("{cloud}/api/v1/auth/magic/start"))
        .json(&json!({ "email": "two-nodes@example.com" }))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status().as_u16(), 202);
    let browser = cookie(&r, "orrery_signin").expect("the sign-in cookie");
    let token = line(log, "magic link", 20, |l| {
        let at =
            l.find("/api/v1/auth/magic/verify?token=")? + "/api/v1/auth/magic/verify?token=".len();
        Some(
            l[at..]
                .split(|c: char| c.is_whitespace() || c == '"' || c == '\\')
                .next()?
                .to_owned(),
        )
    })
    .await;
    let r = http
        .post(format!("{cloud}/api/v1/auth/magic/verify"))
        .header("cookie", format!("orrery_signin={browser}"))
        .header("content-type", "application/x-www-form-urlencoded")
        .body(format!("token={token}"))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status().as_u16(), 303);
    cookie(&r, "orrery_session").expect("a web session")
}

/// `orrery <verb> <relay> --cloud <cloud>` (`node join`, `login`): the code it
/// prints, approved as the signed-in person.
async fn pair(m: &Machine, verb: &[&str], relay: &str, cloud: &str, api: &Api, log: &Log) {
    let tag = format!("{}:{}", m.name, verb.join(" "));
    let mut cmd = m.orrery();
    cmd.args(verb).args([relay, "--cloud", cloud]);
    let mut p = spawn(&mut cmd, &tag, log);
    let code = line(log, "pairing code", 30, |l| {
        let rest = l.strip_prefix(&format!("[{tag}] "))?;
        let at = rest.find("approve the code ")? + "approve the code ".len();
        Some(rest[at..at + 9].to_owned())
    })
    .await;
    let (status, body) = api
        .post("/pair/approve", &json!({ "user_code": code }))
        .await;
    assert_eq!(status, 200, "{body}");
    let until = Instant::now() + Duration::from_secs(30);
    let exit = loop {
        if let Some(s) = p.0.try_wait().unwrap() {
            break s;
        }
        assert!(
            Instant::now() < until,
            "{tag} did not finish:\n{}",
            tail(log)
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    assert!(exit.success(), "{tag}:\n{}", tail(log));
}

fn node_run(m: &Machine, turns: usize, log: &Log) -> Proc {
    let mut args = base(m.ws.path(), &vec!["text-turn.jsonl"; turns]);
    args.extend(["node".to_owned(), "run".to_owned()]);
    let mut cmd = m.bare();
    // The node's own narration on stderr: the eviction line is read from it.
    cmd.args(&args).env("RUST_LOG", "warn,orrery=info");
    spawn(&mut cmd, m.name, log)
}

/// The machine's id on the account, once Cloud has it `online`.
async fn online(api: &Api, name: &str) -> String {
    let until = Instant::now() + Duration::from_secs(40);
    loop {
        let v = api.get("/machines").await;
        if let Some(m) = v["machines"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|m| m["name"] == name && m["presence"] == "online")
        {
            return m["id"].as_str().unwrap().to_owned();
        }
        assert!(Instant::now() < until, "{name} never came online: {v}");
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
}

/// Where `session`'s worktree is on `m`: `orrery node status --json`.
async fn worktree(m: &Machine, session: &str) -> PathBuf {
    let until = Instant::now() + Duration::from_secs(30);
    loop {
        let out = m.run(&["node", "status", "--json"]).await;
        let v: Value = serde_json::from_slice(&out.stdout).unwrap_or(Value::Null);
        let row = v["sessions"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|s| s["id"] == session)
            .cloned();
        if let Some(ws) = row.as_ref().and_then(|r| r["repo"]["workspace"].as_str()) {
            return PathBuf::from(ws);
        }
        assert!(
            Instant::now() < until,
            "{} lists no worktree for {session}: {}",
            m.name,
            said(&out)
        );
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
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

/// A worktree's files as a person sees them: tracked, changed and untracked.
fn files(ws: &Path) -> Vec<(String, String)> {
    let listed = git(
        ws,
        &["ls-files", "--cached", "--others", "--exclude-standard"],
    );
    let mut out: Vec<(String, String)> = listed
        .lines()
        .filter(|f| ws.join(f).is_file())
        .map(|f| {
            (
                f.to_owned(),
                std::fs::read_to_string(ws.join(f))
                    .unwrap_or_default()
                    .replace("\r\n", "\n"),
            )
        })
        .collect();
    out.sort();
    out
}

/// The job Cloud holds for `session`, once it is in `state`.
async fn job_in(api: &Api, session: &str, states: &[&str]) -> Value {
    let until = Instant::now() + Duration::from_secs(90);
    loop {
        let j = api.get(&format!("/sessions/{session}/handoff")).await;
        if states.iter().any(|s| j["state"] == *s) {
            return j;
        }
        assert!(
            Instant::now() < until,
            "the move never reached {states:?}: {j}"
        );
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

/// The person's turns, as Cloud keeps the log: what both machines must hold.
async fn history(api: &Api, session: &str) -> Vec<String> {
    let (mut after, mut turns) = (String::new(), Vec::new());
    loop {
        let page = api
            .get(&format!("/sessions/{session}/log?limit=1000{after}"))
            .await;
        for e in page["entries"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|e| e["kind"] == "turn")
        {
            turns.push(e["body"]["payload"].to_string());
        }
        match page["next"].as_object() {
            Some(n) => after = format!("&after={},{}", n["epoch"], n["seq"]),
            None => return turns,
        }
    }
}

/// `orrery handoff <session> --to <to> --json` to the end: its last line.
async fn hand_off(m: &Machine, session: &str, to: &str, extra: &[&str]) -> Value {
    let mut args = vec!["handoff", session, "--to", to, "--json"];
    args.extend(extra);
    let out = m.run(&args).await;
    assert!(out.status.success(), "{}", said(&out));
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    serde_json::from_str(text.lines().last().unwrap_or_default())
        .unwrap_or_else(|_| panic!("{}", said(&out)))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs orrery-cloud and orrery-relay built: cargo build -p orrery-cloud -p orrery-relay"]
async fn a_session_moves_between_two_real_nodes_and_back() {
    // reqwest's TLS stack wants its crypto provider named (this one installs ring).
    let _ = orrery_relay::cloud::http_client();
    let tmp = tempfile::tempdir().unwrap();
    let log: Log = Arc::default();
    let (cloud_port, relay_port) = (free_port(), free_port());
    let (cloud, relay) = (
        format!("http://127.0.0.1:{cloud_port}"),
        format!("http://127.0.0.1:{relay_port}"),
    );

    // The real control plane and the real relay.
    let bin = tmp.path().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let _cloud = spawn(
        Command::new(server("orrery-cloud", &bin))
            .env("CLOUD_DEV", "1")
            .env("CLOUD_BIND", format!("127.0.0.1:{cloud_port}"))
            .env("CLOUD_BASE_URL", &cloud)
            .env("CLOUD_DATABASE_URL", tmp.path().join("cloud.db"))
            .env("RELAY_TOKEN", RELAY_TOKEN)
            .env("CLOUD_RELAY_URL", format!("ws://127.0.0.1:{relay_port}"))
            .env("CLOUD_RELAY_HTTP_URL", &relay)
            .env("CLOUD_RATE_LIMIT", "1000")
            .env("RUST_LOG", "orrery_cloud=info,info")
            .env("NO_COLOR", "1"),
        "cloud",
        &log,
    );
    let _relay = spawn(
        Command::new(server("orrery-relay", &bin))
            .args([
                "--listen",
                &format!("127.0.0.1:{relay_port}"),
                "--cloud",
                &cloud,
                "--relay-token",
                RELAY_TOKEN,
            ])
            .env("RUST_LOG", "orrery_relay=info")
            .env("NO_COLOR", "1"),
        "relay",
        &log,
    );
    let http = reqwest::Client::new();
    for url in [format!("{cloud}/healthz"), format!("{relay}/info")] {
        let until = Instant::now() + Duration::from_secs(30);
        while !http
            .get(&url)
            .send()
            .await
            .is_ok_and(|r| r.status().is_success())
        {
            assert!(
                Instant::now() < until,
                "{url} never answered:\n{}",
                tail(&log)
            );
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    }
    let api = Api {
        http,
        cloud: cloud.clone(),
        web: sign_in(&cloud, &log).await,
    };

    // Two machines join the account; the person signs this terminal in on `pc`.
    let (pc, vps) = (Machine::new("pc"), Machine::new("vps"));
    pair(&pc, &["node", "join"], &relay, &cloud, &api, &log).await;
    pair(&vps, &["node", "join"], &relay, &cloud, &api, &log).await;
    pair(&pc, &["login"], &relay, &cloud, &api, &log).await;
    let _pc_node = node_run(&pc, 4, &log);
    let pc_id = online(&api, "pc").await;

    // A session started on pc from Cloud, on a repository, with its first turn.
    let repo = tmp.path().join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    std::fs::write(repo.join("README.md"), "# two nodes\n").unwrap();
    std::fs::write(repo.join("lib.rs"), "pub fn one() {}\n").unwrap();
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-q", "-m", "first"]);
    let (status, started) = api
        .post("/sessions", &json!({ "machine_id": pc_id, "repo": repo.display().to_string(), "agent": "default", "prompt": "what is in Cargo.toml?" }))
        .await;
    assert_eq!(status, 202, "{started}");
    let id = started["id"].as_str().unwrap().to_owned();
    let until = Instant::now() + Duration::from_secs(60);
    while !history(&api, &id).await.join("").contains(FINAL_TAIL) {
        assert!(
            Instant::now() < until,
            "the first turn never reached Cloud:\n{}",
            tail(&log)
        );
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
    // Work in progress on pc: a change and an untracked file.
    let pc_ws = worktree(&pc, &id).await;
    std::fs::write(pc_ws.join("lib.rs"), "pub fn one() {}\npub fn two() {}\n").unwrap();
    std::fs::write(pc_ws.join("notes.md"), "half done\n").unwrap();
    let pc_files = files(&pc_ws);
    let pc_history = history(&api, &id).await;

    // A client attached to pc before the move, and still after it.
    let http = line(&log, "pc's address", 30, |l| {
        l.strip_prefix("[pc] ")
            .filter(|l| l.starts_with("http://"))
            .map(str::to_owned)
    })
    .await;
    let mut stays = orrery_transport::listener::ws::connect(
        &format!("{}/ws", http.trim().replace("http://", "ws://")),
        orrery_transport::frame::Hello {
            session: Some(id.clone()),
            ..orrery_transport::frame::Hello::default()
        },
        None,
    )
    .await
    .expect("attached to pc");
    stays.next_frame().await.expect("it reads the session");

    // The move, while vps is not up yet: pc agrees and waits for it, and a
    // prompt on pc meanwhile is refused, not forked.
    let mover = {
        let mut cmd = pc.orrery();
        cmd.args([
            "handoff",
            &id,
            "--to",
            "vps",
            "--include-untracked",
            "--json",
        ]);
        spawn(&mut cmd, "handoff pc→vps", &log)
    };
    job_in(&api, &id, &["ready"]).await;
    let out = pc
        .run(&[
            "attach",
            &format!("pc/{id}"),
            "--ui",
            "json",
            "-p",
            "one more thing",
        ])
        .await;
    assert!(!out.status.success(), "{}", said(&out));
    assert!(
        String::from_utf8_lossy(&out.stderr)
            .contains("this session is moving to vps; it continues there"),
        "{}",
        said(&out)
    );
    let _vps_node = node_run(&vps, 4, &log);
    online(&api, "vps").await;
    let done = job_in(&api, &id, &["done", "failed"]).await;
    assert_eq!(done["state"], "done", "{done}");
    drop(mover);

    // On vps: the same tree, the same history.
    let vps_ws = worktree(&vps, &id).await;
    assert_ne!(vps_ws, pc_ws);
    assert_eq!(files(&vps_ws), pc_files, "the same tree on vps");
    assert_eq!(
        git(&vps_ws, &["rev-parse", "--abbrev-ref", "HEAD"]),
        format!("agent/{id}")
    );
    assert_eq!(history(&api, &id).await, pc_history, "the same history");
    // The client attaches on vps by the same id: the history is there and a turn runs.
    let out = pc
        .run(&[
            "attach",
            &format!("vps/{id}"),
            "--ui",
            "json",
            "-p",
            "and now?",
        ])
        .await;
    let seen = String::from_utf8_lossy(&out.stdout).to_string();
    assert!(out.status.success(), "{}", said(&out));
    assert!(
        seen.contains("what is in Cargo.toml?") && seen.contains("Moved here from pc"),
        "{}",
        said(&out)
    );
    assert!(
        seen.contains("RUN_FINISHED") && seen.contains(FINAL_TAIL),
        "{}",
        said(&out)
    );
    // pc keeps a stub that says where it went, and lets go of the kernel.
    // The source lets go once its clients have read `moved`: ask until it has.
    let until = Instant::now() + Duration::from_secs(20);
    loop {
        let out = pc
            .run(&[
                "attach",
                &format!("pc/{id}"),
                "--ui",
                "json",
                "-p",
                "still here?",
            ])
            .await;
        assert!(!out.status.success(), "{}", said(&out));
        let err = String::from_utf8_lossy(&out.stderr).to_string();
        if err.contains("this session moved to vps") {
            break;
        }
        assert!(
            err.contains("this session is moving to vps"),
            "{}",
            said(&out)
        );
        assert!(
            Instant::now() < until,
            "pc never let the session go: {}",
            tail(&log)
        );
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    // What stayed attached starts nothing here: the session would fork.
    let why = stays
        .request(&orrery_proto::Request::TurnSubmit {
            id: orrery_proto::ReqId::new(),
            session: id.parse().unwrap(),
            input: orrery_proto::UserInput::text("one for pc"),
        })
        .await
        .expect_err("the session left pc")
        .to_string();
    assert!(why.contains("ended"), "{why}");
    drop(stays);
    line(&log, "eviction", 30, |l| {
        (l.starts_with("[pc]") && l.contains("let go of the session's kernel")).then_some(())
    })
    .await;

    // Back to pc, with what vps changed: pc's worktree is reused, as it was left.
    std::fs::write(vps_ws.join("notes.md"), "done on vps\n").unwrap();
    let vps_files = files(&vps_ws);
    // vps's turn, once its outbox has put it in Cloud.
    let until = Instant::now() + Duration::from_secs(60);
    let vps_history = loop {
        let h = history(&api, &id).await;
        if h.len() == pc_history.len() + 2 {
            break h;
        }
        assert!(
            Instant::now() < until,
            "vps's turn never reached Cloud: {h:?}"
        );
        tokio::time::sleep(Duration::from_millis(300)).await;
    };
    let back = hand_off(&pc, &id, "pc", &["--include-untracked"]).await;
    assert_eq!(back["state"], "done", "{back}");
    let pc_again = worktree(&pc, &id).await;
    assert_eq!(
        pc_again, pc_ws,
        "the worktree it left is the one it comes back to"
    );
    assert_eq!(files(&pc_again), vps_files, "the same tree back on pc");
    assert_eq!(
        history(&api, &id).await,
        vps_history,
        "the same history back on pc"
    );
    let out = pc
        .run(&[
            "attach",
            &format!("pc/{id}"),
            "--ui",
            "json",
            "-p",
            "home again",
        ])
        .await;
    let seen = String::from_utf8_lossy(&out.stdout).to_string();
    assert!(out.status.success(), "{}", said(&out));
    assert!(
        seen.contains("and now?") && seen.contains("RUN_FINISHED"),
        "{}",
        said(&out)
    );
}
