//! Declared extensions (decision 0092 §3, plan 42 W2.2 and the declared half
//! of W2.3): a manifest with `runtime = "none"` starts no process. The host
//! shows its `[[provides.placements]]` as components at session start, fills
//! their data, and runs their `[provides.actions]`.
//!
//! - **File data** (`data = { file = "…" }`): the workspace file is read as
//!   one JSON object, checked against the policy as a read by `ext:<id>` (the
//!   same rules a process extension's `broker.read` meets), polled every
//!   second and re-read [`DEBOUNCE`] after a change.
//! - **Host values** (`data = "$session"`, `$cost`, `$git`, `$tasks`): built
//!   from what the host holds, again after each burst of loop events on the
//!   bus (turns, tools, agents, runs). Shapes: [`session`], [`HostValues::cost`],
//!   [`git_status`], [`tasks`].
//! - **A refusal** (missing file, bad JSON, a denied read, data the structure
//!   cannot bind) keeps the last good data drawn and sets the extension's
//!   status segment, keyed by the placement id, to the reason and its fix.
//!   With no good data yet, the placement shows that text instead.
//! - **Actions**: a `ui.intent` on a declared component reaches [`Declared`]
//!   as `ui/event`. `send` posts the text to the agent as the extension's
//!   (`run/send`, needs `[requires] "run.send"`); `command` runs an installed
//!   tool's slash command, called as `ext:<id>` through the registry's
//!   dispatch and its policy. A refusal is a toast naming the fix.
//!
//! Limits:
//! - `shortcut:` the file is polled (one `stat` a second per placement), as no
//!   file-watch crate is in the workspace's dependencies; move to `notify`
//!   when one is.
//! - `$git` runs `git status` after each burst of loop events, so a change
//!   made outside the session shows at the next turn or tool call.
//! - `$cost` and `$session.turns` count from when this process opened the
//!   session: a resumed session starts them at zero. A bus lag drops the
//!   usage of the turns it skipped.
//! - `$session.elapsed` is as of the last refresh, not a ticking clock; bind
//!   `startedMs` with `format = "relative"` for one that moves.
//! - `command` reaches tools' commands only (what extensions register), not
//!   the client's built-in commands (`/theme`, `/model`), which live in the
//!   CLI's own registry.
//! - A data update that the structure refuses is not retried until the source
//!   changes again.
//! - At load, a component that names an action its manifest lacks, or whose
//!   structure fails its check, is refused: its placement draws why and a
//!   notice says it. A bound `action` (an object) is checked only when pressed.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant, SystemTime};

use orrery_ext_api::events::{EventBus, EventKind, Received};
use orrery_ext_api::manifest::{DataSource, PlacementDecl};
use orrery_ext_api::offer::{Caller, ExtRegistry};
use orrery_ext_api::wire::{
    NotifyLevel, RunSendParams, UI_EVENT, UiDataParams, UiEventParams, UiNotifyParams, UiShowParams,
};
use orrery_ext_api::{ExtensionManifest, RuntimeKind};
use orrery_kernel::Kernel;
use orrery_policy::{PendingCall, PolicyEngine, Verdict};
use orrery_proto::{Aspect, BranchId, SessionId, Subject, Surface, SurfaceKind, UserInput};
use serde_json::{Value, json};

use crate::build::ExtensionSource;
use crate::facades::{ExtEvents, Ports};

/// How often a file source is looked at.
const POLL: Duration = Duration::from_secs(1);
/// How long a change settles before it is read: a writer's burst is one read.
const DEBOUNCE: Duration = Duration::from_millis(200);
/// The longest `git status` may take.
const GIT_LIMIT: Duration = Duration::from_secs(5);

/// The installed `runtime = "none"` manifests that load: parsed, and not
/// skipped (revoked, refused by the managed registry).
pub(crate) fn manifests(sources: &[ExtensionSource]) -> Vec<Arc<ExtensionManifest>> {
    let managed = crate::plan::managed_registry();
    sources
        .iter()
        .filter_map(|s| {
            let text = std::fs::read_to_string(&s.manifest_path).ok()?;
            let m = ExtensionManifest::from_toml_str(&text, s.manifest_path.display().to_string())
                .ok()?;
            (m.runtime == RuntimeKind::Declared
                && crate::plan::skip_for(&m, &s.root, managed.as_ref()).is_none())
            .then(|| Arc::new(m))
        })
        .collect()
}

/// What declared extensions are run over.
pub(crate) struct Deps {
    /// Where their components are shown.
    pub(crate) ports: Weak<Ports>,
    /// The facades (`run/send`, `ui/notify`) and tool dispatch.
    pub(crate) offers: Weak<ExtRegistry>,
    /// The tool registry in force, for commands.
    pub(crate) kernel: Weak<Kernel>,
    /// The rules a file read is checked against.
    pub(crate) engine: Arc<PolicyEngine>,
    /// The loop's events.
    pub(crate) bus: EventBus,
    /// The session's tasks.
    pub(crate) tasks: Arc<orrery_agents::Tasks>,
    /// The conversation in use.
    pub(crate) conversation: Arc<parking_lot::RwLock<(SessionId, BranchId)>>,
    /// The workspace a file source is relative to.
    pub(crate) workspace: PathBuf,
    /// `limits.dataBytes`: a bigger file is refused before it is read.
    pub(crate) data_bytes: u64,
    /// Where actions and watchers run.
    pub(crate) rt: tokio::runtime::Handle,
}

/// The declared extensions of a session: their watchers run, and they are
/// the door `ui/event` takes to them, every other extension's going to
/// `inner`.
pub(crate) struct Declared {
    exts: BTreeMap<String, Arc<ExtensionManifest>>,
    deps: Arc<Deps>,
    inner: Option<Arc<dyn ExtEvents>>,
}

impl Declared {
    /// Show every declared placement with a component and start feeding it.
    pub(crate) fn start(
        deps: Deps,
        exts: Vec<Arc<ExtensionManifest>>,
        inner: Option<Arc<dyn ExtEvents>>,
    ) -> Arc<Self> {
        let deps = Arc::new(deps);
        let mut host = Vec::new();
        for m in &exts {
            let ext = m.name.to_string();
            // Refused at load, before any placement shows: drawn in the placement and said in a notice.
            if let Some(ports) = deps.ports.upgrade() {
                for why in load_checks(&ports, m) {
                    toast(&deps, &ext, why);
                }
            }
            for decl in m
                .provides
                .placements
                .iter()
                .filter(|p| p.component.is_some())
            {
                let mut feed = Feed::new(&ext, decl.clone());
                match &decl.data {
                    Some(DataSource::File { file }) => {
                        deps.rt
                            .spawn(watch_file(Arc::clone(&deps), feed, file.clone()));
                    }
                    Some(DataSource::Host(value)) => host.push((value.clone(), feed)),
                    // No source: the schema's defaults alone.
                    None => {
                        if let Some(ports) = deps.ports.upgrade() {
                            feed.apply(&ports, Ok(json!({})));
                        }
                    }
                }
            }
        }
        if !host.is_empty() {
            deps.rt.spawn(watch_host(Arc::clone(&deps), host));
        }
        let exts = exts.into_iter().map(|m| (m.name.to_string(), m)).collect();
        Arc::new(Self { exts, deps, inner })
    }
}

impl ExtEvents for Declared {
    fn notify(&self, ext: &str, method: &str, params: Value) -> bool {
        let Some(manifest) = self.exts.get(ext) else {
            return self
                .inner
                .as_ref()
                .is_some_and(|i| i.notify(ext, method, params));
        };
        // Nothing else is sent to a declared extension: it has no process.
        if method != UI_EVENT {
            return true;
        }
        let event: UiEventParams = match serde_json::from_value(params) {
            Ok(e) => e,
            Err(e) => {
                toast(
                    &self.deps,
                    ext,
                    format!(
                        "a `ui/event` for `{ext}` does not read ({e}); this is the host's bug: report it"
                    ),
                );
                return true;
            }
        };
        let action = match action(manifest, &event.action).and_then(|a| a.with_value(&event.value))
        {
            Ok(a) => a,
            Err(why) => {
                toast(&self.deps, ext, why);
                return true;
            }
        };
        let (deps, ext) = (Arc::clone(&self.deps), ext.to_owned());
        self.deps.rt.spawn(async move {
            if let Err(why) = run_action(&deps, &ext, &event.action, action).await {
                toast(&deps, &ext, why);
            }
        });
        true
    }
}

/// Check a declared manifest's components at load: one whose structure was
/// refused, or that names an action `[provides.actions]` lacks, is refused
/// (its placement then draws why). Gives each refusal's notice text.
pub(crate) fn load_checks(ports: &Ports, manifest: &ExtensionManifest) -> Vec<String> {
    let ext = manifest.name.to_string();
    let mut out = Vec::new();
    for decl in &manifest.provides.components {
        let name = format!("{ext}.{}", decl.name);
        let why = match ports.declared_structure(&name) {
            Some(Ok(structure)) => {
                let missing = missing_actions(&structure, manifest);
                if missing.is_empty() {
                    continue;
                }
                let first = &missing[0];
                let why = format!(
                    "it names the action{} {} that `{ext}` does not declare: add [provides.actions.{first}] with `send = \"…\"` or `command = \"/…\"` to its orrery.toml",
                    if missing.len() > 1 { "s" } else { "" },
                    missing
                        .iter()
                        .map(|a| format!("`{a}`"))
                        .collect::<Vec<_>>()
                        .join(", "),
                );
                ports.refuse_declared(&name, why.clone());
                why
            }
            Some(Err(why)) => why,
            None => continue,
        };
        out.push(format!("component `{name}` is refused: {why}"));
    }
    out
}

/// The actions a structure names (`action`, `rowAction` given as a string)
/// that `manifest` does not declare, each once, in order. A bound action
/// (an object) is not known until binding, and a `custom`'s props are its own.
pub fn missing_actions(structure: &Value, manifest: &ExtensionManifest) -> Vec<String> {
    fn walk(v: &Value, out: &mut Vec<String>) {
        match v {
            Value::Object(map) => {
                for (k, x) in map {
                    match (k.as_str(), x) {
                        ("action" | "rowAction", Value::String(a)) if !out.contains(a) => {
                            out.push(a.clone())
                        }
                        ("props", _) => {}
                        _ => walk(x, out),
                    }
                }
            }
            Value::Array(items) => items.iter().for_each(|x| walk(x, out)),
            _ => {}
        }
    }
    let mut named = Vec::new();
    walk(structure, &mut named);
    named.retain(|a| !manifest.provides.actions.contains_key(a));
    named
}

/// A refusal the person sees, labelled with the extension.
fn toast(deps: &Deps, ext: &str, text: String) {
    tracing::warn!(target: "orrery.declared", ext, "{text}");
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

/// What a declared action does.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Action {
    /// A message to the agent, as the extension's.
    Send(String),
    /// A slash command, `/cmd args`.
    Command(String),
}

/// The most an action's `${value}` carries, in bytes.
pub(crate) const VALUE_BYTES: usize = 4 * 1024;

impl Action {
    /// `${value}` in the text or the line replaced by `value`: a string as
    /// is, anything else as compact JSON, null as nothing. Never a shell: a
    /// command still goes through the command registry.
    pub(crate) fn with_value(self, value: &Value) -> Result<Self, String> {
        let fill = |t: String| -> Result<String, String> {
            if !t.contains("${value}") {
                return Ok(t);
            }
            let v = match value {
                Value::Null => String::new(),
                Value::String(s) => s.clone(),
                other => other.to_string(),
            };
            if v.len() > VALUE_BYTES {
                return Err(format!(
                    "the action's value is {} bytes, over the {VALUE_BYTES} an action's `${{value}}` carries: send a key or a path (a row `key`, a file name), not the content",
                    v.len()
                ));
            }
            Ok(t.replace("${value}", &v))
        };
        Ok(match self {
            Self::Send(t) => Self::Send(fill(t)?),
            Self::Command(l) => Self::Command(fill(l)?),
        })
    }
}

/// The action `name` of `manifest`, if it declares it and holds what it
/// needs; else the refusal with its fix.
pub(crate) fn action(manifest: &ExtensionManifest, name: &str) -> Result<Action, String> {
    let ext = &manifest.name;
    let decl = manifest.provides.actions.get(name).ok_or_else(|| {
        format!(
            "`{ext}` declares no action `{name}`: add [provides.actions.{name}] with `send = \"…\"` or `command = \"/…\"` to its orrery.toml"
        )
    })?;
    if let Some(text) = &decl.send {
        if !manifest
            .capabilities()
            .iter()
            .any(|c| c.aspect == Aspect::RunSend)
        {
            return Err(format!(
                "`{ext}`'s action `{name}` sends a message to the agent, but `{ext}` holds no `run.send` grant: add `\"run.send\" = true` under [requires] in its orrery.toml and reinstall, so the person can grant it"
            ));
        }
        return Ok(Action::Send(text.clone()));
    }
    decl.command.clone().map(Action::Command).ok_or_else(|| {
        format!(
            "`{ext}`'s action `{name}` has neither `send` nor `command`: give it one in orrery.toml"
        )
    })
}

async fn run_action(deps: &Deps, ext: &str, name: &str, action: Action) -> Result<(), String> {
    let offers = deps.offers.upgrade().ok_or("the session has ended")?;
    match action {
        Action::Send(text) => {
            let run = offers.run_facade()?;
            run.send(ext, RunSendParams::new(UserInput::text(text)))
                .await
                .map(drop)
                .map_err(|e| format!("`{ext}`'s action `{name}` could not send: {e}"))
        }
        Action::Command(line) => {
            let kernel = deps.kernel.upgrade().ok_or("the session has ended")?;
            let (tool, input) = command_call(&kernel, &line)?;
            offers
                .call_tool(&Caller::Extension(ext.to_owned()), &tool, input)
                .await
                .map(drop)
                .map_err(|e| {
                    format!(
                        "`{ext}`'s action `{name}` ran `{line}`, which was refused or failed: {e}"
                    )
                })
        }
    }
}

/// The tool a typed command calls, and its input, as the client resolves a
/// typed line: the longest command leading it.
fn command_call(kernel: &Kernel, line: &str) -> Result<(String, Value), String> {
    let typed = line.trim().trim_start_matches('/');
    let registry = kernel.registry();
    let commands: Vec<(String, String, Value)> = registry
        .entries()
        .filter(|e| e.state == orrery_tools::ExtState::Live)
        .filter_map(|e| {
            e.spec
                .command
                .as_ref()
                .map(|c| (c.clone(), e.r#ref.to_string(), e.spec.input_schema.clone()))
        })
        .collect();
    let (command, rest) = orrery_proto::tool::command::resolve(commands.iter().map(|c| c.0.as_str()), typed)
        .ok_or_else(|| {
            format!(
                "no installed tool answers `/{typed}`: an action runs an extension's command, so install the extension that provides it, or fix `command` in orrery.toml"
            )
        })?;
    let (_, tool, schema) = commands
        .iter()
        .find(|c| c.0 == command)
        .ok_or("the command list changed")?;
    let input = orrery_proto::tool::command::input(schema, &rest)
        .map_err(|e| format!("`/{command}` {e}"))?;
    Ok((tool.clone(), input))
}

/// One declared placement and what was last shown in it.
struct Feed {
    ext: String,
    owner: String,
    decl: PlacementDecl,
    /// The component is placed with good data.
    shown: bool,
    /// A refusal is drawn.
    refused: bool,
}

impl Feed {
    fn new(ext: &str, decl: PlacementDecl) -> Self {
        Self {
            ext: ext.to_owned(),
            owner: format!("ext:{ext}"),
            decl,
            shown: false,
            refused: false,
        }
    }

    /// New data, or why there is none: shown, `set`, or refused.
    fn apply(&mut self, ports: &Ports, data: Result<Value, String>) {
        let id = self.decl.id.clone();
        let done = data.and_then(|v| match v {
            Value::Object(map) if self.shown => ports.data(
                &self.owner,
                UiDataParams {
                    id: id.clone(),
                    set: Some(map),
                    patch: None,
                },
            ),
            Value::Object(map) => ports
                .show(
                    &self.owner,
                    UiShowParams {
                        id: id.clone(),
                        placement: self.decl.placement,
                        surface: None,
                        component: self.decl.component.clone(),
                        structure: None,
                        data: Some(Value::Object(map)),
                        fallback: None,
                        title: Some(self.decl.title.clone()),
                    },
                )
                .map(|()| self.shown = true),
            _ => Err(
                "the data is not one JSON object: make the source hold `{ … }` at its top"
                    .to_owned(),
            ),
        });
        match done {
            Ok(()) if self.refused => {
                self.refused = false;
                ports.status(&self.ext, &id, None);
            }
            Ok(()) => {}
            Err(why) => self.refuse(ports, &why),
        }
    }

    /// The last good data stays drawn, the status segment says why; with
    /// none yet, the reason is what is drawn.
    fn refuse(&mut self, ports: &Ports, why: &str) {
        let text = format!("{}: {why}", self.decl.title);
        tracing::warn!(target: "orrery.declared", ext = %self.ext, id = %self.decl.id, "{text}");
        self.refused = true;
        if self.shown {
            ports.status(&self.ext, &self.decl.id, Some(&text));
            return;
        }
        let mut surface = Surface::new(SurfaceKind::Text {
            value: text,
            style: Some(orrery_proto::TextStyle::Error),
        });
        surface.status = Some(orrery_proto::Status::Failed);
        let shown = ports.show(
            &self.owner,
            UiShowParams {
                id: self.decl.id.clone(),
                placement: self.decl.placement,
                surface: Some(surface),
                component: None,
                structure: None,
                data: None,
                fallback: None,
                title: Some(self.decl.title.clone()),
            },
        );
        if let Err(e) = shown {
            tracing::warn!(target: "orrery.declared", ext = %self.ext, "its refusal could not be shown either: {e}");
        }
    }
}

/// A file's size and time, `None` while it is missing.
async fn stamp(path: &Path) -> Option<(SystemTime, u64)> {
    let meta = tokio::fs::metadata(path).await.ok()?;
    Some((meta.modified().ok()?, meta.len()))
}

async fn watch_file(deps: Arc<Deps>, mut feed: Feed, file: String) {
    let path = deps.workspace.join(&file);
    let mut seen: Option<Option<(SystemTime, u64)>> = None;
    loop {
        let now = stamp(&path).await;
        if seen.as_ref() != Some(&now) {
            if seen.is_some() {
                tokio::time::sleep(DEBOUNCE).await;
            }
            let read_at = stamp(&path).await;
            let data = read_json(&deps, &feed.ext, &file, &path).await;
            let Some(ports) = deps.ports.upgrade() else {
                return;
            };
            feed.apply(&ports, data);
            seen = Some(read_at);
        } else if deps.ports.strong_count() == 0 {
            return;
        }
        tokio::time::sleep(POLL).await;
    }
}

/// `file`, read as `ext` under the policy, as JSON; else why not, with the
/// fix.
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
            "the policy does not let `{ext}` read `{file}`: allow `read($WORKSPACE/{file})` for `ext:{ext}` in your policy, or remove this placement"
        ));
    }
    let meta = tokio::fs::metadata(path)
        .await
        .map_err(|_| format!("`{file}` is missing: create it in the workspace, or fix `data = {{ file = \"{file}\" }}` in orrery.toml"))?;
    if meta.len() > deps.data_bytes {
        return Err(format!(
            "`{file}` is {} bytes, over `limits.dataBytes` ({}): write less into it, or raise [limits] dataBytes",
            meta.len(),
            deps.data_bytes
        ));
    }
    let bytes = tokio::fs::read(path)
        .await
        .map_err(|e| format!("`{file}` cannot be read ({e}): check its permissions"))?;
    serde_json::from_slice(&bytes)
        .map_err(|e| format!("`{file}` is not valid JSON ({e}): fix the file"))
}

/// What the host values are built from, between refreshes.
struct HostValues {
    started: Instant,
    started_ms: i64,
    turns: u64,
    usage: orrery_proto::Usage,
}

impl HostValues {
    fn new() -> Self {
        let started_ms = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX));
        Self {
            started: Instant::now(),
            started_ms,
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

    /// `$cost`: `{ usd, tokensIn, tokensOut }`, summed over every agent's
    /// settled turns. `usd` is a number of dollars, `0` while no provider
    /// reported a price.
    fn cost(&self) -> Value {
        #[allow(
            clippy::cast_precision_loss,
            reason = "a display value; micro-USD stays exact well past any spend"
        )]
        let usd = self.usage.micro_usd.unwrap_or(0) as f64 / 1_000_000.0;
        json!({ "usd": usd, "tokensIn": self.usage.input_tokens, "tokensOut": self.usage.output_tokens })
    }
}

/// `$session`: `{ id, title, turns, elapsed, startedMs }`.
/// - `id`: the session id.
/// - `title`: the workspace folder's name (sessions have no title of their own).
/// - `turns`: main's settled turns since this process opened the session.
/// - `elapsed`: milliseconds since then, as of this refresh (`format = "duration"`).
/// - `startedMs`: when, in unix milliseconds (`format = "relative"`).
fn session(deps: &Deps, host: &HostValues) -> Value {
    let id = deps.conversation.read().0.to_string();
    let title = deps
        .workspace
        .file_name()
        .map(|n| n.to_string_lossy().into_owned());
    let elapsed = u64::try_from(host.started.elapsed().as_millis()).unwrap_or(u64::MAX);
    json!({ "id": id, "title": title, "turns": host.turns, "elapsed": elapsed, "startedMs": host.started_ms })
}

/// `$tasks`: `{ items }`, the session's tasks oldest first, each as `/tasks`
/// carries it (`id`, `kind`, `label`, `state`, `startedMs`, and `agent`,
/// `port`, `log`… when they apply).
fn tasks(deps: &Deps) -> Value {
    json!({ "items": deps.tasks.list() })
}

/// `$git`: `{ branch, dirty, ahead, behind }` for the workspace.
/// - `branch`: the checked-out branch, `null` when detached or outside git.
/// - `dirty`: anything changed, staged or untracked.
/// - `ahead`, `behind`: commits against the upstream, `0` without one.
async fn git_status(root: &Path) -> Result<Value, String> {
    let run = orrery_ext_api::proc::tokio_command("git")
        .arg("-C")
        .arg(root)
        .args(["status", "--porcelain=v2", "--branch"])
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(std::process::Stdio::null())
        .kill_on_drop(true)
        .output();
    let out = tokio::time::timeout(GIT_LIMIT, run)
        .await
        .map_err(|_| "`git status` took over 5s: the repository is too big for `$git`, use another source".to_owned())?
        .map_err(|e| format!("git could not run ({e}): install git and put it on PATH, or use another source than `$git`"))?;
    if !out.status.success() {
        // Not a repository: nothing to say, not a failure.
        return Ok(json!({ "branch": null, "dirty": false, "ahead": 0, "behind": 0 }));
    }
    Ok(parse_git(&String::from_utf8_lossy(&out.stdout)))
}

/// `git status --porcelain=v2 --branch`, as `$git`.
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

async fn watch_host(deps: Arc<Deps>, mut feeds: Vec<(String, Feed)>) {
    let mut events = deps.bus.subscribe(&[
        EventKind::Turn,
        EventKind::Tool,
        EventKind::Agent,
        EventKind::Run,
    ]);
    let mut host = HostValues::new();
    let git = feeds.iter().any(|(v, _)| v == "$git");
    loop {
        let git = if git {
            Some(git_status(&deps.workspace).await)
        } else {
            None
        };
        let Some(ports) = deps.ports.upgrade() else {
            return;
        };
        for (value, feed) in &mut feeds {
            let data = match value.as_str() {
                "$session" => Ok(session(&deps, &host)),
                "$cost" => Ok(host.cost()),
                "$git" => git.clone().unwrap_or_else(|| Ok(json!({}))),
                "$tasks" => Ok(tasks(&deps)),
                other => Err(format!(
                    "the host holds no `{other}`: use one of {}",
                    DataSource::HOST_VALUES.join(", ")
                )),
            };
            feed.apply(&ports, data);
        }
        drop(ports);
        // Something changed: let the burst settle, then build once.
        let Some(first) = events.next().await else {
            return;
        };
        host.note(&first);
        tokio::time::sleep(DEBOUNCE).await;
        while let Some(next) = events.try_next() {
            host.note(&next);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../extensions/fixtures/ci-watch-declared")
    }

    fn source() -> ExtensionSource {
        ExtensionSource {
            manifest_path: fixture().join("orrery.toml"),
            root: fixture(),
            layer: orrery_proto::Layer::User,
        }
    }

    fn manifest() -> Arc<ExtensionManifest> {
        manifests(&[source()])
            .pop()
            .expect("the fixture is a declared extension that loads")
    }

    #[test]
    fn the_fixture_loads_as_declared_with_its_placements_and_actions() {
        let m = manifest();
        assert_eq!(m.name.as_str(), "ci-watch-declared");
        assert!(m.provides.placements.iter().any(
            |p| matches!(&p.data, Some(DataSource::File { file }) if file == ".ci/status.json")
        ));
        assert!(
            m.provides
                .placements
                .iter()
                .any(|p| p.data == Some(DataSource::Host("$session".into())))
        );
        assert!(
            m.provides.actions.contains_key("explain") && m.provides.actions.contains_key("rerun")
        );
    }

    #[test]
    fn a_process_extension_is_not_declared() {
        let dir = std::env::temp_dir().join(format!("orrery-declared-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let text = std::fs::read_to_string(fixture().join("orrery.toml")).expect("fixture");
        std::fs::write(
            dir.join("orrery.toml"),
            text.replace("runtime = \"none\"", "runtime = \"node\""),
        )
        .expect("write");
        let src = ExtensionSource {
            manifest_path: dir.join("orrery.toml"),
            root: dir.clone(),
            layer: orrery_proto::Layer::User,
        };
        assert!(manifests(&[src]).is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn actions_resolve_or_refuse_with_the_fix() {
        let m = manifest();
        assert_eq!(action(&m, "rerun"), Ok(Action::Command("/ci rerun".into())));
        assert!(matches!(action(&m, "explain"), Ok(Action::Send(t)) if t.contains("CI")));
        let none = action(&m, "deploy").expect_err("undeclared");
        assert!(none.contains("[provides.actions.deploy]"), "{none}");

        // Without `run.send`, a `send` action is refused naming the grant.
        let text = std::fs::read_to_string(fixture().join("orrery.toml")).expect("fixture");
        // A Windows checkout may hold it with CRLF.
        let text = text.replace("\r\n", "\n");
        let ungranted =
            ExtensionManifest::from_toml_str(&text.replace("\"run.send\" = true\n", ""), "x")
                .expect("parses");
        let why = action(&ungranted, "explain").expect_err("no grant");
        assert!(
            why.contains("run.send") && why.contains("[requires]"),
            "{why}"
        );
    }

    #[test]
    fn an_action_carries_its_value() {
        let cmd = |l: &str| Action::Command(l.into());
        assert_eq!(
            cmd("/ci rerun ${value}").with_value(&json!("build-7")),
            Ok(cmd("/ci rerun build-7"))
        );
        assert_eq!(
            Action::Send("Explain ${value}".into()).with_value(&json!({ "a": [1, 2] })),
            Ok(Action::Send("Explain {\"a\":[1,2]}".into()))
        );
        assert_eq!(
            cmd("/ci rerun ${value}").with_value(&Value::Null),
            Ok(cmd("/ci rerun "))
        );
        assert_eq!(
            cmd("/ci rerun").with_value(&json!("x".repeat(VALUE_BYTES + 1))),
            Ok(cmd("/ci rerun"))
        );
        let big = cmd("/ci rerun ${value}")
            .with_value(&json!("x".repeat(VALUE_BYTES + 1)))
            .expect_err("over 4 KiB");
        assert!(
            big.contains("4096") && big.contains("send a key or a path"),
            "{big}"
        );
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
    fn a_settled_turn_counts_and_costs() {
        let mut host = HostValues::new();
        let event = orrery_ext_api::events::BusEvent::new(EventKind::Turn, "settled").agent("main").detail(json!({
            "usage": { "input_tokens": 100, "output_tokens": 20, "cache_hits": 0, "micro_usd": 1_500 }
        }));
        host.note(&Received::Event { event });
        assert_eq!(host.turns, 1);
        assert_eq!(
            host.cost(),
            json!({ "usd": 0.0015, "tokensIn": 100, "tokensOut": 20 })
        );
    }

    fn deps(workspace: PathBuf, ports: &Arc<Ports>) -> Deps {
        let rules = orrery_policy::PolicyBuilder::new(&workspace)
            .layer_toml(
                crate::build::DEFAULT_RULES,
                workspace.join("orrery.toml"),
                orrery_proto::Layer::Project,
                true,
            )
            .and_then(orrery_policy::PolicyBuilder::build)
            .expect("the default rules");
        let engine = Arc::new(PolicyEngine::new(Arc::new(rules)));
        Deps {
            ports: Arc::downgrade(ports),
            offers: Weak::new(),
            kernel: Weak::new(),
            engine,
            bus: EventBus::default(),
            tasks: orrery_agents::Tasks::new(),
            conversation: Arc::new(parking_lot::RwLock::new((
                SessionId::new(),
                BranchId::new(),
            ))),
            workspace,
            data_bytes: 64 * 1024,
            rt: tokio::runtime::Handle::current(),
        }
    }

    #[tokio::test]
    async fn the_sample_reads_and_a_bad_file_is_refused_with_the_fix() {
        let ports = Arc::new(Ports::default());
        let d = deps(fixture(), &ports);
        let good = read_json(
            &d,
            "ci-watch-declared",
            ".ci/status.json",
            &fixture().join(".ci/status.json"),
        )
        .await;
        assert_eq!(good.expect("the sample is JSON")["failed"], 1);

        let missing = read_json(
            &d,
            "ci-watch-declared",
            ".ci/nope.json",
            &fixture().join(".ci/nope.json"),
        )
        .await
        .expect_err("missing");
        assert!(
            missing.contains(".ci/nope.json") && missing.contains("create it"),
            "{missing}"
        );

        let dir = std::env::temp_dir().join(format!("orrery-declared-bad-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        std::fs::write(dir.join("bad.json"), "{ nope").expect("write");
        let d = deps(dir.clone(), &ports);
        let bad = read_json(&d, "ci-watch-declared", "bad.json", &dir.join("bad.json"))
            .await
            .expect_err("not JSON");
        assert!(
            bad.contains("bad.json") && bad.contains("not valid JSON"),
            "{bad}"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn an_undeclared_action_a_structure_names_is_found() {
        let m = manifest();
        let structure = json!({ "type": "column", "children": [
            { "type": "button", "label": "Rerun", "action": "rerun" },
            { "type": "table", "columns": ["a"], "rowAction": "deploy" },
            { "type": "list", "items": [], "action": "deploy" },
            { "type": "button", "label": "x", "action": { "$data": "/a" } },
            { "type": "custom", "kind": "x.y", "props": { "action": "theirs" } }
        ] });
        assert_eq!(missing_actions(&structure, &m), vec!["deploy".to_owned()]);
    }

    #[test]
    fn a_component_naming_an_undeclared_action_is_refused_at_load_and_drawn() {
        let ports = Ports::default();
        let m = manifest();
        let decl = |name: &str, structure: Value| orrery_ext_api::manifest::ComponentDecl {
            name: name.into(),
            summary: String::new(),
            structure: Some(structure),
            file: None,
            schema: None,
        };
        ports.declare_components(vec![
            (
                "ci-watch-declared".into(),
                decl(
                    "ci",
                    json!({ "type": "button", "label": "Go", "action": "deploy" }),
                ),
            ),
            (
                "ci-watch-declared".into(),
                decl("session", json!({ "type": "nope" })),
            ),
        ]);
        let notices = load_checks(&ports, &m);
        assert_eq!(notices.len(), 2, "{notices:?}");
        assert!(
            notices[0].contains("`deploy`") && notices[0].contains("[provides.actions.deploy]"),
            "{}",
            notices[0]
        );
        assert!(
            notices[1].contains("ci-watch-declared.session"),
            "{}",
            notices[1]
        );
        assert!(
            matches!(ports.declared_structure("ci-watch-declared.ci"), Some(Err(why)) if why.contains("deploy"))
        );

        // The placement draws the refusal in its place.
        let decl = m
            .provides
            .placements
            .iter()
            .find(|p| p.id == "ci")
            .cloned()
            .expect("ci placement");
        let mut feed = Feed::new("ci-watch-declared", decl);
        feed.apply(&ports, Ok(json!({})));
        assert!(feed.refused && !feed.shown);
    }

    #[test]
    fn a_refusal_before_any_data_is_drawn_in_its_place() {
        let ports = Ports::default();
        let decl = manifest()
            .provides
            .placements
            .iter()
            .find(|p| p.id == "ci")
            .cloned()
            .expect("ci placement");
        let mut feed = Feed::new("ci-watch-declared", decl);
        feed.apply(
            &ports,
            Err("`.ci/status.json` is missing: create it".into()),
        );
        assert!(feed.refused && !feed.shown);
        // An array is not a data object.
        feed.apply(&ports, Ok(json!([1, 2])));
        assert!(feed.refused && !feed.shown);
    }
}
