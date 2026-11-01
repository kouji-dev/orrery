//! A cloud session's live changes and its setup, as cells (platform plan 07,
//! decision 0046).
//!
//! Neither is a UI node the host declares: both come off the session's own
//! events. `orrery.session.changes` is kept by the store (`changes`);
//! `orrery.session.setup` is not, so a client folds each body into a
//! [`SetupView`] as it arrives. Whether the work was pushed, and the PR it
//! opened, is read off the git tool calls in the transcript
//! ([`git_outcome`]). The TypeScript twin is `@getorrery/cells`'s `session`
//! module: the same rows, the same words.

use orrery_client::TurnView;
use orrery_proto::{ChangeKind, SessionChanges, Status, SurfaceKind};
use serde_json::Value;

use crate::{Line, ToolState, g, lr, res, sp, t, tool};

/// The `Custom` name setup progress rides under (decision 0046 §3).
pub const SETUP_EVENT: &str = "orrery.session.setup";

/// How many install lines the setup block keeps under its head.
pub const SETUP_TAIL: usize = 3;

/// How many files the changes block lists before `… n more`.
pub const CHANGES_ROWS: usize = 8;

/// One setup step the runner ran.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SetupStep {
    /// The command.
    pub cmd: String,
    /// Its exit code.
    pub exit_code: i64,
}

/// A container session's setup, folded from its `orrery.session.setup` events.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SetupView {
    /// The last phase: `resolving`, `starting`, `started`, `install`, `setup`,
    /// `self-heal`, `ready`, `hibernated`, `resumed`, `failed`, `diagnosis`.
    /// Empty before the first event.
    pub phase: String,
    /// The image it runs.
    pub image: Option<String>,
    /// Started from the cache layer.
    pub from_cache: bool,
    /// The last install lines, oldest first, at most [`SETUP_TAIL`].
    pub lines: Vec<String>,
    /// The steps the setup ran, once it reported.
    pub steps: Vec<SetupStep>,
    /// The setup's verdict, once it reported.
    pub ok: Option<bool>,
    /// The self-heal brief, when setup failed and the agent repairs it.
    pub brief: Option<String>,
    /// Why it failed, in words; for `diagnosis`, the node's line (what it
    /// noticed, the limit and the key that changes it).
    pub error: Option<String>,
    /// For `diagnosis`: the cause (`oom`, `disk`, `stall`, …) and whether it
    /// is an error rather than a warning (platform decision 0009 §5).
    pub diagnosis: Option<(String, bool)>,
    /// Drawn: from the first event until the first turn starts after it
    /// (a failure stays).
    pub visible: bool,
}

impl SetupView {
    /// Fold one event body in. Returns whether anything changed.
    pub fn apply(&mut self, v: &Value) -> bool {
        let Some(phase) = v.get("phase").and_then(Value::as_str) else {
            return false;
        };
        let s = |k: &str| v.get(k).and_then(Value::as_str).map(str::to_owned);
        self.phase = phase.to_owned();
        self.visible = true;
        match phase {
            "starting" => self.image = s("image").or(self.image.take()),
            "started" => {
                self.image = s("image").or(self.image.take());
                self.from_cache = v
                    .get("from_cache")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
            }
            "install" => {
                if let Some(line) = s("line") {
                    self.lines.push(line);
                    if self.lines.len() > SETUP_TAIL {
                        self.lines.remove(0);
                    }
                }
            }
            "setup" => {
                let r = v.get("report").cloned().unwrap_or(Value::Null);
                self.ok = r.get("ok").and_then(Value::as_bool);
                if r.get("from_cache").and_then(Value::as_bool) == Some(true) {
                    self.from_cache = true;
                }
                self.steps = r
                    .get("steps")
                    .and_then(Value::as_array)
                    .map(|a| {
                        a.iter()
                            .map(|st| SetupStep {
                                cmd: st
                                    .get("cmd")
                                    .and_then(Value::as_str)
                                    .unwrap_or("")
                                    .to_owned(),
                                exit_code: st.get("exit_code").and_then(Value::as_i64).unwrap_or(0),
                            })
                            .collect()
                    })
                    .unwrap_or_default();
            }
            "self-heal" => self.brief = s("brief"),
            "failed" => self.error = s("error"),
            "diagnosis" => {
                // One line of its own: not under the setup's old steps.
                self.steps.clear();
                self.lines.clear();
                self.error = s("text");
                self.diagnosis = Some((
                    s("cause").unwrap_or_default(),
                    v.get("level").and_then(Value::as_str) == Some("error"),
                ));
            }
            _ => {}
        }
        true
    }

    /// The first turn started: the block has said what it had to, unless
    /// setup failed. Returns whether anything changed.
    pub fn turn_started(&mut self) -> bool {
        if self.visible && self.phase != "failed" {
            self.visible = false;
            return true;
        }
        false
    }

    /// Still coming up: no turn can run yet.
    #[must_use]
    pub fn busy(&self) -> bool {
        matches!(
            self.phase.as_str(),
            "resolving" | "starting" | "started" | "install" | "setup" | "resumed"
        )
    }

    /// The head row's words and state.
    #[must_use]
    pub fn head(&self) -> (String, ToolState) {
        let cache = if self.from_cache {
            " · from cache"
        } else {
            ""
        };
        match self.phase.as_str() {
            "resolving" => ("resolving the environment".into(), ToolState::Run),
            "starting" => (
                format!(
                    "starting {}",
                    self.image.as_deref().unwrap_or("the container")
                ),
                ToolState::Run,
            ),
            "started" => (format!("container up{cache}"), ToolState::Run),
            "install" => ("installing".into(), ToolState::Run),
            "setup" if self.ok == Some(false) => ("failed".into(), ToolState::Err),
            "setup" => {
                let n = self.steps.len();
                (
                    format!("done · {n} step{}{cache}", if n == 1 { "" } else { "s" }),
                    ToolState::Ok,
                )
            }
            "self-heal" => ("the agent repairs the setup".into(), ToolState::Wait),
            "ready" => (format!("ready{cache}"), ToolState::Ok),
            "hibernated" => (
                "hibernated · the next message resumes it".into(),
                ToolState::Dim,
            ),
            "resumed" => ("resuming".into(), ToolState::Run),
            "failed" => ("failed".into(), ToolState::Err),
            "diagnosis" => match &self.diagnosis {
                Some((cause, true)) => (format!("node · {cause}"), ToolState::Err),
                Some((cause, false)) => (format!("node · {cause}"), ToolState::Wait),
                None => ("node".into(), ToolState::Wait),
            },
            other => (other.to_owned(), ToolState::Run),
        }
    }
}

/// The setup block: a tool row named `setup`, then what it ran under `⎿`.
/// Nothing when it is not [`SetupView::visible`].
#[must_use]
pub fn setup_lines(v: &SetupView, w: usize, m: bool) -> Vec<Line> {
    if !v.visible || v.phase.is_empty() {
        return Vec::new();
    }
    let (args, st) = v.head();
    let mut o = tool("setup", &args, w, m, st, None, false);
    let mut first = true;
    let mut body = |o: &mut Vec<Line>, text: &str, c: &str| {
        o.extend(res(text, w, c, first));
        first = false;
    };
    for s in &v.steps {
        if s.exit_code == 0 {
            body(&mut o, &format!("✓ {}", s.cmd), "d");
        } else {
            body(&mut o, &format!("✗ {} · exit {}", s.cmd, s.exit_code), "er");
        }
    }
    if v.steps.is_empty() && matches!(v.phase.as_str(), "install" | "setup") {
        for l in &v.lines {
            body(&mut o, l, "dd");
        }
    }
    if v.phase == "self-heal"
        && let Some(b) = &v.brief
    {
        body(&mut o, b.lines().next().unwrap_or(""), "at");
    }
    if v.phase == "failed" {
        body(&mut o, v.error.as_deref().unwrap_or("setup failed"), "er");
    }
    if v.phase == "diagnosis" {
        let c = if matches!(v.diagnosis, Some((_, true))) {
            "er"
        } else {
            "at"
        };
        body(&mut o, v.error.as_deref().unwrap_or(""), c);
    }
    o
}

/// What the git tools reported: pushed, and the PR it opened.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GitOutcome {
    /// A `git.push` finished.
    pub pushed: bool,
    /// The number of the PR a `git.pr` opened.
    pub pr: Option<u32>,
    /// Its URL.
    pub url: Option<String>,
}

fn pr_number(text: &str) -> Option<(u32, String)> {
    let at = text.find("/pull/")?;
    let digits: String = text[at + 6..]
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    let n = digits.parse().ok()?;
    let start = text[..at].rfind(char::is_whitespace).map_or(0, |i| i + 1);
    Some((n, text[start..at + 6 + digits.len()].to_owned()))
}

/// Read the git tool calls of a transcript: the last finished `git.push` and
/// `git.pr` (the extension of decision 0046 §7). `None` when neither ran.
#[must_use]
pub fn git_outcome(turns: &[TurnView]) -> Option<GitOutcome> {
    let mut o = GitOutcome::default();
    let mut any = false;
    for s in turns.iter().flat_map(|t| &t.surfaces) {
        let SurfaceKind::Stack {
            title: Some(name),
            children,
            ..
        } = &s.kind
        else {
            continue;
        };
        if s.status != Some(Status::Done) {
            continue;
        }
        match crate::from::tool_name(name) {
            "git.push" => {
                o.pushed = true;
                any = true;
            }
            "git.pr" => {
                // `gh pr create` prints the PR's URL; a PR implies the push.
                o.pushed = true;
                any = true;
                let found = children.iter().skip(1).find_map(|c| match &c.kind {
                    SurfaceKind::Text { value, .. } => pr_number(value),
                    _ => None,
                });
                if let Some((n, url)) = found {
                    o.pr = Some(n);
                    o.url = Some(url);
                }
            }
            _ => {}
        }
    }
    any.then_some(o)
}

/// What the changes block draws.
#[derive(Clone, Debug, Default)]
pub struct ChangesView {
    /// The store's `changes` (`None` before the first event).
    pub changes: Option<SessionChanges>,
    /// The machine the session runs on, for `streaming from …`.
    pub machine: Option<String>,
    /// What the git tools reported.
    pub git: Option<GitOutcome>,
}

/// The right side of the head: `pushed · PR #n`, `pushed`, or `streaming
/// from <machine>`.
#[must_use]
pub fn changes_note(v: &ChangesView) -> Option<(String, &'static str)> {
    match &v.git {
        Some(GitOutcome { pr: Some(n), .. }) => Some((format!("pushed · PR #{n}"), "ok")),
        Some(GitOutcome { pushed: true, .. }) => Some(("pushed".into(), "ok")),
        _ => v
            .machine
            .as_ref()
            .map(|mc| (format!("streaming from {mc}"), "d")),
    }
}

fn kind_mark(k: ChangeKind) -> (&'static str, &'static str) {
    match k {
        ChangeKind::Added => ("A", "ok"),
        ChangeKind::Deleted => ("D", "er"),
        _ => ("M", "at"),
    }
}

/// The changes block: `± changes · n files  +a −d        streaming from …`,
/// then one row a file (at most [`CHANGES_ROWS`]). With nothing changed,
/// one dim row: `± changes  no changes yet`.
#[must_use]
pub fn changes_lines(v: &ChangesView, w: usize, m: bool) -> Vec<Line> {
    let files: Vec<_> = v
        .changes
        .as_ref()
        .map(|c| {
            c.files
                .iter()
                .filter(|f| f.kind != ChangeKind::Clean)
                .collect()
        })
        .unwrap_or_default();
    let right: Line = changes_note(v)
        .map(|(s, c)| vec![t(s, c)])
        .unwrap_or_default();
    if files.is_empty() {
        let left = vec![
            g(m, "±", "changes", "d"),
            t(" changes", "b"),
            t("  no changes yet", "d"),
        ];
        return vec![lr(left, right, w, true)];
    }
    let (add, del) = v
        .changes
        .as_ref()
        .map_or((0, 0), |c| (c.totals.add, c.totals.del));
    let n = files.len();
    let mut left = vec![
        g(m, "±", "changes", "at"),
        t(" changes", "b"),
        t(format!(" · {n} file{}", if n == 1 { "" } else { "s" }), "d"),
        sp(2),
        t(format!("+{add}"), "ok"),
    ];
    if del > 0 {
        left.extend([sp(1), t(format!("−{del}"), "er")]);
    }
    let mut o = vec![lr(left, right, w, true)];
    for f in files.iter().take(CHANGES_ROWS) {
        let (mark, c) = kind_mark(f.kind);
        let left = vec![sp(2), t(mark, c), sp(1), t(&f.path, "i")];
        let mut r = Vec::new();
        if f.binary {
            r.push(t("binary", "d"));
        } else {
            r.push(t(format!("+{}", f.add), "ok"));
            if f.del > 0 {
                r.extend([sp(1), t(format!("−{}", f.del), "er")]);
            }
        }
        o.push(lr(left, r, w, true));
    }
    if n > CHANGES_ROWS {
        o.push(vec![sp(2), t(format!("… {} more", n - CHANGES_ROWS), "d")]);
    }
    o
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Seg;
    use serde_json::json;

    fn text(l: &Line) -> String {
        l.iter()
            .map(|s| match s {
                Seg::T(x, _) => x.clone(),
                other => " ".repeat(other.width()),
            })
            .collect()
    }

    fn texts(ls: &[Line]) -> Vec<String> {
        ls.iter().map(|l| text(l).trim_end().to_owned()).collect()
    }

    fn set(v: Value) -> SessionChanges {
        serde_json::from_value(v).unwrap()
    }

    #[test]
    fn changes_list_their_files_and_totals() {
        let v = ChangesView {
            changes: Some(set(json!({"changed":[],"files":[
                {"path":"src/a.rs","kind":"modified","add":2,"del":1},
                {"path":"new.rs","kind":"added","add":12,"del":0}],
                "totals":{"files":2,"add":14,"del":1}}))),
            machine: Some("cloud-orrery-1".into()),
            git: None,
        };
        assert_eq!(
            texts(&changes_lines(&v, 60, false)),
            vec![
                "± changes · 2 files  +14 −1    streaming from cloud-orrery-1",
                "  M src/a.rs                                           +2 −1",
                "  A new.rs                                               +12",
            ]
        );
    }

    #[test]
    fn nothing_changed_says_so() {
        let v = ChangesView::default();
        assert_eq!(
            texts(&changes_lines(&v, 40, false)),
            vec!["± changes  no changes yet"]
        );
        assert_eq!(
            texts(&changes_lines(&v, 40, true)),
            vec!["[changes] changes  no changes yet"]
        );
    }

    #[test]
    fn a_pushed_pr_is_on_the_head() {
        let v = ChangesView {
            changes: Some(set(
                json!({"changed":[],"files":[{"path":"a","kind":"deleted","add":0,"del":3}],"totals":{"files":1,"add":0,"del":3}}),
            )),
            machine: Some("m".into()),
            git: Some(GitOutcome {
                pushed: true,
                pr: Some(12),
                url: None,
            }),
        };
        let l = texts(&changes_lines(&v, 50, false));
        assert_eq!(l[0], "± changes · 1 file  +0 −3          pushed · PR #12");
        assert_eq!(l[1], "  D a                                        +0 −3");
    }

    #[test]
    fn pr_numbers_come_off_the_url() {
        assert_eq!(
            pr_number("https://github.com/o/r/pull/42\n"),
            Some((42, "https://github.com/o/r/pull/42".into()))
        );
        assert_eq!(pr_number("done"), None);
    }

    #[test]
    fn setup_folds_its_events_and_hides_on_the_first_turn() {
        let mut s = SetupView::default();
        assert!(setup_lines(&s, 60, false).is_empty());
        s.apply(&json!({"phase":"resolving"}));
        assert_eq!(
            texts(&setup_lines(&s, 60, false)),
            vec!["● setup resolving the environment"]
        );
        s.apply(&json!({"phase":"started","image":"orrery/universal","from_cache":true}));
        for i in 0..5 {
            s.apply(&json!({"phase":"install","line":format!("line {i}")}));
        }
        assert_eq!(
            texts(&setup_lines(&s, 60, false)),
            vec![
                "● setup installing",
                "  ⎿ line 2",
                "    line 3",
                "    line 4"
            ]
        );
        s.apply(&json!({"phase":"setup","report":{"from_cache":false,"ok":false,"committed":null,
            "steps":[{"dir":".","cmd":"npm ci","exit_code":0},{"dir":".","cmd":"npm test","exit_code":1}]}}));
        assert_eq!(
            texts(&setup_lines(&s, 60, false)),
            vec!["● setup failed", "  ⎿ ✓ npm ci", "    ✗ npm test · exit 1"]
        );
        s.apply(&json!({"phase":"ready"}));
        s.apply(&json!({"phase":"self-heal","brief":"Setup failed: npm test exited 1.\nmore"}));
        assert_eq!(
            texts(&setup_lines(&s, 60, false))[0],
            "● setup the agent repairs the setup"
        );
        assert_eq!(
            texts(&setup_lines(&s, 60, false)).last().unwrap(),
            "    Setup failed: npm test exited 1."
        );
        assert!(s.turn_started());
        assert!(setup_lines(&s, 60, false).is_empty());
        s.apply(&json!({"phase":"failed","error":"docker: not running"}));
        assert!(!s.turn_started());
        assert_eq!(
            texts(&setup_lines(&s, 60, false)),
            vec![
                "● setup failed",
                "  ⎿ ✓ npm ci",
                "    ✗ npm test · exit 1",
                "    docker: not running"
            ]
        );
    }

    #[test]
    fn a_diagnosis_is_one_line_under_the_setup_row() {
        let mut s = SetupView::default();
        s.apply(&json!({"phase":"ready"}));
        s.turn_started();
        assert!(setup_lines(&s, 60, false).is_empty());
        s.apply(&json!({"phase":"diagnosis","cause":"oom","level":"error",
            "text":"killed: out of memory (limit 2.00 GiB)","key":"[resources] memory"}));
        let lines = texts(&setup_lines(&s, 80, false));
        assert_eq!(lines[0], "● setup node · oom");
        assert_eq!(lines[1], "  ⎿ killed: out of memory (limit 2.00 GiB)");
        assert_eq!(s.head().1, ToolState::Err);
        s.apply(&json!({"phase":"diagnosis","cause":"disk","level":"warn","text":"disk share 92% used"}));
        assert_eq!(s.head(), ("node · disk".to_owned(), ToolState::Wait));
        assert!(s.turn_started(), "a warning goes with the next turn");
    }
}
