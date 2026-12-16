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
//! - `ui = ["links"]`: `openUrl(url)`, checked by [`check_links`].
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
            "add read = [\"{PROCESSES}\"] under [requires] in its orrery.toml (or \"{PROCESSES}\" to the read list it has), then accept the consent again"
        ),
    ))
}

/// The `ui` entry that lets a view call `openUrl(url)`: an `http`, `https` or
/// `mailto` link, opened by the person's browser or mail app.
pub const LINKS: &str = "links";

/// How install and consent say [`LINKS`].
pub const LINKS_SENTENCE: &str = "open web and mail links in your browser or mail app";

/// Whether `manifest`'s views may call `openUrl(url)`: `[requires] ui` holds
/// `"links"` (or is `true`). The scheme is the host's to check, not this.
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
            "add ui = [\"{LINKS}\"] under [requires] in its orrery.toml (or \"{LINKS}\" to the ui list it has), then accept the consent again"
        ),
    ))
}

/// The `ui` entry's prefix that lets a view `run(name, args)` a command another
/// extension's view declared: `ui = ["run:review.comment"]`.
pub const RUN_PREFIX: &str = "run:";

/// How install and consent say `ui = ["run:<name>"]`.
#[must_use]
pub fn run_sentence(name: &str) -> String {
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
            "add ui = [\"{entry}\"] under [requires] in its orrery.toml (or \"{entry}\" to the ui list it has), then accept the consent again"
        ),
    ))
}

/// Whether `input` fits the described action `action` (decision 0186 §3): every field it needs, of its type, and
/// none it does not name. Checked by the app before the handler runs.
///
/// # Errors
///
/// [`Refused`], naming the field, what it wants and the action's whole input.
pub fn check_action_input(action: &ActionDescriptor, input: &serde_json::Value) -> Result<(), Refused> {
    let Some((field, wants)) = misfit(&action.input, input) else {
        return Ok(());
    };
    let id = &action.id;
    let why = if field.is_empty() {
        format!("`{id}` takes {wants}")
    } else {
        format!("`{id}`: its input `{field}` wants {wants}")
    };
    Err(Refused::new(why, format!("pass the input as `{id}` describes it: {}", shape(&action.input))))
}

/// Whether a handler's `result` fits `returns` of `action` (decision 0186 §4), when it says one. Not a refusal: the
/// handler ran; a misfit is its author's bug, said as an error naming the field.
///
/// # Errors
///
/// What does not fit, and what `returns` says.
pub fn check_action_result(action: &ActionDescriptor, result: &serde_json::Value) -> Result<(), String> {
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
    if !pane && !manifest.views.contains_key(call.surface) && !manifest.surfaces.contains_key(call.surface) {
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
        format!("add {add} to [requires] {key} in its orrery.toml, then accept the consent again"),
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
        assert_eq!(
            why.fix,
            "add \"gh\" to [requires] spawn in its orrery.toml, then accept the consent again"
        );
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
            "add \"example.com\" to [requires] net in its orrery.toml, then accept the consent again"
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
            "add ui = [\"links\"] under [requires] in its orrery.toml (or \"links\" to the ui list it has), then accept the consent again"
        );
        let why = check_links(&manifest("read = [\"links\"]")).unwrap_err();
        assert!(why.why.contains("asks for no [requires] ui"), "{why}");
    }

    #[test]
    fn another_extensions_command_needs_its_run_entry() {
        check_run(&manifest("ui = [\"links\", \"run:review.comment\"]"), "review.comment").expect("declared");
        check_run(&manifest("ui = true"), "review.comment").expect("every ui");
        let why = check_run(&manifest("ui = [\"run:review.comment\"]"), "review.clear").unwrap_err();
        assert_eq!(
            why.why,
            "`changes` may not run review.clear, a command of another extension: its [requires] ui lists run:review.comment only"
        );
        assert_eq!(
            why.fix,
            "add ui = [\"run:review.clear\"] under [requires] in its orrery.toml (or \"run:review.clear\" to the ui list it has), then accept the consent again"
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
        let why = check_action_input(a, &serde_json::json!({ "path": "a.rs", "line": "4" })).unwrap_err();
        assert_eq!(why.why, "`review.comment`: its input `line` wants a number, not a string");
        assert_eq!(why.fix, "pass the input as `review.comment` describes it: line (number), path (string)");
        let why = check_action_input(a, &serde_json::json!("a.rs")).unwrap_err();
        assert!(why.why.contains("takes an object of fields"), "{why}");
        check_action_result(a, &serde_json::json!({ "id": "c1" })).expect("fits returns");
        let e = check_action_result(a, &serde_json::json!({ "id": 1 })).unwrap_err();
        assert!(e.contains("`id` wants a string, not a number"), "{e}");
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
}
