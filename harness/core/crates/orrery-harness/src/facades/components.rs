//! Components shown by code (decision 0092 §3–§7, plan 42 W2.1, W2.3, W2.5):
//! `ui/show` with a declared `component` or an inline `structure`, `ui/data`
//! (`set` or `patch`), and a committed action sent back as `ui/event`.
//!
//! The host keeps one instance per `(owner, id)`: its structure, its last
//! good data, the data the client was last sent, and the bound text form.
//! - A structure is checked once (size, catalog ids, bindings) and cached by
//!   name: `<ext>.<name>` when declared, `<owner>#<id>` when inline.
//! - Data is checked on every update: size (`limits.dataBytes`), the
//!   component's JSON Schema (its `schema`, after its `default`s), and that
//!   the structure still binds it into a valid catalog tree. A refused update
//!   names the JSON path and keeps the last good data.
//! - What goes to the client is the smallest JSON Patch from the data it
//!   has, at most `limits.dataUpdatesPerSec` per instance: updates between
//!   two allowed ticks coalesce (the latest wins) and a timer sends the
//!   latest at the next tick, so none is lost at the end.
//! - Each sent update is written to the session log as a `ui.placed` whose
//!   surface is a custom [`COMPONENT_KIND`] (data, and the structure when it
//!   is inline) with the text form as fallback: `session/read`, `run -p`,
//!   `--json` and a resume read it as they read any placed surface.
//!
//! Limits:
//! - Only a declared component has a schema; an inline structure's data
//!   (the agent's included) is checked only by binding it.
//! - The schema is compiled on every check, not cached: cheap for the small
//!   schemas components carry, and bounded by `limits.dataUpdatesPerSec`.
//! - A schema that is not valid JSON Schema refuses every show and update
//!   of its component, naming the problem.
//! - An inline structure rides every logged update, so a big inline structure
//!   updated often grows the log; declared ones are named only.
//! - The array diff is by index: an insert near the front patches every later
//!   element, and a patch bigger than one `replace` of the whole data is sent
//!   as that `replace` instead.
//! - `ui/event` reaches process extensions only (their host's door); an
//!   in-process extension gets no event yet.
//! - An action on a component the agent showed is no event: it becomes a
//!   note for the model's next turn (see [`Routed::Agent`]).
//! - `open` on a `link` the bound tree holds is the host's, whoever owns the
//!   component (decision 0094 §3): never sent to the owner.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::time::{Duration, Instant};

use orrery_ext_api::manifest::ComponentDecl;
use orrery_ext_api::wire::{PatchOp, UI_EVENT, UiDataParams, UiEventParams, UiShowParams};
use orrery_proto::{Placed, PlacedState, Surface, SurfaceKind, UiOp};
use parking_lot::{Mutex, RwLock};
use serde_json::{Value, json};

use super::Ports;

/// The custom kind a component placement travels as on `ui.placed`, in the
/// session log and in a held placement: payload `{component, data, value}`
/// (and `structure` when inline), fallback its text form.
pub const COMPONENT_KIND: &str = orrery_proto::ui::COMPONENT_KIND;

/// The door to process extensions, for `ui/event`: the composition root
/// fills it over its process hosts.
pub trait ExtEvents: Send + Sync {
    /// Send `method` to `ext`, starting it first if it is parked; `false`
    /// when no host has it loaded.
    fn notify(&self, ext: &str, method: &str, params: Value) -> bool;
}

/// A component a manifest declared, checked, or why it was refused.
type Declared = Result<(Arc<Value>, Option<Value>), String>;

struct Instance {
    placed: Placed,
    /// The structure's name.
    component: String,
    structure: Arc<Value>,
    schema: Option<Value>,
    /// Shown inline (`<owner>#<id>`): its structure is logged with it.
    inline: bool,
    /// The last good data.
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
        let mut payload =
            json!({ "component": self.component, "data": self.pointer(), "value": self.data });
        if self.inline {
            payload["structure"] = (*self.structure).clone();
        }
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

/// Every component the session knows: declared, shown, and their data.
pub(crate) struct Components {
    component_bytes: usize,
    data_bytes: usize,
    /// The least time between two sent updates of one instance.
    gap: Duration,
    declared: Mutex<BTreeMap<String, Declared>>,
    /// Structures a placement has named, by name: what a client that
    /// arrives late is sent first. Kept after a hide.
    structures: Mutex<BTreeMap<String, Arc<Value>>>,
    instances: Mutex<HashMap<(String, String), Instance>>,
    events: RwLock<Option<Arc<dyn ExtEvents>>>,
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

    /// `(owner, id)` is hidden or replaced by a surface: its data goes.
    pub(crate) fn forget(&self, owner: &str, id: &str) {
        self.instances
            .lock()
            .remove(&(owner.to_owned(), id.to_owned()));
    }

    /// Everything `owner` showed goes.
    pub(crate) fn forget_owner(&self, owner: &str) {
        self.instances.lock().retain(|(o, _), _| o != owner);
    }

    /// A structure that passes `limits.componentBytes`, the catalog and the
    /// binding forms, or why not, naming the JSON path.
    fn check_structure(&self, structure: &Value) -> Result<(), String> {
        let size = serde_json::to_vec(structure).map_or(0, |v| v.len());
        if size > self.component_bytes {
            return Err(format!(
                "the structure is {size} bytes, over `limits.componentBytes` ({}): split it into smaller components, or raise [limits] componentBytes",
                self.component_bytes
            ));
        }
        orrery_bind::check_structure(structure, orrery_proto::CATALOG_IDS)
            .map_err(|e| format!("the structure is refused at {e}"))
    }

    /// The text form of `structure` bound to `data`, once the data passes
    /// `limits.dataBytes`, then its schema, and binds into a valid catalog tree.
    fn bound_text(
        &self,
        structure: &Value,
        schema: Option<&Value>,
        data: &Value,
    ) -> Result<String, String> {
        let size = serde_json::to_vec(data).map_or(0, |v| v.len());
        if size > self.data_bytes {
            return Err(format!(
                "the data is {size} bytes, over `limits.dataBytes` ({}): send less (page it, or keep only what is drawn), or raise [limits] dataBytes",
                self.data_bytes
            ));
        }
        if let Some(schema) = schema {
            check_schema(schema, data)?;
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX));
        // One path: check the structure, bind, then the typed catalog check.
        let node = orrery_bind::bind_checked(structure, data, &orrery_bind::BindCtx::new(now))
            .map_err(|e| {
                format!(
                    "the structure cannot bind this data, at {e}: fix the data the structure reads"
                )
            })?;
        Ok(node
            .as_ref()
            .map(orrery_proto::catalog::text_form)
            .unwrap_or_default())
    }
}

/// `data` against a component's JSON Schema, or the first failure, naming
/// its JSON path (`/` for the whole object) and the fix. Public for
/// `orrery ui preview`, which checks data the way the host does.
///
/// # Errors
///
/// The schema is not valid JSON Schema, or `data` does not match it.
pub fn check_schema(schema: &Value, data: &Value) -> Result<(), String> {
    let validator = jsonschema::validator_for(schema).map_err(|e| {
        format!("the component's `schema` is not valid JSON Schema ({e}): fix its `schema` in orrery.toml and reload")
    })?;
    validator.validate(data).map_err(|e| {
        let at = e.instance_path.to_string();
        let at = if at.is_empty() { "/".to_owned() } else { at };
        format!(
            "the data at `{at}` does not match the component's schema: {e}. Fix the data at `{at}`"
        )
    })
}

/// Where an instance's data lives in AG-UI shared state.
fn pointer(owner: &str, id: &str) -> String {
    format!(
        "{}/{}/{}",
        orrery_proto::DATA_ROOT,
        orrery_proto::ui::escape(owner),
        orrery_proto::ui::escape(id)
    )
}

/// A component surface's first ops (one `add` of its whole data), or `None`
/// when `surface` is not a component's.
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

impl Ports {
    /// A `[[provides.components]]` `file`'s structure, read from `dir` (where its
    /// `orrery.toml` is); else the refusal naming the file, the JSON error with
    /// its line and column, and the fix.
    ///
    /// # Errors
    ///
    /// The file does not read or is not JSON.
    pub fn structure_file(dir: &std::path::Path, file: &str) -> Result<Value, String> {
        let path = dir.join(file);
        let text = std::fs::read_to_string(&path).map_err(|e| {
            format!(
                "its structure `file = \"{file}\"` ({}) could not be read ({e}): put the JSON file next to its orrery.toml, or fix `file`",
                path.display()
            )
        })?;
        serde_json::from_str(&text).map_err(|e| {
            format!(
                "its structure `file = \"{file}\"` ({}) is not valid JSON: {e}: fix the JSON there, or put the structure inline as `structure`",
                path.display()
            )
        })
    }

    /// The manifests' `[[provides.components]]`, by `<ext>.<name>`: each is
    /// checked now, and one refused says why when it is shown. `structure`
    /// is the decl's, or its `file` already read by the caller (`None` when
    /// that failed).
    pub fn declare_components(&self, decls: Vec<(String, ComponentDecl)>) {
        let components = &self.placing.components;
        let mut declared = components.declared.lock();
        for (ext, decl) in decls {
            let name = format!("{ext}.{}", decl.name);
            let checked = match decl.structure {
                Some(structure) => components
                    .check_structure(&structure)
                    .map(|()| (Arc::new(structure), decl.schema)),
                None => Err(format!(
                    "its structure could not be read: `file = \"{}\"` must be a JSON file next to its orrery.toml",
                    decl.file.as_deref().unwrap_or_default()
                )),
            };
            if let Err(why) = &checked {
                tracing::warn!(target: "orrery.ui", component = %name, "a declared component was refused: {why}");
            }
            declared.insert(name, checked);
        }
    }

    /// A declared component's structure, or why it was refused; `None` when
    /// no manifest declares `name` (`<ext>.<name>`).
    pub(crate) fn declared_structure(&self, name: &str) -> Option<Result<Arc<Value>, String>> {
        self.placing
            .components
            .declared
            .lock()
            .get(name)
            .map(|d| d.as_ref().map(|(s, _)| Arc::clone(s)).map_err(Clone::clone))
    }

    /// Refuse a declared component after a load-time check: showing it then
    /// draws `why` in its placement.
    pub(crate) fn refuse_declared(&self, name: &str, why: String) {
        self.placing
            .components
            .declared
            .lock()
            .insert(name.to_owned(), Err(why));
    }

    /// The door `ui/event` goes through to process extensions.
    pub fn set_events(&self, events: Arc<dyn ExtEvents>) {
        *self.placing.components.events.write() = Some(events);
    }

    /// `ui.show` with a `component` or an inline `structure`: checked, its
    /// structure registered once, its data stored with the schema's
    /// defaults, and its node placed. The same `(owner, id)` replaces.
    pub(super) fn show_component(&self, owner: &str, params: UiShowParams) -> Result<(), String> {
        let UiShowParams {
            id,
            placement,
            component,
            structure,
            data,
            fallback,
            title,
            ..
        } = params;
        if fallback.is_some() {
            return Err(format!(
                "ui.show `{id}`: `fallback` goes with a `surface`; a component's fallback is its own text form: drop `fallback`"
            ));
        }
        let components = &self.placing.components;
        let (name, structure, schema, inline) = match (component, structure) {
            (Some(asked), _) => {
                let declared = components.declared.lock();
                // Only the owner's own: `<name>` or `<own-ext>.<name>`; the
                // agent declares none, so it shows inline structures only.
                let own: Vec<String> = owner
                    .strip_prefix("ext:")
                    .map(|ext| {
                        let mut v = vec![format!("{ext}.{asked}")];
                        if asked.starts_with(&format!("{ext}.")) {
                            v.push(asked.clone());
                        }
                        v
                    })
                    .unwrap_or_default();
                let found = own
                    .iter()
                    .find_map(|n| declared.get(n).map(|d| (n.clone(), d)));
                if found.is_none()
                    && declared.contains_key(&asked)
                    && let Some((theirs, name)) = asked.split_once('.')
                {
                    return Err(format!(
                        "ui.show `{id}`: `{name}` belongs to `{theirs}`: declare your own in [[provides.components]], or send an inline `structure`"
                    ));
                }
                match found {
                    Some((name, Ok((structure, schema)))) => {
                        (name, Arc::clone(structure), schema.clone(), false)
                    }
                    Some((name, Err(why))) => {
                        return Err(format!(
                            "ui.show `{id}`: component `{name}` was refused when it was declared: {why}. Fix it in orrery.toml and reload"
                        ));
                    }
                    None => {
                        return Err(format!(
                            "ui.show `{id}`: no component `{asked}` is declared: add [[provides.components]] name = \"{asked}\" to orrery.toml, or send an inline `structure`"
                        ));
                    }
                }
            }
            (None, Some(structure)) => {
                components
                    .check_structure(&structure)
                    .map_err(|e| format!("ui.show `{id}`: {e}"))?;
                (format!("{owner}#{id}"), Arc::new(structure), None, true)
            }
            (None, None) => unreachable!("`UiShowParams::check` asks one of them"),
        };
        let placement = self
            .placing
            .config
            .placed
            .get(&id)
            .copied()
            .unwrap_or(placement);
        self.allowed(owner, &id, placement)?;
        let data = data.unwrap_or_else(|| json!({}));
        let data = schema
            .as_ref()
            .map_or_else(|| data.clone(), |s| orrery_bind::apply_defaults(s, &data));
        let text = components
            .bound_text(&structure, schema.as_ref(), &data)
            .map_err(|e| format!("ui.show `{id}`: {e}"))?;

        let changed = {
            let mut cached = components.structures.lock();
            if cached.get(&name).is_some_and(|old| **old == *structure) {
                false
            } else {
                cached.insert(name.clone(), Arc::clone(&structure));
                true
            }
        };
        if changed && let Some(ui) = self.ui() {
            ui.structure(&name, &structure);
        }
        let key = (owner.to_owned(), id.clone());
        let placed = Placed {
            id,
            placement,
            owner: owner.to_owned(),
            title,
            state: PlacedState::Live,
            fallback: None,
        };
        components.instances.lock().insert(
            key.clone(),
            Instance {
                placed,
                component: name,
                structure,
                schema,
                inline,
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

    /// `ui.data`: `set` (the whole object) or `patch` (RFC 6902, all or
    /// none) on what `owner` showed under `id`. Checked now, so a refusal
    /// reaches the sender; sent now, or at the next allowed tick.
    ///
    /// # Errors
    ///
    /// Nothing shown under `id`, a patch that does not apply, data that is
    /// too big or that the structure cannot bind: each names the path and
    /// says the fix. The last good data stays drawn.
    pub fn data(&self, owner: &str, params: UiDataParams) -> Result<(), String> {
        params.check()?;
        let UiDataParams { id, set, patch } = params;
        let components = &self.placing.components;
        let key = (owner.to_owned(), id.clone());
        let wait = {
            let mut instances = components.instances.lock();
            let inst = instances.get_mut(&key).ok_or_else(|| {
                format!("ui.data `{id}`: nothing is shown under `{id}`: call ui.show {{id, component or structure}} first")
            })?;
            let next = match (set, patch) {
                (Some(set), _) => Value::Object(set),
                (None, Some(ops)) => apply(inst.data.clone(), &ops).map_err(|e| {
                    format!("ui.data `{id}`: the patch does not apply: {e}; the last good data stays drawn")
                })?,
                (None, None) => unreachable!("`UiDataParams::check` asks one of them"),
            };
            if !next.is_object() {
                return Err(format!(
                    "ui.data `{id}`: the data must stay one JSON object; the last good data stays drawn"
                ));
            }
            let next = inst
                .schema
                .as_ref()
                .map_or_else(|| next.clone(), |s| orrery_bind::apply_defaults(s, &next));
            let text = components
                .bound_text(&inst.structure, inst.schema.as_ref(), &next)
                .map_err(|e| format!("ui.data `{id}`: {e}; the last good data stays drawn"))?;
            inst.data = next;
            inst.text = text;
            let since = inst.last.map(|t| t.elapsed());
            match since {
                Some(since) if since < components.gap => {
                    if inst.armed {
                        // The timer already set sends this, the latest.
                        return Ok(());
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
        Ok(())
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

    /// A resumed session's component: its instance again, from the log's
    /// latest data, and drawn. One whose declared structure is gone is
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
        let inline = payload.get("structure").cloned();
        let found = match &inline {
            Some(s) => Some((Arc::new(s.clone()), None)),
            None => components
                .declared
                .lock()
                .get(&name)
                .and_then(|d| d.as_ref().ok().cloned()),
        };
        let Some((structure, schema)) = found else {
            let text = fallback
                .as_deref()
                .cloned()
                .unwrap_or_else(|| surface.clone());
            return self.place(placed, text);
        };
        components
            .structures
            .lock()
            .insert(name.clone(), Arc::clone(&structure));
        if let Some(ui) = self.ui() {
            ui.structure(&name, &structure);
        }
        let text = fallback
            .as_deref()
            .map(orrery_proto::surface::text_form)
            .unwrap_or_default();
        let key = (placed.owner.clone(), placed.id.clone());
        let data = payload.get("value").cloned().unwrap_or_else(|| json!({}));
        let inline = inline.is_some();
        components.instances.lock().insert(
            key.clone(),
            Instance {
                placed,
                component: name,
                structure,
                schema,
                inline,
                data,
                text,
                sent: None,
                last: None,
                armed: false,
            },
        );
        self.flush(&key);
    }

    /// `ui.intent {node, action, value}` on a placed component's node
    /// (`placed:<owner>:<id>`, decision 0092 §6), routed:
    /// - `open` naming the `href` of a `link` in the component's bound tree:
    ///   [`Routed::Open`], for the host to open (decision 0094 §3);
    /// - on a component the agent showed: [`Routed::Agent`], a note for the
    ///   model's next turn;
    /// - on an extension's: sent to it as `ui/event {id, action, value}`.
    ///
    /// # Errors
    ///
    /// The owning extension is not running, or this host reaches no process
    /// extension: each says the fix.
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
        // Only an href the person can see in it: a client cannot make the
        // host open a target the component never showed.
        if action == "open"
            && let Some(href) = value.as_str()
            && orrery_bind::bind(&structure, &data, &orrery_bind::BindCtx::new(0))
                .is_ok_and(|tree| has_link(&tree, href))
        {
            return Ok(Routed::Open(href.to_owned()));
        }
        if owner == AGENT {
            return Ok(Routed::Agent(agent_note(&id, action, &value)));
        }
        let Some(ext) = owner.strip_prefix("ext:") else {
            return Ok(Routed::Unknown);
        };
        let events = self.placing.components.events.read().clone().ok_or_else(|| {
            format!("`{ext}` showed `{id}`, but this host reaches no extension process, so `{action}` goes nowhere: run it as a process extension")
        })?;
        let params = serde_json::to_value(UiEventParams {
            id: id.clone(),
            action: action.to_owned(),
            value,
        })
        .map_err(|e| e.to_string())?;
        if events.notify(ext, UI_EVENT, params) {
            Ok(Routed::Sent)
        } else {
            Err(format!(
                "`{ext}`, which showed `{id}`, is not running, so `{action}` reaches nobody: start it again with /ext restart {ext}, or hide `{id}`"
            ))
        }
    }
}

/// Where [`Ports::ui_intent`] sent an action.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Routed {
    /// `node` is no component: the caller tries its flows.
    Unknown,
    /// Sent to the owning extension as `ui/event`.
    Sent,
    /// A component the agent showed: this note, for the caller to add to the
    /// conversation as a host message the model reads on its next turn
    /// (`[ext:ui] <id>: <action> <value>`). Never the person's typed message,
    /// so the model cannot take a press for words the person wrote, and it
    /// starts no turn: a press is context, not a request.
    Agent(String),
    /// `open` on a `link` the component shows: the host opens this target,
    /// after checking it, or reports it where nobody can see it open.
    Open(String),
}

/// The owner of what the agent showed (`ui.show` from the model).
const AGENT: &str = "agent";

/// The model's note for an action on its own component `id`.
fn agent_note(id: &str, action: &str, value: &Value) -> String {
    if value.is_null() {
        format!("{id}: {action}")
    } else {
        format!("{id}: {action} {value}")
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

/// Apply RFC 6902 `ops` to `doc`, all or none.
fn apply(mut doc: Value, ops: &[PatchOp]) -> Result<Value, String> {
    for (i, op) in ops.iter().enumerate() {
        let (path, done) = match op {
            PatchOp::Add { path, value } => (path, add(&mut doc, path, value.clone())),
            PatchOp::Remove { path } => (path, take(&mut doc, path).map(drop)),
            PatchOp::Replace { path, value } => (
                path,
                doc.pointer_mut(path)
                    .map(|slot| *slot = value.clone())
                    .ok_or_else(|| "nothing is there".to_owned()),
            ),
            PatchOp::Move { from, path } => (
                path,
                take(&mut doc, from).and_then(|v| add(&mut doc, path, v)),
            ),
            PatchOp::Copy { from, path } => (
                path,
                doc.pointer(from)
                    .cloned()
                    .ok_or_else(|| format!("nothing is at `from` `{from}`"))
                    .and_then(|v| add(&mut doc, path, v)),
            ),
            PatchOp::Test { path, value } => (
                path,
                if doc.pointer(path) == Some(value) {
                    Ok(())
                } else {
                    Err("`test` failed: the value differs".to_owned())
                },
            ),
        };
        done.map_err(|e| format!("op {i} at `{path}`: {e}"))?;
    }
    Ok(doc)
}

/// A pointer's parent and last token, unescaped.
fn split(path: &str) -> Result<(&str, String), String> {
    let at = path
        .rfind('/')
        .ok_or_else(|| "a path starts with `/`".to_owned())?;
    Ok((
        &path[..at],
        path[at + 1..].replace("~1", "/").replace("~0", "~"),
    ))
}

fn add(doc: &mut Value, path: &str, value: Value) -> Result<(), String> {
    if path.is_empty() {
        *doc = value;
        return Ok(());
    }
    let (parent, last) = split(path)?;
    match doc.pointer_mut(parent) {
        Some(Value::Object(map)) => {
            map.insert(last, value);
            Ok(())
        }
        Some(Value::Array(items)) if last == "-" => {
            items.push(value);
            Ok(())
        }
        Some(Value::Array(items)) => match last.parse::<usize>() {
            Ok(i) if i <= items.len() => {
                items.insert(i, value);
                Ok(())
            }
            _ => Err(format!("`{last}` is not an index of that array")),
        },
        Some(_) => Err(format!("`{parent}` is not an object or an array")),
        None => Err(format!("nothing is at `{parent}`")),
    }
}

fn take(doc: &mut Value, path: &str) -> Result<Value, String> {
    let (parent, last) = split(path)?;
    match doc.pointer_mut(parent) {
        Some(Value::Object(map)) => map
            .remove(&last)
            .ok_or_else(|| "nothing is there".to_owned()),
        Some(Value::Array(items)) => match last.parse::<usize>() {
            Ok(i) if i < items.len() => Ok(items.remove(i)),
            _ => Err(format!("`{last}` is not an index of that array")),
        },
        _ => Err(format!("nothing is at `{parent}`")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_structure_file_that_fails_names_the_file_the_line_and_the_fix() {
        let dir =
            std::env::temp_dir().join(format!("orrery-structure-file-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        std::fs::write(dir.join("good.json"), r#"{"type": "text", "value": "hi"}"#).expect("write");
        std::fs::write(dir.join("bad.json"), "{\n  \"type\": \"text\",\n  nope\n}").expect("write");
        assert_eq!(
            Ports::structure_file(&dir, "good.json"),
            Ok(json!({"type": "text", "value": "hi"}))
        );
        let bad = Ports::structure_file(&dir, "bad.json").expect_err("not JSON");
        assert!(
            bad.contains("bad.json")
                && bad.contains("line 3 column")
                && bad.contains("fix the JSON"),
            "{bad}"
        );
        let gone = Ports::structure_file(&dir, "gone.json").expect_err("missing");
        assert!(
            gone.contains("gone.json") && gone.contains("next to its orrery.toml"),
            "{gone}"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_link_is_found_only_where_the_tree_holds_it() {
        let tree = json!({"type": "column", "children": [
            {"type": "text", "value": "https://evil.example"},
            {"type": "link", "label": "PR", "href": "https://example.com/pr/1"}
        ]});
        assert!(has_link(&tree, "https://example.com/pr/1"));
        // Text that reads like a URL is no link.
        assert!(!has_link(&tree, "https://evil.example"));
    }

    #[test]
    fn an_agent_note_names_the_component_action_and_value() {
        assert_eq!(
            agent_note("chart", "select", &json!("row-3")),
            "chart: select \"row-3\""
        );
        assert_eq!(agent_note("chart", "press", &Value::Null), "chart: press");
    }

    #[test]
    fn an_intent_on_no_component_is_unknown() {
        let ports = Ports::default();
        assert_eq!(
            ports.ui_intent("placed:agent:none", "press", Value::Null),
            Ok(Routed::Unknown)
        );
    }

    fn patch(ops: Value) -> Vec<PatchOp> {
        serde_json::from_value(ops).unwrap()
    }

    #[test]
    fn a_set_is_diffed_into_the_smallest_patch() {
        // An unchanged field big enough that a patch beats replacing the whole.
        let log = "x".repeat(400);
        let a = json!({"failed": 0, "runs": [{"n": 1}, {"n": 2}], "gone": true, "log": log});
        let b = json!({"failed": 2, "runs": [{"n": 1}], "new": "x", "log": log});
        let ops = smallest("/data/ext:ci/r", &a, &b);
        let paths: Vec<String> = ops
            .iter()
            .map(|op| match op {
                UiOp::Add { path, .. } => format!("add {path}"),
                UiOp::Replace { path, .. } => format!("replace {path}"),
                UiOp::Remove { path } => format!("remove {path}"),
                _ => unreachable!(),
            })
            .collect();
        assert_eq!(
            paths,
            [
                "remove /data/ext:ci/r/gone",
                "replace /data/ext:ci/r/failed",
                "add /data/ext:ci/r/new",
                "remove /data/ext:ci/r/runs/1"
            ]
        );
        assert!(
            smallest("/d", &a, &a).is_empty(),
            "nothing changed, nothing sent"
        );
        // Everything changed: one replace is smaller than many ops.
        let many = json!({"a": [1, 2, 3, 4, 5, 6]});
        let other = json!({"a": [9, 8, 7, 6, 5, 4]});
        assert!(matches!(
            smallest("/d", &many, &other).as_slice(),
            [UiOp::Replace { .. }]
        ));
    }

    /// Decision 0092 §7: a data update is checked against the schema and a
    /// refusal names the JSON path.
    #[test]
    fn data_is_checked_against_the_schema_naming_the_path() {
        let schema = json!({
            "type": "object",
            "properties": {
                "failed": { "type": "integer", "minimum": 0 },
                "runs": { "type": "array", "items": { "type": "object", "required": ["name"], "properties": { "name": { "type": "string" } } } },
                "state": { "enum": ["ok", "failing"] }
            },
            "required": ["failed"],
            "additionalProperties": false
        });
        check_schema(
            &schema,
            &json!({"failed": 0, "runs": [{"name": "build"}], "state": "ok"}),
        )
        .unwrap();
        for (data, at) in [
            (json!({"failed": -1}), "`/failed`"),
            (
                json!({"failed": 0, "runs": [{"name": 3}]}),
                "`/runs/0/name`",
            ),
            (json!({"failed": 0, "state": "red"}), "`/state`"),
            (json!({"runs": []}), "`/`"),
            (json!({"failed": 0, "extra": 1}), "`/`"),
        ] {
            let refused = check_schema(&schema, &data).unwrap_err();
            assert!(
                refused.contains(at) && refused.contains("Fix the data"),
                "{data}: {refused}"
            );
        }
        let broken = check_schema(&json!({"type": 7}), &json!({})).unwrap_err();
        assert!(broken.contains("not valid JSON Schema"), "{broken}");
    }

    #[test]
    fn a_patch_applies_all_or_names_the_op() {
        let doc = json!({"a": 1, "list": [1, 2]});
        let out = apply(
            doc.clone(),
            &patch(json!([
                {"op": "replace", "path": "/a", "value": 2},
                {"op": "add", "path": "/list/-", "value": 3},
                {"op": "copy", "from": "/a", "path": "/b"},
                {"op": "move", "from": "/b", "path": "/c"},
                {"op": "remove", "path": "/list/0"},
                {"op": "test", "path": "/c", "value": 2}
            ])),
        )
        .unwrap();
        assert_eq!(out, json!({"a": 2, "list": [2, 3], "c": 2}));
        let refused =
            apply(doc, &patch(json!([{"op": "remove", "path": "/missing"}]))).unwrap_err();
        assert!(refused.contains("op 0 at `/missing`"), "{refused}");
    }
}
