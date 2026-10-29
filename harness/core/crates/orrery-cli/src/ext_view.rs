//! `/extensions` on the screen (plan 39 T3.5, decision 0066 §9): the rows
//! `orrery ext list` and `ext ps` print, live in the overlay. The host formats
//! every cell and declares the `extensions` element; the clients draw it and
//! send `p`, Enter (`choose`) and Esc (`close`) back as intents.

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use orrery_harness::status::ExtensionsStatus;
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
    next: AtomicU64,
}

impl Screen {
    /// Open the list on the extensions table. Its id, for the redraws.
    pub fn open(&self) -> u64 {
        let open_id = self.next.fetch_add(1, Ordering::Relaxed) + 1;
        *self.open.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some((open_id, Shown::Extensions));
        open_id
    }

    /// Close it: the redraws stop.
    pub fn close(&self) {
        *self.open.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
    }

    /// The open list's view, while `open_id` is still the open one.
    #[must_use]
    pub fn shown(&self, open_id: u64) -> Option<Shown> {
        self.current().filter(|(g, _)| *g == open_id).map(|(_, s)| s)
    }

    /// The open list and its view, if one is open.
    #[must_use]
    pub fn current(&self) -> Option<(u64, Shown)> {
        self.open.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone()
    }

    /// Show `shown` in the open list `open_id`.
    pub fn set(&self, open_id: u64, shown: Shown) {
        let mut open = self.open.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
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
}

/// The overlay's props for `status`, shown as `shown`, with the copies on
/// disk: each row's `from`, and the copies a closer layer hides, listed under
/// the row in use. `detail` is null unless a row is open; without placements
/// every row's `from` is `—`.
#[must_use]
pub fn props_with(status: &ExtensionsStatus, shown: &Shown, placements: &[Placement]) -> Value {
    let detail = match shown {
        Shown::Detail(row) => detail(status, row, placements),
        _ => None,
    };
    let view = match (&detail, shown) {
        (Some(_), _) => "detail",
        (None, Shown::Processes) => "processes",
        _ => "extensions",
    };
    json!({
        "view": view,
        "rows": ext_rows(status, placements),
        "procs": procs(status).iter().map(proc_json).collect::<Vec<_>>(),
        "totals": totals(status, placements),
        "detail": detail,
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

fn ext_rows(status: &ExtensionsStatus, placements: &[Placement]) -> Vec<Value> {
    let mut out = Vec::new();
    for r in &status.extensions {
        let id = r.id.to_string();
        out.push(json!({
            "id": id,
            "runtime": r.runtime,
            "state": r.state,
            "pid": dash(r.pid),
            "mem": mem(r.memory_bytes),
            "cpu": cpu(r.cpu_percent),
            "up": up(r.uptime_secs),
            "restarts": dash(r.restarts),
            "failed": is_failed(&r.state),
            "from": placements.iter().find(|p| !p.shadowed && p.id == id).map_or_else(|| NONE.to_owned(), |p| p.from.clone()),
            "shadowed": false,
        }));
        // A hidden copy sits directly under the row in use for its id.
        out.extend(placements.iter().filter(|p| p.shadowed && p.id == id).map(hidden_row));
    }
    // A hidden copy with no row in use for its id is still listed, last.
    let used: Vec<String> = status.extensions.iter().map(|r| r.id.to_string()).collect();
    out.extend(placements.iter().filter(|p| p.shadowed && !used.contains(&p.id)).map(hidden_row));
    out
}

/// The id of the `i`-th row the table draws, hidden copies counted: what
/// Enter on that row opens.
pub fn row_id_at(status: &ExtensionsStatus, placements: &[Placement], i: usize) -> Option<String> {
    ext_rows(status, placements).get(i)?["id"].as_str().map(str::to_owned)
}

/// A copy a closer layer hides: its own layer, and nothing it has no process for.
fn hidden_row(p: &Placement) -> Value {
    json!({
        "id": p.id,
        "runtime": p.runtime,
        "state": "shadowed",
        "pid": NONE,
        "mem": NONE,
        "cpu": NONE,
        "up": NONE,
        "restarts": NONE,
        "failed": false,
        "from": p.from,
        "shadowed": true,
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
    let all = if mems.is_empty() { None } else { Some(mems.iter().sum()) };
    let noun = if n == 1 { "extension" } else { "extensions" };
    let hidden = placements.iter().filter(|p| p.shadowed).count();
    let hiding = if hidden == 0 { String::new() } else { format!(" · {hidden} shadowed") };
    format!("{n} {noun}{hiding} · {running} running · {}", mem(all))
}

/// The details of one row, as `ext show` lists them; `None` when the row is gone.
fn detail(status: &ExtensionsStatus, row: &Row, placements: &[Placement]) -> Option<Value> {
    match row {
        Row::Ext(id) => {
            let r = status.extensions.iter().find(|r| r.id.to_string() == *id)?;
            // The copy in use first, then the one a closer layer hides, dimmed (style class `d`).
            let from = placements
                .iter()
                .find(|p| !p.shadowed && p.id == *id)
                .map_or_else(|| NONE.to_owned(), |p| format!("{} · {}", p.from, p.path));
            let mut lines = vec![json!(["from", from])];
            if let Some(h) = placements.iter().find(|p| p.shadowed && p.id == *id) {
                lines.push(json!(["shadows", format!("{} · {}", h.from, h.path), "d"]));
            }
            lines.extend([
                json!(["runtime", r.runtime]),
                json!(["state", r.state]),
                json!(["pid", dash(r.pid)]),
                json!(["memory", mem(r.memory_bytes)]),
                json!(["cpu", cpu(r.cpu_percent)]),
                json!(["up", up(r.uptime_secs)]),
                json!(["restarts", dash(r.restarts)]),
            ]);
            Some(json!({
                "title": id,
                "failed": is_failed(&r.state),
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
    bytes.map_or_else(|| NONE.to_owned(), |b| format!("{:.1} MB", b as f64 / 1_048_576.0))
}

fn cpu(percent: Option<f32>) -> String {
    percent.map_or_else(|| NONE.to_owned(), |p| format!("{p:.1}%"))
}

/// How long it has run, in the largest two units: `45s`, `2m05s`, `1h02m`, `1d1h`.
fn up(secs: Option<u64>) -> String {
    let Some(s) = secs else { return NONE.to_owned() };
    match s {
        0..60 => format!("{s}s"),
        60..3600 => format!("{}m{:02}s", s / 60, s % 60),
        3600..86_400 => format!("{}h{:02}m", s / 3600, s % 3600 / 60),
        _ => format!("{}d{}h", s / 86_400, s % 86_400 / 3600),
    }
}

#[cfg(test)]
mod tests {
    use orrery_host::ExtStatus;
    use orrery_harness::status::{ExtensionsStatus, KernelProcess};
    use orrery_proto::ExtId;

    use super::*;

    /// The props with no copies on disk known.
    fn props(status: &ExtensionsStatus, shown: &Shown) -> Value {
        props_with(status, shown, &[])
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

    /// The table is the rows, a failed row says so, and the totals count them.
    #[test]
    fn the_props_carry_the_rows_the_fix_and_the_totals() {
        let p = props(&status(), &Shown::Extensions);
        assert_eq!(p["view"], "extensions");
        assert_eq!(p["rows"][0]["id"], "git");
        assert_eq!(p["rows"][1]["failed"], true);
        assert_eq!(p["rows"][1]["pid"], NONE);
        assert_eq!(p["totals"], "3 extensions · 2 running · 4.3 MB");
        assert!(p["detail"].is_null());
    }

    /// `p` switches the table; from a detail it goes to the table of the row.
    #[test]
    fn p_toggles_between_the_extensions_and_the_processes() {
        assert_eq!(Shown::Extensions.toggled(), Shown::Processes);
        assert_eq!(Shown::Processes.toggled(), Shown::Extensions);
        assert_eq!(Shown::Detail(Row::Ext("git".into())).toggled(), Shown::Extensions);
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
        assert_eq!(d["detail"]["lines"][0], json!(["from", "—"]), "no placement, no origin");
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
        }
    }

    /// Each row says where it is from; a copy a closer layer hides sits under
    /// its row, shadowed, with its dashes, and the totals count it apart.
    #[test]
    fn a_hidden_copy_sits_under_its_row_and_the_totals_count_it() {
        let placements = [placed("git", "workspace", false), placed("git", "user", true)];
        let p = props_with(&status(), &Shown::Extensions, &placements);
        assert_eq!(p["rows"][0]["from"], "workspace", "{p}");
        assert_eq!(p["rows"][0]["shadowed"], false, "{p}");
        assert_eq!(p["rows"][1]["id"], "git", "{p}");
        assert_eq!(p["rows"][1]["from"], "user", "{p}");
        assert_eq!(p["rows"][1]["state"], "shadowed", "{p}");
        assert_eq!(p["rows"][1]["shadowed"], true, "{p}");
        assert_eq!(p["rows"][1]["pid"], NONE, "{p}");
        assert_eq!(p["rows"][2]["id"], "mail", "{p}");
        assert_eq!(p["totals"], "3 extensions · 1 shadowed · 2 running · 4.3 MB", "{p}");
    }

    /// The details name the copy in use and the one it hides.
    #[test]
    fn the_details_name_the_layer_and_what_it_shadows() {
        let placements = [placed("git", "workspace", false), placed("git", "user", true)];
        let d = props_with(&status(), &Shown::Detail(Row::Ext("git".into())), &placements);
        assert_eq!(d["detail"]["lines"][0], json!(["from", "workspace · /home/u/.orrery/extensions/git"]));
        assert_eq!(d["detail"]["lines"][1], json!(["shadows", "user · /home/u/.orrery/extensions/git", "d"]));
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
