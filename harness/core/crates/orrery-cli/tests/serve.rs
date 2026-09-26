//! `orrery serve` + `orrery attach` — **the "no privileged client" proof**.
//!
//! One kernel, two renderers, neither of them in the process that owns the
//! kernel. Both reach it over the same named pipe, through the same handshake
//! and the same control RPC, and both render the same turn.

mod common;

use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use common::{FINAL_TAIL, args, base, orrery};

/// A running `orrery serve`, and the endpoints it printed.
struct Served {
    child: Child,
    pipe: String,
    http: String,
    session: String,
}

impl Drop for Served {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Start a kernel with no client attached and read its endpoints off stdout.
fn serve(dir: &std::path::Path, streams: &[&str]) -> Served {
    serve_in(dir, streams, None)
}

/// The same, with a home of its own when `home` is given.
fn serve_in(dir: &std::path::Path, streams: &[&str], home: Option<&std::path::Path>) -> Served {
    let mut args = base(dir, streams);
    args.push("serve".to_owned());
    let mut command = Command::new(env!("CARGO_BIN_EXE_orrery"));
    if let Some(home) = home {
        command
            .env("HOME", home)
            .env("USERPROFILE", home)
            .env("ProgramData", home.join("ProgramData"));
    }
    let mut child = command
        .args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the orrery binary runs");
    let mut out = BufReader::new(child.stdout.take().expect("stdout is piped"));
    let mut err = BufReader::new(child.stderr.take().expect("stderr is piped"));
    let mut pipe = String::new();
    let mut http = String::new();
    out.read_line(&mut pipe).expect("serve printed an endpoint");
    out.read_line(&mut http).expect("serve printed an endpoint");
    let pipe = pipe.trim().to_owned();
    let http = http.trim().to_owned();
    assert!(
        pipe.starts_with("pipe:"),
        "the first endpoint is the pipe: {pipe}"
    );
    assert!(
        http.starts_with("http://"),
        "the second endpoint is HTTP: {http}"
    );
    // **Scan, do not read one line.** stderr is narration, and `serve` may
    // narrate other things first — a workspace nobody has answered for is not
    // trusted, and saying so out loud is the point of that line. A test that
    // assumed the session was narration line 1 failed the moment anything else
    // had something to say, which is a test bug rather than a product one.
    let mut session = String::new();
    let mut line = String::new();
    while {
        line.clear();
        err.read_line(&mut line).expect("serve narrates") > 0
    } {
        if let Some(id) = line.trim().strip_prefix("orrery: session ") {
            session = id.to_owned();
            break;
        }
    }
    assert!(!session.is_empty(), "serve names the session on stderr");
    Served {
        child,
        pipe,
        http,
        session,
    }
}

/// Spawn an `orrery attach`, capturing its output.
fn attach(dir: &std::path::Path, extra: &[&str]) -> Child {
    let mut all = vec![
        "--workspace".to_owned(),
        dir.display().to_string(),
        "attach".to_owned(),
    ];
    all.extend(extra.iter().map(|s| (*s).to_owned()));
    Command::new(env!("CARGO_BIN_EXE_orrery"))
        .args(&all)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the orrery binary runs")
}

/// **The "no privileged client" proof.** Two renderers, one session, one turn,
/// and neither of them is the process holding the kernel.
///
/// The second renderer is the `json` client rather than Ink: Ink's only way to
/// start a turn is a keystroke in its composer, and AG-UI's HTTP transport has
/// no passive subscribe route, so a headless Ink cannot be made to render a
/// turn it did not itself start. See the amended Done-when bullet in
/// `17-cli.md`.
#[test]
fn two_renderers_one_session() {
    let dir = common::workspace();
    let served = serve(dir.path(), &["tool-call.jsonl", "text-turn.jsonl"]);

    // Renderer one: the built-in TUI, drawing without a terminal.
    let tui = attach(dir.path(), &[&served.pipe, "--ui", "ratatui"]);
    // Renderer two: the json client, which also submits the turn.
    let json = attach(
        dir.path(),
        &[&served.pipe, "--ui", "json", "-p", "what is in Cargo.toml?"],
    );

    let json = json.wait_with_output().expect("the json client finishes");
    let tui = tui.wait_with_output().expect("the tui client finishes");

    let json_out = String::from_utf8_lossy(&json.stdout);
    assert!(
        json_out.contains("RUN_FINISHED"),
        "the json renderer saw the turn end: {json_out}"
    );
    assert!(json_out.contains(FINAL_TAIL), "…and its text: {json_out}");

    let tui_out = String::from_utf8_lossy(&tui.stdout);
    assert!(
        tui_out.contains("three crates"),
        "the ratatui renderer drew the same turn: {tui_out}"
    );
}

/// The session outlives the client that started the turn.
///
/// The submitting client is killed as soon as it has asked; re-attaching from
/// the start replays a turn that ran with nobody watching.
#[test]
fn outlives_a_client() {
    let dir = common::workspace();
    let served = serve(dir.path(), &["tool-call.jsonl", "text-turn.jsonl"]);

    let mut first = attach(
        dir.path(),
        &[&served.pipe, "--ui", "json", "-p", "what is in Cargo.toml?"],
    );
    // Long enough for the submit to have been written, short enough that the
    // turn is still the kernel's problem and not this client's.
    std::thread::sleep(Duration::from_millis(50));
    let _ = first.kill();
    let _ = first.wait();

    // Re-attach from the beginning. `--since 0` is "everything after seq 0".
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let out = attach(dir.path(), &[&served.pipe, "--ui", "json", "--since", "0"])
            .wait_with_output()
            .expect("the re-attached client finishes");
        let text = String::from_utf8_lossy(&out.stdout).into_owned();
        if text.contains("RUN_FINISHED") {
            assert!(
                text.contains(FINAL_TAIL),
                "the replay carries what the turn said: {text}"
            );
            return;
        }
        assert!(
            Instant::now() < deadline,
            "the turn never completed without a client attached: {text}"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// The endpoint `serve` prints is one `attach` accepts and one
/// `ORRERY_ENDPOINT` carries — one string with a scheme prefix, and one parser.
///
/// **Both** endpoints, as of `GET /events`: the HTTP one used to be refused,
/// because AG-UI's transport was run-scoped and a passive attach would have sat
/// on a connection that never delivered anything. The transport now has a
/// passive subscribe route, so the only thing `attach` refuses is `inproc:`.
#[test]
fn the_endpoint_round_trips() {
    let dir = common::workspace();
    let served = serve(dir.path(), &["text-turn.jsonl"]);

    let out = orrery(&args(
        &["--workspace".to_owned(), dir.path().display().to_string()],
        &["attach", "inproc:", "--ui", "json"],
    ));
    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("inproc:"),
        "and it says what to use instead: {stderr}"
    );
    drop(served);
}

/// `attach http://…` subscribes to a session it did not start.
///
/// This is the half plan 08's Done-when was missing: the HTTP listener grew a
/// `GET /events` route, so an SSE client — this one, Ink, any AG-UI client —
/// renders somebody else's turn instead of only the run it posted itself.
#[test]
fn attach_over_http_renders_the_turn() {
    let dir = common::workspace();
    let served = serve(dir.path(), &["tool-call.jsonl", "text-turn.jsonl"]);

    // The watcher: HTTP, passive, replaying from the start of the session.
    let watcher = attach(dir.path(), &[&served.http, "--ui", "json", "--since", "0"]);
    // The submitter: the pipe, because one of them has to ask.
    let submitter = attach(
        dir.path(),
        &[&served.pipe, "--ui", "json", "-p", "what is in Cargo.toml?"],
    );

    let submitter = submitter
        .wait_with_output()
        .expect("the submitter finishes");
    assert!(
        String::from_utf8_lossy(&submitter.stdout).contains("RUN_FINISHED"),
        "the pipe client saw the turn end"
    );
    let watcher = watcher.wait_with_output().expect("the watcher finishes");
    let seen = String::from_utf8_lossy(&watcher.stdout);
    assert!(
        seen.contains("RUN_FINISHED"),
        "the HTTP client saw the turn end: {seen}"
    );
    assert!(seen.contains(FINAL_TAIL), "…and what it said: {seen}");
}

/// `--ui <id>` for a client nothing registered lists what is registered.
///
/// This replaces a test that asserted the opposite arrangement: `--ui ink` used
/// to reach a launcher built into the binary, with its own environment variable
/// pointing at a bundle inside this repository, and the check was that the
/// launcher complained sensibly when the bundle was missing. That launcher was
/// the privilege - one client the binary knew the build layout of, reached by a
/// branch no third party could ever be on.
///
/// `ink` is now an ordinary id. A build that has not been told about it has not
/// been told about it, and says so by naming every id that would have worked -
/// which is the only answer that helps somebody whose client is one of an open
/// set.
#[test]
fn an_unregistered_client_lists_what_is_registered() {
    let dir = common::workspace();
    let mut args = base(dir.path(), &["text-turn.jsonl"]);
    args.push("--ui".to_owned());
    args.push("ink".to_owned());
    let out = Command::new(env!("CARGO_BIN_EXE_orrery"))
        .args(&args)
        .stdin(Stdio::null())
        .output()
        .expect("the orrery binary runs");

    assert_eq!(
        out.status.code(),
        Some(2),
        "a misconfiguration, not a crash"
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("there is no `ink` client"),
        "it names what was asked for: {stderr}"
    );
    assert!(
        stderr.contains("ratatui") && stderr.contains("json"),
        "...and every id that would have worked: {stderr}"
    );
    assert!(
        stderr.contains("[ui.<id>]"),
        "...and how to add one: {stderr}"
    );
    assert!(
        !stderr.contains("panicked"),
        "and it is not a stack trace: {stderr}"
    );
}

/// The Ink client reaches the same kernel over the endpoint `serve` printed,
/// with nothing but `ORRERY_ENDPOINT` and `ORRERY_SESSION` to go on.
///
/// What is asserted is the **attach**, not the drawing: Ink puts stdin into raw
/// mode as it mounts, so a client spawned without a terminal refuses at the
/// render and not at the connection. Reaching that refusal means
/// `session.attach` was accepted — which is the half of the contract this
/// command owns. Skipped when Node or the built bundle is absent.
#[test]
fn the_ink_client_reaches_the_kernel() {
    let bundle =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../clients/ink/dist/index.js");
    if !bundle.exists() || Command::new("node").arg("--version").output().is_err() {
        eprintln!("skipped: no node, or `pnpm -C harness/clients/ink build` has not been run");
        return;
    }

    let dir = common::workspace();
    let served = serve(dir.path(), &["text-turn.jsonl"]);
    let out = Command::new("node")
        .arg(&bundle)
        .env("ORRERY_ENDPOINT", &served.http)
        .env("ORRERY_SESSION", &served.session)
        .stdin(Stdio::null())
        .output()
        .expect("node runs");

    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        !stderr.contains("cannot reach the kernel"),
        "the Ink client could not attach: {stderr}"
    );
    assert!(
        stderr.is_empty() || stderr.contains("Raw mode"),
        "the only thing left in its way is the missing terminal: {stderr}"
    );
}

/// A client that attaches after `serve` started still gets the screen the host
/// declared (decision 0002): the handshake re-sends the UI document as a
/// `STATE_SNAPSHOT`, whatever the replay ring still holds. Over the pipe and
/// over HTTP alike.
#[test]
fn a_late_client_gets_the_declared_screen() {
    let dir = common::workspace();
    let served = serve(dir.path(), &["text-turn.jsonl"]);

    let watcher = attach(dir.path(), &[&served.http, "--ui", "json", "--since", "0"]);
    let submitter = attach(
        dir.path(),
        &[&served.pipe, "--ui", "json", "-p", "what is in Cargo.toml?"],
    );
    let submitter = submitter.wait_with_output().expect("the submitter finishes");
    let watcher = watcher.wait_with_output().expect("the watcher finishes");

    for (who, out) in [("pipe", &submitter.stdout), ("http", &watcher.stdout)] {
        let seen = String::from_utf8_lossy(out);
        let screen = seen
            .lines()
            .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
            .find(|e| e["type"] == "STATE_SNAPSHOT" && !e["snapshot"]["ui"].is_null())
            .unwrap_or_else(|| panic!("the {who} client was sent the screen: {seen}"));
        let ui = &screen["snapshot"]["ui"];
        assert_eq!(ui["nodes"][ui["root"].as_str().unwrap()]["mode"], "fullscreen", "{ui}");
        assert!(
            ui["nodes"].as_object().unwrap().values().any(|n| n["type"] == "banner"),
            "{ui}"
        );
        assert!(seen.contains("RUN_FINISHED"), "and the turn: {seen}");
    }
}

/// `POST /control` over a plain socket: the one route a test needs, with no
/// HTTP client in the dependency tree.
fn post_control(http: &str, body: &serde_json::Value) -> String {
    use std::io::{Read, Write};
    let host = http
        .trim_start_matches("http://")
        .split('/')
        .next()
        .expect("the endpoint names a host");
    let body = body.to_string();
    let mut socket = std::net::TcpStream::connect(host).expect("the HTTP listener answers");
    write!(
        socket,
        "POST /control HTTP/1.1\r\nHost: {host}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
    .expect("the request is written");
    let mut answer = String::new();
    socket
        .read_to_string(&mut answer)
        .expect("the answer is read");
    answer
}

fn heartbeat(path: &std::path::Path) -> u64 {
    std::fs::metadata(path).map(|m| m.len()).unwrap_or(0)
}

/// Decision 0005, non-interactive: `turn.cancel` stops a running `!command`
/// flow, and the command's own children die with it — the contained spawn
/// holds the whole tree.
#[test]
fn turn_cancel_stops_a_shell_flow_and_its_tree() {
    let dir = common::workspace();
    let served = serve(dir.path(), &["text-turn.jsonl"]);
    let beat = dir.path().join("heartbeat.txt");
    // A grandchild of the kernel: the shell starts it, and it writes on its
    // own until something kills it. A script file, so the line holds no
    // quotes for `cmd /C` to mangle.
    #[cfg(windows)]
    let line = {
        std::fs::write(
            dir.path().join("beat.ps1"),
            "while ($true) { Add-Content -LiteralPath heartbeat.txt -Value 1; Start-Sleep -Milliseconds 50 }",
        )
        .unwrap();
        "powershell -NoProfile -ExecutionPolicy Bypass -File beat.ps1".to_owned()
    };
    #[cfg(not(windows))]
    let line = {
        std::fs::write(
            dir.path().join("beat.sh"),
            "( while true; do echo 1 >> heartbeat.txt; sleep 0.05; done ) & wait",
        )
        .unwrap();
        "sh beat.sh".to_owned()
    };

    let answer = post_control(
        &served.http,
        &serde_json::json!({
            "t": "command",
            "id": orrery_proto::ReqId::new().to_string(),
            "session": served.session,
            "name": "!",
            "args": line,
        }),
    );
    assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");

    let started = Instant::now();
    while heartbeat(&beat) == 0 {
        assert!(
            started.elapsed() < Duration::from_secs(20),
            "the command never started"
        );
        std::thread::sleep(Duration::from_millis(100));
    }

    // Any id no turn answers to: a client stopping "the live run" need not
    // know the flow's.
    let answer = post_control(
        &served.http,
        &serde_json::json!({
            "t": "turn.cancel",
            "id": orrery_proto::ReqId::new().to_string(),
            "session": served.session,
            "turn": orrery_proto::TurnId::new().to_string(),
        }),
    );
    assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");

    std::thread::sleep(Duration::from_millis(800));
    let after = heartbeat(&beat);
    std::thread::sleep(Duration::from_millis(800));
    assert_eq!(
        after,
        heartbeat(&beat),
        "the command's tree outlived the cancel: the heartbeat kept growing"
    );
    drop(served);
}

/// Decision 0008, non-interactive: `run.send` starts a run when none is going,
/// and joins the one in flight when it is — one run, the steer inside it, and
/// its answer names what happened.
#[test]
fn run_send_joins_the_run_in_flight() {
    let dir = common::workspace();
    // A first pass slow enough that the second send finds the run working.
    let slow = dir.path().join("slow.jsonl");
    std::fs::write(
        &slow,
        concat!(
            "{\"t\":\"started\",\"id\":\"msg_slow\"}\n",
            "{\"delay_ms\":1500,\"t\":\"text-delta\",\"text\":\"Looking.\"}\n",
            "{\"t\":\"done\",\"stop\":\"end-turn\"}\n",
        ),
    )
    .unwrap();
    let slow = slow.display().to_string();
    let served = serve(dir.path(), &[&slow, "text-turn.jsonl"]);
    let watcher = attach(dir.path(), &[&served.http, "--ui", "json", "--since", "0"]);

    let send = |text: &str, target: &str| {
        post_control(
            &served.http,
            &serde_json::json!({
                "t": "run.send",
                "id": orrery_proto::ReqId::new().to_string(),
                "session": served.session,
                "input": { "text": text },
                "target": target,
            }),
        )
    };
    let first = send("fix the test", "steer");
    assert!(first.contains("\"started\""), "{first}");
    std::thread::sleep(Duration::from_millis(300));
    let second = send("use vitest, not jest", "steer");
    assert!(second.contains("\"delivered\""), "joined, not a second run: {second}");

    let started = Instant::now();
    let mut out = watcher;
    let seen = loop {
        std::thread::sleep(Duration::from_millis(200));
        if started.elapsed() > Duration::from_secs(30) {
            let _ = out.kill();
            let o = out.wait_with_output().unwrap();
            panic!("no run end: {}", String::from_utf8_lossy(&o.stdout));
        }
        if let Ok(Some(_)) = out.try_wait() {
            let o = out.wait_with_output().unwrap();
            break String::from_utf8_lossy(&o.stdout).into_owned();
        }
        // The watcher follows until the kernel goes; stop the kernel once the
        // run has had time to finish both passes.
        if started.elapsed() > Duration::from_secs(4) {
            drop(served);
            let o = out.wait_with_output().unwrap();
            break String::from_utf8_lossy(&o.stdout).into_owned();
        }
    };
    assert_eq!(
        seen.matches("RUN_STARTED").count(),
        1,
        "one run, the steer inside it: {seen}"
    );
    assert!(seen.contains("orrery.steer"), "the steer is drawn in the run: {seen}");
    assert!(seen.contains("use vitest, not jest"), "{seen}");
    assert!(seen.contains("RUN_FINISHED"), "{seen}");
}

/// Decision 0016, over the control wire: a client watches one key of one
/// extension (`state.watch` answers its value now), hears each change as an
/// `orrery.state.changed` frame carrying its watch id, and stops with
/// `state.unwatch`. A private key is refused, naming it.
#[test]
fn a_client_watches_extension_state_over_the_control_wire() {
    let home = common::home_with("[extensions.theme]
default = \"dark\"
");
    let dir = common::workspace();
    let toggling = dir.path().join("toggle.jsonl");
    std::fs::write(
        &toggling,
        concat!(
            "{\"t\":\"started\",\"id\":\"msg_toggle\"}
",
            "{\"t\":\"tool-use-start\",\"call\":\"0192f3a0-0000-7000-8000-0000000000d1\",\"name\":\"call_action\"}
",
            "{\"t\":\"tool-use-delta\",\"call\":\"0192f3a0-0000-7000-8000-0000000000d1\",\"json_fragment\":\"{\\\"extension\\\":\\\"theme\\\",\\\"action\\\":\\\"toggle\\\"}\"}
",
            "{\"t\":\"tool-use-end\",\"call\":\"0192f3a0-0000-7000-8000-0000000000d1\"}
",
            "{\"t\":\"done\",\"stop\":\"tool-use\"}
",
        ),
    )
    .unwrap();
    let toggling = toggling.display().to_string();
    let served = serve_in(dir.path(), &[&toggling, "text-turn.jsonl"], Some(home.path()));
    let watcher = attach(dir.path(), &[&served.http, "--ui", "json", "--since", "0"]);
    let control = |body: serde_json::Value| post_control(&served.http, &body);
    let id = || orrery_proto::ReqId::new().to_string();

    let watched = control(serde_json::json!({
        "t": "state.watch", "id": id(), "session": served.session, "ext": "theme", "key": "current",
    }));
    assert!(watched.contains("\"value\":\"dark\""), "its value now: {watched}");
    let watch: u64 = watched
        .split("\"watch\":")
        .nth(1)
        .and_then(|rest| rest.split(|c: char| !c.is_ascii_digit()).next())
        .and_then(|n| n.parse().ok())
        .unwrap_or_else(|| panic!("a watch id: {watched}"));

    let private = control(serde_json::json!({
        "t": "state.watch", "id": id(), "session": served.session, "ext": "theme", "key": "history",
    }));
    assert!(private.contains("theme.history"), "refused, naming the key: {private}");

    let started = control(serde_json::json!({
        "t": "run.send", "id": id(), "session": served.session, "input": { "text": "toggle the theme" },
    }));
    assert!(started.contains("\"started\""), "{started}");
    std::thread::sleep(Duration::from_secs(3));
    let stopped = control(serde_json::json!({
        "t": "state.unwatch", "id": id(), "session": served.session, "watch": watch,
    }));
    assert!(stopped.contains("\"stopped\":true"), "{stopped}");
    drop(served);
    let seen = String::from_utf8_lossy(&watcher.wait_with_output().unwrap().stdout).into_owned();
    let changed: Vec<&str> = seen.lines().filter(|l| l.contains("orrery.state.changed")).collect();
    assert_eq!(changed.len(), 1, "one change, for this watch: {seen}");
    assert!(
        changed[0].contains(&format!("\"watch\":{watch}")) && changed[0].contains("\"value\":\"light\""),
        "{}",
        changed[0]
    );
}
