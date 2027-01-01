//! A session of the app, opened in the person's own terminal (decision 0224).
//!
//! The app's sessions are terminals the node holds. Their bytes pass through to this terminal as they are, as `ssh`
//! does it: nothing is drawn here but the first line, the notice while another window has the session, and the words
//! at the end.
//!
//! [`open`] finds the session by its name and never comes back with one; it comes back when the target is none of
//! these, and `attach` goes on as it always did. [`Live`] is what the loop decides, with no terminal and no connection
//! in it; [`Screen`] has the person's terminal, and gives it back however this ends.

use std::collections::VecDeque;
use std::io;
use std::sync::Arc;
use std::time::Duration;

use base64::Engine as _;
use orrery_config::ade;
use orrery_config::attach::LeaveKey;
use orrery_platform::{StdinReplies, StdoutBytes, Woke};
use orrery_proto::terminal::{
    AttachReply, NODE_ID_ENV, TerminalFrame, TerminalSize, TerminalState, plain_line,
};
use orrery_transport::node::{NEW, SESSIONS_LIST};
use serde_json::{Value, json};
use tokio::sync::{Notify, mpsc};
use tokio::time::Instant;

use super::keys::{Finder, has_key};
use super::line::{Carrier, Incoming, Line, NoAnswer};
use super::{Target, WsRoute, relay_route, socket_url, stored_client_token};
use crate::args::Cli;
use crate::cmd::{cluster, machine};
use crate::exit::{Exit, fail, fail_with};
use crate::style::{self, Report};
use crate::ui;

const B64: base64::engine::GeneralPurpose = base64::engine::general_purpose::STANDARD;

/// The variable a session's programs find its id in.
const TERMINAL_ENV: &str = "ORRERY_TERMINAL";
/// How long the first line stays.
const HINT: Duration = Duration::from_secs(1);
/// How long a start that may be the leave key waits for the rest of it.
const HOLD: Duration = Duration::from_millis(30);
/// Reads that wait to be sent.
const READS: usize = 64;
/// A node that says nothing for this long while it owes an answer is gone.
const SILENCE: Duration = Duration::from_secs(30);
/// How long what the terminal still sends is thrown away at the end.
const DRAIN: Duration = Duration::from_millis(50);
/// How long the node has to hear that this client leaves.
const GOODBYE: Duration = Duration::from_secs(1);
/// Sizes asked for and not heard of yet.
const ASKED_MAX: usize = 16;
/// Names a refusal lists.
const NAMES_MAX: usize = 10;

/// Every mode a program may have set, back to what a shell expects, with nothing erased. `CAN` first: the output may
/// stop inside a sequence.
const RESET: &[u8] = b"\x18\x1b[?2026l\
    \x1b[<99u\x1b[?1049l\x1b[?47l\x1b[<99u\x1b[>4m\x1b[!p\
    \x1b[?9001l\x1b[?9l\x1b[?1000l\x1b[?1002l\x1b[?1003l\x1b[?1005l\x1b[?1006l\x1b[?1015l\x1b[?1016l\
    \x1b[?1004l\x1b[?2004l\x1b[?2031l\x1b[?2048l\
    \x1b>\x1b[?1l\x1b[?7h\x1b[?6l\x1b[?5l\x1b[?69l\x1b[4l\x1b[20l\x1b[r\x1b(B\x0f\x1b[0 q\x1b[?25h\
    \x1b]8;;\x1b\\\x1b]104\x1b\\\x1b]110\x1b\\\x1b]111\x1b\\\x1b]112\x1b\\\x1b[0m";

/// What the command line said.
pub struct Asked<'a> {
    pub cli: &'a Cli,
    pub target: &'a Target,
    pub token: Option<&'a str>,
    pub list: bool,
    /// `-p` or `--since`, which watch a run.
    pub watches: bool,
}

/// Where a node is, as a person names it.
#[derive(Debug, PartialEq)]
enum Place {
    Here,
    Relay(String),
    Ssh { name: String, address: String },
    Url(String),
}

impl Place {
    /// The command that opens `what` there.
    fn attach(&self, what: &str) -> String {
        let target = match self {
            Place::Here => what.to_owned(),
            Place::Relay(name) | Place::Ssh { name, .. } => format!("{name}/{what}"),
            Place::Url(url) => {
                let sep = if url.contains('?') { '&' } else { '?' };
                format!("{url}{sep}session={what}")
            }
        };
        if target
            .chars()
            .all(|c| c.is_alphanumeric() || "-_./:@".contains(c))
        {
            format!("orrery attach {target}")
        } else {
            format!("orrery attach \"{target}\"")
        }
    }

    fn named(&self) -> String {
        match self {
            Place::Here => "here".to_owned(),
            Place::Relay(name) | Place::Ssh { name, .. } => format!("on `{name}`"),
            Place::Url(url) => format!("at `{url}`"),
        }
    }

    /// How to see whether it answers.
    fn check(&self) -> (&'static str, String) {
        match self {
            Place::Here | Place::Url(_) => ("is it up?", "orrery node status".to_owned()),
            Place::Relay(_) => ("is it online?", "orrery machines".to_owned()),
            Place::Ssh { address, .. } => {
                ("does it answer?", format!("ssh {address} orrery --version"))
            }
        }
    }
}

/// A node to ask: where it is, what reaches it, its id when it is this machine's, and the name asked for.
struct Node {
    place: Place,
    carrier: Carrier,
    here: Option<String>,
    name: Option<String>,
}

/// The node `asked` names, or `None` when what it asks is no business of a terminal.
fn node(asked: &Asked<'_>) -> Option<Node> {
    let token = asked.token.map(str::to_owned);
    // No name is the first session and `new` a new one: Orrery's own.
    let own = |name: &Option<String>| !asked.list && name.as_deref().is_none_or(|n| n == NEW);
    let (place, carrier, here, name) = match asked.target {
        Target::Endpoint(_) if asked.list => fail_with(
            Exit::Usage,
            &Report::failure("`--list` asks a node, not a pipe")
                .step("this machine's", "orrery attach --list")
                .step("another machine's", "orrery attach --list <machine>/"),
        ),
        Target::Endpoint(_) => return None,
        Target::Local(Some(name)) if asked.list => fail_with(
            Exit::Usage,
            &Report::failure(format!(
                "`--list` lists a machine's sessions, and `{name}` names one session"
            ))
            .step("this machine's", "orrery attach --list")
            .step("another machine's", format!("orrery attach --list {name}/")),
        ),
        Target::Local(name) => {
            if own(name) {
                return None;
            }
            let Some(file) = cluster::running(&cluster::node_dir()) else {
                if !asked.list {
                    return None;
                }
                fail_with(
                    Exit::Usage,
                    &Report::failure("no node is running on this machine, so no session is")
                        .step("start one", "orrery node up"),
                );
            };
            let (url, _) = socket_url(&file.http).ok()?;
            let carrier = Carrier::Socket { url, token };
            (Place::Here, carrier, Some(file.fingerprint), name.clone())
        }
        Target::Remote { machine, session } => {
            let relayed = relay_lists(machine);
            let address = (!relayed).then(|| ssh_address(machine)).flatten();
            let Some(address) = address else {
                if own(session) || (!relayed && !asked.list) {
                    return None;
                }
                let route = relay_route(asked.cli, machine, session.as_deref());
                let path = session.as_ref().map(|s| format!("/{s}"));
                let url = path
                    .and_then(|p| route.url.strip_suffix(&p).map(str::to_owned))
                    .unwrap_or(route.url);
                return Some(Node {
                    place: Place::Relay(machine.clone()),
                    carrier: Carrier::Socket {
                        url,
                        token: route.token,
                    },
                    here: None,
                    name: session.clone(),
                });
            };
            if own(session) {
                only_terminals(machine, &address);
            }
            let line = machine::ssh_line(&address).unwrap_or_else(|why| {
                fail(
                    Exit::Usage,
                    format!("[machines.{machine}] in your config-ade.toml: {why}"),
                )
            });
            let place = Place::Ssh {
                name: machine.clone(),
                address,
            };
            (place, Carrier::Child(line), None, session.clone())
        }
        Target::Socket {
            url,
            token: in_url,
            given,
        } => {
            let (url, name) = without_session(url);
            if own(&name) {
                return None;
            }
            let relayed = url.contains("/client/");
            let token = in_url
                .clone()
                .or(token)
                .or_else(|| relayed.then(stored_client_token).flatten());
            let here = cluster::running(&cluster::node_dir())
                .filter(|f| socket_url(&f.http).is_ok_and(|(local, _)| local == url))
                .map(|f| f.fingerprint);
            let place = Place::Url(shown(given));
            (place, Carrier::Socket { url, token }, here, name)
        }
    };
    Some(Node {
        place,
        carrier,
        here,
        name,
    })
}

#[cfg(feature = "cloud")]
fn relay_lists(machine: &str) -> bool {
    (cluster::hooks().relay_lists)(machine)
}

#[cfg(not(feature = "cloud"))]
fn relay_lists(_: &str) -> bool {
    false
}

/// `[machines.<name>] ssh`, from the person's own file: a repository's could run a command through it.
fn ssh_address(name: &str) -> Option<String> {
    let mine = ade::AdeConfig::read(&ade::user_path()?)
        .unwrap_or_else(|e| fail(Exit::Usage, format!("{e}; fix the file, then try again")));
    let (_, found) = mine
        .machines
        .iter()
        .find(|(n, _)| n.as_str() == name)
        .or_else(|| {
            mine.machines
                .iter()
                .find(|(n, _)| n.eq_ignore_ascii_case(name))
        })?;
    Some(found.ssh.clone())
}

fn only_terminals(machine: &str, address: &str) -> ! {
    fail_with(
        Exit::Usage,
        &Report::failure(format!(
            "`{machine}` is reached over SSH, which opens the app's sessions only"
        ))
        .step("what runs there", format!("orrery attach --list {machine}/"))
        .step(
            "Orrery's own sessions",
            format!("ssh {address}, then `orrery attach` there"),
        ),
    )
}

/// `url` without its `session=`, and the session it named.
fn without_session(url: &str) -> (String, Option<String>) {
    let Some((base, query)) = url.split_once('?') else {
        return (url.to_owned(), None);
    };
    let (named, rest): (Vec<&str>, Vec<&str>) =
        query.split('&').partition(|p| p.starts_with("session="));
    let name = named
        .first()
        .and_then(|p| p.strip_prefix("session="))
        .filter(|n| !n.is_empty())
        .map(str::to_owned);
    if rest.is_empty() {
        (base.to_owned(), name)
    } else {
        (format!("{base}?{}", rest.join("&")), name)
    }
}

/// The URL a person typed, without the token in it and without the session.
fn shown(given: &str) -> String {
    let (given, _) = without_session(given);
    let Some((scheme, rest)) = given.split_once("://") else {
        return given;
    };
    let end = rest.find(['/', '?']).unwrap_or(rest.len());
    let (authority, tail) = rest.split_at(end);
    let host = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
    format!("{scheme}://{host}{tail}")
}

/// One session a node holds, in words that fit a terminal: they may be another machine's.
#[derive(Debug, Default, PartialEq)]
struct Row {
    id: String,
    /// Its name as the node says it.
    raw: String,
    name: String,
    /// What opens it: its name, or its id where the name would not.
    open: String,
    state: String,
    command: String,
    folder: String,
    /// The app's, and not Orrery's own.
    terminal: bool,
}

/// Whether `attach` reads `name` as this name, and a shell runs nothing of it between double quotes: an agent may
/// have chosen it, and the command that holds it is there to be copied.
fn typed_as_it_is(name: &str) -> bool {
    !name.is_empty()
        && name != NEW
        && name.trim() == name
        && !name.starts_with('-')
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || " -_.,@+#()".contains(c))
}

fn rows(terminals: &[Value], sessions: &[Value]) -> Vec<Row> {
    let text = |v: &Value, key: &str| v[key].as_str().unwrap_or_default().to_owned();
    let plain = |t: &str| plain_line(t, 200).unwrap_or_default();
    let names: Vec<String> = terminals
        .iter()
        .map(|t| text(t, "name").to_lowercase())
        .collect();
    let mut out: Vec<Row> = terminals
        .iter()
        .map(|t| {
            let (id, raw) = (plain(&text(t, "terminal")), text(t, "name"));
            let name = plain(&raw);
            let alone = names.iter().filter(|n| **n == raw.to_lowercase()).count() == 1;
            let opens = alone && name == raw && typed_as_it_is(&name);
            let command = text(t, "command");
            let program = command.rsplit(['/', '\\']).next().unwrap_or_default();
            let program = [".exe", ".cmd"]
                .iter()
                .find_map(|end| program.strip_suffix(*end))
                .unwrap_or(program);
            Row {
                open: if opens {
                    name.clone()
                } else {
                    id.clone()
                },
                state: match text(t, "state").as_str() {
                    "needs-you" => "needs you".to_owned(),
                    "exited" => "ended".to_owned(),
                    other => plain(other),
                },
                command: plain(program),
                folder: plain(&text(t, "cwd")),
                terminal: true,
                id,
                raw,
                name,
            }
        })
        .collect();
    out.extend(sessions.iter().map(|s| {
        let id = plain(&text(s, "id"));
        Row {
            raw: id.clone(),
            name: id.clone(),
            open: id.clone(),
            state: if s["needs_you"] == true {
                "needs you".to_owned()
            } else {
                plain(&text(s, "state"))
            },
            command: "orrery".to_owned(),
            folder: plain(&text(s, "label")),
            terminal: false,
            id,
        }
    }));
    out
}

/// The terminals `name` names: by id, then by its exact name, then in any case.
fn named<'a>(rows: &'a [Row], name: &str) -> Vec<&'a Row> {
    let lower = name.to_lowercase();
    let by = |is: &dyn Fn(&Row) -> bool| -> Vec<&'a Row> {
        rows.iter().filter(|r| r.terminal && is(r)).collect()
    };
    let mut found = by(&|r| r.id == name);
    if found.is_empty() {
        found = by(&|r| r.raw == name);
    }
    if found.is_empty() {
        found = by(&|r| r.raw.to_lowercase() == lower);
    }
    found
}

fn count(text: &str) -> usize {
    text.chars().count()
}

/// The list, at `cols` columns; `None` for a pipe, where nothing is cut. Under 60 columns, the name and the state.
fn table(rows: &[Row], place: &Place, key: LeaveKey, cols: Option<usize>) -> String {
    const NEEDS_YOU: usize = 9;
    let narrow = cols.filter(|c| *c < 60);
    let label = |r: &Row| {
        if r.open == r.name || r.name.is_empty() {
            r.open.clone()
        } else {
            format!("{} ({})", r.name, r.open)
        }
    };
    let most = narrow.map_or(24, |c| c.saturating_sub(NEEDS_YOU + 2));
    let widest = |of: &dyn Fn(&Row) -> usize, most: usize| {
        rows.iter()
            .map(of)
            .filter(|w| *w <= most)
            .max()
            .unwrap_or(0)
    };
    let labels = widest(&|r| count(&label(r)), most);
    let states = widest(&|r| count(&r.state), usize::MAX);
    let commands = widest(&|r| count(&r.command), 16);
    let pad = |text: &str, width: usize| " ".repeat(width.saturating_sub(count(text)));
    let mut out = String::new();
    for r in rows {
        let name = label(r);
        out.push_str(&style::id(&name));
        if narrow.is_some() && count(&name) > labels {
            out.push('\n');
            out.push_str(&" ".repeat(labels));
        } else {
            out.push_str(&pad(&name, labels));
        }
        out.push_str("  ");
        out.push_str(&if r.state == "needs you" {
            style::caution(&r.state)
        } else {
            r.state.clone()
        });
        if narrow.is_none() {
            let (state, command) = (pad(&r.state, states), pad(&r.command, commands));
            out.push_str(&format!("{state}  {}{command}  ", r.command));
            let used =
                count(&name).max(labels) + states + count(&r.command).max(commands) + 2 + 2 + 2;
            out.push_str(&style::quiet(&folder(&r.folder, cols, used)));
        }
        out.push('\n');
    }
    if let Some(first) = rows.first() {
        let open = place.attach(&first.open);
        out.push_str(&format!("\nopen one  {}", style::command(&open)));
        if first.terminal {
            let leaves = format!("{key} leaves it running");
            let one_line = count("open one  ") + count(&open) + 6 + count(&leaves);
            let gap = if cols.is_some_and(|c| one_line > c) {
                "\n"
            } else {
                "      "
            };
            out.push_str(&format!("{gap}{leaves}"));
        }
        out.push('\n');
    }
    out
}

/// A folder in what a row has left: its end says more than its start.
fn folder(folder: &str, cols: Option<usize>, used: usize) -> String {
    let Some(left) = cols.map(|c| c.saturating_sub(used)) else {
        return folder.to_owned();
    };
    let long = count(folder);
    if long <= left {
        return folder.to_owned();
    }
    let end: String = folder
        .chars()
        .skip(long - left.saturating_sub(1).min(long))
        .collect();
    if left < 4 {
        String::new()
    } else {
        format!("…{end}")
    }
}

/// Why nothing opens, and what to do.
struct Refusal {
    why: String,
    reason: &'static str,
    steps: Vec<(String, String)>,
    notes: Vec<String>,
}

fn refuse(json: bool, refusal: Refusal) -> ! {
    if json {
        let accepted: Vec<Value> = refusal
            .steps
            .iter()
            .map(|(what, how)| json!({ "what": what, "how": how }))
            .collect();
        let body =
            json!({ "refused": refusal.why, "reason": refusal.reason, "accepted": accepted });
        println!("{body}");
        Exit::Usage.exit()
    }
    let mut report = Report::failure(refusal.why);
    for (what, how) in refusal.steps {
        report = report.step(what, how);
    }
    for note in refusal.notes {
        report = report.note(note);
    }
    fail_with(Exit::Usage, &report)
}

/// Open what `asked` names when it is a session of the app, or list what there is. Comes back when it is neither.
pub fn open(asked: &Asked<'_>) {
    let Some(Node {
        place,
        carrier,
        here,
        name,
    }) = node(asked)
    else {
        return;
    };
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap_or_else(|e| fail(Exit::Kernel, format!("could not start a runtime: {e}")));
    // Where `attach` has a way of its own it goes on, and says itself what is wrong there.
    let goes_on = !asked.list && !matches!(place, Place::Ssh { .. });
    let held = runtime.block_on(async {
        let mut line = Line::open(carrier).await?;
        let terminals = match line.ask(json!({ "t": "terminal.list" })).await {
            Ok(answer) => Some(list(&answer, "terminals")),
            // It hosts none, or is older than they are.
            Err(NoAnswer::Refused(_)) => None,
            Err(lost) => return Err(lost),
        };
        let sessions = line.ask(json!({ "t": SESSIONS_LIST })).await?;
        Ok((line, terminals, list(&sessions, "sessions")))
    });
    let (line, terminals, sessions) = match held {
        Ok(held) => held,
        Err(_) if goes_on => {
            runtime.shutdown_background();
            return;
        }
        Err(e) => unreached(&place, e),
    };
    if asked.list {
        let terminals = terminals.unwrap_or_default();
        print_list(asked.cli.json, &place, &terminals, &sessions);
    }
    let name = name.as_deref().unwrap_or_default();
    let own = sessions.iter().any(|s| s["id"] == name);
    let terminals = match terminals {
        Some(terminals) if !own => terminals,
        _ => {
            if let Place::Ssh { name, address } = &place {
                only_terminals(name, address);
            }
            drop(line);
            runtime.shutdown_background();
            return;
        }
    };
    let rows = rows(&terminals, &sessions);
    let json = asked.cli.json;
    let row = match named(&rows, name)[..] {
        [one] => one,
        [] => refuse(json, unknown(&place, name, &rows)),
        ref several => refuse(
            json,
            Refusal {
                why: format!(
                    "{} sessions are called `{name}` {}: open one by its id",
                    several.len(),
                    place.named()
                ),
                reason: "ambiguous",
                steps: several
                    .iter()
                    .map(|r| {
                        (
                            format!("{} in {}", r.command, r.folder),
                            place.attach(&r.id),
                        )
                    })
                    .collect(),
                notes: Vec::new(),
            },
        ),
    };
    let inside = here.as_deref().is_some_and(|here| {
        let var = |name| std::env::var(name).ok().filter(|v| !v.is_empty());
        var(TERMINAL_ENV).as_deref() == Some(row.id.as_str()) && var(NODE_ID_ENV).is_none_or(|n| n == here)
    });
    if inside {
        refuse(
            json,
            Refusal {
                why: format!(
                    "this terminal is `{name}` itself: opened in itself it would draw itself for ever"
                ),
                reason: "itself",
                steps: vec![("in another terminal".to_owned(), place.attach(&row.open))],
                notes: Vec::new(),
            },
        );
    }
    let key = cluster::user_config_file()
        .map_or_else(
            || Ok(LeaveKey::default()),
            |f| orrery_config::attach::leave(&f),
        )
        .unwrap_or_else(|why| fail(Exit::Usage, why));
    if json || asked.watches || !ui::stdin_is_tty() || !ui::stdout_is_tty() {
        refuse(
            json,
            Refusal {
                why: format!(
                    "`{name}` is a terminal: it opens where a person can type, with no `-p`, `--since` or `--json`"
                ),
                reason: "terminal",
                steps: vec![("at a terminal".to_owned(), place.attach(&row.open))],
                notes: vec![
                    "a script reads and types with `terminal.*` on the node's wire".to_owned(),
                ],
            },
        );
    }
    show(&runtime, line, &place, row, key)
}

fn list(answer: &Value, key: &str) -> Vec<Value> {
    answer[key].as_array().cloned().unwrap_or_default()
}

fn unreached(place: &Place, why: NoAnswer) -> ! {
    let (code, why) = match why {
        NoAnswer::Refused(why) => (Exit::Usage, why),
        NoAnswer::Lost(why) => (Exit::Kernel, why),
    };
    let (what, how) = place.check();
    fail_with(
        code,
        &Report::failure(format!("could not reach the node {}: {why}", place.named()))
            .step(what, how),
    )
}

/// No session has that name: the ones there are, and why when the person's own file has it.
fn unknown(place: &Place, name: &str, rows: &[Row]) -> Refusal {
    let mut steps = Vec::new();
    let mut notes = Vec::new();
    let mut why = format!("no session called `{name}` runs {}", place.named());
    if let Some(kept) = kept(place, name) {
        match kept {
            Kept::Stopped => {
                why = format!("`{name}` has no terminal {} now", place.named());
                notes.push(
                    "it is stopped, or shown as a conversation: start it, or show its terminal, in the app"
                        .to_owned(),
                );
            }
            Kept::Elsewhere(target) => {
                why = format!("`{name}` does not run {}", place.named());
                steps.push(("it is there".to_owned(), target));
            }
        }
    }
    let open: Vec<&Row> = rows.iter().filter(|r| r.terminal).collect();
    for r in open.iter().take(NAMES_MAX) {
        steps.push((
            if r.name.is_empty() { &r.id } else { &r.name }.clone(),
            place.attach(&r.open),
        ));
    }
    if open.len() > NAMES_MAX {
        notes.push(format!(
            "and {} more: `--list` shows them",
            open.len() - NAMES_MAX
        ));
    }
    if open.is_empty() {
        notes.push("no session of the app runs there".to_owned());
    }
    Refusal {
        why,
        reason: "no_such_session",
        steps,
        notes,
    }
}

enum Kept {
    Stopped,
    /// The command that opens it where it is.
    Elsewhere(String),
}

/// What the person's `config-ade.toml` says of `name`.
fn kept(place: &Place, name: &str) -> Option<Kept> {
    let there = match place {
        Place::Here => None,
        Place::Relay(machine) | Place::Ssh { name: machine, .. } => Some(machine),
        Place::Url(_) => return None,
    };
    // A file that does not read says nothing here: the app says what is wrong in it.
    let mine = ade::AdeConfig::read(&ade::user_path()?).ok()?;
    let lower = name.to_lowercase();
    let same: Vec<&ade::Session> = mine
        .sessions
        .iter()
        .filter(|s| s.name.to_lowercase() == lower)
        .collect();
    if same.iter().any(|s| s.machine.as_ref() == there) {
        return Some(Kept::Stopped);
    }
    let other = same.first()?;
    let at = other
        .machine
        .as_ref()
        .map_or(Place::Here, |m| Place::Relay(m.clone()));
    Some(Kept::Elsewhere(at.attach(&other.name)))
}

fn print_list(json: bool, place: &Place, terminals: &[Value], sessions: &[Value]) -> ! {
    if json {
        println!(
            "{}",
            json!({ "terminals": terminals, "sessions": sessions })
        );
        Exit::Ok.exit()
    }
    let rows = rows(terminals, sessions);
    if rows.is_empty() {
        println!("no session runs {}", place.named());
        println!("  start one in the desktop app");
        if !matches!(place, Place::Ssh { .. }) {
            println!("  or here  {}", style::command(&place.attach(NEW)));
        }
        Exit::Ok.exit()
    }
    let key = cluster::user_config_file()
        .and_then(|f| orrery_config::attach::leave(&f).ok())
        .unwrap_or_default();
    let cols = ui::stdout_is_tty()
        .then(|| crossterm::terminal::size().ok())
        .flatten()
        .map(|(cols, _)| usize::from(cols));
    print!("{}", table(&rows, place, key, cols));
    Exit::Ok.exit()
}

/// What the loop does next.
#[derive(Debug, PartialEq)]
enum Do {
    /// Clear, then draw this snapshot.
    Draw(Vec<u8>),
    Write(Vec<u8>),
    Ack {
        sub: u64,
        seq: u64,
    },
    Send(Value),
    /// Another client has it, at this size.
    Pause(TerminalSize),
    End(i64),
}

#[derive(Copy, Clone, Debug, PartialEq)]
enum Stage {
    /// An attach was sent; `claimed`: after this terminal's size was asked for.
    Attaching {
        claimed: bool,
    },
    Drawn,
    Paused(TerminalSize),
}

/// A session as this terminal follows it: what to do for each thing that happens.
struct Live {
    terminal: String,
    ours: TerminalSize,
    /// Sizes this terminal asked for and has not heard of: none of them is somebody else's.
    asked: VecDeque<TerminalSize>,
    stage: Stage,
    sub: u64,
    /// Frames to a subscription whose attach is not answered yet. The node sends at most 1 MiB that is not
    /// acknowledged.
    early: Vec<(u64, TerminalFrame)>,
}

impl Live {
    fn new(terminal: &str, ours: TerminalSize) -> Self {
        Self {
            terminal: terminal.to_owned(),
            ours,
            asked: VecDeque::new(),
            stage: Stage::Attaching { claimed: false },
            sub: 0,
            early: Vec::new(),
        }
    }

    fn attach(&self) -> Do {
        Do::Send(json!({ "t": "terminal.attach", "terminal": self.terminal, "v": 2 }))
    }

    fn resize(&mut self) -> Do {
        self.asked.push_back(self.ours);
        if self.asked.len() > ASKED_MAX {
            self.asked.pop_front();
        }
        Do::Send(json!({
            "t": "terminal.resize", "terminal": self.terminal,
            "cols": self.ours.cols, "rows": self.ours.rows,
        }))
    }

    fn input(&self, data: &[u8]) -> Do {
        Do::Send(
            json!({ "t": "terminal.input", "terminal": self.terminal, "data": B64.encode(data) }),
        )
    }

    /// Take the session to this terminal's size, then its screen at that size. The empty input takes it and types
    /// nothing, on every node there is.
    fn take(&mut self) -> Vec<Do> {
        self.stage = Stage::Attaching { claimed: true };
        vec![self.resize(), self.input(b""), self.attach()]
    }

    fn is_ours(&self, size: TerminalSize) -> bool {
        size == self.ours || self.asked.contains(&size)
    }

    fn pause(&mut self, size: TerminalSize) -> Do {
        self.asked.clear();
        self.stage = Stage::Paused(size);
        Do::Pause(size)
    }

    fn attached(&mut self, reply: &AttachReply) -> Vec<Do> {
        let Stage::Attaching { claimed } = self.stage else {
            return Vec::new();
        };
        self.sub = reply.sub;
        let ended = reply.state == TerminalState::Exited;
        let mut out = Vec::new();
        if ended || self.is_ours(reply.size) {
            self.stage = Stage::Drawn;
            out.push(Do::Draw(snapshot(&reply.snapshot)));
            if !ended {
                // An older node forgets who decides the size when a subscription replaces another.
                out.extend([self.resize(), self.input(b"")]);
            }
        } else if claimed {
            out.push(self.pause(reply.size));
        } else {
            self.early.clear();
            return self.take();
        }
        for (sub, frame) in std::mem::take(&mut self.early) {
            out.extend(self.frame(sub, frame));
        }
        out
    }

    fn frame(&mut self, sub: u64, frame: TerminalFrame) -> Vec<Do> {
        let attaching = matches!(self.stage, Stage::Attaching { .. });
        if sub > self.sub && attaching {
            self.early.push((sub, frame));
            return Vec::new();
        }
        // An older subscription's, or one about to be replaced: its screen is on its way.
        if sub != self.sub || attaching {
            return Vec::new();
        }
        let drawn = self.stage == Stage::Drawn;
        match frame {
            TerminalFrame::Output { seq, data, .. } => {
                let bytes = B64.decode(data).unwrap_or_default();
                let write = drawn.then_some(Do::Write(bytes));
                write.into_iter().chain([Do::Ack { sub, seq }]).collect()
            }
            TerminalFrame::Resync {
                size, snapshot: s, ..
            } if drawn => {
                if self.is_ours(size) {
                    vec![Do::Draw(snapshot(&s))]
                } else {
                    vec![self.pause(size)]
                }
            }
            TerminalFrame::Resync { size, .. } => self.sized(size),
            TerminalFrame::Size { cols, rows, .. } => self.sized(TerminalSize { cols, rows }),
            TerminalFrame::Exit { code, .. } => vec![Do::End(code)],
            _ => Vec::new(),
        }
    }

    /// The session has this size now.
    fn sized(&mut self, size: TerminalSize) -> Vec<Do> {
        if let Stage::Paused(_) = self.stage {
            return if size == self.ours {
                self.take()
            } else {
                vec![self.pause(size)]
            };
        }
        if let Some(at) = self.asked.iter().position(|a| *a == size) {
            self.asked.drain(..=at);
            return Vec::new();
        }
        if size == self.ours {
            return Vec::new();
        }
        vec![self.pause(size)]
    }

    /// This terminal's window has this size now.
    fn resized(&mut self, size: TerminalSize) -> Vec<Do> {
        if size == self.ours {
            return Vec::new();
        }
        self.ours = size;
        match self.stage {
            Stage::Paused(theirs) => self.sized(theirs),
            _ => vec![self.resize()],
        }
    }

    /// The person, or their terminal by itself, sent this. Nothing is typed at a screen that is not shown.
    fn typed(&mut self, data: &[u8]) -> Vec<Do> {
        match self.stage {
            Stage::Drawn => vec![self.input(data)],
            Stage::Paused(_) if has_key(data) => self.take(),
            _ => Vec::new(),
        }
    }
}

/// A snapshot's bytes for a terminal that was reset already: without `ESC c`, which can take the person's scrollback,
/// and with the alternate screen every terminal knows.
fn snapshot(text: &str) -> Vec<u8> {
    const OLD: &[u8] = b"\x1b[?47h";
    let all = B64.decode(text).unwrap_or_default();
    let body = all.strip_prefix(b"\x1bc").unwrap_or(&all);
    match body.windows(OLD.len()).position(|w| w == OLD) {
        Some(at) => [
            &body[..at],
            &b"\x1b[?1049h"[..],
            &body[at + OLD.len()..],
        ]
        .concat(),
        None => body.to_vec(),
    }
}

/// What the screen says while another client has the session, at `cols` columns.
fn notice(name: &str, theirs: TerminalSize, key: LeaveKey, cols: u16) -> String {
    let said = format!(
        "{name} is in use in another window ({}x{}).",
        theirs.cols, theirs.rows
    );
    [
        said,
        format!("Press a key to bring it here. {key} leaves."),
    ]
    .iter()
    .map(|line| wrapped(line, usize::from(cols)))
    .collect::<Vec<_>>()
    .join("\r\n")
}

/// `text` cut between words into lines of `cols`.
fn wrapped(text: &str, cols: usize) -> String {
    let mut out = String::new();
    let mut at = 0;
    for word in text.split(' ') {
        let long = count(word);
        if at > 0 && at + 1 + long > cols {
            out.push_str("\r\n");
            at = 0;
        } else if at > 0 {
            out.push(' ');
            at += 1;
        }
        out.push_str(word);
        at += long;
    }
    out
}

fn window() -> Option<TerminalSize> {
    let (cols, rows) = crossterm::terminal::size().ok()?;
    (cols > 0 && rows > 0).then_some(TerminalSize { cols, rows })
}

/// The person's terminal while the session has it. Dropped, also by an error or a panic, it is as it was.
struct Screen {
    out: StdoutBytes,
    /// Restores the console's own modes; the keys are read by a second one, on their thread.
    stdin: Option<StdinReplies>,
    drawn: bool,
}

impl Screen {
    fn take(words: &str) -> io::Result<Self> {
        crossterm::terminal::enable_raw_mode()?;
        let mut screen = Self {
            stdin: Some(StdinReplies::new()),
            out: StdoutBytes::new(),
            drawn: false,
        };
        screen
            .out
            .write(format!("\x1b[22;0t\x1b]2;{words}\x1b\\{words}\r\n").as_bytes())?;
        Ok(screen)
    }

    /// Draw `bytes` on a clear screen. The first time, what the shell shows goes up into the scrollback.
    fn draw(&mut self, rows: u16, bytes: &[u8]) -> io::Result<()> {
        let mut all = Vec::new();
        if !std::mem::replace(&mut self.drawn, true) {
            all.extend(format!("\x1b[{rows};1H").into_bytes());
            all.extend(std::iter::repeat_n(b'\n', usize::from(rows)));
        }
        all.extend(RESET);
        all.extend(b"\x1b[H\x1b[J");
        all.extend(bytes);
        self.out.write(&all)
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        let mut all = Vec::new();
        if self.drawn {
            all.extend(RESET);
            all.extend(b"\x1b[999;1H\r\n");
        }
        all.extend(b"\x1b]2;\x1b\\\x1b[23;0t");
        // A terminal that is gone has nothing to restore.
        let _ = self.out.write(&all);
        // Before raw mode ends: it restores the modes raw mode had.
        let _ = self.stdin.take();
        let _ = crossterm::terminal::disable_raw_mode();
    }
}

/// What the thread that reads the terminal says.
enum Typed {
    Bytes(Vec<u8>),
    Resized,
}

/// Read the terminal for as long as it is there.
fn read_keys(key: LeaveKey, to: &mpsc::Sender<Typed>, leave: &Notify) {
    let mut stdin = StdinReplies::new();
    let mut finder = Finder::new(key);
    let mut buf = [0u8; 4096];
    loop {
        let limit = finder.holds().then_some(HOLD);
        let (bytes, left) = match stdin.wait(&mut buf, limit) {
            Ok(Woke::Bytes(n)) => {
                let seen = finder.feed(&buf[..n]);
                (seen.pass, seen.leave)
            }
            Ok(Woke::Quiet) => (finder.flush(), false),
            Ok(Woke::Resized) => {
                if to.blocking_send(Typed::Resized).is_err() {
                    return;
                }
                continue;
            }
            Ok(Woke::End) | Err(_) => return,
        };
        if !bytes.is_empty() && to.blocking_send(Typed::Bytes(bytes)).is_err() {
            return;
        }
        if left {
            leave.notify_one();
        }
    }
}

/// How it ended.
enum Ending {
    Left,
    /// The program ended.
    Ended(i64),
    /// The node does not hold it any more, in its words.
    Gone(String),
    Lost(String),
    /// The person's terminal went.
    Closed,
}

fn show(
    runtime: &tokio::runtime::Runtime,
    mut line: Line,
    place: &Place,
    row: &Row,
    key: LeaveKey,
) -> ! {
    let name = if row.name.is_empty() {
        &row.id
    } else {
        &row.name
    };
    crate::logging::divert();
    let mut screen =
        Screen::take(&format!("{name} · {key} leaves it running")).unwrap_or_else(|e| {
            fail(
                Exit::Kernel,
                format!("this terminal does not take raw input ({e}): try another terminal"),
            )
        });
    let ending = runtime.block_on(async {
        let (to, mut typed) = mpsc::channel(READS);
        let leave = Arc::new(Notify::new());
        let pressed = Arc::clone(&leave);
        std::thread::spawn(move || read_keys(key, &to, &pressed));
        let mut follow = Follow {
            live: Live::new(
                &row.id,
                window().unwrap_or(TerminalSize { cols: 80, rows: 24 }),
            ),
            queue: VecDeque::new(),
            ack: None,
            attach: String::new(),
            owed: 0,
            heard: Instant::now(),
        };
        let ending = match hint(&mut typed, &leave).await {
            Some(ending) => ending,
            None => {
                follow
                    .run(&mut line, &mut screen, &mut typed, &leave, name, key)
                    .await
            }
        };
        if matches!(ending, Ending::Left | Ending::Closed) {
            follow.goodbye(&mut line, &mut typed).await;
        }
        let end = Instant::now() + DRAIN;
        while let Ok(Some(_)) = tokio::time::timeout_at(end, typed.recv()).await {}
        ending
    });
    drop(screen);
    match ending {
        Ending::Left => {
            eprintln!("left {name}: it goes on running");
            let back = style::command(&place.attach(&row.open));
            eprintln!("  {}  {back}", style::quiet("back to it"));
            Exit::Ok.exit()
        }
        Ending::Ended(code) => {
            eprintln!("{name} ended with code {code}");
            Exit::Ok.exit()
        }
        Ending::Closed => Exit::Ok.exit(),
        Ending::Gone(why) => fail_with(
            Exit::Kernel,
            &Report::failure(format!("{name} is not there any more: {why}")).step(
                "what runs there",
                match place {
                    Place::Here => "orrery attach --list".to_owned(),
                    Place::Relay(m) | Place::Ssh { name: m, .. } => {
                        format!("orrery attach --list {m}/")
                    }
                    Place::Url(url) => format!("orrery attach --list \"{url}\""),
                },
            ),
        ),
        Ending::Lost(why) => {
            let (what, how) = place.check();
            fail_with(
                Exit::Kernel,
                &Report::failure(format!(
                    "lost the node {} while {name} was open: {why}",
                    place.named()
                ))
                .step(what, how)
                .step("back to it", place.attach(&row.open))
                .note("the session goes on as long as its node does"),
            )
        }
    }
}

/// The first line stays a second, or until a key, which is not sent: the session it would answer is not seen yet.
async fn hint(typed: &mut mpsc::Receiver<Typed>, leave: &Notify) -> Option<Ending> {
    let until = Instant::now() + HINT;
    loop {
        tokio::select! {
            biased;
            () = leave.notified() => return Some(Ending::Left),
            read = typed.recv() => match read {
                None => return Some(Ending::Closed),
                Some(Typed::Bytes(data)) if has_key(&data) => return None,
                Some(_) => {}
            },
            () = tokio::time::sleep_until(until) => return None,
        }
    }
}

/// The session, and what waits to be sent for it.
struct Follow {
    live: Live,
    queue: VecDeque<String>,
    /// The last chunk taken: one acknowledgement covers all before it.
    ack: Option<(u64, u64)>,
    /// The id of the last attach.
    attach: String,
    /// Requests not answered yet.
    owed: usize,
    /// When the node last said something, or came to owe an answer.
    heard: Instant,
}

impl Follow {
    fn send(&mut self, line: &mut Line, mut request: Value) {
        let id = line.id();
        request["id"] = id.as_str().into();
        if request["t"] == "terminal.attach" {
            self.attach = id;
        }
        self.queue.push_back(request.to_string());
        if self.owed == 0 {
            self.heard = Instant::now();
        }
        self.owed += 1;
    }

    fn next(&mut self) -> Option<String> {
        self.queue.pop_front().or_else(|| {
            let (sub, seq) = self.ack.take()?;
            Some(json!({ "t": "terminal.ack", "sub": sub, "seq": seq }).to_string())
        })
    }

    async fn run(
        &mut self,
        line: &mut Line,
        screen: &mut Screen,
        typed: &mut mpsc::Receiver<Typed>,
        leave: &Notify,
        name: &str,
        key: LeaveKey,
    ) -> Ending {
        let mut quit = std::pin::pin!(crate::cmd::interactive::quit_signal(false));
        if let Some(size) = window() {
            self.live.ours = size;
        }
        let first = self.live.attach();
        let mut todo = vec![first];
        loop {
            for step in todo.drain(..) {
                let rows = self.live.ours.rows;
                let drawn = match step {
                    Do::Draw(bytes) => screen.draw(rows, &bytes),
                    Do::Write(bytes) => screen.out.write(&bytes),
                    Do::Pause(theirs) => {
                        let text = notice(name, theirs, key, self.live.ours.cols);
                        screen.draw(rows, text.as_bytes())
                    }
                    Do::Ack { sub, seq } => {
                        self.ack = Some((sub, seq));
                        Ok(())
                    }
                    Do::Send(request) => {
                        self.send(line, request);
                        Ok(())
                    }
                    Do::End(code) => return Ending::Ended(code),
                };
                if drawn.is_err() {
                    return Ending::Closed;
                }
            }
            todo = tokio::select! {
                biased;
                () = leave.notified() => return Ending::Left,
                room = line.out.reserve(), if !self.queue.is_empty() || self.ack.is_some() => {
                    let Ok(room) = room else {
                        return Ending::Lost(line.lost());
                    };
                    if let Some(text) = self.next() {
                        room.send(text);
                    }
                    Vec::new()
                }
                read = typed.recv(), if self.queue.len() < READS => match read {
                    None => return Ending::Closed,
                    Some(Typed::Bytes(data)) => self.live.typed(&data),
                    Some(Typed::Resized) => {
                        window().map_or_else(Vec::new, |size| self.live.resized(size))
                    }
                },
                got = line.inbox.recv() => {
                    self.heard = Instant::now();
                    match got {
                        None => return Ending::Lost(line.lost()),
                        Some(Incoming::Frame { sub, frame }) => self.live.frame(sub, frame),
                        Some(Incoming::Reply { id, answer }) => {
                            self.owed = self.owed.saturating_sub(1);
                            match answer {
                                _ if id != self.attach => Vec::new(),
                                Err(why) => return Ending::Gone(why),
                                Ok(reply) => match serde_json::from_value(reply) {
                                    Ok(reply) => self.live.attached(&reply),
                                    Err(e) => return Ending::Gone(format!(
                                        "its node answers what this orrery does not read ({e}); update both"
                                    )),
                                },
                            }
                        }
                    }
                }
                () = &mut quit => return Ending::Closed,
                () = tokio::time::sleep_until(self.heard + SILENCE), if self.owed > 0 => {
                    return Ending::Lost(format!("no answer for {} s", SILENCE.as_secs()));
                }
            };
        }
    }

    /// Send what was typed before the leave key, and say that this client leaves, so the app's window has its size
    /// back at once.
    async fn goodbye(&mut self, line: &mut Line, typed: &mut mpsc::Receiver<Typed>) {
        if self.live.sub == 0 {
            return;
        }
        while let Ok(Typed::Bytes(data)) = typed.try_recv() {
            if self.live.stage == Stage::Drawn {
                for step in self.live.typed(&data) {
                    if let Do::Send(request) = step {
                        self.send(line, request);
                    }
                }
            }
        }
        self.send(
            line,
            json!({ "t": "terminal.detach", "sub": self.live.sub }),
        );
        let told = async {
            while let Some(text) = self.queue.pop_front() {
                if line.out.send(text).await.is_err() {
                    return;
                }
            }
            // Every request is answered, in order: the last answer is the detach's.
            while self.owed > 0 {
                match line.inbox.recv().await {
                    None => return,
                    Some(Incoming::Reply { .. }) => self.owed -= 1,
                    Some(Incoming::Frame { .. }) => {}
                }
            }
        };
        let _ = tokio::time::timeout(GOODBYE, told).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OURS: TerminalSize = TerminalSize { cols: 80, rows: 24 };
    const THEIRS: TerminalSize = TerminalSize {
        cols: 160,
        rows: 48,
    };

    fn reply(sub: u64, size: TerminalSize) -> AttachReply {
        AttachReply {
            terminal: "t-01".into(),
            sub,
            seq: 1,
            state: TerminalState::Running,
            ask: None,
            size,
            snapshot: B64.encode(b"\x1bcscreen"),
        }
    }

    fn output(seq: u64) -> TerminalFrame {
        TerminalFrame::Output {
            terminal: "t-01".into(),
            seq,
            data: B64.encode(b"hi"),
        }
    }

    fn size(s: TerminalSize) -> TerminalFrame {
        TerminalFrame::Size {
            terminal: "t-01".into(),
            sub: 0,
            cols: s.cols,
            rows: s.rows,
        }
    }

    /// The requests in `todo`, by what they ask.
    fn sent(todo: &[Do]) -> Vec<&str> {
        todo.iter()
            .filter_map(|d| match d {
                Do::Send(r) => r["t"].as_str(),
                _ => None,
            })
            .collect()
    }

    const TAKES: [&str; 3] = ["terminal.resize", "terminal.input", "terminal.attach"];

    #[test]
    fn a_size_taken_elsewhere_pauses_and_a_key_takes_it_back() {
        let mut live = Live::new("t-01", OURS);
        // The app has it at its size: ours is asked for, then the screen at ours.
        let took = live.attached(&reply(1, THEIRS));
        assert_eq!(sent(&took), TAKES);
        assert!(matches!(&took[1], Do::Send(r) if r["data"] == ""), "types nothing");
        // Nothing is typed at a screen that is not shown, and the replaced one is not drawn.
        assert_eq!(live.typed(b"y"), []);
        assert_eq!(live.frame(1, size(OURS)), []);
        assert_eq!(live.frame(1, output(2)), []);
        // A frame may come before the answer that names its subscription.
        assert_eq!(live.frame(2, output(3)), []);
        let drawn = live.attached(&reply(2, OURS));
        assert_eq!(drawn[0], Do::Draw(b"screen".to_vec()), "with no ESC c");
        assert!(drawn.contains(&Do::Write(b"hi".to_vec())));
        assert!(drawn.contains(&Do::Ack { sub: 2, seq: 3 }));
        assert_eq!(live.frame(1, output(4)), [], "an older subscription");
        assert!(matches!(&live.typed(b"y")[..], [Do::Send(r)] if r["data"] == B64.encode("y")));

        // Our own window moves twice: neither size is somebody else's.
        let (a, b) = (
            TerminalSize { cols: 90, rows: 24 },
            TerminalSize {
                cols: 100,
                rows: 30,
            },
        );
        assert_eq!(sent(&live.resized(a)), ["terminal.resize"]);
        assert_eq!(sent(&live.resized(b)), ["terminal.resize"]);
        assert_eq!(live.resized(b), [], "the same size again");
        assert_eq!(live.frame(2, size(a)), []);
        assert_eq!(live.frame(2, size(b)), []);

        // Somebody types in the app.
        assert_eq!(live.frame(2, size(THEIRS)), [Do::Pause(THEIRS)]);
        assert_eq!(
            live.frame(2, output(5)),
            [Do::Ack { sub: 2, seq: 5 }],
            "taken, not drawn"
        );
        assert_eq!(live.typed(b"\x1b[24;80R\x1b[I"), [], "no key");
        let back = live.typed(b"x");
        assert_eq!(sent(&back), TAKES);
        assert!(
            back.iter()
                .all(|d| !matches!(d, Do::Send(r) if r["data"] == B64.encode("x"))),
            "that key is not sent"
        );
        // They type again before it came: paused once more.
        assert_eq!(live.attached(&reply(3, THEIRS)), [Do::Pause(THEIRS)]);
        // They leave, and the node gives our size back.
        assert_eq!(sent(&live.frame(3, size(b))), TAKES);
        assert!(matches!(live.attached(&reply(4, b))[0], Do::Draw(_)));

        // Fallen behind: a new screen, or the notice when its size is not ours.
        let resync = |s: TerminalSize| TerminalFrame::Resync {
            terminal: "t-01".into(),
            sub: 4,
            seq: 9,
            size: s,
            snapshot: B64.encode(b"\x1bcagain\x1b[?47halt"),
        };
        assert_eq!(
            live.frame(4, resync(b)),
            [Do::Draw(b"again\x1b[?1049halt".to_vec())]
        );
        assert_eq!(live.frame(4, resync(THEIRS)), [Do::Pause(THEIRS)]);
        let exit = TerminalFrame::Exit {
            terminal: "t-01".into(),
            code: 1,
        };
        assert_eq!(live.frame(4, exit), [Do::End(1)]);
    }

    #[test]
    fn one_that_ended_draws_its_last_screen_at_any_size() {
        let mut live = Live::new("t-01", OURS);
        let mut last = reply(1, THEIRS);
        last.state = TerminalState::Exited;
        assert_eq!(live.attached(&last), [Do::Draw(b"screen".to_vec())]);
    }

    fn held() -> Vec<Row> {
        let terminal = |id: &str, name: &str, state: &str, command: &str, cwd: &str| json!({ "terminal": id, "name": name, "state": state, "command": command, "cwd": cwd });
        rows(
            &[
                terminal("t-01", "shop", "working", "claude", "C:/code/shop"),
                terminal("t-02", "api", "needs-you", "C:\\bin\\codex.cmd", "C:/code/api"),
                terminal("t-03", "web", "running", "pwsh", "C:/code/a/very/long/folder/that/goes/on/and/on/for/ever/and/ever/web"),
                terminal("t-04", "Web", "exited", "sh", "/srv"),
                terminal("t-05", "a/b", "running", "sh", "/srv"),
                terminal("t-06", "x\u{1b}[31m\ny", "running", "sh", "/srv"),
            ],
            &[
                json!({ "id": "01a0df68-aaaa-bbbb-cccc-0123456789ab", "state": "idle", "needs_you": false, "label": "C:/code/shop" }),
            ],
        )
    }

    #[test]
    fn a_name_finds_its_session_by_id_then_exactly_then_in_any_case() {
        let rows = held();
        let found = |name: &str| -> Vec<String> {
            named(&rows, name).iter().map(|r| r.id.clone()).collect()
        };
        assert_eq!(found("t-02"), ["t-02"]);
        assert_eq!(found("web"), ["t-03"]);
        assert_eq!(found("SHOP"), ["t-01"]);
        assert_eq!(found("WEB"), ["t-03", "t-04"]);
        assert!(found("nope").is_empty());
        assert!(
            found("01a0df68-aaaa-bbbb-cccc-0123456789ab").is_empty(),
            "Orrery's own"
        );
        let opens: Vec<&str> = rows.iter().map(|r| r.open.as_str()).collect();
        assert_eq!(opens[..6], ["shop", "api", "t-03", "t-04", "t-05", "t-06"]);
    }

    #[test]
    fn the_list_fits_80_and_40_columns_without_colour() {
        let rows = held();
        let key = LeaveKey::default();
        let wide = table(&rows, &Place::Here, key, Some(80));
        let narrow = table(&rows, &Place::Here, key, Some(40));
        for (text, cols) in [(&wide, 80), (&narrow, 40)] {
            assert!(!text.contains('\x1b'), "{text}");
            for line in text.lines() {
                assert!(line.chars().count() <= cols, "{cols}: {line:?}\n{text}");
            }
            for said in ["shop", "needs you", "01a0df68-aaaa-bbbb-cccc-0123456789ab"] {
                assert!(text.contains(said), "{said}\n{text}");
            }
        }
        assert!(
            wide.lines().next().unwrap().ends_with("claude  C:/code/shop"),
            "{wide}"
        );
        assert!(wide.contains("codex") && !wide.contains("codex.cmd"), "{wide}");
        assert!(wide.contains("…") && wide.contains("/ever/web"), "{wide}");
        assert!(wide.contains("web (t-03)") && wide.contains("x[31m y (t-06)"), "{wide}");
        assert!(
            wide.ends_with(
                "\n\nopen one  orrery attach shop      Ctrl+Q leaves it running\n"
            ),
            "{wide}"
        );
        assert!(
            !narrow.contains("claude") && !narrow.contains("C:/code"),
            "{narrow}"
        );
        assert!(
            narrow.ends_with("\n\nopen one  orrery attach shop\nCtrl+Q leaves it running\n"),
            "{narrow}"
        );
        let piped = table(&rows, &Place::Here, key, None);
        assert!(piped.contains("C:/code/a/very/long"), "{piped}");
    }

    #[test]
    fn the_notice_fits_and_says_both_keys() {
        let said = notice("shop", THEIRS, LeaveKey::default(), 80);
        assert_eq!(
            said,
            "shop is in use in another window (160x48).\r\nPress a key to bring it here. Ctrl+Q leaves."
        );
        let narrow = notice("shop", THEIRS, LeaveKey::default(), 40);
        assert!(narrow.split("\r\n").all(|l| l.len() <= 40), "{narrow:?}");
        assert_eq!(narrow.replace("\r\n", " "), said.replace("\r\n", " "));
    }

    #[test]
    fn a_url_names_its_session_and_never_shows_its_token() {
        assert_eq!(
            without_session("ws://h:1/ws?session=shop&a=b"),
            ("ws://h:1/ws?a=b".into(), Some("shop".into()))
        );
        assert_eq!(without_session("ws://h:1/ws"), ("ws://h:1/ws".into(), None));
        let url = shown("http://secret@h:1?session=shop");
        assert_eq!(url, "http://h:1");
        assert_eq!(
            Place::Url(url).attach("my shop"),
            "orrery attach \"http://h:1?session=my shop\""
        );
        let there = Place::Relay("box".into());
        assert_eq!(there.attach("shop"), "orrery attach box/shop");
    }
}
