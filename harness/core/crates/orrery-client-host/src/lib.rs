//! Where a renderer plugs in, whether it is linked or spawned.
//!
//! # The rule this crate exists to keep
//!
//! Core may name a *capability*. It may not name an *implementation*. The
//! binary used to hold `match ui { Ratatui => .., Json => .., Ink => .. }` and
//! three hand-written draw loops, which meant the composition root linked two
//! renderers, knew how each one was built, and could not be given a third
//! without being edited. Its own module doc claimed "no privileged client"
//! while doing it.
//!
//! So a renderer is a **contribution**, exactly as a tool or a view already is.
//! It declares a [`ClientDef`]; something registers it; `--ui <id>` finds it in
//! a [`ClientCatalog`]. Nothing above this line knows whether the thing drawing
//! is linked into the process or is a program in another language.
//!
//! # Frames in, intents out
//!
//! A renderer is handed [`Frames`] and a [`Control`] and is told to draw until
//! the frames stop. It never touches a kernel, a hub, a transport or a session:
//! that is what makes the linked renderer unprivileged rather than merely
//! polite, because the in-process one reaches exactly as far as the one on the
//! far end of a pipe.
//!
//! # Where the default comes from
//!
//! A [`Role`], not a name. "Draw for a person" and "emit a machine-readable
//! stream" are capabilities; `ratatui` and `json` are not. The host asks the
//! catalog for the role the situation calls for — [`Role::Human`] at a
//! terminal, [`Role::Machine`] down a pipe — and whichever registered client
//! claims that role answers. A build that registers neither has no default, and
//! says so in a sentence instead of drawing nothing.
//!
//! Implementation plan: `harness/docs/plans/19-extension-seams.md` task C.

#![deny(missing_docs)]
#![forbid(unsafe_code)]

pub mod anim;
pub mod answerers;
pub mod wire;

pub use answerers::{AnswererGuard, Answerers};

use std::collections::BTreeMap;
use std::sync::Arc;

use async_trait::async_trait;
use orrery_agui::Frame;
use orrery_proto::ConsentAnswerKind;

/// Somewhere frames come from: a hub subscription, a pipe, an SSE body, a
/// vector of stored rows.
///
/// Ending is how a renderer learns the run is over. Whoever built the source
/// decides what "over" means — the last frame of a turn, the end of a replay, a
/// dropped connection — and the renderer does not have to care, which is why
/// the same renderer serves `attach`, `replay` and an interactive session.
#[async_trait]
pub trait Frames: Send {
    /// The next frame, or `None` when there are no more.
    async fn next_frame(&mut self) -> Option<Frame>;

    /// Every frame already in hand, for a renderer that draws at a frame
    /// budget rather than per event. An empty vector means the same thing
    /// `None` does: there are no more.
    ///
    /// The default hands over one at a time, which is correct but redraws once
    /// per frame. A source that coalesces — a hub subscription with a tick —
    /// overrides it so a burst of deltas costs one draw, not twenty.
    async fn next_batch(&mut self) -> Vec<Frame> {
        match self.next_frame().await {
            Some(frame) => vec![frame],
            None => Vec::new(),
        }
    }
}

/// What a renderer asks the kernel to do.
///
/// Every method has a default that does nothing, because most of the places a
/// renderer draws have nothing to submit to: a replay has no kernel and an
/// `attach` that was given no prompt has nothing to say. A renderer calls these
/// freely and the host decides whether anybody is listening.
pub trait Control: Send + Sync {
    /// Start a turn with this text.
    fn submit(&self, _text: String) {}
    /// Stop the turn in flight. `^C`, which is not an exit.
    fn cancel(&self) {}
    /// Answer a consent prompt.
    fn consent(&self, _prompt: &str, _answer: ConsentAnswerKind) {}
    /// What a surface produced: a question's choice, a form's values.
    fn intent(&self, _surface: &str, _value: serde_json::Value) {}
    /// An action on a node of the UI document: a list item chosen, a button
    /// pressed (decision 0002).
    fn ui_intent(&self, _node: &str, _action: &str, _value: serde_json::Value) {}
    /// Run a command: `/model`, `/providers`, `/help`.
    ///
    /// Named rather than parsed here: the host owns what a command does, so
    /// every renderer that can type a slash gets the same set.
    fn command(&self, _name: &str, _args: Option<serde_json::Value>) {}
    /// A frame was lost; re-attach from here.
    fn reattach(&self, _since: u64) {}
    /// Watch one state key of one extension (decision 0016): its value now,
    /// and the id every later `orrery.state.changed` frame for it carries.
    /// [`Watches`] turns this into the context API's `watch(ext, key,
    /// on_change)`.
    ///
    /// # Errors
    ///
    /// The key does not exist or is private, or nobody is listening.
    fn watch(&self, _ext: &str, _key: &str) -> Result<Watched, String> {
        Err("this host keeps no extension state".to_owned())
    }
    /// Stop a watch.
    fn unwatch(&self, _watch: u64) {}
    /// `extensions/status` (decision 0066 §9): every extension's process,
    /// state and cost, and the kernel's, as `orrery ext list` reads it.
    ///
    /// # Errors
    ///
    /// Nobody behind this control reports extensions.
    fn extensions_status(&self) -> Result<serde_json::Value, String> {
        Err("this host does not report its extensions".to_owned())
    }
}

/// What [`Control::watch`] answers.
#[derive(Clone, Debug, PartialEq)]
pub struct Watched {
    /// The id every change for it carries.
    pub watch: u64,
    /// The value now.
    pub value: serde_json::Value,
}

/// What a renderer's watch is told each value with.
pub type OnChange = Box<dyn FnMut(&serde_json::Value) + Send>;

/// The context API's `watch(ext, key, on_change)` for a renderer
/// (decision 0016): the same call an extension makes on its `ExtCtx`, over
/// [`Control`], with the changes picked out of the frame stream.
#[derive(Default)]
pub struct Watches {
    by_id: std::collections::HashMap<u64, OnChange>,
}

impl std::fmt::Debug for Watches {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Watches")
            .field("watching", &self.by_id.len())
            .finish()
    }
}

/// Stops one watch: [`Watches::unwatch`] it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[must_use = "keep it to stop the watch later"]
pub struct Unwatch(pub u64);

impl Watches {
    /// Watch `ext`'s `key`: `on_change` is called with its value now, then
    /// with every value [`Watches::dispatch`] sees for it.
    ///
    /// # Errors
    ///
    /// As [`Control::watch`].
    pub fn watch(
        &mut self,
        control: &dyn Control,
        ext: &str,
        key: &str,
        mut on_change: impl FnMut(&serde_json::Value) + Send + 'static,
    ) -> Result<Unwatch, String> {
        let watched = control.watch(ext, key)?;
        on_change(&watched.value);
        self.by_id.insert(watched.watch, Box::new(on_change));
        Ok(Unwatch(watched.watch))
    }

    /// Stop one watch.
    pub fn unwatch(&mut self, control: &dyn Control, watch: Unwatch) {
        if self.by_id.remove(&watch.0).is_some() {
            control.unwatch(watch.0);
        }
    }

    /// Stop every watch: the renderer is going away.
    pub fn unwatch_all(&mut self, control: &dyn Control) {
        for (id, _) in self.by_id.drain() {
            control.unwatch(id);
        }
    }

    /// Hand a frame's `orrery.state.changed` to the watch it names. True when
    /// it was one of this renderer's.
    pub fn dispatch(&mut self, name: &str, value: &serde_json::Value) -> bool {
        if name != "orrery.state.changed" {
            return false;
        }
        let Some(id) = value.get("watch").and_then(serde_json::Value::as_u64) else {
            return false;
        };
        match self.by_id.get_mut(&id) {
            Some(on_change) => {
                on_change(value.get("value").unwrap_or(&serde_json::Value::Null));
                true
            }
            None => false,
        }
    }
}

/// A control nobody is listening to. `replay`, and a passive `attach`.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoControl;

impl Control for NoControl {}

/// What a renderer could not do.
#[derive(Debug, thiserror::Error)]
pub enum RenderError {
    /// There was no terminal to draw in, and no fallback was wanted.
    #[error("there is no terminal to draw in: {0}")]
    NoTerminal(#[source] std::io::Error),
    /// Whatever the output said.
    #[error(transparent)]
    Io(#[from] std::io::Error),
    /// Whatever the renderer said.
    #[error("{0}")]
    Renderer(String),
}

/// What the host can tell a renderer before it opens.
#[derive(Clone, Copy, Debug, Default)]
pub struct RenderCtx {
    /// Whether stdout is a terminal. A renderer with no terminal may still draw
    /// — into a buffer, so a piped session shows the turn — but it must not
    /// reach for raw mode.
    pub tty: bool,
    /// Whether there is a person at a keyboard this renderer may read.
    ///
    /// False for `attach` and `replay`, which watch rather than converse. A
    /// renderer that grabbed the keyboard there would take `^C` away from the
    /// shell for a session it cannot submit to.
    pub interactive: bool,
    /// This client's own connection (decision 0058 §5): a flow's question
    /// whose `requester` is another is drawn read-only. `0` in-process.
    pub conn: orrery_proto::ConnId,
}

/// A renderer, drawing until the frames stop.
#[async_trait]
pub trait Renderer: Send {
    /// Draw every frame `frames` yields, sending anything the person asked for
    /// back through `control`.
    ///
    /// # Errors
    ///
    /// [`RenderError`] when the output would not take it.
    async fn render(
        &mut self,
        frames: &mut dyn Frames,
        control: &dyn Control,
    ) -> Result<(), RenderError>;
}

/// How a linked renderer is made, once per attach.
///
/// A factory rather than a value because opening is fallible and stateful —
/// raw mode, a panic hook, a terminal handle — and because one registration
/// serves an interactive session, an `attach` and a `replay` in the same
/// process.
pub trait RendererFactory: Send + Sync {
    /// Open one.
    ///
    /// # Errors
    ///
    /// [`RenderError`] when this renderer cannot draw in these conditions at
    /// all. A renderer that has a degraded mode should use it rather than fail:
    /// a piped session is still meant to show the turn.
    fn open(&self, ctx: RenderCtx) -> Result<Box<dyn Renderer>, RenderError>;
}

/// What a client is for, which is how a default is chosen without naming one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// Draws for a person. The default when stdout is a terminal.
    Human,
    /// Emits a machine-readable stream. The default when stdout is not a
    /// terminal, and what `--json` asks for by capability rather than by name.
    Machine,
    /// Neither. Selected only by `--ui <id>`.
    Named,
}

/// How a client reaches the frames.
pub enum ClientKind {
    /// Linked into this process, registered by whatever built the binary.
    InProcess(Arc<dyn RendererFactory>),
    /// Declared by an installed extension's `[[provides.clients]]`
    /// (decision 0037). Starting one is the host client role, plan 36 task 2.
    Declared(Arc<DeclaredClient>),
    /// Declared by an installed `native` package and linked into this build
    /// (decision 0037 §3, plan 36 task 6): the manifest is the package's, the
    /// renderer is the one the binary links under the manifest's `entry`.
    Native(Arc<DeclaredClient>, Arc<dyn RendererFactory>),
}

/// What an extension's `[[provides.clients]]` entry hands the catalog.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeclaredClient {
    /// The extension that provides it.
    pub ext: String,
    /// What to run, relative to the extension's directory.
    pub entry: String,
    /// Every element id it draws, the required-to-run set included.
    pub draws: Vec<String>,
    /// The `[grants] client` it holds, as the manifest spells them.
    pub grants: Vec<String>,
    /// The `orrery.toml` it was declared in, so the host can start it.
    /// Empty when the declaration has no file (a test's).
    pub manifest_file: std::path::PathBuf,
}

impl std::fmt::Debug for ClientKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ClientKind::InProcess(_) => f.write_str("InProcess(..)"),
            ClientKind::Declared(d) => f.debug_tuple("Declared").field(&d.ext).finish(),
            ClientKind::Native(d, _) => f.debug_tuple("Native").field(&d.ext).finish(),
        }
    }
}

/// One client the build can select.
#[derive(Debug)]
pub struct ClientDef {
    /// The id `--ui` names it by.
    pub id: String,
    /// What to call it in help and errors. The id, when unset.
    pub label: Option<String>,
    /// What it is for.
    pub role: Role,
    /// How it reaches the frames.
    pub kind: ClientKind,
    /// Part of the kernel rather than an installed extension: the json
    /// output (decision 0040 §3). Sorts after every installed client, so an
    /// installed `machine` client replaces it in the automatic pick.
    pub builtin: bool,
}

impl ClientDef {
    /// A linked renderer.
    #[must_use]
    pub fn in_process(
        id: impl Into<String>,
        label: impl Into<String>,
        role: Role,
        factory: Arc<dyn RendererFactory>,
    ) -> Self {
        Self {
            id: id.into(),
            label: Some(label.into()),
            role,
            kind: ClientKind::InProcess(factory),
            builtin: false,
        }
    }

    /// A client an installed extension declares.
    #[must_use]
    pub fn from_extension(
        id: impl Into<String>,
        label: Option<String>,
        role: Role,
        client: DeclaredClient,
    ) -> Self {
        Self {
            id: id.into(),
            label,
            role,
            kind: ClientKind::Declared(Arc::new(client)),
            builtin: false,
        }
    }

    /// A client an installed `native` package declares, drawn by the renderer
    /// this build links for its entry.
    #[must_use]
    pub fn native(
        id: impl Into<String>,
        label: Option<String>,
        role: Role,
        client: DeclaredClient,
        factory: Arc<dyn RendererFactory>,
    ) -> Self {
        Self {
            id: id.into(),
            label,
            role,
            kind: ClientKind::Native(Arc::new(client), factory),
            builtin: false,
        }
    }

    /// Mark this one as the kernel's own.
    #[must_use]
    pub fn builtin(mut self) -> Self {
        self.builtin = true;
        self
    }

    /// What to call it.
    #[must_use]
    pub fn label(&self) -> &str {
        self.label.as_deref().unwrap_or(&self.id)
    }

    /// The factory, if this one is linked in.
    #[must_use]
    pub fn factory(&self) -> Option<&Arc<dyn RendererFactory>> {
        match &self.kind {
            ClientKind::InProcess(factory) | ClientKind::Native(_, factory) => Some(factory),
            ClientKind::Declared(_) => None,
        }
    }

    /// What its extension declared, if this one is a package's client.
    #[must_use]
    pub fn declared(&self) -> Option<&Arc<DeclaredClient>> {
        match &self.kind {
            ClientKind::Declared(d) | ClientKind::Native(d, _) => Some(d),
            _ => None,
        }
    }
}

/// Every client this build can select, linked and described alike.
///
/// One catalog rather than "the builtins, plus the others": a name clash is
/// decided by registration order and nothing else, and the error that lists
/// what exists lists both kinds in one sorted line.
#[derive(Debug, Default)]
pub struct ClientCatalog {
    defs: BTreeMap<String, Arc<ClientDef>>,
    order: Vec<String>,
    /// Every element id an installed extension provides, beyond the core set
    /// (decision 0039): what a client's claim can name and be known.
    known: std::collections::BTreeSet<String>,
}

impl ClientCatalog {
    /// Nothing registered.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Add one. **First registration wins** a clash, so a configuration table
    /// cannot take an id away from a renderer the build linked in — the linked
    /// one always works, and a `[ui.json]` describing a program that is not
    /// installed would otherwise break `--json` on that machine.
    pub fn register(&mut self, def: ClientDef) {
        let id = def.id.clone();
        if self.defs.contains_key(&id) {
            return;
        }
        self.order.push(id.clone());
        self.defs.insert(id, Arc::new(def));
    }

    /// Record the elements installed extensions provide.
    pub fn set_known(&mut self, known: std::collections::BTreeSet<String>) {
        self.known = known;
    }

    /// The elements installed extensions provide, beyond the core set.
    #[must_use]
    pub fn known(&self) -> &std::collections::BTreeSet<String> {
        &self.known
    }

    /// One client, by the id `--ui` names.
    #[must_use]
    pub fn get(&self, id: &str) -> Option<Arc<ClientDef>> {
        self.defs.get(id).cloned()
    }

    /// Every id, sorted, which is the order an error lists them in.
    #[must_use]
    pub fn ids(&self) -> Vec<&str> {
        self.defs.keys().map(String::as_str).collect()
    }

    /// Whether this build can draw at all.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.defs.is_empty()
    }

    /// Every client that fits a role, in the order an automatic pick takes
    /// them: installed clients first, sorted by id (never registration or
    /// directory order), then the kernel's own.
    #[must_use]
    pub fn fitting(&self, role: Role) -> Vec<Arc<ClientDef>> {
        let mut out: Vec<Arc<ClientDef>> = self
            .defs
            .values()
            .filter(|def| def.role == role)
            .cloned()
            .collect();
        // `defs` is a BTreeMap, so this is already by id; a stable sort on
        // `builtin` moves the kernel's own to the end and keeps that order.
        out.sort_by_key(|def| def.builtin);
        out
    }

    /// The first client of a role, by [`fitting`](Self::fitting)'s order.
    #[must_use]
    pub fn for_role(&self, role: Role) -> Option<Arc<ClientDef>> {
        self.fitting(role).into_iter().next()
    }

    /// The kernel's own machine output (decision 0040 §3), which `--json`
    /// names by capability. Falls back to the first `machine` client only when
    /// a build has no kernel output at all.
    #[must_use]
    pub fn machine_output(&self) -> Option<Arc<ClientDef>> {
        self.defs
            .values()
            .find(|def| def.builtin && def.role == Role::Machine)
            .cloned()
            .or_else(|| self.for_role(Role::Machine))
    }

    /// Which client runs (decision 0040 §2), in order:
    ///
    /// 1. `ui` (`--ui <id>`), which must be installed;
    /// 2. `config_default` (`[ui] default`), same rule;
    /// 3. the first client of the fitting role, `human` at a terminal and
    ///    `machine` otherwise, with a notice when more than one fits;
    /// 4. an error saying what to install.
    ///
    /// # Errors
    ///
    /// [`ResolveError`], whose message says what to do.
    pub fn resolve(
        &self,
        ui: Option<&str>,
        config_default: Option<&str>,
        tty: bool,
    ) -> Result<Picked, ResolveError> {
        for (id, via) in [(ui, Via::Flag), (config_default, Via::Config)] {
            if let Some(id) = id {
                return match self.get(id) {
                    Some(def) => Ok(Picked { def, notice: None }),
                    None => Err(ResolveError::NotInstalled {
                        id: id.to_owned(),
                        via,
                        installed: self.ids().into_iter().map(str::to_owned).collect(),
                    }),
                };
            }
        }
        let role = if tty { Role::Human } else { Role::Machine };
        let fits = self.fitting(role);
        let Some(def) = fits.first().cloned() else {
            return Err(ResolveError::NoClient { role });
        };
        let notice = (fits.len() > 1).then(|| {
            format!(
                "using {} ({} clients installed; set [ui] default to choose)",
                def.id,
                fits.len()
            )
        });
        Ok(Picked { def, notice })
    }
}

/// How a client was named, for the message that says it is missing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Via {
    /// `--ui <id>`.
    Flag,
    /// `[ui] default = "<id>"`.
    Config,
}

/// The client [`ClientCatalog::resolve`] chose.
#[derive(Debug)]
pub struct Picked {
    /// It.
    pub def: Arc<ClientDef>,
    /// One line for the person when the pick was a choice among several.
    pub notice: Option<String>,
}

/// No client could be chosen.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum ResolveError {
    /// Named by `--ui` or `[ui] default`, and not installed.
    #[error(
        "client \"{id}\" is not installed — orrery install <source>{}{}",
        match .via { Via::Flag => "", Via::Config => " (named by [ui] default)" },
        if .installed.is_empty() { String::new() } else { format!("\ninstalled: {}", .installed.join(", ")) }
    )]
    NotInstalled {
        /// What was named.
        id: String,
        /// How.
        via: Via,
        /// What is installed, sorted.
        installed: Vec<String>,
    },
    /// Nothing of the fitting role.
    #[error("{}", match .role {
        Role::Human => "no client installed — ratatui ships beside orrery in extensions/; reinstall orrery, or use --ui json or run -p".to_owned(),
        _ => "no machine client available — set [ui] default, or use --json".to_owned(),
    })]
    NoClient {
        /// The role that was wanted.
        role: Role,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Never;

    impl RendererFactory for Never {
        fn open(&self, _ctx: RenderCtx) -> Result<Box<dyn Renderer>, RenderError> {
            Err(RenderError::Renderer("a test factory never opens".into()))
        }
    }

    fn def(id: &str, role: Role) -> ClientDef {
        ClientDef::in_process(id, id, role, Arc::new(Never))
    }

    fn declared(id: &str, role: Role) -> ClientDef {
        ClientDef::from_extension(
            id,
            None,
            role,
            DeclaredClient {
                ext: format!("{id}-pkg"),
                entry: "main".into(),
                draws: vec![],
                grants: vec!["draw".into()],
                manifest_file: Default::default(),
            },
        )
    }

    fn picked(
        catalog: &ClientCatalog,
        ui: Option<&str>,
        default: Option<&str>,
        tty: bool,
    ) -> String {
        catalog
            .resolve(ui, default, tty)
            .expect("resolves")
            .def
            .id
            .clone()
    }

    /// 0040 §2.4: nothing at a terminal says what to install, and quits.
    #[test]
    fn nothing_installed_at_a_terminal_says_what_to_install() {
        let catalog = ClientCatalog::new();
        assert!(catalog.is_empty());
        let err = catalog.resolve(None, None, true).expect_err("nothing fits");
        assert_eq!(
            err.to_string(),
            "no client installed — ratatui ships beside orrery in extensions/; reinstall orrery, or use --ui json or run -p"
        );
        assert!(catalog.resolve(None, None, false).is_err());
    }

    /// 0040 §2.3: the default is chosen by role, so core never has to know a
    /// name, and a terminal does NOT fall back to a machine client.
    #[test]
    fn the_default_is_a_role_not_a_name() {
        let mut catalog = ClientCatalog::new();
        catalog.register(declared("drawing", Role::Human));
        catalog.register(declared("events", Role::Machine));
        assert_eq!(picked(&catalog, None, None, true), "drawing");
        assert_eq!(picked(&catalog, None, None, false), "events");

        let mut only_machine = ClientCatalog::new();
        only_machine.register(declared("events", Role::Machine));
        assert!(
            only_machine.resolve(None, None, true).is_err(),
            "no human client at a terminal"
        );
    }

    /// 0040 §2.3: first by id, never by registration order.
    #[test]
    fn the_first_of_the_role_is_by_id_not_registration_order() {
        let mut catalog = ClientCatalog::new();
        catalog.register(declared("zed", Role::Human));
        catalog.register(declared("alpha", Role::Human));
        assert_eq!(picked(&catalog, None, None, true), "alpha");
    }

    /// 0040 §2.3: several fit, one line names the pick and how to change it;
    /// one fitting client is silent.
    #[test]
    fn several_that_fit_produce_a_notice() {
        let mut catalog = ClientCatalog::new();
        catalog.register(declared("ratatui", Role::Human));
        assert!(catalog.resolve(None, None, true).unwrap().notice.is_none());
        catalog.register(declared("ink", Role::Human));
        let notice = catalog
            .resolve(None, None, true)
            .unwrap()
            .notice
            .expect("a notice");
        assert_eq!(
            notice,
            "using ink (2 clients installed; set [ui] default to choose)"
        );
    }

    /// 0040 §2.1 and 2.2: the flag beats the config default beats the role,
    /// and a named client that is not installed is an error, never a guess.
    #[test]
    fn the_flag_then_the_config_default_then_the_role() {
        let mut catalog = ClientCatalog::new();
        catalog.register(declared("ink", Role::Human));
        catalog.register(declared("ratatui", Role::Human));
        catalog.register(declared("acme", Role::Named));
        assert_eq!(
            picked(&catalog, Some("acme"), Some("ratatui"), true),
            "acme"
        );
        assert_eq!(picked(&catalog, None, Some("ratatui"), true), "ratatui");
        assert!(
            catalog
                .resolve(None, Some("ratatui"), true)
                .unwrap()
                .notice
                .is_none()
        );

        let flag = catalog
            .resolve(Some("nope"), Some("ink"), true)
            .expect_err("not installed");
        assert_eq!(
            flag.to_string(),
            "client \"nope\" is not installed — orrery install <source>\ninstalled: acme, ink, ratatui"
        );
        let config = catalog
            .resolve(None, Some("nope"), true)
            .expect_err("not installed");
        assert!(
            config
                .to_string()
                .starts_with("client \"nope\" is not installed — orrery install <source>")
        );
        assert!(config.to_string().contains("[ui] default"), "{config}");
    }

    /// 0040 §3: the kernel's own output is the last resort for the machine
    /// role, an installed machine client replaces it in the automatic pick,
    /// and `machine_output` (what `--json` names) is always the kernel's.
    #[test]
    fn the_kernel_output_is_last_and_is_what_json_names() {
        let mut catalog = ClientCatalog::new();
        catalog.register(def("json", Role::Machine).builtin());
        assert_eq!(picked(&catalog, None, None, false), "json");
        assert!(
            catalog.resolve(None, None, true).is_err(),
            "json draws nothing at a terminal"
        );

        catalog.register(declared("aaa-lines", Role::Machine));
        assert_eq!(picked(&catalog, None, None, false), "aaa-lines");
        assert_eq!(catalog.machine_output().expect("kernel output").id, "json");
        assert_eq!(picked(&catalog, Some("json"), None, false), "json");
    }
}
