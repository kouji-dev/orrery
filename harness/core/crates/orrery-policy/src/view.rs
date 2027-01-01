//! A view's machine call against its extension's `[requires]` (harness
//! decision 0143 §3): `spawn` for `exec`, `read` for read, list and watch,
//! `write` for write, `net` for a JSON surface's fetch (decision 0155).
//! Anything undeclared is refused with the fix, and the caller runs nothing.
//!
//! A call may come from a view (`[surface.<id>] entry`) or from a JSON
//! surface (`[surface.<id>] path`), whose feeds the app runs through the node.
//!
//! # What a `[requires]` entry matches
//!
//! - `spawn = ["git"]`: the program as the call names it (a trailing `.exe`
//!   ignored), or the whole command line (`"git status *"`). A path to a
//!   program matches only an entry naming that path.
//! - `read = ["workspace"]` (or `"$WORKSPACE"`): any path inside a folder the
//!   node knows as a workspace (a terminal's or a session's folder);
//!   `"$WORKSPACE/src/**"`: a glob over the path inside one. Any other entry is
//!   a glob over the absolute path, or over the path inside a workspace.
//! - `read = ["processes"]`: `processes()`, checked by [`check_processes`];
//!   never a path.
//! - `ui = ["links"]`: `openUrl(url)`, checked by [`check_links`] and, with
//!   the scheme, [`check_open_url`].
//! - `ui = ["run:<name>"]`: `run(name, args)` of another extension's command,
//!   checked by [`check_run`].
//! - `true`: everything; `false` or absent: nothing.
//!
//! A path naming `..` is refused outright: it is checked as written.
//!
//! A `call` (decision 0151) needs no `[requires]`: it reaches the
//! extension's own process, which holds its own grants. It is refused when
//! the extension has no process, or does not list the method in
//! `[provides] calls`.

use std::path::{Component, Path, PathBuf};

use orrery_ext_api::action::{ActionDescriptor, misfit, shape};
use orrery_ext_api::{ExtensionManifest, Requirement, manifest::scope_matches};
use orrery_proto::Aspect;
use orrery_proto::view::Refused;

/// The `read` and `write` entry that means the folders agents work in.
pub const WORKSPACE: &str = "workspace";

/// The same folders as a prefix, as other `[requires]` write them:
/// `"$WORKSPACE/**"`, `"$WORKSPACE/.ci/**"`.
pub const WORKSPACE_VAR: &str = "$WORKSPACE";

/// The `read` entry that lets a view call `processes()` (decision 0160 §9): the
/// list of Orrery's processes, which names every command an agent runs. It is
/// no path: it never grants a file read, even of a file named `processes`.
pub const PROCESSES: &str = "processes";

/// How install and consent say [`PROCESSES`].
pub const PROCESSES_SENTENCE: &str = "read the list of Orrery's processes";

/// Whether `manifest`'s views may call `processes()`: `[requires] read` holds
/// `"processes"` (or is `true`, which grants every read).
///
/// # Errors
///
/// [`Refused`], with the line to add.
pub fn check_processes(manifest: &ExtensionManifest) -> Result<(), Refused> {
    if granted(manifest, Aspect::Read, |entry| entry == PROCESSES) {
        return Ok(());
    }
    let ext = manifest.name.as_str();
    let lists = match manifest.requires.get(&Aspect::Read) {
        Some(Requirement::Scoped(entries)) if !entries.is_empty() => {
            format!("its [requires] read lists {} only", entries.join(", "))
        }
        _ => "it asks for no [requires] read".to_owned(),
    };
    Err(Refused::new(
        format!("`{ext}` may not {PROCESSES_SENTENCE}: {lists}"),
        format!(
            "add read = [\"{PROCESSES}\"] under [requires] in its orrery.toml (or \"{PROCESSES}\" to the read list it has)"
        ),
    ))
}

/// The `ui` entry that lets a view call `openUrl(url)`: an `http`, `https` or
/// `mailto` link, opened by the person's browser or mail app.
pub const LINKS: &str = "links";

/// How install and consent say [`LINKS`].
pub const LINKS_SENTENCE: &str = "open web and mail links in your browser or mail app";

/// Whether `manifest`'s views may call `openUrl(url)`: `[requires] ui` holds
/// `"links"` (or is `true`). The scheme is [`check_open_url`]'s to check, not this.
///
/// # Errors
///
/// [`Refused`], with the line to add.
pub fn check_links(manifest: &ExtensionManifest) -> Result<(), Refused> {
    if granted(manifest, Aspect::Ui, |entry| entry == LINKS) {
        return Ok(());
    }
    let ext = manifest.name.as_str();
    let lists = match manifest.requires.get(&Aspect::Ui) {
        Some(Requirement::Scoped(entries)) if !entries.is_empty() => {
            format!("its [requires] ui lists {} only", entries.join(", "))
        }
        _ => "it asks for no [requires] ui".to_owned(),
    };
    Err(Refused::new(
        format!("`{ext}` may not {LINKS_SENTENCE}: {lists}"),
        format!(
            "add ui = [\"{LINKS}\"] under [requires] in its orrery.toml (or \"{LINKS}\" to the ui list it has)"
        ),
    ))
}

/// The `ui` entry's prefix that lets a view `run(name, args)` a command another
/// extension's view declared: `ui = ["run:review.comment"]`.
pub const RUN_PREFIX: &str = "run:";

/// How install and consent say `ui = ["run:<name>"]`.
#[must_use]
pub fn run_sentence(name: &str) -> String {
    // Its name alone does not say that files change: Files writes what the caller gives it.
    if name == "files.write" {
        return "write files in the folders of your sessions (run files.write, a command of Files)"
            .to_owned();
    }
    format!("run {name}, a command of another extension")
}

/// Whether `manifest`'s views may `run(name, …)`, a command another extension's
/// view declared: `[requires] ui` holds `"run:<name>"` (or is `true`). The
/// caller's own commands, the app's and `open-file` need nothing: the host asks
/// this only for another extension's command.
///
/// # Errors
///
/// [`Refused`], with the line to add.
pub fn check_run(manifest: &ExtensionManifest, name: &str) -> Result<(), Refused> {
    let entry = format!("{RUN_PREFIX}{name}");
    if granted(manifest, Aspect::Ui, |e| e == entry) {
        return Ok(());
    }
    let ext = manifest.name.as_str();
    let lists = match manifest.requires.get(&Aspect::Ui) {
        Some(Requirement::Scoped(entries)) if !entries.is_empty() => {
            format!("its [requires] ui lists {} only", entries.join(", "))
        }
        _ => "it asks for no [requires] ui".to_owned(),
    };
    Err(Refused::new(
        format!("`{ext}` may not {}: {lists}", run_sentence(name)),
        format!(
            "add ui = [\"{entry}\"] under [requires] in its orrery.toml (or \"{entry}\" to the ui list it has)"
        ),
    ))
}

/// Whether a view of `caller` running `name` reaches another extension's command (`commands`, as views declared
/// them: `{ ext, name }`), so its manifest must say `ui = ["run:<name>"]` ([`check_run`]). Its own extension's
/// commands, the app's (nobody declared them) and `open-file` stay free.
#[must_use]
pub fn run_needs_consent(commands: &[serde_json::Value], caller: &str, name: &str) -> bool {
    let by = |c: &&serde_json::Value| c["name"] == name;
    name != "open-file"
        && !commands.iter().filter(by).any(|c| c["ext"] == caller)
        && commands.iter().any(|c| by(&c))
}

/// A view's `openUrl(url)`: refused unless its extension declares `[requires] ui = ["links"]` ([`check_links`]) and
/// `url` is an `http`, `https` or `mailto` address. Any other scheme (`file:`, another app's) would hand the view a
/// way past `[requires] read` and `spawn`.
///
/// # Errors
///
/// [`Refused`], with the fix.
pub fn check_open_url(manifest: &ExtensionManifest, url: &str) -> Result<(), Refused> {
    check_links(manifest)?;
    let lower = url.to_ascii_lowercase();
    let web = ["http://", "https://"].iter().any(|p| {
        lower
            .strip_prefix(p)
            .is_some_and(|host| !host.is_empty() && !host.starts_with('/'))
    });
    let mail = lower
        .strip_prefix("mailto:")
        .is_some_and(|to| !to.is_empty());
    if (web || mail) && !url.chars().any(char::is_control) {
        return Ok(());
    }
    let shown: String = url.chars().filter(|c| !c.is_control()).take(80).collect();
    Err(Refused::new(
        format!(
            "`{}` may not open `{shown}`: only http, https and mailto links open",
            manifest.name.as_str()
        ),
        "pass an address that starts with https://, http:// or mailto:",
    ))
}

/// The `tabs` op's asks (harness decision 0184).
pub const TABS_ASKS: [&str; 10] = [
    "openPane",
    "openFolder",
    "openItem",
    "closePane",
    "focusPane",
    "movePane",
    "closeItem",
    "showItem",
    "setPane",
    "updateItem",
];

/// Whether the view `key` of `ext` (its `manifest`) may make the `tabs` call `ask` with `args`: a new pane only of a
/// kind it declares (`args.kind`); a folder only of its own `[app.folder]` pane, which installing it approved (decisions
/// 0194, 0215); any other only on a pane of its own kinds (`args.pane`, looked up in `desk.panes`);
/// `setPane` and `updateItem` only on its own copy.
///
/// # Errors
///
/// [`Refused`], each with the fix.
pub fn check_tabs(
    manifest: &ExtensionManifest,
    ext: &str,
    key: &str,
    ask: &str,
    args: &serde_json::Value,
    desk: &serde_json::Value,
) -> Result<(), Refused> {
    use serde_json::Value;
    if !TABS_ASKS.contains(&ask) {
        return Err(Refused::new(
            format!("`{ask}` is not a tabs call"),
            format!("use one of: {}", TABS_ASKS.join(", ")),
        ));
    }
    let declared: Vec<String> = manifest
        .panes
        .iter()
        .map(|p| format!("{ext}:{}", p.id))
        .collect();
    let fix_kinds = || {
        if declared.is_empty() {
            format!("declare a [pane.<id>] in {ext}'s orrery.toml, then open it as `{ext}:<id>`")
        } else {
            format!("use a kind {ext} declares: {}", declared.join(", "))
        }
    };
    if ask == "openFolder" {
        let Some(own) = &manifest.app_folder else {
            return Err(Refused::new(
                format!("`{ext}` has no folder of its own"),
                format!(
                    "add [app.folder] with the id of the pane that fills it (pane = \"<id>\") to {ext}'s orrery.toml"
                ),
            ));
        };
        let own = format!("{ext}:{}", own.pane);
        if args["kind"] != own {
            return Err(Refused::new(
                format!("`{ext}` may not make a folder for {}", args["kind"]),
                format!("pass the kind its [app.folder] names: \"{own}\""),
            ));
        }
        if let Some(key) = ["title", "state"]
            .into_iter()
            .find(|k| !matches!(args[*k], Value::Null | Value::String(_)))
        {
            return Err(Refused::new(
                format!("openFolder's `{key}` is not text"),
                format!("pass `{key}` as a string, or leave it out"),
            ));
        }
        return Ok(());
    }
    if matches!(ask, "openPane" | "openItem") {
        let kind = args["kind"].as_str().unwrap_or_default();
        if !declared.iter().any(|d| d == kind) {
            return Err(Refused::new(
                format!("`{ext}` declares no pane kind `{kind}`"),
                fix_kinds(),
            ));
        }
        return Ok(());
    }
    let pane = match &args["pane"] {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    };
    let found = desk["panes"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|p| match &p["id"] {
            Value::String(s) => *s == pane,
            other => *other == pane,
        });
    let Some(found) = found else {
        return Err(Refused::new(
            format!("no open pane `{pane}`"),
            "pass the id of an open pane of yours (`pane()` names your own)",
        ));
    };
    let kind = found["kind"].as_str().unwrap_or_default();
    if kind.split_once(':').map(|(e, _)| e) != Some(ext) {
        return Err(Refused::new(
            format!("pane `{pane}` is `{kind}`, not one of `{ext}`'s"),
            fix_kinds(),
        ));
    }
    if matches!(ask, "setPane" | "updateItem") && !key.ends_with(&format!("@{pane}")) {
        return Err(Refused::new(
            format!("`{ask}` changes only the caller's own pane, and `{key}` is not pane `{pane}`"),
            format!("call {ask} from pane `{pane}`'s own view"),
        ));
    }
    Ok(())
}

/// The longest `failed` text a pane's state takes, in characters: its tooltip, one sentence.
pub const STATUS_TEXT_MAX: usize = 200;

/// The longest label a notice's action takes, in characters: a word or two on the footer's button.
pub const NOTICE_LABEL_MAX: usize = 24;

/// A pane button's state as its view sets it (`desk.self.status`): one at a time.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PaneStatus {
    /// A number after the title; 0 shows nothing.
    Count(u64),
    /// A read runs: the shell draws a ring after 300 ms.
    Loading,
    /// The last read failed: why, the tooltip.
    Failed(String),
}

impl PaneStatus {
    /// As the shell takes it: `{ count }`, `{ loading: true }` or `{ failed }`.
    #[must_use]
    pub fn wire(&self) -> serde_json::Value {
        match self {
            Self::Count(n) => serde_json::json!({ "count": n }),
            Self::Loading => serde_json::json!({ "loading": true }),
            Self::Failed(why) => serde_json::json!({ "failed": why }),
        }
    }
}

/// Reads a view's `status(value)` by type: `null` (none), `{ count: n }` (a whole number, 0 or more),
/// `{ loading: true }` or `{ failed: "why" }` (text, 1 to [`STATUS_TEXT_MAX`] characters), each alone. Anything
/// else is refused and nothing changes.
///
/// # Errors
///
/// [`Refused`], naming what it takes.
pub fn check_pane_status(value: &serde_json::Value) -> Result<Option<PaneStatus>, Refused> {
    use serde_json::Value;
    let takes = || "pass null, { count: n } (a whole number, 0 or more), { loading: true } or { failed: \"why\" }";
    let refuse = |why: String| Err(Refused::new(why, takes()));
    let fields = match value {
        Value::Null => return Ok(None),
        Value::Object(o) if o.len() == 1 => o,
        Value::Object(o) => return refuse(format!("status takes one field, and got {}", o.len())),
        other => return refuse(format!("status takes an object or null, not `{other}`")),
    };
    let (name, v) = fields.iter().next().expect("one field");
    match (name.as_str(), v) {
        ("count", Value::Number(n)) => match n.as_u64() {
            Some(n) => Ok(Some(PaneStatus::Count(n))),
            None => refuse(format!("count is a whole number, 0 or more, not {n}")),
        },
        ("loading", Value::Bool(true)) => Ok(Some(PaneStatus::Loading)),
        ("failed", Value::String(s)) => {
            let s = s.trim();
            let n = s.chars().count();
            if n == 0 || n > STATUS_TEXT_MAX {
                return refuse(format!(
                    "failed is 1 to {STATUS_TEXT_MAX} characters, and got {n}"
                ));
            }
            Ok(Some(PaneStatus::Failed(s.to_owned())))
        }
        ("loading", _) => refuse(
            "loading is only `true`: when the read ends, set a count, a failure or null".to_owned(),
        ),
        (name, v) => refuse(format!("status has no `{name}` of `{v}`")),
    }
}

/// The label of a notice's `action` (`notify(text, { action })`), read by type: `Ok(None)` without one; `Ok(Some)`
/// for a label of 1 to [`NOTICE_LABEL_MAX`] characters with the view's own `id` for it (text, at most 32
/// characters). The notice is shown either way: a bad action is dropped, never its text.
///
/// # Errors
///
/// Why the action was dropped, for the log.
pub fn check_notice_action(action: &serde_json::Value) -> Result<Option<(String, String)>, String> {
    use serde_json::Value;
    let o = match action {
        Value::Null => return Ok(None),
        Value::Object(o) => o,
        other => return Err(format!("a notice's action is an object, not `{other}`")),
    };
    let Some(label) = o.get("label").and_then(Value::as_str).map(str::trim) else {
        return Err("a notice's action needs its `label`, as text".to_owned());
    };
    let n = label.chars().count();
    if n == 0 || n > NOTICE_LABEL_MAX {
        return Err(format!(
            "a notice's action label is 1 to {NOTICE_LABEL_MAX} characters, and `{label}` has {n}"
        ));
    }
    match o.get("id").and_then(Value::as_str) {
        Some(id) if !id.is_empty() && id.len() <= 32 => Ok(Some((label.to_owned(), id.to_owned()))),
        _ => Err(
            "a notice's action has no id from its view: notify it through @getorrery/app"
                .to_owned(),
        ),
    }
}

/// Whether `input` fits the described action `action` (decision 0186 §3): every field it needs, of its type, and
/// none it does not name. Checked by the app before the handler runs.
///
/// # Errors
///
/// [`Refused`], naming the field, what it wants and the action's whole input.
pub fn check_action_input(
    action: &ActionDescriptor,
    input: &serde_json::Value,
) -> Result<(), Refused> {
    let Some((field, wants)) = misfit(&action.input, input) else {
        return Ok(());
    };
    let id = &action.id;
    let why = if field.is_empty() {
        format!("`{id}` takes {wants}")
    } else {
        format!("`{id}`: its input `{field}` wants {wants}")
    };
    Err(Refused::new(
        why,
        format!(
            "pass the input as `{id}` describes it: {}",
            shape(&action.input)
        ),
    ))
}

/// Whether a handler's `result` fits `returns` of `action` (decision 0186 §4), when it says one. Not a refusal: the
/// handler ran; a misfit is its author's bug, said as an error naming the field.
///
/// # Errors
///
/// What does not fit, and what `returns` says.
pub fn check_action_result(
    action: &ActionDescriptor,
    result: &serde_json::Value,
) -> Result<(), String> {
    let Some(returns) = &action.returns else {
        return Ok(());
    };
    match misfit(returns, result) {
        None => Ok(()),
        Some((field, wants)) => Err(format!(
            "`{}` answered a result that does not fit its `returns`: `{field}` wants {wants}; it returns {}",
            action.id,
            shape(returns)
        )),
    }
}

/// What a call does, as policy sees it.
#[derive(Clone, Copy, Debug)]
pub enum ViewAccess<'a> {
    /// Run `cmd` with `args`.
    Spawn {
        /// The program.
        cmd: &'a str,
        /// Its arguments.
        args: &'a [String],
    },
    /// Read, list or watch this absolute path.
    Read(&'a Path),
    /// Write this absolute path.
    Write(&'a Path),
    /// Call `method` on the extension's own process.
    Call {
        /// One of its `[provides] calls`, or refused.
        method: &'a str,
    },
    /// GET `url` (a JSON surface's `http` feed): `[requires] net`.
    Net {
        /// The URL as it will be fetched.
        url: &'a str,
    },
}

/// One view call, as [`check_view_call`] takes it.
#[derive(Clone, Copy, Debug)]
pub struct ViewCall<'a> {
    /// The surface it comes from.
    pub surface: &'a str,
    /// What it does.
    pub access: ViewAccess<'a>,
    /// The folders the node knows as workspaces: what `"workspace"` matches.
    pub workspaces: &'a [PathBuf],
}

/// Whether `manifest`'s extension may make `call`.
///
/// # Errors
///
/// [`Refused`], saying why and what to change in its `orrery.toml`.
pub fn check_view_call(manifest: &ExtensionManifest, call: &ViewCall<'_>) -> Result<(), Refused> {
    let ext = manifest.name.as_str();
    // A pane (decision 0184) calls as a view does, under its pane id.
    let pane = manifest.panes.iter().any(|p| p.id == call.surface);
    if !pane
        && !manifest.views.contains_key(call.surface)
        && !manifest.surfaces.contains_key(call.surface)
    {
        let have: Vec<&str> = manifest
            .views
            .keys()
            .chain(manifest.surfaces.keys())
            .map(String::as_str)
            .collect();
        return Err(Refused::new(
            format!("`{ext}` has no view `{}`", call.surface),
            if have.is_empty() {
                format!(
                    "declare [surface.{}] with an `entry` in its orrery.toml",
                    call.surface
                )
            } else {
                format!(
                    "declare [surface.{}] with an `entry` in its orrery.toml, or call from one of its views: {}",
                    call.surface,
                    have.join(", ")
                )
            },
        ));
    }
    check_access(manifest, call.access, call.workspaces)
}

/// [`check_view_call`] without the surface: whether `manifest`'s `[requires]`
/// allow `access` (what the node's broker asks when an extension's process,
/// serving a view's `call`, reads a file).
///
/// # Errors
///
/// [`Refused`], saying why and what to change in its `orrery.toml`.
pub fn check_access(
    manifest: &ExtensionManifest,
    access: ViewAccess<'_>,
    workspaces: &[PathBuf],
) -> Result<(), Refused> {
    let ext = manifest.name.as_str();
    let call = ViewCall {
        surface: "",
        access,
        workspaces,
    };
    let (aspect, what, allowed) = match call.access {
        ViewAccess::Call { method } => return check_call(manifest, method),
        ViewAccess::Net { url } => {
            let host = orrery_proto::mods::url_host(url).unwrap_or(url);
            (
                Aspect::Net,
                format!("fetch from `{host}`"),
                manifest.declares_net(url),
            )
        }
        ViewAccess::Spawn { cmd, args } => {
            let program = strip_exe(cmd);
            if let Some(flag) = git_refusal(program, args) {
                return Err(Refused::new(
                    format!(
                        "`{ext}` may not run `git` with `{flag}`: it makes git run another program, or read another repository or config"
                    ),
                    "drop the flag: pass the repository as `cwd`, and keep config in the repository; `-c` is allowed only for core.quotePath, merge.conflictStyle and core.editor=true",
                ));
            }
            let line = std::iter::once(program)
                .chain(args.iter().map(String::as_str))
                .collect::<Vec<_>>()
                .join(" ");
            let allowed = granted(manifest, Aspect::Spawn, |entry| {
                let entry = strip_exe(entry);
                entry.eq_ignore_ascii_case(program) || scope_matches(entry, &line)
            });
            (Aspect::Spawn, format!("run `{program}`"), allowed)
        }
        ViewAccess::Read(path) | ViewAccess::Write(path) => {
            let aspect = if matches!(call.access, ViewAccess::Read(_)) {
                Aspect::Read
            } else {
                Aspect::Write
            };
            let shown = slashed(path);
            if path.components().any(|c| c == Component::ParentDir) {
                return Err(Refused::new(
                    format!("`{ext}` may not {} `{shown}`: it names `..`", verb(aspect)),
                    "name the path without `..`",
                ));
            }
            if !path.is_absolute() {
                return Err(Refused::new(
                    format!(
                        "`{ext}` may not {} `{shown}`: it is not absolute",
                        verb(aspect)
                    ),
                    "name an absolute path, or pass `cwd` with a relative one",
                ));
            }
            // Orrery's folders (its config and the installed extensions, whose `orrery.toml` is what installing
            // approved, decision 0194) are never a view's to write (audit S2). A linked (`ext dev`) folder stays
            // writable: it is the author's own.
            // shortcut: checks the path as written (a symlink inside a workspace that points here is not seen);
            // upgrade to a canonical path if that shows.
            if aspect == Aspect::Write && guarded(path, orrery_home().as_deref()) {
                return Err(Refused::new(
                    format!(
                        "`{ext}` may not write `{shown}`: it is inside Orrery's own folder or an extensions folder, which no view may change"
                    ),
                    "change Orrery's settings and extensions with `orrery` itself (`orrery install`, `orrery ext dev`, `orrery config`), not from a view",
                ));
            }
            let inside: Vec<String> = call
                .workspaces
                .iter()
                .filter_map(|root| relative_to(path, root))
                .collect();
            let allowed = granted(manifest, aspect, |entry| {
                if entry == PROCESSES {
                    return false;
                }
                if entry == WORKSPACE || entry == WORKSPACE_VAR {
                    return !inside.is_empty();
                }
                if let Some(rest) = entry
                    .strip_prefix(WORKSPACE_VAR)
                    .and_then(|r| r.strip_prefix('/'))
                {
                    return inside.iter().any(|rel| scope_matches(rest, rel));
                }
                scope_matches(entry, &shown) || inside.iter().any(|rel| scope_matches(entry, rel))
            });
            (aspect, format!("{} `{shown}`", verb(aspect)), allowed)
        }
    };
    if allowed {
        return Ok(());
    }
    let key = aspect_key(aspect);
    let lists = match manifest.requires.get(&aspect) {
        Some(Requirement::Scoped(entries)) if !entries.is_empty() => {
            format!("its [requires] {key} lists {} only", entries.join(", "))
        }
        _ => format!("it asks for no [requires] {key}"),
    };
    let add = match call.access {
        ViewAccess::Spawn { cmd, .. } => format!("\"{}\"", strip_exe(cmd)),
        ViewAccess::Net { url } => {
            format!("\"{}\"", orrery_proto::mods::url_host(url).unwrap_or(url))
        }
        ViewAccess::Call { .. } | ViewAccess::Read(_) | ViewAccess::Write(_) => {
            format!("the path (or \"{WORKSPACE}\", the folders agents work in)")
        }
    };
    Err(Refused::new(
        format!("`{ext}` may not {what}: {lists}"),
        format!("add {add} to [requires] {key} in its orrery.toml"),
    ))
}

/// A `call`: the extension has a process, and lists `method`.
fn check_call(manifest: &ExtensionManifest, method: &str) -> Result<(), Refused> {
    use orrery_ext_api::RuntimeKind;
    let ext = manifest.name.as_str();
    if !matches!(
        manifest.runtime,
        RuntimeKind::Node | RuntimeKind::Python | RuntimeKind::Process
    ) {
        return Err(Refused::new(
            format!(
                "`{ext}` has no process to call `{method}` on: its runtime is `{}`",
                manifest.runtime
            ),
            "give it a process (runtime = \"process\" with a [process] table, or \"node\") that serves the method, or do the work in the view with exec and read",
        ));
    }
    if manifest.provides.calls.iter().any(|c| c == method) {
        return Ok(());
    }
    let lists = if manifest.provides.calls.is_empty() {
        "it lists no [provides] calls".to_owned()
    } else {
        format!(
            "its [provides] calls lists {} only",
            manifest.provides.calls.join(", ")
        )
    };
    Err(Refused::new(
        format!("`{ext}` does not serve `{method}` to its views: {lists}"),
        format!(
            "add \"{method}\" to [provides] calls in its orrery.toml, and serve it from its process"
        ),
    ))
}

/// Whether `[requires] <aspect>` grants what `matches` asks of an entry.
fn granted(manifest: &ExtensionManifest, aspect: Aspect, matches: impl Fn(&str) -> bool) -> bool {
    match manifest.requires.get(&aspect) {
        Some(Requirement::Unqualified(all)) => *all,
        Some(Requirement::Scoped(entries)) => entries.iter().any(|e| matches(e)),
        None => false,
    }
}

fn verb(aspect: Aspect) -> &'static str {
    if aspect == Aspect::Write {
        "write"
    } else {
        "read"
    }
}

fn aspect_key(aspect: Aspect) -> &'static str {
    match aspect {
        Aspect::Spawn => "spawn",
        Aspect::Write => "write",
        Aspect::Net => "net",
        _ => "read",
    }
}

/// Git options that run another program or point git at another repository or config: refused in a
/// view's `exec` whatever `[requires] spawn` says (audit S10). Global ones count before the subcommand only.
const GIT_GLOBAL_REFUSED: &[&str] = &[
    "-c",
    "--config-env",
    "--exec-path",
    "-C",
    "--git-dir",
    "--work-tree",
];
/// Refused wherever they stand: they name the program git runs on the other end.
const GIT_ANYWHERE_REFUSED: &[&str] = &["--upload-pack", "--receive-pack", "--exec"];
/// `git clone`'s own: `-u` runs a program, `-c`/`--config`/`--template` plant config and hooks.
const GIT_CLONE_REFUSED: &[&str] = &["-u", "-c", "--config", "--template"];
/// The global options that take the next argument as their value (the refused ones stop the scan first).
const GIT_GLOBAL_VALUED: &[&str] = &["--namespace", "--super-prefix", "--attr-source"];
/// `-c` values that run nothing: a key ending in `=` takes any value, else the whole pair must match.
const GIT_SAFE_CONFIG: &[&str] = &[
    "core.quotepath=",
    "merge.conflictstyle=",
    "core.editor=true",
];

/// The flag `program args` must not run with, when `program` is git.
fn git_refusal<'a>(program: &str, args: &'a [String]) -> Option<&'a str> {
    let name = program.rsplit(['/', '\\']).next().unwrap_or(program);
    if !name.eq_ignore_ascii_case("git") {
        return None;
    }
    // A long option is taken by any unambiguous prefix (`--upload-pa=x`).
    let is = |list: &[&str], arg: &str| {
        list.iter().any(|f| {
            *f == arg
                || (arg.len() > 2
                    && arg.starts_with("--")
                    && f.starts_with("--")
                    && f.starts_with(arg))
        })
    };
    let mut subcommand: Option<&str> = None;
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        let flag = arg.split_once('=').map_or(arg.as_str(), |(f, _)| f);
        if is(GIT_ANYWHERE_REFUSED, flag) {
            return Some(flag);
        }
        match subcommand {
            // Short ones may be stuck to their value or bundled (`-uX`, `-qc`).
            Some(sub)
                if sub.eq_ignore_ascii_case("clone")
                    && (is(GIT_CLONE_REFUSED, flag)
                        || (!arg.starts_with("--")
                            && arg.starts_with('-')
                            && arg[1..].contains(['u', 'c']))) =>
            {
                return Some(flag);
            }
            Some(_) => {}
            None if !arg.starts_with('-') => subcommand = Some(arg),
            None if flag == "-c" => {
                let pair = it
                    .next()
                    .map(|v| v.to_ascii_lowercase())
                    .unwrap_or_default();
                let safe = GIT_SAFE_CONFIG.iter().any(|s| {
                    if s.ends_with('=') {
                        pair.starts_with(s)
                    } else {
                        pair == *s
                    }
                });
                if !safe {
                    return Some(flag);
                }
            }
            None if is(GIT_GLOBAL_REFUSED, flag) => return Some(flag),
            None if GIT_GLOBAL_VALUED.contains(&flag) && !arg.contains('=') => {
                it.next();
            }
            None => {}
        }
    }
    None
}

/// Whether a view's `exec` may run in `cwd`: inside a folder the node knows as a workspace. No `cwd` runs
/// where the node runs.
///
/// # Errors
///
/// [`Refused`], with the fix.
pub fn check_exec_cwd(
    manifest: &ExtensionManifest,
    cwd: Option<&Path>,
    workspaces: &[PathBuf],
) -> Result<(), Refused> {
    let Some(cwd) = cwd else {
        return Ok(());
    };
    let ext = manifest.name.as_str();
    let shown = slashed(cwd);
    let inside = cwd.is_absolute()
        && !cwd.components().any(|c| c == Component::ParentDir)
        && workspaces
            .iter()
            .any(|root| relative_to(cwd, root).is_some());
    if inside {
        return Ok(());
    }
    Err(Refused::new(
        format!(
            "`{ext}` may not run a program in `{shown}`: it is not inside a folder an agent works in"
        ),
        "pass as `cwd` an absolute path inside the workspace, without `..`",
    ))
}

/// Orrery's home: `ORRERY_HOME` when set, else `~/.orrery` (as `orrery_config::layer::user_dir`, which
/// this crate cannot reach).
fn orrery_home() -> Option<PathBuf> {
    use orrery_platform::{Os, Paths as _};
    match std::env::var_os("ORRERY_HOME").filter(|d| !d.is_empty()) {
        Some(dir) => Some(PathBuf::from(dir)),
        None => Some(Os::home()?.join(".orrery")),
    }
}

/// Whether `path` is inside `home` or any `.orrery/extensions` folder. Case is folded everywhere: a
/// case-insensitive disk (macOS's default) opens `.Orrery` as `.orrery`.
fn guarded(path: &Path, home: Option<&Path>) -> bool {
    let p = path.to_string_lossy().replace('\\', "/").to_lowercase();
    let in_home = home.is_some_and(|h| {
        let h = h.to_string_lossy().replace('\\', "/").to_lowercase();
        let h = h.trim_end_matches('/');
        !h.is_empty() && (p == h || p.starts_with(&format!("{h}/")))
    });
    in_home || p.contains("/.orrery/extensions/") || p.ends_with("/.orrery/extensions")
}

fn strip_exe(cmd: &str) -> &str {
    let n = cmd.len();
    if n > 4 && cmd.is_char_boundary(n - 4) && cmd[n - 4..].eq_ignore_ascii_case(".exe") {
        &cmd[..n - 4]
    } else {
        cmd
    }
}

/// `path` with `/` separators, lower-cased on Windows, where case does not
/// tell two paths apart.
fn slashed(path: &Path) -> String {
    let s = path.to_string_lossy().replace('\\', "/");
    if cfg!(windows) { s.to_lowercase() } else { s }
}

/// `path` relative to `root`, when it is inside it (or is it).
fn relative_to(path: &Path, root: &Path) -> Option<String> {
    let (path, root) = (slashed(path), slashed(root));
    let root = root.trim_end_matches('/');
    if root.is_empty() {
        return None;
    }
    if path == root {
        return Some(String::new());
    }
    path.strip_prefix(root)?
        .strip_prefix('/')
        .map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pane_status_is_read_by_type_and_a_bad_one_refused() {
        use serde_json::json;
        assert_eq!(check_pane_status(&json!(null)), Ok(None));
        assert_eq!(
            check_pane_status(&json!({ "count": 3 })),
            Ok(Some(PaneStatus::Count(3)))
        );
        assert_eq!(
            check_pane_status(&json!({ "count": 0 })),
            Ok(Some(PaneStatus::Count(0)))
        );
        assert_eq!(
            check_pane_status(&json!({ "loading": true })),
            Ok(Some(PaneStatus::Loading))
        );
        assert_eq!(
            check_pane_status(&json!({ "failed": " git is gone " })),
            Ok(Some(PaneStatus::Failed("git is gone".into())))
        );
        for bad in [
            json!({ "count": -1 }),
            json!({ "count": 1.5 }),
            json!({ "count": "3" }),
            json!({ "loading": false }),
            json!({ "failed": "" }),
            json!({ "failed": "x".repeat(STATUS_TEXT_MAX + 1) }),
            json!({ "failed": 3 }),
            json!({ "count": 1, "loading": true }),
            json!({}),
            json!({ "colour": "red" }),
            json!(3),
            json!("<b>3</b>"),
        ] {
            assert!(check_pane_status(&bad).is_err(), "{bad} should be refused");
        }
        assert_eq!(
            PaneStatus::Failed("no".into()).wire(),
            json!({ "failed": "no" })
        );
    }

    #[test]
    fn a_notice_action_label_is_capped_and_a_bad_action_dropped() {
        use serde_json::json;
        assert_eq!(check_notice_action(&json!(null)), Ok(None));
        assert_eq!(
            check_notice_action(&json!({ "label": "Undo", "id": "1" })),
            Ok(Some(("Undo".into(), "1".into())))
        );
        let at_cap = "x".repeat(NOTICE_LABEL_MAX);
        assert!(check_notice_action(&json!({ "label": at_cap, "id": "1" })).is_ok());
        for bad in [
            json!({ "label": "x".repeat(NOTICE_LABEL_MAX + 1), "id": "1" }),
            json!({ "label": "", "id": "1" }),
            json!({ "label": 3, "id": "1" }),
            json!({ "label": "Undo" }),
            json!({ "label": "Undo", "id": "x".repeat(33) }),
            json!("Undo"),
        ] {
            assert!(
                check_notice_action(&bad).is_err(),
                "{bad} should be dropped"
            );
        }
    }

    fn manifest(requires: &str) -> ExtensionManifest {
        ExtensionManifest::from_toml_str(
            &format!(
                "[extension]\napi = \"orrery-ext/2\"\nid = \"changes\"\nversion = \"0.1.0\"\nruntime = \"none\"\n\n[surface.panel]\nentry = \"views/panel.tsx\"\n\n[requires]\n{requires}\n"
            ),
            "orrery.toml",
        )
        .expect("a manifest")
    }

    fn root() -> PathBuf {
        if cfg!(windows) {
            PathBuf::from("C:/p/shop")
        } else {
            PathBuf::from("/p/shop")
        }
    }

    fn spawn<'a>(cmd: &'a str, args: &'a [String], ws: &'a [PathBuf]) -> ViewCall<'a> {
        ViewCall {
            surface: "panel",
            access: ViewAccess::Spawn { cmd, args },
            workspaces: ws,
        }
    }

    #[test]
    fn a_declared_program_runs() {
        let m = manifest("spawn = [\"git\"]");
        let ws = [root()];
        let args = vec!["status".to_owned()];
        check_view_call(&m, &spawn("git", &args, &ws)).expect("git is declared");
        check_view_call(&m, &spawn("git.exe", &args, &ws)).expect(".exe is the same program");
    }

    #[test]
    fn an_undeclared_program_is_refused_with_the_fix() {
        let m = manifest("spawn = [\"git\"]");
        let ws = [root()];
        let why = check_view_call(&m, &spawn("gh", &[], &ws)).unwrap_err();
        assert_eq!(
            why.why,
            "`changes` may not run `gh`: its [requires] spawn lists git only"
        );
        assert_eq!(why.fix, "add \"gh\" to [requires] spawn in its orrery.toml");
        let none = manifest("read = [\"workspace\"]");
        let why = check_view_call(&none, &spawn("git", &[], &ws)).unwrap_err();
        assert!(why.why.contains("asks for no [requires] spawn"), "{why}");
        let path = check_view_call(&m, &spawn("/tmp/git", &[], &ws)).unwrap_err();
        assert!(
            path.why.contains("run `/tmp/git`"),
            "a path is not the name: {path}"
        );
    }

    #[test]
    fn workspace_reads_inside_the_workspaces_only() {
        let m = manifest("read = [\"workspace\"]");
        let ws = [root()];
        let inside = root().join("src/a.rs");
        fn read<'a>(p: &'a Path, ws: &'a [PathBuf]) -> ViewCall<'a> {
            ViewCall {
                surface: "panel",
                access: ViewAccess::Read(p),
                workspaces: ws,
            }
        }
        check_view_call(&m, &read(&inside, &ws)).expect("inside");
        check_view_call(&m, &read(&root(), &ws)).expect("the folder itself");
        let outside = root().parent().unwrap().join("other/secret");
        let why = check_view_call(&m, &read(&outside, &ws)).unwrap_err();
        assert!(why.why.contains("lists workspace only"), "{why}");
        assert!(why.fix.contains("[requires] read"), "{why}");
        let dotted = root().join("../other");
        let why = check_view_call(&m, &read(&dotted, &ws)).unwrap_err();
        assert_eq!(why.fix, "name the path without `..`");
        let write = ViewCall {
            surface: "panel",
            access: ViewAccess::Write(&inside),
            workspaces: &ws,
        };
        let why = check_view_call(&m, &write).unwrap_err();
        assert!(why.why.contains("asks for no [requires] write"), "{why}");
    }

    #[test]
    fn a_glob_matches_inside_a_workspace() {
        let m = manifest("write = [\"notes/**\"]");
        let ws = [root()];
        let note = root().join("notes/today.md");
        let call = ViewCall {
            surface: "panel",
            access: ViewAccess::Write(&note),
            workspaces: &ws,
        };
        check_view_call(&m, &call).expect("notes/** inside the workspace");
        let var = manifest("write = [\"$WORKSPACE/notes/**\"]");
        check_view_call(&var, &call).expect("$WORKSPACE/notes/**");
        let elsewhere = root().join("src/a.rs");
        let call = ViewCall {
            access: ViewAccess::Write(&elsewhere),
            ..call
        };
        assert!(check_view_call(&var, &call).is_err(), "outside notes/");
    }

    #[test]
    fn a_call_needs_a_process_and_a_declared_method() {
        let call = |m: &ExtensionManifest, method| {
            check_view_call(
                m,
                &ViewCall {
                    surface: "panel",
                    access: ViewAccess::Call { method },
                    workspaces: &[],
                },
            )
        };
        let none = manifest("");
        let why = call(&none, "summary").unwrap_err();
        assert!(why.why.contains("has no process"), "{why}");
        let with = |calls: &str| {
            ExtensionManifest::from_toml_str(
                &format!(
                    "api = \"orrery-ext/2\"
runtime = \"process\"
[extension]
id = \"review\"
version = \"0.1.0\"
[provides]
{calls}
[process]
command = \"./review\"
[surface.panel]
entry = \"views/panel.tsx\"
"
                ),
                "orrery.toml",
            )
            .expect("a manifest")
        };
        let m = with("calls = [\"summary\"]");
        call(&m, "summary").expect("declared");
        let why = call(&m, "stage").unwrap_err();
        assert_eq!(
            why.why,
            "`review` does not serve `stage` to its views: its [provides] calls lists summary only"
        );
        assert!(
            why.fix.contains("add \"stage\" to [provides] calls"),
            "{why}"
        );
        let why = call(&with(""), "summary").unwrap_err();
        assert!(why.why.contains("lists no [provides] calls"), "{why}");
    }

    #[test]
    fn a_json_surface_fetches_only_what_requires_net_names() {
        let m = ExtensionManifest::from_toml_str(
            "[extension]
api = \"orrery-ext/2\"
id = \"pr-board\"
version = \"0.1.0\"
runtime = \"none\"

[surface.board]
path = \"./board.json\"

[requires]
net = [\"api.github.com\"]
",
            "orrery.toml",
        )
        .expect("a manifest");
        let fetch = |url| ViewCall {
            surface: "board",
            access: ViewAccess::Net { url },
            workspaces: &[],
        };
        check_view_call(&m, &fetch("https://api.github.com/repos/a/b/pulls")).expect("declared");
        let why = check_view_call(&m, &fetch("https://example.com/x")).unwrap_err();
        assert_eq!(
            why.why,
            "`pr-board` may not fetch from `example.com`: its [requires] net lists api.github.com only"
        );
        assert_eq!(
            why.fix,
            "add \"example.com\" to [requires] net in its orrery.toml"
        );
    }

    #[test]
    fn processes_needs_its_read_entry_and_is_no_path() {
        check_processes(&manifest("read = [\"workspace\", \"processes\"]")).expect("declared");
        check_processes(&manifest("read = true")).expect("every read");
        let why = check_processes(&manifest("read = [\"workspace\"]")).unwrap_err();
        assert_eq!(
            why.why,
            "`changes` may not read the list of Orrery's processes: its [requires] read lists workspace only"
        );
        assert!(
            why.fix.contains("read = [\"processes\"] under [requires]"),
            "{why}"
        );
        let why = check_processes(&manifest("")).unwrap_err();
        assert!(why.why.contains("asks for no [requires] read"), "{why}");
        let m = manifest("read = [\"processes\"]");
        let ws = [root()];
        let file = root().join("processes");
        let call = ViewCall {
            surface: "panel",
            access: ViewAccess::Read(&file),
            workspaces: &ws,
        };
        assert!(check_view_call(&m, &call).is_err(), "not a file read");
    }

    #[test]
    fn links_need_their_ui_entry() {
        check_links(&manifest("ui = [\"links\"]")).expect("declared");
        check_links(&manifest("ui = true")).expect("every ui");
        let why = check_links(&manifest("ui = [\"band\"]")).unwrap_err();
        assert_eq!(
            why.why,
            "`changes` may not open web and mail links in your browser or mail app: its [requires] ui lists band only"
        );
        assert_eq!(
            why.fix,
            "add ui = [\"links\"] under [requires] in its orrery.toml (or \"links\" to the ui list it has)"
        );
        let why = check_links(&manifest("read = [\"links\"]")).unwrap_err();
        assert!(why.why.contains("asks for no [requires] ui"), "{why}");
    }

    #[test]
    fn another_extensions_command_needs_its_run_entry() {
        check_run(
            &manifest("ui = [\"links\", \"run:review.comment\"]"),
            "review.comment",
        )
        .expect("declared");
        check_run(&manifest("ui = true"), "review.comment").expect("every ui");
        let why =
            check_run(&manifest("ui = [\"run:review.comment\"]"), "review.clear").unwrap_err();
        assert_eq!(
            why.why,
            "`changes` may not run review.clear, a command of another extension: its [requires] ui lists run:review.comment only"
        );
        assert_eq!(
            why.fix,
            "add ui = [\"run:review.clear\"] under [requires] in its orrery.toml (or \"run:review.clear\" to the ui list it has)"
        );
        let why = check_run(&manifest(""), "review.comment").unwrap_err();
        assert!(why.why.contains("asks for no [requires] ui"), "{why}");
        // `links` is no command, and a bare name is no `run:` entry.
        assert!(check_run(&manifest("ui = [\"review.comment\"]"), "review.comment").is_err());
    }

    #[test]
    fn a_described_actions_input_is_checked_by_field() {
        let m = ExtensionManifest::from_toml_str(
            "[extension]\napi = \"orrery-ext/2\"\nid = \"review\"\nversion = \"0.1.0\"\nruntime = \"none\"\n\
             [action.comment]\ntitle = \"Comment\"\ndescription = \"Adds a comment.\"\n\
             [action.comment.input]\npath = \"string\"\nline = \"number\"\n[action.comment.returns]\nid = \"string\"\n",
            "orrery.toml",
        )
        .expect("a manifest");
        let a = &m.described[0];
        check_action_input(a, &serde_json::json!({ "path": "a.rs", "line": 4 })).expect("fits");
        let why =
            check_action_input(a, &serde_json::json!({ "path": "a.rs", "line": "4" })).unwrap_err();
        assert_eq!(
            why.why,
            "`review.comment`: its input `line` wants a number, not a string"
        );
        assert_eq!(
            why.fix,
            "pass the input as `review.comment` describes it: line (number), path (string)"
        );
        let why = check_action_input(a, &serde_json::json!("a.rs")).unwrap_err();
        assert!(why.why.contains("takes an object of fields"), "{why}");
        check_action_result(a, &serde_json::json!({ "id": "c1" })).expect("fits returns");
        let e = check_action_result(a, &serde_json::json!({ "id": 1 })).unwrap_err();
        assert!(e.contains("`id` wants a string, not a number"), "{e}");
    }

    /// Audit S10: a bare `spawn = ["git"]` no longer lets a view make git run another program.
    #[test]
    fn git_flags_that_run_programs_are_refused() {
        let m = manifest("spawn = [\"git\"]");
        let all = manifest("spawn = true");
        let ws = [root()];
        let line = |s: &str| s.split(' ').map(str::to_owned).collect::<Vec<_>>();
        for bad in [
            "-c core.sshCommand=evil fetch",
            "-c core.editor=vim rebase --continue",
            "-C /elsewhere status",
            "--git-dir=/x status",
            "--work-tree /x status",
            "--exec-path=/x status",
            "--config-env=core.pager=X log",
            "--namespace n -C /x status",
            "fetch --upload-pack=evil origin",
            "fetch --upl=evil origin",
            "push --receive-pack evil origin",
            "rebase --exec evil main",
            "clone -u evil url",
            "clone -qcfoo=bar url",
            "clone --template=/x url",
        ] {
            let args = line(bad);
            let why = check_view_call(&m, &spawn("git", &args, &ws)).expect_err(bad);
            assert!(why.why.contains("may not run `git` with"), "{bad}: {why}");
            assert!(
                check_view_call(&all, &spawn("C:/Git/bin/git.exe", &args, &ws)).is_err(),
                "spawn = true: {bad}"
            );
        }
        for good in [
            "-c core.quotePath=false diff HEAD",
            "-c core.editor=true rebase --continue",
            "-c merge.conflictStyle=diff3 merge feat",
            "switch -c feat",
            "log -C --oneline",
            "--no-pager log",
            "status",
        ] {
            check_view_call(&m, &spawn("git", &line(good), &ws)).expect(good);
        }
    }

    /// Audit S10: `exec`'s `cwd` is a workspace folder, or none.
    #[test]
    fn exec_cwd_must_be_inside_a_workspace() {
        let m = manifest("spawn = [\"git\"]");
        let ws = [root()];
        check_exec_cwd(&m, None, &ws).expect("no cwd");
        check_exec_cwd(&m, Some(&root()), &ws).expect("the workspace");
        check_exec_cwd(&m, Some(&root().join("src")), &ws).expect("inside");
        let outside = root().parent().unwrap().join("other");
        let why = check_exec_cwd(&m, Some(&outside), &ws).unwrap_err();
        assert!(
            why.why.contains("not inside a folder an agent works in"),
            "{why}"
        );
        assert!(
            check_exec_cwd(&m, Some(&root().join("../other")), &ws).is_err(),
            "`..`"
        );
        assert!(
            check_exec_cwd(&m, Some(Path::new("src")), &ws).is_err(),
            "relative"
        );
    }

    /// Audit S2, decision 0194: a view never writes Orrery's folders, whatever it asks, so it cannot rewrite an installed
    /// `orrery.toml` (what installing approved).
    #[test]
    fn a_view_never_writes_orrerys_folders() {
        let m = manifest("write = true");
        let ws = [root()];
        let write = |p: &Path| {
            check_view_call(
                &m,
                &ViewCall {
                    surface: "panel",
                    access: ViewAccess::Write(p),
                    workspaces: &ws,
                },
            )
        };
        let own = root().join(".orrery/extensions/changes/orrery.toml");
        let why = write(&own).unwrap_err();
        assert!(why.why.contains("which no view may change"), "{why}");
        assert!(why.fix.contains("orrery install"), "{why}");
        assert!(
            write(&root().join(".ORRERY/Extensions")).is_err(),
            "case folded"
        );
        write(&root().join(".orrery/backlog.json"))
            .expect("the workspace's own .orrery stays writable");
        let home = root().join("home/.orrery");
        assert!(guarded(&home.join("config.toml"), Some(&home)));
        assert!(guarded(&home, Some(&home)));
        assert!(
            !guarded(&root().join("home/.orrery-dev/x"), Some(&home)),
            "a sibling is not inside"
        );
        let read = ViewCall {
            surface: "panel",
            access: ViewAccess::Read(&own),
            workspaces: &ws,
        };
        check_view_call(&manifest("read = true"), &read)
            .expect("reading stays a [requires] question");
    }

    #[test]
    fn an_unknown_surface_is_refused() {
        let m = manifest("spawn = true");
        let call = ViewCall {
            surface: "nope",
            ..spawn("git", &[], &[])
        };
        let why = check_view_call(&m, &call).unwrap_err();
        assert_eq!(why.why, "`changes` has no view `nope`");
        assert!(why.fix.contains("panel"), "{why}");
        check_view_call(&m, &spawn("anything", &[], &[])).expect("spawn = true");
    }

    // Moved from the app's host (audit 2026-12-17 A9): the consent rules live here, beside `check_run`.

    #[test]
    fn only_another_extensions_command_asks_for_the_run_entry() {
        let commands = [
            serde_json::json!({ "key": "review:panel", "ext": "review", "name": "review.comment" }),
            serde_json::json!({ "key": "files:tree", "ext": "files", "name": "open-file" }),
        ];
        assert!(
            run_needs_consent(&commands, "changes", "review.comment"),
            "another extension's"
        );
        assert!(
            !run_needs_consent(&commands, "review", "review.comment"),
            "its own"
        );
        assert!(
            !run_needs_consent(&commands, "changes", "open-file"),
            "open-file is exempt"
        );
        assert!(
            !run_needs_consent(&commands, "changes", "new-agent"),
            "the app's own"
        );
        assert!(
            !run_needs_consent(&commands, "changes", "nobody.declared"),
            "the shell answers not a command"
        );
    }

    #[test]
    fn a_link_opens_only_with_ui_links_and_a_web_or_mail_scheme() {
        let m = manifest("ui = [\"links\"]");
        for ok in [
            "https://getorrery.dev/docs",
            "HTTP://localhost:4400",
            "mailto:team@example.com",
        ] {
            check_open_url(&m, ok).unwrap_or_else(|e| panic!("{ok}: {e}"));
        }
        for bad in [
            "file:///C:/Windows/system32/calc.exe",
            "vscode://open",
            "ms-settings:",
            "getorrery.dev",
            "",
            "https://",
            "https:///x",
            "mailto:",
            "https://a.dev/\nx",
        ] {
            let r = check_open_url(&m, bad).unwrap_err();
            assert!(
                r.why.contains("only http, https and mailto links open"),
                "{bad}: {r}"
            );
            assert!(r.fix.contains("https://"), "{bad}: {r}");
        }
    }

    #[test]
    fn a_link_from_an_extension_without_ui_links_is_refused_with_the_fix() {
        let r = check_open_url(&manifest("read = [\"workspace\"]"), "https://getorrery.dev")
            .unwrap_err();
        assert!(r.why.contains("asks for no [requires] ui"), "{r}");
        assert!(r.fix.contains("ui = [\"links\"]"), "{r}");
    }

    /// `docs` with one pane kind, `docs:editor`.
    fn with_pane() -> ExtensionManifest {
        ExtensionManifest::from_toml_str(
            "[extension]\napi = \"orrery-ext/2\"\nid = \"docs\"\nversion = \"0.1.0\"\nruntime = \"none\"\n\n[pane.editor]\nentry = \"panes/editor.tsx\"\ntitle = \"Docs\"\n",
            "orrery.toml",
        )
        .expect("a manifest")
    }

    #[test]
    fn open_folder_takes_only_the_extensions_own_app_folder() {
        use serde_json::json;
        let m = ExtensionManifest::from_toml_str(
            "[extension]\napi = \"orrery-ext/2\"\nid = \"docs\"\nversion = \"0.1.0\"\nruntime = \"none\"\n\n[pane.editor]\nentry = \"panes/editor.tsx\"\ntitle = \"Docs\"\n\n[pane.home]\nentry = \"panes/home.tsx\"\ntitle = \"Home\"\n\n[app.folder]\npane = \"home\"\nmany = true\n",
            "orrery.toml",
        )
        .expect("a manifest");
        let ask = |m: &ExtensionManifest, args: serde_json::Value| {
            check_tabs(m, "docs", "docs:editor@p1", "openFolder", &args, &json!({}))
        };
        ask(&m, json!({ "kind": "docs:home" })).unwrap();
        ask(
            &m,
            json!({ "kind": "docs:home", "title": "Grafana", "state": "x" }),
        )
        .unwrap();
        // Another extension's pane, its own that fills no folder, and none.
        for args in [
            json!({ "kind": "browser:page" }),
            json!({ "kind": "docs:editor" }),
            json!({}),
        ] {
            let r = ask(&m, args.clone()).unwrap_err();
            assert!(r.fix.contains("\"docs:home\""), "{args}: {r}");
        }
        for args in [
            json!({ "kind": "docs:home", "title": 3 }),
            json!({ "kind": "docs:home", "state": {} }),
        ] {
            assert!(ask(&m, args.clone()).is_err(), "{args}");
        }
        let r = ask(&with_pane(), json!({ "kind": "docs:editor" })).unwrap_err();
        assert!(r.fix.contains("[app.folder]"), "{r}");
    }

    #[test]
    fn a_tabs_call_reaches_only_the_callers_own_kinds_and_panes() {
        use serde_json::json;
        let m = with_pane();
        let desk = json!({ "panes": [{ "id": "p1", "kind": "docs:editor" }, { "id": "p2", "kind": "files:editor" }] });
        let own = "docs:editor@p1";
        let check =
            |ask: &str, args: serde_json::Value| check_tabs(&m, "docs", own, ask, &args, &desk);
        // Allowed: its own kind, its own pane, its own copy.
        check("openPane", json!({ "kind": "docs:editor" })).unwrap();
        check(
            "openItem",
            json!({ "kind": "docs:editor", "item": { "id": "a.md" } }),
        )
        .unwrap();
        check("closePane", json!({ "pane": "p1" })).unwrap();
        check("setPane", json!({ "pane": "p1", "title": "a.md" })).unwrap();
        // Another extension's kind, or one it does not declare: the fix names the kinds it does.
        for kind in ["files:editor", "docs:viewer"] {
            let r = check("openPane", json!({ "kind": kind })).unwrap_err();
            assert!(r.fix.contains("docs:editor"), "{kind}: {r}");
        }
        // Another's pane, or one that is not open.
        let r = check("closePane", json!({ "pane": "p2" })).unwrap_err();
        assert!(r.why.contains("files:editor"), "{r}");
        assert!(
            check("focusPane", json!({ "pane": "p9" }))
                .unwrap_err()
                .why
                .contains("p9")
        );
        // Its own kind but another copy: setPane and updateItem are the copy's own.
        let other = json!({ "panes": [{ "id": "p3", "kind": "docs:editor" }] });
        assert!(
            check_tabs(
                &m,
                "docs",
                own,
                "closePane",
                &json!({ "pane": "p3" }),
                &other
            )
            .is_ok()
        );
        assert!(
            check_tabs(
                &m,
                "docs",
                own,
                "updateItem",
                &json!({ "pane": "p3" }),
                &other
            )
            .is_err()
        );
        assert!(
            check("dropPane", json!({}))
                .unwrap_err()
                .fix
                .contains("openItem")
        );
    }
}
