//! Send feedback (decision 0170): the desktop's dialog (`ui/feedback.tsx`) asks the host, never sends from the
//! view's JS. The host posts one JSON form to the form-to-mail endpoint of `[feedback] url` (Web3Forms's
//! `https://api.web3forms.com/submit` by default, with `[feedback] key` as its `access_key`) and says how it went.
//!
//! `orrery.feedback { op: "about" }` answers `{ on, version, system, mail }`: whether sending is on (`url = ""` turns
//! it off, and so does the default url with no key), the line shown as "Sent with it", and where the mail app writes
//! instead. The key is never in an answer, a refusal or the log.
//! `orrery.feedback { op: "send", kind, message, email? }` answers `{ ok: true }` or `{ ok: false, why, fix, offline }`.
//!
//! What is posted: the access key when there is one, `subject` and `from_name` (Web3Forms's mail header), the kind,
//! the message, the email when given (also as `replyto`), Orrery's version and the system's name. Nothing else.
//!
//! Error reports (decision 0182): the errors and Orrery's own warnings that `orrery_app::log` wrote wait in
//! `logs/desktop.report` and go the same way ([`report`]) after [`REPORT_EVERY`], or sooner at [`REPORT_SIZE`]. Off with `[feedback] errors = false`, and while there
//! is no service to post to (`url = ""` or `key = ""`; the team's key is the default, decision 0183).
//!
//! Limits: one try, [`TIMEOUT`] long; a message of at most [`MAX_MESSAGE`] characters; https only outside tests; no
//! delivery is known past the service's answer; a send the person cancels in the dialog still runs here to its end.

use std::time::Duration;

use nsh_engine::HostCall;
use orrery_app::host::Core;
use orrery_config::ade::{AdeConfig, FEEDBACK_MAIL};
use serde_json::{Value, json};

/// The most a message may hold, in characters (the board: 5,000, a counter from 4,500).
pub const MAX_MESSAGE: usize = 5000;
/// How long the service has to answer (the board's failed state says 15 s).
pub const TIMEOUT: Duration = Duration::from_secs(15);
/// The kinds, in the dialog's words and order.
pub const KINDS: [&str; 3] = ["Bug report", "Feature request", "Other"];

/// What the person wrote.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Note {
    pub kind: String,
    pub message: String,
    pub email: Option<String>,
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
    Refused { why: why.into(), fix: fix.into(), offline: false }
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
    email
        .split_once('@')
        .is_some_and(|(a, b)| !a.is_empty() && !b.is_empty() && !email.contains(char::is_whitespace))
}

/// The form posted, checked: exactly these fields and no other.
///
/// # Errors
///
/// No kind or an unknown one, an empty or too long message, an email that is not shaped as one.
pub fn form(note: &Note, key: &str, version: &str, system: &str) -> Result<Value, Refused> {
    if !KINDS.contains(&note.kind.as_str()) {
        return Err(refused(format!("`{}` is not a kind", note.kind), "Pick Bug report, Feature request or Other."));
    }
    let message = note.message.trim();
    if message.is_empty() {
        return Err(refused("The message is empty.", "Write what happened, or what you would like."));
    }
    let n = message.chars().count();
    if n > MAX_MESSAGE {
        return Err(refused(
            format!("The message has {n} characters; {MAX_MESSAGE} at most."),
            "Shorten it, or copy it and send it from your mail app.",
        ));
    }
    let email = note.email.as_deref().map(str::trim).filter(|e| !e.is_empty());
    if email.is_some_and(|e| !email_ok(e)) {
        return Err(refused("The email does not read as an address.", "Write it as name@example.com, or leave it empty."));
    }
    let mut form = json!({
        "subject": format!("[Orrery] {}", note.kind),
        "from_name": "Orrery feedback",
        "kind": note.kind,
        "message": message,
        "version": version,
        "system": system,
    });
    if !key.is_empty() {
        form["access_key"] = json!(key);
    }
    if let Some(e) = email {
        form["email"] = json!(e);
        form["replyto"] = json!(e);
    }
    Ok(form)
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
                why: format!("The feedback service did not answer in {} s.", TIMEOUT.as_secs()),
                fix: other_way.to_owned(),
                offline: false,
            }
        } else if e.is_connect() {
            Refused {
                why: "You are offline: Orrery could not reach the feedback service.".to_owned(),
                fix: "Check the connection, then send again; your text stays until you close Orrery.".to_owned(),
                offline: true,
            }
        } else {
            refused(format!("The feedback service could not be reached ({e})."), other_way)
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
    waiting > 0 && (since_last >= REPORT_EVERY || (waiting >= REPORT_SIZE && since_last >= REPORT_GAP))
}

/// The error report's form: the waiting lines (`area: message`, masked as the log masks, the same line once with
/// its count) up to [`REPORT_MAX`], the version and the system. Nothing about the person.
pub fn report_form(lines: &[(String, u32)], more: u32, key: &str, version: &str, system: &str) -> Value {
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
pub fn report(rt: &tokio::runtime::Handle, url: &str, key: &str, version: &str, system: &str) -> Option<Result<(), Refused>> {
    let (lines, more) = orrery_app::log::take_errors();
    if lines.is_empty() {
        return None;
    }
    let result = send(rt, url, &report_form(&lines, more, key, version, system));
    match &result {
        Ok(()) => orrery_app::log::clear_errors(),
        Err(r) => orrery_app::log::warn("feedback", &format!("the error report was not sent: {}", r.why)),
    }
    Some(result)
}

/// For as long as the app runs: the lines wait in `logs/desktop.report` beside the log, and go when [`due`] says
/// so, looked at once a minute. What the last run left goes at the first look. `[feedback]` is read each time, so
/// `errors = false` or a key added applies at the next one. With no service to post to, what waits is dropped.
fn report_loop(core: &Core) {
    let Some(file) = orrery_app::log::path().map(|p| p.with_file_name("desktop.report")) else { return };
    orrery_app::log::keep_errors(Some(file));
    let (rt, workspace) = (core.rt.clone(), core.workspace.clone());
    std::thread::Builder::new()
        .name("error-report".into())
        .spawn(move || {
            let mut last: Option<std::time::Instant> = None;
            loop {
                std::thread::sleep(Duration::from_secs(60));
                if !due(orrery_app::log::errors_waiting(), last.map_or(REPORT_EVERY, |l| l.elapsed())) {
                    continue;
                }
                last = Some(std::time::Instant::now());
                let feedback = AdeConfig::load(Some(&workspace)).map(|c| c.feedback).unwrap_or_default();
                match feedback.reports() {
                    Some((url, key)) => drop(report(&rt, url, key, env!("CARGO_PKG_VERSION"), system())),
                    None => orrery_app::log::clear_errors(),
                }
            }
        })
        .ok();
}

fn note_of(d: &Value) -> Note {
    let s = |k: &str| d[k].as_str().unwrap_or_default().to_owned();
    Note { kind: s("kind"), message: s("message"), email: d["email"].as_str().map(str::to_owned) }
}

fn answer(result: Result<(), Refused>) -> Value {
    match result {
        Ok(()) => json!({ "ok": true }),
        Err(r) => json!({ "ok": false, "why": r.why, "fix": r.fix, "offline": r.offline }),
    }
}

/// Serves `orrery.feedback` on the shell's channel. `[feedback]` is read at each call, so an edit applies at once.
pub fn serve(core: &Core) {
    report_loop(core);
    let core = core.clone();
    core.shell.clone().handle("orrery.feedback", move |call: HostCall| {
        let own = |f: &orrery_config::ade::Feedback| f.target().map(|(u, k)| (u.to_owned(), k.to_owned()));
        let target = AdeConfig::load(Some(&core.workspace))
            .map(|c| own(&c.feedback))
            .unwrap_or_else(|_| own(&orrery_config::ade::Feedback::default()));
        let version = env!("CARGO_PKG_VERSION");
        let op = call.data()["op"].as_str().unwrap_or("about").to_owned();
        match op.as_str() {
            "about" => call.resolve(json!({ "on": target.is_some(), "version": version, "system": system(), "mail": FEEDBACK_MAIL })),
            "send" => {
                let note = note_of(call.data());
                let rt = core.rt.clone();
                std::thread::spawn(move || {
                    let result = match &target {
                        None => Err(refused(
                            "Sending is off ([feedback] url = \"\", or no [feedback] key for the default service).",
                            "Open your mail app instead.",
                        )),
                        Some((url, key)) => form(&note, key, version, system()).and_then(|f| send(&rt, url, &f)),
                    };
                    if let Err(r) = &result {
                        orrery_app::log::warn("feedback", &r.why);
                    }
                    call.resolve(answer(result));
                });
            }
            other => call.reject(format!("orrery.feedback: no op `{other}`: use about or send")),
        }
    });
}
