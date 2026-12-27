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
use orrery_mods::{place_settings, shape, wildcard};
use orrery_policy::{PendingCall, PolicyEngine, Verdict};
use orrery_proto::a2ui::{CreateSurface, EXTENSION_KEY};
use orrery_proto::mods::{Feed, ModFile, RuleEvent, is_local_url};
use orrery_proto::{BranchId, Placement, SessionId, Subject, Surface, SurfaceKind};
use serde_json::{Value, json};

use crate::build::ExtensionSource;
use crate::facades::{ExtEvents, ModEvents, Ports};
pub use orrery_mods::{check, load};

/// How often a file feed is looked at.
const POLL: Duration = Duration::from_secs(1);
/// How long a change settles before it is read: a writer's burst is one read.
const DEBOUNCE: Duration = Duration::from_millis(200);
/// The longest `git status` may take.
const GIT_LIMIT: Duration = Duration::from_secs(5);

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
        orrery_mods::scope(&self.model.lock(), event)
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
    orrery_mods::state_file(&deps.state_dir, &deps.workspace, ext, id)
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
                let saved = orrery_mods::saved_state(&state_file(&deps, &ext, id));
                let feeds: serde_json::Map<String, Value> = file
                    .feeds
                    .keys()
                    .map(|k| (k.clone(), orrery_mods::loading()))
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
                let Some(actions) = orrery_mods::rule_actions(rule, &scope) else {
                    continue;
                };
                m.fired.lock().insert(i, Instant::now());
                for (name, context) in actions {
                    if let Err(why) = self.host_event(&ports, m, &name, &context) {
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
                    orrery_mods::state_event(&mut model, name, context)?;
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
        if let Err(e) = orrery_mods::keep_state(&path, state) {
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
        let floor = me.upgrade().map_or(15, |x| x.deps.limits.feed_every_secs);
        orrery_mods::every(&feed, &h.url, floor)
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
                let value = orrery_mods::feed_value(
                    got.and_then(|v| shape(&feed, v, mods.deps.limits.feed_rows)),
                    &before,
                );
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
        orrery_proto::mods::resolved_public(&host, addrs.map(|a| a.ip()))?;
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

/// `file`, read as `ext` under the policy, as JSON (a `.md` note as [`orrery_mods::note_row`]);
/// else why not, with the fix.
pub(crate) async fn read_json(
    deps: &Deps,
    ext: &str,
    file: &str,
    path: &Path,
) -> Result<Value, String> {
    let id = orrery_proto::ExtId::new(ext)
        .map_err(|e| format!("`{ext}` is not an extension id: {e}"))?;
    let Some(name) = path.to_str() else {
        return Err(format!(
            "the name of `{file}` is not valid Unicode, so it cannot be checked: rename the file"
        ));
    };
    let call = PendingCall::read(name);
    if deps.engine.rules().in_closed_home(&call) {
        return Err(format!(
            "`{file}` is inside Orrery's own folder, which no mod may read: keep the file in the project, or remove this feed"
        ));
    }
    if deps.engine.explain(&call, &Subject::Ext(id)).verdict != Verdict::Allow {
        return Err(format!(
            "the policy does not let `{ext}` read `{file}`: allow `read($WORKSPACE/{file})` for `ext:{ext}` in your policy, or remove this feed"
        ));
    }
    // The file the policy was asked about, whatever a link does meanwhile.
    let path = &orrery_policy::r#match::real_path(name, deps.engine.rules().root());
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
    orrery_mods::file_value(file, &String::from_utf8_lossy(&bytes))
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
}
