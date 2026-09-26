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

use std::collections::BTreeMap;
use std::sync::Arc;

use async_trait::async_trait;
use orrery_agui::Frame;
use orrery_client_spec::{ClientRegistry, ClientSpec};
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
        f.debug_struct("Watches").field("watching", &self.by_id.len()).finish()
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
    /// A program to start, described by a `[ui.<id>]` table.
    External(Arc<ClientSpec>),
}

impl std::fmt::Debug for ClientKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ClientKind::InProcess(_) => f.write_str("InProcess(..)"),
            ClientKind::External(spec) => f.debug_tuple("External").field(&spec.id).finish(),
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
        }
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
            ClientKind::InProcess(factory) => Some(factory),
            ClientKind::External(_) => None,
        }
    }

    /// The spec, if this one is a program to start.
    #[must_use]
    pub fn spec(&self) -> Option<&Arc<ClientSpec>> {
        match &self.kind {
            ClientKind::External(spec) => Some(spec),
            ClientKind::InProcess(_) => None,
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

    /// Add every `[ui.<id>]` table a configuration described.
    pub fn register_described(&mut self, registry: &ClientRegistry) {
        for id in registry.ids() {
            let Some(spec) = registry.get(id) else {
                continue;
            };
            self.register(ClientDef {
                id: id.to_owned(),
                label: spec.label.clone(),
                role: Role::Named,
                kind: ClientKind::External(spec),
            });
        }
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

    /// The first client registered for a role, in registration order.
    #[must_use]
    pub fn for_role(&self, role: Role) -> Option<Arc<ClientDef>> {
        self.order
            .iter()
            .filter_map(|id| self.defs.get(id))
            .find(|def| def.role == role)
            .cloned()
    }

    /// What to use when nobody said: a human renderer at a terminal, a machine
    /// one down a pipe.
    #[must_use]
    pub fn default_for(&self, tty: bool) -> Option<Arc<ClientDef>> {
        if tty {
            self.for_role(Role::Human)
                .or_else(|| self.for_role(Role::Machine))
        } else {
            self.for_role(Role::Machine)
        }
    }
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

    /// A build that registered nothing has no default, and says so by answering
    /// `None` rather than by drawing nothing.
    #[test]
    fn an_empty_catalog_has_no_default() {
        let catalog = ClientCatalog::new();
        assert!(catalog.is_empty());
        assert!(catalog.default_for(true).is_none());
        assert!(catalog.default_for(false).is_none());
        assert!(catalog.ids().is_empty());
    }

    /// The default is chosen by role, so core never has to know a name.
    #[test]
    fn the_default_is_a_role_not_a_name() {
        let mut catalog = ClientCatalog::new();
        catalog.register(def("drawing", Role::Human));
        catalog.register(def("events", Role::Machine));

        assert_eq!(
            catalog.default_for(true).expect("a tty default").id,
            "drawing"
        );
        assert_eq!(
            catalog.default_for(false).expect("a pipe default").id,
            "events"
        );
    }

    /// With no human renderer linked in, a terminal falls back to the machine
    /// one rather than to nothing.
    #[test]
    fn a_terminal_falls_back_to_the_machine_renderer() {
        let mut catalog = ClientCatalog::new();
        catalog.register(def("events", Role::Machine));
        assert_eq!(catalog.default_for(true).expect("a fallback").id, "events");
    }

    /// A described client joins the same catalog and is selectable by id, but
    /// never becomes a default: nobody asked for it.
    #[test]
    fn a_described_client_is_selectable_but_never_default() {
        let tables: toml::Table = "[acme]\ncommand = \"acme-client\"\n"
            .parse()
            .expect("the fixture parses");
        let mut catalog = ClientCatalog::new();
        catalog.register(def("events", Role::Machine));
        catalog.register_described(&ClientRegistry::discover(&tables));

        assert_eq!(catalog.ids(), vec!["acme", "events"]);
        let acme = catalog.get("acme").expect("acme is registered");
        assert_eq!(acme.role, Role::Named);
        assert_eq!(
            acme.spec().expect("a described client").command,
            "acme-client"
        );
        assert_eq!(catalog.default_for(true).expect("a default").id, "events");
    }

    /// A table may not take an id away from a renderer the build linked in.
    #[test]
    fn a_linked_renderer_keeps_its_id() {
        let tables: toml::Table = "[events]\ncommand = \"not-this-one\"\n"
            .parse()
            .expect("the fixture parses");
        let mut catalog = ClientCatalog::new();
        catalog.register(def("events", Role::Machine));
        catalog.register_described(&ClientRegistry::discover(&tables));

        let events = catalog.get("events").expect("events is registered");
        assert!(events.factory().is_some(), "the linked renderer still wins");
    }
}
