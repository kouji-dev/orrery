//! A2UI surfaces (decision 0122, plan 50 step 3): an extension's `ui/a2ui`
//! messages, the agent's `ui.show`, and a declared surface (decision 0124),
//! each checked against our catalog, stored per `(owner, id)`, and every
//! change sent to the client as AG-UI state.
//!
//! The host keeps one instance per `(owner, id)`: its structure
//! (`{catalogId, components}`), its data model, the model the client was last
//! sent, and the bound text form.
//! - A structure is checked on every create and every `updateComponents`
//!   (size, the catalog, ids, children, expressions), naming the JSON path.
//! - A data model is checked on every update: size (`limits.dataBytes`) and
//!   that the structure still binds it into a valid catalog tree. A refused
//!   update names the JSON path and keeps the last good surface.
//! - What goes to the client: the structure at `/ui/components/<owner>#<id>`
//!   when it changed, and the smallest JSON Patch of the data model under
//!   `/data/<owner>/<id>`, at most `limits.dataUpdatesPerSec` per instance:
//!   updates between two allowed ticks coalesce (the latest wins) and a timer
//!   sends the latest at the next tick, so none is lost at the end.
//! - Each sent update is written to the session log as a `ui.placed` whose
//!   surface is a custom [`COMPONENT_KIND`] (the data model and the
//!   structure) with the text form as fallback: `session/read`, `run -p`,
//!   `--json` and a resume read it as they read any placed surface.
//!
//! A press comes back as `ui.intent {node, action, value}`, `action` the
//! event's name and `value` `{sourceComponentId, context}` as the client
//! resolved it. [`Ports::ui_intent`] runs the host's own events (decision
//! 0124 §7) and sends any other to the owner as an A2UI `action`.
//!
//! Limits:
//! - The surface lives in AG-UI state as two halves, the structure under
//!   `/ui/components` and the data model under `/data`, not as one object at
//!   `/ui/surfaces/<owner>.<id>` as decision 0122 §3 writes it: the clients
//!   already bind from those two places. Same content, two pointers.
//! - The structure rides every logged update, so a big surface updated often
//!   grows the log.
//! - The array diff is by index: an insert near the front patches every later
//!   element, and a patch bigger than one `replace` of the whole model is sent
//!   as that `replace` instead.
//! - An action reaches process extensions only (their host's door); an
//!   in-process extension gets no action yet.
//! - An action on a surface the agent showed is no event: it becomes a note
//!   for the model's next turn (see [`Routed::Agent`]).
//! - `open` is the host's, whoever owns the surface (decision 0123 §6), and
//!   only for a target a `Link` the surface draws or its `openUrl` names.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::time::{Duration, Instant};

use orrery_ext_api::wire::{NotifyLevel, UI_A2UI, UiA2uiParams, UiShowParams};
use orrery_proto::a2ui::{self, CreateSurface, Message};
use orrery_proto::{Placed, PlacedState, Placement, Surface, SurfaceKind, UiOp};
use parking_lot::{Mutex, RwLock};
use serde_json::{Value, json};

use super::Ports;

/// The custom kind a surface travels as on `ui.placed`, in the session log
/// and in a held placement: payload `{component, data, value, structure}`,
/// fallback its text form.
pub const COMPONENT_KIND: &str = orrery_proto::ui::COMPONENT_KIND;

/// The door to process extensions, for an `action`: the composition root
/// fills it over its process hosts.
pub trait ExtEvents: Send + Sync {
    /// Send `method` to `ext`, starting it first if it is parked; `false`
    /// when no host has it loaded.
    fn notify(&self, ext: &str, method: &str, params: Value) -> bool;
}

/// The mods runtime's half of the host's own events (decision 0124 §7):
/// what needs feeds, declared surfaces or the saved state.
pub trait ModEvents: Send + Sync {
    /// `feed.refresh`, `surface.open` or `surface.close` from `owner`'s
    /// surface `id`.
    ///
    /// # Errors
    ///
    /// What could not be done, with the fix.
    fn run(&self, owner: &str, id: &str, name: &str, context: &Value) -> Result<(), String>;
    /// `owner`'s surface `id` has a new `/state`: keep it for the workspace.
    fn state_changed(&self, owner: &str, id: &str, state: &Value);
}

/// The host's own events, run by the host whoever owns the surface.
pub const HOST_EVENTS: &[&str] = &[
    "state.set",
    "state.inc",
    "state.append",
    "prompt.stage",
    "prompt.send",
    "feed.refresh",
    "surface.open",
    "surface.close",
    "notify",
];

struct Instance {
    placed: Placed,
    /// The structure's name: `<owner>#<id>`.
    name: String,
    structure: Arc<Value>,
    /// The last good data model.
    data: Value,
    /// Its text form.
    text: String,
    /// What the client was last sent; `None` before the first send.
    sent: Option<Value>,
    /// When the last update was sent.
    last: Option<Instant>,
    /// A timer will send the latest data.
    armed: bool,
}

impl Instance {
    fn pointer(&self) -> String {
        pointer(&self.placed.owner, &self.placed.id)
    }

    fn surface(&self) -> Surface {
        let payload = json!({
            "component": self.name,
            "data": self.pointer(),
            "value": self.data,
            "structure": *self.structure,
        });
        Surface::new(SurfaceKind::Custom {
            kind: COMPONENT_KIND.to_owned(),
            payload,
            fallback: Some(Box::new(Surface::new(SurfaceKind::Text {
                value: self.text.clone(),
                style: None,
            }))),
        })
    }
}

/// Every surface the session shows, and the declared ones it may show.
pub(crate) struct Components {
    component_bytes: usize,
    data_bytes: usize,
    /// The least time between two sent updates of one instance.
    gap: Duration,
    /// Declared surfaces (`[surface.<id>]`), by `<ext>.<id>`: the agent's
    /// `ui.show {declared}` and the mods runtime place them.
    declared: Mutex<BTreeMap<String, CreateSurface>>,
    /// Structures a placement has named, by name: what a client that
    /// arrives late is sent first. Kept after a hide.
    structures: Mutex<BTreeMap<String, Arc<Value>>>,
    instances: Mutex<HashMap<(String, String), Instance>>,
    events: RwLock<Option<Arc<dyn ExtEvents>>>,
    mods: RwLock<Option<Arc<dyn ModEvents>>>,
}

impl Default for Components {
    fn default() -> Self {
        Self::new(&orrery_config::Limits::default())
    }
}

impl Components {
    pub(crate) fn new(limits: &orrery_config::Limits) -> Self {
        let size = |n: u64| usize::try_from(n).unwrap_or(usize::MAX);
        Self {
            component_bytes: size(limits.component_bytes),
            data_bytes: size(limits.data_bytes),
            gap: Duration::from_millis(1_000 / limits.data_updates_per_sec.max(1)),
            declared: Mutex::default(),
            structures: Mutex::default(),
            instances: Mutex::default(),
            events: RwLock::default(),
            mods: RwLock::default(),
        }
    }

    /// The structures to send a client that just arrived.
    pub(crate) fn structures(&self) -> Vec<(String, Arc<Value>)> {
        self.structures
            .lock()
            .iter()
            .map(|(n, s)| (n.clone(), Arc::clone(s)))
            .collect()
    }

    /// `(owner, id)` is hidden or replaced by a fixed surface: its data goes.
    pub(crate) fn forget(&self, owner: &str, id: &str) {
        self.instances
            .lock()
            .remove(&(owner.to_owned(), id.to_owned()));
    }

    /// Everything `owner` showed goes.
    pub(crate) fn forget_owner(&self, owner: &str) {
        self.instances.lock().retain(|(o, _), _| o != owner);
    }

    /// A structure within `limits.componentBytes` that our catalog takes, or
    /// why not, naming the JSON path.
    pub(crate) fn check_structure(&self, structure: &Value) -> Result<(), String> {
        let size = serde_json::to_vec(structure).map_or(0, |v| v.len());
        if size > self.component_bytes {
            return Err(format!(
                "the surface's components are {size} bytes, over `limits.componentBytes` ({}): split it into smaller surfaces, or raise [limits] componentBytes",
                self.component_bytes
            ));
        }
        orrery_bind::check_structure(structure, orrery_proto::CATALOG_IDS)
            .map_err(|e| format!("the surface is refused at {e}"))
    }

    /// The text form of `structure` bound to `data`, once the data passes
    /// `limits.dataBytes` and binds into a valid catalog tree.
    pub(crate) fn bound_text(&self, structure: &Value, data: &Value) -> Result<String, String> {
        let size = serde_json::to_vec(data).map_or(0, |v| v.len());
        if size > self.data_bytes {
            return Err(format!(
                "the data model is {size} bytes, over `limits.dataBytes` ({}): send less (page it, or keep only what is drawn), or raise [limits] dataBytes",
                self.data_bytes
            ));
        }
        let node = orrery_bind::bind_checked(structure, data, &orrery_bind::BindCtx::new(now_ms()))
            .map_err(|e| {
                format!(
                    "the surface cannot bind this data model, at {e}: fix the data the surface reads"
                )
            })?;
        Ok(node
            .as_ref()
            .map(orrery_proto::catalog::text_form)
            .unwrap_or_default())
    }
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

/// Where an instance's data model lives in AG-UI shared state.
fn pointer(owner: &str, id: &str) -> String {
    format!(
        "{}/{}/{}",
        orrery_proto::DATA_ROOT,
        orrery_proto::ui::escape(owner),
        orrery_proto::ui::escape(id)
    )
}

/// A surface's first ops (one `add` of its whole data model), or `None` when
/// `surface` is not an A2UI one.
pub(crate) fn first_ops(surface: &Surface) -> Option<Vec<UiOp>> {
    let SurfaceKind::Custom { kind, payload, .. } = &surface.kind else {
        return None;
    };
    if kind != COMPONENT_KIND {
        return None;
    }
    let path = payload.get("data")?.as_str()?.to_owned();
    Some(vec![UiOp::Add {
        path,
        value: payload.get("value").cloned().unwrap_or_else(|| json!({})),
    }])
}

/// `value` set at JSON Pointer `path` in `doc` (`""` or `/` is the whole),
/// making the objects on the way; `None` removes it.
pub(crate) fn set_at(doc: &mut Value, path: &str, value: Option<Value>) -> Result<(), String> {
    let path = if path == "/" { "" } else { path };
    if path.is_empty() {
        *doc = value.unwrap_or_else(|| json!({}));
        return Ok(());
    }
    if !path.starts_with('/') {
        return Err(format!("`{path}` is not a JSON Pointer: start it with `/`"));
    }
    let tokens: Vec<String> = path[1..]
        .split('/')
        .map(|t| t.replace("~1", "/").replace("~0", "~"))
        .collect();
    let (last, parents) = tokens.split_last().ok_or("an empty path")?;
    let mut at = doc;
    for t in parents {
        if at.is_null() {
            *at = json!({});
        }
        at = match at {
            Value::Object(m) => m.entry(t.clone()).or_insert(Value::Null),
            Value::Array(a) => {
                let i: usize = t
                    .parse()
                    .map_err(|_| format!("`{t}` in `{path}` is not an index of that list"))?;
                a.get_mut(i)
                    .ok_or_else(|| format!("`{path}`: the list has no item {i}"))?
            }
            _ => {
                return Err(format!(
                    "`{path}` goes through a value that is not an object"
                ));
            }
        };
    }
    if at.is_null() {
        *at = json!({});
    }
    match (at, value) {
        (Value::Object(m), Some(v)) => {
            m.insert(last.clone(), v);
        }
        (Value::Object(m), None) => {
            m.remove(last);
        }
        (Value::Array(a), v) => {
            let i = if last == "-" {
                a.len()
            } else {
                last.parse()
                    .map_err(|_| format!("`{last}` in `{path}` is not an index of that list"))?
            };
            match v {
                Some(v) if i < a.len() => a[i] = v,
                Some(v) if i == a.len() => a.push(v),
                None if i < a.len() => {
                    a.remove(i);
                }
                _ => return Err(format!("`{path}`: the list has no item {i}")),
            }
        }
        _ => {
            return Err(format!(
                "`{path}` goes through a value that is not an object"
            ));
        }
    }
    Ok(())
}

/// Where a host event's `path` lands: under `/state` (`/reviewed` or
/// `/state/reviewed` are the same).
fn state_path(context: &Value) -> Result<String, String> {
    let p = context
        .get("path")
        .and_then(Value::as_str)
        .ok_or("a state event needs `path`, like {\"path\": \"/reviewed\"}")?;
    let p = p.strip_prefix("/state").unwrap_or(p);
    Ok(if p.starts_with('/') || p.is_empty() {
        format!("/state{p}")
    } else {
        format!("/state/{p}")
    })
}

impl Ports {
    /// A declared surface (`[surface.<id>]`, decision 0124), by `<ext>.<id>`:
    /// what `ui.show {declared}` places. Checked when it is shown.
    pub fn declare_surface(&self, name: &str, create: CreateSurface) {
        self.placing
            .components
            .declared
            .lock()
            .insert(name.to_owned(), create);
    }

    /// The declared surfaces, by `<ext>.<id>`.
    #[must_use]
    pub fn declared_surfaces(&self) -> Vec<String> {
        self.placing
            .components
            .declared
            .lock()
            .keys()
            .cloned()
            .collect()
    }

    /// The door an action takes to process extensions.
    pub fn set_events(&self, events: Arc<dyn ExtEvents>) {
        *self.placing.components.events.write() = Some(events);
    }

    /// The mods runtime, for `feed.refresh`, `surface.*` and kept state.
    pub fn set_mods(&self, mods: Arc<dyn ModEvents>) {
        *self.placing.components.mods.write() = Some(mods);
    }

    /// One A2UI message from `owner` (`ext:<id>`) for a surface it owns.
    ///
    /// # Errors
    ///
    /// A message that is not ours (version, bodies), a surface it does not
    /// own, a structure or data model the catalog refuses: each names the
    /// JSON path and says the fix. The last good surface stays drawn.
    pub fn a2ui(&self, owner: &str, msg: UiA2uiParams) -> Result<(), String> {
        msg.check()?;
        let Message {
            create_surface,
            update_components,
            update_data_model,
            delete_surface,
            action,
            ..
        } = msg;
        if action.is_some() {
            return Err("an `action` comes from the client, never from an extension: send createSurface, updateComponents, updateDataModel or deleteSurface".to_owned());
        }
        if let Some(c) = create_surface {
            let placing = c.placing()?;
            let id = c.surface_id.clone();
            return self.show_a2ui(
                owner,
                &id,
                placing.place.unwrap_or(Placement::PaneRight),
                placing.title,
                c,
            );
        }
        if let Some(d) = delete_surface {
            self.hide(owner, &d.surface_id);
            return Ok(());
        }
        let components = &self.placing.components;
        let id = update_components
            .as_ref()
            .map(|u| u.surface_id.clone())
            .or_else(|| update_data_model.as_ref().map(|u| u.surface_id.clone()))
            .unwrap_or_default();
        let key = (owner.to_owned(), id.clone());
        let structure = {
            let mut instances = components.instances.lock();
            let inst = instances.get_mut(&key).ok_or_else(|| {
                format!(
                    "`{id}`: no surface of yours is shown under `{id}`: send createSurface first"
                )
            })?;
            let mut structure = (*inst.structure).clone();
            let mut data = inst.data.clone();
            if let Some(u) = &update_components {
                a2ui::merge_components(&mut structure, &u.components);
                components
                    .check_structure(&structure)
                    .map_err(|e| format!("`{id}`: {e}; the last good surface stays drawn"))?;
            }
            if let Some(u) = update_data_model {
                set_at(&mut data, u.path.as_deref().unwrap_or(""), u.value)
                    .map_err(|e| format!("`{id}`: updateDataModel: {e}"))?;
                if !data.is_object() {
                    return Err(format!(
                        "`{id}`: the data model must stay one JSON object; the last good surface stays drawn"
                    ));
                }
            }
            let text = components
                .bound_text(&structure, &data)
                .map_err(|e| format!("`{id}`: {e}; the last good surface stays drawn"))?;
            inst.data = data;
            inst.text = text;
            if update_components.is_some() {
                inst.structure = Arc::new(structure);
                // Logged again whole, with the new structure.
                inst.sent = None;
                Some((inst.name.clone(), Arc::clone(&inst.structure)))
            } else {
                None
            }
        };
        if let Some((name, structure)) = structure {
            self.send_structure(&name, &structure);
            // A new structure goes at once: the data was checked against it.
            return {
                self.flush(&key);
                Ok(())
            };
        }
        self.tick(key);
        Ok(())
    }

    /// `ui.show` with `a2ui` or `declared`: checked, placed, sent.
    pub(super) fn show_component(&self, owner: &str, params: UiShowParams) -> Result<(), String> {
        let UiShowParams {
            id,
            placement,
            a2ui,
            declared,
            data,
            fallback,
            title,
            ..
        } = params;
        if fallback.is_some() {
            return Err(format!(
                "ui.show `{id}`: `fallback` goes with a fixed `surface`; an A2UI surface's fallback is its own text form: drop `fallback`"
            ));
        }
        let mut create = match (a2ui, declared) {
            (Some(c), _) => c,
            (None, Some(name)) => {
                let found = self.placing.components.declared.lock().get(&name).cloned();
                found.ok_or_else(|| {
                    let known = self.declared_surfaces();
                    format!(
                        "ui.show `{id}`: no surface `{name}` is declared: {}",
                        if known.is_empty() {
                            "none is installed; send a whole surface as `a2ui`".to_owned()
                        } else {
                            format!("these are: {}", known.join(", "))
                        }
                    )
                })?
            }
            (None, None) => unreachable!("`UiShowParams::check` asks one of them"),
        };
        if let Some(Value::Object(over)) = data {
            let model = create.data_model.get_or_insert_with(|| json!({}));
            for (k, v) in over {
                set_at(
                    model,
                    &format!("/{}", k.replace('~', "~0").replace('/', "~1")),
                    Some(v),
                )?;
            }
        }
        create.surface_id.clone_from(&id);
        self.show_a2ui(owner, &id, placement, title, create)
    }

    /// Place `create` as `owner`'s surface `id`: the same `(owner, id)`
    /// replaces.
    pub(crate) fn show_a2ui(
        &self,
        owner: &str,
        id: &str,
        placement: Placement,
        title: Option<String>,
        create: CreateSurface,
    ) -> Result<(), String> {
        if orrery_config::placements::HOST_ONLY.contains(&id) {
            return Err(format!(
                "`{id}`: `input`, `consent` and `trust` are the host's alone (decision 0087) and take nothing from anyone: use another surface id"
            ));
        }
        let components = &self.placing.components;
        let structure = create.structure();
        components
            .check_structure(&structure)
            .map_err(|e| format!("`{id}`: {e}"))?;
        // The agent's presses reach the model (decision 0127): it never asks for a secret.
        if owner == AGENT && orrery_bind::holds_secret(&structure) {
            return Err(format!(
                "`{id}`: the agent cannot ask for a secret: its surfaces' presses reach the model. An extension that needs a key asks through a surface of its own (decision 0127)"
            ));
        }
        let data = create.data_model.clone().unwrap_or_else(|| json!({}));
        if !data.is_object() {
            return Err(format!(
                "`{id}`: `dataModel` must be one JSON object, like {{\"failed\": 0}}"
            ));
        }
        let text = components
            .bound_text(&structure, &data)
            .map_err(|e| format!("`{id}`: {e}"))?;
        let placement = self
            .placing
            .config
            .placed
            .get(id)
            .copied()
            .unwrap_or(placement);
        self.allowed(owner, id, placement)?;
        let name = format!("{owner}#{id}");
        let structure = Arc::new(structure);
        self.send_structure(&name, &structure);
        let key = (owner.to_owned(), id.to_owned());
        let matches = create
            .metadata
            .as_ref()
            .and_then(|m| m.pointer(&format!("/extensions/{}/match", a2ui::EXTENSION_KEY)))
            .and_then(Value::as_str)
            .map(str::to_owned);
        let placed = Placed {
            id: id.to_owned(),
            placement,
            owner: owner.to_owned(),
            title,
            state: PlacedState::Live,
            fallback: None,
            matches,
        };
        components.instances.lock().insert(
            key.clone(),
            Instance {
                placed,
                name,
                structure,
                data,
                text,
                sent: None,
                last: None,
                armed: false,
            },
        );
        self.flush(&key);
        Ok(())
    }

    /// The data model of `owner`'s surface `id`, when it is shown.
    #[must_use]
    pub fn surface_data(&self, owner: &str, id: &str) -> Option<Value> {
        self.placing
            .components
            .instances
            .lock()
            .get(&(owner.to_owned(), id.to_owned()))
            .map(|i| i.data.clone())
    }

    /// Set `path` in `owner`'s surface `id`'s data model, as the host does
    /// for a feed or a rule. Checked like an `updateDataModel`.
    ///
    /// # Errors
    ///
    /// Nothing shown under `id`, or a model the surface cannot bind.
    pub fn set_surface_data(
        &self,
        owner: &str,
        id: &str,
        path: &str,
        value: Value,
    ) -> Result<(), String> {
        self.a2ui(
            owner,
            Message {
                version: a2ui::A2UI_VERSION.to_owned(),
                update_data_model: Some(a2ui::UpdateDataModel {
                    surface_id: id.to_owned(),
                    path: Some(path.to_owned()),
                    value: Some(value),
                }),
                ..Message::default()
            },
        )
    }

    fn send_structure(&self, name: &str, structure: &Arc<Value>) {
        let changed = {
            let mut cached = self.placing.components.structures.lock();
            if cached.get(name).is_some_and(|old| **old == **structure) {
                false
            } else {
                cached.insert(name.to_owned(), Arc::clone(structure));
                true
            }
        };
        if changed && let Some(ui) = self.ui() {
            ui.structure(name, structure);
        }
    }

    /// Send now, or at the next allowed tick (`limits.dataUpdatesPerSec`).
    fn tick(&self, key: (String, String)) {
        let components = &self.placing.components;
        let wait = {
            let mut instances = components.instances.lock();
            let Some(inst) = instances.get_mut(&key) else {
                return;
            };
            match inst.last.map(|t| t.elapsed()) {
                Some(since) if since < components.gap => {
                    if inst.armed {
                        // The timer already set sends this, the latest.
                        return;
                    }
                    inst.armed = true;
                    Some(components.gap - since)
                }
                _ => None,
            }
        };
        match (
            wait,
            self.placing.me.upgrade(),
            tokio::runtime::Handle::try_current(),
        ) {
            (Some(wait), Some(_), Ok(rt)) => {
                let me = self.placing.me.clone();
                rt.spawn(async move {
                    tokio::time::sleep(wait).await;
                    if let Some(ports) = me.upgrade() {
                        ports.flush(&key);
                    }
                });
            }
            // No runtime or no owner to come back to: sent now, never lost.
            _ => self.flush(&key),
        }
    }

    /// Send every update still waiting for its tick (`limits.dataUpdatesPerSec`):
    /// called when the session ends, so the last data is never lost from the log.
    pub fn flush_components(&self) {
        let armed: Vec<(String, String)> = self
            .placing
            .components
            .instances
            .lock()
            .iter()
            .filter(|(_, inst)| inst.armed)
            .map(|(key, _)| key.clone())
            .collect();
        for key in armed {
            self.flush(&key);
        }
    }

    /// Send what changed since the client's copy: logged, then drawn or held.
    fn flush(&self, key: &(String, String)) {
        let (placed, surface, ops) = {
            let mut instances = self.placing.components.instances.lock();
            let Some(inst) = instances.get_mut(key) else {
                return;
            };
            inst.armed = false;
            inst.last = Some(Instant::now());
            let at = inst.pointer();
            let ops = match &inst.sent {
                None => vec![UiOp::Add {
                    path: at,
                    value: inst.data.clone(),
                }],
                Some(sent) => smallest(&at, sent, &inst.data),
            };
            if ops.is_empty() {
                return;
            }
            inst.sent = Some(inst.data.clone());
            (inst.placed.clone(), inst.surface(), ops)
        };
        if let Some(log) = &self.placing.recorder {
            log.record(orrery_session::EntryKind::UiPlaced {
                placed: placed.clone(),
                surface: surface.clone(),
            });
        }
        match self.ui() {
            Some(ui) => ui.component(placed, surface, ops),
            None => self.hold(placed, surface),
        }
    }

    /// A resumed session's surface: its instance again, from the log's latest
    /// structure and data model, and drawn. One the catalog refuses now is
    /// drawn as its text form only.
    pub(super) fn restore_component(&self, placed: Placed, surface: &Surface) {
        let SurfaceKind::Custom {
            payload, fallback, ..
        } = &surface.kind
        else {
            return;
        };
        let components = &self.placing.components;
        let name = payload
            .get("component")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let structure = payload.get("structure").cloned().unwrap_or(Value::Null);
        if components.check_structure(&structure).is_err() {
            let text = fallback
                .as_deref()
                .cloned()
                .unwrap_or_else(|| surface.clone());
            return self.place(placed, text);
        }
        let structure = Arc::new(structure);
        self.send_structure(&name, &structure);
        let text = fallback
            .as_deref()
            .map(orrery_proto::surface::text_form)
            .unwrap_or_default();
        let key = (placed.owner.clone(), placed.id.clone());
        let data = payload.get("value").cloned().unwrap_or_else(|| json!({}));
        components.instances.lock().insert(
            key.clone(),
            Instance {
                placed,
                name,
                structure,
                data,
                text,
                sent: None,
                last: None,
                armed: false,
            },
        );
        self.flush(&key);
    }

    /// `ui.intent {node, action, value}` on a placed surface's node
    /// (`placed:<owner>:<id>`): `action` the event's name, `value`
    /// `{sourceComponentId, context}` (or a bare value, read as
    /// `{"value": …}`). Routed:
    /// - `open` to a target the surface draws as a `Link` or names in an
    ///   `openUrl`: [`Routed::Open`], for the host to open;
    /// - one of [`HOST_EVENTS`]: run here, or handed back to the caller
    ///   ([`Routed::Stage`], [`Routed::Send`]);
    /// - on a surface the agent showed: [`Routed::Agent`], a note for the
    ///   model's next turn;
    /// - on an extension's: sent to it as a `ui/a2ui` `action`.
    ///
    /// # Errors
    ///
    /// The owning extension is not running, this host reaches no process
    /// extension, or a host event that fails: each says the fix.
    pub fn ui_intent(&self, node: &str, action: &str, value: Value) -> Result<Routed, String> {
        let found = self
            .placing
            .components
            .instances
            .lock()
            .iter()
            .find(|((owner, id), _)| orrery_proto::placed_node(owner, id) == node)
            .map(|(key, i)| (key.clone(), i.structure.clone(), i.data.clone()));
        let Some(((owner, id), structure, data)) = found else {
            return Ok(Routed::Unknown);
        };
        let (source, context) = match &value {
            Value::Object(m)
                if m.contains_key("context") || m.contains_key("sourceComponentId") =>
            {
                (
                    m.get("sourceComponentId")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_owned(),
                    m.get("context").cloned().unwrap_or_else(|| json!({})),
                )
            }
            Value::Null => (String::new(), json!({})),
            other => (String::new(), json!({ "value": other })),
        };
        if action == "open" {
            // Only a target the person can see in it: a client cannot make
            // the host open what the surface never showed.
            let target = value
                .as_str()
                .or_else(|| context.get("url").and_then(Value::as_str))
                .or_else(|| context.get("value").and_then(Value::as_str));
            if let Some(href) = target
                && (orrery_bind::bind(&structure, &data, &orrery_bind::BindCtx::new(0))
                    .is_ok_and(|tree| has_link(&tree, href))
                    || names_url(&structure, href)
                    || bound_url(&structure, &data, href))
            {
                return Ok(Routed::Open(href.to_owned()));
            }
            return Err(format!(
                "`{id}` draws no link to that target, so it is not opened"
            ));
        }
        let ext = owner.strip_prefix("ext:").unwrap_or(&owner).to_owned();
        // A surface holding a secret sends its presses to its owner only (decision
        // 0127): a typed key never becomes a prompt, a notice, kept state or a note.
        if orrery_bind::holds_secret(&structure)
            && (HOST_EVENTS.contains(&action) || owner == AGENT)
        {
            return Err(format!(
                "`{id}` holds a secret, so its presses go to `{ext}` only: `{action}` is the host's own event and is not run (decision 0127)"
            ));
        }
        let text = || {
            context
                .get("text")
                .and_then(Value::as_str)
                .map(str::to_owned)
                .ok_or_else(|| format!("`{action}` needs `text` in its context"))
        };
        match action {
            "state.set" | "state.inc" | "state.append" => {
                self.state_event(&owner, &id, action, &context)?;
                return Ok(Routed::Done);
            }
            "prompt.stage" => return Ok(Routed::Stage(text()?)),
            "prompt.send" if owner != AGENT => {
                let text = text()?;
                // `inc`: a state path counted as the prompt goes (the PR board's "reviewed today").
                if let Some(path) = context.get("inc").and_then(Value::as_str) {
                    self.state_event(&owner, &id, "state.inc", &json!({ "path": path }))?;
                }
                return Ok(Routed::Send { ext, text });
            }
            "notify" => {
                self.notify(&ext, NotifyLevel::Info, &text()?);
                return Ok(Routed::Done);
            }
            "feed.refresh" | "surface.open" | "surface.close" => {
                let mods = self.placing.components.mods.read().clone().ok_or_else(|| {
                    format!("`{action}` needs a declared surface, and this session runs none")
                })?;
                mods.run(&owner, &id, action, &context)?;
                return Ok(Routed::Done);
            }
            _ => {}
        }
        if owner == AGENT {
            return Ok(Routed::Agent(agent_note(&id, action, &context)));
        }
        let events = self.placing.components.events.read().clone().ok_or_else(|| {
            format!("`{ext}` showed `{id}`, but this host reaches no extension process, so `{action}` goes nowhere: run it as a process extension")
        })?;
        let msg = Message {
            version: a2ui::A2UI_VERSION.to_owned(),
            action: Some(a2ui::Action {
                name: action.to_owned(),
                surface_id: id.clone(),
                source_component_id: source,
                // Required by A2UI v1.0.
                timestamp: Some(orrery_bind::timestamp(now_ms())),
                context,
            }),
            ..Message::default()
        };
        let params = serde_json::to_value(msg).map_err(|e| e.to_string())?;
        if events.notify(&ext, UI_A2UI, params) {
            Ok(Routed::Sent)
        } else {
            Err(format!(
                "`{ext}`, which showed `{id}`, is not running, so `{action}` reaches nobody: start it again with /ext restart {ext}, or hide `{id}`"
            ))
        }
    }

    /// `state.set` (`value`), `state.inc` (`by`, 1 by default) or
    /// `state.append` (`value`, to a list) on `/state` of `owner`'s `id`.
    ///
    /// # Errors
    ///
    /// A path that is not one, a count that is not a number.
    pub fn state_event(
        &self,
        owner: &str,
        id: &str,
        name: &str,
        context: &Value,
    ) -> Result<(), String> {
        let path = state_path(context)?;
        let mut data = self
            .surface_data(owner, id)
            .ok_or_else(|| format!("`{id}` is not shown"))?;
        let now = data.pointer(&path).cloned().unwrap_or(Value::Null);
        let next = match name {
            "state.set" => context.get("value").cloned().unwrap_or(Value::Null),
            "state.inc" => {
                let by = context.get("by").and_then(Value::as_f64).unwrap_or(1.0);
                let n = now.as_f64().unwrap_or(0.0) + by;
                if n.fract() == 0.0 && n.abs() < 9e15 {
                    json!(n as i64)
                } else {
                    json!(n)
                }
            }
            _ => {
                let mut list = now.as_array().cloned().unwrap_or_default();
                list.push(context.get("value").cloned().unwrap_or(Value::Null));
                Value::Array(list)
            }
        };
        set_at(&mut data, &path, Some(next))?;
        self.set_surface_data(
            owner,
            id,
            &path,
            data.pointer(&path).cloned().unwrap_or(Value::Null),
        )?;
        if let Some(mods) = self.placing.components.mods.read().clone() {
            mods.state_changed(owner, id, data.get("state").unwrap_or(&Value::Null));
        }
        Ok(())
    }
}

/// Where [`Ports::ui_intent`] sent an action.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Routed {
    /// `node` is no surface: the caller tries its flows.
    Unknown,
    /// Sent to the owning extension as a `ui/a2ui` `action`.
    Sent,
    /// A host event, run.
    Done,
    /// A surface the agent showed: this note, for the caller to add to the
    /// conversation as a host message the model reads on its next turn
    /// (`[ext:ui] <id>: <action> <context>`). Never the person's typed
    /// message, and it starts no turn: a press is context, not a request.
    Agent(String),
    /// `open` on a target the surface draws: the host opens it, after
    /// checking it, or reports it where nobody can see it open.
    Open(String),
    /// `prompt.stage`: fill the person's input with this text; they send it.
    Stage(String),
    /// `prompt.send`: send this text to the agent as `ext`'s, never the
    /// person's.
    Send {
        /// The extension it is labelled with.
        ext: String,
        /// What is sent.
        text: String,
    },
}

/// The owner of what the agent showed (`ui.show` from the model).
const AGENT: &str = "agent";

/// The model's note for an action on its own surface `id`.
fn agent_note(id: &str, action: &str, context: &Value) -> String {
    match context {
        Value::Null => format!("{id}: {action}"),
        Value::Object(m) if m.is_empty() => format!("{id}: {action}"),
        Value::Object(m) if m.len() == 1 && m.contains_key("value") => {
            format!("{id}: {action} {}", m["value"])
        }
        other => format!("{id}: {action} {other}"),
    }
}

/// Whether a bound catalog tree holds a `link` going to `href`.
fn has_link(tree: &Value, href: &str) -> bool {
    match tree {
        Value::Object(map) => {
            (map.get("type").and_then(Value::as_str) == Some("link")
                && map.get("href").and_then(Value::as_str) == Some(href))
                || map.values().any(|v| has_link(v, href))
        }
        Value::Array(items) => items.iter().any(|v| has_link(v, href)),
        _ => false,
    }
}

/// Whether an `openUrl` in `structure` binds its url to a path that holds `url` in `data`:
/// an absolute path at that pointer, a relative one (a list's row) in any object of the data.
fn bound_url(structure: &Value, data: &Value, url: &str) -> bool {
    fn paths(v: &Value, out: &mut Vec<String>) {
        match v {
            Value::Object(map) => {
                if map.get("@call").and_then(Value::as_str) == Some("openUrl")
                    && let Some(p) = map
                        .get("args")
                        .and_then(|a| a.get("url"))
                        .and_then(|u| u.get("@path"))
                        .and_then(Value::as_str)
                {
                    out.push(p.to_owned());
                }
                map.values().for_each(|x| paths(x, out));
            }
            Value::Array(items) => items.iter().for_each(|x| paths(x, out)),
            _ => {}
        }
    }
    fn anywhere(v: &Value, ptr: &str, url: &str) -> bool {
        v.pointer(ptr).and_then(Value::as_str) == Some(url)
            || match v {
                Value::Object(map) => map.values().any(|x| anywhere(x, ptr, url)),
                Value::Array(items) => items.iter().any(|x| anywhere(x, ptr, url)),
                _ => false,
            }
    }
    let mut ps = Vec::new();
    paths(structure, &mut ps);
    ps.iter().any(|p| {
        if p.starts_with('/') {
            data.pointer(p).and_then(Value::as_str) == Some(url)
        } else {
            anywhere(data, &format!("/{p}"), url)
        }
    })
}

/// Whether a structure names `url` literally in an `openUrl`.
fn names_url(structure: &Value, url: &str) -> bool {
    match structure {
        Value::Object(map) => {
            (map.get("@call").and_then(Value::as_str) == Some("openUrl")
                && map
                    .get("args")
                    .and_then(|a| a.get("url"))
                    .and_then(Value::as_str)
                    == Some(url))
                || map.values().any(|v| names_url(v, url))
        }
        Value::Array(items) => items.iter().any(|v| names_url(v, url)),
        _ => false,
    }
}

/// The ops from `from` to `to` under `at`, or one `replace` of the whole when
/// that is smaller.
fn smallest(at: &str, from: &Value, to: &Value) -> Vec<UiOp> {
    let mut ops = Vec::new();
    diff(at, from, to, &mut ops);
    let whole = UiOp::Replace {
        path: at.to_owned(),
        value: to.clone(),
    };
    if ops.len() > 1 && bytes(&ops) > bytes(&whole) {
        return vec![whole];
    }
    ops
}

/// Serialized size, to compare a patch with a replace.
fn bytes<T: serde::Serialize>(value: &T) -> usize {
    serde_json::to_vec(value).map_or(0, |v| v.len())
}

/// RFC 6902 ops turning `a` into `b`, under `at`: objects key by key, arrays
/// index by index (removed from the end first), anything else replaced.
fn diff(at: &str, a: &Value, b: &Value, out: &mut Vec<UiOp>) {
    if a == b {
        return;
    }
    let child = |k: &str| format!("{at}/{}", orrery_proto::ui::escape(k));
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            for k in x.keys().filter(|k| !y.contains_key(*k)) {
                out.push(UiOp::Remove { path: child(k) });
            }
            for (k, v) in y {
                match x.get(k) {
                    Some(was) => diff(&child(k), was, v, out),
                    None => out.push(UiOp::Add {
                        path: child(k),
                        value: v.clone(),
                    }),
                }
            }
        }
        (Value::Array(x), Value::Array(y)) => {
            let common = x.len().min(y.len());
            for i in 0..common {
                diff(&format!("{at}/{i}"), &x[i], &y[i], out);
            }
            for i in (common..x.len()).rev() {
                out.push(UiOp::Remove {
                    path: format!("{at}/{i}"),
                });
            }
            for (i, v) in y.iter().enumerate().skip(common) {
                out.push(UiOp::Add {
                    path: format!("{at}/{i}"),
                    value: v.clone(),
                });
            }
        }
        _ => out.push(UiOp::Replace {
            path: at.to_owned(),
            value: b.clone(),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn surface(id: &str, components: Value, data: Value) -> Message {
        serde_json::from_value(json!({
            "version": "1.0",
            "createSurface": {
                "surfaceId": id,
                "catalogId": a2ui::CATALOG_ID,
                "components": components,
                "dataModel": data,
                "metadata": {"extensions": {"dev_getorrery": {"place": "band", "title": "CI"}}}
            }
        }))
        .unwrap()
    }

    fn counter() -> Message {
        surface(
            "ci",
            json!([
                {"id": "root", "component": "Column", "children": ["n", "b"]},
                {"id": "n", "component": "Text", "text": {"@call": "formatString", "args": {"value": "${/state/n} reviewed"}}},
                {"id": "b", "component": "Button", "child": "l", "action": {"event": {"name": "state.inc", "context": {"path": "/n"}}}},
                {"id": "l", "component": "Text", "text": "+1"}
            ]),
            json!({"state": {"n": 0}}),
        )
    }

    #[test]
    fn a_surface_is_created_updated_and_refused_naming_the_path() {
        let ports = Ports::default();
        ports.a2ui("ext:ci", counter()).unwrap();
        ports
            .set_surface_data("ext:ci", "ci", "/state/n", json!(4))
            .unwrap();
        assert_eq!(ports.surface_data("ext:ci", "ci").unwrap()["state"]["n"], 4);
        // A component that is not ours is refused at its path; the last good one stays.
        let bad: Message = serde_json::from_value(json!({"version": "1.0", "updateComponents": {
            "surfaceId": "ci", "components": [{"id": "n", "component": "Modal"}]}}))
        .unwrap();
        let why = ports.a2ui("ext:ci", bad).unwrap_err();
        assert!(
            why.contains("/components/1/component") && why.contains("last good"),
            "{why}"
        );
        // Another owner cannot touch it.
        let theirs = ports
            .set_surface_data("ext:other", "ci", "/x", json!(1))
            .unwrap_err();
        assert!(theirs.contains("createSurface first"), "{theirs}");
        let action: Message = serde_json::from_value(json!({"version": "1.0", "action": {
            "name": "x", "surfaceId": "ci", "sourceComponentId": "b"}}))
        .unwrap();
        assert!(
            ports
                .a2ui("ext:ci", action)
                .unwrap_err()
                .contains("from the client")
        );
    }

    #[test]
    fn open_on_a_row_opens_that_rows_bound_link_and_no_other() {
        let ports = Ports::default();
        let board = surface(
            "board",
            json!([
                {"id": "root", "component": "List", "children": {"componentId": "row", "path": "/feeds/prs/rows"}},
                {"id": "row", "component": "Button", "child": "l",
                 "action": {"functionCall": {"@call": "openUrl", "args": {"url": {"@path": "url"}}}}},
                {"id": "l", "component": "Text", "text": "Open"}
            ]),
            json!({"feeds": {"prs": {"rows": [{"url": "https://github.com/o/r/pull/7"}, {"url": "https://github.com/o/r/pull/8"}]}}}),
        );
        ports.a2ui("ext:pr-board", board).unwrap();
        let node = orrery_proto::placed_node("ext:pr-board", "board");
        assert_eq!(
            ports.ui_intent(&node, "open", json!("https://github.com/o/r/pull/8")),
            Ok(Routed::Open("https://github.com/o/r/pull/8".into()))
        );
        assert!(
            ports
                .ui_intent(&node, "open", json!("https://evil.example"))
                .is_err(),
            "a link no row draws"
        );
        // What @getorrery/chat sends for the press (seen in the ADE): the resolved url in its context.
        let pressed = json!({"sourceComponentId": "open", "context": {"url": "https://github.com/o/r/pull/7"}});
        assert_eq!(
            ports.ui_intent(&node, "open", pressed),
            Ok(Routed::Open("https://github.com/o/r/pull/7".into()))
        );
        let forged =
            json!({"sourceComponentId": "open", "context": {"url": "https://evil.example"}});
        assert!(ports.ui_intent(&node, "open", forged).is_err());
    }

    #[test]
    fn host_events_change_state_and_others_go_to_the_owner() {
        let ports = Ports::default();
        ports.a2ui("ext:ci", counter()).unwrap();
        let node = orrery_proto::placed_node("ext:ci", "ci");
        let pressed = json!({"sourceComponentId": "b", "context": {"path": "/n"}});
        assert_eq!(
            ports.ui_intent(&node, "state.inc", pressed.clone()),
            Ok(Routed::Done)
        );
        assert_eq!(
            ports.ui_intent(&node, "state.inc", pressed),
            Ok(Routed::Done)
        );
        assert_eq!(ports.surface_data("ext:ci", "ci").unwrap()["state"]["n"], 2);
        assert_eq!(
            ports.ui_intent(
                &node,
                "prompt.stage",
                json!({"context": {"text": "Review #7."}})
            ),
            Ok(Routed::Stage("Review #7.".into()))
        );
        assert_eq!(
            ports.ui_intent(&node, "prompt.send", json!({"context": {"text": "go"}})),
            Ok(Routed::Send {
                ext: "ci".into(),
                text: "go".into()
            })
        );
        // `inc` counts the press in state as the prompt goes.
        assert_eq!(
            ports.ui_intent(
                &node,
                "prompt.send",
                json!({"context": {"text": "go", "inc": "/n"}})
            ),
            Ok(Routed::Send {
                ext: "ci".into(),
                text: "go".into()
            })
        );
        assert_eq!(ports.surface_data("ext:ci", "ci").unwrap()["state"]["n"], 3);
        // The owner's own event, with no process to reach: refused with the fix.
        let why = ports
            .ui_intent(&node, "rerun", json!({"context": {}}))
            .unwrap_err();
        assert!(why.contains("process extension"), "{why}");
        // A link it never drew is not opened.
        assert!(
            ports
                .ui_intent(&node, "open", json!("https://evil.example"))
                .is_err()
        );
        assert_eq!(
            ports.ui_intent("placed:agent:none", "press", Value::Null),
            Ok(Routed::Unknown)
        );
    }

    #[test]
    fn a_declared_surface_is_shown_with_data_laid_over_it() {
        let ports = Ports::default();
        let create = counter().create_surface.unwrap();
        ports.declare_surface("pr-board.board", create);
        let params: UiShowParams = serde_json::from_value(json!({
            "id": "mine", "placement": "pane.right", "declared": "pr-board.board", "data": {"state": {"n": 9}}
        }))
        .unwrap();
        ports.show("agent", params).unwrap();
        assert_eq!(
            ports.surface_data("agent", "mine").unwrap()["state"]["n"],
            9
        );
        let missing: UiShowParams = serde_json::from_value(json!({
            "id": "x", "placement": "band", "declared": "nope.nope"
        }))
        .unwrap();
        assert!(
            ports
                .show("agent", missing)
                .unwrap_err()
                .contains("pr-board.board")
        );
    }

    #[test]
    fn set_at_makes_parents_and_removes() {
        let mut doc = json!({});
        set_at(&mut doc, "/a/b", Some(json!(1))).unwrap();
        set_at(&mut doc, "/list", Some(json!([1]))).unwrap();
        set_at(&mut doc, "/list/-", Some(json!(2))).unwrap();
        assert_eq!(doc, json!({"a": {"b": 1}, "list": [1, 2]}));
        set_at(&mut doc, "/a/b", None).unwrap();
        assert_eq!(doc["a"], json!({}));
        assert!(set_at(&mut doc, "nope", Some(json!(1))).is_err());
    }

    #[test]
    fn a_set_is_diffed_into_the_smallest_patch() {
        let log = "x".repeat(400);
        let a = json!({"failed": 0, "runs": [{"n": 1}, {"n": 2}], "gone": true, "log": log});
        let b = json!({"failed": 2, "runs": [{"n": 1}], "new": "x", "log": log});
        let ops = smallest("/data/ext:ci/r", &a, &b);
        assert_eq!(ops.len(), 4);
        assert!(
            smallest("/d", &a, &a).is_empty(),
            "nothing changed, nothing sent"
        );
        let many = json!({"a": [1, 2, 3, 4, 5, 6]});
        let other = json!({"a": [9, 8, 7, 6, 5, 4]});
        assert!(matches!(
            smallest("/d", &many, &other).as_slice(),
            [UiOp::Replace { .. }]
        ));
    }

    #[test]
    fn an_agent_note_names_the_surface_action_and_value() {
        assert_eq!(
            agent_note("chart", "select", &json!({"value": "row-3"})),
            "chart: select \"row-3\""
        );
        assert_eq!(agent_note("chart", "press", &json!({})), "chart: press");
    }
}
