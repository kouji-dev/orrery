//! The whole journey, through the **built binary**: sign in, ask once, ask
//! interactively, and watch two other renderers draw the same turn.
//!
//! # Why a journey file, beside the files that already test each verb
//!
//! Every step below has a test of its own somewhere in this crate, and each of
//! those tests starts from a fixture built for that one step. What none of them
//! asks is whether the steps *compose* — whether the thing a person does second
//! still works after the thing they did first, in one home, one workspace and
//! one build. That is the seam this tree keeps losing: `orrery auth login`
//! answered `unrecognized subcommand` while fourteen green tests drove the flow
//! underneath it, and three ported extensions rendered perfectly in a library
//! and could not be named from the command line. `reachable.rs` states the
//! standard those cost us — *a green test the binary cannot reach does not
//! count as done* — and this file applies it to the sequence rather than to a
//! single verb.
//!
//! So every assertion here drives `CARGO_BIN_EXE_orrery`. Nothing calls a
//! library, nothing shares a process with the kernel, and each test gets its
//! own `HOME`, `USERPROFILE` and `%ProgramData%` so what it asserts is a
//! property of the build rather than of the machine it ran on.
//!
//! **No model, no network, no key.** The model is always the fixture provider:
//! one `.jsonl` per pass, the last repeating, written into the test's own
//! temporary workspace. The only "key" anywhere in this file is a string this
//! file made up, handed to a login whose store is a file under a temporary
//! state directory.

mod common;

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};

// ---------------------------------------------------------------------------
// The binary, and the sandbox every run of it gets.
// ---------------------------------------------------------------------------

/// A home and a workspace, neither of them the developer's.
///
/// `ProgramData` is created rather than merely pointed at, because the managed
/// layer is read from it and a managed `deny` on the real machine would quietly
/// change what these tests mean.
fn sandbox() -> (tempfile::TempDir, tempfile::TempDir) {
    let home = tempfile::tempdir().expect("a sandboxed home");
    let work = tempfile::tempdir().expect("a workspace");
    std::fs::create_dir_all(home.path().join("ProgramData")).expect("a sandboxed ProgramData");
    (home, work)
}

/// One run of the binary: this home, this workspace, this stdin, this
/// environment. Everything else in the file is a wrapper over it.
fn run(
    home: &Path,
    work: &Path,
    argv: &[String],
    stdin: Option<&str>,
    env: &[(&str, &str)],
) -> Output {
    use std::io::Write as _;

    let mut command = Command::new(env!("CARGO_BIN_EXE_orrery"));
    command
        .args(argv)
        .current_dir(work)
        .env("COLUMNS", "100")
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("ProgramData", home.join("ProgramData"))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (key, value) in env {
        command.env(key, value);
    }
    match stdin {
        Some(_) => command.stdin(Stdio::piped()),
        None => command.stdin(Stdio::null()),
    };
    let mut child = command.spawn().expect("the orrery binary runs");
    if let Some(text) = stdin {
        child
            .stdin
            .take()
            .expect("stdin is piped")
            .write_all(text.as_bytes())
            .expect("stdin is writable");
    }
    child.wait_with_output().expect("it finishes")
}

/// The binary with nothing on stdin.
fn orrery(home: &Path, work: &Path, argv: &[String]) -> Output {
    run(home, work, argv, None, &[])
}

/// The binary with an answer, or a prompt, waiting on stdin.
fn orrery_typing(home: &Path, work: &Path, argv: &[String], typed: &str) -> Output {
    run(home, work, argv, Some(typed), &[])
}

fn own(args: &[&str]) -> Vec<String> {
    args.iter().map(|s| (*s).to_owned()).collect()
}

/// Everything after the verb: work here, keep state here.
fn here(work: &Path) -> Vec<String> {
    own(&[
        "--workspace",
        &work.display().to_string(),
        "--state-dir",
        &work.join(".orrery").display().to_string(),
    ])
}

fn said(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

// ---------------------------------------------------------------------------
// The model: `.jsonl` passes, exactly as `node_extensions.rs` writes them.
// ---------------------------------------------------------------------------

/// A fixture pass that calls one tool with one JSON object.
fn calls(id: &str, call: &str, tool: &str, input: &str) -> String {
    let input = input.replace('"', "\\\"");
    format!(
        "{{\"t\":\"started\",\"id\":\"{id}\"}}\n\
         {{\"t\":\"tool-use-start\",\"call\":\"{call}\",\"name\":\"{tool}\"}}\n\
         {{\"t\":\"tool-use-delta\",\"call\":\"{call}\",\"json_fragment\":\"{input}\"}}\n\
         {{\"t\":\"tool-use-end\",\"call\":\"{call}\"}}\n\
         {{\"t\":\"done\",\"stop\":\"tool-use\"}}\n"
    )
}

/// A fixture pass that answers in prose and ends the turn.
fn says(id: &str, text: &str) -> String {
    format!(
        "{{\"t\":\"started\",\"id\":\"{id}\"}}\n\
         {{\"t\":\"text-delta\",\"text\":\"{text}\"}}\n\
         {{\"t\":\"done\",\"stop\":\"end-turn\"}}\n"
    )
}

/// Write a pass into the workspace and give back the `--provider` argument.
fn pass(work: &Path, name: &str, body: &str) -> Vec<String> {
    let path = work.join(name);
    std::fs::write(&path, body).expect("the stream is writable");
    own(&["--provider", &format!("fixture:{}", path.display())])
}

/// The file the model reads, and the sentence in it nothing else could invent.
///
/// The point of a nonce is that a fixture reciting its own script cannot
/// produce it: these bytes exist only on disk, so seeing them come back out of
/// a `TOOL_CALL_RESULT` is proof the tool ran.
const READ_ME: &str = "notes.md";
const ON_DISK: &str = "orrery-journey-nonce-4f1c9a: the bytes really on disk";

/// The answer the last pass gives, in every test that needs a turn to end.
const ANSWER: &str = "the journey finished";

// ---------------------------------------------------------------------------
// 1 · Auth
// ---------------------------------------------------------------------------

/// **A key a person types is stored, reported by a second process, and taken
/// back.** The four states of a login, in the order they happen.
///
/// The defect this catches is the one `cmd/auth.rs` documents: a complete
/// credential flow with no destination. A login that prints "signed in" and
/// writes nowhere passes every library test of the flow and fails the only
/// question a person asks, which is whether the *next* command knows. So the
/// status here is read by a separate `orrery` process, and the logout is
/// checked against the file rather than against the flow's own memory.
///
/// Gemini's login is a one-field form and no authorization server at all, so
/// nothing in this test dials anything. The key is a string this file invented.
#[test]
#[cfg_attr(
    not(feature = "openai-compat"),
    ignore = "this build has no openai-compat provider, so it has no gemini login: \
              cargo test -p orrery-cli --features openai-compat --test journey"
)]
fn a_gemini_key_is_stored_reported_by_the_next_process_and_taken_back() {
    const KEY: &str = "not-a-real-key-orrery-journey";
    let (home, work) = sandbox();

    // 1 · Nobody is signed in, and the exit code says so in the same number a
    //     turn that needs a login exits with.
    let before = orrery(
        home.path(),
        work.path(),
        &[here(work.path()), own(&["auth", "status", "gemini"])].concat(),
    );
    assert_eq!(
        before.status.code(),
        Some(5),
        "not signed in is exit 5: {}",
        said(&before)
    );
    assert!(
        said(&before).contains("not signed in"),
        "…and it says so in words: {}",
        said(&before)
    );

    // 2 · The login asks for one thing and is told it. The field is a secret,
    //     which on a pipe means a plain read — a prompt that tried to go
    //     through the terminal here would hang forever.
    let login = orrery_typing(
        home.path(),
        work.path(),
        &[here(work.path()), own(&["auth", "login", "gemini"])].concat(),
        &format!("{KEY}\n"),
    );
    assert!(
        login.status.success(),
        "the login succeeds: {}",
        said(&login)
    );
    assert!(
        said(&login).contains("signed in to `gemini`"),
        "…and says which grant it signed in to: {}",
        said(&login)
    );

    // 3 · It landed in the `creds` grant beside the user layer, which is the
    //     whole difference between a login and a print statement - and the
    //     reason one login works in every workspace.
    let creds = home.path().join(".orrery/credentials");
    let held = std::fs::read_to_string(&creds).expect("the grant was written");
    assert!(
        held.contains(KEY),
        "the key is held where the next run looks"
    );

    // 4 · A **second process** agrees, and says it in machine-readable form.
    let after = orrery(
        home.path(),
        work.path(),
        &[
            here(work.path()),
            own(&["auth", "status", "gemini", "--json"]),
        ]
        .concat(),
    );
    assert_eq!(
        after.status.code(),
        Some(0),
        "signed in is exit 0: {}",
        said(&after)
    );
    let state = common::jsonl(&after.stdout);
    assert_eq!(state[0]["grant"], "gemini", "{state:?}");
    assert_eq!(state[0]["state"], "ready", "{state:?}");

    // 5 · And logging out takes the key back off the disk, rather than only
    //     out of the process that is about to exit anyway.
    let out = orrery(
        home.path(),
        work.path(),
        &[here(work.path()), own(&["auth", "logout", "gemini"])].concat(),
    );
    assert!(out.status.success(), "{}", said(&out));
    let held = std::fs::read_to_string(&creds).unwrap_or_default();
    assert!(
        !held.contains(KEY),
        "a key left behind is a credential the person believes they revoked: {held}"
    );
    let last = orrery(
        home.path(),
        work.path(),
        &[here(work.path()), own(&["auth", "status", "gemini"])].concat(),
    );
    assert_eq!(
        last.status.code(),
        Some(5),
        "signed out again: {}",
        said(&last)
    );
}

/// **`GEMINI_API_KEY` alone is a sign-in.** No login, no file, no ceremony.
///
/// This is the half that used to be silently wrong. The environment fallback
/// derived one variable name from the grant — `<GRANT>_API_KEY` — which is
/// right for a vendor that happened to follow the convention and unreachable
/// for every other one. Gemini declares its own variables, and this asserts the
/// declaration is load-bearing rather than documentation: the same command, the
/// same home, differing only by what is in the environment.
#[test]
#[cfg_attr(
    not(feature = "openai-compat"),
    ignore = "this build has no openai-compat provider, so it has no gemini grant"
)]
fn the_environment_alone_satisfies_the_gemini_status() {
    let (home, work) = sandbox();
    let argv = [here(work.path()), own(&["auth", "status", "gemini"])].concat();

    // The control: the same command, the same empty home, and no variable.
    let without = run(home.path(), work.path(), &argv, None, &[]);
    assert_eq!(
        without.status.code(),
        Some(5),
        "without it there is nothing to go on: {}",
        said(&without)
    );

    let with = run(
        home.path(),
        work.path(),
        &argv,
        None,
        &[("GEMINI_API_KEY", "not-a-real-key-from-the-environment")],
    );
    assert_eq!(
        with.status.code(),
        Some(0),
        "the variable the provider declared is read: {}",
        said(&with)
    );
    assert!(
        said(&with).contains("signed in to `gemini`"),
        "…and reported as a sign-in, not as an accident: {}",
        said(&with)
    );
    // Nothing was written: an environment key is read, never adopted.
    assert!(
        !work.path().join(".orrery/credentials").exists()
            && !home.path().join(".orrery/credentials").exists(),
        "reading a variable must not leave a credential file behind"
    );
}

/// **A name nothing answers to lists what this build can sign in to.**
///
/// `orrery auth login nope` used to start a login under a grant called `nope`
/// — a command that appears to work and signs nobody in. The refusal has to
/// name the alternatives, because which providers a build has is a cargo
/// feature's business and nobody can be expected to guess.
#[test]
fn a_login_for_a_name_nothing_answers_to_lists_the_ones_that_do() {
    let (home, work) = sandbox();
    let out = orrery(
        home.path(),
        work.path(),
        &[
            here(work.path()),
            own(&["auth", "login", "not-a-provider-anywhere"]),
        ]
        .concat(),
    );
    assert_eq!(out.status.code(), Some(2), "the person typed it");
    let text = said(&out);
    assert!(
        text.contains("not-a-provider-anywhere"),
        "it names what was asked for: {text}"
    );
    assert!(
        !text.contains("unrecognized subcommand"),
        "the verb itself exists in every build: {text}"
    );
    #[cfg(feature = "openai-compat")]
    assert!(
        text.contains("gemini"),
        "…and lists the login this build does have: {text}"
    );
    #[cfg(not(feature = "openai-compat"))]
    assert!(
        text.contains("cargo feature"),
        "…and says why the list is empty, which is the only useful answer \
         when it is: {text}"
    );
}

// ---------------------------------------------------------------------------
// 2 · Command-only
// ---------------------------------------------------------------------------

/// **`orrery run -p` answers on stdout and exits 0.** The smallest complete
/// use of the product.
///
/// stdout is the answer and nothing else: a script doing `$(orrery run -p …)`
/// must not have to strip narration out of it, which is why the log lines go to
/// stderr and this asserts on a trimmed equality rather than a `contains`.
#[test]
fn one_prompt_answers_on_stdout_and_exits_zero() {
    let (home, work) = sandbox();
    let argv = [
        here(work.path()),
        pass(work.path(), "one.jsonl", &says("msg_1", ANSWER)),
        own(&["run", "-p", "are you there?"]),
    ]
    .concat();

    let out = orrery(home.path(), work.path(), &argv);
    assert_eq!(
        out.status.code(),
        Some(0),
        "exit 0: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim(),
        ANSWER,
        "the answer, and only the answer, on stdout"
    );
}

/// **The same turn as `--json` is line-delimited AG-UI, start to finish.**
///
/// Two claims that are easy to have separately and worth nothing apart: every
/// line parses as JSON on its own, and the lines are the turn. A renderer
/// downstream reads this a line at a time and cannot recover from a pretty
/// printer, a stray banner, or a run that never announces it finished.
#[test]
fn the_same_turn_as_json_is_parseable_and_carries_the_turn() {
    let (home, work) = sandbox();
    std::fs::write(work.path().join(READ_ME), ON_DISK).expect("the file the model reads");
    let argv = [
        here(work.path()),
        pass(
            work.path(),
            "one.jsonl",
            &calls(
                "msg_1",
                "0192f3a0-0000-7000-8000-00000000c001",
                "builtin.read",
                &format!("{{\"path\":\"{READ_ME}\"}}"),
            ),
        ),
        pass(work.path(), "two.jsonl", &says("msg_2", ANSWER)),
        own(&["run", "-p", "read the notes", "--json"]),
    ]
    .concat();

    let out = orrery(home.path(), work.path(), &argv);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );

    // `jsonl` panics naming the offending line, which is the only useful
    // failure message for "stdout is not JSONL".
    let frames = common::jsonl(&out.stdout);
    assert!(!frames.is_empty(), "something was emitted");
    for frame in &frames {
        assert!(
            frame
                .get("seq")
                .and_then(serde_json::Value::as_u64)
                .is_some()
                && frame
                    .get("type")
                    .and_then(serde_json::Value::as_str)
                    .is_some(),
            "every frame carries a seq and a type: {frame}"
        );
    }

    let types = common::event_types(&out.stdout);
    for expected in [
        "RUN_STARTED",
        "TOOL_CALL_START",
        "TOOL_CALL_END",
        "TOOL_CALL_RESULT",
        "TEXT_MESSAGE_END",
        "RUN_FINISHED",
    ] {
        assert!(
            types.iter().any(|t| t == expected),
            "`{expected}` is missing from {types:?}"
        );
    }
    assert!(
        String::from_utf8_lossy(&out.stdout).contains(ANSWER),
        "…and the turn's own words are in the stream, not only its shape"
    );
}

/// **The tool really ran: its result carries the bytes on disk.**
///
/// This is the one assertion in the file a fixture cannot fake. The nonce is
/// written by this test into a temporary file and appears in no `.jsonl`
/// anywhere, so a `TOOL_CALL_RESULT` containing it can only have come from
/// `builtin.read` going through the broker under a token the policy engine
/// minted. A model reciting its script produces `TOOL_CALL_START` and
/// `TOOL_CALL_END` and cannot produce this.
#[test]
fn the_tool_result_carries_the_bytes_that_are_on_disk() {
    let (home, work) = sandbox();
    std::fs::write(work.path().join(READ_ME), ON_DISK).expect("the file the model reads");
    let argv = [
        here(work.path()),
        pass(
            work.path(),
            "one.jsonl",
            &calls(
                "msg_1",
                "0192f3a0-0000-7000-8000-00000000c002",
                "builtin.read",
                &format!("{{\"path\":\"{READ_ME}\"}}"),
            ),
        ),
        pass(work.path(), "two.jsonl", &says("msg_2", ANSWER)),
        own(&["run", "-p", "read the notes", "--json"]),
    ]
    .concat();

    let out = orrery(home.path(), work.path(), &argv);
    let frames = common::jsonl(&out.stdout);
    let result = frames
        .iter()
        .find(|f| f.get("type").and_then(serde_json::Value::as_str) == Some("TOOL_CALL_RESULT"))
        .unwrap_or_else(|| {
            panic!(
                "the call never settled: {:?}\n{}",
                common::event_types(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            )
        });
    let content = result
        .get("content")
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default();
    assert!(
        content.contains(ON_DISK),
        "the result is the file's own bytes, not the fixture's recitation: {content}"
    );
}

// ---------------------------------------------------------------------------
// 3 · Interactive
// ---------------------------------------------------------------------------

/// **Bare `orrery`, a prompt on stdin, an answer, and an exit.**
///
/// No subcommand at all: this is the interactive surface, and with stdout on a
/// pipe it resolves — by role, never by name — to the machine-readable
/// renderer, which gained a stdin loop of its own so a piped session is a real
/// session rather than a renderer with nothing to render.
///
/// The exit matters as much as the answer. An interactive session outlives a
/// turn by design, so the thing that ends it is stdin closing; a loop that read
/// the prompt, answered it and then sat waiting would pass every assertion
/// about the answer and hang the pipeline that made it.
#[test]
fn a_piped_prompt_is_read_answered_and_the_process_exits() {
    let (home, work) = sandbox();
    let argv = [
        here(work.path()),
        pass(work.path(), "one.jsonl", &says("msg_1", ANSWER)),
    ]
    .concat();

    let out = orrery_typing(home.path(), work.path(), &argv, "are you there?\n");

    let types = common::event_types(&out.stdout);
    assert!(
        types.iter().any(|t| t == "RUN_STARTED"),
        "the prompt on stdin started a turn: {types:?}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        types.iter().any(|t| t == "RUN_FINISHED"),
        "…and the turn finished: {types:?}"
    );
    assert!(
        String::from_utf8_lossy(&out.stdout).contains(ANSWER),
        "…with the answer in it: {}",
        String::from_utf8_lossy(&out.stdout)
    );
    assert_eq!(
        out.status.code(),
        Some(0),
        "…and stdin closing ended the session: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

// ---------------------------------------------------------------------------
// 4 · ratatui
// ---------------------------------------------------------------------------

/// A running `orrery serve`, and the pipe endpoint it printed.
struct Served {
    child: Child,
    pipe: String,
}

impl Drop for Served {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Start a kernel with no client attached and read its endpoint off stdout.
fn serve(home: &Path, work: &Path, argv: &[String]) -> Served {
    let mut all = argv.to_vec();
    all.push("serve".to_owned());
    let mut child = Command::new(env!("CARGO_BIN_EXE_orrery"))
        .args(&all)
        .current_dir(work)
        .env("COLUMNS", "100")
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("ProgramData", home.join("ProgramData"))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the orrery binary runs");
    let mut out = BufReader::new(child.stdout.take().expect("stdout is piped"));
    let mut pipe = String::new();
    out.read_line(&mut pipe).expect("serve printed an endpoint");
    let pipe = pipe.trim().to_owned();
    assert!(
        pipe.starts_with("pipe:"),
        "the first endpoint is the pipe: {pipe}"
    );
    Served { child, pipe }
}

/// Spawn an `orrery attach`, capturing its output.
fn attach(home: &Path, work: &Path, extra: &[&str]) -> Child {
    let mut all = own(&["--workspace", &work.display().to_string(), "attach"]);
    all.extend(extra.iter().map(|s| (*s).to_owned()));
    Command::new(env!("CARGO_BIN_EXE_orrery"))
        .args(&all)
        .current_dir(work)
        .env("COLUMNS", "100")
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("ProgramData", home.join("ProgramData"))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the orrery binary runs")
}

/// **The drawing renderer actually draws, with no terminal anywhere.**
///
/// A test has no tty, and the honest way to hold a TUI to account is not to
/// skip it: `orrery-ratatui`'s host swaps its `Scrollback` for
/// `HeadlessScrollback` when there is no terminal, which is the same code path
/// a terminal takes with the terminal swapped out. That is the mechanism
/// `serve.rs` and `ported.rs` already use and this reuses it rather than
/// inventing a second one.
///
/// What it would catch: a renderer that attaches, subscribes, and paints
/// nothing — which is exactly the shape of failure that "the client connected"
/// assertions elsewhere cannot see. The turn is submitted by a *different*
/// client, in a *third* process, so what ratatui draws is a turn it did not
/// start.
///
/// The workspace is trusted first, deliberately: `serve` narrates an
/// unanswered-for workspace on stderr, and a journey that skipped the answer
/// would be asserting against a warning it caused.
#[test]
fn the_ratatui_renderer_draws_a_turn_it_did_not_start() {
    let (home, work) = sandbox();
    std::fs::write(work.path().join(READ_ME), ON_DISK).expect("the file the model reads");

    let granted = orrery(
        home.path(),
        work.path(),
        &[here(work.path()), own(&["trust", "grant"])].concat(),
    );
    assert!(
        granted.status.success(),
        "the workspace is answered for: {}",
        said(&granted)
    );

    let argv = [
        here(work.path()),
        pass(
            work.path(),
            "one.jsonl",
            &calls(
                "msg_1",
                "0192f3a0-0000-7000-8000-00000000c003",
                "builtin.read",
                &format!("{{\"path\":\"{READ_ME}\"}}"),
            ),
        ),
        pass(work.path(), "two.jsonl", &says("msg_2", ANSWER)),
    ]
    .concat();
    let served = serve(home.path(), work.path(), &argv);

    // Renderer one: the built-in TUI, drawing into a headless scrollback.
    let tui = attach(home.path(), work.path(), &[&served.pipe, "--ui", "ratatui"]);
    // Renderer two: the machine-readable one, which is also the one that asks.
    let asked = attach(
        home.path(),
        work.path(),
        &[&served.pipe, "--ui", "json", "-p", "read the notes"],
    )
    .wait_with_output()
    .expect("the json client finishes");
    assert!(
        String::from_utf8_lossy(&asked.stdout).contains("RUN_FINISHED"),
        "the turn ran: {}",
        String::from_utf8_lossy(&asked.stderr)
    );

    let drawn = tui.wait_with_output().expect("the tui client finishes");
    let text = String::from_utf8_lossy(&drawn.stdout);
    assert!(
        text.contains(ANSWER),
        "the ratatui renderer drew the answer: {text}\n{}",
        String::from_utf8_lossy(&drawn.stderr)
    );
    assert!(
        text.contains(READ_ME),
        "…and the tool call it was asked to show: {text}"
    );
}

// ---------------------------------------------------------------------------
// 5 · ink
// ---------------------------------------------------------------------------

/// `harness/clients/ink/dist/index.js`, from this crate's directory.
fn ink_bundle() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../clients/ink/dist/index.js")
}

/// A red bar that means "you do not have node" helps nobody.
fn ink_or_skip() -> Option<PathBuf> {
    let node = Command::new("node")
        .arg("--version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    if !node {
        eprintln!("skipped: no `node` on PATH");
        return None;
    }
    let bundle = ink_bundle();
    if !bundle.exists() {
        eprintln!("skipped: no ink bundle; run `pnpm -C harness/clients/ink build`");
        return None;
    }
    Some(bundle)
}

/// **A client this binary has never heard of is selected by a table and
/// reaches the kernel.**
///
/// `--ui ink` used to be a branch inside the binary: a hardcoded relative path
/// into this repository's build directory, an environment variable to override
/// it, and an error type naming it. That branch was the privilege — a client
/// written by somebody else could not be selected at all, because selecting one
/// meant editing an enum in core. `ink` is an ordinary id now, and the only
/// thing that makes it work is five lines of configuration.
///
/// So this test writes those five lines into the **user** layer, which needs no
/// trust decision, and asserts the binary spawned what they describe and handed
/// it a kernel it could reach. What is asserted is the attach, not the drawing:
/// Ink puts stdin into raw mode as it mounts, so a client spawned without a
/// terminal refuses at the render and not at the connection — and reaching that
/// refusal means the endpoint and the session arrived.
///
/// Skipped with a reason when Node or the bundle is missing; a missing
/// toolchain is not a defect in this build.
#[test]
fn the_ink_client_is_selected_by_its_table_and_reaches_the_kernel() {
    let Some(bundle) = ink_or_skip() else {
        return;
    };
    let (home, work) = sandbox();
    // Answered for, so the only narration left is the client's own.
    let granted = orrery(
        home.path(),
        work.path(),
        &[here(work.path()), own(&["trust", "grant"])].concat(),
    );
    assert!(granted.status.success(), "{}", said(&granted));

    // The five lines. `command` and `args` and nothing privileged: the same
    // shape a stranger's client would have, with different words in it.
    std::fs::create_dir_all(home.path().join(".orrery")).expect("the user layer");
    std::fs::write(
        home.path().join(".orrery/config.toml"),
        format!(
            "[ui.ink]\nlabel = \"Ink\"\ncommand = \"node\"\nargs = [{bundle:?}]\n\
             probe = [\"node\", \"--version\"]\n",
            bundle = bundle.display().to_string()
        ),
    )
    .expect("the user config");

    let argv = [
        here(work.path()),
        pass(work.path(), "one.jsonl", &says("msg_1", ANSWER)),
        own(&["--ui", "ink"]),
    ]
    .concat();
    let out = orrery(home.path(), work.path(), &argv);
    let text = said(&out);

    assert!(
        !text.contains("there is no `ink` client"),
        "the table is what registers it, and it did: {text}"
    );
    // The bundle was found and loaded. Without this the four negatives below
    // are all satisfied by a Node that never got as far as our code, which is
    // the shape a vacuous green takes here.
    assert!(
        !text.contains("Cannot find module") && !text.contains("MODULE_NOT_FOUND"),
        "the argv the table wrote did not resolve to the bundle: {text}"
    );
    assert!(
        !text.contains("no endpoint"),
        "every client is handed ORRERY_ENDPOINT, whatever its table says: {text}"
    );
    assert!(
        !text.contains("cannot reach the kernel"),
        "the client was started and could not reach what started it: {text}"
    );
    // The positive half. Ink asks for raw mode as it *mounts*, which is after
    // it has attached and drawn its first frame — the chrome is in this output
    // too. Reaching that refusal is the proof the endpoint and the session
    // arrived, and it is the only thing a process with no terminal cannot get
    // past.
    assert!(
        text.contains("orrery ink: ") && text.contains("Raw mode"),
        "the only thing left in its way should be the missing terminal: {text}"
    );
    assert!(
        !text.contains("panicked"),
        "and none of this is a stack trace: {text}"
    );
}

// ── `orrery providers`: which models can this binary reach ──────────────────

/// The question that cost time before there was a way to ask it.
///
/// Providers are behind cargo features and off by default, so two binaries that
/// look identical differ in what they can reach, and the failure arrives hours
/// later as `this build has no `gemini` provider`. The answer used to exist only
/// as `--provider ? run -p x` — name something wrong on purpose and read the
/// refusal — which works and which nobody discovers.
#[test]
fn providers_lists_what_this_build_can_reach() {
    let home = tempfile::tempdir().expect("a sandboxed home");
    let work = tempfile::tempdir().expect("a workspace");
    std::fs::create_dir_all(home.path().join("ProgramData")).expect("a sandboxed ProgramData");

    let out = orrery(home.path(), work.path(), &own(&["providers"]));
    let listed = String::from_utf8_lossy(&out.stdout);

    assert_eq!(out.status.code(), Some(0), "{listed}");
    assert!(listed.contains("PROVIDER"), "a header: {listed}");
    // `fixture` is in every build: it is the one provider that opens no socket,
    // which is why the whole suite runs without a key.
    assert!(listed.contains("fixture"), "{listed}");
}

/// The `KEY` column reads the environment, so it is the answer to "why is it
/// refusing" rather than a restatement of the manifest.
#[cfg_attr(
    not(feature = "openai-compat"),
    ignore = "needs: cargo test -p orrery-cli --features openai-compat"
)]
#[test]
fn the_key_column_follows_the_environment() {
    let home = tempfile::tempdir().expect("a sandboxed home");
    let work = tempfile::tempdir().expect("a workspace");
    std::fs::create_dir_all(home.path().join("ProgramData")).expect("a sandboxed ProgramData");

    let without =
        String::from_utf8_lossy(&orrery(home.path(), work.path(), &own(&["providers"])).stdout)
            .to_string();

    let with = std::process::Command::new(env!("CARGO_BIN_EXE_orrery"))
        .arg("providers")
        .current_dir(work.path())
        .env("HOME", home.path())
        .env("USERPROFILE", home.path())
        .env("ProgramData", home.path().join("ProgramData"))
        .env("GEMINI_API_KEY", "a-key-that-is-present")
        .env("NO_COLOR", "1")
        .stdin(std::process::Stdio::null())
        .output()
        .expect("the orrery binary runs");
    let with = String::from_utf8_lossy(&with.stdout).to_string();

    let row = |text: &str| {
        text.lines()
            .find(|l| l.starts_with("gemini"))
            .unwrap_or_else(|| panic!("gemini is listed: {text}"))
            .to_owned()
    };
    assert!(row(&without).contains("missing"), "{without}");
    assert!(
        row(&with).contains("set"),
        "the column reads the variable the provider declared: {with}"
    );
}
