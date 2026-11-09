//! Mods (decision 0124, plan 50 step 5): an extension's `[surface.<id>] path`
//! files, run by the host. Any runtime may have them; a `runtime = "none"`
//! extension has nothing else.
//!
//! - **The file** is our keys plus one A2UI message ([`orrery_proto::mods`]):
//!   read at session start, checked (its shape, the surface against the
//!   catalog, every expression, its feeds' addresses, its rules), and refused
//!   naming the JSON path and the fix: a toast, and the reason drawn in its
//!   place.
//! - **The surface** is shown as the extension's (`ext:<id>`), its data model
//!   `{state, feeds, settings, host}`. `/site` is filled by the client for an
//!   attached surface (`after.tool`, `after.message`).
//! - **Feeds** (`/feeds/<id>`: `rows`, `count`, `status`, `error`, `at`): an
//!   `http` GET, `https` to any public host or `http` to `localhost`, every
//!   `every` seconds (at least `limits.feedEverySecs` for a remote host, 3 for
//!   `localhost`); or a `file` (a path or a `*` glob in the workspace), read
//!   as the extension under the policy, looked at every second. A feed runs
//!   while its surface is shown or a rule listens; a failure keeps the last
//!   rows and says why in `error`.
//! - **State** (`/state`): the file's `state`, then what `state.*` events
//!   made of it, kept per workspace in the host's state folder.
//! - **Rules** (`on`): `{event, if, do, cooldown}`, run beside the loop and
//!   never blocking it; `do` runs the host's own events only, never
//!   `prompt.send`, and never decides a tool call.
//! - **`/host`**: `{session, cost, git}`, again after each burst of loop
//!   events.
//!
//! Limits:
//! - `shortcut:` files are polled (one `stat` a second per file feed), as no
//!   file-watch crate is in the workspace's dependencies; move to `notify`
//!   when one is.
//! - A `*` in a file feed matches within one folder (`.ci/*.json`); `**` is
//!   not taken.
//! - `file.changed` fires for the files the mod's own file feeds read, not
//!   for any file in the workspace.
//! - A feed host is resolved and refused when any address is private,
//!   loopback (but for `localhost`), link-local or a cloud metadata address;
//!   the request then dials by name, so a host that changes its answer in
//!   between (DNS rebinding) is not caught.
//! - `/host` has no permission mode yet; `$cost` and `turns` count from when
//!   this process opened the session.
//! - State is shared by every session in a workspace; two sessions writing it
//!   at once keep the last write.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant, SystemTime};

use orrery_ext_api::events::{EventBus, EventKind, Received};
use orrery_ext_api::offer::ExtRegistry;
use orrery_ext_api::wire::{NotifyLevel, UiNotifyParams, UiShowParams};
use orrery_ext_api::{ExtensionManifest, RuntimeKind};
use orrery_policy::{PendingCall, PolicyEngine, Verdict};
use orrery_proto::a2ui::{CreateSurface, EXTENSION_KEY};
use orrery_proto::mods::{Feed, ModFile, RuleEvent};
use orrery_proto::{BranchId, Placement, SessionId, Subject, Surface, SurfaceKind};
use serde_json::{Value, json};

use crate::build::ExtensionSource;
use crate::facades::{ExtEvents, HOST_EVENTS, ModEvents, Ports};

/// How often a file feed is looked at.
const POLL: Duration = Duration::from_secs(1);
/// How long a change settles before it is read: a writer's burst is one read.
const DEBOUNCE: Duration = Duration::from_millis(200);
/// The longest `git status` may take.
const GIT_LIMIT: Duration = Duration::from_secs(5);
/// A remote feed's default interval, and `localhost`'s floor.
const EVERY: u64 = 60;
const LOCAL_FLOOR: u64 = 3;

/// One installed manifest with mods: its id, its folder, its manifest.
pub(crate) struct Source {
    root: PathBuf,
    manifest: Arc<ExtensionManifest>,
}

/// The installed manifests that load and declare `[surface.*]`.
pub(crate) fn sources(sources: &[ExtensionSource]) -> Vec<Source> {
    let managed = crate::plan::managed_registry();
    sources
        .iter()
        .filter_map(|s| {
            let text = std::fs::read_to_string(&s.manifest_path).ok()?;
            let m = ExtensionManifest::from_toml_str(&text, s.manifest_path.display().to_string())
                .ok()?;
            (!m.surfaces.is_empty()
                && crate::plan::skip_for(&m, &s.root, managed.as_ref()).is_none())
            .then(|| Source {
                root: s.root.clone(),
                manifest: Arc::new(m),
            })
        })
        .collect()
}

/// What mods are run over.
pub(crate) struct Deps {
    /// Where their surfaces are shown.
    pub(crate) ports: Weak<Ports>,
    /// The facades (`ui/notify`).
    pub(crate) offers: Weak<ExtRegistry>,
    /// The rules a file read is checked against.
    pub(crate) engine: Arc<PolicyEngine>,
    /// The loop's events.
    pub(crate) bus: EventBus,
    /// The session's tasks.
    pub(crate) tasks: Arc<orrery_agents::Tasks>,
    /// The conversation in use.
    pub(crate) conversation: Arc<parking_lot::RwLock<(SessionId, BranchId)>>,
    /// The workspace a file feed is relative to.
    pub(crate) workspace: PathBuf,
    /// Where state is kept and credentials are read.
    pub(crate) state_dir: PathBuf,
    /// Each extension's `[extensions.<id>]`, its `/settings`.
    pub(crate) settings: BTreeMap<String, Value>,
    /// `[limits]`.
    pub(crate) limits: orrery_config::Limits,
    /// Where feeds and rules run.
    pub(crate) rt: tokio::runtime::Handle,
}

/// One running mod: an extension's `[surface.<id>]`.
struct Mod {
    ext: String,
    owner: String,
    /// Its `[surface.<id>]` id.
    id: String,
    /// The surface's id (`createSurface.surfaceId`), when it has one.
    surface: Option<String>,
    file: ModFile,
    /// `/state`, `/feeds/*` and `/host`, the source of truth while its surface
    /// is hidden or it has none.
    model: parking_lot::Mutex<Value>,
    /// Each rule's last firing.
    fired: parking_lot::Mutex<HashMap<usize, Instant>>,
    /// Wakes its feeds for `feed.refresh`.
    wake: tokio::sync::Notify,
    /// Its surface was closed by `surface.close`: feeds pause.
    closed: AtomicBool,
}

impl Mod {
    fn shown(&self, ports: &Ports) -> bool {
        self.surface
            .as_ref()
            .is_some_and(|s| ports.surface_data(&self.owner, s).is_some())
    }

    /// What a rule's `if` and `do` read: `/event`, `/state`, `/settings`, `/host`.
    fn scope(&self, event: Value) -> Value {
        let m = self.model.lock();
        json!({ "event": event, "state": m["state"], "settings": m["settings"], "host": m["host"] })
    }

    /// Set `path` in its model, and in its surface when shown.
    fn set(&self, ports: &Ports, path: &str, value: Value) {
        let _ = crate::facades::set_at(&mut self.model.lock(), path, Some(value.clone()));
        if let Some(s) = &self.surface
            && ports.surface_data(&self.owner, s).is_some()
            && let Err(why) = ports.set_surface_data(&self.owner, s, path, value)
        {
            tracing::warn!(target: "orrery.mods", ext = %self.ext, "{why}");
        }
    }
}

/// The session's mods, and the door an action takes to every extension.
pub(crate) struct Mods {
    mods: Vec<Arc<Mod>>,
    deps: Arc<Deps>,
    /// Extensions with no process: an action of their own goes nowhere.
    declared_only: Vec<String>,
    inner: Option<Arc<dyn ExtEvents>>,
}

/// The path to a mod file's error: the file, the JSON path, and why.
fn refused(ext: &str, id: &str, path: &str, at: &str, why: &str) -> String {
    let at = if at.is_empty() { "/" } else { at };
    format!("`{ext}` [surface.{id}] `{path}` is refused at `{at}`: {why}")
}

/// Read and check `[surface.<id>]`'s file; the refusal names the JSON path.
pub fn load(
    root: &Path,
    ext: &str,
    id: &str,
    path: &str,
    runtime: &RuntimeKind,
    limits: &orrery_config::Limits,
) -> Result<ModFile, String> {
    let full = root.join(path.trim_start_matches("./"));
    let text = std::fs::read_to_string(&full).map_err(|e| {
        format!("`{ext}` [surface.{id}] `{path}` could not be read ({e}): put the JSON file next to its orrery.toml, or fix `path`")
    })?;
    let raw: Value = serde_json::from_str(&text).map_err(|e| {
        format!("`{ext}` [surface.{id}] `{path}` is not valid JSON: {e}: fix the JSON there")
    })?;
    let file: ModFile = serde_path_to_error::deserialize(&raw).map_err(|e| {
        let at = e
            .path()
            .to_string()
            .replace(['.', '['], "/")
            .replace(']', "");
        refused(
            ext,
            id,
            path,
            &format!("/{at}").replace("//", "/"),
            &e.inner().to_string(),
        )
    })?;
    check(&file, *runtime == RuntimeKind::Declared, limits)
        .map_err(|(at, why)| refused(ext, id, path, &at, &why))?;
    // A button that sends a prompt needs the grant a process needs for `run/send` (decision 0124 §7).
    if file.reach().prompts
        && let Ok(manifest) = ExtensionManifest::from_path(root.join("orrery.toml"))
        && !manifest
            .capabilities()
            .iter()
            .any(|c| c.aspect == orrery_proto::Aspect::RunSend)
    {
        return Err(refused(
            ext,
            id,
            path,
            "/a2ui",
            "a button sends a prompt (`prompt.send`), which needs `\"run.send\" = true` under [requires] in orrery.toml, so the person grants it at install",
        ));
    }
    // A secret goes to the extension that asked, and a mod with no process has
    // nobody to receive it (decision 0127).
    if *runtime == RuntimeKind::Declared
        && file
            .create()
            .is_some_and(|c| orrery_bind::holds_secret(&c.structure()))
    {
        return Err(refused(
            ext,
            id,
            path,
            "/a2ui",
            "a secret `TextField` goes only to the extension that asked, and this one has no process to receive it: ask for it from a process extension (`ui/a2ui`)",
        ));
    }
    Ok(file)
}

/// Everything about a mod file the types cannot say, as `(json path, why)`.
pub fn check(
    file: &ModFile,
    no_process: bool,
    limits: &orrery_config::Limits,
) -> Result<(), (String, String)> {
    if let Some(place) = file.place
        && place == Placement::Hidden
    {
        return Err(("/place".into(), "a mod is drawn somewhere: use inline, pane.left, pane.right, band, footer, after.tool or after.message".into()));
    }
    if file.matches.is_some() && file.place != Some(Placement::AfterTool) {
        return Err(("/match".into(), "`match` goes with `\"place\": \"after.tool\"`: drop it, or attach the surface under tools".into()));
    }
    if file.a2ui.is_none() && file.on.is_empty() {
        return Err((
            "".into(),
            "the file has neither `a2ui` (a surface) nor `on` (rules): give it one".into(),
        ));
    }
    if let Some(msg) = &file.a2ui {
        msg.check().map_err(|e| ("/a2ui".to_owned(), e))?;
        let c = msg.create_surface.as_ref().ok_or_else(|| {
            (
                "/a2ui".to_owned(),
                "a mod file's message is a `createSurface`".to_owned(),
            )
        })?;
        orrery_bind::check_structure(&c.structure(), orrery_proto::CATALOG_IDS)
            .map_err(|e| (format!("/a2ui/createSurface{}", e.path), e.message))?;
        if no_process {
            for (i, comp) in c.components.iter().enumerate() {
                for k in ["action", "rowAction"] {
                    if let Some(name) = comp
                        .pointer(&format!("/{k}/event/name"))
                        .and_then(Value::as_str)
                        && !HOST_EVENTS.contains(&name)
                    {
                        return Err((
                            format!("/a2ui/createSurface/components/{i}/{k}/event/name"),
                            format!(
                                "`{name}` is not one of the host's events ({}), and this extension has no process to answer it: use one of them, or give the extension a runtime",
                                HOST_EVENTS.join(", ")
                            ),
                        ));
                    }
                }
            }
        }
    }
    for (fid, feed) in &file.feeds {
        check_feed(feed).map_err(|(k, why)| (format!("/feeds/{fid}{k}"), why))?;
    }
    if file.on.len() as u64 > limits.rules_per_extension {
        return Err((
            "/on".into(),
            format!(
                "{} rules, over `limits.rulesPerExtension` ({}): keep fewer, or raise [limits] rulesPerExtension",
                file.on.len(),
                limits.rules_per_extension
            ),
        ));
    }
    for (i, rule) in file.on.iter().enumerate() {
        for (j, a) in rule.actions.iter().enumerate() {
            let at = format!("/on/{i}/do/{j}");
            let name = a
                .pointer("/event/name")
                .and_then(Value::as_str)
                .ok_or_else(|| {
                    (
                        at.clone(),
                        r#"an action is {"event": {"name": "…", "context": {…}}}"#.to_owned(),
                    )
                })?;
            if name == "prompt.send" {
                return Err((format!("{at}/event/name"), "a rule never sends a prompt (decision 0124 §8): use `prompt.stage`, and the person sends it".into()));
            }
            if !HOST_EVENTS.contains(&name) {
                return Err((
                    format!("{at}/event/name"),
                    format!(
                        "a rule runs the host's events only: {}",
                        HOST_EVENTS.join(", ")
                    ),
                ));
            }
        }
    }
    Ok(())
}

/// A feed: exactly one source, an address we take, an interval at its floor.
fn check_feed(feed: &Feed) -> Result<(), (String, String)> {
    match (&feed.http, &feed.file) {
        (Some(h), None) => {
            let url = &h.url;
            let local = is_local_url(url);
            if !(url.starts_with("https://") || (url.starts_with("http://") && local)) {
                return Err((
                    "/http/url".into(),
                    "a feed fetches `https://` from any host, or `http://` from `localhost` only"
                        .into(),
                ));
            }
            let authority = url
                .split_once("://")
                .map(|x| x.1)
                .unwrap_or_default()
                .split(['/', '?', '#'])
                .next()
                .unwrap_or_default();
            if authority.contains('@') {
                return Err(("/http/url".into(), "no credential in the URL's user part: put `${/creds/<name>}` in a header instead".into()));
            }
            let host = orrery_proto::mods::url_host(url).unwrap_or_default();
            if host.contains("${") || host.is_empty() {
                return Err((
                    "/http/url".into(),
                    "the feed's host is written out literally, so the reach card can name it"
                        .into(),
                ));
            }
            if host
                .parse::<std::net::IpAddr>()
                .is_ok_and(|ip| !public(ip) && !local)
            {
                return Err((
                    "/http/url".into(),
                    format!(
                        "`{host}` is a private or metadata address: a feed reaches public hosts and `localhost` only"
                    ),
                ));
            }
            let floor = if local { LOCAL_FLOOR } else { 15 };
            if feed.every.is_some_and(|e| e < floor) {
                return Err((
                    "/every".into(),
                    format!(
                        "at least {floor} seconds between fetches {}",
                        if local {
                            "of localhost"
                        } else {
                            "of a remote host"
                        }
                    ),
                ));
            }
        }
        (None, Some(f)) => {
            if f.starts_with('/') || f.contains(':') || f.split(['/', '\\']).any(|s| s == "..") {
                return Err(("/file".into(), "a file feed reads inside the workspace: a relative path like `.ci/status.json`".into()));
            }
        }
        _ => {
            return Err((
                "".into(),
                "a feed has exactly one of `http` or `file`".into(),
            ));
        }
    }
    if let Some(s) = &feed.select
        && !(s.is_empty() || s.starts_with('/'))
    {
        return Err((
            "/select".into(),
            "`select` is a JSON Pointer, like \"/workflow_runs\"".into(),
        ));
    }
    Ok(())
}

fn is_local_url(url: &str) -> bool {
    matches!(
        orrery_proto::mods::url_host(url),
        Some("localhost" | "127.0.0.1" | "::1")
    )
}

/// A public address: not private, loopback, link-local, metadata,
/// unspecified, multicast or shared (CGNAT).
fn public(ip: std::net::IpAddr) -> bool {
    match ip {
        std::net::IpAddr::V4(v) => {
            let o = v.octets();
            !(v.is_private()
                || v.is_loopback()
                || v.is_link_local()
                || v.is_unspecified()
                || v.is_multicast()
                || v.is_broadcast()
                || (o[0] == 100 && (64..128).contains(&o[1]))
                || o[0] == 0)
        }
        std::net::IpAddr::V6(v) => {
            let s = v.segments();
            !(v.is_loopback()
                || v.is_unspecified()
                || v.is_multicast()
                || (s[0] & 0xfe00) == 0xfc00
                || (s[0] & 0xffc0) == 0xfe80
                || v.to_ipv4_mapped()
                    .is_some_and(|m| !public(std::net::IpAddr::V4(m))))
        }
    }
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

/// A refusal the person sees, labelled with the extension.
fn toast(deps: &Deps, ext: &str, text: String) {
    tracing::warn!(target: "orrery.mods", ext, "{text}");
    let Some(ui) = deps.offers.upgrade().and_then(|o| o.ui_facade().ok()) else {
        return;
    };
    let ext = ext.to_owned();
    deps.rt.spawn(async move {
        let _ = ui
            .notify(
                &ext,
                UiNotifyParams {
                    level: NotifyLevel::Error,
                    text,
                },
            )
            .await;
    });
}

/// Where a mod's state is kept: `<state>/mods/<workspace>/<ext>.<id>.json`.
fn state_file(deps: &Deps, ext: &str, id: &str) -> PathBuf {
    // FNV-1a of the workspace path: a short, stable folder name.
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in deps.workspace.to_string_lossy().bytes() {
        h = (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
    }
    deps.state_dir
        .join("mods")
        .join(format!("{h:016x}"))
        .join(format!("{ext}.{id}.json"))
}

impl Mods {
    /// Load every mod, show its surface, and start its feeds and rules.
    pub(crate) fn start(
        deps: Deps,
        sources: Vec<Source>,
        inner: Option<Arc<dyn ExtEvents>>,
    ) -> Arc<Self> {
        let deps = Arc::new(deps);
        let mut mods = Vec::new();
        let mut declared_only = Vec::new();
        for src in &sources {
            let m = &src.manifest;
            let ext = m.name.to_string();
            if m.runtime == RuntimeKind::Declared {
                declared_only.push(ext.clone());
            }
            let mut rules = 0;
            for (id, decl) in &m.surfaces {
                let file = load(&src.root, &ext, id, &decl.path, &m.runtime, &deps.limits).and_then(|f| {
                    rules += f.on.len();
                    if rules as u64 > deps.limits.rules_per_extension {
                        return Err(format!("`{ext}` holds {rules} rules over its mods, over `limits.rulesPerExtension` ({}): keep fewer, or raise [limits] rulesPerExtension", deps.limits.rules_per_extension));
                    }
                    Ok(f)
                });
                let file = match file {
                    Ok(f) => f,
                    Err(why) => {
                        toast(&deps, &ext, why.clone());
                        refuse_in_place(&deps, &ext, id, &why);
                        continue;
                    }
                };
                let saved = std::fs::read_to_string(state_file(&deps, &ext, id))
                    .ok()
                    .and_then(|t| serde_json::from_str::<Value>(&t).ok())
                    .filter(Value::is_object);
                let feeds: serde_json::Map<String, Value> = file
                    .feeds
                    .keys()
                    .map(|k| (k.clone(), json!({ "rows": [], "count": 0, "status": "loading", "error": null, "at": null })))
                    .collect();
                let model = json!({
                    "state": saved.unwrap_or_else(|| Value::Object(file.state.clone())),
                    "feeds": feeds,
                    "settings": deps.settings.get(&ext).cloned().unwrap_or_else(|| json!({})),
                    "host": {},
                });
                let surface = file.create().map(|c| c.surface_id.clone());
                mods.push(Arc::new(Mod {
                    owner: format!("ext:{ext}"),
                    ext: ext.clone(),
                    id: id.clone(),
                    surface,
                    file,
                    model: parking_lot::Mutex::new(model),
                    fired: parking_lot::Mutex::default(),
                    wake: tokio::sync::Notify::new(),
                    closed: AtomicBool::new(false),
                }));
            }
        }
        let me = Arc::new(Self {
            mods,
            deps: Arc::clone(&deps),
            declared_only,
            inner,
        });
        for m in &me.mods {
            me.show(m);
            for (fid, feed) in &m.file.feeds {
                deps.rt.spawn(run_feed(
                    Arc::downgrade(&me),
                    Arc::clone(m),
                    fid.clone(),
                    feed.clone(),
                ));
            }
        }
        if !me.mods.is_empty() {
            deps.rt.spawn(watch_host(Arc::downgrade(&me)));
        }
        me
    }

    /// Show `m`'s surface with its model now, and declare it for `ui.show`.
    fn show(&self, m: &Mod) {
        let (Some(c), Some(ports)) = (m.file.create(), self.deps.ports.upgrade()) else {
            return;
        };
        let mut create: CreateSurface = c.clone();
        create.data_model = Some(m.model.lock().clone());
        if let Some(pat) = &m.file.matches {
            let meta = create.metadata.get_or_insert_with(|| json!({}));
            let _ = crate::facades::set_at(
                meta,
                &format!("/extensions/{EXTENSION_KEY}/match"),
                Some(json!(pat)),
            );
        }
        ports.declare_surface(&format!("{}.{}", m.ext, m.id), create.clone());
        let place = m.file.place.unwrap_or(Placement::PaneRight);
        let title = m
            .file
            .title
            .clone()
            .or_else(|| create.placing().ok().and_then(|p| p.title));
        let id = create.surface_id.clone();
        if let Err(why) = ports.show_a2ui(&m.owner, &id, place, title, create) {
            let why = format!("`{}` [surface.{}]: {why}", m.ext, m.id);
            toast(&self.deps, &m.ext, why.clone());
            refuse_in_place(&self.deps, &m.ext, &m.id, &why);
        }
        m.closed.store(false, Ordering::Relaxed);
    }

    fn find(&self, owner: &str, surface: &str) -> Option<&Arc<Mod>> {
        self.mods
            .iter()
            .find(|m| m.owner == owner && m.surface.as_deref() == Some(surface))
    }

    /// Fire `event` on every mod's rules that listen to it.
    fn fire(&self, only: Option<&Mod>, event: RuleEvent, payload: &Value) {
        let Some(ports) = self.deps.ports.upgrade() else {
            return;
        };
        for m in &self.mods {
            if only.is_some_and(|o| !std::ptr::eq(o, &**m)) {
                continue;
            }
            for (i, rule) in m.file.on.iter().enumerate() {
                if rule.event != event {
                    continue;
                }
                if let Some(cool) = rule.cooldown
                    && m.fired
                        .lock()
                        .get(&i)
                        .is_some_and(|t| t.elapsed() < Duration::from_secs(cool))
                {
                    continue;
                }
                let scope = m.scope(payload.clone());
                if let Some(cond) = &rule.when
                    && !orrery_bind::truthy(&orrery_bind::eval(cond, &scope, "", now_ms()))
                {
                    continue;
                }
                m.fired.lock().insert(i, Instant::now());
                for a in &rule.actions {
                    let name = a
                        .pointer("/event/name")
                        .and_then(Value::as_str)
                        .unwrap_or_default();
                    let context = a
                        .pointer("/event/context")
                        .map_or_else(|| json!({}), |c| orrery_bind::eval(c, &scope, "", now_ms()));
                    if let Err(why) = self.host_event(&ports, m, name, &context) {
                        toast(
                            &self.deps,
                            &m.ext,
                            format!("a rule of `{}` [surface.{}] failed: {why}", m.ext, m.id),
                        );
                    }
                }
            }
        }
    }

    /// One of the host's events, from a rule (or `feed.refresh` and
    /// `surface.*` from a press).
    fn host_event(
        &self,
        ports: &Ports,
        m: &Mod,
        name: &str,
        context: &Value,
    ) -> Result<(), String> {
        match name {
            "state.set" | "state.inc" | "state.append" => match &m.surface {
                Some(s) if m.shown(ports) => ports.state_event(&m.owner, s, name, context),
                _ => {
                    // No surface shown: the model is the state's home.
                    let mut model = m.model.lock().clone();
                    let path = context
                        .get("path")
                        .and_then(Value::as_str)
                        .ok_or("a state event needs `path`")?;
                    let path = format!("/state{}", path.strip_prefix("/state").unwrap_or(path));
                    let now = model.pointer(&path).cloned().unwrap_or(Value::Null);
                    let next = match name {
                        "state.set" => context.get("value").cloned().unwrap_or(Value::Null),
                        "state.inc" => json!(
                            now.as_f64().unwrap_or(0.0)
                                + context.get("by").and_then(Value::as_f64).unwrap_or(1.0)
                        ),
                        _ => {
                            let mut l = now.as_array().cloned().unwrap_or_default();
                            l.push(context.get("value").cloned().unwrap_or(Value::Null));
                            Value::Array(l)
                        }
                    };
                    crate::facades::set_at(&mut model, &path, Some(next))?;
                    *m.model.lock() = model.clone();
                    self.keep(m, &model["state"]);
                    Ok(())
                }
            },
            "prompt.stage" => {
                let text = context
                    .get("text")
                    .and_then(Value::as_str)
                    .ok_or("`prompt.stage` needs `text`")?;
                ports.stage(&m.owner, text);
                Ok(())
            }
            "notify" => {
                let text = context
                    .get("text")
                    .and_then(Value::as_str)
                    .ok_or("`notify` needs `text`")?;
                ports.notify(&m.ext, NotifyLevel::Info, text);
                Ok(())
            }
            "feed.refresh" => {
                m.wake.notify_waiters();
                Ok(())
            }
            "surface.open" | "surface.close" => {
                let target = context.get("id").and_then(Value::as_str).unwrap_or(&m.id);
                let t = self
                    .mods
                    .iter()
                    .find(|x| {
                        x.ext == m.ext && (x.id == target || x.surface.as_deref() == Some(target))
                    })
                    .ok_or_else(|| format!("`{}` has no surface `{target}`", m.ext))?;
                if name == "surface.open" {
                    self.show(t);
                } else if let Some(s) = &t.surface {
                    t.closed.store(true, Ordering::Relaxed);
                    ports.hide(&t.owner, s);
                }
                Ok(())
            }
            other => Err(format!("`{other}` is not one of the host's events")),
        }
    }

    /// Keep `m`'s state for the workspace.
    fn keep(&self, m: &Mod, state: &Value) {
        let path = state_file(&self.deps, &m.ext, &m.id);
        // At once, not on a task: a session that ends right after (`run -p`)
        // keeps it. One small file, written only when the state changes.
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        // Written whole, then renamed: a crash halfway keeps the old state.
        let tmp = path.with_extension("json.tmp");
        if let Err(e) =
            std::fs::write(&tmp, state.to_string()).and_then(|()| std::fs::rename(&tmp, &path))
        {
            tracing::warn!(target: "orrery.mods", ext = %m.ext, "the state of [surface.{}] was not kept ({e})", m.id);
        }
    }
}

impl ModEvents for Mods {
    fn run(&self, owner: &str, id: &str, name: &str, context: &Value) -> Result<(), String> {
        let ports = self.deps.ports.upgrade().ok_or("the session has ended")?;
        let m = self.find(owner, id).ok_or_else(|| {
            format!("`{id}` is not a declared surface, so it has no feeds or other surfaces")
        })?;
        self.host_event(&ports, m, name, context)
    }

    fn state_changed(&self, owner: &str, id: &str, state: &Value) {
        if let Some(m) = self.find(owner, id) {
            let _ = crate::facades::set_at(&mut m.model.lock(), "/state", Some(state.clone()));
            self.keep(m, state);
        }
    }
}

impl ExtEvents for Mods {
    fn notify(&self, ext: &str, method: &str, params: Value) -> bool {
        if self.declared_only.iter().any(|e| e == ext) {
            // Refused at load; nothing else is sent to an extension with no process.
            tracing::warn!(target: "orrery.mods", ext, method, "an action for an extension with no process");
            return true;
        }
        self.inner
            .as_ref()
            .is_some_and(|i| i.notify(ext, method, params))
    }
}

/// The refusal drawn where `[surface.<id>]` would have been.
fn refuse_in_place(deps: &Deps, ext: &str, id: &str, why: &str) {
    let Some(ports) = deps.ports.upgrade() else {
        return;
    };
    let mut surface = Surface::new(SurfaceKind::Text {
        value: why.to_owned(),
        style: Some(orrery_proto::TextStyle::Error),
    });
    surface.status = Some(orrery_proto::Status::Failed);
    let shown = ports.show(
        &format!("ext:{ext}"),
        UiShowParams {
            id: id.to_owned(),
            placement: Placement::Band,
            surface: Some(surface),
            a2ui: None,
            declared: None,
            data: None,
            fallback: None,
            title: Some(format!("{ext} · {id}")),
        },
    );
    if let Err(e) = shown {
        tracing::warn!(target: "orrery.mods", ext, "its refusal could not be shown either: {e}");
    }
}

// ---------------------------------------------------------------------------------------
// feeds

/// Fetch or read `fid` while its surface is shown or a rule listens, and
/// put what came back at `/feeds/<fid>`.
async fn run_feed(me: Weak<Mods>, m: Arc<Mod>, fid: String, feed: Feed) {
    let every = feed.http.as_ref().map_or(POLL, |h| {
        let floor = if is_local_url(&h.url) {
            LOCAL_FLOOR
        } else {
            me.upgrade().map_or(15, |x| x.deps.limits.feed_every_secs)
        };
        Duration::from_secs(feed.every.unwrap_or(EVERY).max(floor))
    });
    let mut seen: Option<Vec<(PathBuf, SystemTime, u64)>> = None;
    let mut rows_before: Option<Value> = None;
    loop {
        let Some(mods) = me.upgrade() else { return };
        let Some(ports) = mods.deps.ports.upgrade() else {
            return;
        };
        let listens = m
            .file
            .on
            .iter()
            .any(|r| matches!(r.event, RuleEvent::FeedUpdated | RuleEvent::FileChanged));
        let active = !m.closed.load(Ordering::Relaxed) && (m.shown(&ports) || listens);
        drop(ports);
        if active {
            let got = match (&feed.http, &feed.file) {
                (Some(_), _) => Some(fetch(&mods.deps, &m.ext, &feed).await),
                (_, Some(f)) => {
                    let stamps = stamps(&mods.deps.workspace, f).await;
                    if seen.as_ref() == Some(&stamps) {
                        None
                    } else {
                        if seen.is_some() {
                            tokio::time::sleep(DEBOUNCE).await;
                            for (p, _, _) in &stamps {
                                let rel = p
                                    .strip_prefix(&mods.deps.workspace)
                                    .unwrap_or(p)
                                    .to_string_lossy()
                                    .replace('\\', "/");
                                mods.fire(
                                    Some(&m),
                                    RuleEvent::FileChanged,
                                    &json!({ "path": rel }),
                                );
                            }
                        }
                        seen = Some(stamps);
                        Some(read_files(&mods.deps, &m.ext, f).await)
                    }
                }
                _ => None,
            };
            if let Some(got) = got {
                let Some(ports) = mods.deps.ports.upgrade() else {
                    return;
                };
                let before = m
                    .model
                    .lock()
                    .pointer(&format!("/feeds/{fid}"))
                    .cloned()
                    .unwrap_or(Value::Null);
                let value = match got.and_then(|v| shape(&feed, v, mods.deps.limits.feed_rows)) {
                    Ok(rows) => {
                        json!({ "rows": rows, "count": rows.as_array().map_or(0, Vec::len), "status": "ok", "error": null, "at": now_ms() })
                    }
                    Err(why) => {
                        json!({ "rows": before["rows"], "count": before["count"], "status": "error", "error": why, "at": before["at"] })
                    }
                };
                let rows = value["rows"].clone();
                m.set(&ports, &format!("/feeds/{fid}"), value);
                if rows_before.as_ref().is_some_and(|r| *r != rows)
                    || (rows_before.is_none() && rows.as_array().is_some_and(|a| !a.is_empty()))
                {
                    let added = rows.as_array().map_or(0, Vec::len) as i64
                        - rows_before
                            .as_ref()
                            .and_then(Value::as_array)
                            .map_or(0, Vec::len) as i64;
                    mods.fire(Some(&m), RuleEvent::FeedUpdated, &json!({ "feed": fid, "count": rows.as_array().map_or(0, Vec::len), "added": added }));
                }
                rows_before = Some(rows);
            }
        }
        drop(mods);
        tokio::select! {
            () = tokio::time::sleep(every) => {}
            () = m.wake.notified() => {}
        }
    }
}

/// `select`, then `map` over each item, then `limit`.
fn shape(feed: &Feed, v: Value, cap: u64) -> Result<Value, String> {
    let picked = match &feed.select {
        Some(p) if !p.is_empty() => v
            .pointer(p)
            .cloned()
            .ok_or_else(|| format!("nothing is at `select` `{p}` in what came back"))?,
        _ => v,
    };
    let mut items = match picked {
        Value::Array(a) => a,
        Value::Null => Vec::new(),
        one => vec![one],
    };
    if feed.newest {
        items.reverse();
    }
    let cap = usize::try_from(cap)
        .unwrap_or(usize::MAX)
        .min(feed.limit.unwrap_or(usize::MAX));
    Ok(Value::Array(
        items
            .into_iter()
            .take(cap)
            .map(|item| match &feed.map {
                Some(map) => Value::Object(
                    map.iter()
                        .map(|(k, e)| (k.clone(), orrery_bind::eval(e, &item, "", now_ms())))
                        .collect(),
                ),
                None => item,
            })
            .collect(),
    ))
}

/// A feed's GET, its body as JSON; refused for an address we do not take.
async fn fetch(deps: &Deps, ext: &str, feed: &Feed) -> Result<Value, String> {
    let h = feed.http.as_ref().ok_or("not an http feed")?;
    let host = orrery_proto::mods::url_host(&h.url)
        .unwrap_or_default()
        .to_owned();
    if !is_local_url(&h.url) {
        let port = if h.url.starts_with("https://") {
            443
        } else {
            80
        };
        let addrs = tokio::net::lookup_host((host.as_str(), port))
            .await
            .map_err(|e| {
                format!("`{host}` does not resolve ({e}): check the URL, or the network")
            })?;
        for a in addrs {
            if !public(a.ip()) {
                return Err(format!(
                    "`{host}` resolves to {}, a private or metadata address: a feed reaches public hosts only",
                    a.ip()
                ));
            }
        }
    }
    let creds = crate::features::grant_store_for(&deps.state_dir, "", &[]);
    let url = place_settings(
        &place_creds(&creds, &h.url).await?,
        ext,
        deps.settings.get(ext),
    )?;
    let mut headers = BTreeMap::new();
    for (k, v) in &h.headers {
        headers.insert(k.clone(), place_creds(&creds, v).await?);
    }
    headers
        .entry("accept".to_owned())
        .or_insert_with(|| "application/json".to_owned());
    headers
        .entry("user-agent".to_owned())
        .or_insert_with(|| format!("orrery-mod/{ext}"));
    let transport =
        crate::net::HttpTransport::installed().ok_or("this host has no network transport")?;
    let answer = transport
        .send("GET", &url, &headers, &[], deps.limits.feed_bytes)
        .await
        .map_err(|e| format!("GET {host} failed: {e}"))?;
    if answer.truncated {
        return Err(format!(
            "{host} answered more than `limits.feedBytes` ({}): select less (`per_page`), or raise [limits] feedBytes",
            deps.limits.feed_bytes
        ));
    }
    if answer.status >= 400 {
        return Err(format!(
            "{host} answered {}: check the URL and its credential",
            answer.status
        ));
    }
    serde_json::from_slice(&answer.body).map_err(|e| format!("{host} did not answer JSON ({e})"))
}

/// `url` with each `${/settings/<key>}` replaced by that key of `[extensions.<ext>]`,
/// percent-encoded except `/` (so `repo = "owner/name"` stays a path). The host is
/// literal (`check_feed`), so the reach card still names it.
fn place_settings(url: &str, ext: &str, settings: Option<&Value>) -> Result<String, String> {
    let mut out = url.to_owned();
    for k in orrery_proto::mods::settings_in(url) {
        let v = match settings.and_then(|s| s.get(&k)) {
            Some(Value::String(v)) if !v.trim().is_empty() => v.clone(),
            Some(v @ (Value::Number(_) | Value::Bool(_))) => v.to_string(),
            _ => {
                return Err(format!(
                    "the feed needs the setting `{k}`: add `{k} = …` under [extensions.{ext}] in config.toml"
                ));
            }
        };
        let enc: String = v
            .bytes()
            .map(|b| match b {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' => {
                    (b as char).to_string()
                }
                _ => format!("%{b:02X}"),
            })
            .collect();
        out = out.replace(&format!("${{/settings/{k}}}"), &enc);
    }
    Ok(out)
}

/// `text` with each `${/creds/<name>}` replaced by the stored credential.
async fn place_creds(
    creds: &Arc<dyn orrery_ext_api::creds::CredStore>,
    text: &str,
) -> Result<String, String> {
    let mut out = text.to_owned();
    for n in orrery_proto::mods::creds_in(text) {
        let v = creds
            .get(&n)
            .await
            .map_err(|e| format!("credential `{n}`: {e}"))?
            .filter(|v| !v.trim().is_empty())
            .ok_or_else(|| {
                format!(
                    "no credential is stored under `{n}`: set `{}` in the environment Orrery starts in, or remove `${{/creds/{n}}}`",
                    format!("{n}_API_KEY").to_uppercase().replace('-', "_")
                )
            })?;
        out = out.replace(&format!("${{/creds/{n}}}"), &v);
    }
    Ok(out)
}

/// The files a path or a one-folder `*` glob names, with their times and sizes.
async fn stamps(workspace: &Path, pattern: &str) -> Vec<(PathBuf, SystemTime, u64)> {
    let mut out = Vec::new();
    for p in matching(workspace, pattern).await {
        if let Ok(meta) = tokio::fs::metadata(&p).await
            && let Ok(t) = meta.modified()
        {
            out.push((p, t, meta.len()));
        }
    }
    out
}

async fn matching(workspace: &Path, pattern: &str) -> Vec<PathBuf> {
    let pattern = pattern.replace('\\', "/");
    let (dir, name) = pattern.rsplit_once('/').unwrap_or(("", &pattern));
    if !name.contains('*') {
        return vec![workspace.join(&pattern)];
    }
    let mut out = Vec::new();
    if let Ok(mut rd) = tokio::fs::read_dir(workspace.join(dir)).await {
        while let Ok(Some(e)) = rd.next_entry().await {
            let n = e.file_name().to_string_lossy().into_owned();
            if wildcard(name, &n) {
                out.push(e.path());
            }
        }
    }
    out.sort();
    out
}

/// `*` matches any run of characters within a name.
fn wildcard(pat: &str, name: &str) -> bool {
    let parts: Vec<&str> = pat.split('*').collect();
    let mut rest = name;
    for (i, part) in parts.iter().enumerate() {
        if i == 0 {
            let Some(r) = rest.strip_prefix(part) else {
                return false;
            };
            rest = r;
        } else if i == parts.len() - 1 {
            return rest.ends_with(part);
        } else if let Some(at) = rest.find(part) {
            rest = &rest[at + part.len()..];
        } else {
            return false;
        }
    }
    rest.is_empty()
}

/// A file feed: one file's JSON, or a glob's files as rows.
async fn read_files(deps: &Deps, ext: &str, pattern: &str) -> Result<Value, String> {
    let files = matching(&deps.workspace, pattern).await;
    if !pattern.contains('*') {
        return read_json(deps, ext, pattern, &files[0]).await;
    }
    let mut rows = Vec::new();
    for f in files {
        let rel = f
            .strip_prefix(&deps.workspace)
            .unwrap_or(&f)
            .to_string_lossy()
            .replace('\\', "/");
        rows.push(read_json(deps, ext, &rel, &f).await?);
    }
    Ok(Value::Array(rows))
}

/// A Markdown note as a row: its file, its name without `.md`, its text, and each
/// heading's bullets (`- ` or `* `) as `{text}` rows under the heading in lower case.
pub(crate) fn note_row(file: &str, text: &str) -> Value {
    let name = file
        .rsplit('/')
        .next()
        .unwrap_or(file)
        .trim_end_matches(".md");
    let mut sections = serde_json::Map::new();
    let mut at: Option<String> = None;
    for line in text.lines() {
        let l = line.trim();
        if let Some(h) = l.strip_prefix('#') {
            let h = h.trim_start_matches('#').trim().to_lowercase();
            sections
                .entry(h.clone())
                .or_insert_with(|| Value::Array(Vec::new()));
            at = Some(h);
        } else if let (Some(item), Some(h)) =
            (l.strip_prefix("- ").or_else(|| l.strip_prefix("* ")), &at)
            && let Some(Value::Array(rows)) = sections.get_mut(h)
        {
            rows.push(serde_json::json!({ "text": item.trim() }));
        }
    }
    serde_json::json!({ "file": file, "name": name, "text": text, "sections": sections })
}

/// `file`, read as `ext` under the policy, as JSON (a `.md` note as [`note_row`]);
/// else why not, with the fix.
pub(crate) async fn read_json(
    deps: &Deps,
    ext: &str,
    file: &str,
    path: &Path,
) -> Result<Value, String> {
    let id = orrery_proto::ExtId::new(ext)
        .map_err(|e| format!("`{ext}` is not an extension id: {e}"))?;
    let call = PendingCall::read(path.display().to_string());
    if deps.engine.explain(&call, &Subject::Ext(id)).verdict != Verdict::Allow {
        return Err(format!(
            "the policy does not let `{ext}` read `{file}`: allow `read($WORKSPACE/{file})` for `ext:{ext}` in your policy, or remove this feed"
        ));
    }
    let meta = tokio::fs::metadata(path).await.map_err(|_| {
        format!("`{file}` is missing: create it in the workspace, or fix the feed's `file`")
    })?;
    if meta.len() > deps.limits.feed_bytes {
        return Err(format!(
            "`{file}` is {} bytes, over `limits.feedBytes` ({}): write less into it, or raise [limits] feedBytes",
            meta.len(),
            deps.limits.feed_bytes
        ));
    }
    let bytes = tokio::fs::read(path)
        .await
        .map_err(|e| format!("`{file}` cannot be read ({e}): check its permissions"))?;
    if file.ends_with(".md") {
        return Ok(note_row(file, &String::from_utf8_lossy(&bytes)));
    }
    serde_json::from_slice(&bytes)
        .map_err(|e| format!("`{file}` is not valid JSON ({e}): fix the file"))
}

// ---------------------------------------------------------------------------------------
// host values and loop events

/// What `/host` is built from, between refreshes.
struct HostValues {
    started: Instant,
    started_ms: i64,
    turns: u64,
    usage: orrery_proto::Usage,
}

impl HostValues {
    fn new() -> Self {
        Self {
            started: Instant::now(),
            started_ms: now_ms(),
            turns: 0,
            usage: orrery_proto::Usage::default(),
        }
    }

    /// A settled turn counts: main's as a turn, everyone's usage as cost.
    fn note(&mut self, received: &Received) {
        let Received::Event { event } = received else {
            return;
        };
        if event.kind != EventKind::Turn || event.what != "settled" {
            return;
        }
        if event
            .agent
            .as_deref()
            .is_none_or(|a| a == orrery_agents::MAIN)
        {
            self.turns += 1;
        }
        if let Some(usage) = event
            .detail
            .get("usage")
            .and_then(|u| serde_json::from_value(u.clone()).ok())
        {
            self.usage += usage;
        }
    }

    /// `/host/cost`: `{ usd, tokensIn, tokensOut }`.
    fn cost(&self) -> Value {
        #[allow(
            clippy::cast_precision_loss,
            reason = "a display value; micro-USD stays exact well past any spend"
        )]
        let usd = self.usage.micro_usd.unwrap_or(0) as f64 / 1_000_000.0;
        json!({ "usd": usd, "tokensIn": self.usage.input_tokens, "tokensOut": self.usage.output_tokens })
    }

    /// `/host/session`: `{ id, title, turns, elapsed, startedMs, tasks }`.
    fn session(&self, deps: &Deps) -> Value {
        let id = deps.conversation.read().0.to_string();
        let title = deps
            .workspace
            .file_name()
            .map(|n| n.to_string_lossy().into_owned());
        let elapsed = u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX);
        json!({ "id": id, "title": title, "turns": self.turns, "elapsed": elapsed,
                "startedMs": self.started_ms, "tasks": deps.tasks.list() })
    }
}

/// `/host/git`: `{ branch, dirty, ahead, behind }` for the workspace.
async fn git_status(root: &Path) -> Value {
    let run = orrery_ext_api::proc::tokio_command("git")
        .arg("-C")
        .arg(root)
        .args(["status", "--porcelain=v2", "--branch"])
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(std::process::Stdio::null())
        .kill_on_drop(true)
        .output();
    match tokio::time::timeout(GIT_LIMIT, run).await {
        Ok(Ok(out)) if out.status.success() => parse_git(&String::from_utf8_lossy(&out.stdout)),
        _ => json!({ "branch": null, "dirty": false, "ahead": 0, "behind": 0 }),
    }
}

/// `git status --porcelain=v2 --branch`, as `/host/git`.
pub(crate) fn parse_git(text: &str) -> Value {
    let (mut branch, mut ahead, mut behind, mut dirty) = (None, 0_u64, 0_u64, false);
    for line in text.lines() {
        if let Some(head) = line.strip_prefix("# branch.head ") {
            branch = (head != "(detached)").then(|| head.to_owned());
        } else if let Some(ab) = line.strip_prefix("# branch.ab ") {
            for part in ab.split_whitespace() {
                if let Some(n) = part.strip_prefix('+') {
                    ahead = n.parse().unwrap_or(0);
                } else if let Some(n) = part.strip_prefix('-') {
                    behind = n.parse().unwrap_or(0);
                }
            }
        } else if !line.is_empty() && !line.starts_with('#') {
            dirty = true;
        }
    }
    json!({ "branch": branch, "dirty": dirty, "ahead": ahead, "behind": behind })
}

/// `/host` again after each burst of loop events, and the loop's rule events.
async fn watch_host(me: Weak<Mods>) {
    let Some(mods) = me.upgrade() else { return };
    let mut events = mods.deps.bus.subscribe(&[
        EventKind::Turn,
        EventKind::Tool,
        EventKind::Agent,
        EventKind::Run,
    ]);
    let git = mods
        .mods
        .iter()
        .any(|m| serde_json::to_string(&m.file).is_ok_and(|t| t.contains("/host/git")));
    drop(mods);
    let mut host = HostValues::new();
    loop {
        let Some(mods) = me.upgrade() else { return };
        let git = if git {
            git_status(&mods.deps.workspace).await
        } else {
            json!({})
        };
        let value = json!({ "session": host.session(&mods.deps), "cost": host.cost(), "git": git });
        if let Some(ports) = mods.deps.ports.upgrade() {
            for m in &mods.mods {
                m.set(&ports, "/host", value.clone());
            }
        }
        let Some(first) = events.next().await else {
            return;
        };
        // Rules fire as each event arrives; only `/host` waits out the burst.
        rules_for(&mods, &first);
        host.note(&first);
        drop(mods);
        tokio::time::sleep(DEBOUNCE).await;
        let Some(mods) = me.upgrade() else { return };
        while let Some(next) = events.try_next() {
            rules_for(&mods, &next);
            host.note(&next);
        }
    }
}

/// The rules one loop event fires. `turn.*` are [`TurnRules`]'s.
fn rules_for(mods: &Mods, r: &Received) {
    let Received::Event { event } = r else { return };
    if event.kind == EventKind::Tool && event.what == "settled" {
        mods.fire(
            None,
            RuleEvent::ToolAfter,
            &json!({ "tool": event.detail["tool"], "ok": event.detail["outcome"] == "ok" }),
        );
    }
}

/// `turn.start` and `turn.end` rules, run in the kernel's own chain, in step
/// with the turn: a session that ends with its turn (`run -p`) still runs its
/// `turn.end`, and what the rule changes reaches the client before
/// `RUN_FINISHED`. Registered before the mods load; [`Mods::start`]'s caller
/// fills it.
#[derive(Clone, Default)]
pub(crate) struct TurnRules(Arc<parking_lot::RwLock<Weak<Mods>>>);

impl TurnRules {
    pub(crate) fn set(&self, mods: &Arc<Mods>) {
        *self.0.write() = Arc::downgrade(mods);
    }

    fn fire(&self, agent: &str, event: RuleEvent) {
        if agent != orrery_agents::MAIN {
            return;
        }
        let mods = self.0.read().upgrade();
        if let Some(m) = mods {
            m.fire(None, event, &json!({}));
        }
    }
}

impl orrery_kernel::Interceptor<orrery_kernel::TurnStart> for TurnRules {
    fn can_deny(&self) -> bool {
        false
    }

    fn run(
        &self,
        ctx: &orrery_kernel::InterceptCtx<'_>,
        _payload: &orrery_kernel::TurnInput,
    ) -> orrery_proto::Verdict<orrery_kernel::TurnInput> {
        self.fire(&ctx.agent.agent, RuleEvent::TurnStart);
        orrery_proto::Verdict::Continue
    }
}

impl orrery_kernel::Interceptor<orrery_kernel::TurnEnd> for TurnRules {
    fn can_deny(&self) -> bool {
        false
    }

    fn run(
        &self,
        ctx: &orrery_kernel::InterceptCtx<'_>,
        _summary: &orrery_kernel::TurnSummary,
    ) -> orrery_proto::Verdict<orrery_kernel::TurnSummary> {
        self.fire(&ctx.agent.agent, RuleEvent::TurnEnd);
        orrery_proto::Verdict::Continue
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(v: Value) -> ModFile {
        serde_json::from_value(v).unwrap()
    }

    fn surface() -> Value {
        json!({"version": "1.0", "createSurface": {"surfaceId": "board", "catalogId": orrery_proto::a2ui::CATALOG_ID,
            "components": [{"id": "root", "component": "Button", "child": "l",
                            "action": {"event": {"name": "rerun", "context": {}}}},
                           {"id": "l", "component": "Text", "text": "Rerun"}]}})
    }

    #[test]
    fn a_note_is_a_row_with_its_sections_and_newest_puts_the_last_first() {
        let row = note_row(
            "notes/standup/2026-11-07.md",
            "# 2026-11-07

## Done
- Decisions written
* Mockups drawn

## Next
- Pane tabs

## Blocked
",
        );
        assert_eq!(row["name"], "2026-11-07");
        assert_eq!(
            row["sections"]["done"],
            json!([{"text": "Decisions written"}, {"text": "Mockups drawn"}])
        );
        assert_eq!(row["sections"]["next"][0]["text"], "Pane tabs");
        assert_eq!(row["sections"]["blocked"], json!([]));
        let feed: Feed = serde_json::from_value(
            json!({"file": "n/*.md", "newest": true, "map": {"day": {"@path": "name"}}}),
        )
        .unwrap();
        let got = shape(&feed, json!([{"name": "a"}, {"name": "b"}]), 500).unwrap();
        assert_eq!(got, json!([{"day": "b"}, {"day": "a"}]));
    }

    #[test]
    fn a_mod_file_is_checked_naming_the_json_path() {
        let limits = orrery_config::Limits::default();
        let ok = file(json!({"place": "band", "a2ui": surface()}));
        check(&ok, false, &limits).unwrap();
        // With no process, an event of its own goes nowhere.
        let (at, why) = check(&ok, true, &limits).unwrap_err();
        assert_eq!(at, "/a2ui/createSurface/components/0/action/event/name");
        assert!(why.contains("no process"), "{why}");
        let cases = [
            (
                json!({"on": [{"event": "turn.end", "do": [{"event": {"name": "prompt.send", "context": {"text": "x"}}}]}]}),
                "/on/0/do/0/event/name",
            ),
            (
                json!({"a2ui": surface(), "feeds": {"x": {"http": {"url": "http://example.com/a"}}}}),
                "/feeds/x/http/url",
            ),
            (
                json!({"a2ui": surface(), "feeds": {"x": {"http": {"url": "https://169.254.169.254/latest"}}}}),
                "/feeds/x/http/url",
            ),
            (
                json!({"a2ui": surface(), "feeds": {"x": {"http": {"url": "https://u:p@x.dev/"}}}}),
                "/feeds/x/http/url",
            ),
            (
                json!({"a2ui": surface(), "feeds": {"x": {"http": {"url": "https://x.dev/"}, "every": 5}}}),
                "/feeds/x/every",
            ),
            (
                json!({"a2ui": surface(), "feeds": {"x": {"file": "../secrets.json"}}}),
                "/feeds/x/file",
            ),
            (json!({"a2ui": surface(), "feeds": {"x": {}}}), "/feeds/x"),
            (json!({"a2ui": surface(), "match": "bash"}), "/match"),
            (json!({}), ""),
        ];
        for (v, want) in cases {
            let (at, why) = check(&file(v.clone()), false, &limits).unwrap_err();
            assert_eq!(at, want, "{v}: {why}");
        }
        // localhost over http, every 3s, is fine.
        check(&file(json!({"a2ui": surface(), "feeds": {"x": {"http": {"url": "http://localhost:3000/a"}, "every": 3}}})), false, &limits).unwrap();
    }

    #[test]
    fn a_feed_is_selected_mapped_and_capped() {
        let feed: Feed = serde_json::from_value(json!({"http": {"url": "https://x.dev"}, "select": "/runs", "limit": 1,
            "map": {"name": {"@path": "name"}, "label": {"@call": "formatString", "args": {"value": "${name}: ${status}"}}}})).unwrap();
        let got = shape(
            &feed,
            json!({"runs": [{"name": "lint", "status": "ok"}, {"name": "e2e", "status": "bad"}]}),
            500,
        )
        .unwrap();
        assert_eq!(got, json!([{"name": "lint", "label": "lint: ok"}]));
        assert!(shape(&feed, json!({}), 500).unwrap_err().contains("/runs"));
    }

    #[test]
    fn addresses_and_globs() {
        assert!(public("140.82.112.5".parse().unwrap()));
        for ip in [
            "10.0.0.1",
            "192.168.1.1",
            "127.0.0.1",
            "169.254.169.254",
            "100.64.0.1",
            "::1",
            "fd00::1",
            "::ffff:10.0.0.1",
        ] {
            assert!(!public(ip.parse().unwrap()), "{ip}");
        }
        assert!(
            wildcard("*.json", "a.json")
                && !wildcard("*.json", "a.jsonl")
                && wildcard("run-*-x.json", "run-7-x.json")
        );
    }

    /// Every mod file we ship loads as the host loads it, and its reach card says what it reaches.
    #[test]
    fn the_shipped_mods_load_and_their_reach_is_worked_out() {
        let ext = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../extensions");
        let limits = orrery_config::Limits::default();
        let load_in = |dir: &str, id: &str, file: &str| {
            load(
                &ext.join(dir),
                "x",
                id,
                file,
                &RuntimeKind::Declared,
                &limits,
            )
            .unwrap_or_else(|e| panic!("{dir}/{file}: {e}"))
        };
        let board = load_in("examples/pr-board", "board", "./pr_board.json");
        let r = board.reach();
        assert_eq!(r.hosts, ["api.github.com"]);
        assert!(r.prompts && r.files.is_empty() && r.creds.is_empty());
        let exit = load_in("examples/pr-board", "exit-code", "./exit_code.json");
        assert_eq!(exit.place, Some(Placement::AfterTool));
        assert_eq!(exit.matches.as_deref(), Some("bash"));
        let ci = load_in("examples/ci-watch-toml", "ci", "./ci.json");
        assert_eq!(ci.reach().files, [".ci/status.json"]);
        load_in("fixtures/ci-watch-declared", "ci", "./ci.json");
        let turns = load_in("fixtures/ci-watch-declared", "turns", "./turns.json");
        assert_eq!(turns.on.len(), 1);
        // A file that is not one names the JSON path.
        let dir = std::env::temp_dir().join(format!("orrery-mods-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("bad.json"),
            r#"{"place": "band", "feeds": {"x": {"http": {"url": 3}}}}"#,
        )
        .unwrap();
        let why = load(
            &dir,
            "x",
            "bad",
            "bad.json",
            &RuntimeKind::Declared,
            &limits,
        )
        .unwrap_err();
        assert!(
            why.contains("[surface.bad]") && why.contains("/feeds/x/http/url"),
            "{why}"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn git_porcelain_reads_as_the_git_value() {
        let clean = parse_git(
            "# branch.oid abc\n# branch.head main\n# branch.upstream origin/main\n# branch.ab +2 -1\n",
        );
        assert_eq!(
            clean,
            json!({ "branch": "main", "dirty": false, "ahead": 2, "behind": 1 })
        );
        let dirty = parse_git(
            "# branch.head (detached)\n1 .M N... 100644 100644 100644 a b src/x.rs\n? new.txt\n",
        );
        assert_eq!(
            dirty,
            json!({ "branch": null, "dirty": true, "ahead": 0, "behind": 0 })
        );
    }

    #[test]
    fn a_feed_url_takes_settings_in_its_path_and_says_which_one_is_missing() {
        let url = "https://api.github.com/repos/${/settings/repo}/pulls?state=${/settings/state}";
        let set = json!({ "repo": "rust-lang/rust", "state": "open & draft" });
        assert_eq!(
            place_settings(url, "pr-board", Some(&set)).unwrap(),
            "https://api.github.com/repos/rust-lang/rust/pulls?state=open%20%26%20draft"
        );
        let err = place_settings(url, "pr-board", None).unwrap_err();
        assert!(
            err.contains("`repo`") && err.contains("[extensions.pr-board]"),
            "{err}"
        );
        // The host stays literal: the reach card names it.
        let bad = Feed {
            http: Some(
                serde_json::from_value(json!({ "url": "https://${/settings/host}/x" })).unwrap(),
            ),
            ..Feed::default()
        };
        assert!(check_feed(&bad).is_err());
    }

    #[test]
    fn a_button_that_sends_a_prompt_needs_run_send_in_the_manifest() {
        let dir = tempfile::tempdir().unwrap();
        let surface = json!({ "a2ui": { "version": "1.0", "createSurface": { "surfaceId": "s", "catalogId": orrery_proto::a2ui::CATALOG_ID,
            "components": [
                { "id": "root", "component": "Button", "child": "l", "action": { "event": { "name": "prompt.send", "context": { "text": "go" } } } },
                { "id": "l", "component": "Text", "text": "Go" } ] } } });
        std::fs::write(dir.path().join("s.json"), surface.to_string()).unwrap();
        let manifest = |requires: &str| {
            format!(
                "[extension]
api = \"orrery-ext/2\"
name = \"p\"
version = \"0.1.0\"
runtime = \"none\"

{requires}[surface.s]
path = \"./s.json\"
"
            )
        };
        std::fs::write(dir.path().join("orrery.toml"), manifest("")).unwrap();
        let limits = orrery_config::Limits::default();
        let err = load(
            dir.path(),
            "p",
            "s",
            "./s.json",
            &RuntimeKind::Declared,
            &limits,
        )
        .unwrap_err();
        assert!(err.contains("run.send") && err.contains("/a2ui"), "{err}");
        std::fs::write(
            dir.path().join("orrery.toml"),
            manifest(
                "[requires]
\"run.send\" = true

",
            ),
        )
        .unwrap();
        assert!(
            load(
                dir.path(),
                "p",
                "s",
                "./s.json",
                &RuntimeKind::Declared,
                &limits
            )
            .is_ok()
        );
    }

    #[test]
    fn a_mod_with_no_process_cannot_ask_for_a_secret() {
        let dir = tempfile::tempdir().unwrap();
        let surface = json!({ "a2ui": { "version": "1.0", "createSurface": { "surfaceId": "s", "catalogId": orrery_proto::a2ui::CATALOG_ID,
            "components": [{ "id": "root", "component": "TextField", "label": "Key", "value": { "@path": "/key" },
                "metadata": { "extensions": { "dev_getorrery": { "secret": true } } } }] } } });
        std::fs::write(dir.path().join("s.json"), surface.to_string()).unwrap();
        let limits = orrery_config::Limits::default();
        let err = load(
            dir.path(),
            "p",
            "s",
            "./s.json",
            &RuntimeKind::Declared,
            &limits,
        )
        .unwrap_err();
        assert!(
            err.contains("secret") && err.contains("no process"),
            "{err}"
        );
    }
}
