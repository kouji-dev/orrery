//! `/extensions` on the screen (plan 39 T3.5, decision 0100 §1): one list of
//! every extension, installed or not (what is installed here merged with
//! `extensions.json` by [`orrery_registry::browse`], the same rows `orrery ext
//! browse` prints), and the processes `ext ps` prints. The host formats every
//! row and declares the `extensions` element; the clients draw it and send
//! `p` (`view`), Tab (`filter`), `/` and typing (`search`), `r` (`retry`),
//! Enter (`choose`), Esc (`close`) and `i` `u` `x` `l` on a selection
//! (`act`, decision 0107 §4 §5, run by [`act`]) back as intents.

pub mod act;

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use orrery_harness::status::ExtensionsStatus;
use orrery_registry::browse::{self, Filter, Have, Loaded, Row as ListRow};
use serde_json::{Value, json};

/// The overlay node the list lives in, and its element.
pub const NODE: &str = "extensions";
/// How often the open list is drawn again (plan 39 T3.5).
pub const TICK: Duration = Duration::from_secs(1);
/// What a cell shows when no node answered for it.
const NONE: &str = "—";

/// `/extensions`, typed with or without its slash.
#[must_use]
pub fn is_command(name: &str) -> bool {
    name.trim_start_matches('/') == "extensions"
}

/// `/ps`: the same list, opened on its processes (what `p` shows).
#[must_use]
pub fn is_ps(name: &str) -> bool {
    name.trim_start_matches('/') == "ps"
}

/// The words after a command, as a client sends them (a string, or
/// `{ "arg": ... }`); `None` when there are none.
#[must_use]
pub fn arg_of(args: Option<&serde_json::Value>) -> Option<&str> {
    args.and_then(|a| a.as_str().or_else(|| a.get("arg")?.as_str()))
        .map(str::trim)
        .filter(|a| !a.is_empty())
}

/// What the overlay shows now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Shown {
    /// One row per extension.
    Extensions,
    /// One row per process, the kernel's first.
    Processes,
    /// One row's details.
    Detail(Row),
}

/// The row a detail is of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Row {
    /// An extension, by id.
    Ext(String),
    /// A process, by pid.
    Proc(u32),
}

impl Shown {
    /// `p`: the other table. From a detail, the table its row came from.
    #[must_use]
    pub fn toggled(&self) -> Self {
        match self {
            Self::Extensions => Self::Processes,
            Self::Processes => Self::Extensions,
            Self::Detail(Row::Ext(_)) => Self::Extensions,
            Self::Detail(Row::Proc(_)) => Self::Processes,
        }
    }
}

/// The list on screen, and which open it is: a redraw belongs to one open
/// only, so a tick left over from a closed list stops.
#[derive(Default)]
pub struct Screen {
    open: Mutex<Option<(u64, Shown)>>,
    browse: Mutex<Browse>,
    /// Where each extension comes from: read at open, again after an act.
    placements: Mutex<Vec<Placement>>,
    next: AtomicU64,
}

/// The list part of the overlay: the filter, the search, and the list as
/// last read (decision 0100 §1).
#[derive(Clone, Debug, Default)]
pub struct Browse {
    /// All · Installed · Updates.
    pub filter: Filter,
    /// The search, while `/` is on.
    pub query: Option<String>,
    /// The list, fresh or cached, and why the network was not used.
    pub loaded: Loaded,
    /// A fetch is running: the rows on screen may change when it lands.
    pub refreshing: bool,
    /// The last act on a selection, as it moves (decision 0107 §5).
    pub batch: Option<act::Batch>,
}

impl Screen {
    /// Open the list on the extensions table, its filter on All and no
    /// search. Its id, for the redraws.
    pub fn open(&self) -> u64 {
        let open_id = self.next.fetch_add(1, Ordering::Relaxed) + 1;
        *self
            .open
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) =
            Some((open_id, Shown::Extensions));
        *self
            .browse
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Browse::default();
        open_id
    }

    /// The list part as it is now.
    #[must_use]
    pub fn browse(&self) -> Browse {
        self.browse
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// Change the list part of the open list `open_id`; a closed one is left alone.
    pub fn edit(&self, open_id: u64, f: impl FnOnce(&mut Browse)) {
        if self.current().is_some_and(|(g, _)| g == open_id) {
            f(&mut self
                .browse
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner));
        }
    }

    /// A fetch landed for `open_id`: the list it read, keeping the copy on
    /// screen when it read none.
    pub fn landed(&self, open_id: u64, mut loaded: Loaded) {
        self.edit(open_id, |b| {
            if loaded.list.is_none() && b.loaded.list.is_some() {
                loaded.list = b.loaded.list.take();
                loaded.age_secs = b.loaded.age_secs;
            }
            b.loaded = loaded;
            b.refreshing = false;
        });
    }

    /// The copies on disk, as last read.
    #[must_use]
    pub fn placements(&self) -> Vec<Placement> {
        self.placements
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// Read the copies on disk again: at open, and after an act changed them.
    pub fn set_placements(&self, placements: Vec<Placement>) {
        *self
            .placements
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = placements;
    }

    /// Close it: the redraws stop.
    pub fn close(&self) {
        *self
            .open
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
    }

    /// The open list's view, while `open_id` is still the open one.
    #[must_use]
    pub fn shown(&self, open_id: u64) -> Option<Shown> {
        self.current()
            .filter(|(g, _)| *g == open_id)
            .map(|(_, s)| s)
    }

    /// The open list and its view, if one is open.
    #[must_use]
    pub fn current(&self) -> Option<(u64, Shown)> {
        self.open
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// Show `shown` in the open list `open_id`.
    pub fn set(&self, open_id: u64, shown: Shown) {
        let mut open = self
            .open
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if open.as_ref().is_some_and(|(g, _)| *g == open_id) {
            *open = Some((open_id, shown));
        }
    }
}

/// One copy of an extension on disk: the layer it is from, its folder, and
/// whether a closer layer hides it (decision 0069 §2). The copy in use has
/// `shadowed` false; the rest are listed under it, drawn quiet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Placement {
    /// The extension's id.
    pub id: String,
    /// Its runtime, as its manifest writes it.
    pub runtime: String,
    /// The layer it is from: `built-in`, `shipped`, `user` or `workspace`.
    pub from: String,
    /// Its folder.
    pub path: String,
    /// A closer layer hides it.
    pub shadowed: bool,
    /// Its manifest's version, `—` when it would not read.
    pub version: String,
    /// What it is, from its manifest, as the list spells kinds.
    pub kinds: Vec<String>,
    /// Not turned off by `[extensions.<id>] enabled = false`.
    pub loaded: bool,
}

/// What a manifest is, as the list spells kinds (decision 0099): a
/// provider, a session store, a client, tools, commands, UI, agents.
#[must_use]
pub fn kinds_of(m: &orrery_ext_api::ExtensionManifest) -> Vec<String> {
    orrery_registry::local::kinds_of(m)
}

/// The list `/extensions` and `orrery ext browse` read: the managed or user
/// `[registry] index` when it is a `.json` list, else Orrery's public one.
///
/// # Errors
///
/// A sentence with the fix, when the managed layer forbids the public list
/// and names no list of its own, or a registry file will not read.
// shortcut: a signed TOML index has no descriptions to browse, so browse falls back to the public list; read the index's entries when an organisation needs it.
pub fn list_url() -> Result<String, String> {
    let managed = orrery_registry::ManagedRegistry::read(&orrery_config::layer::managed_path())
        .map_err(|e| e.to_string())?;
    let user = match orrery_config::layer::user_dir().map(|d| d.join("config.toml")) {
        Some(file) => match std::fs::read_to_string(&file) {
            Ok(text) => {
                orrery_registry::UserRegistry::from_toml(&text, &file).map_err(|e| e.to_string())?
            }
            Err(_) => orrery_registry::UserRegistry::default(),
        },
        None => orrery_registry::UserRegistry::default(),
    };
    let chosen =
        orrery_registry::choose_index(managed.as_ref(), &user).map_err(|e| e.to_string())?;
    if orrery_registry::is_list(&chosen.index) {
        return Ok(chosen.index);
    }
    if managed.as_ref().is_some_and(|m| !m.public) {
        return Err(format!(
            "{} is a signed index, not a list, and the managed layer forbids the public one: ask its administrator for a `.json` list",
            chosen.index
        ));
    }
    Ok(orrery_registry::PUBLIC_LIST.to_owned())
}

/// Where fetched lists are cached, under the state directory.
#[must_use]
pub fn list_cache(state: &std::path::Path) -> std::path::PathBuf {
    state.join("registry").join("index-cache")
}

/// What is installed, from the copies on disk (the ones in use), or from the
/// live rows when no copy is known.
fn haves(status: &ExtensionsStatus, placements: &[Placement]) -> Vec<Have> {
    let mut out: Vec<Have> = Vec::new();
    for p in placements.iter().filter(|p| !p.shadowed) {
        if out.iter().any(|h| h.id == p.id) {
            continue;
        }
        out.push(Have {
            id: p.id.clone(),
            version: if p.version == NONE {
                String::new()
            } else {
                p.version.clone()
            },
            kinds: p.kinds.clone(),
            loaded: p.loaded,
            builtin: matches!(p.from.as_str(), "built-in" | "shipped"),
            dir: Some(std::path::PathBuf::from(&p.path)),
            ..Have::default()
        });
    }
    for r in &status.extensions {
        let id = r.id.to_string();
        if !out.iter().any(|h| h.id == id) {
            out.push(Have {
                id,
                loaded: true,
                ..Have::default()
            });
        }
    }
    out
}

/// Every row of the list: installed merged with the list, a live row that
/// crashed or broke saying so in its subtitle.
pub(crate) fn list_rows(
    status: &ExtensionsStatus,
    placements: &[Placement],
    b: &Browse,
) -> Vec<ListRow> {
    let mut rows = browse::rows(&haves(status, placements), b.loaded.list.as_ref());
    for row in &mut rows {
        if let Some(s) = status
            .extensions
            .iter()
            .find(|s| s.id.to_string() == row.id)
            && is_failed(&s.state)
        {
            row.failed = true;
            let kinds = row
                .kinds
                .iter()
                .map(|k| k.replace('-', " "))
                .collect::<Vec<_>>()
                .join(", ");
            let fix = format!("orrery ext show {}", row.id);
            row.subtitle = [
                row.version.as_str(),
                kinds.as_str(),
                s.state.as_str(),
                fix.as_str(),
            ]
            .iter()
            .filter(|p| !p.is_empty())
            .copied()
            .collect::<Vec<_>>()
            .join(" · ");
        }
    }
    rows
}

/// The rows the filter and the search keep.
fn shown_rows<'a>(all: &'a [ListRow], b: &Browse) -> Vec<&'a ListRow> {
    all.iter()
        .filter(|r| b.filter.keeps(r) && browse::matches(r, b.query.as_deref().unwrap_or("")))
        .collect()
}

/// `n thing` or `n things`.
fn count(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// The line under the list, by filter and search; whole parts drop from the
/// right when narrow.
fn list_totals(all: &[ListRow], shown: usize, b: &Browse) -> String {
    let c = browse::counts(all);
    if let Some(q) = b.query.as_deref().filter(|q| !q.trim().is_empty()) {
        return format!("{shown} of {} match \"{q}\"", c.all);
    }
    if b.loaded.list.is_none() && b.refreshing {
        return format!(
            "{} installed · fetching the list from orrery-releases",
            c.installed
        );
    }
    match b.filter {
        Filter::Installed => {
            let loaded = all.iter().filter(|r| r.installed && r.loaded).count();
            let builtin = all.iter().filter(|r| r.installed && r.builtin).count();
            format!(
                "{} installed · {loaded} loaded · {builtin} come with Orrery",
                c.installed
            )
        }
        Filter::Updates => format!(
            "{} · built-ins update with Orrery (/update)",
            count(c.updates, "update", "updates")
        ),
        Filter::All => {
            let mut parts = Vec::new();
            if b.loaded.list.is_some() {
                parts.push(format!("{} listed", c.all));
            }
            parts.push(format!("{} installed", c.installed));
            if c.updates > 0 {
                parts.push(count(c.updates, "update", "updates"));
            }
            if c.unloaded > 0 {
                parts.push(format!("{} unloaded", c.unloaded));
            }
            parts.join(" · ")
        }
    }
}

/// The id of the `i`-th row the list draws, under its filter and search:
/// what Enter on that row opens.
#[must_use]
pub fn list_id_at(
    status: &ExtensionsStatus,
    placements: &[Placement],
    b: &Browse,
    i: usize,
) -> Option<String> {
    let all = list_rows(status, placements, b);
    shown_rows(&all, b).get(i).map(|r| r.id.clone())
}

/// The overlay's props for `status`, shown as `shown`, with the copies on
/// disk: each row's `from`, and the copies a closer layer hides, listed under
/// the row in use. `detail` is null unless a row is open; without placements
/// every row's `from` is `—`.
#[must_use]
pub fn props_with(
    status: &ExtensionsStatus,
    shown: &Shown,
    placements: &[Placement],
    b: &Browse,
) -> Value {
    let all = list_rows(status, placements, b);
    let detail = match shown {
        Shown::Detail(row) => detail(status, row, placements, &all),
        _ => None,
    };
    let view = match (&detail, shown) {
        (Some(_), _) => "detail",
        (None, Shown::Processes) => "processes",
        _ => "extensions",
    };
    let rows = shown_rows(&all, b);
    let c = browse::counts(&all);
    // Roles only when something is known installed: nothing known is not "missing".
    let roles = (c.installed > 0).then(|| {
        browse::roles(&all)
            .into_iter()
            .map(|(k, v)| (k.to_owned(), json!(v)))
            .collect::<serde_json::Map<_, _>>()
    });
    let totals = if view == "processes" {
        totals(status, placements)
    } else {
        list_totals(&all, rows.len(), b)
    };
    json!({
        "view": view,
        "filter": b.filter.as_str(),
        "query": b.query,
        "rows": rows,
        "counts": c,
        "list": {
            "age": b.loaded.age_secs.filter(|_| b.loaded.list.is_some()).map(browse::age_words),
            "refreshing": b.refreshing,
            "offline": b.loaded.offline,
            "failed": b.loaded.failed,
        },
        "roles": roles,
        "procs": procs(status).iter().map(proc_json).collect::<Vec<_>>(),
        "totals": totals,
        "detail": detail,
        "batch": b.batch,
    })
}

/// The processes: the kernel's first, then each process an extension runs in,
/// with the extensions it hosts. A kernel-linked extension is in the kernel's.
#[must_use]
pub fn procs(status: &ExtensionsStatus) -> Vec<Proc> {
    let k = &status.kernel;
    let mut out = vec![Proc {
        pid: k.pid,
        runtime: k.runtime.clone(),
        memory: k.memory_bytes,
        cpu: k.cpu_percent,
        up: k.uptime_secs,
        hosts: k.extensions.clone(),
    }];
    let mut by_pid: BTreeMap<u32, Proc> = BTreeMap::new();
    for r in &status.extensions {
        let Some(pid) = r.pid else { continue };
        if pid == k.pid {
            out[0].hosts.push(r.id.to_string());
            continue;
        }
        by_pid
            .entry(pid)
            .or_insert_with(|| Proc {
                pid,
                runtime: r.runtime.clone(),
                memory: r.memory_bytes,
                cpu: r.cpu_percent,
                up: r.uptime_secs,
                hosts: Vec::new(),
            })
            .hosts
            .push(r.id.to_string());
    }
    out.extend(by_pid.into_values());
    out
}

/// One OS process as the processes table shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct Proc {
    /// Its pid.
    pub pid: u32,
    /// Its runtime, `kernel` for the kernel's.
    pub runtime: String,
    /// Private memory, bytes.
    pub memory: Option<u64>,
    /// CPU since it was last asked, percent of one core.
    pub cpu: Option<f32>,
    /// How long it has run, seconds.
    pub up: Option<u64>,
    /// The extensions it hosts, by id.
    pub hosts: Vec<String>,
}

fn proc_json(p: &Proc) -> Value {
    json!({
        "pid": p.pid.to_string(),
        "runtime": p.runtime,
        "mem": mem(p.memory),
        "cpu": cpu(p.cpu),
        "up": up(p.up),
        "hosts": if p.hosts.is_empty() { NONE.to_owned() } else { p.hosts.join(", ") },
    })
}

/// A row that crashed, broke or was skipped: its fix is `orrery ext show`.
fn is_failed(state: &str) -> bool {
    matches!(state, "crashed" | "broken" | "failed" | "skipped")
}

/// `N extensions · M shadowed · R running · memory of the processes`, the line
/// under the table; `M shadowed` only when some copy is hidden.
fn totals(status: &ExtensionsStatus, placements: &[Placement]) -> String {
    let n = status.extensions.len();
    let running = status
        .extensions
        .iter()
        .filter(|r| matches!(r.state.as_str(), "running" | "linked"))
        .count();
    let mems: Vec<u64> = procs(status).iter().filter_map(|p| p.memory).collect();
    let all = if mems.is_empty() {
        None
    } else {
        Some(mems.iter().sum())
    };
    let noun = if n == 1 { "extension" } else { "extensions" };
    let hidden = placements.iter().filter(|p| p.shadowed).count();
    let hiding = if hidden == 0 {
        String::new()
    } else {
        format!(" · {hidden} shadowed")
    };
    format!("{n} {noun}{hiding} · {running} running · {}", mem(all))
}

/// The details of one row: what the list says of it, then, when installed,
/// where it is from and what `ext show` lists of its process. `None` when the
/// row is gone.
fn detail(
    status: &ExtensionsStatus,
    row: &Row,
    placements: &[Placement],
    all: &[ListRow],
) -> Option<Value> {
    match row {
        Row::Ext(id) => {
            let r = status.extensions.iter().find(|r| r.id.to_string() == *id);
            let listed = all.iter().find(|l| l.id == *id);
            if r.is_none() && listed.is_none() {
                return None;
            }
            let mut lines = Vec::new();
            if r.is_some() || listed.is_some_and(|l| l.installed) {
                // The copy in use first, then the one a closer layer hides, dimmed (style class `d`).
                let from = placements
                    .iter()
                    .find(|p| !p.shadowed && p.id == *id)
                    .map_or_else(|| NONE.to_owned(), |p| format!("{} · {}", p.from, p.path));
                lines.push(json!(["from", from]));
                if let Some(h) = placements.iter().find(|p| p.shadowed && p.id == *id) {
                    lines.push(json!(["shadows", format!("{} · {}", h.from, h.path), "d"]));
                }
            }
            if let Some(r) = r {
                lines.extend([
                    json!(["runtime", r.runtime]),
                    json!(["state", r.state]),
                    json!(["pid", dash(r.pid)]),
                    json!(["memory", mem(r.memory_bytes)]),
                    json!(["cpu", cpu(r.cpu_percent)]),
                    json!(["up", up(r.uptime_secs)]),
                    json!(["restarts", dash(r.restarts)]),
                ]);
            }
            if let Some(l) = listed {
                let by = l
                    .author
                    .as_deref()
                    .map(|a| format!("by {a}"))
                    .unwrap_or_default();
                let state = match (l.installed, l.builtin, l.loaded) {
                    (false, _, _) => "not installed",
                    (true, true, _) => "comes with Orrery",
                    (true, false, true) => "installed · loaded",
                    (true, false, false) => "installed · unloaded",
                };
                let version = [l.version.as_str(), by.as_str(), state]
                    .iter()
                    .filter(|p| !p.is_empty())
                    .copied()
                    .collect::<Vec<_>>()
                    .join(" · ");
                lines.push(json!(["version", version]));
                if let Some(u) = &l.update {
                    lines.push(json!(["update", format!("{u} in the list")]));
                }
                if !l.kinds.is_empty() {
                    let kinds = l
                        .kinds
                        .iter()
                        .map(|k| k.replace('-', " "))
                        .collect::<Vec<_>>()
                        .join(", ");
                    lines.push(json!(["kinds", kinds]));
                }
                if let Some(d) = &l.description {
                    lines.push(json!(["about", d]));
                }
                if let Some(s) = &l.source {
                    lines.push(json!(["source", s]));
                }
                if let Some(s) = &l.repository {
                    lines.push(json!(["repository", s, "d"]));
                }
            }
            Some(json!({
                "title": id,
                "failed": r.is_some_and(|r| is_failed(&r.state)),
                "lines": lines,
            }))
        }
        Row::Proc(pid) => {
            let p = procs(status).into_iter().find(|p| p.pid == *pid)?;
            let hosts = proc_json(&p)["hosts"].clone();
            Some(json!({
                "title": format!("pid {pid}"),
                "failed": false,
                "lines": [
                    ["runtime", p.runtime],
                    ["memory", mem(p.memory)],
                    ["cpu", cpu(p.cpu)],
                    ["up", up(p.up)],
                    ["hosts", hosts],
                ],
            }))
        }
    }
}

fn dash<T: ToString>(value: Option<T>) -> String {
    value.map_or_else(|| NONE.to_owned(), |v| v.to_string())
}

fn mem(bytes: Option<u64>) -> String {
    bytes.map_or_else(
        || NONE.to_owned(),
        |b| format!("{:.1} MB", b as f64 / 1_048_576.0),
    )
}

fn cpu(percent: Option<f32>) -> String {
    percent.map_or_else(|| NONE.to_owned(), |p| format!("{p:.1}%"))
}

/// How long it has run, in the largest two units: `45s`, `2m05s`, `1h02m`, `1d1h`.
fn up(secs: Option<u64>) -> String {
    let Some(s) = secs else {
        return NONE.to_owned();
    };
    match s {
        0..60 => format!("{s}s"),
        60..3600 => format!("{}m{:02}s", s / 60, s % 60),
        3600..86_400 => format!("{}h{:02}m", s / 3600, s % 3600 / 60),
        _ => format!("{}d{}h", s / 86_400, s % 86_400 / 3600),
    }
}

#[cfg(test)]
mod tests {
    /// `/ps` opens the same list on its processes; `p` and Esc then work as
    /// in `/extensions`.
    #[test]
    fn ps_opens_the_list_on_its_processes() {
        assert!(super::is_ps("/ps") && super::is_ps("ps"));
        assert!(!super::is_ps("/extensions") && !super::is_command("/ps"));
        let screen = super::Screen::default();
        let id = screen.open();
        screen.set(id, super::Shown::Processes);
        assert_eq!(screen.current(), Some((id, super::Shown::Processes)));
        assert_eq!(super::Shown::Processes.toggled(), super::Shown::Extensions);
    }

    /// `/extensions reload` is a flow, bare `/extensions` the list, whatever
    /// form the words come in.
    #[test]
    fn the_words_after_extensions_pick_the_flow() {
        use serde_json::json;
        assert_eq!(super::arg_of(None), None);
        assert_eq!(super::arg_of(Some(&json!(""))), None);
        assert_eq!(super::arg_of(Some(&json!("  "))), None);
        assert_eq!(super::arg_of(Some(&json!("reload"))), Some("reload"));
        assert_eq!(
            super::arg_of(Some(&json!({ "arg": " reload " }))),
            Some("reload")
        );
    }

    use orrery_harness::status::{ExtensionsStatus, KernelProcess};
    use orrery_host::ExtStatus;
    use orrery_proto::ExtId;

    use super::*;

    /// The props with no copies on disk known.
    fn props(status: &ExtensionsStatus, shown: &Shown) -> Value {
        props_with(status, shown, &[], &Browse::default())
    }

    fn status() -> ExtensionsStatus {
        let row = |id: &str, state: &str, pid: Option<u32>| ExtStatus {
            pid,
            memory_bytes: pid.map(|_| 1_500_000),
            uptime_secs: pid.map(|_| 725),
            restarts: Some(0),
            ..ExtStatus::new(ExtId::new(id).unwrap(), "rust", state)
        };
        ExtensionsStatus {
            extensions: vec![
                row("git", "running", Some(4321)),
                row("mail", "crashed", None),
                row("linked", "linked", Some(100)),
            ],
            kernel: KernelProcess {
                pid: 100,
                runtime: "kernel".into(),
                memory_bytes: Some(3_000_000),
                cpu_percent: None,
                uptime_secs: Some(90),
                extensions: vec![],
            },
        }
    }

    /// With no list yet, the installed rows stand alone, by id; a crashed one
    /// names its fix in its subtitle; the processes keep their own totals.
    #[test]
    fn the_props_carry_the_rows_the_fix_and_the_totals() {
        let p = props(&status(), &Shown::Extensions);
        assert_eq!(p["view"], "extensions");
        assert_eq!(p["filter"], "all");
        assert_eq!(p["rows"][0]["id"], "git");
        assert_eq!(p["rows"][0]["mark"], "installed");
        assert_eq!(p["rows"][2]["id"], "mail");
        assert_eq!(p["rows"][2]["failed"], true);
        assert!(
            p["rows"][2]["subtitle"]
                .as_str()
                .unwrap()
                .ends_with("crashed · orrery ext show mail"),
            "{p}"
        );
        assert_eq!(p["totals"], "3 installed");
        assert!(p["list"]["age"].is_null());
        assert!(p["detail"].is_null());
        let procs = props(&status(), &Shown::Processes);
        assert_eq!(procs["totals"], "3 extensions · 2 running · 4.3 MB");
    }

    fn listed() -> orrery_registry::List {
        orrery_registry::List::parse(
            r#"{ "schema": 1, "extensions": [
              { "id": "git", "name": "git", "description": "Git tools.", "author": "orrery", "source": "crate:git",
                "repository": "https://github.com/kouji-dev/orrery", "version": "0.5.0", "kinds": ["tools"] },
              { "id": "jira", "name": "Jira", "description": "Jira issues as tools.", "author": "example", "source": "npm:jira",
                "repository": "https://github.com/example/jira", "version": "0.4.2", "kinds": ["tools"], "keywords": ["mcp"] }
            ] }"#,
            "test",
        )
        .unwrap()
    }

    fn with_list(filter: Filter, query: Option<&str>) -> Browse {
        Browse {
            filter,
            query: query.map(str::to_owned),
            loaded: Loaded {
                list: Some(listed()),
                age_secs: Some(7200),
                ..Loaded::default()
            },
            refreshing: false,
            batch: None,
        }
    }

    /// The list merged in: an update, a row not installed, the filters, the
    /// search, and Enter's row under the search.
    #[test]
    fn the_list_merges_filters_and_searches() {
        let placements = [Placement {
            version: "0.4.0".into(),
            ..placed("git", "user", false)
        }];
        let all = props_with(
            &status(),
            &Shown::Extensions,
            &placements,
            &with_list(Filter::All, None),
        );
        assert_eq!(all["rows"][0]["mark"], "update", "{all}");
        assert_eq!(all["rows"][0]["update"], "0.5.0", "{all}");
        assert_eq!(all["rows"][3]["id"], "jira", "{all}");
        // Decision 0107 §5: the name, author and description apart, the subtitle kept.
        assert_eq!(all["rows"][3]["name"], "Jira", "{all}");
        assert_eq!(all["rows"][3]["author"], "example", "{all}");
        assert_eq!(
            all["rows"][3]["description"], "Jira issues as tools.",
            "{all}"
        );
        assert!(all["rows"][3]["subtitle"].is_string(), "{all}");
        assert_eq!(all["rows"][0]["name"], "git", "{all}");
        assert!(all["batch"].is_null(), "no act yet: {all}");
        assert_eq!(all["rows"][3]["mark"], "available", "{all}");
        assert_eq!(all["list"]["age"], "2h", "{all}");
        assert_eq!(all["counts"]["updates"], 1, "{all}");
        assert_eq!(all["totals"], "4 listed · 3 installed · 1 update", "{all}");
        let updates = props_with(
            &status(),
            &Shown::Extensions,
            &placements,
            &with_list(Filter::Updates, None),
        );
        assert_eq!(updates["rows"].as_array().unwrap().len(), 1, "{updates}");
        let search = with_list(Filter::All, Some("mcp"));
        let found = props_with(&status(), &Shown::Extensions, &placements, &search);
        assert_eq!(found["rows"].as_array().unwrap().len(), 1, "{found}");
        assert_eq!(found["totals"], "1 of 4 match \"mcp\"", "{found}");
        assert_eq!(
            list_id_at(&status(), &placements, &search, 0).as_deref(),
            Some("jira")
        );
        let d = props_with(
            &status(),
            &Shown::Detail(Row::Ext("jira".into())),
            &placements,
            &search,
        );
        assert_eq!(
            d["detail"]["lines"][0],
            json!(["version", "0.4.2 · by example · not installed"]),
            "{d}"
        );
    }

    /// First open with nothing cached: the installed rows, and the fetch named.
    #[test]
    fn loading_names_the_fetch() {
        let b = Browse {
            refreshing: true,
            ..Browse::default()
        };
        let p = props_with(&status(), &Shown::Extensions, &[], &b);
        assert_eq!(p["list"]["refreshing"], true);
        assert_eq!(
            p["totals"],
            "3 installed · fetching the list from orrery-releases"
        );
    }

    /// `p` switches the table; from a detail it goes to the table of the row.
    #[test]
    fn p_toggles_between_the_extensions_and_the_processes() {
        assert_eq!(Shown::Extensions.toggled(), Shown::Processes);
        assert_eq!(Shown::Processes.toggled(), Shown::Extensions);
        assert_eq!(
            Shown::Detail(Row::Ext("git".into())).toggled(),
            Shown::Extensions
        );
        assert_eq!(Shown::Detail(Row::Proc(4321)).toggled(), Shown::Processes);
        let procs = props(&status(), &Shown::Processes);
        assert_eq!(procs["view"], "processes");
        assert_eq!(procs["procs"][0]["runtime"], "kernel");
        assert_eq!(procs["procs"][0]["hosts"], "linked");
        assert_eq!(procs["procs"][1]["hosts"], "git");
    }

    /// A row opens its details; a row that is gone opens nothing.
    #[test]
    fn enter_shows_the_details_of_one_row() {
        let d = props(&status(), &Shown::Detail(Row::Ext("git".into())));
        assert_eq!(d["view"], "detail");
        assert_eq!(d["detail"]["title"], "git");
        assert_eq!(
            d["detail"]["lines"][0],
            json!(["from", "—"]),
            "no placement, no origin"
        );
        assert_eq!(d["detail"]["lines"][2], json!(["state", "running"]));
        let gone = props(&status(), &Shown::Detail(Row::Ext("nope".into())));
        assert_eq!(gone["view"], "extensions");
    }

    fn placed(id: &str, from: &str, shadowed: bool) -> Placement {
        Placement {
            id: id.into(),
            runtime: "rust".into(),
            from: from.into(),
            path: format!("/home/u/.orrery/extensions/{id}"),
            shadowed,
            version: "1.0.0".into(),
            kinds: vec!["tools".into()],
            loaded: true,
        }
    }

    /// A copy a closer layer hides is counted apart in the processes' totals,
    /// and is not a second row of the list.
    #[test]
    fn a_hidden_copy_is_counted_and_not_listed() {
        let placements = [
            placed("git", "workspace", false),
            placed("git", "user", true),
        ];
        let p = props_with(
            &status(),
            &Shown::Processes,
            &placements,
            &Browse::default(),
        );
        assert_eq!(
            p["totals"], "3 extensions · 1 shadowed · 2 running · 4.3 MB",
            "{p}"
        );
        let list = props_with(
            &status(),
            &Shown::Extensions,
            &placements,
            &Browse::default(),
        );
        let gits = list["rows"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| r["id"] == "git")
            .count();
        assert_eq!(gits, 1, "a hidden copy is not a row of the list: {list}");
    }

    /// The details name the copy in use and the one it hides.
    #[test]
    fn the_details_name_the_layer_and_what_it_shadows() {
        let placements = [
            placed("git", "workspace", false),
            placed("git", "user", true),
        ];
        let d = props_with(
            &status(),
            &Shown::Detail(Row::Ext("git".into())),
            &placements,
            &Browse::default(),
        );
        assert_eq!(
            d["detail"]["lines"][0],
            json!(["from", "workspace · /home/u/.orrery/extensions/git"])
        );
        assert_eq!(
            d["detail"]["lines"][1],
            json!(["shadows", "user · /home/u/.orrery/extensions/git", "d"])
        );
    }

    /// A batch in flight is the view's `batch`, as the act left it.
    #[test]
    fn a_batch_is_in_the_props() {
        let b = Browse {
            batch: Some(act::Batch {
                items: vec![act::Item {
                    id: "jira".into(),
                    step: "consent",
                    state: "running",
                    fix: None,
                }],
                summary: None,
            }),
            ..Browse::default()
        };
        let p = props_with(&status(), &Shown::Extensions, &[], &b);
        assert_eq!(
            p["batch"],
            json!({ "items": [{ "id": "jira", "step": "consent", "state": "running" }], "summary": null })
        );
    }

    /// A redraw belongs to the open list only: closed, or reopened, the old
    /// one's ticks see nothing.
    #[test]
    fn a_tick_of_a_closed_list_sees_nothing() {
        let screen = Screen::default();
        let first = screen.open();
        assert!(screen.shown(first).is_some());
        screen.close();
        assert!(screen.shown(first).is_none());
        let second = screen.open();
        assert!(screen.shown(first).is_none() && screen.shown(second).is_some());
    }
}
