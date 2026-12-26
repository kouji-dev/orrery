//! Write an Orrery ADE view in Rust (decision 0157).
//!
//! The view is a WebAssembly component of the `orrery:view` world
//! (`harness/core/crates/orrery-wit/wit/orrery-view.wit`). It does not draw: [`View::render`] answers a tree of nsh
//! components by name, which the desktop app draws, and the person's input comes back through [`View::handle`]. Everything
//! outside the view is a call below, the same calls as `@getorrery/app`, answered by the desktop app through the node and the
//! extension's `[requires]`.
//!
//! ```ignore
//! use orrery_view::{json, text, view, Event, Node, View};
//!
//! #[derive(Default)]
//! struct Hello { presses: u32 }
//!
//! impl View for Hello {
//!     fn render(&self) -> Node {
//!         view().style(json!({ "gap": 1 }))
//!             .child(text(format!("pressed {} times", self.presses)))
//!             .child(orrery_view::button("Press").on("press", "press"))
//!     }
//!     fn handle(&mut self, e: Event) {
//!         if e.handler == "press" { self.presses += 1; }
//!     }
//! }
//!
//! orrery_view::export_view!(Hello);
//! ```
//!
//! What a TypeScript view draws, a Rust view draws too: a child for a prop that holds elements
//! ([`Node::slot`], `Modal`'s `footer`), the kit's colour and font tokens ([`token`]), a saved setting
//! ([`set_setting`]), a one-shot timer ([`after`], [`cancel`]) and keys that work while a field has them
//! ([`bind_key_always`]).
//!
//! The same tree is drawn in a terminal (monospace cells) and in the desktop client (proportional type, points):
//! [`desktop()`] tells them apart, for a view that lays out columns.
//!
//! Build it with `cargo build --target wasm32-wasip2 --release` (`orrery ext dev` does it for a linked folder).
//! Natively the crate compiles too: every call then answers [`Outcome::Error`], so a view's own logic tests with a
//! plain `cargo test`.
//!
//! Plan: `harness/docs/plans/54-views-in-rust.md`

#![deny(missing_docs)]

mod node;
pub use node::*;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
pub use serde_json::{Value, json};

/// The generated bindings for `orrery:view@1.0.0`. Public because [`export_view!`] expands into code that names
/// them.
#[cfg(target_arch = "wasm32")]
#[doc(hidden)]
pub mod bindings {
    #![allow(missing_docs)]
    // A copy inside the crate, so the published crate builds: `cargo package` leaves out files outside it.
    // `tests/wit_copy.rs` keeps it byte-identical to orrery-wit's.
    wit_bindgen::generate!({
        path: "wit/orrery-view.wit",
        world: "view",
        pub_export_macro: true,
    });
}

// ── Outcomes ────────────────────────────────────────────────────────────────

/// The answer to a call: the three outcomes of `@getorrery/app`'s `Result`.
#[derive(Clone, Debug, PartialEq)]
pub enum Outcome<T> {
    /// The value.
    Ok(T),
    /// Refused by the extension's `[requires]` or the person's grant: nothing ran.
    Refused {
        /// Why.
        why: String,
        /// What to do.
        fix: String,
    },
    /// It ran and failed, the machine is not connected, or the answer was not the shape asked for.
    Error(String),
}

impl<T> Outcome<T> {
    /// The value, when there is one.
    pub fn ok(self) -> Option<T> {
        match self {
            Outcome::Ok(v) => Some(v),
            _ => None,
        }
    }

    /// Whether it is [`Outcome::Ok`].
    pub fn is_ok(&self) -> bool {
        matches!(self, Outcome::Ok(_))
    }

    /// The value changed, the other two kept.
    pub fn map<U>(self, f: impl FnOnce(T) -> U) -> Outcome<U> {
        match self {
            Outcome::Ok(v) => Outcome::Ok(f(v)),
            Outcome::Refused { why, fix } => Outcome::Refused { why, fix },
            Outcome::Error(e) => Outcome::Error(e),
        }
    }
}

/// An outcome as the host sends it: `ok` still JSON.
#[doc(hidden)]
#[derive(Clone, Debug, PartialEq)]
pub enum RawOutcome {
    Ok(String),
    Refused { why: String, fix: String },
    Error(String),
}

impl RawOutcome {
    /// Parse `ok`'s JSON into `T`; a value of the wrong shape becomes [`Outcome::Error`].
    pub fn parse<T: DeserializeOwned>(self) -> Outcome<T> {
        match self {
            RawOutcome::Ok(json) => match serde_json::from_str(&json) {
                Ok(v) => Outcome::Ok(v),
                Err(e) => Outcome::Error(format!(
                    "The desktop app answered `{json}`, which this view could not read ({e}). Update orrery-view to the desktop app's version."
                )),
            },
            RawOutcome::Refused { why, fix } => Outcome::Refused { why, fix },
            RawOutcome::Error(e) => Outcome::Error(e),
        }
    }
}

// ── State ───────────────────────────────────────────────────────────────────

/// The app's state, as `@getorrery/app`'s `agents()`, `tabs()`, … read it.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct State {
    /// Every agent tab's terminal, in tab order.
    pub agents: Vec<Agent>,
    /// Every tab, in order.
    pub tabs: Vec<Tab>,
    /// The agent of the focused tab; `None` when the focused tab is not an agent's.
    pub focused: Option<Agent>,
    /// This computer and every machine in `config-ade.toml`.
    pub machines: Vec<Machine>,
    /// The theme.
    pub theme: Theme,
    /// This extension's settings, `[extensions.<id>]` in `config.toml`.
    pub settings: Value,
    /// What `open_tab(surface, props)` gave the tab that shows this view; `{}` in its place.
    pub props: Value,
}

/// One agent tab's terminal.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Agent {
    /// The node's terminal id.
    pub id: String,
    /// What the tab shows, as `claude · shop`.
    pub name: String,
    /// The program.
    pub command: String,
    /// Its arguments.
    pub args: Vec<String>,
    /// The folder it runs in, on its machine.
    pub cwd: String,
    /// `local`, or a `[machines.<name>]` of `config-ade.toml`.
    pub machine: String,
    /// `running`, `exited` or `needs-you`.
    pub state: String,
    /// The exit code, once `exited`.
    pub exit: Option<i32>,
    /// The desktop's session: the launcher it runs (`claude`, …); `None` for a shell or where the client does not
    /// say.
    pub run: Option<String>,
    /// The desktop's session: its git branch; `None` outside a repository or where the client does not say.
    pub branch: Option<String>,
}

/// One tab of the shell.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Tab {
    /// Its id.
    pub id: String,
    /// What it shows.
    pub title: String,
    /// `agent` or `view`.
    pub kind: String,
    /// The agent's id, for an agent tab.
    pub agent: Option<String>,
    /// `<extension>:<surface>`, for a view tab.
    pub view: Option<String>,
}

/// A machine agents run on.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Machine {
    /// `local`, or the name under `[machines.<name>]`.
    pub name: String,
    /// This computer.
    pub local: bool,
    /// Its node answers.
    pub connected: bool,
    /// `user@host`, for a machine reached over SSH.
    pub ssh: Option<String>,
}

/// The theme.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Theme {
    /// `desktop` in the desktop client (proportional type, sizes in points), `terminal` in a terminal and the
    /// cell-drawn window (one monospace cell per character). See [`Theme::desktop`].
    pub name: String,
    /// Dark or light.
    pub dark: bool,
    /// False with `NO_COLOR` or a terminal without colour: draw state with words and glyphs too.
    pub colour: bool,
}

impl Theme {
    /// The desktop client draws the view: the components draw their desktop form, text is proportional, so
    /// columns padded with spaces do not line up. Send a `TableView` (or fixed-width cells in a monospace
    /// `fontFamily`) there, and keep the cell layout for the terminal. Read it once, in `init`: it never changes
    /// while the view runs.
    pub fn desktop(&self) -> bool {
        self.name == "desktop"
    }
}

/// Whether the desktop client draws this view: `state().theme.desktop()`.
pub fn desktop() -> bool {
    state().theme.desktop()
}

impl State {
    /// Whether this view is shown now, as `desk.self.shown()` of `@getorrery/app`: false while its place is not on
    /// screen (another tab in front, a pane's hidden tab, a closed popup) or the window is minimized or hidden. Every
    /// view has it, a pane's and a `[surface]`'s. Stop the work while false; [`every`] already waits. An older ADE
    /// that does not say is read as not shown outside a pane.
    pub fn shown(&self) -> bool {
        let pane = self.props["__pane"]["shown"].as_bool();
        match self.props["__shown"].as_bool() {
            None => pane.unwrap_or(false),
            Some(host) => host && pane.unwrap_or(true),
        }
    }
}

/// Whether this view is shown now: `state().shown()` (see [`State::shown`]).
pub fn shown() -> bool {
    state().shown()
}

/// What a program produced.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct ExecResult {
    /// Its exit code.
    pub code: i32,
    /// Its output.
    pub stdout: String,
    /// Its errors.
    pub stderr: String,
    /// True when the output passed 4 MiB and was cut.
    pub truncated: bool,
}

/// What [`processes`] answers. Every field may be missing: it reads as its default.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Processes {
    /// The app and the node that hosts its terminals, added up.
    pub app: AppProcess,
    /// Each view the app draws.
    pub views: Vec<ViewCost>,
    /// The node's terminals.
    pub agents: Vec<AgentProcess>,
    /// The processes the node started for extensions.
    pub extensions: Vec<ExtProcess>,
    /// Agents on another machine: named, not read.
    pub remote: Vec<RemoteAgent>,
}

/// The app's own numbers.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppProcess {
    /// The app's process id.
    pub pid: u32,
    /// Percent of one core since the last call.
    pub cpu: f64,
    /// Resident bytes.
    pub memory: u64,
    /// Milliseconds the last frame took to draw.
    pub frame: f64,
}

/// One view's draw time.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ViewCost {
    /// `<extension>:<surface>`.
    pub key: String,
    /// The extension.
    pub ext: String,
    /// What its header shows.
    pub title: String,
    /// Milliseconds it last took to draw.
    pub frame: f64,
}

/// One agent's terminal and what it started.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AgentProcess {
    /// The node's terminal id.
    pub terminal: String,
    /// What the tab shows, as `claude · shop`.
    pub name: String,
    /// Its process id.
    pub pid: u32,
    /// Percent of one core since the last call.
    pub cpu: f64,
    /// Resident bytes.
    pub memory: u64,
    /// Every process it started, at any depth, flat.
    pub children: Vec<ChildProcess>,
}

/// A process an agent started.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ChildProcess {
    /// Its program, `.exe` cut.
    pub name: String,
    /// Its process id.
    pub pid: u32,
    /// Percent of one core since the last call.
    pub cpu: f64,
    /// Resident bytes.
    pub memory: u64,
}

/// An extension's process: `name` is the extension's.
pub type ExtProcess = ChildProcess;

/// An agent on another machine.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RemoteAgent {
    /// What the tab shows.
    pub name: String,
    /// The `[machines.<name>]` it runs on.
    pub machine: String,
}

/// One entry of a folder.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct DirEntry {
    /// Its name.
    pub name: String,
    /// `file`, `dir` or `link`.
    pub kind: String,
    /// Its size in bytes, for a file.
    pub size: Option<u64>,
}

/// Something the view asked to hear about.
#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    /// A handler id from [`Node::on`]; or `key:<chord>` for a bound key, `watch:<id>` for a watched path that
    /// changed, `command:<name>` for one of its commands, `state` when the app's state changed, `tick` for
    /// [`every`], the id given to [`after`].
    pub handler: String,
    /// The value typed (`change`), `true`/`false` (a `Check`'s `change`), the press (`press`: `position`,
    /// `pagePosition`, `modifiers`, `clickCount`, where the component reports them), the path that changed, the
    /// command's arguments; `Null` when there is none.
    pub data: Value,
}

impl Event {
    /// An event from the host's strings. `data` that is not JSON arrives as a string.
    pub fn new(handler: impl Into<String>, data: &str) -> Self {
        Self {
            handler: handler.into(),
            data: serde_json::from_str(data).unwrap_or_else(|_| Value::String(data.into())),
        }
    }
}

// ── The view ────────────────────────────────────────────────────────────────

/// A view: one per place it shows, kept between calls. Export it with [`export_view!`].
pub trait View: Default + 'static {
    /// Once, when the view starts, with the props of the tab that shows it (`{}` in its place).
    fn init(&mut self, _props: Value) {}
    /// What to draw now. Called after `init` and after every `handle`.
    fn render(&self) -> Node;
    /// Something the view asked to hear about happened.
    fn handle(&mut self, _e: Event) {}
}

/// Export a [`View`] as the component's `init`, `render` and `handle`. Natively it expands to nothing.
#[macro_export]
macro_rules! export_view {
    ($ty:ty) => {
        #[cfg(target_arch = "wasm32")]
        const _: () = {
            ::std::thread_local! {
                static VIEW: ::core::cell::RefCell<$ty> =
                    ::core::cell::RefCell::new(<$ty as ::core::default::Default>::default());
            }
            struct Export;
            impl $crate::bindings::Guest for Export {
                fn init(props: ::std::string::String) {
                    let props = $crate::__json(&props);
                    VIEW.with(|v| $crate::View::init(&mut *v.borrow_mut(), props));
                }
                fn render() -> $crate::bindings::orrery::view::types::Tree {
                    VIEW.with(|v| $crate::__tree(&$crate::View::render(&*v.borrow())))
                }
                fn handle(e: $crate::bindings::orrery::view::types::Event) {
                    let e = $crate::Event::new(e.handler, &e.data);
                    VIEW.with(|v| $crate::View::handle(&mut *v.borrow_mut(), e));
                }
            }
    $crate::bindings::export!(Export with_types_in $crate::bindings);
        };
        // Natively nothing is exported; naming the view keeps its code from reading as dead.
        #[cfg(not(target_arch = "wasm32"))]
        const _: fn() = $crate::__native::<$ty>;
    };
}

#[cfg(not(target_arch = "wasm32"))]
#[doc(hidden)]
pub fn __native<V: View>() {
    let mut v = V::default();
    v.init(Value::Null);
    v.handle(Event::new("", "null"));
    let _ = v.render();
}

#[doc(hidden)]
pub fn __json(s: &str) -> Value {
    serde_json::from_str(s).unwrap_or(Value::Object(Default::default()))
}

#[cfg(target_arch = "wasm32")]
#[doc(hidden)]
pub fn __tree(root: &Node) -> bindings::orrery::view::types::Tree {
    use bindings::orrery::view::types as t;
    t::Tree {
        nodes: flatten(root)
            .into_iter()
            .map(|e| t::Element {
                kind: e.kind,
                props: e.props,
                text: e.text,
                children: e.children,
                on: e.on,
                key: e.key,
            })
            .collect(),
    }
}

// ── The calls ───────────────────────────────────────────────────────────────

#[cfg(target_arch = "wasm32")]
mod host {
    use super::RawOutcome;
    use crate::bindings::orrery::view::{app, types::Outcome};
    pub(crate) use app::{bind_key, command, log, notify, set_shared, shared, state, unwatch};

    fn raw(o: Outcome) -> RawOutcome {
        match o {
            Outcome::Ok(v) => RawOutcome::Ok(v),
            Outcome::Refused(r) => RawOutcome::Refused {
                why: r.why,
                fix: r.fix,
            },
            Outcome::Error(e) => RawOutcome::Error(e),
        }
    }
    pub(crate) fn run(name: &str, args: &[String]) -> RawOutcome {
        raw(app::run(name, args))
    }
    pub(crate) fn open_tab(surface: &str, props: &str) -> RawOutcome {
        raw(app::open_tab(surface, props))
    }
    pub(crate) fn exec(cmd: &str, args: &[String], cwd: Option<&str>) -> RawOutcome {
        raw(app::exec(cmd, args, cwd))
    }
    pub(crate) fn read_text_file(path: &str) -> RawOutcome {
        raw(app::read_text_file(path))
    }
    pub(crate) fn write_text_file(path: &str, text: &str) -> RawOutcome {
        raw(app::write_text_file(path, text))
    }
    pub(crate) fn list_dir(path: &str) -> RawOutcome {
        raw(app::list_dir(path))
    }
    pub(crate) fn watch(path: &str) -> RawOutcome {
        raw(app::watch(path))
    }
    pub(crate) fn call(method: &str, params: &str) -> RawOutcome {
        raw(app::call(method, params))
    }
}

/// Natively there is no ADE: every call answers an error that says so, and the rest do nothing.
#[cfg(not(target_arch = "wasm32"))]
mod host {
    use super::RawOutcome;
    fn none() -> RawOutcome {
        RawOutcome::Error(
            "orrery-view reaches Orrery Desktop only in a WebAssembly build: build with `--target wasm32-wasip2` and run it \
             in Orrery Desktop."
                .into(),
        )
    }
    pub(crate) fn state() -> String {
        "{}".into()
    }
    pub(crate) fn run(name: &str, args: &[String]) -> RawOutcome {
        let arg = |i: usize| args.get(i).cloned().unwrap_or_default();
        match name {
            crate::DESCRIBE => return RawOutcome::Ok("null".into()),
            crate::ANSWER => {
                let reply = serde_json::from_str(&arg(1)).unwrap_or(crate::Value::Null);
                crate::testing::ANSWERS.with(|a| a.borrow_mut().push((arg(0), reply)));
                return RawOutcome::Ok("null".into());
            }
            _ => {}
        }
        // `run_action` answers by the action's id, as `run` does by its name.
        let name = if name == crate::ACTION {
            arg(0)
        } else {
            name.to_owned()
        };
        crate::testing::RUN
            .with(|r| r.borrow().get(&name).cloned())
            .unwrap_or_else(none)
    }
    pub(crate) fn open_tab(_: &str, _: &str) -> RawOutcome {
        none()
    }
    pub(crate) fn command(_: &str) {}
    pub(crate) fn bind_key(_: &str) {}
    pub(crate) fn exec(_: &str, _: &[String], _: Option<&str>) -> RawOutcome {
        none()
    }
    pub(crate) fn read_text_file(_: &str) -> RawOutcome {
        none()
    }
    pub(crate) fn write_text_file(_: &str, _: &str) -> RawOutcome {
        none()
    }
    pub(crate) fn list_dir(_: &str) -> RawOutcome {
        none()
    }
    pub(crate) fn watch(_: &str) -> RawOutcome {
        none()
    }
    pub(crate) fn unwatch(_: &str) {}
    pub(crate) fn call(_: &str, _: &str) -> RawOutcome {
        none()
    }
    pub(crate) fn shared(_: &str) -> Option<String> {
        None
    }
    pub(crate) fn set_shared(_: &str, _: &str) {}
    pub(crate) fn notify(_: &str) {}
    pub(crate) fn log(_: &str) {}
}

/// The native test double: what [`run`] (and so [`processes`]) answers in a plain `cargo test`. Per thread, so
/// tests running side by side do not see each other's answers. [`run_action`] answers by the action's id, as `run`
/// does; [`answered`](testing::answered) keeps what [`answer`] sent. Limit: only `run` and these; every other call
/// still answers the "WebAssembly build only" error.
#[cfg(not(target_arch = "wasm32"))]
pub mod testing {
    use super::{RawOutcome, Value};
    use std::cell::RefCell;
    use std::collections::HashMap;

    thread_local! {
        pub(crate) static RUN: RefCell<HashMap<String, RawOutcome>> = RefCell::new(HashMap::new());
        pub(crate) static ANSWERS: RefCell<Vec<(String, Value)>> = const { RefCell::new(Vec::new()) };
    }

    /// What [`crate::answer`] sent on this thread, in order: the call id and `{ ok, value | error }`.
    pub fn answered() -> Vec<(String, Value)> {
        ANSWERS.with(|a| a.borrow().clone())
    }

    /// `run(name, …)` answers `value` on this thread, `processes()` when `name` is `"processes"`.
    pub fn answer_run(name: &str, value: &Value) {
        RUN.with(|r| {
            r.borrow_mut()
                .insert(name.to_owned(), RawOutcome::Ok(value.to_string()))
        });
    }

    /// `run(name, …)` is refused on this thread, as a missing `[requires]` refuses it.
    pub fn refuse_run(name: &str, why: &str, fix: &str) {
        RUN.with(|r| {
            r.borrow_mut().insert(
                name.to_owned(),
                RawOutcome::Refused {
                    why: why.to_owned(),
                    fix: fix.to_owned(),
                },
            )
        });
    }

    /// Forget every answer set on this thread.
    pub fn reset() {
        RUN.with(|r| r.borrow_mut().clear());
        ANSWERS.with(|a| a.borrow_mut().clear());
    }
}

fn owned(args: &[&str]) -> Vec<String> {
    args.iter().map(|a| (*a).to_owned()).collect()
}

/// The app's state now. A change is reported to [`View::handle`] as the event `state`.
pub fn state() -> State {
    read_state(&host::state()).unwrap_or_else(|e| {
        // Said once: an empty state looks like "no session", which sends a person the wrong way.
        static SAID: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if !SAID.swap(true, std::sync::atomic::Ordering::Relaxed) {
            let why = format!("✗ This view could not read the app's state ({e}): it shows no session. Update the extension to the app's orrery-view.");
            host::log(&why);
            host::notify(&why);
        }
        State::default()
    })
}

/// The state from the app's JSON. A `null` reads as a missing field (a session that is not running has no terminal
/// and may have no folder): one must not empty the whole state, focused session included.
fn read_state(text: &str) -> Result<State, String> {
    fn no_nulls(v: &mut Value) {
        match v {
            Value::Object(o) => {
                o.retain(|_, x| !x.is_null());
                o.values_mut().for_each(no_nulls);
            }
            Value::Array(a) => a.iter_mut().for_each(no_nulls),
            _ => {}
        }
    }
    let Value::Object(mut o) = serde_json::from_str::<Value>(text).map_err(|e| e.to_string())?
    else {
        return Err("not an object".to_owned());
    };
    // The view's own values stay as they were sent, nulls included.
    let own: Vec<(&str, Value)> = ["settings", "props"]
        .into_iter()
        .filter_map(|k| Some((k, o.remove(k)?)))
        .collect();
    let mut v = Value::Object(o);
    no_nulls(&mut v);
    for (k, x) in own {
        v[k] = x;
    }
    serde_json::from_value(v).map_err(|e| e.to_string())
}

/// Run an app command by name, as the command list does.
pub fn run(name: &str, args: &[&str]) -> Outcome<Value> {
    host::run(name, &owned(args)).parse()
}

/// Open one of this extension's surfaces as its own tab; the answer is the tab's id.
pub fn open_tab(surface: &str, props: &Value) -> Outcome<String> {
    #[derive(Deserialize)]
    struct Opened {
        tab: String,
    }
    host::open_tab(surface, &props.to_string())
        .parse::<Opened>()
        .map(|o| o.tab)
}

/// What Orrery runs on this computer (decision 0160 §8), read when asked: the app with its views' draw times,
/// each agent with the processes it started, the extensions' processes, and the agents on other machines.
///
/// Needs `[requires] read = ["processes"]`: without it the answer is [`Outcome::Refused`] with the line to add.
///
/// Limits: `cpu` is since the previous call (0 on the first), so read it every few seconds, not every frame; a
/// remote agent has a name and a machine only, its numbers are that machine's and are not read.
pub fn processes() -> Outcome<Processes> {
    host::run("processes", &[]).parse()
}

/// Add a command to the command list; running it is reported as the event `command:<name>`.
pub fn command(name: &str) {
    host::command(name)
}

/// A command's descriptor (decision 0186): the keys of `[action.<id>]` in `orrery.toml`. When both describe one id
/// they must agree, or [`command_with`] is refused naming both lines.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Action {
    /// The command's name, as `run` names it: `review.comment` (`[action.comment]` of extension `review`).
    pub id: String,
    /// What a menu, the palette and `orrery command list` show.
    pub title: String,
    /// One sentence on what it does, for a person and an agent.
    pub description: String,
    /// Its input's fields, by name: `json!({ "path": "string", "note": { "type": "string", "optional": true } })`.
    /// Types: `string`, `number`, `boolean`, `object`, `array`.
    #[serde(skip_serializing_if = "Value::is_null")]
    pub input: Value,
    /// The result's fields, checked when given.
    #[serde(skip_serializing_if = "Value::is_null")]
    pub returns: Value,
    /// `orrery command` lists, shows and runs it (decision 0188).
    pub exposed: bool,
}

/// The reserved `run` names this crate sends for calls that have no WIT call of their own: one list, which the desktop app's
/// host answers by (audit 2026-12-17 A8). Not for a view to send itself.
#[doc(hidden)]
pub mod reserved {
    /// [`super::command_with`]: `[name, descriptor JSON]`, a described command (decision 0186).
    pub const DESCRIBE: &str = "orrery:describe";
    /// [`super::run_action`]: `[name, input JSON]`, answered with the handler's result.
    pub const ACTION: &str = "orrery:action";
    /// [`super::answer`]: `[call id, { ok, value | error }]`, a described command's result to its caller.
    pub const ANSWER: &str = "orrery:answer";
    /// [`super::set_setting`]: `[key, value]`, the kit's `saveSetting`.
    pub const SET_SETTING: &str = "orrery:set-setting";
}
use reserved::{ACTION, ANSWER, DESCRIBE, SET_SETTING};

/// Add a described command (decision 0186). The app checks each call's input against `action.input`, then reports
/// it as the event `command:<id>` whose data is `{ input, caller, call }`; answer it with [`answer`]. A wrong
/// descriptor, or one the manifest describes otherwise, is [`Outcome::Refused`] with the fix, and nothing is added.
///
/// Limit: a view that runs its own described command with [`run_action`] waits for itself: the call fails after 30 s.
pub fn command_with(action: &Action) -> Outcome<()> {
    let descriptor = serde_json::to_string(action).unwrap_or_default();
    host::run(DESCRIBE, &[action.id.clone(), descriptor])
        .parse::<Value>()
        .map(|_| ())
}

/// Answer the described command's call `e` carries (its `command:<id>` event) with the handler's result, or the
/// error. The app checks the result against `returns` before the caller gets it. An event with no call is ignored.
pub fn answer(e: &Event, result: Result<Value, String>) {
    let Some(call) = e.data["call"].as_str() else {
        return;
    };
    let reply = match result {
        Ok(value) => json!({ "ok": true, "value": value }),
        Err(error) => json!({ "ok": false, "error": error }),
    };
    let _ = host::run(ANSWER, &[call.to_owned(), reply.to_string()]);
}

/// Run a described command with its input; the answer is its handler's result. An input that does not fit is
/// [`Outcome::Refused`] naming the field. Another extension's needs `[requires] ui = ["run:<id>"]`.
pub fn run_action(id: &str, input: &Value) -> Outcome<Value> {
    host::run(ACTION, &[id.to_owned(), input.to_string()]).parse()
}

/// Bind a key chord while the view has the keys; pressing it is reported as the event `key:<chord>`.
pub fn bind_key(chord: &str) {
    host::bind_key(chord)
}

/// Bind a key chord that works even while one of the view's fields has the keys (a search box, a commit
/// message): `ctrl+enter` to commit. Reported as `key:<chord>`, as [`bind_key`]'s. Keep it to chords with a
/// modifier: a bare letter would never reach the field.
pub fn bind_key_always(chord: &str) {
    host::bind_key(&format!("always:{chord}"))
}

/// Ask for the event `tick` every `seconds` (1 at least), for a view that shows something that moves by itself:
/// a clock, a meter. A view that never asks gets none, and costs nothing while idle. `cancel("tick")` stops it.
///
/// While the view is not [`shown`] (its place not on screen, the window minimized) no tick comes; the first one it
/// missed comes once as soon as it is shown again, so it draws fresh at once.
///
/// Limits: it stops with the view. Asked for twice with the same `seconds`, one runs. An older ADE, which does not
/// say whether a view is shown, sends the tick either way.
pub fn every(seconds: u32) {
    // The host hears it where it hears a view's keys: no new call across the boundary.
    host::bind_key(&every_chord(seconds));
}

/// The event `id` once, `ms` milliseconds from now. Asked again for the same `id` before it fires, the newer one
/// replaces it. `after(0, "work")` from a `handle` lets the render it ends with (a busy state) draw before
/// `work` runs.
pub fn after(ms: u32, id: &str) {
    host::bind_key(&after_chord(ms, id));
}

/// Stop the [`after`] named `id` before it fires, or every [`every`] with `"tick"`. Nothing happens for an id that
/// is not waiting.
pub fn cancel(id: &str) {
    host::bind_key(&format!("cancel:{id}"));
}

fn every_chord(seconds: u32) -> String {
    format!("every:{}", seconds.max(1))
}

fn after_chord(ms: u32, id: &str) -> String {
    format!("after:{ms}:{id}")
}

/// Save this extension's setting `key` (`[extensions.<id>] <key> = "<value>"` in the person's `config.toml`), as
/// writing it by hand does. Only a key the manifest declares under `[settings]`, with one of its values: anything
/// else is [`Outcome::Refused`] with why and the fix. The new value reaches `state().settings` when the view
/// loads again.
pub fn set_setting(key: &str, value: &str) -> Outcome<()> {
    host::run(SET_SETTING, &owned(&[key, value]))
        .parse::<Value>()
        .map(|_| ())
}

/// Run a program to its end on the focused agent's machine (needs `[requires] spawn`). `cwd` `None` is the focused
/// agent's folder. Output comes when it exits, capped at 4 MiB.
pub fn exec(cmd: &str, args: &[&str], cwd: Option<&str>) -> Outcome<ExecResult> {
    host::exec(cmd, &owned(args), cwd).parse()
}

/// Needs `[requires] read`.
pub fn read_text_file(path: &str) -> Outcome<String> {
    host::read_text_file(path).parse()
}

/// Needs `[requires] write`.
pub fn write_text_file(path: &str, text: &str) -> Outcome<()> {
    host::write_text_file(path, text).parse()
}

/// Needs `[requires] read`.
pub fn list_dir(path: &str) -> Outcome<Vec<DirEntry>> {
    host::list_dir(path).parse()
}

/// Tell when something under `path` changes (needs `[requires] read`): the answer is the watch's id, and a change
/// is reported as the event `watch:<id>` with the path. Says that, not what: read again.
pub fn watch(path: &str) -> Outcome<String> {
    host::watch(path).parse()
}

/// Stop a watch.
pub fn unwatch(id: &str) {
    host::unwatch(id)
}

/// Call this extension's own process (`[provides] calls`).
pub fn call(method: &str, params: &Value) -> Outcome<Value> {
    host::call(method, &params.to_string()).parse()
}

/// A value every view of this extension sees.
pub fn shared(key: &str) -> Option<Value> {
    host::shared(key).and_then(|s| serde_json::from_str(&s).ok())
}

/// Set a value every view of this extension sees.
pub fn set_shared(key: &str, value: &Value) {
    host::set_shared(key, &value.to_string())
}

/// A short notice in the key bar.
pub fn notify(text: &str) {
    host::notify(text)
}

/// A line in Orrery Desktop's log for this view (with `ORRERY_LOG`).
pub fn log(text: &str) {
    host::log(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Audit 2026-12-17 P2: every view reads whether it is shown, as `desk.self.shown()` does in TypeScript.
    #[test]
    fn a_view_reads_whether_it_is_shown_as_the_typescript_sdk_does() {
        let shown = |props: Value| {
            State {
                props,
                ..State::default()
            }
            .shown()
        };
        assert!(
            !shown(json!({})),
            "a desktop app that says nothing: not shown outside a pane"
        );
        assert!(
            shown(json!({ "__pane": { "shown": true } })),
            "…and a pane as its pane says"
        );
        assert!(shown(json!({ "__shown": true })) && !shown(json!({ "__shown": false })));
        assert!(
            !shown(json!({ "__shown": false, "__pane": { "shown": true } })),
            "a minimized window hides a pane in front"
        );
        assert!(
            !shown(json!({ "__shown": true, "__pane": { "shown": false } })),
            "a pane's hidden tab"
        );
    }

    #[test]
    fn ok_parses_into_the_type() {
        let r: Outcome<ExecResult> =
            RawOutcome::Ok(r#"{"code":1,"stdout":"a","stderr":"b","truncated":true}"#.into())
                .parse();
        assert_eq!(
            r,
            Outcome::Ok(ExecResult {
                code: 1,
                stdout: "a".into(),
                stderr: "b".into(),
                truncated: true
            })
        );
        let unit: Outcome<()> = RawOutcome::Ok("null".into()).parse();
        assert_eq!(unit, Outcome::Ok(()));
        let dir: Outcome<Vec<DirEntry>> =
            RawOutcome::Ok(r#"[{"name":"src","kind":"dir"}]"#.into()).parse();
        assert_eq!(dir.ok().unwrap()[0].size, None);
    }

    #[test]
    fn a_wrong_shape_is_an_error_that_says_what_came() {
        let r: Outcome<ExecResult> = RawOutcome::Ok(r#""oops""#.into()).parse();
        let Outcome::Error(e) = r else {
            panic!("{r:?}")
        };
        assert!(
            e.contains("oops") && e.contains("Update orrery-view"),
            "{e}"
        );
    }

    #[test]
    fn refused_and_error_pass_through() {
        let r: Outcome<String> = RawOutcome::Refused {
            why: "no".into(),
            fix: "add it".into(),
        }
        .parse();
        assert_eq!(
            r,
            Outcome::Refused {
                why: "no".into(),
                fix: "add it".into()
            }
        );
        let e: Outcome<String> = RawOutcome::Error("gone".into()).parse();
        assert_eq!(e.map(|s| s.len()), Outcome::Error("gone".into()));
    }

    #[test]
    fn a_null_in_the_state_reads_as_missing_and_keeps_the_focused_session() {
        // The desktop's state: a file tab and a stopped session have no terminal; a shell has no launcher.
        let s = read_state(
            r#"{"focused":{"id":"t1","cwd":"/w","run":null,"branch":"main"},
                "agents":[{"id":"t1","cwd":"/w"},{"id":null,"name":"stopped","cwd":null}],
                "tabs":[{"id":null,"title":"readme.md","kind":"view","view":"files:file"}],
                "machines":[{"name":"local","local":true,"connected":true,"ssh":null}],
                "settings":{"list":null},"props":{"path":null}}"#,
        )
        .unwrap();
        let f = s.focused.expect("the focused session");
        assert_eq!(
            (f.cwd.as_str(), f.run, f.branch.as_deref()),
            ("/w", None, Some("main"))
        );
        assert_eq!(
            (
                s.agents.len(),
                s.agents[1].name.as_str(),
                s.agents[1].id.as_str()
            ),
            (2, "stopped", "")
        );
        assert_eq!(s.tabs[0].title, "readme.md");
        assert!(
            s.settings["list"].is_null() && s.props.as_object().unwrap().contains_key("path"),
            "its own values, as sent"
        );
        assert!(
            read_state("not json").is_err()
                && read_state(r#"{"focused":{"id":7}}"#)
                    .unwrap_err()
                    .contains("expected a string")
        );
    }

    #[test]
    fn state_reads_a_partial_object() {
        let s: State =
            serde_json::from_str(r#"{"focused":{"id":"t1","cwd":"/w"},"theme":{"dark":true}}"#)
                .unwrap();
        assert_eq!(s.focused.unwrap().cwd, "/w");
        assert!(s.theme.dark && s.agents.is_empty());
        assert!(!s.theme.desktop());
        let d: State = serde_json::from_str(r#"{"theme":{"name":"desktop"}}"#).unwrap();
        assert!(d.theme.desktop());
    }

    #[test]
    fn natively_every_call_says_why() {
        assert!(
            matches!(exec("git", &["status"], None), Outcome::Error(e) if e.contains("wasm32-wasip2"))
        );
        assert_eq!(state(), State::default());
    }

    #[test]
    fn processes_parses_the_decisions_example_and_the_double_answers_it() {
        let example = json!({ "app": { "pid": 24608, "cpu": 1.3, "memory": 220200960, "frame": 6.0 },
          "views": [ { "key": "files:tree", "ext": "files", "title": "Files", "frame": 0.5 } ],
          "agents": [ { "terminal": "t-01", "name": "claude · shop", "pid": 17564, "cpu": 2.0, "memory": 362807296,
                        "children": [ { "name": "node", "pid": 18002, "cpu": 0.2, "memory": 63963136 } ] } ],
          "extensions": [ { "name": "lsp", "pid": 18344, "cpu": 0.3, "memory": 92274688 } ],
          "remote": [ { "name": "codex · api", "machine": "devbox" } ] });
        assert!(matches!(processes(), Outcome::Error(e) if e.contains("wasm32-wasip2")));
        testing::answer_run("processes", &example);
        let p = processes().ok().expect("parses");
        assert_eq!(p.app.pid, 24608);
        assert_eq!(p.app.frame, 6.0);
        assert_eq!(p.views[0].key, "files:tree");
        assert_eq!(p.agents[0].children[0].memory, 63963136);
        assert_eq!(p.extensions[0].name, "lsp");
        assert_eq!(p.remote[0].machine, "devbox");
        testing::answer_run("processes", &json!({ "app": { "pid": 1 } }));
        let partial = processes().ok().expect("missing fields default");
        assert_eq!((partial.app.pid, partial.app.frame), (1, 0.0));
        assert!(partial.agents.is_empty());
        testing::refuse_run("processes", "no", "add read = [\"processes\"]");
        assert!(matches!(processes(), Outcome::Refused { .. }));
        testing::reset();
    }

    #[test]
    fn a_described_command_is_declared_run_and_answered() {
        let action = Action {
            id: "review.comment".into(),
            title: "Comment".into(),
            description: "Adds a comment.".into(),
            input: json!({ "path": "string" }),
            returns: Value::Null,
            exposed: true,
        };
        let sent = serde_json::to_value(&action).unwrap();
        assert_eq!(sent["input"], json!({ "path": "string" }));
        assert!(sent.get("returns").is_none(), "no returns, no key");
        assert_eq!(command_with(&action), Outcome::Ok(()));
        testing::answer_run("review.comment", &json!({ "id": "c1" }));
        assert_eq!(
            run_action("review.comment", &json!({ "path": "a.rs" })),
            Outcome::Ok(json!({ "id": "c1" }))
        );
        let call = Event::new(
            "command:review.comment",
            r#"{ "input": { "path": "a.rs" }, "caller": { "kind": "agent" }, "call": "call-1" }"#,
        );
        answer(&call, Ok(json!({ "id": "c2" })));
        answer(&Event::new("command:x", "[]"), Ok(Value::Null));
        assert_eq!(
            testing::answered(),
            vec![(
                "call-1".to_owned(),
                json!({ "ok": true, "value": { "id": "c2" } })
            )]
        );
        testing::reset();
    }

    #[test]
    fn timers_ride_the_key_call_and_set_setting_the_run_call() {
        assert_eq!(every_chord(0), "every:1");
        assert_eq!(after_chord(0, "work:1"), "after:0:work:1");
        testing::answer_run(SET_SETTING, &json!({ "file": "/h/config.toml" }));
        assert_eq!(set_setting("mode", "flat"), Outcome::Ok(()));
        testing::refuse_run(SET_SETTING, "not declared", "declare it");
        assert!(matches!(set_setting("x", "y"), Outcome::Refused { .. }));
        testing::reset();
    }

    #[test]
    fn an_agent_carries_its_run_and_branch() {
        let s: State = serde_json::from_str(
            r#"{"focused":{"id":"t1","run":"claude","branch":"main"},"agents":[{"run":null}]}"#,
        )
        .unwrap();
        let f = s.focused.unwrap();
        assert_eq!(
            (f.run.as_deref(), f.branch.as_deref()),
            (Some("claude"), Some("main"))
        );
        assert_eq!(s.agents[0].branch, None);
    }

    #[test]
    fn event_data_that_is_not_json_is_a_string() {
        assert_eq!(Event::new("watch:1", r#""/w/a""#).data, json!("/w/a"));
        assert_eq!(Event::new("x", "raw").data, json!("raw"));
        assert_eq!(Event::new("x", "null").data, Value::Null);
    }
}
