//! The session actions (decisions 0207 and 0209): `orrery.session.list`, `open`, `focus`, `rename`, `create` and
//! `remove`, run by an agent (`orrery command run`) or a view (`run`). The host checks the input and hands the call to
//! the shell, which alone knows what is open, what has the keys and whether a key was just pressed.
//!
//! The contract with the shell (`ui/session-actions.ts`):
//! - host to shell, the event `session.act`: `{ id, what, input, caller, ask? }`, `what` one of `list`, `open`,
//!   `focus`, `rename`, `create`, `remove`; `caller` as the host got it (`{ kind: "agent", session: <terminal id>,
//!   node }` or `{ kind: "extension", ext }`); `input` holds only the fields the action describes, each checked here.
//!   `ask: { n, per }`, on a create or a remove only: a limit is reached (`n` in `per`, which is `10 minutes` or
//!   `24 hours`), so the shell asks the person first, and writes no number of its own;
//! - shell to host, `call("sessionActions", …)` (`orrery.sessionActions`): `{ op: "asker" }` once it listens, then per
//!   ask `{ op: "answer", id, ok: true, value }` or `{ op: "answer", id, ok: false, refused: { why, fix }, declined? }`
//!   (`declined: true`: the person said no), answered `{ ok }` (false: the ask had ended).
//!
//! A create's `input`: `agent`, and when given `account`, `name`, `model`, `effort`, `folder`, `path`, `worktree`,
//! `prompt`.
//! `path` is the folder as the person's file or an open terminal has it ([`orrery_app::fsops::working_folder`]),
//! never the caller's text. Whether `agent` is a launcher found here, `account` is one of the person's for it, `model`
//! and `effort` are ones it lists and `folder` exists is the shell's to say: it has the lists. Another account than the
//! session would get is asked of the person there too.
//!
//! Limits: the window must be open and its shell loaded; [`MOST`] calls wait at once; an answer later than 20 s (35 s
//! for a create or a remove, which hold a question to the person and the work after it) is dropped and the caller is
//! told, while what it asked for may still happen. Creates and removes are counted for all callers together, in
//! memory: a restart of the app forgets the counts, and no key sets them. A call counts once its fields fit and it has
//! a waiting place, whatever becomes of it, so one caller can use up the day's twenty. After a no (to a limit's
//! question or to the shell's own, such as ending a running session), calls of that kind over a limit are refused
//! with no question for ten minutes, for every caller. No
//! session is created while the list is a repository's (its `config-ade.toml` has `[[sessions]]`): the row would be
//! saved and never listed.

use std::{
    collections::VecDeque,
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};

use nsh_engine::HostCall;
use orrery_app::{
    host::{Core, HostAction, Reply, Shared},
    node::CallError,
    sessions::{Saved, saved},
};
use parking_lot::Mutex;
use serde_json::{Value, json};

use crate::shell_ask::{ASK_WAIT, ShellAsk, Slot, Unasked};

/// The shell's channel: `orrery.sessionActions`.
const CHANNEL: &str = "orrery.sessionActions";
/// The event the shell listens to.
const EVENT: &str = "session.act";
/// Calls waiting for the shell at once; each holds one thread.
const MOST: usize = 16;
/// What a create or a remove waits: the person's 20 s for a question, then the work. Under the node's 40 s for a run
/// (`orrery_transport::actions::RUN_WAIT`): past it the caller would read the node's words, not these.
const WORK_WAIT: Duration = Duration::from_secs(35);
const TEN_MINUTES: Duration = Duration::from_secs(10 * 60);
const A_DAY: Duration = Duration::from_secs(24 * 60 * 60);
/// The most characters of a first prompt: what the Send question shows whole.
const PROMPT_MOST: usize = 20_000;

/// Each action's name, title, description, input and returns, as `orrery command show` prints them.
fn descriptors() -> [(&'static str, Value); 6] {
    let text = |d: &str| json!({ "type": "string", "description": d });
    let id = || text("The session's id, from orrery.session.list.");
    let maybe = |kind: &str| json!({ "type": kind, "optional": true });
    let or_not = |d: &str| json!({ "type": "string", "optional": true, "description": d });
    let action = |title: &str, description: &str, input: Value, returns: Value| json!({ "title": title, "description": description, "exposed": true, "input": input, "returns": returns });
    [
        (
            "list",
            action(
                "List sessions",
                "Lists the sessions of the app with their id, name, state and folder, and their account when it is not the agent's usual one; `current` is the id of the session that asks.",
                json!({}),
                json!({ "sessions": "array", "current": maybe("string") }),
            ),
        ),
        (
            "open",
            action(
                "Open a session",
                "Opens the session's tab without bringing it to the front, and starts it when it is stopped.",
                json!({ "id": id() }),
                json!({ "id": "string", "state": "string" }),
            ),
        ),
        (
            "focus",
            action(
                "Show a session",
                "Brings the session's tab to the front; it does not take the keys while the person types, and never starts a stopped session.",
                json!({ "id": id() }),
                json!({ "id": "string", "shown": "boolean", "keys": "boolean", "note": maybe("string") }),
            ),
        ),
        (
            "rename",
            action(
                "Rename a session",
                "Gives the session another name at once; the app says who did it and offers Undo to the person.",
                json!({ "id": id(), "name": text("The new name.") }),
                json!({ "id": "string", "name": "string", "was": "string" }),
            ),
        ),
        (
            "create",
            action(
                "Create a session",
                "Creates a session that runs an agent and starts it in a tab behind the one in front; the app says who did it and offers Undo. A first prompt is sent with no press only when the session is in no new worktree, the same agent has worked in that folder and takes pasted text and asks nothing, and the text starts with no `!` or `/` and hides nothing; else the person presses Send, and `note` says which.",
                json!({
                    "agent": text("The id of an agent installed here, never a shell."),
                    "account": or_not("The name of one of the person's accounts of that agent; left out: the caller's own when it runs the same agent, else the folder's, else the usual one. Another than that one asks the person first."),
                    "name": or_not("Its name; left out: its folder's last part, with a number when taken."),
                    "model": or_not("A model the agent lists; left out: the person's default, else the agent's own."),
                    "effort": or_not("An effort the agent lists; left out: the person's default, else the agent's own."),
                    "folder": or_not("A folder of the sidebar, by name; left out: the caller's."),
                    "path": or_not("Where it starts: the folder of one of the person's sessions on this computer, that folder exactly; left out: the caller's own."),
                    "worktree": or_not("A branch's name: the session starts in a new worktree of it."),
                    "prompt": or_not("Its first prompt, up to 20000 characters."),
                }),
                json!({ "session": "string", "name": "string", "state": "string", "note": maybe("string") }),
            ),
        ),
        (
            "remove",
            action(
                "Remove a session",
                "Removes a stopped session at once, with Undo for the person; one that runs, has its own worktree or holds comments never sent is removed only after the person says yes in the window. Its files and its worktree stay.",
                json!({ "id": id() }),
                json!({ "id": "string", "name": "string", "removed": "boolean", "note": maybe("string") }),
            ),
        ),
    ]
}

/// What the shell answered, as the caller gets it.
fn outcome(answer: &Value) -> Result<Value, String> {
    if answer["ok"] == true {
        return Ok(answer["value"].clone());
    }
    let r = &answer["refused"];
    Err(match (r["why"].as_str(), r["fix"].as_str()) {
        (Some(why), Some(fix)) => CallError::refused(why, fix),
        _ => CallError::fault("the Orrery window failed without saying why: update Orrery"),
    }
    .to_string())
}

fn refuse(why: &str, fix: &str) -> String {
    CallError::refused(why, fix).to_string()
}

/// A character that makes a name read as something else, or ends a quoted one: controls, `"`, U+00A0, and Unicode's
/// categories Cf (format, direction marks included), Zl and Zp.
fn hides(c: char) -> bool {
    c.is_control()
        || matches!(c,
            '"' | '\u{a0}' | '\u{ad}' | '\u{600}'..='\u{605}' | '\u{61c}' | '\u{6dd}' | '\u{70f}'
            | '\u{890}'..='\u{891}' | '\u{8e2}' | '\u{180e}' | '\u{200b}'..='\u{200f}'
            | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{2064}' | '\u{2066}'..='\u{206f}' | '\u{feff}'
            | '\u{fff9}'..='\u{fffb}' | '\u{110bd}' | '\u{110cd}' | '\u{13430}'..='\u{1343f}'
            | '\u{1bca0}'..='\u{1bca3}' | '\u{1d173}'..='\u{1d17a}' | '\u{e0001}' | '\u{e0020}'..='\u{e007f}')
}

/// A session's or a sidebar folder's name: 1 to 80 characters that show as they are.
fn name_fits(n: &str) -> bool {
    n.len() <= 4 * 80 && (1..=80).contains(&n.chars().count()) && !n.chars().any(hides)
}

fn id_fits(i: &str) -> bool {
    (1..=64).contains(&i.len())
        && i.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// A launcher's id as a manifest may write one (`[[provides.launchers]] id`). A shell's name with a capital, a space or
/// a slash is refused here; one that reads as an id (`pwsh`) is refused by the shell, which starts launchers only.
fn agent_fits(a: &str) -> bool {
    (1..=64).contains(&a.len())
        && a.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'-' | b'_' | b'.')
        })
}

/// An account's name: a row of `[[new-session.accounts]]` takes 32 characters.
fn account_fits(n: &str) -> bool {
    name_fits(n) && n.chars().count() <= 32
}

/// A value a launcher may list as a model or an effort: no space and no leading `-`, so it is never an option.
fn pick_fits(v: &str) -> bool {
    (1..=128).contains(&v.len())
        && !v.starts_with('-')
        && !v.chars().any(|c| c.is_whitespace() || hides(c))
}

/// Whether git takes `b` as a branch's name (the rules of `git check-ref-format --branch`) and it can neither pass for
/// an option nor show as something else: no leading `-`, no `..`, no space, no control or hidden character.
fn branch_fits(b: &str) -> bool {
    (1..=200).contains(&b.len())
        && b != "@"
        && b != "HEAD"
        && !b.chars().any(|c| {
            hides(c) || c.is_whitespace() || matches!(c, '~' | '^' | ':' | '?' | '*' | '[' | '\\')
        })
        && !["..", "//", "@{"].iter().any(|s| b.contains(s))
        && !b.starts_with(['-', '/'])
        && !b.ends_with(['/', '.'])
        && b.split('/')
            .all(|part| !part.starts_with('.') && !part.ends_with(".lock"))
}

/// A path's shape only; which folder it may be is [`placed`]'s.
fn path_fits(p: &str) -> bool {
    (1..=4096).contains(&p.len()) && !p.chars().any(char::is_control)
}

fn prompt_fits(p: &str) -> bool {
    p.len() <= 4 * PROMPT_MOST
        && (1..=PROMPT_MOST).contains(&p.chars().count())
        && !p
            .chars()
            .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
}

const NAME_WHY: &str = "the name does not fit: it is 1 to 80 characters on one line, with no `\"` and no hidden or direction character";
/// Every refusal of a `path` says this, whatever is wrong with it: a caller learns nothing about which folders exist.
const PATH_WHY: &str = "no session of the person works in that folder";
const PATH_FIX: &str =
    "leave path out to use your own folder, or ask the person to make the session";
/// What a caller is told after the person's no, and for ten minutes when a limit is reached.
const NO_WHY: &str = "the person said no in the Orrery window";
const NO_FIX: &str = "do not run it again unless the person asks you to";

/// A field of a create: whether its text fits, and the refusal when it does not. No refusal repeats the value.
type Rule = (&'static str, fn(&str) -> bool, &'static str, &'static str);

const CREATE: [Rule; 9] = [
    (
        "agent",
        agent_fits,
        "agent is not an agent's id (1 to 64 of a-z, 0-9, -, _ and .)",
        "pass the id of an agent installed here; a shell is never started this way",
    ),
    (
        "account",
        account_fits,
        "account is not an account's name: 1 to 32 characters on one line, with no hidden or direction character",
        "pass the name of one of the person's accounts of that agent, or leave it out",
    ),
    (
        "name",
        name_fits,
        NAME_WHY,
        "pass another name, or leave it out",
    ),
    (
        "model",
        pick_fits,
        "model does not fit: it is 1 to 128 characters with no space, not starting with -",
        "pass a model the agent lists, or leave it out",
    ),
    (
        "effort",
        pick_fits,
        "effort does not fit: it is 1 to 128 characters with no space, not starting with -",
        "pass an effort the agent lists, or leave it out",
    ),
    (
        "folder",
        name_fits,
        "folder is not a sidebar folder's name: 1 to 80 characters on one line, with no `\"` and no hidden or direction character",
        "pass the name of a folder of the sidebar, or leave it out",
    ),
    ("path", path_fits, PATH_WHY, PATH_FIX),
    (
        "worktree",
        branch_fits,
        "worktree is not a branch name git takes: no space, no leading -, no two dots, none of ~ ^ : ? * [ and no hidden character",
        "pass a branch's name, such as fix-login, or leave it out",
    ),
    (
        "prompt",
        prompt_fits,
        "prompt does not fit: it is 1 to 20000 characters, with no control character but line breaks and tabs",
        "pass a shorter prompt as plain text, or leave it out",
    ),
];

/// The input as the shell gets it, or why it is refused before the shell is asked: only the fields the action
/// describes, each of its type and within its rule. What a field names (a session, a launcher, a folder) is checked
/// after this.
fn checked(what: &str, input: &Value) -> Result<Value, String> {
    match what {
        "list" => Ok(json!({})),
        "create" => {
            let mut out = serde_json::Map::new();
            for (key, fits, why, fix) in CREATE {
                match input.get(key) {
                    None | Some(Value::Null) if key != "agent" => {}
                    Some(Value::String(v)) if fits(v) => {
                        out.insert(key.to_owned(), json!(v));
                    }
                    _ => return Err(refuse(why, fix)),
                }
            }
            Ok(Value::Object(out))
        }
        _ => {
            let Some(id) = input["id"].as_str().filter(|i| id_fits(i)) else {
                return Err(refuse(
                    "that is not a session id (1 to 64 of a-z, 0-9 and -)",
                    "run orrery.session.list for the ids",
                ));
            };
            let mut out = json!({ "id": id });
            if what == "rename" {
                let Some(name) = input["name"].as_str().filter(|n| name_fits(n)) else {
                    return Err(refuse(NAME_WHY, "pass another name"));
                };
                out["name"] = json!(name);
            }
            Ok(out)
        }
    }
}

/// The last `most` times something was done: whether that many fall within `within`.
struct Recent {
    times: VecDeque<Instant>,
    most: usize,
    within: Duration,
    /// `within` as the person reads it in the shell's question.
    per: &'static str,
}

impl Recent {
    fn new(most: usize, within: Duration, per: &'static str) -> Self {
        Self {
            times: VecDeque::with_capacity(most),
            most,
            within,
            per,
        }
    }

    fn in_ten_minutes(most: usize) -> Self {
        Self::new(most, TEN_MINUTES, "10 minutes")
    }

    fn in_a_day(most: usize) -> Self {
        Self::new(most, A_DAY, "24 hours")
    }

    /// Whether `most` were done within `within` before `now`. Older ones are forgotten.
    fn full(&mut self, now: Instant) -> bool {
        while self
            .times
            .front()
            .is_some_and(|t| now.saturating_duration_since(*t) >= self.within)
        {
            self.times.pop_front();
        }
        self.times.len() >= self.most
    }

    /// Counts one at `now`; never more than `most` are kept.
    fn count(&mut self, now: Instant) {
        if self.times.len() >= self.most {
            self.times.pop_front();
        }
        self.times.push_back(now);
    }
}

/// What a counted call may do.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum Admit {
    /// Under every limit: no question.
    Pass,
    /// A limit is reached, `n` in `per` (the shortest one, when two are): the shell asks the person first.
    Ask { n: usize, per: &'static str },
    /// A limit is reached and the person said no less than ten minutes ago: refused, with no question.
    Quiet,
}

/// One kind of act (create, remove), counted for all callers together: "who" is only what a caller says.
struct Counted {
    windows: Vec<Recent>,
    /// Until when a call over a limit is refused with no question: ten minutes after a no.
    quiet: Option<Instant>,
}

impl Counted {
    fn new(windows: Vec<Recent>) -> Self {
        Self {
            windows,
            quiet: None,
        }
    }

    /// Checks and counts one call at `now`, in one step: callers at the same instant cannot all read "one place
    /// left". A call that asks counts too; one refused in the quiet time does not.
    fn admit(&mut self, now: Instant) -> Admit {
        // Every window is swept, not only up to the first full one.
        let mut over = None;
        for w in &mut self.windows {
            if w.full(now) && over.is_none() {
                over = Some(Admit::Ask {
                    n: w.most,
                    per: w.per,
                });
            }
        }
        if over.is_some() && self.quiet.is_some_and(|until| now < until) {
            return Admit::Quiet;
        }
        for w in &mut self.windows {
            w.count(now);
        }
        over.unwrap_or(Admit::Pass)
    }

    fn said_no(&mut self, now: Instant) {
        self.quiet = Some(now + TEN_MINUTES);
    }
}

/// The counts of creates (5 in ten minutes, 20 in a day) and removes (3 in ten minutes, 20 in a day): at most 48
/// instants, in memory only.
pub struct Limits {
    create: Counted,
    remove: Counted,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            create: Counted::new(vec![Recent::in_ten_minutes(5), Recent::in_a_day(20)]),
            remove: Counted::new(vec![Recent::in_ten_minutes(3), Recent::in_a_day(20)]),
        }
    }
}

impl Limits {
    /// The count of `what`, when it has one.
    fn of(&mut self, what: &str) -> Option<&mut Counted> {
        match what {
            "create" => Some(&mut self.create),
            "remove" => Some(&mut self.remove),
            _ => None,
        }
    }
}

/// How long the shell has for `what`.
fn wait_of(what: &str) -> Duration {
    if matches!(what, "create" | "remove") {
        WORK_WAIT
    } else {
        ASK_WAIT
    }
}

/// What a caller is told when no answer came.
fn unasked(what: &str, why: Unasked) -> String {
    match why {
        Unasked::Deaf => CallError::refused(
            "the Orrery window is starting",
            "run it again in a moment",
        ),
        Unasked::Full => CallError::refused("too many session actions wait", "run it again"),
        Unasked::Silent => CallError::fault(format!(
            "the Orrery window did not answer in {} s: {}",
            wait_of(what).as_secs(),
            match what {
                // A second create after a slow first one makes two sessions.
                "create" => "the session may have been made: run orrery.session.list first, then run it again only if it is not there",
                "remove" => "the session may still be removed: run orrery.session.list first",
                _ => "look at the window, then run it again (a start may still finish)",
            }
        )),
    }
    .to_string()
}

/// What a call needs of the app once it left the caller's thread. Not the `Core`: its actions would hold it.
#[derive(Clone)]
struct Host {
    ask: Arc<ShellAsk>,
    limits: Arc<Mutex<Limits>>,
    shared: Arc<Mutex<Shared>>,
    /// Reads the saved sessions from the disk ([`orrery_app::sessions::saved`]): a test gives its own.
    saved: Arc<dyn Fn() -> Saved + Send + Sync>,
}

/// A create's checks against what is saved and open: refused while the list is a repository's, and `path` replaced
/// by the folder as the person's file or an open terminal has it.
fn placed(host: &Host, input: &mut Value) -> Result<(), String> {
    let have = (host.saved)();
    if have.theirs {
        return Err(refuse(
            "the sessions shown come from this repository's config-ade.toml",
            "ask the person to make the session",
        ));
    }
    let Some(path) = input["path"].as_str() else {
        return Ok(());
    };
    let tabs = host.shared.lock().tabs.clone();
    let stored = orrery_app::fsops::working_folder(path, &have.folders, &tabs)
        .ok_or_else(|| refuse(PATH_WHY, PATH_FIX))?;
    input["path"] = json!(stored);
    Ok(())
}

/// What the shell is sent for one call (the slot's `id` is added as it goes): with `ask`, the limit that was
/// reached, when the person is to be asked first.
fn asked(what: &str, input: Value, caller: Value, admit: Option<Admit>) -> Value {
    let mut body = json!({ "what": what, "input": input, "caller": caller });
    if let Some(Admit::Ask { n, per }) = admit {
        body["ask"] = json!({ "n": n, "per": per });
    }
    body
}

/// One call, off the caller's thread: the checks that read the disk, the count, then the shell.
fn act(
    host: &Host,
    slot: Slot,
    what: &str,
    mut input: Value,
    caller: Value,
) -> Result<Value, String> {
    let refused = |slot: Slot, why: String| {
        host.ask.release(slot);
        Err(why)
    };
    // Counted first, before the path is looked at: asking which folders exist costs a place too.
    let admit = host.limits.lock().of(what).map(|c| c.admit(Instant::now()));
    if admit == Some(Admit::Quiet) {
        return refused(slot, refuse(NO_WHY, NO_FIX));
    }
    if what == "create"
        && let Err(why) = placed(host, &mut input)
    {
        return refused(slot, why);
    }
    match host
        .ask
        .send_for(slot, asked(what, input, caller, admit), wait_of(what))
    {
        Ok(answer) => {
            if answer["declined"] == true
                && let Some(c) = host.limits.lock().of(what)
            {
                c.said_no(Instant::now());
            }
            outcome(&answer)
        }
        Err(why) => Err(unasked(what, why)),
    }
}

/// Adds the six actions to the app's, asked through `ask` and counted in `limits`.
pub fn register(core: &Core, ask: Arc<ShellAsk>, limits: Arc<Mutex<Limits>>) {
    let workspace = core.workspace.clone();
    let host = Host {
        ask,
        limits,
        shared: Arc::clone(&core.shared),
        saved: Arc::new(move || saved(orrery_config::ade::user_path().as_deref(), &workspace)),
    };
    for (what, descriptor) in descriptors() {
        let host = host.clone();
        let handler: HostAction = Arc::new(move |input, caller, reply| {
            let input = match checked(what, &input) {
                Ok(input) => input,
                Err(why) => return reply(Err(why)),
            };
            // The place is taken here: a refused call starts no thread.
            let slot = match host.ask.reserve() {
                Ok(slot) => slot,
                Err(why) => return reply(Err(unasked(what, why))),
            };
            // Off the caller's thread: the shell has up to 35 s, and a create reads the person's file. The call is
            // handed over once the thread is there, so a thread that cannot start still leaves `reply` to refuse with.
            let (hand, take) = mpsc::sync_channel::<(Slot, Value, Value, Reply)>(1);
            let there = host.clone();
            let spawned = std::thread::Builder::new()
                .name("session-ask".to_owned())
                .spawn(move || {
                    if let Ok((slot, input, caller, reply)) = take.recv() {
                        reply(act(&there, slot, what, input, caller));
                    }
                });
            match spawned {
                Ok(_) => drop(hand.send((slot, input, caller, reply))),
                Err(e) => {
                    host.ask.release(slot);
                    reply(Err(CallError::refused(
                        format!("no thread could be started: {e}"),
                        "run it again",
                    )
                    .to_string()));
                }
            }
        });
        let id = format!("orrery.session.{what}");
        if let Err(e) = core.host_action(&id, &descriptor, handler) {
            orrery_app::log::warn("sessions", &format!("`{id}` is not offered to agents: {e}"));
        }
    }
}

/// Registers the six and takes the shell's answers. Only the shell reaches this channel: a view or an agent cannot
/// answer an ask.
pub fn serve(core: &Core) {
    let ask = Arc::new(ShellAsk::new(core.shell.clone(), EVENT, ASK_WAIT, MOST));
    register(core, Arc::clone(&ask), Arc::default());
    core.shell.clone().handle(CHANNEL, move |call: HostCall| {
        let d = call.data().clone();
        match d["op"].as_str().unwrap_or_default() {
            "asker" => {
                ask.ready();
                call.resolve(Value::Null);
            }
            "answer" => {
                let ok = d["id"].as_u64().is_some_and(|id| ask.answered(id, d));
                call.resolve(json!({ "ok": ok }));
            }
            other => call.reject(format!(
                "orrery.sessionActions: no op `{other}`: use asker or answer"
            )),
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn core() -> (tokio::runtime::Runtime, Core) {
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let core = Core::new(rt.handle().clone(), std::env::temp_dir());
        (rt, core)
    }

    fn deaf() -> Arc<ShellAsk> {
        Arc::new(ShellAsk::new(Default::default(), EVENT, ASK_WAIT, MOST))
    }

    /// A shell that listens, takes the send and never answers by itself: a test answers a slot before it is sent.
    fn listening() -> Arc<ShellAsk> {
        let ask = Arc::new(
            ShellAsk::new(Default::default(), EVENT, ASK_WAIT, MOST)
                .hurried(Duration::from_millis(20)),
        );
        ask.ready();
        ask
    }

    /// The app as a call sees it, with one saved folder and nothing read from a disk.
    fn host(ask: &Arc<ShellAsk>) -> Host {
        host_of(ask, false)
    }

    /// [`host`]; `theirs`: the sessions listed are a repository's.
    fn host_of(ask: &Arc<ShellAsk>, theirs: bool) -> Host {
        Host {
            ask: Arc::clone(ask),
            limits: Arc::default(),
            shared: Arc::default(),
            saved: Arc::new(move || Saved {
                theirs,
                folders: vec!["/orrery-test/Saved".to_owned()],
            }),
        }
    }

    /// `what` run with the shell's `answer` already there: asks are numbered from 1.
    fn answered(
        host: &Host,
        nth: u64,
        what: &str,
        input: Value,
        answer: Value,
    ) -> Result<Value, String> {
        let slot = host.ask.reserve().unwrap();
        assert!(host.ask.answered(nth, answer));
        act(host, slot, what, input, Value::Null)
    }

    #[test]
    fn create_and_remove_are_listed_exposed_and_owned_by_the_app() {
        let (_rt, core) = core();
        register(&core, deaf(), Arc::default());
        let listed = core.actions();
        let mut ids: Vec<&str> = listed
            .iter()
            .filter(|a| a.ext == "orrery" && a.action.exposed)
            .map(|a| a.action.id.as_str())
            .collect();
        ids.sort_unstable();
        assert_eq!(
            ids,
            [
                "orrery.session.create",
                "orrery.session.focus",
                "orrery.session.list",
                "orrery.session.open",
                "orrery.session.remove",
                "orrery.session.rename"
            ]
        );
        let input = |id: &str| {
            let a = listed.iter().find(|a| a.action.id == id).unwrap();
            a.action
                .input
                .iter()
                .map(|(k, f)| (k.clone(), f.optional))
                .collect::<Vec<_>>()
        };
        let named = |fields: &[(&str, bool)]| -> Vec<(String, bool)> {
            fields.iter().map(|(k, o)| ((*k).to_owned(), *o)).collect()
        };
        assert_eq!(
            input("orrery.session.rename"),
            named(&[("id", false), ("name", false)])
        );
        assert_eq!(input("orrery.session.remove"), named(&[("id", false)]));
        // No `branch`, no `machine`, no `shell`, no `command`.
        assert_eq!(
            input("orrery.session.create"),
            named(&[
                ("account", true),
                ("agent", false),
                ("effort", true),
                ("folder", true),
                ("model", true),
                ("name", true),
                ("path", true),
                ("prompt", true),
                ("worktree", true),
            ])
        );
        // Every field the action describes has its rule, and no rule is for a field it does not describe.
        let mut ruled: Vec<&str> = CREATE.iter().map(|r| r.0).collect();
        ruled.sort_unstable();
        let described: Vec<String> = input("orrery.session.create")
            .into_iter()
            .map(|f| f.0)
            .collect();
        assert_eq!(ruled, described);
    }

    #[test]
    fn a_session_action_before_the_shell_listens_is_refused_at_once() {
        let (_rt, core) = core();
        register(&core, deaf(), Arc::default());
        let (tx, rx) = mpsc::channel();
        core.run_action(
            "orrery.session.list",
            Value::Null,
            json!({ "kind": "agent", "session": "t-01" }),
            Box::new(move |r| drop(tx.send(r))),
        );
        let why = rx.try_recv().expect("answered before the call returned");
        assert!(why.unwrap_err().contains("the Orrery window is starting"));
    }

    #[test]
    fn the_shells_answer_is_passed_on_with_its_value_or_its_refusal() {
        assert_eq!(
            outcome(&json!({ "ok": true, "value": { "id": "s-1" } })),
            Ok(json!({ "id": "s-1" }))
        );
        let no = outcome(
            &json!({ "ok": false, "refused": { "why": "no session x", "fix": "list them" } }),
        )
        .unwrap_err();
        assert!(
            no.contains("no session x") && no.contains("list them"),
            "{no}"
        );
        assert!(outcome(&json!({ "ok": false })).is_err());
    }

    #[test]
    fn a_silent_window_is_a_fault_and_a_late_answer_is_dropped() {
        // A shell nothing runs yet takes the send and never answers.
        let ask = listening();
        let why = act(
            &host(&ask),
            ask.reserve().unwrap(),
            "list",
            json!({}),
            Value::Null,
        )
        .unwrap_err();
        assert!(why.contains("did not answer in 20 s"), "{why}");
        assert!(!ask.answered(1, json!({ "ok": true })));
    }

    #[test]
    fn create_and_remove_wait_35_s_and_the_other_four_20() {
        for what in ["create", "remove"] {
            assert_eq!(wait_of(what), Duration::from_secs(35), "{what}");
        }
        for what in ["list", "open", "focus", "rename"] {
            assert_eq!(wait_of(what), Duration::from_secs(20), "{what}");
        }
        // The node gives a run 40 s (`orrery_transport::actions::RUN_WAIT`): this host must answer first, and the
        // person's 20 s for a question must fit before the work.
        assert!(WORK_WAIT < Duration::from_secs(40) && WORK_WAIT > ASK_WAIT);
        // What the caller reads says the time waited, and that a second create could make a second session.
        let ask = listening();
        let h = host(&ask);
        let why = act(
            &h,
            ask.reserve().unwrap(),
            "create",
            json!({ "agent": "codex" }),
            Value::Null,
        )
        .unwrap_err();
        assert!(why.contains("did not answer in 35 s"), "{why}");
        assert!(why.contains("run orrery.session.list first"), "{why}");
        let why = act(
            &h,
            ask.reserve().unwrap(),
            "remove",
            json!({ "id": "s-1" }),
            Value::Null,
        )
        .unwrap_err();
        assert!(why.contains("did not answer in 35 s"), "{why}");
    }

    #[test]
    fn a_waiting_place_is_taken_before_the_thread_and_given_back() {
        let ask = deaf();
        ask.ready();
        let mut held: Vec<Slot> = (0..MOST).map(|_| ask.reserve().unwrap()).collect();
        assert_eq!(ask.reserve().err(), Some(Unasked::Full));
        ask.release(held.pop().unwrap());
        assert!(ask.reserve().is_ok());
    }

    const FIVE_IN_TEN: Admit = Admit::Ask {
        n: 5,
        per: "10 minutes",
    };
    const THREE_IN_TEN: Admit = Admit::Ask {
        n: 3,
        per: "10 minutes",
    };
    const TWENTY_A_DAY: Admit = Admit::Ask {
        n: 20,
        per: "24 hours",
    };

    /// A clock for the limits: minute `m` after a start.
    fn minutes() -> impl Fn(u64) -> Instant {
        let start = Instant::now();
        move |m| start + Duration::from_secs(60 * m)
    }

    #[test]
    fn the_sixth_create_in_ten_minutes_asks_and_the_twenty_first_in_a_day_asks() {
        let at = minutes();
        let mut l = Limits::default();
        for m in 0..5 {
            assert_eq!(l.create.admit(at(m)), Admit::Pass, "minute {m}");
        }
        assert_eq!(l.create.admit(at(5)), FIVE_IN_TEN, "the sixth");
        assert_eq!(
            l.create.admit(at(6)),
            FIVE_IN_TEN,
            "and each next one while the window is full"
        );
        // The window slides: at minute 12 the creates of minutes 3 to 6 are left.
        assert_eq!(l.create.admit(at(12)), Admit::Pass);

        // One every half hour is never five in ten minutes: the day's count asks.
        let mut l = Limits::default();
        for n in 0..20 {
            assert_eq!(l.create.admit(at(30 * n)), Admit::Pass, "create {n}");
        }
        assert_eq!(l.create.admit(at(600)), TWENTY_A_DAY, "the twenty-first");
        assert_eq!(
            l.create.admit(at(24 * 60 + 29)),
            TWENTY_A_DAY,
            "a day is not over for the second"
        );
        assert_eq!(l.create.admit(at(24 * 60 + 91)), Admit::Pass);
        // Removes have their own count.
        assert_eq!(l.remove.admit(at(600)), Admit::Pass);
        // Both limits reached at once: the question names the shorter one.
        let mut both = Limits::default();
        for _ in 0..20 {
            both.create.admit(at(0));
        }
        assert_eq!(both.create.admit(at(1)), FIVE_IN_TEN);
        assert_eq!(both.create.admit(at(60)), TWENTY_A_DAY);
        // At most 48 instants are kept, however many calls come.
        for _ in 0..100 {
            l.create.admit(at(3000));
            l.remove.admit(at(3000));
        }
        let kept: usize = l
            .create
            .windows
            .iter()
            .chain(&l.remove.windows)
            .map(|w| w.times.len())
            .sum();
        assert_eq!(kept, 48);
    }

    #[test]
    fn sixteen_creates_at_once_pass_five() {
        let limits = Mutex::new(Limits::default());
        let now = Instant::now();
        let admits: Vec<Admit> = std::thread::scope(|s| {
            let calls: Vec<_> = (0..16)
                .map(|_| s.spawn(|| limits.lock().create.admit(now)))
                .collect();
            calls.into_iter().map(|c| c.join().unwrap()).collect()
        });
        assert_eq!(admits.iter().filter(|a| **a == Admit::Pass).count(), 5);
        assert_eq!(admits.iter().filter(|a| **a == FIVE_IN_TEN).count(), 11);
    }

    #[test]
    fn after_a_no_a_create_over_the_limit_is_refused_with_no_question_for_ten_minutes() {
        let at = minutes();
        let mut l = Limits::default();
        for m in 0..5 {
            assert_eq!(l.create.admit(at(m)), Admit::Pass);
        }
        assert_eq!(l.create.admit(at(5)), FIVE_IN_TEN);
        l.create.said_no(at(5));
        assert_eq!(l.create.admit(at(6)), Admit::Quiet);
        assert_eq!(l.create.admit(at(7)), Admit::Quiet);
        // The refused ones were not counted: at minute 12 three are left (3, 4 and 5), so nothing is over a limit.
        assert_eq!(l.create.admit(at(12)), Admit::Pass);
        assert_eq!(l.create.admit(at(12)), Admit::Pass);
        assert_eq!(
            l.create.admit(at(12)),
            Admit::Quiet,
            "full again, the no still holds"
        );
        // Ten minutes after the no, a create over the limit asks again.
        for _ in 0..3 {
            assert_eq!(l.create.admit(at(15)), Admit::Pass);
        }
        assert_eq!(l.create.admit(at(15)), FIVE_IN_TEN);
        // A no to a create does not silence removes.
        l.create.said_no(at(15));
        for _ in 0..3 {
            assert_eq!(l.remove.admit(at(15)), Admit::Pass);
        }
        assert_eq!(l.remove.admit(at(15)), THREE_IN_TEN);

        // Through a call: the shell's `declined` starts the ten minutes, and the next one never reaches the shell.
        let ask = listening();
        let h = host(&ask);
        let now = Instant::now();
        for _ in 0..5 {
            h.limits.lock().create.admit(now);
        }
        let no =
            json!({ "ok": false, "declined": true, "refused": { "why": NO_WHY, "fix": NO_FIX } });
        let why = answered(&h, 1, "create", json!({ "agent": "codex" }), no).unwrap_err();
        assert!(why.contains(NO_WHY), "{why}");
        // No answer waits for this one: were the shell asked, the caller would read "did not answer".
        let why = act(
            &h,
            ask.reserve().unwrap(),
            "create",
            json!({ "agent": "codex" }),
            Value::Null,
        )
        .unwrap_err();
        assert!(why.contains(NO_WHY) && why.contains(NO_FIX), "{why}");
        // Its place was given back.
        let held: Vec<Slot> = (0..MOST).map(|_| ask.reserve().unwrap()).collect();
        assert_eq!(held.len(), MOST);
    }

    #[test]
    fn the_fourth_remove_in_ten_minutes_asks() {
        let at = minutes();
        let mut l = Limits::default();
        for m in 0..3 {
            assert_eq!(l.remove.admit(at(m)), Admit::Pass, "minute {m}");
        }
        assert_eq!(l.remove.admit(at(3)), THREE_IN_TEN);
        assert_eq!(l.remove.admit(at(9)), THREE_IN_TEN);
        // The removes of minutes 3 and 9 are left at minute 13.
        assert_eq!(l.remove.admit(at(13)), Admit::Pass);
        // The other four actions are not counted.
        for what in ["list", "open", "focus", "rename"] {
            assert!(l.of(what).is_none(), "{what}");
        }
    }

    #[test]
    fn the_twenty_first_remove_in_a_day_asks() {
        let at = minutes();
        let mut l = Limits::default();
        // One every half hour is never three in ten minutes.
        for n in 0..20 {
            assert_eq!(l.remove.admit(at(30 * n)), Admit::Pass, "remove {n}");
        }
        assert_eq!(l.remove.admit(at(600)), TWENTY_A_DAY, "the twenty-first");
        assert_eq!(l.remove.admit(at(24 * 60 + 29)), TWENTY_A_DAY);
        assert_eq!(l.remove.admit(at(24 * 60 + 91)), Admit::Pass);
        // A day of removes takes nothing from the creates.
        assert_eq!(l.create.admit(at(600)), Admit::Pass);
    }

    #[test]
    fn a_call_past_a_limit_carries_the_limit_and_no_other_call_carries_ask() {
        let caller = json!({ "kind": "agent", "session": "t-01" });
        let sent = |what: &str, admit| asked(what, json!({ "id": "s-1" }), caller.clone(), admit);
        assert_eq!(
            sent("create", Some(FIVE_IN_TEN)),
            json!({ "what": "create", "input": { "id": "s-1" }, "caller": caller, "ask": { "n": 5, "per": "10 minutes" } })
        );
        assert_eq!(
            sent("create", Some(TWENTY_A_DAY))["ask"],
            json!({ "n": 20, "per": "24 hours" })
        );
        assert_eq!(
            sent("remove", Some(THREE_IN_TEN))["ask"],
            json!({ "n": 3, "per": "10 minutes" })
        );
        assert_eq!(
            sent("remove", Some(TWENTY_A_DAY))["ask"],
            json!({ "n": 20, "per": "24 hours" })
        );
        for (what, admit) in [
            ("create", Some(Admit::Pass)),
            ("remove", Some(Admit::Pass)),
            ("rename", None),
            ("list", None),
        ] {
            assert!(sent(what, admit).get("ask").is_none(), "{what}");
        }
        // The numbers the shell shows are the ones counted here.
        let l = Limits::default();
        let limits = |c: &Counted| {
            c.windows
                .iter()
                .map(|w| (w.most, w.per, w.within))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            limits(&l.create),
            [(5, "10 minutes", TEN_MINUTES), (20, "24 hours", A_DAY)]
        );
        assert_eq!(
            limits(&l.remove),
            [(3, "10 minutes", TEN_MINUTES), (20, "24 hours", A_DAY)]
        );
    }

    #[test]
    fn a_create_that_fails_in_the_window_still_counts() {
        let ask = listening();
        let h = host(&ask);
        let failed = json!({ "ok": false, "refused": { "why": "codex is no agent installed here", "fix": "pass one of: claude" } });
        for nth in 1..=4 {
            let why = answered(
                &h,
                nth,
                "create",
                json!({ "agent": "codex" }),
                failed.clone(),
            )
            .unwrap_err();
            assert!(why.contains("no agent installed here"), "{why}");
        }
        // One the window never answers counts too.
        assert!(
            act(
                &h,
                ask.reserve().unwrap(),
                "create",
                json!({ "agent": "codex" }),
                Value::Null
            )
            .is_err()
        );
        assert_eq!(h.limits.lock().create.admit(Instant::now()), FIVE_IN_TEN);
        // A refusal that is not the person's no starts no quiet time.
        assert_eq!(h.limits.lock().create.admit(Instant::now()), FIVE_IN_TEN);
    }

    #[test]
    fn a_path_reaches_the_window_as_the_open_terminal_has_it_and_any_other_is_refused_in_one_sentence()
     {
        let ask = listening();
        let h = host(&ask);
        h.shared.lock().tabs =
            json!([{ "kind": "agent", "terminal": "t-01", "cwd": "/orrery-test/Open Api" }]);
        let mut input = json!({ "agent": "codex", "path": "\\orrery-test\\Open Api\\" });
        placed(&h, &mut input).unwrap();
        assert_eq!(input["path"], "/orrery-test/Open Api");
        let mut saved_one = json!({ "agent": "codex", "path": "/orrery-test/Saved/" });
        placed(&h, &mut saved_one).unwrap();
        assert_eq!(saved_one["path"], "/orrery-test/Saved");
        // Left out: nothing is added, the shell takes the caller's own folder.
        let mut none = json!({ "agent": "codex" });
        placed(&h, &mut none).unwrap();
        assert_eq!(none, json!({ "agent": "codex" }));
        // Inside it, above it, not there at all, or not a path: the same words, and the call was counted first.
        let said = refuse(PATH_WHY, PATH_FIX);
        for path in [
            "/orrery-test/Open Api/src",
            "/orrery-test",
            "/orrery-test/none",
        ] {
            let slot = ask.reserve().unwrap();
            let why = act(
                &h,
                slot,
                "create",
                json!({ "agent": "codex", "path": path }),
                Value::Null,
            )
            .unwrap_err();
            assert_eq!(why, said, "{path}");
        }
        assert_eq!(
            checked("create", &json!({ "agent": "codex", "path": "a\u{0}b" })).unwrap_err(),
            said
        );
        assert_eq!(
            checked("create", &json!({ "agent": "codex", "path": "" })).unwrap_err(),
            said
        );
        assert_eq!(h.limits.lock().create.windows[0].times.len(), 3);
        // While the list is a repository's, no create passes, with a path or without; a remove is not held back.
        let theirs = host_of(&ask, true);
        for input in [
            json!({ "agent": "codex" }),
            json!({ "agent": "codex", "path": "/orrery-test/Saved" }),
        ] {
            let why = act(
                &theirs,
                ask.reserve().unwrap(),
                "create",
                input,
                Value::Null,
            )
            .unwrap_err();
            assert!(
                why.contains("come from this repository's config-ade.toml"),
                "{why}"
            );
        }
        let why = act(
            &theirs,
            ask.reserve().unwrap(),
            "remove",
            json!({ "id": "s-1" }),
            Value::Null,
        )
        .unwrap_err();
        assert!(why.contains("did not answer"), "{why}");
    }

    fn refusal(what: &str, input: Value) -> String {
        let (_rt, core) = core();
        register(&core, deaf(), Arc::default());
        let (tx, rx) = mpsc::channel();
        core.run_action(
            &format!("orrery.session.{what}"),
            input,
            json!({ "kind": "agent", "session": "t-01" }),
            Box::new(move |r| drop(tx.send(r))),
        );
        rx.try_recv()
            .expect("answered before the call returned")
            .unwrap_err()
    }

    #[test]
    fn a_name_with_a_hidden_or_direction_character_is_refused_before_the_window_is_asked() {
        let long = "a".repeat(81);
        for name in [
            "",
            &long,
            "a\tb",
            "a\"b",
            "a\u{a0}b",
            "a\u{ad}b",
            "a\u{200b}b",
            "a\u{202e}b",
            "a\u{2028}b",
            "a\u{2029}b",
            "a\u{2066}b",
            "a\u{feff}b",
            "a\u{e0041}b",
        ] {
            let why = refusal("rename", json!({ "id": "s-1", "name": name }));
            assert!(why.contains("the name does not fit"), "{name:?}: {why}");
        }
        // A name that fits gets as far as the window, which does not listen here.
        let why = refusal("rename", json!({ "id": "s-1", "name": "stripe retry é" }));
        assert!(why.contains("is starting"), "{why}");
    }

    #[test]
    fn an_id_that_is_not_an_id_is_refused_before_the_window_is_asked() {
        let long = "a".repeat(65);
        for what in ["open", "focus", "rename", "remove"] {
            for id in ["", &long, "My API", "s_1", "s-\u{202e}"] {
                let input = if what == "rename" {
                    json!({ "id": id, "name": "x" })
                } else {
                    json!({ "id": id })
                };
                let why = refusal(what, input);
                assert!(why.contains("not a session id"), "{what} {id:?}: {why}");
            }
        }
        assert!(refusal("remove", json!({ "id": "s-1" })).contains("is starting"));
    }

    #[test]
    fn a_prompt_over_20000_characters_and_a_name_with_a_hidden_character_are_refused_before_the_window()
     {
        let with = |key: &str, value: &str| {
            let mut input = json!({ "agent": "codex" });
            input[key] = json!(value);
            refusal("create", input)
        };
        let long_prompt = "é".repeat(PROMPT_MOST + 1);
        let long_name = "a".repeat(81);
        let long_branch = "b".repeat(201);
        let long_pick = "m".repeat(129);
        let cases: [(&str, &[&str], &str); 8] = [
            (
                "account",
                &["", &long_name, "a\nb", "a\u{202e}b"],
                "account is not an account's name",
            ),
            (
                "prompt",
                &["", &long_prompt, "do it\u{1b}[201~", "a\u{0}b", "a\u{7f}b"],
                "prompt does not fit",
            ),
            (
                "name",
                &["", &long_name, "a\u{202e}b", "a\"b", "a\nb", "a\u{200b}b"],
                "the name does not fit",
            ),
            (
                "folder",
                &["", &long_name, "a\u{202e}b", "a\nb"],
                "folder is not a sidebar folder's name",
            ),
            (
                "worktree",
                &[
                    "",
                    &long_branch,
                    "-f",
                    "--force",
                    "a..b",
                    "../x",
                    "a b",
                    "a\nb",
                    "a\u{202e}b",
                    "@",
                    "HEAD",
                    "a~1",
                    "a^",
                    "a:b",
                    "a?",
                    "a*",
                    "a[",
                    "a\\b",
                    "/a",
                    "a/",
                    "a.",
                    "a//b",
                    "a@{b",
                    ".a",
                    "a/.b",
                    "a.lock",
                    "a.lock/b",
                ],
                "worktree is not a branch name",
            ),
            (
                "model",
                &[
                    "",
                    &long_pick,
                    "-m",
                    "--dangerously-skip",
                    "a b",
                    "a\tb",
                    "a\u{202e}b",
                ],
                "model does not fit",
            ),
            (
                "effort",
                &["", &long_pick, "-e", "high --yolo"],
                "effort does not fit",
            ),
            (
                "agent",
                &[
                    "",
                    "Codex",
                    "pwsh.exe -c x",
                    "C:\\bin\\sh",
                    "/bin/sh",
                    "a b",
                    "é",
                ],
                "agent is not an agent's id",
            ),
        ];
        for (key, values, said) in cases {
            for value in values {
                let why = with(key, value);
                assert!(why.contains(said), "{key} {value:?}: {why}");
            }
        }
        // No agent, a field of another type, and a field the action does not describe: refused, never dropped.
        for input in [
            json!({}),
            json!({ "name": "x" }),
            json!({ "agent": 3 }),
            json!({ "agent": "codex", "prompt": ["a"] }),
            json!({ "agent": "codex", "branch": "main" }),
            json!({ "agent": "codex", "machine": "box" }),
            json!({ "agent": "codex", "shell": "pwsh" }),
        ] {
            let why = refusal("create", input.clone());
            assert!(!why.contains("is starting"), "{input}: {why}");
        }
        // The handler itself refuses a field of the wrong type, whoever calls it.
        assert!(checked("create", &json!({ "agent": "codex", "prompt": 3 })).is_err());
        assert!(checked("create", &json!("codex")).is_err());
        // What fits reaches the window (which does not listen here), with nothing but the described fields.
        let whole = json!({
            "agent": "claude-code", "account": "Work é", "name": "refunds api é", "model": "gpt-5.3-codex", "effort": "high",
            "folder": "Shop", "path": "C:\\w\\shop", "worktree": "fix/refunds-2", "prompt": "Fix it.\n\tThen say so.\r\n",
        });
        assert_eq!(checked("create", &whole).unwrap(), whole);
        assert!(refusal("create", whole).contains("is starting"));
        let null = json!({ "agent": "codex", "name": null, "prompt": null });
        assert_eq!(
            checked("create", &null).unwrap(),
            json!({ "agent": "codex" })
        );
        let most = "é".repeat(PROMPT_MOST);
        assert!(checked("create", &json!({ "agent": "codex", "prompt": most })).is_ok());

        // No refusal this file writes for the two actions holds a path or repeats a value: no `/`, no `\`.
        let fixed = [
            refuse(PATH_WHY, PATH_FIX),
            refuse(NO_WHY, NO_FIX),
            refuse(NAME_WHY, "pass another name"),
            unasked("create", Unasked::Silent),
            unasked("remove", Unasked::Silent),
            unasked("create", Unasked::Deaf),
            unasked("create", Unasked::Full),
            checked("remove", &json!({ "id": "C:\\x" })).unwrap_err(),
        ];
        let rules = CREATE.iter().map(|(_, _, why, fix)| refuse(why, fix));
        for said in fixed.into_iter().chain(rules) {
            let v: Value = serde_json::from_str(&said).unwrap();
            let words = format!(
                "{} {} {}",
                v["refused"]["why"].as_str().unwrap_or_default(),
                v["refused"]["fix"].as_str().unwrap_or_default(),
                v["error"].as_str().unwrap_or_default()
            );
            assert!(
                !words.trim().is_empty() && !words.contains(['/', '\\']),
                "{words}"
            );
        }
    }
}
