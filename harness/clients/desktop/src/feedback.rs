//! Send feedback (decision 0170): the desktop's dialog (`ui/feedback.tsx`) asks the host, never sends from the
//! view's JS. The host posts one JSON form to the form-to-mail endpoint of `[feedback] url` (Web3Forms's
//! `https://api.web3forms.com/submit` by default, with `[feedback] key` as its `access_key`) and says how it went.
//!
//! `orrery.feedback { op: "about" }` answers `{ on, version, system, mail }`: whether sending is on (`url = ""` turns
//! it off, and so does the default url with no key), the line shown as "Sent with it", and where the mail app writes
//! instead. The key is never in an answer, a refusal or the log.
//! `orrery.feedback { op: "send", kind, message, email? }` answers `{ ok: true }` or `{ ok: false, why, fix, offline }`.
//! `{ op: "asker" }`: the shell can show an agent's ask; `{ op: "answer", id, allow }`: the person's press, `{ ok }`.
//!
//! What is posted: the access key when there is one, `subject` and `from_name` (Web3Forms's mail header), the kind,
//! the message, the email when given (also as `replyto`), Orrery's version and the system's name. Nothing else.
//!
//! Error reports (decision 0182): the errors and Orrery's own warnings that `orrery_app::log` wrote wait in
//! `logs/desktop.report` and go the same way ([`report`]) after [`REPORT_EVERY`], or sooner at [`REPORT_SIZE`]. Off with `[feedback] errors = false`, and while there
//! is no service to post to (`url = ""` or `key = ""`; the team's key is the default, decision 0183).
//!
//! The action `orrery.feedback` (`orrery command run orrery.feedback --input '{"kind":…,"message":…}'`): an agent
//! asks, the person answers in the window's confirm dialog every time (the kind and the whole message, hidden
//! characters written out), and only their press on Send sends it, through the dialog's own path ([`deliver`]). One
//! ask waits at most ([`Gate`]); nobody to ask, no answer in [`ASK_WAIT`], or sending off: refused, never sent.
//!
//! Limits: one try, [`TIMEOUT`] long; a message of at most [`MAX_MESSAGE`] characters; https only outside tests; no
//! delivery is known past the service's answer; a send the person cancels in the dialog still runs here to its end.

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc,
    },
    time::Duration,
};

use nsh_engine::HostCall;
use orrery_app::host::Core;
use orrery_config::ade::{FEEDBACK_MAIL, in_force};
use parking_lot::Mutex;
use serde_json::{Value, json};

/// The most a message may hold, in characters (the board: 5,000, a counter from 4,500).
pub const MAX_MESSAGE: usize = 5000;
/// How long the service has to answer (the board's failed state says 15 s).
pub const TIMEOUT: Duration = Duration::from_secs(15);
/// How long an agent's ask waits for the person: with [`TIMEOUT`], inside the node's 40 s for a run.
pub const ASK_WAIT: Duration = Duration::from_secs(20);
/// The action's id, as `orrery command` names it.
pub const ACTION: &str = "orrery.feedback";

/// A kind of feedback, in the dialog's words and order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Bug,
    Feature,
    Other,
}

impl Kind {
    pub const ALL: [Kind; 3] = [Kind::Bug, Kind::Feature, Kind::Other];

    pub const fn as_str(self) -> &'static str {
        match self {
            Kind::Bug => "Bug report",
            Kind::Feature => "Feature request",
            Kind::Other => "Other",
        }
    }

    /// # Errors
    ///
    /// Not one of the three; the text given is not echoed (it is the caller's, of any size).
    pub fn parse(s: &str) -> Result<Self, Refused> {
        Self::ALL
            .into_iter()
            .find(|k| k.as_str() == s)
            .ok_or_else(|| {
                refused(
                    "The kind is not one of the three.",
                    "Pick Bug report, Feature request or Other.",
                )
            })
    }
}

/// A message that may be sent: trimmed, not empty, at most [`MAX_MESSAGE`] characters. Only [`Message::new`] makes one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message(String);

impl Message {
    /// # Errors
    ///
    /// Empty once trimmed, or too long.
    pub fn new(text: &str) -> Result<Self, Refused> {
        let text = text.trim();
        if text.is_empty() {
            return Err(refused(
                "The message is empty.",
                "Write what happened, or what you would like.",
            ));
        }
        let n = text.chars().count();
        if n > MAX_MESSAGE {
            return Err(refused(
                format!("The message has {n} characters; {MAX_MESSAGE} at most."),
                "Shorten it, or copy it and send it from your mail app.",
            ));
        }
        Ok(Self(text.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// What is sent, checked once at construction: the dialog's send and the action both make one with [`Note::new`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Note {
    pub kind: Kind,
    pub message: Message,
    /// Trimmed, shaped as an address; `None` when not given or empty.
    pub email: Option<String>,
}

impl Note {
    /// # Errors
    ///
    /// No kind or an unknown one, an empty or too long message, an email that is not shaped as one; in that order.
    pub fn new(kind: &str, message: &str, email: Option<&str>) -> Result<Self, Refused> {
        let kind = Kind::parse(kind)?;
        let message = Message::new(message)?;
        let email = email.map(str::trim).filter(|e| !e.is_empty());
        if email.is_some_and(|e| !email_ok(e)) {
            return Err(refused(
                "The email does not read as an address.",
                "Write it as name@example.com, or leave it empty.",
            ));
        }
        Ok(Self {
            kind,
            message,
            email: email.map(str::to_owned),
        })
    }
}

/// Why it was not sent, and what to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refused {
    pub why: String,
    pub fix: String,
    /// No network, or no answer: the dialog shows its offline state.
    pub offline: bool,
}

fn refused(why: impl Into<String>, fix: impl Into<String>) -> Refused {
    Refused {
        why: why.into(),
        fix: fix.into(),
        offline: false,
    }
}

/// The system's name as the line says it.
pub fn system() -> &'static str {
    match std::env::consts::OS {
        "windows" => "Windows",
        "macos" => "macOS",
        "linux" => "Linux",
        other => other,
    }
}

/// Is `email` shaped as an address (`something@something`, no space)?
pub fn email_ok(email: &str) -> bool {
    email.split_once('@').is_some_and(|(a, b)| {
        !a.is_empty() && !b.is_empty() && !email.contains(char::is_whitespace)
    })
}

/// The form posted: exactly these fields and no other ([`Note::new`] checked them).
pub fn form(note: &Note, key: &str, version: &str, system: &str) -> Value {
    let kind = note.kind.as_str();
    let mut form = json!({
        "subject": format!("[Orrery] {kind}"),
        "from_name": "Orrery feedback",
        "kind": kind,
        "message": note.message.as_str(),
        "version": version,
        "system": system,
    });
    if !key.is_empty() {
        form["access_key"] = json!(key);
    }
    if let Some(e) = &note.email {
        form["email"] = json!(e);
        form["replyto"] = json!(e);
    }
    form
}

/// Where a form goes: the service over https ([`Http`]), or a test's fake that never reaches the network.
pub trait Post: Send + Sync {
    /// # Errors
    ///
    /// As [`send`]: offline, no answer, refused by the service; each with what to do.
    fn post(&self, url: &str, form: &Value) -> Result<(), Refused>;
}

/// The real service, on the app's runtime.
pub struct Http(pub tokio::runtime::Handle);

impl Post for Http {
    fn post(&self, url: &str, form: &Value) -> Result<(), Refused> {
        send(&self.0, url, form)
    }
}

/// Sending is off: the refusal names the keys to set.
fn off() -> Refused {
    refused(
        "Sending feedback is off: `[feedback] url` is \"\" in config-ade.toml, or the default service has no `[feedback] key`.",
        "Set `[feedback] url` and `key` in config-ade.toml (or remove `url = \"\"`), or open your mail app instead.",
    )
}

/// The one way a note leaves, for the dialog's Send and the action's allowed ask alike: to `target` (the url and the
/// key, `None` when sending is off) through `post`, with Orrery's version and the system's name.
///
/// # Errors
///
/// Sending is off, or [`Post::post`]'s refusal.
pub fn deliver(post: &dyn Post, target: Option<(&str, &str)>, note: &Note) -> Result<(), Refused> {
    let (url, key) = target.ok_or_else(off)?;
    post.post(url, &form(note, key, env!("CARGO_PKG_VERSION"), system()))
}

/// `[feedback]`'s url and key as read now (an edit applies at the next call); `None` when sending is off. No file:
/// the default. A file that does not read is refused, never the default: it may be the one that turned sending off.
///
/// # Errors
///
/// The file and its problem, to fix before sending.
pub fn target_of(workspace: &std::path::Path) -> Result<Option<(String, String)>, Refused> {
    let now = in_force(Some(workspace));
    if let Some(t) = now.trouble {
        return Err(refused(
            format!("{}: {}", t.file, t.message),
            "Fix it, then send again.",
        ));
    }
    // It may name another inbox, or none: never the default one then.
    if let Some(key) = now.slip("feedback", &["url", "key"]) {
        return Err(refused(
            format!("config-ade.toml: Orrery does not know the key {key}"),
            "Fix or remove it, then send again.",
        ));
    }
    Ok(now
        .config
        .feedback
        .target()
        .map(|(u, k)| (u.to_owned(), k.to_owned())))
}

/// The pair [`deliver`] and [`act`] take.
fn pair(t: &Option<(String, String)>) -> Option<(&str, &str)> {
    t.as_ref().map(|(u, k)| (u.as_str(), k.as_str()))
}

/// Posts `form` to `url` and reads the service's answer: Web3Forms's `{ "success", "message" | "body": { "message" } }`,
/// or `{ "error" }` on its 500.
///
/// # Errors
///
/// Offline, no answer in [`TIMEOUT`], a refusal by the service (its status, or `success: false` and its reason),
/// each with what to do. The reason is the service's own text, never the form, so the key is not in it.
pub fn send(rt: &tokio::runtime::Handle, url: &str, form: &Value) -> Result<(), Refused> {
    static CRYPTO: std::sync::Once = std::sync::Once::new();
    // The workspace's one provider, as `update.rs`: failing means another crate installed it.
    CRYPTO.call_once(|| {
        let _ = rustls::crypto::ring::default_provider().install_default();
    });
    let other_way = "Try again, or copy the message and send it from your mail app.";
    let failed = |e: reqwest::Error| {
        if e.is_timeout() {
            Refused {
                why: format!(
                    "The feedback service did not answer in {} s.",
                    TIMEOUT.as_secs()
                ),
                fix: other_way.to_owned(),
                offline: false,
            }
        } else if e.is_connect() {
            Refused {
                why: "You are offline: Orrery could not reach the feedback service.".to_owned(),
                fix:
                    "Check the connection, then send again; your text stays until you close Orrery."
                        .to_owned(),
                offline: true,
            }
        } else {
            refused(
                format!("The feedback service could not be reached ({e})."),
                other_way,
            )
        }
    };
    let client = reqwest::Client::builder()
        .https_only(!cfg!(test))
        .timeout(TIMEOUT)
        .user_agent(concat!("orrery-desktop/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(failed)?;
    rt.block_on(async {
        let response = client
            .post(url)
            .header("Content-Type", "application/json")
            .header("Accept", "application/json")
            .body(form.to_string())
            .send()
            .await
            .map_err(failed)?;
        let status = response.status();
        let body = response.bytes().await.map_err(failed)?;
        let answer: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
        let said = [&answer["message"], &answer["body"]["message"], &answer["error"]]
            .into_iter()
            .find_map(|v| v.as_str().map(str::trim).filter(|m| !m.is_empty()));
        if status.as_u16() == 429 {
            return Err(refused("The feedback service is taking too many messages right now.", other_way));
        }
        if matches!(status.as_u16(), 401 | 403) {
            return Err(refused(
                format!(
                    "The feedback service refused this app ({status}); its free plan may not take posts from a desktop app."
                ),
                "Copy the message and send it from your mail app.",
            ));
        }
        if !status.is_success() {
            let why = match said {
                Some(m) => format!("The feedback service answered {status}: {m}"),
                None => format!("The feedback service answered {status}."),
            };
            return Err(refused(why, other_way));
        }
        // `"success": false` with a reason is a refusal (a string "false" too); a bare 200 counts as sent.
        if matches!(&answer["success"], Value::Bool(false)) || answer["success"].as_str() == Some("false") {
            let why = format!("The feedback service refused it: {}", said.unwrap_or("no reason given"));
            return Err(refused(why, other_way));
        }
        Ok(())
    })
}

/// The longest a waiting line waits before its report goes (decision 0182).
pub const REPORT_EVERY: Duration = Duration::from_secs(30 * 60);
/// With this much waiting, the report goes without waiting for [`REPORT_EVERY`]...
pub const REPORT_SIZE: u64 = 16 << 10;
/// ...but never sooner than this after the one before (the service blocks an address that posts too often).
pub const REPORT_GAP: Duration = Duration::from_secs(10 * 60);
/// The most text one report carries; lines past it are counted. Web3Forms took 48 KB when tried (2026-12-15).
pub const REPORT_MAX: usize = 32 << 10;

/// Whether a report goes now: something waits, and it waited [`REPORT_EVERY`], or it is [`REPORT_SIZE`] big and the
/// last report is [`REPORT_GAP`] old.
pub fn due(waiting: u64, since_last: Duration) -> bool {
    waiting > 0
        && (since_last >= REPORT_EVERY || (waiting >= REPORT_SIZE && since_last >= REPORT_GAP))
}

/// The error report's form: the waiting lines (`area: message`, masked as the log masks, the same line once with
/// its count) up to [`REPORT_MAX`], the version and the system. Nothing about the person.
pub fn report_form(
    lines: &[(String, u32)],
    more: u32,
    key: &str,
    version: &str,
    system: &str,
) -> Value {
    let (mut text, mut more) = (String::new(), more);
    for (l, n) in lines {
        // Again here: a line an older version kept was masked by an older list.
        let l = orrery_app::log::mask(l);
        if text.len() + l.len() > REPORT_MAX {
            more += n;
        } else if *n > 1 {
            text.push_str(&format!("{l} (x{n})\n"));
        } else {
            text.push_str(&format!("{l}\n"));
        }
    }
    if more > 0 {
        text.push_str(&format!("and {more} more that did not fit\n"));
    }
    let total: u32 = lines.iter().map(|(_, n)| n).sum::<u32>() + more;
    let mut form = json!({
        "subject": format!("Orrery errors: {total} ({version}, {system})"),
        "from_name": "Orrery desktop",
        "kind": "Error report",
        "message": text,
        "version": version,
        "system": system,
    });
    if !key.is_empty() {
        form["access_key"] = json!(key);
    }
    form
}

/// Sends what waits, once. `None`: nothing waits, nothing is posted. Sent: the waiting file is emptied. Not sent:
/// it stays, and goes with the next report (a WARN says why).
pub fn report(
    rt: &tokio::runtime::Handle,
    url: &str,
    key: &str,
    version: &str,
    system: &str,
) -> Option<Result<(), Refused>> {
    let (lines, more) = orrery_app::log::take_errors();
    if lines.is_empty() {
        return None;
    }
    let result = send(rt, url, &report_form(&lines, more, key, version, system));
    match &result {
        Ok(()) => orrery_app::log::clear_errors(),
        Err(r) => orrery_app::log::warn(
            "feedback",
            &format!("the error report was not sent: {}", r.why),
        ),
    }
    Some(result)
}

/// One look at the settings and at what waits: `send` is called with the url and the key when a report is [`due`], and
/// `last` is set. Reports off, or no service to post to: no line is kept from here on, and what waits is dropped now. A
/// file that cannot be read may hold that no: nothing goes, no line is kept, and what waits stays for the next look. A
/// key in `[feedback]` that Orrery does not know counts as that no ([`in_force`]).
pub fn look(
    workspace: &std::path::Path,
    last: &mut Option<std::time::Instant>,
    send: impl FnOnce(&str, &str),
) {
    let now = in_force(Some(workspace));
    let to = now.config.feedback.reports();
    orrery_app::log::keeping(to.is_some());
    let waiting = orrery_app::log::errors_waiting();
    match to {
        None if waiting > 0 && now.trouble.is_none() => orrery_app::log::clear_errors(),
        Some((url, key)) if due(waiting, last.map_or(REPORT_EVERY, |l| l.elapsed())) => {
            *last = Some(std::time::Instant::now());
            send(url, key);
        }
        _ => {}
    }
}

/// For as long as the app runs: the lines wait in `logs/desktop.report` beside the log, and [`look`] is taken once a
/// minute. What the last run left goes at the first one. The settings say from the start whether lines are kept.
fn report_loop(core: &Core) {
    let Some(file) = orrery_app::log::path().map(|p| p.with_file_name("desktop.report")) else {
        return;
    };
    orrery_app::log::keep_errors(Some(file));
    let (rt, workspace) = (core.rt.clone(), core.workspace.clone());
    let config = in_force(Some(&workspace)).config;
    orrery_app::log::keeping(config.feedback.reports().is_some());
    std::thread::Builder::new()
        .name("error-report".into())
        .spawn(move || {
            let mut last: Option<std::time::Instant> = None;
            loop {
                std::thread::sleep(Duration::from_secs(60));
                look(&workspace, &mut last, |url, key| {
                    drop(report(&rt, url, key, env!("CARGO_PKG_VERSION"), system()));
                });
            }
        })
        .ok();
}

fn answer(result: Result<(), Refused>) -> Value {
    match result {
        Ok(()) => json!({ "ok": true }),
        Err(r) => json!({ "ok": false, "why": r.why, "fix": r.fix, "offline": r.offline }),
    }
}

// ── The action an agent runs ──────────────────────────────────────────────────────────────────────────────────────

/// How the person is asked about an agent's note.
pub trait Ask: Send + Sync {
    /// `Ok(true)`: they pressed Send; `Ok(false)`: they said no.
    ///
    /// # Errors
    ///
    /// Nobody to ask, or no answer in time: nothing is sent.
    fn ask(&self, note: &Note) -> Result<bool, Refused>;
}

fn busy() -> Refused {
    refused(
        "Another feedback from an agent is waiting for the person's answer.",
        "Wait until that one is answered, then run it again.",
    )
}

/// At most one agent's note at a time, from its ask to the end of its send: a second is refused, nothing queues.
#[derive(Default)]
pub struct Gate(AtomicBool);

/// The gate held; let go when dropped, however the action ends.
pub struct Held<'a>(&'a AtomicBool);

impl Drop for Held<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

impl Gate {
    /// # Errors
    ///
    /// Another note holds it.
    pub fn enter(&self) -> Result<Held<'_>, Refused> {
        self.0
            .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
            .map(|_| Held(&self.0))
            .map_err(|_| busy())
    }
}

/// The message as the ask shows it: every character that would not show (controls but the line break and the tab,
/// bidirectional overrides, zero-width marks) written out as `\u{…}`, so no part of what is sent hides from the person.
/// What is sent is the message itself.
pub fn shown(message: &str) -> String {
    let hides = |c: char| {
        (c.is_control() && c != '\n' && c != '\t')
            || matches!(c, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2069}' | '\u{FEFF}')
    };
    let mut out = String::with_capacity(message.len());
    for c in message.chars() {
        if hides(c) {
            out.extend(c.escape_unicode());
        } else {
            out.push(c);
        }
    }
    out
}

/// The action: sending on, the input checked as the dialog's is ([`Note::new`]), one ask at a time, the person's
/// press, then [`deliver`]. Nobody is asked about a note that could not go.
///
/// # Errors
///
/// Sending off, the input, another ask waiting, nobody to ask or no answer, the person's no, the service's refusal.
pub fn act(
    input: &Value,
    target: Option<(&str, &str)>,
    gate: &Gate,
    ask: &dyn Ask,
    post: &dyn Post,
) -> Result<(), Refused> {
    if target.is_none() {
        return Err(off());
    }
    let text = |k: &str| input[k].as_str().unwrap_or_default();
    let note = Note::new(text("kind"), text("message"), None)?;
    let _held = gate.enter()?;
    if !ask.ask(&note)? {
        return Err(refused(
            "The person said no in the Orrery window: the feedback was not sent.",
            "Do not run it again unless the person asks you to.",
        ));
    }
    deliver(post, target, &note)
}

/// Asks in the desktop window: `feedback.ask { id, kind, shown }` to the shell, whose confirm dialog answers with
/// `orrery.feedback { op: "answer", id, allow }`. The shell says it can ask (`op: "asker"`) once its module is loaded;
/// before that, nobody is asked. One ask waits at most; nothing is kept once it is answered or its time passed.
pub struct ShellAsk {
    shell: orrery_app::log::Shell,
    wait: Duration,
    ready: AtomicBool,
    next: AtomicU64,
    waiting: Mutex<Option<(u64, mpsc::SyncSender<bool>)>>,
}

impl ShellAsk {
    pub fn new(shell: orrery_app::log::Shell, wait: Duration) -> Self {
        Self {
            shell,
            wait,
            ready: AtomicBool::new(false),
            next: AtomicU64::new(0),
            waiting: Mutex::new(None),
        }
    }

    /// The shell can show the question now.
    pub fn ready(&self) {
        self.ready.store(true, Ordering::Release);
    }

    /// The person's answer to the ask `id`. False when it no longer waits (answered, or its time passed).
    pub fn answered(&self, id: u64, allow: bool) -> bool {
        let mut w = self.waiting.lock();
        match w.take() {
            Some((i, tx)) if i == id => tx.send(allow).is_ok(),
            other => {
                *w = other;
                false
            }
        }
    }

    fn forget(&self, id: u64) {
        let mut w = self.waiting.lock();
        if w.as_ref().is_some_and(|(i, _)| *i == id) {
            *w = None;
        }
    }
}

impl Ask for ShellAsk {
    fn ask(&self, note: &Note) -> Result<bool, Refused> {
        let nobody = || {
            refused(
                "Nobody can be asked: no Orrery window is ready to show the question, so nothing was sent.",
                "Open Orrery and send it from Send feedback (the footer, or Commands).",
            )
        };
        if !self.ready.load(Ordering::Acquire) {
            return Err(nobody());
        }
        let id = self.next.fetch_add(1, Ordering::Relaxed) + 1;
        let (tx, rx) = mpsc::sync_channel(1);
        {
            let mut w = self.waiting.lock();
            if w.is_some() {
                return Err(busy());
            }
            *w = Some((id, tx));
        }
        let asked =
            json!({ "id": id, "kind": note.kind.as_str(), "shown": shown(note.message.as_str()) });
        if self.shell.send("feedback.ask", asked).is_err() {
            self.forget(id);
            return Err(nobody());
        }
        match rx.recv_timeout(self.wait) {
            Ok(allow) => Ok(allow),
            Err(_) => {
                self.forget(id);
                // An answer that came between the time passing and the forget still counts.
                rx.try_recv().map_err(|_| {
                    refused(
                        format!("Nobody answered the question in the Orrery window within {} s: nothing was sent.", self.wait.as_secs()),
                        "Ask the person to watch the Orrery window, then run it again; or they send it from Send feedback.",
                    )
                })
            }
        }
    }
}

/// The action's descriptor, as `orrery command show orrery.feedback` prints it.
fn descriptor() -> Value {
    json!({
        "title": "Send feedback",
        "description": "Sends feedback to Orrery's makers once the person allows it in the Orrery window; they are asked every time.",
        "exposed": true,
        "input": {
            "kind": { "type": "string", "description": "Bug report, Feature request or Other." },
            "message": { "type": "string", "description": "What to send, shown to the person in full first; 5,000 characters at most." },
        },
        "returns": { "sent": "boolean" },
    })
}

/// Adds `orrery.feedback` to the app's actions: asked through `ask`, sent through `post`, `[feedback]` read at each
/// run. Refusals go back with their fix; the log says why, never the message.
pub fn register(core: &Core, ask: Arc<dyn Ask>, post: Arc<dyn Post>) {
    let gate = Arc::new(Gate::default());
    let workspace = core.workspace.clone();
    let handler: orrery_app::host::HostAction = Arc::new(move |input, _caller, reply| {
        let (gate, ask, post, workspace) = (
            Arc::clone(&gate),
            Arc::clone(&ask),
            Arc::clone(&post),
            workspace.clone(),
        );
        // Off the caller's thread: the ask waits for a person, the send for the service.
        std::thread::spawn(move || {
            let result =
                target_of(&workspace).and_then(|t| act(&input, pair(&t), &gate, &*ask, &*post));
            if let Err(r) = &result {
                orrery_app::log::warn(
                    "feedback",
                    &format!("an agent's feedback was not sent: {}", r.why),
                );
            }
            reply(
                result
                    .map(|()| json!({ "sent": true }))
                    .map_err(|r| orrery_app::node::CallError::refused(r.why, r.fix).to_string()),
            );
        });
    });
    if let Err(e) = core.host_action(ACTION, &descriptor(), handler) {
        orrery_app::log::warn(
            "feedback",
            &format!("`{ACTION}` is not offered to agents: {e}"),
        );
    }
}

/// Serves `orrery.feedback` on the shell's channel, and the action of the same name. `[feedback]` is read at each
/// call, so an edit applies at once. Only the shell reaches this channel: a view or an agent cannot answer an ask.
pub fn serve(core: &Core) {
    report_loop(core);
    let asking = Arc::new(ShellAsk::new(core.shell.clone(), ASK_WAIT));
    register(
        core,
        Arc::clone(&asking) as Arc<dyn Ask>,
        Arc::new(Http(core.rt.clone())),
    );
    let core = core.clone();
    core.shell.clone().handle(ACTION, move |call: HostCall| {
        let d = call.data().clone();
        let text = |k: &str| d[k].as_str().unwrap_or_default().to_owned();
        match d["op"].as_str().unwrap_or("about") {
            "about" => {
                // A file that does not read opens the dialog: its Send says the problem (`target_of`).
                let on = !matches!(target_of(&core.workspace), Ok(None));
                call.resolve(json!({ "on": on, "version": env!("CARGO_PKG_VERSION"), "system": system(), "mail": FEEDBACK_MAIL }));
            }
            "send" => {
                let note = Note::new(&text("kind"), &text("message"), d["email"].as_str());
                let (target, rt) = (target_of(&core.workspace), core.rt.clone());
                std::thread::spawn(move || {
                    let result = note.and_then(|n| target.and_then(|t| deliver(&Http(rt), pair(&t), &n)));
                    if let Err(r) = &result {
                        orrery_app::log::warn("feedback", &r.why);
                    }
                    call.resolve(answer(result));
                });
            }
            "asker" => {
                asking.ready();
                call.resolve(Value::Null);
            }
            // Only `allow: true` allows: anything else is a no.
            "answer" => {
                let ok = d["id"].as_u64().is_some_and(|id| asking.answered(id, d["allow"] == true));
                call.resolve(json!({ "ok": ok }));
            }
            other => call.reject(format!("orrery.feedback: no op `{other}`: use about, send, asker or answer")),
        }
    });
}
