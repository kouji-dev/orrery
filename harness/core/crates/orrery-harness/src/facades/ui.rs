//! `ui/notify` and `ui/status` (decision 0083 §2–3): the host's own toast and
//! status line, labelled with the extension, drawn by the client's
//! [`UiPort`](super::UiPort).
//!
//! `ui/show` and `ui/hide` (decision 0088): one checked call places a surface
//! for an extension (owner `ext:<id>`) and, through [`Ports::show`], for the
//! agent's core tools (owner `agent`). The checks, in order: the id is not
//! one of the host's own elements, the surface and its fallback are valid,
//! the fallback draws with core elements only, and `ui(<placement>)` allows
//! it. Each refusal says what to do. What passes is written to the session
//! log (`ui.placed`, `ui.unplaced`) and drawn by the client.

use std::sync::{Arc, Weak};

use orrery_ext_api::facades::UiFacade;
use orrery_ext_api::offer::ExtRegistry;
use orrery_ext_api::wire::{
    UiA2uiParams, UiHideParams, UiNotifyParams, UiShowParams, UiStatusParams,
};
use orrery_proto::{Event, Placed, PlacedState, Placement, Surface, SurfaceKind};
use parking_lot::Mutex;

use super::{HostFacades, Ports, Projector, UiPort};

#[async_trait::async_trait]
impl UiFacade for HostFacades {
    async fn notify(&self, ext: &str, params: UiNotifyParams) -> Result<(), String> {
        // No client yet: held for it. `run -p`'s client says it on stderr.
        self.ports.notify(ext, params.level, &params.text);
        Ok(())
    }

    async fn status(&self, ext: &str, params: UiStatusParams) -> Result<(), String> {
        // Before a client exists the latest text per key waits for it.
        self.ports.status(ext, &params.key, params.text.as_deref());
        Ok(())
    }

    async fn show(&self, ext: &str, params: UiShowParams) -> Result<(), String> {
        self.ports.show(&format!("ext:{ext}"), params)
    }

    async fn hide(&self, ext: &str, params: UiHideParams) -> Result<(), String> {
        self.ports.hide(&format!("ext:{ext}"), &params.id);
        Ok(())
    }

    async fn a2ui(&self, ext: &str, params: UiA2uiParams) -> Result<(), String> {
        self.ports.a2ui(&format!("ext:{ext}"), params)
    }
}

/// What placing needs beyond the client: config, the policy, the log, and
/// what was placed before a client was there to draw it.
#[derive(Default)]
pub(crate) struct Placing {
    pub(super) config: orrery_config::Placements,
    policy: Option<Arc<orrery_policy::PolicyEngine>>,
    pub(super) recorder: Option<crate::resume::Recorder>,
    offers: Weak<ExtRegistry>,
    /// Placed before [`Ports::set_ui`], in arrival order; handed over then.
    pending: Mutex<Vec<(Placed, Surface)>>,
    /// A2UI surfaces: what is declared, shown, and each one's data model
    /// (decision 0122).
    pub(super) components: super::components::Components,
    /// The ports this belongs to, for a coalesced data update's timer.
    pub(super) me: Weak<Ports>,
}

impl Placing {
    pub(crate) fn new(
        config: orrery_config::Placements,
        policy: Option<Arc<orrery_policy::PolicyEngine>>,
        recorder: Option<crate::resume::Recorder>,
        offers: Weak<ExtRegistry>,
        limits: &orrery_config::Limits,
        me: Weak<Ports>,
    ) -> Self {
        Self {
            config,
            policy,
            recorder,
            offers,
            pending: Mutex::default(),
            components: super::components::Components::new(limits),
            me,
        }
    }

    /// A client arrived: what config hides, what waited, and the view
    /// bindings' projector.
    pub(crate) fn attach(&self, port: &dyn UiPort) {
        let hidden: Vec<String> = self
            .config
            .shown
            .iter()
            .filter(|(_, shown)| !**shown)
            .map(|(e, _)| e.clone())
            .collect();
        if !hidden.is_empty() {
            port.chrome(&hidden);
        }
        // Structures before the placements that name them (decision 0122 §3).
        for (name, structure) in self.components.structures() {
            port.structure(&name, &structure);
        }
        for (placed, surface) in std::mem::take(&mut *self.pending.lock()) {
            match super::components::first_ops(&surface) {
                Some(ops) => port.component(placed, surface, ops),
                None => port.place(placed, surface),
            }
        }
        port.views(view_projector(
            self.offers.clone(),
            self.config.views.clone(),
        ));
    }
}

impl Ports {
    /// **The one checked entry for placing a surface** (decision 0088), for
    /// any owner: `ext:<id>` (an extension's `ui/show`) or `agent` (the core
    /// `ui.show` tool). The same `(owner, id)` replaces in place; a new
    /// placement moves it; an owner never touches another's.
    ///
    /// # Errors
    ///
    /// A reserved id (`input`, `consent`, `trust`), a surface or fallback that
    /// fails its schema, a fallback naming a non-core element, or a
    /// `ui(<placement>)` rule that does not allow it: each says the fix.
    pub fn show(&self, owner: &str, params: UiShowParams) -> Result<(), String> {
        params.check()?;
        let id = &params.id;
        if orrery_config::placements::HOST_ONLY.contains(&id.as_str()) {
            return Err(format!(
                "ui.show `{id}`: `input`, `consent` and `trust` are the host's alone (decision 0087) and take nothing from anyone: show it under another id"
            ));
        }
        if params.surface.is_none() {
            return self.show_component(owner, params);
        }
        // A fixed surface under a surface's id replaces it.
        let UiShowParams {
            id,
            placement,
            surface,
            fallback,
            title,
            ..
        } = params;
        let Some(surface) = surface else {
            unreachable!("checked above")
        };
        surface.validate().map_err(|e| {
            format!(
                "ui.show `{id}`: `surface` is not valid: {e}. Fix the surface and show it again"
            )
        })?;
        if let Some(fallback) = &fallback {
            fallback
                .validate()
                .map_err(|e| format!("ui.show `{id}`: `fallback` is not valid: {e}. Fix the fallback, or leave it out"))?;
            if let Some(kind) = non_core(fallback) {
                return Err(format!(
                    "ui.show `{id}`: the fallback uses `{kind}`, which is not a core element, so a client that cannot draw the surface cannot draw its fallback either (decision 0086): build the fallback from core kinds (text, markdown, table, …), or leave it out"
                ));
            }
        }
        let placement = self
            .placing
            .config
            .placed
            .get(&id)
            .copied()
            .unwrap_or(placement);
        self.allowed(owner, &id, placement)?;
        // A surface under a component's id replaces the component.
        self.placing.components.forget(owner, &id);
        let placed = Placed {
            matches: None,
            id,
            placement,
            owner: owner.to_owned(),
            title,
            state: PlacedState::Live,
            fallback,
        };
        if let Some(log) = &self.placing.recorder {
            log.record(orrery_session::EntryKind::UiPlaced {
                placed: placed.clone(),
                surface: surface.clone(),
            });
        }
        self.place(placed, surface);
        Ok(())
    }

    /// Remove what `owner` placed under `id`. Nothing there is not an error.
    pub fn hide(&self, owner: &str, id: &str) {
        // Its data goes; a structure stays cached (decision 0092 §4).
        self.placing.components.forget(owner, id);
        if let Some(log) = &self.placing.recorder {
            log.record(orrery_session::EntryKind::UiUnplaced {
                id: id.to_owned(),
                owner: owner.to_owned(),
            });
        }
        match self.ui() {
            Some(ui) => ui.unplace(owner, id),
            None => self
                .placing
                .pending
                .lock()
                .retain(|(p, _)| !(p.owner == owner && p.id == id)),
        }
    }

    /// The supervisor's signal: `ext` crashed (`Stopped`) or is back
    /// (`Live`). What it placed and its status segments say so.
    pub fn ext_state(&self, ext: &str, state: PlacedState) {
        if let Some(ui) = self.ui() {
            ui.ext_state(ext, state);
        }
    }

    /// The supervisor's signal: `ext` was unloaded or uninstalled. What it
    /// placed and its status segments go (not written to the log: a resumed
    /// session still shows them, drawn by their fallback or text).
    pub fn ext_removed(&self, ext: &str) {
        let owner = format!("ext:{ext}");
        self.placing.components.forget_owner(&owner);
        match self.ui() {
            Some(ui) => ui.ext_removed(ext),
            None => self
                .placing
                .pending
                .lock()
                .retain(|(p, _)| p.owner != owner),
        }
    }

    /// A resumed session's placements, as the log last left them.
    pub fn restore(&self, placements: Vec<(Placed, Surface)>) {
        for (mut placed, surface) in placements {
            // A move saved since (`/ui move`, `[ui.placements]`) wins over the log.
            if let Some(&placement) = self.placing.config.placed.get(&placed.id) {
                placed.placement = placement;
            }
            if super::components::first_ops(&surface).is_some() {
                self.restore_component(placed, &surface);
                continue;
            }
            self.place(placed, surface);
        }
    }

    /// The manifests' `[[provides.placements]]` (decision 0088 §5), drawn
    /// loading before their extension is up; its first `ui.show` with the
    /// same id replaces each. One already placed (a resumed session's) is
    /// left as it is.
    pub fn loading(&self, decls: Vec<(String, orrery_ext_api::manifest::PlacementDecl)>) {
        for (ext, decl) in decls {
            let owner = format!("ext:{ext}");
            if self
                .placing
                .pending
                .lock()
                .iter()
                .any(|(p, _)| p.owner == owner && p.id == decl.id)
            {
                continue;
            }
            let placement = self
                .placing
                .config
                .placed
                .get(&decl.id)
                .copied()
                .unwrap_or(decl.placement);
            if self.allowed(&owner, &decl.id, placement).is_err() {
                // Its own `ui.show` says why; nothing to draw meanwhile.
                continue;
            }
            let mut surface = Surface::new(SurfaceKind::Text {
                value: format!("{} · loading", decl.title),
                style: Some(orrery_proto::TextStyle::Muted),
            });
            surface.status = Some(orrery_proto::Status::Pending);
            let placed = Placed {
                id: decl.id,
                placement,
                owner,
                title: Some(decl.title),
                state: PlacedState::Loading,
                fallback: None,
                matches: None,
            };
            self.place(placed, surface);
        }
    }

    /// To the client, or held for it.
    pub(super) fn place(&self, placed: Placed, surface: Surface) {
        match self.ui() {
            Some(ui) => ui.place(placed, surface),
            None => self.hold(placed, surface),
        }
    }

    /// Held for the client that is not there yet: the latest per
    /// `(owner, id)`, moved to the end when its placement changed.
    pub(super) fn hold(&self, placed: Placed, surface: Surface) {
        let mut pending = self.placing.pending.lock();
        match pending
            .iter()
            .position(|(p, _)| p.owner == placed.owner && p.id == placed.id)
        {
            Some(at) if pending[at].0.placement == placed.placement => {
                pending[at] = (placed, surface)
            }
            Some(at) => {
                pending.remove(at);
                pending.push((placed, surface));
            }
            None => pending.push((placed, surface)),
        }
    }

    /// `ui(<placement>)` for `owner`, naming the rule when it is not allowed.
    pub(super) fn allowed(
        &self,
        owner: &str,
        id: &str,
        placement: Placement,
    ) -> Result<(), String> {
        let Some(policy) = &self.placing.policy else {
            return Ok(());
        };
        let subject: orrery_proto::Subject =
            owner.parse().map_err(|e| format!("ui.show `{id}`: {e}"))?;
        let decision = policy.check_placement(placement, &subject);
        let rule = policy.rules().rule(decision.rule()).map_or_else(
            || "the default rules".to_owned(),
            |r| format!("the rule `{}`", r.text),
        );
        match decision.verdict() {
            orrery_policy::Verdict::Allow => Ok(()),
            orrery_policy::Verdict::Deny => Err(format!(
                "ui.show `{id}` on `{placement}` was denied to `{owner}` by {rule}: allow `ui({placement})` under [permissions] (see /permissions), or choose another placement"
            )),
            _ => Err(format!(
                "ui.show `{id}` on `{placement}` asks consent for `{owner}` ({rule}), and a placement cannot wait on a question: allow `ui({placement})` under [permissions] (see /permissions)"
            )),
        }
    }
}

/// The session's [`Ports`], set once they exist: what the agent's `ui.*`
/// tools and the life-event followers reach. Weak, so neither keeps a
/// closed session alive.
pub type Screen = Arc<std::sync::OnceLock<Weak<Ports>>>;

/// Follow one extension host's life events (decision 0089 §2) until the host
/// or the session is gone: a crash marks what its extension placed `stopped`,
/// a restart `live` again, an unload removes it. Holds no lock across an
/// await; an event before the session's ports exist has nothing to mark.
pub async fn follow_life(
    mut events: tokio::sync::broadcast::Receiver<orrery_host::LifeEvent>,
    screen: Screen,
) {
    use tokio::sync::broadcast::error::RecvError;
    loop {
        let event = match events.recv().await {
            Ok(event) => event,
            Err(RecvError::Lagged(_)) => continue,
            Err(RecvError::Closed) => return,
        };
        let Some(ports) = screen.get().and_then(Weak::upgrade) else {
            if screen.get().is_some() {
                return;
            }
            continue;
        };
        match event {
            orrery_host::LifeEvent::Crashed { ext, .. } => {
                ports.ext_state(ext.as_str(), PlacedState::Stopped)
            }
            orrery_host::LifeEvent::Restarted { ext } => {
                ports.ext_state(ext.as_str(), PlacedState::Live)
            }
            orrery_host::LifeEvent::Unloaded { ext } => ports.ext_removed(ext.as_str()),
        }
    }
}

/// The first element a fallback uses that is not core, if any: a `custom`
/// names its own kind.
fn non_core(surface: &Surface) -> Option<String> {
    fn walk(v: &serde_json::Value) -> Option<String> {
        match v {
            serde_json::Value::Object(map) => {
                if let Some(serde_json::Value::String(t)) = map.get("t") {
                    if t == "custom" {
                        return Some(
                            map.get("kind")
                                .and_then(|k| k.as_str())
                                .unwrap_or("custom")
                                .to_owned(),
                        );
                    }
                    if !orrery_ext_api::elements::is_core(t) {
                        return Some(t.clone());
                    }
                }
                map.values().find_map(walk)
            }
            serde_json::Value::Array(items) => items.iter().find_map(walk),
            _ => None,
        }
    }
    walk(&serde_json::to_value(&surface.kind).ok()?)
}

/// The view bindings (`architecture.md` §6.7, decision 0088 §7) for the
/// events the floor names, placed where `[views."<event>"]` or the binding
/// says, when that is outside the thread. `inline` and `hidden` stay the
/// client's own drawing, as before. The latest event of a kind replaces the
/// one before it (id `view:<event>`), owned by the extension that bound it.
fn view_projector(
    offers: Weak<ExtRegistry>,
    overrides: std::collections::BTreeMap<String, Placement>,
) -> Projector {
    Arc::new(move |event: &Event| {
        // Cheap first: only the frames a binding can name, and never a delta.
        if !matches!(
            event,
            Event::TurnStarted { .. }
                | Event::ToolStarted { .. }
                | Event::ToolSettled { .. }
                | Event::ConsentRequest { .. }
                | Event::TurnSettled { .. }
                | Event::Error { .. }
        ) {
            return Vec::new();
        }
        let Some(offers) = offers.upgrade() else {
            return Vec::new();
        };
        let looped = orrery_ext_api::view::LoopEvent::Frame(Box::new(event.clone()));
        let kind = looped.kind();
        let outside = |p: Placement| !matches!(p, Placement::Inline | Placement::Hidden);
        let mut out = Vec::new();
        for (ext, decl) in offers.views() {
            if decl.event != kind {
                continue;
            }
            let placement = overrides
                .get(kind.as_str())
                .copied()
                .unwrap_or(decl.placement);
            if !outside(placement) {
                continue;
            }
            let Ok(binding) = decl.binding() else {
                continue;
            };
            if !binding.fires(&looped) {
                continue;
            }
            out.push((
                Placed {
                    matches: None,
                    id: format!("view:{kind}"),
                    placement,
                    owner: format!("ext:{ext}"),
                    title: None,
                    state: PlacedState::Live,
                    fallback: None,
                },
                (binding.render)(&looped),
            ));
        }
        out
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fallback_naming_a_custom_kind_is_not_core() {
        let core = Surface::new(SurfaceKind::Text {
            value: "x".into(),
            style: None,
        });
        assert_eq!(non_core(&core), None);
        let custom: Surface = serde_json::from_value(serde_json::json!({
            "kind": {"t": "custom", "kind": "ci.graph", "payload": {}}
        }))
        .unwrap();
        assert_eq!(non_core(&custom).as_deref(), Some("ci.graph"));
    }
}
